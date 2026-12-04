#ifndef AppVersion
#define AppVersion "0.1.0"
#endif

[Setup]
AppId={{E45DE8C1-572C-4E91-8D49-B21468427A92}
AppName=Nodus
AppVersion={#AppVersion}
AppPublisher=Nodus
SetupIconFile=..\resources\nodus.ico
DefaultDirName={localappdata}\Programs\Nodus
DefaultGroupName=Nodus
UninstallDisplayName=Nodus
UninstallDisplayIcon={app}\nodus.exe
OutputDir=..\dist
OutputBaseFilename=Nodus-Setup-{#AppVersion}
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64
PrivilegesRequired=lowest
CloseApplications=yes
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
VersionInfoVersion={#AppVersion}
VersionInfoProductName=Nodus
VersionInfoDescription=Local-first Markdown notes

[Files]
Source: "..\target\x86_64-pc-windows-msvc\release\nodus.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\x86_64-pc-windows-msvc\release\nodus-updater.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}\licenses"; DestName: "Nodus-MIT.txt"; Flags: ignoreversion
Source: "..\resources\licenses\*"; DestDir: "{app}\licenses"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\Nodus"; Filename: "{app}\nodus.exe"
Name: "{autodesktop}\Nodus"; Filename: "{app}\nodus.exe"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Additional shortcuts:"; Flags: unchecked

[Run]
Filename: "{app}\nodus.exe"; Description: "Launch Nodus"; Flags: postinstall nowait skipifsilent
