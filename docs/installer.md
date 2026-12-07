# VMware Locale Hook 安装程序

## 概览

安装程序使用 Inno Setup 6.7.4 构建，输出单个 VMLH-Setup-<版本>.exe，用于替代最终用户手动运行 PowerShell 脚本。它提供：

- 安装、升级、修复和卸载；
- 自选安装目录，默认仅当前用户，可选所有用户；
- 桌面和开始菜单快捷方式；
- 系统、VMware Workstation、现有安装、路径、磁盘和运行中进程检查；
- 标准“应用和功能”卸载入口；
- 可选的在线更新检查；
- 中文安装界面。

安装程序位于独立的 installer/ 目录，不加入 Cargo workspace，不引用 vmlh-core 或其他 Rust crate。它只消费“暂存 payload”目录，见“解耦与维护”。

## 目录结构

    installer/
      version.txt                  安装器/产品版本
      setup.iss                    Inno Setup 主脚本
      code/
        common.iss                 状态、版本比较、路径/注册表/进程辅助
        checks.iss                 系统、VMware、现有安装、路径、磁盘、进程检查
        install.iss                安装后清理和 install.json 标记
        update.iss                 可选在线更新
        uninstall.iss              卸载检查与用户数据清理
      langs/ChineseSimplified.isl  Inno Setup 6.7.4 官方中文翻译
      resources/vmlh.ico           安装器图标
      tools/
        bootstrap.ps1              查找/下载/缓存 Inno Setup
        stage-payload.ps1          从发布运行时和语言包生成 payload
        build.ps1                  生成配置、编译安装包、输出哈希
        test-install.ps1           隔离的静默安装/升级/卸载测试
        test-update.ps1            更新清单生成校验
        check-decoupling.ps1       安装器与核心解耦检查
        make-icon.ps1              图标生成脚本
      generated/BuildConfig.iss    构建生成，gitignore
      obj/                         暂存和测试中间文件，gitignore
      .tools/                      本地 Inno Setup 编译器缓存，gitignore

## 构建

前提：

- Windows 10/11 x64；
- PowerShell 5.1 或 PowerShell 7；
- 已生成发布运行时：
  - x64：`target/x86_64-pc-windows-gnu/release` 或 `target/release`，包含 `vmlh.exe`、`vmlh-run.exe`、`vmlh_hook.dll`；
  - x86：`target/i686-pc-windows-gnu/release` 或 `target/i686-pc-windows-msvc/release`，包含 `vmlh-run.exe`、`vmlh_hook.dll`；
- 语言包位于仓库 packs/。

两个架构都必须存在：VMware Workstation 25H2 的 `vmware.exe` 是 32 位，只用 64 位运行时无法本地化它。

推荐构建命令：

    ./scripts/build-gnu.ps1 -MingwRoot <x64-bin> -MingwRoot32 <x86-bin> -Release
    ./installer/tools/build.ps1

首次构建时 build.ps1 会调用 bootstrap.ps1：

- 优先查找 installer/.tools/InnoSetup6/ISCC.exe、已安装的 Inno Setup 6/7 或 -InnoSetupPath；
- 找不到时从官方 GitHub Release 下载 Inno Setup 6.7.4，并校验固定 SHA-256：
  a549929319f9120716677c685535ca4671e4b937b5fdc87e2585f32d8eb30e8c；
- 正常静默安装到 installer/.tools/InnoSetup6；如果当前环境拒绝安装器的注册表/目录操作，则改用“边复制边硬链接”的提取回退，把编译器文件缓存到同一目录；
- 可用 -NoBootstrap 禁止自动准备，此时必须通过 -InnoSetupPath 指定 ISCC.exe。

常用参数：

