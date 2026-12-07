{ Uninstall checks and optional user-data deletion. }

function InitializeUninstall: Boolean;
var
  LockedPath: String;
  AppDir: String;
begin
  Result := True;
  if IsVmwareRunning then
  begin
#ifdef VMLH_TEST
    if HasParam('/SKIPRUNNINGCHECK') then
      Log('TEST MODE: skipping running-VMware check for uninstall.')
    else
#endif
    begin
      Log('ERROR: VMware is running; uninstallation aborted.');
      if not UninstallSilent then
        MsgBox('检测到 VMware Workstation 或虚拟网络编辑器正在运行。' + #13#10 +
          '请先关闭 VMware（保存虚拟机工作），然后重新运行卸载程序。', mbError, MB_OK);
      Result := False;
      Exit;
    end;
  end;

  AppDir := ExpandConstant('{app}');
  LockedPath := '';
  if IsFileLocked(AddBackslash(AppDir) + 'vmlh-hook.dll') then
    LockedPath := AddBackslash(AppDir) + 'vmlh-hook.dll'
  else if IsFileLocked(AddBackslash(AppDir) + 'vmlh-run.exe') then
    LockedPath := AddBackslash(AppDir) + 'vmlh-run.exe'
  else if IsFileLocked(AddBackslash(AppDir) + 'vmlh.exe') then
    LockedPath := AddBackslash(AppDir) + 'vmlh.exe';

  if LockedPath <> '' then
  begin
    Log('ERROR: runtime file is locked; uninstallation aborted: ' + LockedPath);
    if not UninstallSilent then
      MsgBox('检测到安装目录中的运行时文件仍被 VMware Workstation 或其他程序占用：' + #13#10 +
        LockedPath + #13#10 + #13#10 +
        '请关闭 VMware Workstation（保存虚拟机工作），确认文件不再被占用后重新运行卸载程序。', mbError, MB_OK);
    Result := False;
    Exit;
  end;

  RemoveUserData := HasParam('/REMOVEDATA');
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  UserDataDir: String;
begin
  if CurUninstallStep = usUninstall then
  begin
    if (not UninstallSilent) and (not RemoveUserData) then
    begin
      UserDataDir := ExpandConstant('{localappdata}\{#MyDataDirName}');
      if SuppressibleMsgBox('是否同时删除用户配置、日志、缓存和用户语言包？' + #13#10 + #13#10 +
        '位置：' + UserDataDir + #13#10 +
        '默认保留，以便以后重新安装时继续使用。', mbConfirmation, MB_YESNO, IDNO) = IDYES then
        RemoveUserData := True;
    end;
  end
  else if CurUninstallStep = usPostUninstall then
  begin
    DeleteFile(ExpandConstant('{app}\vmlh-hook.json'));
    if RemoveUserData then
    begin
      if DelTree(ExpandConstant('{localappdata}\{#MyDataDirName}'), True, True, True) then
        Log('Removed user data directory.')
      else
        Log('WARNING: failed to remove user data directory.');
    end;
  end;
end;
