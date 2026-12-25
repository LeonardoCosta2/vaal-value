#ifndef MyAppVersion
#define MyAppVersion "0.1.58"
#endif
[Setup]
AppId={{7A1B2C3D-4E5F-4A6B-8C9D-0E1F2A3B4C5D}
AppName=Vaal Value
AppVersion={#MyAppVersion}
AppPublisher=Leonardo Costa
DefaultDirName={autopf}\Vaal Value
DefaultGroupName=Vaal Value
OutputBaseFilename=VaalValue-Setup-{#MyAppVersion}
Compression=lzma2/fast
SolidCompression=yes
WizardStyle=modern
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\vaal-value.exe,0
UninstallDisplayName=Vaal Value

[Files]
Source: "..\target\release\vaal-value.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\icon.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\icon.png"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\cast-on-critical.png"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Vaal Value"; Filename: "{app}\vaal-value.exe"; IconFilename: "{app}\vaal-value.exe"; IconIndex: 0
Name: "{autodesktop}\Vaal Value"; Filename: "{app}\vaal-value.exe"; IconFilename: "{app}\vaal-value.exe"; IconIndex: 0; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Run]
Filename: "{app}\vaal-value.exe"; Description: "Launch Vaal Value"; Flags: nowait postinstall skipifsilent
