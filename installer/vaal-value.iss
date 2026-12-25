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
UninstallDisplayIcon={app}\vaal-value-icon-{#MyAppVersion}.ico
UninstallDisplayName=Vaal Value

[InstallDelete]
; Old versioned icon files go before the new one lands, so the
; Start menu shortcut never points at a stale cached path.
Type: files; Name: "{app}\vaal-value-icon-*.ico"
; Pre-0.2.7 exe name: Task Manager must show only Vaal Value.
Type: files; Name: "{app}\vaal-value.exe"

[Files]
Source: "..\target\release\vaal-value.exe"; DestDir: "{app}"; DestName: "Vaal Value.exe"; Flags: ignoreversion
; Versioned icon filename (Leonardo: icon still small/unfilled
; after update): Windows caches shortcut icons by path, and the
; exe path never changes across updates, so Explorer kept
; serving the old padded icon. A new icon path every version
; busts that cache for Start menu, desktop and Control Panel.
Source: "..\assets\icon.ico"; DestDir: "{app}"; DestName: "vaal-value-icon-{#MyAppVersion}.ico"; Flags: ignoreversion
Source: "..\assets\icon.png"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\cast-on-critical.png"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Vaal Value"; Filename: "{app}\Vaal Value.exe"; IconFilename: "{app}\vaal-value-icon-{#MyAppVersion}.ico"; IconIndex: 0
Name: "{autodesktop}\Vaal Value"; Filename: "{app}\Vaal Value.exe"; IconFilename: "{app}\vaal-value-icon-{#MyAppVersion}.ico"; IconIndex: 0; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Run]
Filename: "{app}\Vaal Value.exe"; Description: "Launch Vaal Value"; Flags: nowait postinstall skipifsilent

[Code]
// Tell Explorer associations/icons changed so it drops cached
// icons for this app instead of serving the pre-update one.
procedure SHChangeNotify(wEventId: Integer; uFlags: Cardinal;
  dwItem1: Integer; dwItem2: Integer);
  external 'SHChangeNotify@shell32.dll stdcall';

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
    SHChangeNotify($08000000, 0, 0, 0); // SHCNE_ASSOCCHANGED
end;
