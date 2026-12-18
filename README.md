# VMware Locale Hook

VMware Workstation 界面本地化工具。它向 VMware 进程注入一个轻量 Hook DLL，在运行时把 VMware 读取的
语言资源和英文界面文本映射到本地语言包，因此**不修改安装目录、不替换任何 VMware 文件**，也不影响
VMware 的数字签名与自动升级。

仓库内置简体中文（`zh_CN`）与繁体中文（`zh_TW`）语言包。语言包是纯数据，新增语言不需要改代码。

支持 32 位与 64 位 VMware Workstation：VMware Workstation 25H2 的 `vmware.exe` 是 32 位程序，
启动器会读取它的 PE 头并自动切换到匹配架构的运行时（安装包同时提供两种架构）。

## 特性

- **只改读取路径**：Hook `CreateFileW` / `GetFileAttributesW` / `LoadLibraryExW`，把
  `messages\<locale>\*.vmsg` 的读取重定向到合并后的语言包，不写入安装目录。
- **覆盖二级界面**：向 `vmnetcfg.exe` 等 UI 子进程注入同一 Hook；用 VMware 内置的英文资源，
  在 `LoadString`、`MessageBoxW`、窗口文本、菜单、GDI 绘制边界和旧式 ComboBox 文本项
  （如首选项 → 优先级）套用文本桥。虚拟网络编辑器点击“更改设置”触发 UAC 时，会把提权请求
  转交给管理员令牌的 `vmlh-run.exe --vmnetcfg --state-file <vmlh-hook.json>`；管理员启动器按已解析的安装目录、locale、catalog、resources 与 text_map 拉起并注入提权后的 `vmnetcfg.exe`，不重新猜配置，翻译不会丢失。
- **中文字形修复**：按控件替换 CJK 字体，并替换忽略 `WM_SETFONT` 的旧控件（`VMwareStaticLink`）
  所用的 `System`/stock 字体，避免方框字。
- **布局修复**：延迟一次布局，按真实字体测量控件；超宽文本自动换行并下移后续控件，对话框限制在
  工作区内，同一对话框最多扩展 3 次。
- **官方译文**：简体中文以 VMware Workstation 17.6.4 官方 `vmware.vmsg` 与官方
  `vmui-zh_CN.dll` / `vmappsdk-zh_CN.dll` 资源为准，官方缺失或英文已变更的条目人工翻译，不使用机器翻译。
- **可校验**：`vmlh check` 校验格式参数的语义；`scripts/audit.py` 审计占位符、品牌、术语、
  同源多译、长度与未翻译文本。两个语言包当前均为 0 error / 0 warning（`zh_TW` 历史条目仍为
  上游 OpenCC 转换草稿；本次 26H2 新增/修正的 49 条已逐条人工审校并标记 `reviewed`）。
- **26H2 文本补齐**：已按 VMware Workstation 26H2（26.5.0 build 25993741）的英文参考逐条人工
  校订并补齐 32 条漏译、同步 61 条英文源文更新、修正 6 条旧译文。`zh_CN` 的 `vmware.vmsg`
  覆盖 26H2 全部 **6868 / 6868** 条非空英文键；并已在 Windows 11 x64 + 26H2 上安装、启动验证
  中文界面显示正常。详见 `docs/compatibility.md`。
- **稳健降级**：语言包缺词条时显示英文；注入失败时照常启动原版 VMware 并记录原因。
- **架构自适应**：读取 `vmware.exe` 的 PE 头，32 位 VMware 用 `vmlh-run32.exe` + `vmlh-hook32.dll`，
  64 位 VMware 用 `vmlh-run.exe` + `vmlh-hook.dll`，同一个快捷方式即可。
- **无感启动**：安装后双击快捷方式即可，没有控制台窗口，也不需要手动传参数。
- **标准安装器**：独立 Inno Setup 安装程序，支持安装/升级/卸载、自选路径、快捷方式、环境校验和
  可选在线更新。

