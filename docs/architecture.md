# 架构与设计

## 数据流

```text
官方 17.6.4 zh_CN（vmsg / vmui / vmappsdk）──import──┐
packs/*/strings/*.jsonl ──check──┤
reference.json（vmlh extract）    ├──compose──► <数据目录>/cache/<版本>/<locale>-<sha16>.vmsg
                                  ┘             └─ <locale>-<sha16>.report.json

vmlh-run ──► 写 vmlh-hook.json ──► ShellExecuteEx(vmware.exe --locale <tag>)
         ──► CreateRemoteThread(LoadLibraryW(vmlh-hook.dll))
                                                         │
vmware.exe ──► CreateFileW(.../messages/<tag>/vmware.vmsg)│
                 └─ vmlh-hook：后缀匹配 → 改开 <catalog>  ◄┘
                                                         │
                                   VMware 自己的 vmsg 解析器读取合并后的目录
```

## crate 划分

| crate | 产物 | 职责 |
|---|---|---|
| `vmlh-core` | 库 | vmsg 编解码、PE 标记提取、语言包加载/合并/校验、路径规划。与平台无关，可单元测试 |
| `vmlh-cli` | `vmlh.exe` | 命令行工具链 |
| `vmlh-launcher` | `vmlh-run.exe`（x64）`vmlh-run32.exe`（x86） | 定位 VMware、判断架构、合并语言包、启动并注入 Hook |
| `vmlh-hook` | `vmlh-hook.dll`（x64）`vmlh-hook32.dll`（x86） | 注入到 VMware 进程的 Hook（cdylib） |
| `vmlh-hook-harness` | `vmlh-hook-harness.exe` | 不启动 VMware 的重定向测试宿主 |

## vmlh-hook 模块

| 模块 | 作用 |
|---|---|
| `lib.rs` | 读取配置、文件/加载器 Hook（`CreateFileW`、`GetFileAttributesW`、`LoadLibraryExW`）、日志、UI/文件两种 profile |
| `child.rs` | 拦截 `CreateProcessW`，向 VMware 安装目录下的后代进程注入 DLL |
| `elevation.rs` | 在 `vmnetcfg.exe` 中拦截 `ShellExecuteExW("runas", vmnetcfg.exe)`，改为 `ShellExecuteExW("runas", vmlh-run.exe --vmnetcfg --state-file <vmlh-hook.json>)`；提权后的启动器按已解析的 launch state（install_dir / locale / catalog / resources / text_map）注入并启动新的虚拟网络编辑器，不重新读取默认配置或重猜语言包 |
| `locale_hook.rs` | 修正 `vmnetcfg.exe` 的 `Msg_SetLocale` / `Locale_GetUserLanguage` |
| `text_bridge.rs` | 按英文源文本查 `text-map.json`，在窗口文本与 GDI 绘制边界翻译；拒绝会破坏格式参数的译文 |
| `gdi_text.rs` | `DrawTextW/Ex`、`TextOutW`、`ExtTextOutW`：只替换文本，不改调用方 RECT/字号；需要时临时选用 CJK 字体 |
| `combo.rs` | `SendMessageW/A` 的 `CB_ADDSTRING`、`CB_INSERTSTRING` 及按文本查找/选中消息：翻译旧式 ComboBox 项文本，保持选中状态；覆盖系统 `ComboLBox` 绕过 GDI 绘制 Hook 的下拉列表 |
| `menu.rs` | 菜单项插入与 `LoadMenuW` 时翻译，让 Windows 用中文文本计算菜单宽度 |
| `resource.rs` | `LoadStringW/A` 返回的字符串翻译 |
| `dialogs.rs` | `MessageBoxW` 期间禁止字体/布局修改，避免模态循环里重入 comctl32 |
| `font_fallback.rs` | 逐控件替换 CJK 字体；配合 WH_CBT 钩子在对话框激活后处理模板文本 |
| `font_substitute.rs` | 全局替换 `CreateFontIndirectW` 的拉丁 UI face、`GetStockObject` 的 `SYSTEM_FONT`/`DEFAULT_GUI_FONT`，以及 `VMwareStaticLink` 自建字体 |
| `layout.rs` | 延迟布局：按真实字体测量、换行增高、移动后续控件、限制对话框尺寸 |
| `window_registry.rs` | 发现复合（外层 #32770 + 真正 `WS_CHILD` 内嵌 #32770）向导页，必要时裁剪并置底；拥有 owner 的顶层弹出对话框（如 DHCP 设置）不参与该修复，保留屏幕坐标与正常 Z-order |
| `internal_hooks.rs` | 按导出名观察 `NtUserShowWindow` / `NtUserSetWindowPos` / `NtUserMoveWindow`，补齐经 win32u 直接调用的路径 |
| `controls.rs` | 窗口创建/显示/移动后调度一次修复；不在此处同步重绘 |
| `font_util.rs` | UTF-16、CJK 检测、字体名等公共辅助 |

