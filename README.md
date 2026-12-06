# VMware Locale Hook

VMware Workstation 的界面本地化工具。它通过向 VMware 进程注入一个轻量 Hook DLL，在运行时把 VMware
读取的语言资源动态映射到本地语言包，因此**不需要修改安装目录、不替换任何 VMware 文件**，也不会影响
VMware 的数字签名与升级。

当前内置简体中文（`zh_CN`）与繁体中文（`zh_TW`）语言包；语言包是纯数据，添加其他语言无需改动代码。

## 特性

- Hook 语言资源读取：重定向 `messages/<locale>/*.vmsg` 与语言资源 DLL，不修改安装目录。
- 覆盖二级界面：注入 `vmnetcfg.exe` 等 UI 子进程，并为缺少中文资源 DLL 的旧版界面提供运行时文本桥。
- 中文字形修复：为旧版 Win32/XUI 控件替换 CJK 字体，避免方框字。
- 任意语言：语言包与代码分离，支持叠加、优先级和回退。
- 无感启动：安装后双击桌面快捷方式即可，不带控制台窗口，也无需手动传参数。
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
   把语言资源请求改写到缓存或语言包资源；
4. 在 `vmware.exe` 创建 UI 子进程时注入同一 Hook，并为其补充目标 locale；
5. 对通过资源 DLL 或硬编码文本显示的旧版界面，在窗口文本 / GDI 绘制边界应用文本桥，
   同时对 CJK 文本切换到可显示中文的字体。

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
```

语言包内的 `resources/` 放置可选的 `vmui-*.dll` / `vmappsdk-*.dll`，`text-map.json`
是旧版界面文本桥使用的“原文 -> 译文”映射。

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

## 安装与使用

```powershell
./scripts/install-runtime.ps1
```

脚本会把可执行文件、Hook DLL 与语言包安装到当前用户的
`%LOCALAPPDATA%\Programs\VMLH`，并创建桌面快捷方式 **VMware Workstation**。
之后双击快捷方式即可，不需要命令行参数。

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
  resources/          # 可选，翻译后的 vmui/vmappsdk 资源 DLL
  glossary.json       # 可选，术语表
```

`pack.json` 描述 locale、显示名称、优先级、版本范围和资源；`strings/*.jsonl` 每行一条：

```json
{"key":"msg.vmui.preferences","source":"Preferences","target":"首选项","module":"vmware.exe","status":"translated"}
```

未出现在语言包中的 key 会自动回退到 VMware 内联英文；`status` 为 `todo` 或 `rejected` 的条目不参与构建。
内置语言包由术语表约束的机器翻译生成，欢迎人工审校并通过 `status: reviewed` 标记。

生成/补全语言包：

```powershell
vmlh extract --out reference.json
python scripts/translate.py --reference reference.json --locale zh_CN \
    --out packs/zh_CN/strings --cache build/mt-cache-zh_CN.json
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

部分 VMware 界面（例如首选项页签、虚拟网络编辑器）不读取 `vmware.vmsg`，而是使用资源 DLL
或编译进程序的英文文本。语言包通过以下方式覆盖它们：

- `resources/vmappsdk-*.dll`：从官方语言资源重建的资源 DLL，只替换字符串表，保留图标、XUI 布局和对话框；
- `text-map.json`：由英文参考、翻译目录和资源译文生成的“原文 -> 译文”映射，Hook 在
  `SetWindowText` / `DrawText` 等边界替换；
- 字体回退：旧版控件使用 `MS Shell Dlg 2` 时，绘制阶段临时选择支持 CJK 的字体。

生成资源 DLL 的脚本为 `scripts/localize_resources.py`，需要 MinGW 与包含日文资源的 VMware 安装；
翻译映射由 `scripts/build_text_map.py` 生成。仓库中已包含生成结果，普通构建无需重复生成。

## 已知限制

- 只支持 64 位 Windows 与 64 位 VMware Workstation。
- 语言在 VMware 启动时加载，切换语言需要重启 VMware。
- 极少数完全硬编码且未命中映射表的文本仍会保留原文。
- 旧版 XUI 控件的宽度按原文设计，个别较长的中文标签可能被截断；可通过缩短该词条译文规避。
- 运行目录应位于正常用户可写、非低完整性标签的位置；低完整性目录会导致 VMware 自身日志初始化失败。

## 许可

代码采用 MIT OR Apache-2.0。语言包内容随各自 `pack.json` 声明。
