{ Common state and helpers shared by the VMLH installer code. }

var
  VMwareInstall: String;
  VMwareVersion: String;
  VMwareFound: Boolean;
  VMwareBits: Integer;
  VMwareMessagesFound: Boolean;
  ExistingVersion: String;
  ExistingScope: String;
  ExistingDir: String;
  LegacyInstallDetected: Boolean;
  ExistingConflict: Boolean;
  MarkerAbort: Boolean;
  UpgradeMode: String;
  ChecksText: String;
  CheckPage: TWizardPage;
  CheckMemo: TNewMemo;
#if UpdateManifestUrl != ""
  UpdateButton: TNewButton;
#endif
  UpdateStatusLabel: TNewStaticText;
  RemoveUserData: Boolean;

const
  DRIVE_FIXED = 3;
  SCS_32BIT_BINARY = 0;
  SCS_64BIT_BINARY = 6;
  VMLH_DELETE_ACCESS = $00010000;
  VMLH_OPEN_EXISTING = 3;
  VMLH_FILE_ATTRIBUTE_NORMAL = $80;

function GetDriveTypeW(lpRootPathName: String): Cardinal;
  external 'GetDriveTypeW@kernel32.dll stdcall';
function GetBinaryTypeW(lpApplicationName: String; var lpBinaryType: Cardinal): Boolean;
  external 'GetBinaryTypeW@kernel32.dll stdcall';
function VmlhCreateFileW(lpFileName: String; dwDesiredAccess, dwShareMode: Cardinal;
  lpSecurityAttributes: Cardinal; dwCreationDisposition, dwFlagsAndAttributes: Cardinal;
  hTemplateFile: Cardinal): Cardinal; external 'CreateFileW@kernel32.dll stdcall';
function VmlhCloseHandle(hObject: Cardinal): Boolean;
  external 'CloseHandle@kernel32.dll stdcall';

function IsFileLocked(const Path: String): Boolean;
var
  Handle: Cardinal;
begin
  Result := False;
  if not FileExists(Path) then
    Exit;
  // Request delete access with no sharing. A loaded DLL or running EXE returns
  // INVALID_HANDLE_VALUE, which lets the installer/uninstaller fail early with
  // a clear message instead of Inno's generic Replace-file dialog.
  Handle := VmlhCreateFileW(Path, VMLH_DELETE_ACCESS, 0, 0, VMLH_OPEN_EXISTING, VMLH_FILE_ATTRIBUTE_NORMAL, 0);
  if Handle = $FFFFFFFF then
    Result := True
  else
    VmlhCloseHandle(Handle);
end;

function FindLockedRuntimeFile(const Dir: String): String;
var
  Path: String;
begin
  Path := AddBackslash(Dir) + 'vmlh-hook.dll';
  if IsFileLocked(Path) then
  begin
    Result := Path;
    Exit;
  end;
  Path := AddBackslash(Dir) + 'vmlh-run.exe';
  if IsFileLocked(Path) then
  begin
    Result := Path;
    Exit;
  end;
  Path := AddBackslash(Dir) + 'vmlh.exe';
  if IsFileLocked(Path) then
  begin
    Result := Path;
    Exit;
  end;
  Result := '';
end;

function TrimSlash(const S: String): String;
var
  R: String;