## 启动方式

- 启动器用 `ShellExecuteExW` + `SEE_MASK_NOCLOSEPROCESS` 启动 VMware。普通用户启动语义可以避免
  直接 `CreateProcess` 时可能出现的启动环境差异。
- 启动后立即注入 Hook，使其在 VMware 读取语言目录之前生效；启动器不等待 VMware 退出。
- 默认使用 VMware 内置的英文 UI 资源，不重定向 `vmui-*.dll` / `vmappsdk-*.dll`。
  `--legacy-ja` 仅作为单版本回退开关保留，默认关闭。
- `ShellExecuteEx` 不保证传递启动器设置的 `VMLH_*` 环境变量，因此配置写到 Hook DLL 同目录的
  `vmlh-hook.json`，并额外写到用户数据目录 `hook.json` 作为后备。Hook 优先读环境变量，
  其次读这两个文件。
- 注入失败不会终止 VMware；启动器记录日志后让 VMware 以原版英文运行。

## 架构选择

VMware Workstation 25H2 的 `vmware.exe` 是 **32 位**程序，17.x/26.x 是 64 位；`x64\vmware-vmx.exe`
无论哪种安装都是 64 位。进程只能注入同架构的 DLL，因此：

- `vmlh_core::pe` 读取 `vmware.exe` 的 COFF `Machine` 字段判断架构；
- 启动器架构与 VMware 不一致时，把原始参数交给同目录的另一个启动器（`vmlh-run32.exe` /
  `vmlh-run.exe`），等待其退出并返回同样的退出码；环境变量 `VMLH_DELEGATED=1` 阻止来回切换；
- Hook DLL 按架构命名（`vmlh-hook.dll` / `vmlh-hook32.dll`），启动器只加载与自身架构匹配的那个；
- 注入子进程前同样检查目标 PE 架构，跨架构目标（例如 32 位 VMware 启动的 `x64\vmware-vmx.exe`）
  直接跳过并记录 `inject_skip_bitness`。

## 重定向规则（`vmlh_core::paths`）

- 后缀匹配 `\messages\<locale>\<file>`，不依赖安装根目录；兼容长路径前缀与 `x64` 子目录进程。
- `locale` 只允许 `[A-Za-z0-9_-]{1,32}`，拒绝路径穿越。
- 只重定向只读打开（无写/删除权限，且 disposition 不是 `CREATE_ALWAYS` / `TRUNCATE_EXISTING`）。
- `.vmsg` 映射到合并后的 catalog；`<locale>` 目录本身通过 `GetFileAttributesW` 报告为目录。
- 资源 DLL 只有在配置里确实提供了路径时才重定向。
- 其余路径原样调用原函数。

## 配置（`vmlh-hook.json`）

```json
{
  "locale": "zh_CN",
  "catalog": "<数据目录>\\cache\\<版本>\\zh_CN-<sha16>.vmsg",
  "installDir": "C:\\Program Files\\VMware\\VMware Workstation",
  "logDir": "<数据目录>\\logs",
  "resources": {},
  "textMap": "<数据目录>\\packs\\zh_CN\\text-map.json"
}
```

环境变量 `VMLH_HOOK_ABI`、`VMLH_CATALOG`、`VMLH_LOCALE`、`VMLH_LOG_DIR`、
`VMLH_INSTALL_DIR`、`VMLH_RES_VMUI`、`VMLH_RES_VMAPPSDK` 优先于文件。

## 失败语义

| 场景 | 行为 |
|---|---|
| 缺少 ABI、配置或 catalog | Hook 立即 no-op，VMware 以原版运行 |
| VMware 是 32 位但缺少 32 位运行时 | 启动器报错并提示重新安装，不注入 |
| 子进程架构与 Hook 不同 | 跳过注入并记录日志，父进程不受影响 |
| 注入失败 | VMware 继续启动，启动器记录原因 |
| 部分 Hook 安装失败 | 已安装的生效，其余走原函数，不崩溃 |
| 未知版本/布局 | 后缀不匹配，原版运行 |
| 译文格式参数错误 | `vmlh build` / `vmlh check` 拒绝发布 |
| 文本桥译文格式参数不一致 | 该条译文在运行时被拒绝，显示原文 |
