# VMware Locale Hook

VMware Workstation 的界面本地化工具。它通过向 VMware 进程注入一个轻量 Hook DLL，在运行时把 VMware
读取的语言资源动态映射到本地语言包，因此**不需要修改安装目录、不替换任何 VMware 文件**，也不会影响
VMware 的数字签名与升级。

当前内置简体中文（`zh_CN`）与繁体中文（`zh_TW`）语言包；语言包是纯数据，添加其他语言无需改动代码。

## 特性

- Hook 语言资源读取：只重定向 `messages/<locale>/*.vmsg`，不修改安装目录，也不重建 VMware 资源 DLL。
- 覆盖二级界面：注入 `vmnetcfg.exe` 等 UI 子进程；使用内置英文资源，在 LoadString、MessageBox、
  窗口文本和 GDI 绘制边界应用文本桥。
- 中文字形修复：为旧版 Win32/XUI 控件替换 CJK 字体，并替换忽略 `WM_SETFONT` 的旧控件所用的
  `System`/stock 字体，避免方框字。
- 布局修复：翻译后按实际字体测量控件，扩展宽度、长静态文本自动换行并增高，减少截断。
- 官方译文：简体中文优先导入 VMware Workstation 17.6.4 官方 `vmware.vmsg` 与官方
  `vmui-zh_CN.dll` / `vmappsdk-zh_CN.dll` 资源中的译文；官方缺失的 key 人工翻译，禁止机器翻译。
- 翻译审校：提供 `scripts/audit.py` 检查占位符、品牌词、术语、同源多译、长度等，zh_CN 为
  0 error / 0 warning。
- 任意语言：语言包与代码分离，支持叠加、优先级和回退。
- 无感启动：安装后双击桌面快捷方式即可，不带控制台窗口，也无需手动传参数。
- 标准安装器：独立 Inno Setup 安装程序支持安装/升级/卸载、自选路径、快捷方式、VMware/路径校验和可选在线更新。
- 自动定位：从注册表读取 VMware 安装路径与版本，不依赖固定安装目录。
- 稳健降级：语言包词条缺失时显示英文，Hook 注入失败时正常启动原版 VMware。
- 可校验：提供参考文本提取、占位符语义校验、覆盖率报告和语言包构建命令。
- 跨版本：只依赖稳定的语言资源路径契约，不依赖内部函数偏移或特征码。

## 原理

VMware 启动时按 `--locale <tag>` 查找 `messages/<tag>/vmware.vmsg`，并用其中的译文覆盖程序内联的
英文默认值。启动器完成三件事：

1. 合并语言包，写入用户数据目录下的缓存；
2. 用 `ShellExecuteEx` 正常启动 `vmware.exe --locale <tag>`；
3. 立即注入 Hook DLL，对 `CreateFileW` / `GetFileAttributesW` / `LoadLibraryExW` 做后缀匹配，
   把 `vmware.vmsg` 请求改写到缓存；
4. 在 `vmware.exe` 创建 UI 子进程时注入同一 Hook，并为其补充目标 locale；
5. 使用 VMware 内置的英文 UI 资源，在 LoadString、MessageBox、窗口文本和 GDI 绘制边界应用
   文本桥；对话框模板文本在激活后由 Hook 翻译，CJK 文本切换到可显示中文的字体。

配置通过 Hook DLL 旁的 `vmlh-hook.json` 传递（同时写入用户数据目录作为后备），因此不依赖环境变量继承。

## 目录结构

```text
crates/
  vmlh-core        vmsg 编解码、PE 标记提取、语言包合并/校验、路径规划
  vmlh-cli         vmlh 命令行工具
  vmlh-launcher    vmlh-run 启动器与 DLL 注入
  vmlh-hook        注入到 VMware 进程的 Hook DLL
  vmlh-hook-harness Hook 重定向测试宿主（不启动 VMware）
packs/
  zh_CN            简体中文语言包
  zh_TW            繁体中文语言包
scripts/           构建、安装、冒烟测试、资源本地化与翻译辅助脚本
docs/              架构、兼容性与翻译说明
installer/         独立 Inno Setup 安装程序（不加入 Cargo workspace）
```