## 工作原理

1. 启动器从注册表（或 `--install-dir` / `VMLH_INSTALL_DIR`）定位 VMware 安装目录；
2. 读取 `vmware.exe` 的 PE 头判断架构；与当前启动器不一致时，交给同目录下匹配架构的启动器
   （`vmlh-run32.exe` / `vmlh-run.exe`）继续，并把参数与退出码原样传递；
3. 合并语言包，写入 `%LOCALAPPDATA%\VMwareLocaleHook\cache\<版本>\<locale>-<sha16>.vmsg`；
4. 用 `ShellExecuteEx` 以 `vmware.exe --locale <tag>` 正常启动 VMware；
5. 通过 `CreateRemoteThread(LoadLibraryW)` 立即注入同架构的 Hook DLL，赶在 VMware 读取语言目录之前生效；
6. Hook 把 `messages\<locale>\*.vmsg` 的读取改写到第 3 步的缓存文件，并在 VMware 创建同架构 UI 子进程时
   注入同一 Hook、补充 `--locale`。

启动器不等待 VMware 退出，注入失败也不会终止 VMware。

除 vmsg 之外，部分旧界面的文本编译在 `vmware.exe` / `vmapputil.dll` 的资源里。语言包通过
`text-map.json`（英文原文 → 译文）在运行时替换这些文本，字体与布局由 Hook 一并修正。

Hook 的配置写在 DLL 同目录的 `vmlh-hook.json`（同时写一份到用户数据目录作为后备），因此不依赖
`ShellExecuteEx` 是否传递环境变量。

## 安装

最终用户运行发布包中的 `VMLH-Setup-<版本>.exe`：

- 自动检查 Windows x64、VMware Workstation（32 位或 64 位）、现有安装、目标路径和磁盘空间；
- 可选择安装目录；默认仅当前用户，也可选择所有用户；
- 默认创建桌面和开始菜单快捷方式；
- 通过“设置 → 应用 → VMware Locale Hook”或开始菜单卸载；
- 卸载默认保留 `%LOCALAPPDATA%\VMwareLocaleHook` 中的配置、缓存和用户语言包（`/REMOVEDATA` 一并删除）；
- 升级或卸载前请关闭 VMware Workstation，安装器会检查运行时文件占用并提前提示。

静默安装、更新源和测试流程见 [docs/installer.md](docs/installer.md)。

## 使用

安装后双击桌面快捷方式即可。也可以直接运行 `vmlh-run.exe`：

```powershell
vmlh-run.exe                       # 默认语言 zh_CN，使用随附语言包
 vmlh-run.exe --locale zh_TW        # 切换到繁体中文
 vmlh-run.exe --pack <dir>          # 使用指定语言包（可重复，按顺序叠加）
 vmlh-run.exe --vmnetcfg            # 启动虚拟网络编辑器（在界面内提权时继续保留 Hook）
 vmlh-run.exe -- <vmware 参数>      # 透传 VMware 参数，例如虚拟机配置路径
```

可选配置文件 `%LOCALAPPDATA%\VMwareLocaleHook\config.json`：

```json
{
  "locale": "zh_CN",
  "packs": ["packs/zh_CN"],
  "installDir": "",
  "reference": ""
}
```

- `locale`：默认语言；
- `packs`：语言包目录，按数组顺序叠加（相对路径以 `vmlh-run.exe` 所在目录为基准）；
- `installDir`：留空则从注册表自动定位；
- `reference`：英文参考快照路径，留空则自动查找。

命令行参数优先于配置文件。

## 从源码构建

需要 Windows 10/11 x64 与 Rust stable，以及以下任一 C/C++ 工具链：

- MSVC（Visual Studio Build Tools 的 C++ 工作负载）；
- MinGW-w64（例如 WinLibs 解压后的 `bin` 目录）。

运行时需要同时构建 x64 与 x86 两个架构（安装包会一并携带）。

