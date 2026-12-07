{ Uninstall checks and optional user-data deletion. }

function InitializeUninstall: Boolean;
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
  RemoveUserData := HasParam('/REMOVEDATA');
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
  begin
    if (not UninstallSilent) and (not RemoveUserData) then
    begin
      if SuppressibleMsgBox('是否同时删除用户配置、日志、缓存和用户语言包？' + #13#10 + #13#10 +
        '位置：%LOCALAPPDATA%\{#MyDataDirName}' + #13#10 +
        '默认保留，以便以后重新安装时继续使用。', mbConfirmation, MB_YESNO, IDNO) = IDYES then
        RemoveUserData := True;
    end;
  end
  else if CurUninstallStep = usPostUninstall then
  begin
    if RemoveUserData then
    begin
      if DelTree(ExpandConstant('{localappdata}\{#MyDataDirName}'), True, True, True) then
        Log('Removed user data directory.')
      else
        Log('WARNING: failed to remove user data directory.');
    end;
  end;
end;
