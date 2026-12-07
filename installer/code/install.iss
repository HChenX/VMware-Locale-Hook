{ Post-install cleanup and state marker. }

procedure CleanupLegacyArtifacts;
var
  FindRec: TFindRec;
  PacksRoot, PackDir: String;
begin
  PacksRoot := ExpandConstant('{app}\packs');
  DeleteFile(ExpandConstant('{app}\vmlh-hook.json'));
  if not DirExists(PacksRoot) then
    Exit;
  if FindFirst(AddBackslash(PacksRoot) + '*', FindRec) then
  begin
    repeat
      if (FindRec.Name <> '.') and (FindRec.Name <> '..') and
         ((FindRec.Attributes and FILE_ATTRIBUTE_DIRECTORY) <> 0) then
      begin
        PackDir := AddBackslash(PacksRoot) + FindRec.Name;
        DelTree(AddBackslash(PackDir) + 'resources', True, True, True);
        DelTree(AddBackslash(PackDir) + '__pycache__', True, True, True);
        DelTree(AddBackslash(PackDir) + 'audit-exceptions.json', False, True, False);
        DelTree(AddBackslash(PackDir) + 'text-map-overrides.json', False, True, False);
        DelTree(AddBackslash(PackDir) + 'text-map.report.json', False, True, False);
        DelTree(AddBackslash(PackDir) + 'official-overrides.jsonl', False, True, False);
        DelTree(AddBackslash(PackDir) + '*.pyc', False, True, False);
      end;
    until not FindNext(FindRec);
    FindClose(FindRec);
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
  begin
    CleanupLegacyArtifacts;
    WriteInstallMarker;
    Log('Post-install cleanup and install.json marker completed.');
  end;
end;
