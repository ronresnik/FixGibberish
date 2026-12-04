; Inno Setup script for GibberishFix (per-user install, no admin rights needed).
;   iscc /DAppVersion=0.1.0 /DSourceDir=..\..\dist\windows packaging\windows\gibberishfix.iss

#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\..\dist\windows"
#endif

[Setup]
AppId={{6B1E2D4C-6F1A-4F57-9C1E-4C46584658AA}
AppName=GibberishFix
AppVersion={#AppVersion}
AppPublisher=Ron Resnik
AppPublisherURL=https://ronresnik.github.io/GibberishFix/
AppSupportURL=https://github.com/ronresnik/GibberishFix/issues
AppCopyright=Copyright (c) 2026 Ron Resnik
LicenseFile={#SourceDir}\LICENSE.md
DefaultDirName={localappdata}\Programs\GibberishFix
DefaultGroupName=GibberishFix
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir={#SourceDir}
OutputBaseFilename=GibberishFix-Windows-Setup
SetupIconFile={#SourceDir}\gibberishfix.ico
UninstallDisplayIcon={app}\gibberishfix.ico
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible arm64
ArchitecturesInstallIn64BitMode=x64compatible arm64
CloseApplications=yes

[Files]
Source: "{#SourceDir}\gibberishfix.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\gibberishfix.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\LICENSE.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\THIRD_PARTY_LICENSES.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\GibberishFix"; Filename: "{app}\gibberishfix.exe"; IconFilename: "{app}\gibberishfix.ico"

[Tasks]
Name: "autostart"; Description: "Start GibberishFix when I sign in"; Flags: checkedonce

[Registry]
; gibberishfix:// URL scheme (also re-registered by the app on start).
Root: HKCU; Subkey: "Software\Classes\gibberishfix"; ValueType: string; ValueData: "URL:GibberishFix"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\gibberishfix"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\gibberishfix\shell\open\command"; ValueType: string; ValueData: """{app}\gibberishfix.exe"" ""%1"""
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "GibberishFix"; ValueData: """{app}\gibberishfix.exe"""; Tasks: autostart; Flags: uninsdeletevalue

[Run]
Filename: "{app}\gibberishfix.exe"; Description: "Start GibberishFix"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "taskkill"; Parameters: "/IM gibberishfix.exe /F"; Flags: runhidden; RunOnceId: "StopGibberishFix"

[UninstallDelete]
Type: filesandordirs; Name: "{userappdata}\GibberishFix"
