{ Optional online update check. Disabled when UpdateManifestUrl is empty. }

function IsUpdateConfigured: Boolean;
begin
  Result := '{#UpdateManifestUrl}' <> '';
end;

procedure SetUpdateStatus(const Text: String);
begin
  if UpdateStatusLabel <> nil then
  begin
    UpdateStatusLabel.Caption := Text;
    UpdateStatusLabel.Update;
  end;
end;

function TrimStr(const S: String): String;
var
  L, R: Integer;
begin
  L := 1;
  R := Length(S);
  while (L <= R) and (S[L] = ' ') do
    Inc(L);
  while (R >= L) and (S[R] = ' ') do
    Dec(R);
  Result := Copy(S, L, R - L + 1);
end;

function ReadUpdateValue(const FileName, Key: String): String;
var
  Lines: TArrayOfString;
  I, P: Integer;
  Line: String;
begin
  Result := '';
  if not LoadStringsFromFile(FileName, Lines) then
    Exit;
  for I := 0 to GetArrayLength(Lines) - 1 do
  begin
    Line := TrimStr(Lines[I]);
    P := Pos('=', Line);
    if P > 0 then
    begin
      if Uppercase(TrimStr(Copy(Line, 1, P - 1))) = Uppercase(Key) then
      begin
        Result := TrimStr(Copy(Line, P + 1, Length(Line) - P));
        Exit;
      end;
    end;
  end;
end;

function OnUpdateDownloadProgress(const Url, FileName: String;
  const Progress, ProgressMax: Int64): Boolean;
var
  Text: String;
begin
  if ProgressMax > 0 then
    Text := IntToStr((Progress * 100) div ProgressMax) + '%'
  else
    Text := IntToStr(Progress) + ' 字节';
  SetUpdateStatus('正在下载... ' + Text);
  Result := True;
end;

procedure UpdateButtonClick(Sender: TObject);
var
  ManifestUrl, ManifestPath, Version, Url, Sha, Notes: String;
  SetupName, Dest, Cmd, Scope: String;
  Code: Integer;
begin
  if not IsUpdateConfigured then
  begin
    SetUpdateStatus('在线更新未配置。');
    Exit;
  end;

  ManifestUrl := '{#UpdateManifestUrl}';
  ManifestPath := ExpandConstant('{tmp}\vmlh-update.txt');
  DeleteFile(ManifestPath);
  try
    SetUpdateStatus('正在检查更新...');
    DownloadTemporaryFile(ManifestUrl, 'vmlh-update.txt', '', @OnUpdateDownloadProgress);
    Version := ReadUpdateValue(ManifestPath, 'version');
    Url := ReadUpdateValue(ManifestPath, 'url');
    Sha := ReadUpdateValue(ManifestPath, 'sha256');
    Notes := ReadUpdateValue(ManifestPath, 'notes');
  except
    SetUpdateStatus('检查更新失败：' + GetExceptionMessage);
    Exit;
  end;

  if (Version = '') or (Url = '') or (Sha = '') then
  begin
    SetUpdateStatus('更新信息无效（缺少 version/url/sha256）。');
    Exit;
  end;

  if CompareVersions(Version, '{#MyAppVersion}') <= 0 then
  begin
    SetUpdateStatus('当前已是最新版本 v{#MyAppVersion}。');
    Exit;
  end;

  if MsgBox('发现新版本 v' + Version + '。' + #13#10 + #13#10 +
    '是否下载并运行更新程序？' + #13#10 + #13#10 +
    '更新说明：' + Notes, mbConfirmation, MB_YESNO) <> IDYES then
  begin
    SetUpdateStatus('已取消更新。');
    Exit;
  end;

  SetupName := 'VMLH-Setup-' + Version + '.exe';
  try
    SetUpdateStatus('正在下载 v' + Version + '...');
    DownloadTemporaryFile(Url, SetupName, Sha, @OnUpdateDownloadProgress);
  except
    SetUpdateStatus('下载失败：' + GetExceptionMessage);
    Exit;
  end;

  Dest := ExpandConstant('{localappdata}\Temp\') + SetupName;
  ForceDirectories(ExtractFileDir(Dest));
  if not FileCopy(ExpandConstant('{tmp}\') + SetupName, Dest, False) then
  begin
    SetUpdateStatus('无法复制更新程序到临时目录：' + Dest);
    Exit;
  end;

  if IsAdminInstallMode then
    Scope := '/ALLUSERS'
  else
    Scope := '/CURRENTUSER';
  Cmd := '/c timeout /t 2 /nobreak >nul & start "" "' + Dest + '" /SILENT /SP- /NORESTART ' + Scope;
  if not Exec(ExpandConstant('{cmd}'), Cmd, '', SW_HIDE, ewNoWait, Code) then
  begin
    SetUpdateStatus('无法启动更新程序，请手动运行：' + Dest);
    Exit;
  end;

  Log('Launched downloaded update: ' + Dest);
  WizardForm.Close;
end;