`text-map.json` 是旧版界面文本桥使用的“英文原文 -> 中文”映射；运行时按源文本匹配，
资源 ID 与 hash key 只在构建期用于定位/追溯。语言包不包含任何 VMware 派生 DLL。

## 构建

需要 Windows 10/11 x64、Rust stable，以及以下任一 C/C++ 工具链：

- MSVC（Visual Studio Build Tools 的 C++ 工作负载）；
- MinGW-w64（例如 WinLibs 解压后的 `bin` 目录）。

使用 MSVC：

```powershell
./scripts/bootstrap.ps1
./scripts/build.ps1
```

使用 MinGW（推荐在未安装 Visual Studio 的机器上）：

```powershell
# 将 -MingwRoot 指向包含 x86_64-w64-mingw32-gcc.exe 的目录，或设置 VMLH_MINGW_ROOT
./scripts/build-gnu.ps1 -MingwRoot <mingw-bin>
./scripts/build-gnu.ps1 -MingwRoot <mingw-bin> -Release
```

发布构建产物位于 `target/x86_64-pc-windows-gnu/release`（或 MSVC 的 `target/release`）。

## 持续集成

仓库包含 GitHub Actions 工作流 `.github/workflows/build.yml`，在 push、pull request 和手动触发时执行：

- 使用 MSVC stable 构建 release 运行时；
- 运行 `cargo test -p vmlh-core`；
- 自动缓存/下载 Inno Setup 6.7.4，构建 `dist/VMLH-Setup-<version>.exe`；
- 运行安装器解耦检查与文件占用锁回归测试；
- 把安装包、`SHA256SUMS.txt` 和 `build-info.txt` 上传为 Actions artifact。

在 GitHub Actions 对应运行页面下载 artifact。手动触发时可以填写 `update_base_url` 以生成在线更新清单；普通 push 不生成 `update.txt`。

## 安装与使用

最终用户运行发布包中的 `VMLH-Setup-<版本>.exe`，按向导操作即可：

- 自动检查 Windows x64、VMware Workstation、现有安装、目标路径和磁盘空间；
- 可选择安装目录；默认仅当前用户，也可选择所有用户；
- 默认创建桌面和开始菜单快捷方式；
- 通过“设置 → 应用 → VMware Locale Hook”或开始菜单卸载；
- 卸载默认保留 `%LOCALAPPDATA%\VMwareLocaleHook` 中的配置、缓存和用户语言包；
- 升级/卸载前请关闭 VMware Workstation，安装器会检查运行时文件占用并提前提示。

开发者从源码构建安装包：

```powershell
./scripts/build-gnu.ps1 -Release
./installer/tools/build.ps1
```

输出为 `dist/VMLH-Setup-<版本>.exe`。首次构建会自动下载并缓存 Inno Setup 6.7.4 到
`installer/.tools/`；静默参数、更新源、测试和发布流程见 [docs/installer.md](docs/installer.md)。

旧脚本 `scripts/install-runtime.ps1` 保留给开发者从构建目录快速安装，不作为最终用户安装方式。

也可以手动启动：

```powershell
vmlh-run.exe                       # 使用默认语言（zh_CN）和随附语言包
vmlh-run.exe --locale zh_TW        # 切换到繁体中文
vmlh-run.exe --pack <dir>          # 使用指定语言包
vmlh-run.exe -- <vmware arguments> # 透传 VMware 参数，例如虚拟机配置路径
```

可选配置文件：用户数据目录下的 `config.json`。

```json
{
  "locale": "zh_CN",
  "packs": ["packs/zh_CN"],
  "installDir": "",
  "reference": ""
}
```

