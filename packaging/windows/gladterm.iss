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

[InstallDelete]
; Programs that earlier updates moved aside. Those still running stay.
Type: files; Name: "{app}\gladterm*.exe.old-*"
Type: files; Name: "{app}\7z.exe.old-*"
Type: files; Name: "{app}\7z.dll.old-*"
Type: files; Name: "{app}\ffmpeg.exe.old-*"

[Files]
Source: "*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs; BeforeInstall: MakeWay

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
Root: HKCU; Subkey: "{#Key}"; ValueType: none; Flags: deletekey; Tasks: not folder
Root: HKCU; Subkey: "{#Key}"; ValueType: string; ValueData: "{cm:OpenFolder}"; Flags: uninsdeletekey; Tasks: folder
Root: HKCU; Subkey: "{#Key}"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\gladterm-start.exe"; Tasks: folder
Root: HKCU; Subkey: "{#Key}\command"; ValueType: string; ValueData: """{app}\gladterm-start.exe"" open --cd ""%V\."""; Tasks: folder
#endsub
#for {I = 0; I < 3; I++} FolderEntry

[Run]
Filename: "{app}\gladterm-start.exe"; Description: "{cm:LaunchProgram,GladTerm}"; WorkingDir: "{%USERPROFILE}"; Flags: nowait postinstall skipifsilent; Check: MayLaunch

[UninstallDelete]
Type: files; Name: "{app}\gladterm*.exe.old-*"
Type: files; Name: "{app}\7z.exe.old-*"
Type: files; Name: "{app}\7z.dll.old-*"
Type: files; Name: "{app}\ffmpeg.exe.old-*"
; Setup leaves a folder that existed before the installation.
Type: dirifempty; Name: "{app}"

[Code]
const
  Service = 'gladtermd.exe';
  { The exit code of gladterm.exe if it refuses to run as administrator. }
  Elevated = 77;

var
  SessionsPage: TInputOptionWizardPage;
  Moved: TStringList;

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

{ Includes programs that an earlier update moved aside. }
function Running(Folder, Pattern: String): Boolean;
var
  Found: TFindRec;
