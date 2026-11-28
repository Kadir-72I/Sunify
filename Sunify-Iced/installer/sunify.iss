[Setup]
AppId={{8D62B7A1-4F2A-4D5D-9E41-7C3F6B4E210A}
AppName=Sunify
AppVersion=3.0.0
AppPublisher=Sunify
DefaultDirName={localappdata}\Programs\Sunify
DefaultGroupName=Sunify
PrivilegesRequired=lowest
AllowNoIcons=yes
SetupIconFile=..\assets\sunify.ico
UninstallDisplayIcon={app}\Sunify.exe
OutputDir=..\dist
OutputBaseFilename=Sunify-Setup-3.0.0
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
DisableProgramGroupPage=yes

[Languages]
Name: "turkish"; MessagesFile: "compiler:Languages\Turkish.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Masaüstü kısayolu oluştur"; GroupDescription: "Ek simgeler:"

[Files]
Source: "..\target\release\sunify.exe"; DestDir: "{app}"; DestName: "Sunify.exe"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Sunify"; Filename: "{app}\Sunify.exe"
Name: "{autodesktop}\Sunify"; Filename: "{app}\Sunify.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Classes\sunify"; ValueType: string; ValueData: "URL:Sunify Protocol"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\sunify"; ValueName: "URL Protocol"; ValueType: string; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\sunify\DefaultIcon"; ValueType: string; ValueData: """{app}\Sunify.exe"",0"
Root: HKCU; Subkey: "Software\Classes\sunify\shell\open\command"; ValueType: string; ValueData: """{app}\Sunify.exe"" ""%1"""

[Run]
Filename: "{app}\Sunify.exe"; Description: "Sunify'ı başlat"; Flags: nowait postinstall skipifsilent