- `locale`：默认语言；
- `packs`：语言包目录，按数组顺序叠加；
- `installDir`：留空则从注册表自动定位；
- `reference`：英文参考快照路径，留空则自动查找。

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
vmlh self-test                                         # 校验官方语言目录的占位符语义
```

- `extract` 扫描安装目录中的二进制，收集 `@&!*@*@(key)English` 形式的默认文本；
- `check` 按“参数索引 → 类型”的语义模型校验 `%s`、`%1$s` 等格式参数，并统计覆盖率；
- `build` 合并叠加语言包，生成 VMware 可读取的 `.vmsg`。

## 语言包

一个语言包是普通目录：

```text
packs/<locale>/
  pack.json
  strings/*.jsonl
  text-map.json       # 运行时文本桥映射（由 pack + UI 资源提取生成）
  glossary.json       # 可选，术语表
  audit-exceptions.json # 可选，经审校的例外
```

`pack.json` 描述 locale、显示名称、优先级、版本范围和资源；`strings/*.jsonl` 每行一条：

```json
{"key":"msg.vmui.preferences","source":"Preferences","target":"首选项","module":"vmware.exe","status":"translated"}
```

未出现在语言包中的 key 会自动回退到 VMware 内联英文；`status` 为 `todo` 或 `rejected` 的条目不参与构建。
条目的 `channel` 为 `catalog`（进入 vmsg）或 `ui`（只进入运行时文本桥，不进入 vmsg）。
zh_CN 由官方 17.6.4 译文（`status: imported-official`）和官方缺失条目的人工翻译
（`status: reviewed`）组成；不再使用机器翻译。zh_TW 由官方 zh_CN 经 OpenCC 派生
（`status: converted-official`），不冒充人工审校。

生成/补全语言包：

```powershell
vmlh extract --out reference.json
python scripts/import_official.py --official "<官方目录>\vmware.vmsg" --reference reference.json --pack packs/zh_CN --out build/official-import
python scripts/build_text_map.py --pack packs/zh_CN --out packs/zh_CN/text-map.json --overrides packs/zh_CN/text-map-overrides.json
```

翻译脚本会保护格式参数、`|HH` 转义、制表符和快捷键标记，并应用术语表；产生的是可用的初始译文，
发布前建议人工复核。

## 测试

```powershell
cargo test -p vmlh-core
```

覆盖 vmsg 编解码、路径映射、格式参数语义校验、语言包加载与叠加。
`vmlh-hook-harness` 可在不启动 VMware 的情况下验证 Hook 重定向：

```powershell
vmlh-hook-harness "<path>/messages/zh_CN/vmware.vmsg"
```

## 旧版界面与资源

部分 VMware 界面（例如首选项页签、虚拟网络编辑器）不读取 `vmware.vmsg`，而是使用编译进
程序的英文对话框/菜单/字符串表。语言包通过以下方式覆盖它们：

- `text-map.json`：英文原文到中文的映射，Hook 在 `LoadString`、`MessageBoxW`、`SetWindowText`、
  `DrawText`、`TextOut` 等边界替换；
- 对话框模板文本在激活后由 Hook 翻译（Static/Button/SysLink），不修改任何 VMware DLL；
- 字体回退与 stock 字体替换：覆盖忽略 `WM_SETFONT` 的旧控件。

英文 UI 资源由 `scripts/extract_official_resources.py` 在构建期从官方 vmui/vmappsdk 与当前
vmware.exe/vmapputil.dll 配对提取；官方缺失的 UI 文本写入人工维护的 `ui-resources.jsonl`。
普通构建/安装无需 MinGW 或任何 VMware 派生 DLL。

## 已知限制

- 只支持 64 位 Windows 与 64 位 VMware Workstation。
- 语言在 VMware 启动时加载，切换语言需要重启 VMware。
- 极少数完全硬编码且未命中映射表的文本仍会保留原文。
- 主窗口的 XUI 自定义标签条由 VMware 自绘，个别窄标签仍可能被 XUI 自身省略；
  Win32 对话框与标准控件由布局引擎处理。
- 旧版 XUI 控件的宽度由 VMware 自绘；本版本已加入标准控件/对话框的测量重排，但不修改
  VMware 自绘控件的内部布局。
- VMware 26.0.1 自身在“配置加密”页空密码点下一步会崩溃，未注入 Hook 的英文原版同样复现，
  不属于本工具引入的问题（证据见 docs/compatibility.md）。
- 运行目录应位于正常用户可写、非低完整性标签的位置；低完整性目录会导致 VMware 自身日志初始化失败。

## 许可

代码采用 MIT OR Apache-2.0。语言包内容随各自 `pack.json` 声明。