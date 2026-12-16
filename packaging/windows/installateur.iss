; Installateur Windows : iscc /DVersion=0.1.0 packaging\windows\installateur.iss
#ifndef Version
  #define Version "0.1.0"
#endif

[Setup]
AppId={{6D0C1D0B-6C6E-4F0E-9B55-3A1F2E7C9A41}
AppName=Papillon PC
AppVersion={#Version}
AppPublisher=Foxy
DefaultDirName={autopf}\Papillon PC
DefaultGroupName=Papillon PC
DisableProgramGroupPage=yes
; Pour l'utilisateur actuel, sans mot de passe d'administrateur
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
LicenseFile=..\..\LICENSE
SetupIconFile=papillon-pc.ico
UninstallDisplayIcon={app}\papillon-pc.exe
UninstallDisplayName=Papillon PC
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
CloseApplications=yes
OutputDir=..\..\dist
OutputBaseFilename=Papillon-PC-{#Version}-Windows

[Languages]
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"

[Tasks]
Name: "bureau"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\..\target\release\papillon-pc.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Papillon PC"; Filename: "{app}\papillon-pc.exe"
Name: "{autodesktop}\Papillon PC"; Filename: "{app}\papillon-pc.exe"; Tasks: bureau

[Run]
Filename: "{app}\papillon-pc.exe"; Description: "{cm:LaunchProgram,Papillon PC}"; Flags: nowait postinstall skipifsilent
; Après une mise à jour lancée par l'appli
Filename: "{app}\papillon-pc.exe"; Flags: nowait; Check: Relance

[Code]
function Relance: Boolean;
begin
  Result := WizardSilent and (ExpandConstant('{param:RELANCE|0}') = '1');
end;
