#define AppVersion GetEnv("APP_VERSION")

[Setup]
AppId={{B3A1C0DE-6F0D-4E0C-9C55-5A1D6B0F7E21}
AppName=GhostFolderX
AppVersion={#AppVersion}
AppPublisher=TitouanRoger
AppPublisherURL=https://github.com/TitouanRoger/GhostFolderX
AppSupportURL=https://github.com/TitouanRoger/GhostFolderX/issues
DefaultDirName={autopf}\GhostFolderX
DefaultGroupName=GhostFolderX
OutputDir=..\dist
OutputBaseFilename=GhostFolderX-Setup
SetupIconFile=..\assets\logo.ico
WizardImageFile=wizard.bmp
WizardSmallImageFile=wizard-small.bmp
UninstallDisplayIcon={app}\GhostFolderX.exe
Compression=lzma2
SolidCompression=yes
PrivilegesRequired=admin
ArchitecturesInstallIn64BitMode=x64compatible
WizardStyle=modern
CloseApplications=yes

[Languages]
Name: "french"; MessagesFile: "compiler:Languages\French.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\dist\GhostFolderX.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\GhostFolderX"; Filename: "{app}\GhostFolderX.exe"
Name: "{autodesktop}\GhostFolderX"; Filename: "{app}\GhostFolderX.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\GhostFolderX.exe"; Description: "{cm:LaunchProgram,GhostFolderX}"; Flags: nowait postinstall skipifsilent