begin
  Result := False;
  if FindFirst(Folder + '\' + Pattern, Found) then
    try
      repeat
        Result := InUse(Folder + '\' + Found.Name);
      until Result or not FindNext(Found);
    finally
      FindClose(Found);
    end;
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

{ Ends every session of this user like the command line does. Returns why that
  failed. }
function EndSessions(Folder: String): String;
var
  Cli, ID: String;
  Output: TExecOutput;
  Code, I: Integer;
begin
  Cli := Folder + '\gladterm.exe';
  if not ExecAndCaptureOutput(Cli, 'list', '', SW_HIDE, ewWaitUntilTerminated, Code, Output) then
    Code := -1;
  if Code = Elevated then begin
    Result := CustomMessage('Elevated');
    Log(Result);
    Exit;
  end;
  if Code = 0 then
    for I := 0 to GetArrayLength(Output.StdOut) - 1 do begin
      ID := Trim(Output.StdOut[I]);
      if Pos(' ', ID) > 0 then
        ID := Copy(ID, 1, Pos(' ', ID) - 1);
      if StrToInt64Def(ID, -1) >= 0 then
        Exec(Cli, 'close ' + ID, '', SW_HIDE, ewWaitUntilTerminated, Code);
    end;
  Exec(Cli, 'stop', '', SW_HIDE, ewWaitUntilTerminated, Code);
  for I := 1 to 100 do begin
    if not Running(Folder, Service + '*') then
      Exit;
    Sleep(100);
  end;
  Log('The session service is still running.');
  Result := CustomMessage('SessionsLeft');
end;

{ Adds the folder to PATH of this user or removes it, and keeps the rest. }
procedure ChangePath(Folder: String; Add: Boolean);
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
    while At > 0 do begin
      Delete(Path, At, Length(Folder) + 1);
      At := Pos(';' + Uppercase(Folder) + ';', Uppercase(Path));
    end;
    Path := Copy(Path, 2, Length(Path) - 2);
  end;
  if Path = '' then
    RegDeleteValue(HKCU, 'Environment', 'Path')
  else if not RegWriteExpandStringValue(HKCU, 'Environment', 'Path', Path) then
    Log('Cannot change PATH.');
end;

{ Without a window, a script or WinGet chose the version. }
function MayReplace: Boolean;
var
  Key, Folder, Installed: String;
  Old, New: Int64;
begin
  Result := True;
  Key := 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{DCA74AF4-CFF6-488B-89F2-D17AF5AC402B}_is1';
  if WizardSilent or not StrToVersion('{#Numbers}', New) or
    not RegQueryStringValue(HKCU, Key, 'InstallLocation', Folder) or
    not RegQueryStringValue(HKCU, Key, 'DisplayVersion', Installed) or
    { Its last number is the build, which grows with every version. }
    not GetPackedVersion(AddBackslash(Folder) + 'gladterm.exe', Old) then
    Exit;
  if ComparePackedVersion(Old, New) > 0 then
    Result := MsgBox(FmtMessage(CustomMessage('Older'), [Installed, '{#Version}']), mbConfirmation,
      MB_YESNO or MB_DEFBUTTON2) = IDYES;
end;

function InitializeSetup: Boolean;
begin
  Moved := TStringList.Create;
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
  Result := (PageID = SessionsPage.ID) and not Running(WizardDirValue, Service + '*');
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Folder: String;
begin
  Folder := ExpandConstant('{app}');
  if not Running(Folder, Service + '*') then
    Exit;
  if WizardSilent and (SessionsParameter = 'cancel') then
    Result := CustomMessage('SessionsRunning')
  else if SessionsPage.SelectedValueIndex = 1 then
    Result := EndSessions(Folder);
end;

procedure MakeWay;
var
  Name, Aside: String;
  Number: Integer;
begin
  Name := ExpandConstant(CurrentFilename);
  if not InUse(Name) then
    Exit;
  Number := 0;
  repeat
    Number := Number + 1;
    Aside := Name + '.old-' + IntToStr(Number);
  until not FileExists(Aside);
  if RenameFile(Name, Aside) then begin
    Log('Moved the running program to ' + Aside);
    Moved.Add(Aside);
  end;
end;

procedure DeinitializeSetup;
var
  Name: String;
  I: Integer;
begin
  { A canceled update puts back what it moved but did not replace. }
  for I := 0 to Moved.Count - 1 do begin
    Name := Copy(Moved[I], 1, Pos('.old-', Moved[I]) - 1);
    if not FileExists(Name) then
      RenameFile(Moved[I], Name);
  end;
end;

procedure CurStepChanged(Step: TSetupStep);
begin
  if Step = ssPostInstall then
    ChangePath(ExpandConstant('{app}'), WizardIsTaskSelected('path'));
end;

procedure CurPageChanged(PageID: Integer);
begin
  if (PageID = wpFinished) and Running(ExpandConstant('{app}'), Service + '*') then
    WizardForm.FinishedLabel.Caption := WizardForm.FinishedLabel.Caption + #13#10#13#10 + CustomMessage('SessionsKept');
end;

function InitializeUninstall: Boolean;
begin
  { Without a window there is nobody to ask. Refuse to end sessions or windows. }
  Result := not UninstallSilent or not Running(ExpandConstant('{app}'), 'gladterm*.exe*') or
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
  if Running(Folder, Service + '*') then begin
    if not UninstallSilent then
      if TaskDialogMsgBox(CustomMessage('SessionsRunning'), CustomMessage('UninstallText'), mbConfirmation,
        MB_OKCANCEL, [CustomMessage('UninstallEnd')], 0) <> IDOK then
        Abort;
    Problem := EndSessions(Folder);
    if Problem <> '' then begin
      if not UninstallSilent then
        MsgBox(Problem, mbError, MB_OK);
      Abort;
    end;
  end;
  { Helpers end shortly after their sessions. Windows can hold unsaved work. }
  Tries := 0;
  while Running(Folder, 'gladterm*.exe*') do begin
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
  if Step = usUninstall then
    ChangePath(ExpandConstant('{app}'), False);
  if Step = usPostUninstall then begin
    Remove := Pos(' /DELETEDATA ', Uppercase(GetCmdTail) + ' ') > 0;
    if not Remove and not UninstallSilent then
      Remove := MsgBox(CustomMessage('DeleteData'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES;
    if Remove then begin
      DelTree(ExpandConstant('{userappdata}\GladTerm'), True, True, True);
      DelTree(ExpandConstant('{localappdata}\GladTerm'), True, True, True);
    end;
  end;
end;
