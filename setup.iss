#ifndef AppVersion
  #error Pass /DAppVersion from build_windows.ps1
#endif
[Setup]
AppId=Lunavo
SetupIconFile=assets\lunavo.ico
AppName=Lunavo
AppVersion={#AppVersion}
VersionInfoVersion={#AppVersion}.0
DefaultDirName={localappdata}\Programs\Lunavo
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DisableProgramGroupPage=yes
AllowNoIcons=yes
UninstallDisplayIcon={app}\lunavo.exe
OutputDir=target
OutputBaseFilename=setup
Compression=lzma2/fast
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "target\release\lunavo.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "target\release\libmpv-2.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "assets\style\LICENSE-LunavoSymbols.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Lunavo"; Filename: "{app}\lunavo.exe"
Name: "{autodesktop}\Lunavo"; Filename: "{app}\lunavo.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\lunavo.exe"; Description: "{cm:LaunchProgram,Lunavo}"; Flags: nowait postinstall skipifsilent
