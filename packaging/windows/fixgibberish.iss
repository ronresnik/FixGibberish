; Inno Setup script for FixGibberish (per-user install, no admin rights needed).
;   iscc /DAppVersion=0.1.0 /DSourceDir=..\..\dist\windows packaging\windows\fixgibberish.iss

#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\..\dist\windows"
#endif

[Setup]
AppId={{6B1E2D4C-6F1A-4F57-9C1E-4C46584658AA}
AppName=FixGibberish
AppVersion={#AppVersion}
AppPublisher=Ron Resnik
AppPublisherURL=https://ronresnik.github.io/FixGibberish/
AppSupportURL=https://github.com/ronresnik/FixGibberish/issues
AppCopyright=Copyright (c) 2026 Ron Resnik
LicenseFile={#SourceDir}\LICENSE.md
DefaultDirName={localappdata}\Programs\FixGibberish
DefaultGroupName=FixGibberish
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir={#SourceDir}
OutputBaseFilename=FixGibberish-Windows-Setup
SetupIconFile={#SourceDir}\fixgibberish.ico
UninstallDisplayIcon={app}\fixgibberish.ico
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible arm64
ArchitecturesInstallIn64BitMode=x64compatible arm64
CloseApplications=yes

[Files]
Source: "{#SourceDir}\fixgibberish.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\fixgibberish.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\LICENSE.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\THIRD_PARTY_LICENSES.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\README.txt"; DestDir: "{app}"; Flags: ignoreversion isreadme

[Icons]
Name: "{userprograms}\FixGibberish"; Filename: "{app}\fixgibberish.exe"; IconFilename: "{app}\fixgibberish.ico"
Name: "{userprograms}\FixGibberish Read Me"; Filename: "{app}\README.txt"

[Tasks]
Name: "autostart"; Description: "Start FixGibberish when I sign in"; Flags: checkedonce

[Registry]
; fixgibberish:// URL scheme (also re-registered by the app on start).
Root: HKCU; Subkey: "Software\Classes\fixgibberish"; ValueType: string; ValueData: "URL:FixGibberish"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\fixgibberish"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\fixgibberish\shell\open\command"; ValueType: string; ValueData: """{app}\fixgibberish.exe"" ""%1"""
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "FixGibberish"; ValueData: """{app}\fixgibberish.exe"""; Tasks: autostart; Flags: uninsdeletevalue

[Run]
Filename: "{app}\README.txt"; Description: "Show the Read Me"; Flags: postinstall shellexec skipifsilent unchecked
Filename: "{app}\fixgibberish.exe"; Description: "Start FixGibberish"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "taskkill"; Parameters: "/IM fixgibberish.exe /F"; Flags: runhidden; RunOnceId: "StopFixGibberish"

[UninstallDelete]
Type: filesandordirs; Name: "{userappdata}\FixGibberish"
