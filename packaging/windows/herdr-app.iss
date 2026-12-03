; Instalador do herdr-app para Windows (Inno Setup 6).
;
; Compilado pelo workflow windows.yml:
;   ISCC /DMyAppVersion=<versão> /DSourceDir=<pasta do pacote> /O<saída> herdr-app.iss
#ifndef MyAppVersion
  #define MyAppVersion "0.0.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\..\dist\herdr-app"
#endif

[Setup]
; Identifica o programa para atualizações e para o desinstalador: não mudar.
AppId={{8D4F9A21-7C3E-4B18-A5E2-91F0C6B43D7E}
AppName=Herdr
AppVersion={#MyAppVersion}
AppPublisher=Higor Henrique
AppPublisherURL=https://github.com/higorhgon/herdr-app
AppSupportURL=https://github.com/higorhgon/herdr-app/issues
DefaultDirName={autopf}\Herdr
DisableProgramGroupPage=yes
; Em "Arquivos de Programas" por padrão (pede administrador); quem não tem
; permissão, ou prefere, escolhe instalar só para o próprio usuário.
PrivilegesRequired=admin
PrivilegesRequiredOverridesAllowed=dialog
; A pasta de destino é perguntada no assistente.
DisableDirPage=no
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
SetupIconFile=..\..\assets\icons\herdr-app.ico
UninstallDisplayIcon={app}\herdr-app.exe
UninstallDisplayName=Herdr
LicenseFile=..\..\LICENSE
OutputBaseFilename=herdr-app-{#MyAppVersion}-windows-x64-setup

[Languages]
; O assistente abre no idioma do Windows quando houver tradução.
Name: "brazilianportuguese"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
brazilianportuguese.ShortcutsGroup=Atalhos:
brazilianportuguese.StartMenuIcon=Criar um atalho no menu Iniciar
brazilianportuguese.DesktopIcon=Criar um atalho na área de trabalho
brazilianportuguese.LaunchAfter=Abrir o Herdr
english.ShortcutsGroup=Shortcuts:
english.StartMenuIcon=Create a Start menu shortcut
english.DesktopIcon=Create a desktop shortcut
english.LaunchAfter=Launch Herdr

[Tasks]
Name: "startmenuicon"; Description: "{cm:StartMenuIcon}"; GroupDescription: "{cm:ShortcutsGroup}"
Name: "desktopicon"; Description: "{cm:DesktopIcon}"; GroupDescription: "{cm:ShortcutsGroup}"

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\Herdr"; Filename: "{app}\herdr-app.exe"; Tasks: startmenuicon
Name: "{autodesktop}\Herdr"; Filename: "{app}\herdr-app.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\herdr-app.exe"; Description: "{cm:LaunchAfter}"; Flags: nowait postinstall skipifsilent
