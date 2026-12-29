#define Version "1.1.0"
#define RunKey "Software\Microsoft\Windows\CurrentVersion\Run"

[Setup]
AppId=NicoDra.Vigia
AppName=Vigía
AppVersion={#Version}
AppPublisher=NicoDra
AppPublisherURL=https://github.com/NicoDra/Vigia
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DefaultDirName={localappdata}\Programs\Vigia
DisableProgramGroupPage=yes
SetupIconFile=brand\vigia\icons\vigia.ico
UninstallDisplayIcon={app}\Vigia.exe
OutputDir=target\v{#Version}
OutputBaseFilename=Vigia-Setup-{#Version}
WizardStyle=modern
RestartApplications=no

[Languages]
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"

[Tasks]
Name: "desktop"; Description: "Crear un acceso directo en el escritorio"; Flags: unchecked
Name: "startup"; Description: "Iniciar Vigía con Windows"; Flags: unchecked; Check: not IsUpgrade
Name: "codex"; Description: "OpenAI · Descargar Codex CLI (413 MB)"; GroupDescription: "Herramientas opcionales de los proveedores:"; Flags: unchecked
Name: "agy"; Description: "Google · Descargar Antigravity CLI (335 MB)"; GroupDescription: "Herramientas opcionales de los proveedores:"; Flags: unchecked

[Files]
Source: "target\release\vigia.exe"; DestDir: "{app}"; DestName: "Vigia.exe"; Flags: ignoreversion
Source: "https://github.com/openai/codex/releases/download/rust-v0.180.0/codex-x86_64-pc-windows-msvc.exe"; DestName: "codex.exe"; DestDir: "{app}"; Tasks: codex; ExternalSize: 412357936; Hash: "1ced3037c27ab68bd7e53e7ef5801293fea743ec7474b6318d2788c8d0bbf9a2"; Flags: external download ignoreversion
Source: "https://storage.googleapis.com/antigravity-public/antigravity-cli/1.6.5-6320729260687360/windows-x64/cli_windows_x64.exe"; DestName: "agy.exe"; DestDir: "{app}"; Tasks: agy; ExternalSize: 334714944; Hash: "65be95b087d25a79a05454a0ecf20c55f17268f162f95f908ce926acc3379954"; Flags: external download ignoreversion

[Icons]
Name: "{userprograms}\Vigía"; Filename: "{app}\Vigia.exe"
Name: "{userdesktop}\Vigía"; Filename: "{app}\Vigia.exe"; Tasks: desktop

[Registry]
Root: HKCU; Subkey: "{#RunKey}"; ValueType: string; ValueName: "Vigia"; ValueData: """{app}\Vigia.exe"" --tray"; Tasks: startup

[Run]
Filename: "{app}\Vigia.exe"; Description: "Abrir Vigía"; Flags: postinstall nowait skipifsilent

[Code]
function IsUpgrade: Boolean;
begin
  Result := RegKeyExists(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\NicoDra.Vigia_is1');
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Command: String;
begin
  if (Step = usUninstall) and RegQueryStringValue(HKCU, '{#RunKey}', 'Vigia', Command) then
    if CompareText(Command, ExpandConstant('"{app}\Vigia.exe" --tray')) = 0 then
      RegDeleteValue(HKCU, '{#RunKey}', 'Vigia');
end;
