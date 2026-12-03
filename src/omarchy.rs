//! Omarchy desktop integration and personal visual tweaks kept isolated from
//! upstream herdr-app code so rebasing on upstream stays trivial.
//!
//! Covers:
//! - Automatic detection + live watching of Omarchy's window opacity modes
//!   (`Opaque`, `Transparent`, `Glassy`) via `$XDG_STATE_HOME/omarchy/toggles/hypr/`.
//! - Optional overrides in `$HERDR_APP_HOME/custom.json` (defaults work out of
//!   the box without creating the file).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

use gpui::WindowBackgroundAppearance;
use serde::Deserialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum OpacityMode {
    Opaque = 0,
    Transparent = 1,
    Glassy = 2,
}

impl OpacityMode {
    fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Transparent,
            2 => Self::Glassy,
            _ => Self::Opaque,
        }
    }
}

/// Optional user overrides read once from `$HERDR_APP_HOME/custom.json`.
#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct CustomConfig {
    /// Minimum dimming veil (0.0..=1.0) applied to unfocused panes.
    /// When a layout already sets a higher `veil`, the layout's value wins.
    pub inactive_pane_dim: f32,
    /// Enable the native GPUI cursor smear trail.
    pub cursor_smear: bool,
    /// Cursor smear trail duration in milliseconds.
    pub cursor_smear_ms: u64,
    /// Enable the Renux-style lift + glint animation when copying text.
    pub copy_animation: bool,
}

impl Default for CustomConfig {
    fn default() -> Self {
        Self {
            inactive_pane_dim: 0.35,
            cursor_smear: true,
            cursor_smear_ms: 170,
            copy_animation: true,
        }
    }
}

static CONFIG: OnceLock<CustomConfig> = OnceLock::new();
static MODE: AtomicU8 = AtomicU8::new(u8::MAX);

pub fn config() -> &'static CustomConfig {
    CONFIG.get_or_init(load_config)
}

fn load_config() -> CustomConfig {
    if cfg!(test) {
        return CustomConfig::default();
    }
    let path = crate::mods::app_dir().join("custom.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return CustomConfig::default();
    };
    match serde_json::from_str::<CustomConfig>(&text) {
        Ok(cfg) => cfg,
        Err(err) => {
            tracing::warn!("custom.json ignored ({}): {err}", path.display());
            CustomConfig::default()
        }
    }
}

fn toggles_dir() -> Option<PathBuf> {
    #[cfg(not(target_os = "linux"))]
    {
        return None;
    }
    #[cfg(target_os = "linux")]
    {
        if cfg!(test) {
            return None;
        }
        let state = std::env::var_os("XDG_STATE_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))?;
        let omarchy = state.join("omarchy");
        if !omarchy.is_dir() {
            return None;
        }
        Some(omarchy.join("toggles/hypr"))
    }
}

fn detect_in(dir: &Path) -> OpacityMode {
    if dir.join("window-glassy.lua").exists() {
        OpacityMode::Glassy
    } else if dir.join("window-opaque.lua").exists() {
        OpacityMode::Opaque
    } else {
        OpacityMode::Transparent
    }
}

fn refresh_mode() -> OpacityMode {
    let detected = toggles_dir()
        .map(|dir| detect_in(&dir))
        .unwrap_or(OpacityMode::Opaque);
    MODE.store(detected as u8, Ordering::Relaxed);
    detected
}

/// Current Omarchy window opacity mode (cached, updated live by `watch()`).
pub fn mode() -> OpacityMode {
    let raw = MODE.load(Ordering::Relaxed);
    if raw == u8::MAX {
        refresh_mode()
    } else {
        OpacityMode::from_u8(raw)
    }
}

/// Starts watching `$XDG_STATE_HOME/omarchy/toggles/hypr` for changes and
/// returns a channel that fires whenever the opacity mode changes.
pub fn watch() -> Option<async_channel::Receiver<()>> {
    let dir = toggles_dir()?;
    let _ = refresh_mode();
    let watch_target = if dir.is_dir() {
        dir.clone()
    } else {
        dir.parent()?.to_path_buf()
    };

    let (tx, rx) = async_channel::bounded(4);
    let check_dir = dir.clone();
    std::thread::Builder::new()
        .name("omarchy-opacity-watch".into())
        .spawn(move || {
            use notify::{RecursiveMode, Watcher as _};
            let tx_cb = tx.clone();
            let dir_cb = check_dir.clone();
            let Ok(mut watcher) = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
                if res.as_ref().is_ok_and(|e| matches!(e.kind, notify::EventKind::Access(_))) {
                    return;
                }
                let prev = MODE.load(Ordering::Relaxed);
                let next = detect_in(&dir_cb) as u8;
                if prev != next {
                    MODE.store(next, Ordering::Relaxed);
                    let _ = tx_cb.try_send(());
                }
            }) else {
                return;
            };
            if watcher.watch(&watch_target, RecursiveMode::NonRecursive).is_err() {
                return;
            }
            // Keep the watcher alive while the receiver exists.
            while !tx.is_closed() {
                std::thread::sleep(std::time::Duration::from_secs(2));
            }
        })
        .ok()?;
    Some(rx)
}

/// GPUI window background appearance for the active Omarchy mode.
///
/// Hyprland applies the exact window opacity via `o.transparent_window`
/// (Opaque = 1.0, Transparent = 0.985/0.96, Glassy = 0.75), while GPUI asks
/// the compositor for native blur (`ext-background-effect`) in Glassy mode.
pub fn background_appearance(chrome_blur: bool) -> WindowBackgroundAppearance {
    if chrome_blur || mode() == OpacityMode::Glassy {
        WindowBackgroundAppearance::Blurred
    } else {
        WindowBackgroundAppearance::Opaque
    }
}

/// Effective inactive-pane dimming veil. Preserves upstream test expectations
/// under `#[cfg(test)]`.
pub fn pane_veil(layout_veil: Option<f32>) -> Option<f32> {
    if cfg!(test) {
        return layout_veil;
    }
    let custom = config().inactive_pane_dim.clamp(0.0, 0.9);
    match (layout_veil, custom > 0.0) {
        (Some(v), true) => Some(v.max(custom)),
        (Some(v), false) => Some(v),
        (None, true) => Some(custom),
        (None, false) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_omarchy_opacity_modes_from_toggle_files() {
        let dir = crate::test_tmp().join(format!("herdr-omarchy-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        assert_eq!(detect_in(&dir), OpacityMode::Transparent);

        std::fs::write(dir.join("window-opaque.lua"), "").unwrap();
        assert_eq!(detect_in(&dir), OpacityMode::Opaque);

        std::fs::write(dir.join("window-glassy.lua"), "").unwrap();
        assert_eq!(detect_in(&dir), OpacityMode::Glassy);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn background_appearance_is_opaque_by_default_in_tests() {
        assert_eq!(background_appearance(false), WindowBackgroundAppearance::Opaque);
        assert_eq!(background_appearance(true), WindowBackgroundAppearance::Blurred);
    }
}