begin
  R := S;
  while (Length(R) > 0) and ((R[Length(R)] = '\') or (R[Length(R)] = '/')) do
    R := Copy(R, 1, Length(R) - 1);
  Result := R;
end;

function PathIsSameOrUnder(const Child, Parent: String): Boolean;
var
  C, P: String;
begin
  C := Lowercase(TrimSlash(Child));
  P := Lowercase(TrimSlash(Parent));
  if (C = '') or (P = '') then
  begin
    Result := False;
    Exit;
  end;
  Result := (C = P) or (Pos(P + '\', C) = 1);
end;

function IsSilentMode: Boolean;
var
  Tail: String;
begin
  Tail := Uppercase(GetCmdTail);
  Result := (Pos('/SILENT', Tail) > 0) or (Pos('/VERYSILENT', Tail) > 0);
end;

function HasParam(const Name: String): Boolean;
begin
  Result := Pos(Uppercase(Name), Uppercase(GetCmdTail)) > 0;
end;

function GetInstallScope: String;
begin
  if IsAdminInstallMode then
    Result := 'machine'
  else
    Result := 'user';
end;

function GetIconPath(Param: String): String;
begin
  if (VMwareInstall <> '') and FileExists(AddBackslash(VMwareInstall) + 'vmware.exe') then
    Result := AddBackslash(VMwareInstall) + 'vmware.exe'
  else
    Result := ExpandConstant('{app}\vmlh.ico');
end;

function GetInstallScopeForCode(Param: String): String;
begin
  Result := GetInstallScope;
end;

procedure UpdateButtonClick(Sender: TObject); forward;
function IsUpdateConfigured: Boolean; forward;

function BoolText(const Value: Boolean): String;
begin
  if Value then
    Result := 'True'
  else
    Result := 'False';
end;

function CanLaunchVmware: Boolean;
begin
  Result := VMwareFound and (VMwareInstall <> '') and
    FileExists(AddBackslash(VMwareInstall) + 'vmware.exe');
end;

function GetVersionPart(const S: String; var Index: Integer): Integer;
var
  Start: Integer;
  Part: String;
begin
  if Index > Length(S) then
  begin
    Result := 0;
    Exit;
  end;
  Start := Index;
  while (Index <= Length(S)) and (S[Index] <> '.') do
    Inc(Index);
  Part := Copy(S, Start, Index - Start);
  Result := StrToIntDef(Part, 0);
  Inc(Index);
end;

function CompareVersions(const A, B: String): Integer;
var
  I, PA, PB, VA, VB: Integer;
begin
  PA := 1;
  PB := 1;
  for I := 1 to 4 do
  begin
    VA := GetVersionPart(A, PA);
    VB := GetVersionPart(B, PB);
    if VA < VB then
    begin
      Result := -1;
      Exit;
    end;
    if VA > VB then
    begin
      Result := 1;
      Exit;
    end;
  end;
  Result := 0;
end;

function JsonEscape(const S: String): String;
begin
  Result := S;
  StringChangeEx(Result, '\', '\\', True);
  StringChangeEx(Result, '"', '\"', True);
end;

function ReadMarkerValue(const Json, Key: String): String;
var
  P, Start: Integer;
begin
  Result := '';
  P := Pos('"' + Key + '"', Json);
  if P = 0 then
    Exit;
  P := P + Length(Key) + 2;
  while (P <= Length(Json)) and (Json[P] <> '"') do
    Inc(P);
  if P > Length(Json) then
    Exit;
  Start := P + 1;
  P := Start;
  while (P <= Length(Json)) and (Json[P] <> '"') do
    Inc(P);
  Result := Copy(Json, Start, P - Start);
end;

function ReadInstallMarker(const Dir: String; var Version, Scope: String): Boolean;
var
  Path, DataStr: String;
  Data: AnsiString;
begin
  Result := False;
  Version := '';
  Scope := '';
  Path := AddBackslash(Dir) + 'install.json';
  if not FileExists(Path) then
    Exit;
  if not LoadStringFromFile(Path, Data) then
    Exit;
  DataStr := Data;
  Version := ReadMarkerValue(DataStr, 'version');
  Scope := ReadMarkerValue(DataStr, 'scope');
  Result := Version <> '';
end;

procedure WriteInstallMarker;
var
  S: String;
  A: AnsiString;
begin
  S := '{' + #13#10 +
    '  "version": "' + JsonEscape(ExpandConstant('{#MyAppVersion}')) + '",' + #13#10 +
    '  "scope": "' + GetInstallScope + '",' + #13#10 +
    '  "payloadId": "' + JsonEscape(ExpandConstant('{#PayloadId}')) + '",' + #13#10 +
    '  "installDir": "' + JsonEscape(ExpandConstant('{app}')) + '",' + #13#10 +
    '  "installedAt": "' + GetDateTimeString('yyyy-mm-dd"T"hh:nn:ss"Z"', '-', ':') + '"' + #13#10 +
    '}' + #13#10;
  A := S;
  if not SaveStringToFile(ExpandConstant('{app}\install.json'), A, False) then
    Log('WARNING: could not write install.json');
end;

function DirectoryHasEntries(const Dir: String): Boolean;
var
  FindRec: TFindRec;
  Found: Boolean;
begin
  Result := False;
  if not DirExists(Dir) then
    Exit;
  Found := FindFirst(AddBackslash(Dir) + '*', FindRec);
  if Found then
  begin
    repeat
      if (FindRec.Name <> '.') and (FindRec.Name <> '..') then
      begin
        Result := True;
        Break;
      end;
    until not FindNext(FindRec);
    FindClose(FindRec);
  end;
end;

function IsWritableDirectory(const Dir: String): Boolean;
var
  Probe: String;
begin
  Result := False;
  if not ForceDirectories(Dir) then
    Exit;
  Probe := AddBackslash(Dir) + '.vmlh-write-test';
  if SaveStringToFile(Probe, 'x', False) then
  begin
    Result := True;
    DeleteFile(Probe);
  end;
end;

function IsRemoteOrRemovableDrive(const Dir: String): Boolean;
var
  Drive: String;
  DriveType: Cardinal;
begin
  Result := True;
  if Length(Dir) < 2 then
    Exit;
  Drive := Copy(Dir, 1, 2) + '\';
  if Copy(Dir, 1, 2) = '\\' then
    Exit;
  DriveType := GetDriveTypeW(Drive);
  Result := DriveType <> DRIVE_FIXED;
end;

function IsVmwareRunning: Boolean;
var
  Cmd, FileName, TextStr: String;
  Text: AnsiString;
  Code: Integer;
  ExecOk, Loaded, WindowFound: Boolean;
begin
  Result := False;
  FileName := ExpandConstant('{tmp}\vmlh-tasklist.txt');
  DeleteFile(FileName);
  Cmd := '/c tasklist /FO CSV /NH > "' + FileName + '" 2>nul';
  ExecOk := Exec(ExpandConstant('{cmd}'), Cmd, '', SW_HIDE, ewWaitUntilTerminated, Code);
  Log('IsVmwareRunning: exec=' + BoolText(ExecOk) + ' code=' + IntToStr(Code) + ' file=' + FileName +
    ' exists=' + BoolText(FileExists(FileName)));
  if not ExecOk then
    Exit;
  Loaded := LoadStringFromFile(FileName, Text);
  DeleteFile(FileName);
  if not Loaded then
  begin
    Log('IsVmwareRunning: could not read tasklist output.');
    Exit;
  end;
  Log('IsVmwareRunning: tasklist bytes=' + IntToStr(Length(Text)));
  TextStr := Uppercase(Text);
  WindowFound := FindWindowByClassName('VMUIFrame') <> 0;
  Result := (Pos('"VMWARE.EXE"', TextStr) > 0) or
            (Pos('"VMNETCFG.EXE"', TextStr) > 0) or
            (Pos('"VMWARE-VMX.EXE"', TextStr) > 0) or
            WindowFound;
  Log('IsVmwareRunning: tasklist=' + BoolText(Pos('"VMWARE.EXE"', TextStr) > 0) +
    ' window=' + BoolText(WindowFound) +
    ' result=' + BoolText(Result));
end;

function ValidateInstallDir(const Dir: String): String;
var
  Normalized: String;
begin
  Result := '';
  Normalized := TrimSlash(Dir);
  if Normalized = '' then
  begin
    Result := '请选择安装目录。';
    Exit;
  end;
  if Pos('..', Normalized) > 0 then
  begin
    Result := '安装目录不能包含 ..。';
    Exit;
  end;
  if (Length(Normalized) >= 2) and (Copy(Normalized, 2, 1) = ':') then
  begin
    if TrimSlash(Normalized) = Copy(Normalized, 1, 2) then
    begin
      Result := '不能直接安装到盘符根目录。';
      Exit;
    end;
  end
  else
  begin
    Result := '安装目录必须是绝对路径。';
    Exit;
  end;
  if Copy(Normalized, 1, 2) = '\\' then
  begin
    Result := '不支持 UNC 网络路径。';
    Exit;
  end;
  if Length(Normalized) > 200 then
  begin
    Result := '安装目录过长，请选择更短的路径（不超过 200 个字符）。';
    Exit;
  end;
  if IsRemoteOrRemovableDrive(Normalized) then
  begin
    Result := '安装目录必须位于本地固定磁盘，不能是网络盘或可移动盘。';
    Exit;
  end;
  if PathIsSameOrUnder(Normalized, ExpandConstant('{win}')) or
     PathIsSameOrUnder(ExpandConstant('{win}'), Normalized) then
  begin
    Result := '安装目录不能与 Windows 目录重叠。';
    Exit;
  end;
  if PathIsSameOrUnder(Normalized, ExpandConstant('{localappdata}\{#MyDataDirName}')) or
     PathIsSameOrUnder(ExpandConstant('{localappdata}\{#MyDataDirName}'), Normalized) then
  begin
    Result := '安装目录不能是用户数据目录，也不能包含它。';
    Exit;
  end;
  if (VMwareInstall <> '') and
     (PathIsSameOrUnder(Normalized, VMwareInstall) or PathIsSameOrUnder(VMwareInstall, Normalized)) then
  begin
    Result := '安装目录不能与 VMware Workstation 安装目录重叠。';
    Exit;
  end;
end;

function FormatMegabytes(const Bytes: Int64): String;
begin
  Result := IntToStr(Bytes div 1048576) + ' MB';
end;
