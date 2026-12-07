{ System, VMware, existing-install, path and process checks. }

function QueryVmwareValue(const SubKey, Value: String; var Data: String): Boolean;
begin
  Result := True;
  if IsWin64 and RegQueryStringValue(HKLM64, SubKey, Value, Data) then
    Exit;
  if RegQueryStringValue(HKLM32, SubKey, Value, Data) then
    Exit;
  if RegQueryStringValue(HKLM, SubKey, Value, Data) then
    Exit;
  Result := False;
end;

procedure DetectVmware;
var
  Data: String;
  BinaryType: Cardinal;
  BinaryOk: Boolean;
  VmwareExe: String;
begin
  VMwareInstall := '';
  VMwareVersion := '';
  VMwareFound := False;
  VMware64 := False;
  VMwareMessagesFound := False;

  if not QueryVmwareValue('SOFTWARE\VMware, Inc.\VMware Workstation', 'InstallPath', Data) then
  begin
    QueryVmwareValue('SOFTWARE\WOW6432Node\VMware, Inc.\VMware Workstation', 'InstallPath', Data);
  end;
  VMwareInstall := TrimSlash(Data);
  if VMwareInstall = '' then
  begin
    if QueryVmwareValue('SOFTWARE\VMware, Inc.\VMware Workstation', 'InstallPath64', Data) then
      VMwareInstall := TrimSlash(Data);
  end;

  QueryVmwareValue('SOFTWARE\VMware, Inc.\VMware Workstation', 'ProductVersion', VMwareVersion);
  if VMwareVersion = '' then
    QueryVmwareValue('SOFTWARE\WOW6432Node\VMware, Inc.\VMware Workstation', 'ProductVersion', VMwareVersion);
  if VMwareVersion = '' then
    VMwareVersion := '未知';

  if VMwareInstall = '' then
  begin
    Log('VMware Workstation registry entry not found.');
    Exit;
  end;

  VmwareExe := AddBackslash(VMwareInstall) + 'vmware.exe';
  if not FileExists(VmwareExe) then
  begin
    Log('VMware Workstation install path has no vmware.exe: ' + VMwareInstall);
    VMwareInstall := '';
    Exit;
  end;

  VMwareFound := True;
  VMwareMessagesFound := DirExists(AddBackslash(VMwareInstall) + 'messages');

  BinaryType := 0;
  BinaryOk := GetBinaryTypeW(VmwareExe, BinaryType);
  if BinaryOk then
    VMware64 := (BinaryType = SCS_64BIT_BINARY)
  else
  begin
    VMware64 := True;
    Log('WARNING: GetBinaryTypeW failed for ' + VmwareExe);
  end;
  Log('VMware install=' + VMwareInstall + ' version=' + VMwareVersion + ' x64=' + BoolText(VMware64));
end;

procedure TryReadExistingRoot(const Root: Integer; const RootName: String);
var
  V, S, D: String;
  Found: Boolean;
begin
  Found := RegQueryStringValue(Root, 'Software\{#MyAppKey}', 'Version', V);
  if not Found then
    Exit;
  S := '';
  D := '';
  RegQueryStringValue(Root, 'Software\{#MyAppKey}', 'Scope', S);
  RegQueryStringValue(Root, 'Software\{#MyAppKey}', 'InstallDir', D);
  Log('Existing install at ' + RootName + ': version=' + V + ' scope=' + S + ' dir=' + D);
  if ExistingVersion = '' then
  begin
    ExistingVersion := V;
    ExistingScope := S;
    ExistingDir := TrimSlash(D);
    ExistingSource := 'registry';
  end
  else if (V <> ExistingVersion) or (TrimSlash(D) <> ExistingDir) then
    ExistingConflict := True;
end;

procedure DetectExistingInstall;
begin
  ExistingVersion := '';
  ExistingScope := '';
  ExistingDir := '';
  ExistingSource := '';
  ExistingConflict := False;
  TryReadExistingRoot(HKCU, 'HKCU');
  TryReadExistingRoot(HKLM, 'HKLM');
  TryReadExistingRoot(HKLM32, 'HKLM32');
  if IsWin64 then
    TryReadExistingRoot(HKLM64, 'HKLM64');
