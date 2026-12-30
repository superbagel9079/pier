; Pier's installer (Inno Setup 6.7), built on GitHub by .github/workflows/release.yml:
;   iscc /DVersion=0.1.0 installer\pier.iss   ->   target\installer\pier-setup.exe
; For one's own account, without an administrator. Removing Pier leaves its settings and conversations.

#ifndef Version
  #error Give the version: iscc /DVersion=0.1.0 installer\pier.iss
#endif

[Setup]
; Never changes: it is how a new version finds the one it replaces.
AppId={{7C1B7B52-0C5E-4C7E-9B0F-3D6B0C1E8A94}
AppName=Pier
AppVersion={#Version}
AppVerName=Pier {#Version}
AppPublisher=superbagel9079
AppPublisherURL=https://github.com/superbagel9079/pier
AppSupportURL=https://github.com/superbagel9079/pier/issues
VersionInfoVersion={#Version}
SourceDir=..
OutputDir=target\installer
OutputBaseFilename=pier-setup
PrivilegesRequired=lowest
DefaultDirName={autopf}\Pier
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
SetupIconFile=assets\pier.ico
UninstallDisplayName=Pier
UninstallDisplayIcon={app}\pier.exe
WizardStyle=modern dynamic
Compression=lzma2/max
SolidCompression=yes

[Tasks]
Name: desktop; Description: "Put Pier on the desktop"; Flags: unchecked

[Files]
Source: "target\release\pier.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "LICENSE"; DestDir: "{app}"; DestName: "license.txt"; Flags: ignoreversion
Source: "target\installer\third-party.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Pier"; Filename: "{app}\pier.exe"
Name: "{autodesktop}\Pier"; Filename: "{app}\pier.exe"; Tasks: desktop

[Run]
Filename: "{app}\pier.exe"; Description: "Start Pier"; Flags: nowait postinstall skipifsilent
