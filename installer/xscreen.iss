#ifndef AppVersion
  #define AppVersion "0.3.1"
#endif
#ifndef SourceExe
  #define SourceExe "..\target\x86_64-pc-windows-msvc\release\xscreen.exe"
#endif
#ifndef OutputBase
  #define OutputBase "xscreen-windows-x64-setup"
#endif
#ifndef OutputDirPath
  #define OutputDirPath "..\dist\release"
#endif

[Setup]
AppId={{7C6E9F2B-3D4A-4A5E-9B81-4F2C8E1D6A03}
AppName=xscreen
AppVersion={#AppVersion}
AppVerName=xscreen {#AppVersion}
AppPublisher=xscreen
AppPublisherURL=https://github.com/TheRaven815/xscreen
AppSupportURL=https://github.com/TheRaven815/xscreen/issues
AppUpdatesURL=https://github.com/TheRaven815/xscreen/releases
DefaultDirName={autopf}\xscreen
DefaultGroupName=xscreen
DisableProgramGroupPage=yes
AllowNoIcons=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
UsePreviousAppDir=yes
UsePreviousTasks=yes
UsePreviousLanguage=yes
ShowLanguageDialog=auto
CloseApplications=yes
CloseApplicationsFilter=*.exe
RestartApplications=no
SetupIconFile=..\assets\xscreen.ico
UninstallDisplayIcon={app}\xscreen.exe
UninstallDisplayName=xscreen
VersionInfoVersion={#AppVersion}.0
VersionInfoProductVersion={#AppVersion}.0
VersionInfoProductTextVersion={#AppVersion}
VersionInfoProductName=XScreen
VersionInfoDescription=xscreen Setup
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
OutputDir={#OutputDirPath}
OutputBaseFilename={#OutputBase}

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "turkish"; MessagesFile: "compiler:Languages\Turkish.isl"

[CustomMessages]
english.AutostartTask=Start xscreen automatically when Windows starts
turkish.AutostartTask=Windows başladığında xscreen'i otomatik başlat

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "autostart"; Description: "{cm:AutostartTask}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked; Check: not IsAdminInstallMode

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; DestName: "xscreen.exe"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\xscreen"; Filename: "{app}\xscreen.exe"
Name: "{autodesktop}\xscreen"; Filename: "{app}\xscreen.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "xscreen"; ValueData: """{app}\xscreen.exe"" --autostart"; Flags: uninsdeletevalue; Tasks: autostart; Check: not IsAdminInstallMode

[Run]
Filename: "{app}\xscreen.exe"; Description: "{cm:LaunchProgram,xscreen}"; Flags: nowait postinstall skipifsilent runasoriginaluser
Filename: "{app}\xscreen.exe"; Parameters: "--xscreen-cleanup-update {code:GetStageParam}"; Flags: nowait runasoriginaluser; Check: IsUpdateRelaunch

[Code]
function IsAsciiAlphaNum(C: Char): Boolean;
begin
  Result := ((C >= '0') and (C <= '9')) or
            ((C >= 'A') and (C <= 'Z')) or
            ((C >= 'a') and (C <= 'z'));
end;

function GetStageParam(Default: String): String;
var
  Raw: String;
  Prefix: String;
  I: Integer;
begin
  Result := '';
  Raw := ExpandConstant('{param:XSCREEN_STAGE|}');
  Prefix := '.xscreen-update-';
  if Length(Raw) <> Length(Prefix) + 12 then
    Exit;
  if Copy(Raw, 1, Length(Prefix)) <> Prefix then
    Exit;
  for I := Length(Prefix) + 1 to Length(Raw) do
  begin
    if not IsAsciiAlphaNum(Raw[I]) then
      Exit;
  end;
  Result := Raw;
end;

function IsUpdateRelaunch: Boolean;
begin
  Result := GetStageParam('') <> '';
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  RunValue: String;
  AppExe: String;
begin
  if CurUninstallStep = usPostUninstall then
  begin
    if RegQueryStringValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'xscreen', RunValue) then
    begin
      AppExe := Lowercase(ExpandConstant('{app}\xscreen.exe'));
      if Pos(AppExe, Lowercase(RunValue)) > 0 then
        RegDeleteValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'xscreen');
    end;
  end;
end;