| 参数 | 说明 |
|---|---|
| -RuntimeDir | x64 发布运行时目录；省略时自动查找 release/debug 目录 |
| -RuntimeDir32 | x86 发布运行时目录；省略时自动查找 i686 的 release/debug 目录 |
| -PacksDir | 语言包根目录，默认仓库 packs/ |
| -Version | 安装器版本；默认 installer/version.txt，必须是 major.minor.patch |
| -OutputDir | 输出目录，默认 dist/ |
| -UpdateBaseUrl | 发布基地址；提供时生成 dist/update.txt 并嵌入更新清单地址 |
| -UpdateManifestUrl | 直接指定 update.txt 的完整 URL；省略时由 UpdateBaseUrl 推导 |
| -TestMode | 构建隔离测试版：独立 AppId、无注册表写入、独立数据目录/快捷方式名 |
| -NoBootstrap | 不使用自动 Inno Setup 准备流程 |
| -InnoSetupPath | 指定 ISCC.exe 路径 |

构建产物：

    dist/VMLH-Setup-<版本>.exe
    dist/update.txt          仅提供 -UpdateBaseUrl 时生成
    dist/SHA256SUMS.txt
    dist/build-info.txt

installer/version.txt 是安装器版本来源。发布时同时提升运行时版本和安装器版本；Inno 的 AppId 固定不变，否则升级/卸载关系会断裂。

## payload 暂存规则

stage-payload.ps1 只复制运行时需要的文件：

- vmlh.exe、vmlh-run.exe（x64）；
- vmlh*hook.dll（x64），复制并重命名为 vmlh-hook.dll；
- 32 位运行时的 vmlh-run.exe 与 vmlh*hook.dll，复制并重命名为 vmlh-run32.exe 与 vmlh-hook32.dll；
- 每个语言包的 pack.json、glossary.json、text-map.json、strings/**/*.jsonl，以及可选的根目录 vmware.vmsg。

不复制：resources/、__pycache__/、*.pyc、audit-exceptions.json、text-map-overrides.json、text-map.report.json、official-overrides.jsonl、vmlh-hook.json、reference.json 和 vmlh-hook-harness.exe。

暂存脚本会：

- 校验 vmlh.exe、vmlh-run.exe、vmlh-hook.dll 为 AMD64 PE，vmlh-run32.exe、vmlh-hook32.dll 为 i386 PE；
- 校验每个 pack.json 的 locale 与目录名一致，且 resources 字段为空；
- 要求 zh_CN 语言包存在；
- 生成 installer/obj/payload-manifest.json，包含文件 SHA-256、大小和 PayloadId，供测试与构建使用。

安装后目录：

    <InstallDir>\
      vmlh.exe
      vmlh-run.exe            (x64)
      vmlh-hook.dll           (x64)
      vmlh-run32.exe          (x86)
      vmlh-hook32.dll         (x86)
      vmlh.ico
      packs\zh_CN\...
      packs\zh_TW\...
      install.json          安装器自己的版本/范围标记
      unins000.exe          Inno 卸载器
      unins000.dat

不安装 vmlh-hook.json；它由启动器首次运行生成。安装器不写入、不删除 VMware Workstation 安装目录。

## 安装流程

全新安装：

1. 安装范围选择（仅当前用户/所有用户）。
2. 欢迎页。
3. 环境检查页：显示安装器版本、Windows、VMware 路径/版本/架构、messages 目录、现有安装、安装类型、payload 大小和目标磁盘空间；配置更新源时显示“检查更新”。
4. 选择目标位置页。
5. 附加任务页：桌面快捷方式、开始菜单快捷方式（默认均勾选）。
6. 准备安装页。
7. 安装进度页。
8. 完成页：安装路径、可选“启动 VMware Workstation”。

已安装时：

