#include "generated\BuildConfig.iss"

[Setup]
AppId={#MyAppId}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#ProjectUrl}
AppSupportURL={#ProjectUrl}
AppUpdatesURL={#ProjectUrl}
AppComments=VMware Workstation 界面本地化工具；不修改 VMware 安装目录。
DefaultDirName={autopf}\VMware Locale Hook
DefaultGroupName={#MyGroupName}
DisableProgramGroupPage=yes
DisableDirPage=no
DisableWelcomePage=no
AllowNoIcons=yes
AllowUNCPath=no
AllowRootDirectory=no
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog commandline
UsePreviousAppDir=yes
UsePreviousTasks=yes
UsePreviousPrivileges=yes
CloseApplications=no
RestartApplications=no
ArchitecturesAllowed=x64compatible
MinVersion=10.0
OutputDir={#OutputDir}
OutputBaseFilename={#OutputBaseFilename}
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
WizardSizePercent=110
ShowLanguageDialog=no
SetupLogging=yes
SetupIconFile=resources\vmlh.ico
Uninstallable=yes
UninstallDisplayName={#MyAppName}
UninstallDisplayIcon={app}\vmlh.ico
VersionInfoVersion={#MyAppVersionQuad}
VersionInfoCompany={#MyAppPublisher}
VersionInfoDescription={#MyAppName} Setup
VersionInfoProductName={#MyAppName}
VersionInfoProductVersion={#MyAppVersion}

#ifdef VMLH_TEST
CreateUninstallRegKey=no
#else
CreateUninstallRegKey=yes
#endif

[Languages]
Name: "chinesesimplified"; MessagesFile: "langs\ChineseSimplified.isl"

[CustomMessages]
AdditionalIcons=附加任务：
CreateDesktopIcon=创建桌面快捷方式(&D)
CreateStartMenuIcon=创建开始菜单快捷方式(&S)
LaunchProgram=启动 VMware Workstation

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: checkedonce
Name: "startmenuicon"; Description: "{cm:CreateStartMenuIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: checkedonce

[Files]
Source: "{#PayloadDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "resources\vmlh.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autodesktop}\{#MyShortcutName}"; Filename: "{app}\vmlh-run.exe"; WorkingDir: "{app}"; IconFilename: "{code:GetIconPath}"; Comment: "Launch VMware Workstation with the locale hook"; Tasks: desktopicon
Name: "{autoprograms}\{#MyGroupName}\{#MyShortcutName}"; Filename: "{app}\vmlh-run.exe"; WorkingDir: "{app}"; IconFilename: "{code:GetIconPath}"; Comment: "Launch VMware Workstation with the locale hook"; Tasks: startmenuicon
Name: "{autoprograms}\{#MyGroupName}\卸载 VMware Locale Hook"; Filename: "{uninstallexe}"; Tasks: startmenuicon

#ifndef NoRegistry
[Registry]
Root: HKA; Subkey: "Software\{#MyAppKey}"; ValueType: string; ValueName: "InstallDir"; ValueData: "{app}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\{#MyAppKey}"; ValueType: string; ValueName: "Version"; ValueData: "{#MyAppVersion}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\{#MyAppKey}"; ValueType: string; ValueName: "Scope"; ValueData: "{code:GetInstallScopeForCode}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\{#MyAppKey}"; ValueType: string; ValueName: "PayloadId"; ValueData: "{#PayloadId}"; Flags: uninsdeletekey
#endif

[UninstallDelete]
Type: files; Name: "{app}\install.json"
Type: files; Name: "{app}\vmlh-hook.json"

[Run]
Filename: "{app}\vmlh-run.exe"; Description: "{cm:LaunchProgram}"; Flags: nowait postinstall skipifsilent runasoriginaluser; Check: CanLaunchVmware

[Code]
#include "code\common.iss"
#include "code\checks.iss"
#include "code\install.iss"
#include "code\update.iss"
#include "code\uninstall.iss"
