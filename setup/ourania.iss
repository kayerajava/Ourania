; Makes the installer for Windows with Inno Setup 6:
;   iscc /DVersion=0.1.0 setup\ourania.iss
; It installs for one user, so Windows asks for no administrator.

#ifndef Version
  #error Give the version with /DVersion=
#endif

[Setup]
AppId={{6F0C1B0E-3C57-4E0B-9D0B-7A2C5B1E9F43}
AppName=Ourania
AppVersion={#Version}
AppPublisher=Kayera
AppPublisherURL=https://github.com/kayerajava/Ourania
VersionInfoVersion={#Version}
DefaultDirName={autopf}\Ourania
PrivilegesRequired=lowest
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
SetupIconFile=..\assets\ourania.ico
UninstallDisplayIcon={app}\Ourania.exe
UninstallDisplayName=Ourania
WizardStyle=modern
Compression=lzma2/ultra64
SolidCompression=yes
CloseApplications=yes
RestartApplications=no
OutputDir=..\target\setup
OutputBaseFilename=Ourania-{#Version}-setup

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "tr"; MessagesFile: "compiler:Languages\Turkish.isl"

[CustomMessages]
en.Menu=Add "Open with Ourania" to the right-click menu of files and folders
tr.Menu=Dosya ve klasörlerin sağ tık menüsüne "Ourania ile aç" ekle
en.Open=Open with Ourania
tr.Open=Ourania ile aç

[Tasks]
Name: "desktop"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked
Name: "menu"; Description: "{cm:Menu}"

[Files]
Source: "..\target\release\ourania.exe"; DestDir: "{app}"; DestName: "Ourania.exe"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\assets\fonts\OFL.txt"; DestDir: "{app}"; DestName: "Inter-OFL.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Ourania"; Filename: "{app}\Ourania.exe"
Name: "{autodesktop}\Ourania"; Filename: "{app}\Ourania.exe"; Tasks: desktop

[Registry]
Root: HKA; Subkey: "Software\Classes\*\shell\Ourania"; ValueType: string; ValueData: "{cm:Open}"; Flags: uninsdeletekey; Tasks: menu
Root: HKA; Subkey: "Software\Classes\*\shell\Ourania"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\Ourania.exe"; Tasks: menu
Root: HKA; Subkey: "Software\Classes\*\shell\Ourania\command"; ValueType: string; ValueData: """{app}\Ourania.exe"" ""%1"""; Tasks: menu
Root: HKA; Subkey: "Software\Classes\Directory\shell\Ourania"; ValueType: string; ValueData: "{cm:Open}"; Flags: uninsdeletekey; Tasks: menu
Root: HKA; Subkey: "Software\Classes\Directory\shell\Ourania"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\Ourania.exe"; Tasks: menu
Root: HKA; Subkey: "Software\Classes\Directory\shell\Ourania\command"; ValueType: string; ValueData: """{app}\Ourania.exe"" ""%1"""; Tasks: menu

[Run]
Filename: "{app}\Ourania.exe"; Description: "{cm:LaunchProgram,Ourania}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{app}\Ourania.exe"; Parameters: "--forget-claude"; Flags: runhidden waituntilterminated; RunOnceId: "ForgetClaude"