使用 MSVC：

```powershell
./scripts/bootstrap.ps1                          # 安装 Rust 与 VS Build Tools（已装则跳过）
rustup target add i686-pc-windows-msvc           # 32 位运行时需要的目标
./scripts/build.ps1                              # 产物在 target/release 与 target/i686-pc-windows-msvc/release
```

使用 MinGW（未安装 Visual Studio 的机器推荐）：需要 x86_64 与 i686 两套 MinGW-w64。

```powershell
./scripts/build-gnu.ps1 -MingwRoot <x64-bin> -MingwRoot32 <x86-bin>            # debug 产物
./scripts/build-gnu.ps1 -MingwRoot <x64-bin> -MingwRoot32 <x86-bin> -Release   # release 产物
```

产物位于 `target/x86_64-pc-windows-gnu/<profile>` 与 `target/i686-pc-windows-gnu/<profile>`。
缺少 32 位工具链时脚本会告警并只构建 64 位运行时，但打包安装包会失败，因为安装包必须包含两种架构。

构建安装包：

```powershell
./scripts/build-gnu.ps1 -MingwRoot <x64-bin> -MingwRoot32 <x86-bin> -Release
./installer/tools/build.ps1        # 输出 dist/VMLH-Setup-<版本>.exe
```

首次构建会自动下载并缓存 Inno Setup 6.7.4 到 `installer/.tools/`。

## 命令行工具

`vmlh` 提供语言包的完整工具链：

```powershell
vmlh doctor                                            # 环境诊断
vmlh extract --out reference.json                      # 从已安装的 VMware 提取英文参考
vmlh check --pack packs/zh_CN --reference reference.json
vmlh build --pack packs/zh_CN --reference reference.json --out build/zh_CN.vmsg
vmlh packs list
vmlh packs init <locale> --reference reference.json --out packs/<locale>
vmlh packs import --legacy <dir> --out packs/<locale>
vmlh self-test                                         # 用官方语言目录校验占位符语义
vmlh run -- <vmware 参数>                              # 转调 vmlh-run.exe
```

- `extract` 扫描安装目录中的二进制，收集 `@&!*@*@(key)English` 形式的默认文本；
- `check` 按“参数索引 → 类型”的语义模型校验 `%s`、`%1$s` 等格式参数，并统计覆盖率；
- `build` 合并叠加语言包，生成 VMware 可读取的 `.vmsg`；
- `--strict` 让 `check` 把警告也视为失败，`--require-coverage` 要求参考 key 全部翻译。

## 语言包

```text
packs/<locale>/
  pack.json                 # 元数据：locale、显示名、优先级、版本范围
  strings/*.jsonl           # 翻译条目，每行一条
  text-map.json             # 运行时文本桥映射（由 strings 生成）
  text-map-overrides.json   # 同一英文原文有多种译法时的显式选择
  official-overrides.jsonl  # 可选：官方译文的修正记录（每条带 reason）
  glossary.json             # 可选：术语表
  audit-exceptions.json     # 可选：经审校的审计例外
```

条目格式：

```json
{"key":"msg.vmui.preferences","source":"Preferences","target":"首选项","module":"vmware.exe","status":"imported-official","channel":"catalog"}
```

- `channel` 为 `catalog` 的条目进入 `vmware.vmsg`；为 `ui` 的条目只进入运行时文本桥；
- `status` 为 `todo` 或 `rejected` 的条目不参与构建；
- 未出现在语言包中的 key 自动回退到 VMware 内联英文。

条目来源与状态、占位符规则、审计流程见 [docs/translation-guide.md](docs/translation-guide.md)，
官方译文的导入流程见 [docs/official-import.md](docs/official-import.md)。

## 测试

```powershell
cargo test -p vmlh-core        # vmsg 编解码、路径映射、格式参数语义、语言包加载与叠加
```

翻译审计（需要一份英文参考快照）：

