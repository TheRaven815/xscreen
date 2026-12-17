#ifndef AppVersion
  #define AppVersion "0.3.4"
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
AppName=XScreen
AppVersion={#AppVersion}
AppVerName=XScreen {#AppVersion}
AppPublisher=XScreen
AppPublisherURL=https://github.com/TheRaven815/xscreen
AppSupportURL=https://github.com/TheRaven815/xscreen/issues
AppUpdatesURL=https://github.com/TheRaven815/xscreen/releases
DefaultDirName={autopf}\XScreen
DisableDirPage=no
DisableReadyPage=yes
DefaultGroupName=XScreen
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
UninstallDisplayIcon={app}\XScreen.exe
UninstallDisplayName=XScreen
VersionInfoVersion={#AppVersion}.0
VersionInfoProductVersion={#AppVersion}.0
VersionInfoProductTextVersion={#AppVersion}
VersionInfoProductName=XScreen
VersionInfoDescription=XScreen Setup
Compression=lzma2/ultra64
SolidCompression=yes
WizardSizePercent=100
#if Ver >= EncodeVer(6, 6, 0)
WizardStyle=modern dynamic windows11
WizardSmallImageFileDynamicDark=..\assets\xscreen.png
#else
WizardStyle=modern
#endif
#if Ver >= EncodeVer(6, 5, 2)
WizardSmallImageFile=..\assets\xscreen.png
#endif
OutputDir={#OutputDirPath}
OutputBaseFilename={#OutputBase}

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "turkish"; MessagesFile: "compiler:Languages\Turkish.isl"

[Messages]
english.SetupWindowTitle=XScreen Setup
turkish.SetupWindowTitle=XScreen kurulumu
WizardSelectDir=XScreen {#AppVersion}
english.SelectDirDesc=Install for the current user
turkish.SelectDirDesc=Yalnızca sizin için kurulacak
english.SelectDirBrowseLabel=Installation folder
turkish.SelectDirBrowseLabel=Kurulum klasörü
english.DiskSpaceMBLabel=Space required: [mb] MB
turkish.DiskSpaceMBLabel=Gerekli alan: [mb] MB
english.FinishedHeadingLabel=Installation complete
turkish.FinishedHeadingLabel=Kurulum tamamlandı
english.FinishedLabel=You can open XScreen from the Start menu.
turkish.FinishedLabel=XScreen’i Başlat menüsünden açabilirsiniz.
english.ClickFinish=
turkish.ClickFinish=

[CustomMessages]
english.AllUsers=Install for all users
turkish.AllUsers=Tüm kullanıcılar için kurulacak
english.Options=Options
turkish.Options=Seçenekler
english.DesktopTask=Create a &desktop shortcut
turkish.DesktopTask=&Masaüstünde kısayol oluştur
english.AutostartTask=Start XScreen when I sign in to &Windows
turkish.AutostartTask=&Windows’ta oturum açtığımda XScreen’i başlat
english.LaunchProgram=Open %1
turkish.LaunchProgram=%1’i aç

[Tasks]
Name: "desktopicon"; Description: "{cm:DesktopTask}"; GroupDescription: "{cm:Options}"; Flags: unchecked
Name: "autostart"; Description: "{cm:AutostartTask}"; GroupDescription: "{cm:Options}"; Flags: unchecked checkedonce

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; DestName: "XScreen.exe"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\XScreen"; Filename: "{app}\XScreen.exe"
Name: "{autodesktop}\XScreen"; Filename: "{app}\XScreen.exe"; Tasks: desktopicon

[Run]
; Target the account that launched Setup, even when UAC uses a different administrator.
Filename: "{sys}\reg.exe"; Parameters: "add ""HKCU\Software\Microsoft\Windows\CurrentVersion\Run"" /v XScreen /t REG_SZ /d ""\""{app}\XScreen.exe\"" --autostart"" /f"; Tasks: autostart; Flags: runhidden runasoriginaluser; Check: not IsUpdateRelaunch
Filename: "{app}\XScreen.exe"; Description: "{cm:LaunchProgram,XScreen}"; Flags: nowait postinstall skipifsilent runasoriginaluser
Filename: "{app}\XScreen.exe"; Parameters: "--xscreen-cleanup-update {code:GetStageParam}"; Flags: nowait runasoriginaluser; Check: IsUpdateRelaunch

[Code]
procedure InitializeWizard;
var
  OptionsTop, Margin: Integer;
begin
  if WizardSilent then Exit;
  if IsAdminInstallMode then
    PageFromID(wpSelectDir).Description := CustomMessage('AllUsers');

  with WizardForm do
  begin
    ClientHeight := ClientHeight - ScaleY(44);
    Margin := InnerNotebook.Left;
    WizardSmallBitmapImage.Left := Margin;
    PageNameLabel.Left := Margin + WizardSmallBitmapImage.Width + ScaleX(12);
    PageNameLabel.Width := ClientWidth - PageNameLabel.Left - Margin;
    PageDescriptionLabel.Left := PageNameLabel.Left;
    PageDescriptionLabel.Width := PageNameLabel.Width;
    SelectDirBitmapImage.Visible := False;
    SelectDirLabel.Visible := False;
    SelectDirBrowseLabel.Top := ScaleY(4);
    SelectDirBrowseLabel.Font.Style := [fsBold];
    DirEdit.Top := SelectDirBrowseLabel.Top + SelectDirBrowseLabel.Height + ScaleY(6);
    DirBrowseButton.Top := DirEdit.Top + (DirEdit.Height - DirBrowseButton.Height) div 2;

    OptionsTop := DirEdit.Top + DirEdit.Height + ScaleY(18);
    TasksList.Parent := SelectDirPage;
    TasksList.SetBounds(DirEdit.Left, OptionsTop, SelectDirPage.Width,
      DiskSpaceLabel.Top - OptionsTop - ScaleY(6));

    { Use the same square mark on the final page instead of the stock sidebar. }
    WizardBitmapImage2.Visible := False;
    FinishedHeadingLabel.Left := Margin;
    FinishedHeadingLabel.Width := InnerNotebook.Width;
    FinishedHeadingLabel.Top := ScaleY(88);
    FinishedLabel.Left := Margin;
    FinishedLabel.Width := InnerNotebook.Width;
    FinishedLabel.Top := FinishedHeadingLabel.Top + FinishedHeadingLabel.Height;
    RunList.Left := Margin;
    RunList.Width := InnerNotebook.Width;
    YesRadio.Left := Margin;
    NoRadio.Left := Margin;
  end;
end;

function ShouldSkipPage(PageID: Integer): Boolean;
begin
  { Inno populates TasksList only when entering wpSelectTasks. Pass through it
    once before showing the folder page, retaining previous and /TASKS choices. }
  Result := not WizardSilent and
    (((PageID = wpSelectDir) and (WizardForm.TasksList.Items.Count = 0)) or
     ((PageID = wpSelectTasks) and (WizardForm.CurPageID = wpSelectDir)));
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if WizardSilent then Exit;
  case CurPageID of
    wpSelectTasks: WizardForm.BackButton.OnClick(WizardForm.BackButton);
    wpSelectDir:
      begin
        WizardForm.NextButton.Caption := SetupMessage(msgButtonInstall);
        WizardForm.ActiveControl := WizardForm.NextButton;
      end;
    wpFinished:
      begin
        WizardForm.WizardSmallBitmapImage.Parent := WizardForm.FinishedPage;
        WizardForm.WizardSmallBitmapImage.Top := ScaleY(24);
      end;
  end;
end;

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
    if RegQueryStringValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'XScreen', RunValue) then
    begin
      AppExe := Lowercase(ExpandConstant('{app}\XScreen.exe'));
      if Pos(AppExe, Lowercase(RunValue)) > 0 then
        RegDeleteValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'XScreen');
    end;
  end;
end;