end;

procedure AddCheckLine(const Line: String);
begin
  ChecksText := ChecksText + Line + #13#10;
end;

function VersionMajor(const V: String): Integer;
var
  P: Integer;
begin
  P := Pos('.', V);
  if P = 0 then
    Result := StrToIntDef(V, 0)
  else
    Result := StrToIntDef(Copy(V, 1, P - 1), 0);
end;

procedure BuildChecksText;
var
  FreeBytes, TotalBytes: Int64;
  DiskText: String;
  Major: Integer;
  ModeText: String;
begin
  ChecksText := '';
  AddCheckLine('安装程序：{#MyAppVersion}');
  AddCheckLine('操作系统：Windows ' + GetWindowsVersionString + '（64 位）');
  if GetInstallScope = 'machine' then
    AddCheckLine('安装范围：所有用户')
  else
    AddCheckLine('安装范围：当前用户');
  AddCheckLine('');

  if VMwareFound then
  begin
    AddCheckLine('VMware Workstation：已安装');
    AddCheckLine('  路径：' + VMwareInstall);
    AddCheckLine('  版本：' + VMwareVersion);
    if VMware64 then
      AddCheckLine('  架构：64 位')
    else
      AddCheckLine('  架构：不是 64 位（不受支持）');
    if VMwareMessagesFound then
      AddCheckLine('  语言资源目录：正常')
    else
      AddCheckLine('  语言资源目录：未找到（可能影响界面本地化）');
    Major := VersionMajor(VMwareVersion);
    if (Major < 17) or (Major > 26) then
      AddCheckLine('  提示：该版本不在已验证的 17–26 范围内。');
  end
  else
    AddCheckLine('VMware Workstation：未检测到');

  AddCheckLine('');
  if ExistingVersion <> '' then
  begin
    if ExistingScope = 'machine' then
      ModeText := '所有用户'
    else
      ModeText := '当前用户';
    AddCheckLine('现有安装：v' + ExistingVersion + '（' + ModeText + '）');
    AddCheckLine('  目录：' + ExistingDir);
  end
  else
    AddCheckLine('现有安装：无');

  if UpgradeMode = 'update' then
    AddCheckLine('安装类型：升级')
  else if UpgradeMode = 'repair' then
    AddCheckLine('安装类型：修复/重新安装')
  else if UpgradeMode = 'downgrade' then
    AddCheckLine('安装类型：降级安装（受限）')
  else
    AddCheckLine('安装类型：全新安装');

  if LegacyInstallDetected then
    AddCheckLine('提示：检测到旧版脚本安装（%LOCALAPPDATA%\Programs\VMLH），安装程序不会自动删除它。');

  AddCheckLine('');
  AddCheckLine('待安装文件：{#PayloadFileCount} 个，约 ' + FormatMegabytes({#PayloadSize}));
  if GetSpaceOnDisk64(ExpandConstant('{autopf}'), FreeBytes, TotalBytes) then
    DiskText := FormatMegabytes(FreeBytes)
  else
    DiskText := '未知';
  AddCheckLine('目标磁盘可用空间：' + DiskText);
end;

function InitializeSetup: Boolean;
var
  Cmp: Integer;
  Arch1, Arch2: String;
begin
  Result := False;
  Log('VMLH setup {#MyAppVersion} starting; silent=' + BoolText(IsSilentMode));

  if not IsWin64 then
  begin
    if IsSilentMode then
      Log('ERROR: 64-bit Windows is required.')
    else
      MsgBox('VMware Locale Hook 仅支持 64 位 Windows。', mbError, MB_OK);
    Exit;
  end;

  Arch1 := Uppercase(GetEnv('PROCESSOR_ARCHITECTURE'));
  Arch2 := Uppercase(GetEnv('PROCESSOR_ARCHITEW6432'));
  if (Pos('ARM64', Arch1) > 0) or (Pos('ARM64', Arch2) > 0) then
  begin
    if IsSilentMode then
      Log('ERROR: ARM64 Windows is not supported.')
    else
      MsgBox('VMware Locale Hook 仅支持 x64 Windows；当前系统为 ARM64 或使用 x64 模拟，VMware Workstation 不受支持。', mbError, MB_OK);
    Exit;
  end;

  if GetWindowsVersion < $0A000000 then
  begin
    if IsSilentMode then
      Log('ERROR: Windows 10 or later is required.')
    else
      MsgBox('VMware Locale Hook 需要 Windows 10 或更高版本。', mbError, MB_OK);
    Exit;
  end;

  DetectVmware;
  if not VMwareFound then
  begin
    if IsSilentMode then
    begin
      if not HasParam('/SKIPVMCHECK') then
      begin
        Log('ERROR: VMware Workstation not found and /SKIPVMCHECK was not supplied.');
        Exit;
      end;
      Log('WARNING: continuing without VMware because /SKIPVMCHECK was supplied.');
    end
    else
    begin
      if SuppressibleMsgBox('未检测到 VMware Workstation。' + #13#10 + #13#10 +
        'VMware Locale Hook 必须配合 VMware Workstation 使用，但可以现在安装。' + #13#10 +
        '是否继续安装？', mbConfirmation, MB_YESNO, IDNO) <> IDYES then
        Exit;
    end;
  end
  else if not VMware64 then
  begin
    if IsSilentMode then
      Log('ERROR: 32-bit VMware Workstation is not supported.')
    else
      MsgBox('检测到 32 位 VMware Workstation。本工具仅支持 64 位 VMware Workstation。', mbError, MB_OK);
    Exit;
  end;

  DetectExistingInstall;
  LegacyInstallDetected := FileExists(ExpandConstant('{localappdata}\Programs\VMLH\vmlh-run.exe'));

  if ExistingConflict then
  begin
    if IsSilentMode then
      Log('ERROR: both per-user and all-users installations were detected.')
    else
      MsgBox('检测到当前用户与所有用户两套安装。请先在“应用和功能”中卸载其中一个，再重新运行安装程序。', mbError, MB_OK);
    Exit;
  end;

  if ExistingVersion <> '' then
  begin
    Cmp := CompareVersions('{#MyAppVersion}', ExistingVersion);
    if Cmp < 0 then
    begin
      UpgradeMode := 'downgrade';
      if IsSilentMode then
      begin
        if not HasParam('/FORCE') then
        begin
          Log('ERROR: installed version ' + ExistingVersion + ' is newer than setup {#MyAppVersion}; use /FORCE to downgrade.');
          Exit;
        end;
      end
      else
      begin
        if SuppressibleMsgBox('当前已安装较新版本 v' + ExistingVersion + '。' + #13#10 + #13#10 +
          '继续将降级到 v{#MyAppVersion}。是否继续？', mbConfirmation, MB_YESNO, IDNO) <> IDYES then
          Exit;
      end;
    end
    else if Cmp = 0 then
      UpgradeMode := 'repair'
    else
      UpgradeMode := 'update';
  end
  else
    UpgradeMode := 'fresh';

  BuildChecksText;
  Log(ChecksText);
  Result := True;
end;

procedure InitializeWizard;
begin
  CheckPage := CreateCustomPage(wpWelcome, '环境检查', '安装程序已检查系统与 VMware Workstation。');
  CheckMemo := TNewMemo.Create(CheckPage);
  CheckMemo.Parent := CheckPage.Surface;
  CheckMemo.Left := 0;
  CheckMemo.Top := 0;
  CheckMemo.Width := CheckPage.SurfaceWidth;
  CheckMemo.Height := CheckPage.SurfaceHeight - ScaleY(52);
  CheckMemo.ReadOnly := True;
  CheckMemo.ScrollBars := ssVertical;
  CheckMemo.WordWrap := True;
  CheckMemo.Font.Name := 'Microsoft YaHei UI';
  CheckMemo.Font.Size := 9;
  CheckMemo.Text := ChecksText;

  UpdateStatusLabel := TNewStaticText.Create(CheckPage);
  UpdateStatusLabel.Parent := CheckPage.Surface;
  UpdateStatusLabel.Left := 0;
  UpdateStatusLabel.Top := CheckPage.SurfaceHeight - ScaleY(24);
  UpdateStatusLabel.Width := CheckPage.SurfaceWidth - ScaleX(120);
  UpdateStatusLabel.Caption := '';

  #if UpdateManifestUrl != ""
  UpdateButton := TNewButton.Create(CheckPage);
  UpdateButton.Parent := CheckPage.Surface;
  UpdateButton.Width := ScaleX(108);
  UpdateButton.Height := ScaleY(26);
  UpdateButton.Left := CheckPage.SurfaceWidth - UpdateButton.Width;
  UpdateButton.Top := CheckPage.SurfaceHeight - ScaleY(30);
  UpdateButton.Caption := '检查更新';
  UpdateButton.OnClick := @UpdateButtonClick;
  UpdateStatusLabel.Caption := '当前版本 v{#MyAppVersion}。';
  #else
  UpdateStatusLabel.Caption := '在线更新未配置；可访问项目主页手动下载新版本。';
  #endif

  WizardForm.WelcomeLabel2.Caption :=
    'VMware Locale Hook 通过运行时语言 Hook 显示中文界面，不修改 VMware Workstation 安装目录。' + #13#10 + #13#10 +
    '安装程序将复制运行时文件与语言包，并创建所选快捷方式。建议在继续前关闭 VMware Workstation。';
end;

function ShouldSkipPage(PageID: Integer): Boolean;
begin
  Result := (CheckPage <> nil) and (PageID = CheckPage.ID) and IsSilentMode;
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if (CheckPage <> nil) and (CurPageID = CheckPage.ID) then
  begin
    CheckMemo.Text := ChecksText;
    if UpdateStatusLabel <> nil then
    begin
      if IsUpdateConfigured then
        UpdateStatusLabel.Caption := '当前版本 v{#MyAppVersion}。'
      else
        UpdateStatusLabel.Caption := '在线更新未配置；可访问项目主页手动下载新版本。';
    end;
  end;
  if CurPageID = wpReady then
  begin
    if UpgradeMode = 'update' then
      WizardForm.NextButton.Caption := '升级(&U)'
    else if UpgradeMode = 'repair' then
      WizardForm.NextButton.Caption := '修复(&R)'
    else if UpgradeMode = 'downgrade' then
      WizardForm.NextButton.Caption := '降级安装(&D)'
    else
      WizardForm.NextButton.Caption := '安装(&I)';
  end;
end;

function ApplyMarkerIfPresent(const Dir: String): Boolean;
var
  V, S: String;
  Cmp: Integer;
begin
  Result := False;
  MarkerAbort := False;
  if ExistingVersion <> '' then
    Exit;
  if not ReadInstallMarker(Dir, V, S) then
    Exit;
  Log('Install marker found: version=' + V + ' scope=' + S + ' dir=' + Dir);
  ExistingVersion := V;
  ExistingScope := S;
  ExistingDir := TrimSlash(Dir);
  ExistingSource := 'marker';
  Cmp := CompareVersions('{#MyAppVersion}', ExistingVersion);
  if Cmp < 0 then
  begin
    UpgradeMode := 'downgrade';
    if IsSilentMode then
    begin
      if not HasParam('/FORCE') then
      begin
        Log('ERROR: target directory contains newer version ' + ExistingVersion + '; use /FORCE to downgrade.');
        MarkerAbort := True;
        Exit;
      end;
    end
    else
    begin
      if SuppressibleMsgBox('目标目录中已安装较新版本 v' + ExistingVersion + '。是否降级？', mbConfirmation, MB_YESNO, IDNO) <> IDYES then
      begin
        MarkerAbort := True;
        Exit;
      end;
    end;
  end
  else if Cmp = 0 then
    UpgradeMode := 'repair'
  else
    UpgradeMode := 'update';
  BuildChecksText;
  Result := True;
end;

function NextButtonClick(CurPageID: Integer): Boolean;
var
  Dir, Err: String;
begin
  Result := True;
  if CurPageID <> wpSelectDir then
    Exit;

  Dir := WizardDirValue;
  Err := ValidateInstallDir(Dir);
  if Err <> '' then
  begin
    if IsSilentMode then
      Log('ERROR: ' + Err)
    else
      MsgBox(Err, mbError, MB_OK);
    Result := False;
    Exit;
  end;

  if ExistingVersion = '' then
    ApplyMarkerIfPresent(Dir);
  if MarkerAbort then
  begin
    Result := False;
    Exit;
  end;

  if DirectoryHasEntries(Dir) and (ExistingVersion = '') and (not HasParam('/FORCE')) then
  begin
    if IsSilentMode then
    begin
      Log('ERROR: target directory is not empty and /FORCE was not supplied: ' + Dir);
      Result := False;
      Exit;
    end;
    if SuppressibleMsgBox('目标目录非空：' + #13#10 + Dir + #13#10 + #13#10 +
      '安装程序只会覆盖同名文件，不会删除其他文件。是否继续？', mbConfirmation, MB_YESNO, IDNO) <> IDYES then
    begin
      Result := False;
      Exit;
    end;
  end;

  if IsSilentMode and (UpgradeMode = 'downgrade') and (not HasParam('/FORCE')) then
  begin
    Result := False;
    Exit;
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  FreeBytes, TotalBytes, Required: Int64;
begin
  NeedsRestart := False;
  Result := '';

  if ValidateInstallDir(WizardDirValue) <> '' then
  begin
    Result := ValidateInstallDir(WizardDirValue);
    Exit;
  end;

  if not IsWritableDirectory(WizardDirValue) then
  begin
    Result := '无法写入目标目录：' + WizardDirValue + #13#10 + '请检查权限或选择其他目录。';
    Exit;
  end;

  Required := {#PayloadSize} + 104857600;
  if GetSpaceOnDisk64(WizardDirValue, FreeBytes, TotalBytes) and (FreeBytes < Required) then
  begin
    Result := '目标磁盘可用空间不足。' + #13#10 +
      '需要至少 ' + FormatMegabytes(Required) + '，当前可用 ' + FormatMegabytes(FreeBytes) + '。';
    Exit;
  end;
  if GetSpaceOnDisk64(ExpandConstant('{tmp}'), FreeBytes, TotalBytes) and (FreeBytes < Required) then
  begin
    Result := '临时目录可用空间不足。' + #13#10 +
      '需要至少 ' + FormatMegabytes(Required) + '，当前可用 ' + FormatMegabytes(FreeBytes) + '。';
    Exit;
  end;

  if ExistingVersion = '' then
    ApplyMarkerIfPresent(WizardDirValue);
  if MarkerAbort then
  begin
    Result := '目标目录中的版本比安装程序新，且未允许降级。';
    Exit;
  end;

  if IsFileLocked(AddBackslash(WizardDirValue) + 'vmlh-hook.dll') or
     IsFileLocked(AddBackslash(WizardDirValue) + 'vmlh-run.exe') or
     IsFileLocked(AddBackslash(WizardDirValue) + 'vmlh.exe') then
  begin
    Log('PrepareToInstall: target runtime file is locked by another process.');
    Result := '目标目录中的运行时文件正在被 VMware Workstation 或其他程序使用：' + #13#10 +
      AddBackslash(WizardDirValue) + 'vmlh-hook.dll' + #13#10 + #13#10 +
      '请关闭 VMware Workstation（保存虚拟机工作），确认 vmlh-hook.dll 不再被占用后重试。';
    Exit;
  end;

  if (ExistingVersion <> '') or FileExists(AddBackslash(WizardDirValue) + 'vmlh-run.exe') then
  begin
    Log('PrepareToInstall: existing=' + ExistingVersion + ' vmwareRunning=' + BoolText(IsVmwareRunning));
    if IsVmwareRunning then
    begin
#ifdef VMLH_TEST
      if HasParam('/SKIPRUNNINGCHECK') then
      begin
        Log('TEST MODE: skipping running-VMware check because /SKIPRUNNINGCHECK was supplied.');
      end
      else
#endif
      begin
      Result := '检测到 VMware Workstation 或虚拟网络编辑器正在运行。' + #13#10 +
        '升级/修复前请先关闭 VMware（保存虚拟机工作），然后重试。';
      Exit;
    end;
  end;
end;
end;