```powershell
vmlh extract --out reference.json
python scripts/audit.py --pack packs/zh_CN --locale zh_CN \
  --reference reference.json --text-map packs/zh_CN/text-map.json --strict
```

`vmlh-hook-harness` 可以在不启动 VMware 的情况下验证 Hook 重定向：

```powershell
$env:VMLH_HOOK_ABI=1; $env:VMLH_CATALOG=<catalog>; $env:VMLH_HOOK_DLL=<vmlh-hook.dll>
vmlh-hook-harness "<安装目录>\messages\zh_CN\vmware.vmsg"
```

`scripts/smoke.ps1` 在已安装 VMware 的机器上做端到端验证（启动、确认重定向、确认安装目录未被修改）。

## 目录结构

```text
crates/
  vmlh-core          vmsg 编解码、PE 标记提取、语言包合并/校验、路径规划
  vmlh-cli           vmlh 命令行工具
  vmlh-launcher      vmlh-run 启动器与 DLL 注入
  vmlh-hook          注入到 VMware 进程的 Hook DLL
  vmlh-hook-harness  Hook 重定向测试宿主（不启动 VMware）
packs/               zh_CN / zh_TW 语言包
scripts/             构建、安装、冒烟测试、资源本地化与翻译辅助脚本
installer/           独立 Inno Setup 安装程序（不在 Cargo workspace 中）
docs/                架构、兼容性、Hook 点位、安装程序与翻译文档
```

## 运行时文件

| 文件 | 架构 | 用途 |
|---|---|---|
| `vmlh.exe` | x64 | 命令行工具 |
| `vmlh-run.exe` | x64 | 启动器入口；VMware 是 32 位时转交 `vmlh-run32.exe` |
| `vmlh-hook.dll` | x64 | 注入 64 位 VMware 进程 |
| `vmlh-run32.exe` | x86 | 32 位 VMware 的启动器 |
| `vmlh-hook32.dll` | x86 | 注入 32 位 `vmware.exe` 及其 32 位子进程 |

## 已知限制

- 只支持 64 位 Windows；VMware Workstation 本身可以是 32 位或 64 位。
- 语言在 VMware 启动时加载，切换语言需要重启 VMware。
- 完全硬编码且未命中映射表的文本仍会保留英文。
- 32 位 VMware 的 64 位助手进程（例如 `x64\vmware-vmx.exe`）无法被 32 位 Hook 注入，
  它们写入 `vmware.log` 的消息保持英文；界面本地化不受影响。
- 主窗口的 XUI 自定义标签条由 VMware 自绘，个别窄标签仍可能被 XUI 自身省略；本工具不修改
  VMware 自绘控件的内部布局。
- 运行目录需位于正常用户完整性标签且当前用户可写的位置，否则 VMware 自身可能无法初始化日志。
- VMware 26.0.1 在“配置加密”页空密码点下一步会崩溃，未注入 Hook 的英文原版同样复现，
  不属于本工具引入的问题，详见 [docs/compatibility.md](docs/compatibility.md)。

## 文档

| 文档 | 内容 |
|---|---|
| [docs/architecture.md](docs/architecture.md) | 数据流、模块划分、Hook 配置与失败语义 |
| [docs/hook-points.md](docs/hook-points.md) | Hook 了哪些 API、为什么、约束是什么 |
| [docs/translation-guide.md](docs/translation-guide.md) | 语言包格式、占位符规则、审计与审校流程 |
| [docs/official-import.md](docs/official-import.md) | 官方译文与 UI 资源的导入步骤 |
| [docs/compatibility.md](docs/compatibility.md) | 已验证环境、指标与已知上游问题 |
| [docs/installer.md](docs/installer.md) | 安装器构建、检查矩阵、静默参数与更新 |

## 许可

代码采用 MIT OR Apache-2.0。语言包内容随各自 `pack.json` 声明（当前为 CC-BY-SA-4.0）。
