; The installer for one CPU. scripts/package_windows.py runs Inno Setup with
; Version, Title, Numbers, Arch, Source, Output and Name. See docs/packaging.md.
#if Arch == "aarch64"
  #define Cpu "arm64"
#else
  #define Cpu "x64compatible"
#endif

[Setup]
; Never change the ID. Windows and WinGet find the installed version by it.
AppId={{DCA74AF4-CFF6-488B-89F2-D17AF5AC402B}
AppName=GladTerm
AppVersion={#Version}
AppVerName={#Title}
AppPublisher=Tom Chen & GladTerm contributors
AppPublisherURL=https://gladterm.com
AppSupportURL=https://github.com/gladoffice/gladterm/issues
AppUpdatesURL=https://github.com/gladoffice/gladterm/releases
VersionInfoVersion={#Numbers}
VersionInfoProductTextVersion={#Version}
; Only this user, without administrator rights.
PrivilegesRequired=lowest
DefaultDirName={autopf}\GladTerm
DisableProgramGroupPage=yes
ArchitecturesAllowed={#Cpu}
ArchitecturesInstallIn64BitMode={#Cpu}
; The first Windows with pseudoconsoles, which terminals need.
MinVersion=10.0.17763
; Inno Setup would end the session service without a question. The code below
; asks and can replace programs that keep running.
CloseApplications=no
ChangesEnvironment=yes
ShowLanguageDialog=no
; The log of 1.0.0-alpha.1 deletes files of the user by a wildcard. Every version
; installs the same files. Delete a file that a later one drops in the code below.
UninstallLogMode=overwrite
WizardStyle=modern dynamic
SetupIconFile={#SourcePath}gladterm.ico
WizardSmallImageFile={#SourcePath}wizard.png
UninstallDisplayIcon={app}\gladterm-ui.exe
UninstallDisplayName=GladTerm
SourceDir={#Source}
OutputDir={#Output}
OutputBaseFilename={#Name}
Compression=lzma2/max
SolidCompression=yes

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl,{#SourcePath}en.isl"
Name: "zhcn"; MessagesFile: "compiler:Default.isl,{#SourcePath}en.isl,{#SourcePath}zh-CN.isl"
Name: "zhtw"; MessagesFile: "compiler:Default.isl,{#SourcePath}en.isl,{#SourcePath}zh-TW.isl"

[LangOptions]
; Setup takes Segoe UI if Windows does not have one of these fonts.
zhcn.LanguageName=简体中文
zhcn.LanguageID=$0804
zhcn.DialogFontName=Microsoft YaHei UI
zhcn.WelcomeFontName=Microsoft YaHei UI
zhtw.LanguageName=繁體中文
zhtw.LanguageID=$0404
zhtw.DialogFontName=Microsoft JhengHei UI
zhtw.WelcomeFontName=Microsoft JhengHei UI

[Tasks]
Name: "path"; Description: "{cm:PathTask}"
Name: "folder"; Description: "{cm:FolderTask}"; Flags: unchecked

[Files]
Source: "*"; Excludes: "\gladterm-ffmpeg.exe,\7z.exe,\7z.dll"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs; BeforeInstall: MakeWay
; The code below removes these three.
Source: "gladterm-ffmpeg.exe"; DestDir: "{app}"; Flags: ignoreversion uninsneveruninstall skipifsourcedoesntexist; Check: MayReplaceFfmpeg; BeforeInstall: MakeWay; AfterInstall: NoteFfmpeg
Source: "7z.exe"; DestDir: "{app}"; Flags: ignoreversion uninsneveruninstall; Check: MayReplaceSevenZip; BeforeInstall: MakeWay; AfterInstall: NoteSevenZip
Source: "7z.dll"; DestDir: "{app}"; Flags: ignoreversion uninsneveruninstall; Check: MayReplaceSevenZip; BeforeInstall: MakeWay; AfterInstall: NoteSevenZip

[Icons]
; Windows shows notifications under the name of a shortcut with this ID.
Name: "{autoprograms}\GladTerm"; Filename: "{app}\gladterm-start.exe"; WorkingDir: "{%USERPROFILE}"; AppUserModelID: "gladterm"

[Registry]
; The desktop adds this key before its first notification.
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\gladterm"; ValueType: none; Flags: dontcreatekey uninsdeletekey
; Explorer lists GladTerm under Open with for every file. Without a list of
; types, nothing here makes it the default.
#define App "Software\Classes\Applications\gladterm-start.exe"
Root: HKCU; Subkey: "{#App}"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "GladTerm"; Flags: uninsdeletekey
Root: HKCU; Subkey: "{#App}\shell\open\command"; ValueType: string; ValueData: """{app}\gladterm-start.exe"" ""%1"""
; The dot keeps the last backslash of a drive away from the quote.
#dim Kinds[3]
#define Kinds[0] "Directory"
#define Kinds[1] "Directory\Background"
#define Kinds[2] "Drive"
#define I
#sub FolderEntry
  #define Key "Software\Classes\" + Kinds[I] + "\shell\GladTerm"
Root: HKCU; Subkey: "{#Key}"; ValueType: none; Flags: deletekey; Tasks: not folder; Check: IsOurMenu('{#Key}')
; The command comes first. It makes the entry ours, and the rest follows. The code
; below removes the entry, if it is still ours.
Root: HKCU; Subkey: "{#Key}\command"; ValueType: string; ValueData: """{app}\gladterm-start.exe"" open --cd ""%V\."""; Tasks: folder; Check: MayAddMenu('{#Key}')
Root: HKCU; Subkey: "{#Key}"; ValueType: string; ValueData: "{cm:OpenFolder}"; Tasks: folder; Check: IsOurMenu('{#Key}')
Root: HKCU; Subkey: "{#Key}"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\gladterm-start.exe"; Tasks: folder; Check: IsOurMenu('{#Key}')
#endsub
#for {I = 0; I < 3; I++} FolderEntry

[Run]
Filename: "{app}\gladterm-start.exe"; Description: "{cm:LaunchProgram,GladTerm}"; WorkingDir: "{%USERPROFILE}"; Flags: nowait postinstall skipifsilent; Check: MayLaunch

[UninstallDelete]
; Setup leaves folders that existed before the installation.
Type: dirifempty; Name: "{app}\licenses"
Type: dirifempty; Name: "{app}"

[Code]
const
  Service = 'gladtermd.exe';
  { The exit code of gladterm.exe if it refuses to run as administrator. }
  Elevated = 77;
  { Not gladterm-ffmpeg.exe. It ends with its window, and the user can replace it. }
  ProgramNames = 'gladterm.exe|gladtermd.exe|gladterm-ui.exe|gladterm-start.exe|gladterm-adapter.exe' +
    '|gladterm-acp.exe|gladterm-codex.exe|gladterm-claude.exe';
  UninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{DCA74AF4-CFF6-488B-89F2-D17AF5AC402B}_is1';
  { The folder that setup itself added to PATH, or an empty text. }
  PathValue = 'GladTerm: Added to PATH';
  { The files that setup moved aside and could not delete yet, with checksums. }
  AsideValue = 'GladTerm: Moved aside';
  { The checksum of the FFmpeg that setup installed. }
  FfmpegValue = 'GladTerm: FFmpeg';
  { The checksums of every 7z.exe and 7z.dll that setup installed. }
  SevenZipValue = 'GladTerm: 7-Zip';
  { Those of 1.0.0-alpha.1 for x64 and ARM64, which did not record them. }
  FirstSevenZip = 'dc0493429fe28136fcb177a0e77c9875cbb3b0bff5f2f8eeba4df302e98cef76' +
    '|500db9eb17f3c21b729ba41dd02ecfe1823da05028c7e4ba129084cc74cc364e' +
    '|07cf11646461bcd50b81ed015db18af55d9f434126a08f30b8d92c3efaaa744e' +
    '|61812c2d4ab562c23d1ab0f39d8e591fe5bbf3bf80318652f5bc3e4e9e0c6611';
  { FILE_ATTRIBUTE_READONLY }
  WriteProtected = 1;

var
  SessionsPage: TInputOptionWizardPage;
  { Programs that this update moved aside, before and after. }
  Moved, Aside: TStringList;
  Programs, Recorded: TStringList;
  AddedToPath, FfmpegSum, SevenZipSums: String;
  { The folder of the installed version, or an empty text. }
  Installed: String;

{ Windows lets nobody write to a program that runs, but it can be renamed. }
function InUse(Name: String): Boolean;
var
  Stream: TFileStream;
begin
  Result := False;
  if FileExists(Name) then
    try
      Stream := TFileStream.Create(Name, fmOpenReadWrite or fmShareDenyNone);
      Stream.Free;
    except
      Result := True;
    end;
end;

{ Whether the service or any other program of GladTerm runs from this folder,
  also from a file that setup moved aside. 1.0.0-alpha.1 did not record those,
  so go by the name. A backup that is only write-protected does not run. }
function Running(Folder: String; Any: Boolean): Boolean;
var
  Found: TFindRec;
  Name: String;
  I: Integer;
begin
  Result := False;
  for I := 0 to Programs.Count - 1 do
    if Any or (Programs[I] = Service) then begin
      Name := Folder + '\' + Programs[I];
      if InUse(Name) then
        Result := True;
      if FindFirst(Name + '.old-*', Found) then
        try
          repeat
            if (StrToIntDef(Copy(Found.Name, Length(Programs[I] + '.old-') + 1, 9), 0) > 0) and
              ((Found.Attributes and WriteProtected) = 0) and InUse(Folder + '\' + Found.Name) then
              Result := True;
          until not FindNext(Found);
        finally
          FindClose(Found);
        end;
    end;
end;

function SumOf(Name: String): String;
begin
  try
    Result := GetSHA256OfFile(Name);
  except
    Result := '';
  end;
end;

{ Whether this is still the file that setup put there. A name alone proves
  nothing, and without a proof a file stays. }
function IsOurs(Name, Sum: String): Boolean;
begin
  Result := (Sum <> '') and FileExists(Name) and (CompareText(SumOf(Name), Sum) = 0);
end;

procedure ReadRecord;
var
  Names: String;
begin
  Programs := TStringList.Create;
  Names := ProgramNames;
  StringChangeEx(Names, '|', #13#10, True);
  Programs.Text := Names;
  Recorded := TStringList.Create;
  if RegQueryStringValue(HKCU, UninstallKey, AsideValue, Names) then begin
    StringChangeEx(Names, '|', #13#10, True);
    Recorded.Text := Names;
  end;
  if not RegQueryStringValue(HKCU, UninstallKey, PathValue, AddedToPath) then
    AddedToPath := '';
  if not RegQueryStringValue(HKCU, UninstallKey, FfmpegValue, FfmpegSum) then
    FfmpegSum := '';
  if not RegQueryStringValue(HKCU, UninstallKey, SevenZipValue, SevenZipSums) then
    SevenZipSums := FirstSevenZip;
  if not RegQueryStringValue(HKCU, UninstallKey, 'InstallLocation', Installed) then
    Installed := '';
end;

{ Whether setup made this entry in the menu of folders, now or in the installed
  version. Its user can have another one with this name, which stays. }
function IsOurMenu(Key: String): Boolean;
var
  Command, Rest: String;
begin
  Rest := 'gladterm-start.exe" open --cd "%V\."';
  Result := RegQueryStringValue(HKCU, Key + '\command', '', Command) and
    ((CompareText(Command, ExpandConstant('"{app}\') + Rest) = 0) or
    (CompareText(Command, '"' + AddBackslash(Installed) + Rest) = 0));
end;

procedure DeleteMenu(Key: String);
begin
  if IsOurMenu(Key) and not RegDeleteKeyIncludingSubkeys(HKCU, Key) then
    Log('Cannot delete ' + Key);
end;

function MayAddMenu(Key: String): Boolean;
begin
  Result := not RegKeyExists(HKCU, Key) or IsOurMenu(Key);
end;

{ Deletes what earlier updates moved aside. Programs that still run stay. }
procedure DeleteRecorded;
var
  Name: String;
  I, At: Integer;
begin
  for I := Recorded.Count - 1 downto 0 do begin
    At := Pos('*', Recorded[I]);
    Name := Copy(Recorded[I], 1, At - 1);
    if not IsOurs(Name, Copy(Recorded[I], At + 1, 64)) or DeleteFile(Name) then
      Recorded.Delete(I);
  end;
end;

{ Setup has written its key again, without these values. }
procedure WriteRecord;
var
  Names: String;
  I: Integer;
begin
  for I := 0 to Aside.Count - 1 do
    Recorded.Add(Aside[I] + '*' + SumOf(Aside[I]));
  Names := '';
  for I := 0 to Recorded.Count - 1 do begin
    if I > 0 then
      Names := Names + '|';
    Names := Names + Recorded[I];
  end;
  if not RegWriteStringValue(HKCU, UninstallKey, AsideValue, Names) or
    not RegWriteStringValue(HKCU, UninstallKey, PathValue, AddedToPath) or
    not RegWriteStringValue(HKCU, UninstallKey, FfmpegValue, FfmpegSum) or
    not RegWriteStringValue(HKCU, UninstallKey, SevenZipValue, SevenZipSums) then
    Log('Cannot note what setup changed.');
end;

{ The FFmpeg of 1.0.0-alpha.1 for x64 and ARM64. It has another name now. }
procedure DeleteFirstFfmpeg(Name: String);
begin
  if IsOurs(Name, 'aba2144f99566590c21136b8085ef108ccb7b02150b7fee1c6da0a5462fd19d0') or
    IsOurs(Name, 'a8f152396f09948e622206eb786e8eb8ba3468e3a800b93cac804509230ce41c') then
    DeleteFile(Name);
end;

{ NOTICE.md allows another build in its place. That one stays. }
function MayReplaceFfmpeg: Boolean;
var
  Name: String;
begin
  Name := ExpandConstant('{app}\gladterm-ffmpeg.exe');
  Result := not FileExists(Name) or IsOurs(Name, FfmpegSum);
  if not Result then
    Log('Kept ' + Name + ', which setup did not install.');
end;

procedure NoteFfmpeg;
begin
  FfmpegSum := SumOf(ExpandConstant('{app}\gladterm-ffmpeg.exe'));
end;

function IsOurSevenZip(Name: String): Boolean;
var
  Sum: String;
begin
  Sum := SumOf(Name);
  Result := (Sum <> '') and (Pos(Sum, SevenZipSums) > 0);
end;

{ Both files belong together, so another build of one keeps the other too. }
function MayReplaceSevenZip: Boolean;
var
  Name: String;
begin
  Name := ExpandConstant('{app}\7z.');
  Result := (not FileExists(Name + 'exe') or IsOurSevenZip(Name + 'exe')) and
    (not FileExists(Name + 'dll') or IsOurSevenZip(Name + 'dll'));
  if not Result then
    Log('Kept ' + Name + 'exe and 7z.dll, because setup did not install both.');
end;

procedure NoteSevenZip;
var
  Name: String;
begin
  Name := ExpandConstant(CurrentFilename);
  if not IsOurSevenZip(Name) then
    SevenZipSums := SevenZipSums + '|' + SumOf(Name);
end;

{ Setup that was started as administrator starts GladTerm the same way. }
function MayLaunch: Boolean;
var
  Code: Integer;
begin
  Result := not Exec(ExpandConstant('{app}\gladterm.exe'), '--help', '', SW_HIDE,
    ewWaitUntilTerminated, Code) or (Code <> Elevated);
end;

function SessionsParameter: String;
begin
  Result := Lowercase(ExpandConstant('{param:SESSIONS|}'));
end;

{ Ends every session of the service that runs from this folder. A portable copy
  can have the service of this user instead, which goes on. Returns why nothing
  can be replaced. }
function EndSessions(Cli, Folder: String): String;
var
  Output: TExecOutput;
  Code, I: Integer;
begin
  { The dot keeps the last backslash of a drive away from the quote. }
  if not ExecAndCaptureOutput(Cli, '--internal-end-sessions "' + AddBackslash(Folder) + '."', '',
    SW_HIDE, ewWaitUntilTerminated, Code, Output) then
    Code := -1;
  if Code = Elevated then begin
    Result := CustomMessage('Elevated');
    Log(Result);
    Exit;
  end;
  for I := 0 to GetArrayLength(Output.StdErr) - 1 do
    Log(Output.StdErr[I]);
  for I := 1 to 100 do begin
    if not Running(Folder, False) then
      Exit;
    if Code <> 0 then
      Break;
    Sleep(100);
  end;
  Log('The session service is still running.');
  Result := CustomMessage('SessionsLeft');
end;

{ Adds the folder to PATH of this user or removes it once, and keeps the rest.
  Returns whether PATH changed. }
function ChangePath(Folder: String; Add: Boolean): Boolean;
var
  Old, Path: String;
  At: Integer;
begin
  if not RegQueryStringValue(HKCU, 'Environment', 'Path', Old) then begin
    if RegValueExists(HKCU, 'Environment', 'Path') then begin
      Log('PATH is not a text. Left it alone.');
      Exit;
    end;
    Old := '';
  end;
  Path := ';' + Old + ';';
  At := Pos(';' + Uppercase(Folder) + ';', Uppercase(Path));
  if Add then begin
    if At > 0 then
      Exit;
    Path := Old;
    if (Path <> '') and (Path[Length(Path)] <> ';') then
      Path := Path + ';';
    Path := Path + Folder;
  end else begin
    if At = 0 then
      Exit;
    Delete(Path, At, Length(Folder) + 1);
    Path := Copy(Path, 2, Length(Path) - 2);
  end;
  if Path = '' then
    Result := RegDeleteValue(HKCU, 'Environment', 'Path')
  else
    Result := RegWriteExpandStringValue(HKCU, 'Environment', 'Path', Path);
  if not Result then
    Log('Cannot change PATH.');
end;

{ An entry that was there before setup is not ours and stays. }
procedure UpdatePath(Folder: String; Wanted: Boolean);
begin
  if (AddedToPath <> '') and (not Wanted or (CompareText(AddedToPath, Folder) <> 0)) then begin
    ChangePath(AddedToPath, False);
    AddedToPath := '';
  end;
  if Wanted and ChangePath(Folder, True) then
    AddedToPath := Folder;
end;

{ Without a window, a script or WinGet chose the version. }
function MayReplace: Boolean;
var
  Version: String;
  Old, New: Int64;
begin
  Result := True;
  if WizardSilent or not StrToVersion('{#Numbers}', New) or
    (Installed = '') or
    not RegQueryStringValue(HKCU, UninstallKey, 'DisplayVersion', Version) or
    { Its last number is the build, which grows with every version. }
    not GetPackedVersion(AddBackslash(Installed) + 'gladterm.exe', Old) then
    Exit;
  if ComparePackedVersion(Old, New) > 0 then
    Result := MsgBox(FmtMessage(CustomMessage('Older'), [Version, '{#Version}']), mbConfirmation,
      MB_YESNO or MB_DEFBUTTON2) = IDYES;
end;

function InitializeSetup: Boolean;
begin
  Moved := TStringList.Create;
  Aside := TStringList.Create;
  ReadRecord;
  Result := Pos(' ' + SessionsParameter + ' ', '  keep end cancel ') > 0;
  if not Result then
    SuppressibleMsgBox('Use /SESSIONS=keep, /SESSIONS=end or /SESSIONS=cancel.', mbError, MB_OK, IDOK)
  else
    Result := MayReplace;
end;

procedure InitializeWizard;
begin
  SessionsPage := CreateInputOptionPage(wpSelectTasks, CustomMessage('SessionsTitle'),
    CustomMessage('SessionsSubtitle'), CustomMessage('SessionsText'), True, False);
  SessionsPage.Add(CustomMessage('SessionsKeep'));
  SessionsPage.Add(CustomMessage('SessionsEnd'));
  SessionsPage.SelectedValueIndex := 0;
  if SessionsParameter = 'end' then
    SessionsPage.SelectedValueIndex := 1;
end;

function ShouldSkipPage(PageID: Integer): Boolean;
begin
  Result := (PageID = SessionsPage.ID) and not Running(WizardDirValue, False);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Folder: String;
begin
  Folder := ExpandConstant('{app}');
  { Only GladTerm names programs like this, but anybody can have this folder. A
    portable copy and an installation that lost a program may be replaced. }
  if DirExists(Folder + '\licenses') and not FileExists(Folder + '\' + Service) and
    (CompareText(AddBackslash(Folder), AddBackslash(Installed)) <> 0) then begin
    Result := FmtMessage(CustomMessage('FolderTaken'), [Folder + '\licenses']);
    Log(Result);
    Exit;
  end;
  if not Running(Folder, False) then
    Exit;
  if WizardSilent and (SessionsParameter = 'cancel') then
    Result := CustomMessage('SessionsRunning')
  else if SessionsPage.SelectedValueIndex = 1 then begin
    { The installed one can be too old to know this command. }
    ExtractTemporaryFile('gladterm.exe');
    Result := EndSessions(ExpandConstant('{tmp}\gladterm.exe'), Folder);
  end;
end;

procedure MakeWay;
var
  Name, Free: String;
  Number: Integer;
begin
  Name := ExpandConstant(CurrentFilename);
  if not InUse(Name) then
    Exit;
  Number := 0;
  repeat
    Number := Number + 1;
    Free := Name + '.old-' + IntToStr(Number);
  until not FileExists(Free);
  if RenameFile(Name, Free) then begin
    Log('Moved the running program to ' + Free);
    Moved.Add(Name);
    Aside.Add(Free);
  end;
end;

procedure DeinitializeSetup;
var
  I: Integer;
begin
  { A canceled update puts back what it moved but did not replace. }
  for I := 0 to Moved.Count - 1 do
    if not FileExists(Moved[I]) then
      RenameFile(Aside[I], Moved[I]);
end;

procedure CurStepChanged(Step: TSetupStep);
begin
  { Nothing that cannot be undone happens before all files are in place. }
  if Step = ssPostInstall then begin
    UpdatePath(ExpandConstant('{app}'), WizardIsTaskSelected('path'));
    DeleteFirstFfmpeg(ExpandConstant('{app}\ffmpeg.exe'));
    DeleteRecorded;
    WriteRecord;
  end;
end;

procedure CurPageChanged(PageID: Integer);
begin
  if (PageID = wpFinished) and Running(ExpandConstant('{app}'), False) then
    WizardForm.FinishedLabel.Caption := WizardForm.FinishedLabel.Caption + #13#10#13#10 + CustomMessage('SessionsKept');
end;

function InitializeUninstall: Boolean;
begin
  ReadRecord;
  { Without a window there is nobody to ask. Refuse to end sessions or windows. }
  Result := not UninstallSilent or not Running(ExpandConstant('{app}'), True) or
    (SessionsParameter = 'end');
  if not Result then
    Log('GladTerm is running. Use /SESSIONS=end to end its sessions.');
end;

{ Called after the confirmation and before anything is removed. }
procedure StopPrograms;
var
  Folder, Problem: String;
  Tries: Integer;
begin
  Folder := ExpandConstant('{app}');
  if Running(Folder, False) then begin
    if UninstallSilent then begin
      { It can have started after the first check. }
      if SessionsParameter <> 'end' then
        Abort;
    end else
      if TaskDialogMsgBox(CustomMessage('SessionsRunning'), CustomMessage('UninstallText'), mbConfirmation,
        MB_OKCANCEL, [CustomMessage('UninstallEnd')], 0) <> IDOK then
        Abort;
    Problem := EndSessions(Folder + '\gladterm.exe', Folder);
    if Problem <> '' then begin
      if not UninstallSilent then
        MsgBox(Problem, mbError, MB_OK);
      Abort;
    end;
  end;
  { Helpers end shortly after their sessions. Windows can hold unsaved work. }
  Tries := 0;
  while Running(Folder, True) do begin
    Tries := Tries + 1;
    if Tries <= 50 then
      Sleep(100)
    else if UninstallSilent then
      Abort
    else if MsgBox(CustomMessage('CloseWindows'), mbError, MB_RETRYCANCEL) <> IDRETRY then
      Abort;
  end;
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Remove: Boolean;
begin
  if Step = usAppMutexCheck then
    StopPrograms;
  if Step = usUninstall then begin
    DeleteRecorded;
    if IsOurs(ExpandConstant('{app}\gladterm-ffmpeg.exe'), FfmpegSum) then
      DeleteFile(ExpandConstant('{app}\gladterm-ffmpeg.exe'));
    if IsOurSevenZip(ExpandConstant('{app}\7z.exe')) then
      DeleteFile(ExpandConstant('{app}\7z.exe'));
    if IsOurSevenZip(ExpandConstant('{app}\7z.dll')) then
      DeleteFile(ExpandConstant('{app}\7z.dll'));
    if AddedToPath <> '' then
      ChangePath(AddedToPath, False);
#sub DeleteFolderEntry
    DeleteMenu('Software\Classes\{#Kinds[I]}\shell\GladTerm');
#endsub
#for {I = 0; I < 3; I++} DeleteFolderEntry
  end;
  if Step = usPostUninstall then begin
    Remove := Pos(' /DELETEDATA ', Uppercase(GetCmdTail) + ' ') > 0;
    if not Remove and not UninstallSilent then
      Remove := MsgBox(CustomMessage('DeleteData'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES;
    if Remove then begin
      DelTree(ExpandConstant('{userappdata}\GladTerm'), True, True, True);
      DelTree(ExpandConstant('{localappdata}\GladTerm'), True, True, True);
      if not UninstallSilent and (DirExists(ExpandConstant('{userappdata}\GladTerm')) or
        DirExists(ExpandConstant('{localappdata}\GladTerm'))) then
        MsgBox(FmtMessage(SetupMessage(msgUninstalledMost), ['GladTerm']), mbError, MB_OK);
    end;
  end;
end;