- 通过私有注册表键（生产模式）或目标目录 install.json（测试模式/回退）识别现有版本；
- 更高版本 → 升级；相同版本 → 修复/重新安装；更低版本 → 默认拒绝，/FORCE 允许降级；
- 生产模式使用 Inno 的 UsePreviousAppDir/UsePreviousTasks/UsePreviousPrivileges 保留目录、快捷方式选择和安装范围；
- 升级前如果检测到 VMware 正在运行，要求先关闭，不自动结束进程；安装器还会检查目标运行时文件（vmlh-hook.dll、vmlh-run.exe、vmlh.exe）的删除锁，提前拒绝并给出明确提示。

默认安装目录：

- 当前用户：%LOCALAPPDATA%\Programs\VMware Locale Hook
- 所有用户：C:\Program Files (x86)\VMware Locale Hook

安装器是 32 位模式的 Inno Setup 安装包（未设置 ArchitecturesInstallIn64BitMode），因此“所有用户”
安装落在 Program Files (x86)，私有注册表键位于 HKLM\Software\WOW6432Node\VMwareLocaleHook。
这不影响功能：安装目录里只有 64 位运行时文件，程序按绝对路径启动，注册表键只被安装器和冒烟脚本读取。
改成 64 位模式需要先清理旧键，见“已知限制”。

快捷方式：

- 桌面：VMware Workstation.lnk，目标 <InstallDir>\vmlh-run.exe；
- 开始菜单：VMware Locale Hook\VMware Workstation.lnk 和 卸载 VMware Locale Hook.lnk；
- 图标优先 VMware 的 vmware.exe，否则使用安装的 vmlh.ico。

注册表：

- HKCU\Software\VMwareLocaleHook（当前用户）或 HKLM\Software\WOW6432Node\VMwareLocaleHook（所有用户）：InstallDir、Version、Scope、PayloadId，卸载时删除；
- Inno 自动创建 ...\Uninstall\<AppId>_is1 应用和功能入口；
- 测试版使用独立 AppId、VMwareLocaleHook.Test 键和独立快捷方式名，不污染生产安装。

## 检查矩阵

| 检查 | 行为 |
|---|---|
| Windows 10+ x64 | 不满足则阻止 |
| ARM64 主机 | 阻止；VMware Workstation 不支持 ARM64 宿主 |
| VMware 已安装 | 交互式询问是否继续；静默模式失败，除非 /SKIPVMCHECK |
| VMware 架构 | 32 位与 64 位都支持；安装包同时携带两种架构的运行时 |
| VMware 版本 17–26 | 范围外仅警告，允许继续 |
| messages 目录 | 缺失仅警告 |
| 现有安装版本 | 升级/修复；较新版本默认拒绝降级 |
| 当前用户与所有用户双安装 | 阻止，提示先卸载其中一个 |
| 目标路径 | 拒绝盘根、UNC、网络/可移动盘、>200 字符、与 Windows/VMware/用户数据目录重叠 |
| 目标目录可写 | 阻止 |
| 目标目录非空且不是现有安装 | 交互式确认；静默模式需要 /FORCE |
| 目标/临时磁盘空间 | 需要 payload 大小 + 100 MB |
| 升级/修复时 VMware 运行 | 提示关闭后重试；不自动结束进程 |
| 升级/卸载时运行时文件被占用 | 检查 vmlh-hook.dll/vmlh-run.exe/vmlh.exe 的删除锁；被占用则退出，不覆盖、不半卸载 |
| 旧版脚本安装 | 仅提示，不自动删除 |
| 已知构建期文件 | 安装后清理 packs/*/resources、audit 文件、缓存文件 |

## 静默模式与退出码

标准 Inno 参数：

    VMLH-Setup-<版本>.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART \
      /DIR="D:\Tools\VMLH" /TASKS="desktopicon,startmenuicon" /LOG="C:\Temp\vmlh-install.log"

- /SILENT：显示进度但不询问；/VERYSILENT：不显示界面；
- /DIR=：安装目录；/TASKS=：快捷方式选择，空值表示都不创建；
- /ALLUSERS 或 /CURRENTUSER：显式选择安装范围；
- /LOG=：日志路径；/SP-：跳过启动提示；/NORESTART：不重启。

自定义参数：

- /SKIPVMCHECK：静默安装时未检测到 VMware 也继续；
- /FORCE：允许降级、允许目标目录非空；
- /REMOVEDATA：仅卸载器使用，同时删除当前用户的配置/日志/缓存/用户语言包；
- /SKIPRUNNINGCHECK：仅测试构建（-TestMode）支持，用于在 VMware 正在运行时执行自动化升级/卸载测试；生产构建忽略该参数。

退出码以 Inno Setup 为准，常见值：0 成功；1 初始化/检查失败；2 用户取消；3/4 安装失败；5 安装中取消；7 需要管理员权限或准备安装失败；8 准备安装失败。失败详情见 /LOG 文件。

## 更新

### 离线升级

运行更新版本的 VMLH-Setup-<新版本>.exe 即可。安装器读取现有版本并执行升级/修复，保留：

- 安装目录（生产模式由 UsePreviousAppDir 决定）；
- 快捷方式选择；
- 安装范围；
- %LOCALAPPDATA%\VMwareLocaleHook 中的配置、日志、缓存和用户语言包。

默认拒绝降级；/FORCE 允许降级。

### 在线检查（可选）

在线更新默认不启用。构建时提供 -UpdateBaseUrl 和/或 -UpdateManifestUrl，安装器环境检查页会出现“检查更新”按钮；只有用户点击才会发起网络请求。

更新清单 update.txt 使用 INI 文本，由 build.ps1 生成：

    [update]
    version=0.2.0
    url=https://example.com/vmlh/VMLH-Setup-0.2.0.exe
    sha256=<安装包的 SHA-256>
    notes=https://example.com/vmlh/releases
    published=2026-12-07T13:00:00Z

点击“检查更新”后：

1. 下载并解析 update.txt；
2. 与当前安装器版本比较，仅提示更新版本；
3. 用户确认后调用 Inno 的 DownloadTemporaryFile 下载安装包，并由 Inno 强制校验 sha256；
4. 复制到 %LOCALAPPDATA%\Temp，通过隐藏 cmd 延迟约 2 秒启动：/SILENT /SP- /NORESTART，并带上 /ALLUSERS 或 /CURRENTUSER 保持安装范围；
5. 当前安装器关闭，新安装器按离线升级流程执行。

失败处理：网络失败、清单格式错误、缺少 sha256、下载启动失败都只显示提示，不修改当前安装；用户可继续当前安装流程。

托管与发布：

- 当前项目的远端仓库未公开可访问，因此默认构建不配置更新 URL；
- 发布时把 dist/update.txt 和安装包一起上传到任意 HTTPS 静态地址；
- 使用 -UpdateBaseUrl https://host/path 构建，即可让安装器检查 https://host/path/update.txt；
- Notes 地址会显示在更新确认框中。

## 卸载

入口：

- Windows 设置 → 应用 → VMware Locale Hook；
- 开始菜单 → VMware Locale Hook → 卸载 VMware Locale Hook；
- <InstallDir>\unins000.exe。

流程：

1. 检查 vmware.exe、vmnetcfg.exe、vmware-vmx.exe 是否运行；运行则提示关闭并退出（不自动结束进程）；
2. Inno 标准卸载确认；
3. 询问是否同时删除用户配置/日志/缓存/用户语言包，默认保留；静默卸载默认保留，/REMOVEDATA 删除；
4. 删除安装文件、快捷方式、ARP 和私有注册表键、install.json 以及运行时生成的 vmlh-hook.json；
5. 不删除用户自己放入安装目录的文件，不删除 VMware 安装目录。

注意：卸载器不使用 Restart Manager，因此运行中检查由脚本完成。卸载前会检查 vmlh-hook.dll/vmlh-run.exe/vmlh.exe 的删除锁；任一文件仍被 VM 或其它进程占用时，卸载器会在删除前退出，不会留下半卸载状态。关闭 VMware（保存虚拟机工作）后重新运行卸载即可。用户数据提示中的路径是展开后的实际本地路径，不是 %LOCALAPPDATA% 字面量。

## 测试

自动化测试：

    ./installer/tools/test-install.ps1
    ./installer/tools/test-update.ps1
    ./installer/tools/test-lock.ps1
    ./installer/tools/check-decoupling.ps1

test-install.ps1 会先用 -TestMode 构建隔离版本，然后在 installer/obj/test-runs/<guid> 中执行：

- 全新静默安装、payload 哈希校验、install.json、vmlh doctor/packs/run 检查；
- 修复、升级（版本变化）、降级拒绝、/FORCE 强制降级；
- VMware 运行中拒绝升级；
- Windows/VMware 目录、超长路径拒绝；非空目录确认与 /FORCE；
- 卸载文件清理、默认保留用户数据、/REMOVEDATA；
- 快捷方式创建/删除（受限环境会降级为警告）。

测试隔离：

- 测试版使用独立 AppId、注册表键 VMwareLocaleHook.Test、数据目录 VMwareLocaleHook.Test、快捷方式名 VMware Workstation (VMLH Test)；
- 不触碰生产安装、生产注册表键和真实桌面快捷方式；
- 测试临时目录放在 installer/obj/test-runs，避免受限环境对 %TEMP% 的重定向限制。

隔离测试只验证文件安装、检查、升级判定、修复、降级策略、卸载文件清理和数据目录逻辑；注册表与快捷方式依赖标准 Inno 指令，
需在普通 Windows 用户会话做最终手工验证（见上面的验收清单）。

手工验收清单（发布前在普通 Windows 用户会话执行）：

- 交互式安装：欢迎/检查/目录/任务/完成页中文、无截断、按钮可用；100%/125%/150% DPI；
- 桌面与开始菜单快捷方式存在，双击 vmlh-run.exe 启动 VMware 并显示中文；
- 应用和功能中存在 VMware Locale Hook，卸载入口可用；卸载后快捷方式和安装文件消失；
- 标准用户仅当前用户安装无 UAC；所有用户安装触发 UAC；机器级升级沿用范围；
- 未安装 VMware 的机器：交互式提示后可继续，静默需 /SKIPVMCHECK；
- VMware 运行中升级/卸载被阻止；
- 旧版脚本安装存在时只提示、不删除；
- 在线更新在本地 HTTP 服务器和公共 HTTPS 地址上各验证一次；
- 未签名安装包的 SmartScreen 行为；发布建议 Authenticode 签名。

## 故障排查

- 安装日志：使用 /LOG="路径" 重新运行；Inno 默认也会在临时目录生成 Setup Log。
- 临时目录错误（无法创建 is-*.tmp）：把 %TEMP%/%TMP% 指向普通本地可写目录后重试。
- 注册表/快捷方式访问被拒绝：确认不是在受限或沙箱会话中运行；测试模式（-TestMode）可绕过注册表写入。
- 升级/重装提示 vmlh-hook.dll 正在被占用：关闭 VMware Workstation 和虚拟网络编辑器，确认没有 vmware.exe/VMware 窗口后重试；0.1.1 安装器会在覆盖前检查文件锁，不会弹出 Inno 的覆盖失败对话框。
- 卸载提示运行时文件被占用：关闭 VMware 后重新运行卸载程序；0.1.1 卸载器在删除前退出，不会留下半卸载目录。若旧版本已经留下 vmlh-hook.dll/vmlh-hook.json，关闭 VMware 后运行 0.1.1 安装程序覆盖安装，再卸载。
- 安装范围冲突：先在“应用和功能”卸载旧范围，再重新安装。
- 升级被拒绝：当前安装版本比安装程序新；使用 /FORCE 强制降级，或使用更新版本安装器。
- 更新检查失败：确认 UpdateManifestUrl 使用 HTTPS/可访问地址、清单字段完整、sha256 与安装包一致。
- SmartScreen：未签名安装包可能被提示；用 SHA256SUMS.txt 校验，发布前建议签名。

## GitHub Actions

仓库根目录的 .github/workflows/build.yml 在 push、pull request 和手动触发（workflow_dispatch）时构建安装包。

工作流步骤：

- windows-latest + MSVC stable；
- ./scripts/build.ps1 -Release 构建运行时；
- cargo test -p vmlh-core；
- 缓存并自动准备 Inno Setup 6.7.4；
- ./installer/tools/build.ps1 构建安装包；
- ./installer/tools/check-decoupling.ps1；
- ./installer/tools/test-lock.ps1 锁冲突回归测试；
- 上传 artifact。

Artifact 名称为 VMLH-Setup-<version>，包含：

    dist/VMLH-Setup-<version>.exe
    dist/SHA256SUMS.txt
    dist/build-info.txt
    dist/update.txt            仅手动触发并填写 update_base_url 时

手动触发工作流时可以填写 update_base_url，构建器会生成对应的 update.txt 并把清单地址嵌入安装器；普通 push 不生成更新清单。

CI 不运行 test-install.ps1，因为 GitHub 托管 runner 没有安装 VMware Workstation；安装器的端到端检查仍需在安装了 VMware 的 Windows 机器上执行。CI 负责编译、核心测试、解耦检查和安装包产物。

## 发布清单

1. 提升 installer/version.txt，并构建对应运行时；
2. 运行 ./installer/tools/test-install.ps1、test-update.ps1、check-decoupling.ps1；
3. 构建正式安装包：./installer/tools/build.ps1 -UpdateBaseUrl https://host/path；
4. 在普通 Windows 用户会话完成手工验收清单；
5. 可选：Authenticode 签名（当前构建脚本未内置签名，需在发布流程中单独执行，并重新生成 update.txt 哈希）；
6. 上传 dist/VMLH-Setup-<版本>.exe 和 dist/update.txt；
7. 公布 SHA256SUMS.txt；
8. 不要修改 Inno AppId；不要删除旧版本安装包（便于回滚）。

## 解耦与维护

- 安装器只读取 installer/obj/payload 和 payload-manifest.json，不知道 vmsg、Pack、Hook、注册表定位等核心实现；
- VMware 检测在 installer/code/common.iss 中独立实现，使用稳定的注册表/文件契约；
- 核心新增运行时文件时，只修改 stage-payload.ps1 的允许清单；
- check-decoupling.ps1 静态检查 installer 源码不引用 vmlh-core、crates/ 或 Cargo.toml；
- 安装器不在 Cargo workspace 中，构建安装器不需要修改 Cargo.toml。

## 已知限制

- 仅支持 Windows 10/11 x64 和 64 位 VMware Workstation；不支持 ARM64 宿主或 32 位 VMware。
- 安装器界面当前仅中文。
- 在线更新默认不启用，需发布时配置更新源；不提供自动后台更新。
- 安装包默认未签名；SmartScreen 行为取决于发布签名。
- 旧版 install-runtime.ps1 安装不会被自动迁移/删除；新安装默认使用不同目录，只提示用户。
- “所有用户”安装位于 Program Files (x86)，普通用户无法在安装目录写入 vmlh-hook.json 侧车；核心已有回退到
  %LOCALAPPDATA%\VMwareLocaleHook\hook.json 的逻辑。
- 安装器未启用 ArchitecturesInstallIn64BitMode，因此是 32 位模式安装包。切换到 64 位模式前必须先迁移
  已安装的 0.1.x：清理 HKLM\Software\WOW6432Node\VMwareLocaleHook，否则升级时会被判定为双范围安装。
- 卸载器删除用户数据依赖当前用户权限；受限环境可能拒绝删除，普通用户会话正常。
