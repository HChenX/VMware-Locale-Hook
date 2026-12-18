# 兼容性与验证

## 官方译文与覆盖

- 简体中文优先使用 VMware Workstation 17.6.4 官方 `vmware.vmsg`（7294 个 key）；
  官方 `vmui-zh_CN.dll` / `vmappsdk-zh_CN.dll` 的菜单、对话框、字符串表在构建期提取。
- 当前语言包已按 VMware Workstation **26H2（26.5.0 build 25993741）** 校对：从本机安装的
  80 个 exe/dll 提取 6873 个英文 key，其中 **6868** 个有非空英文原文；10 个 key 存在跨模块
  冲突变体（格式检查已接受任一来源变体）。
- 以 26H2 的 6868 个非空英文 key 为准，两个语言包的 `catalog` 均覆盖 **6868 / 6868**；
  `vmlh build` 报告 `missingReferenceKeys: 0`。相对 17.6.4 阶段补齐 32 条漏译、同步 61 条
  英文源文更新，并更新 6 条旧译文。`scripts/audit.py --strict` 对两个语言包均为
  **0 error / 0 warning**。

| 类别 | zh_CN 条数 | 说明 |
|---|---:|---|
| `catalog` · `imported-official` | 6709 | 与官方 17.6.4 中文译文逐字一致；部分条目仅同步英文源文 |
| `catalog` · `reviewed` | 230 | 194 条人工翻译（含 26H2 新增 32 条）+ 36 条官方译文修正（含随 26H2 更新 6 条） |
| `ui` · `imported-official` | 88 | `channel: "ui"`，只进入运行时文本桥 |
| `ui` · `reviewed` | 96 | `channel: "ui"`，只进入运行时文本桥 |
| **合计** | **7123** | `catalog` 6939 条进入 `vmware.vmsg`；`ui` 184 条只进文本桥 |

- `zh_TW` 共 7123 条：本次为 26H2 逐条人工撰写的 **49** 条（32 条新增、6 条旧译文改写、
  7 条助记键/术语修正、2 条共享文件夹页面一致性修正、2 条 UI 文本桥同步）状态为 `reviewed`；
  其余 7074 条保留上游 `converted-official` 转换草稿，未冒充人工审校。
- `vmware.vmsg` 中另有 71 条 26H2 已不再引用的历史条目，保留用于旧版本兼容。它们不计入
  6868 的覆盖；`vmlh check --require-coverage` 报告 **0 missing / 0 errors / 71 unknown-key
  warnings**，`vmlh build` 报告 `unknownKeys: 71`。因此 26H2 上的 `--strict` 会因这些历史键
  失败，覆盖率判断以 `missing` 计数和 `scripts/audit.py --strict` 为准。

- 官方 DLL 不进入安装产物；运行时仍按英文源文本映射，不使用资源 ID。
- 安装目录在运行前后的文件哈希保持一致（`scripts/smoke.ps1` 会校验）。

## 语言资源契约

本工具只依赖以下稳定契约，不依赖内部函数偏移或特征码：

- 语言目录：`messages\<locale>`；
- 消息目录：`messages\<locale>\vmware.vmsg`；
- 文本格式：UTF-8、`key = "value"`、`|HH` 转义；
- 语言选择：`--locale <tag>`。

这几项在 VMware Workstation 17.x 到 26.x 之间保持一致；不同版本的 key 集合会变化，语言包以 key 为
单位覆盖，缺失的 key 自动回退英文。

## 已验证环境

- VMware Workstation 25H2（25.0.0.24995812）：`vmware.exe` 是 **32 位**，`x64\vmware-vmx.exe` 是 64 位；运行时已验证；
- VMware Workstation 26.0.1.25688693：`vmware.exe` 是 64 位；运行时已验证；
- VMware Workstation 26H2（26.5.0 build 25993741，Windows 11 26300 x64）：已完成英文参考提取、
  语言目录静态校对、`vmlh build`，并通过 Hook 运行时启动验证；
- Windows 11 26100（x64），系统代码页 GBK。

在 25H2 / 26.0.1 环境下已完成以下运行时验证（不含 26H2）：

- `vmlh-run.exe`（x64）检测到 32 位 `vmware.exe` 后会转交 `vmlh-run32.exe`，日志依次出现
  `delegating to ...\vmlh-run32.exe` 与 `hook injected into pid ...`；
- 32 位 Hook 在 `vmware.exe` 中安装全部 36 个钩子（`hook_install_ok arch=32 profile=ui`），
  文本桥与字体替换均生效；
- 用 32 位测试宿主验证文件重定向：同一路径在未注入时读出日文 `削除(_R)`，注入 32 位 Hook 后读出
  中文 `移除(_R)`，日志出现 `redirect_create_file`；
- `--locale zh_CN` 会打开 `messages\zh_CN\vmware.vmsg`；
- UTF-8 中文消息在 GBK 系统上正常显示；
- 缺少 `vmui-<locale>.dll` / `vmappsdk-<locale>.dll` 不阻止启动；
- Hook 日志出现 `redirect_create_file`，VMware 日志显示 `Msg_SetLocaleEx ... UserLocale=zh_CN`；
- 安装目录 `messages` 文件哈希在运行前后一致；
- `vmlh self-test` 对 26H2 自带的官方语言目录做同样校验：es / fr / ja 各 7055 条，与英文参考
  比对 6796 条，其中 es 2 条、fr 8 条、ja 2 条格式参数不匹配（官方译文自身的问题，与本工具无关）。

界面层面的验证点：

- 关于对话框、首选项的“更新/反馈/内存”页、CEIP 正文：中文完整显示，无方框；
- 首选项与英文资源对话框使用保留原始 LOGFONT 度量的字体替换，PNG/布局尺寸/Dialog 单位不变；
- 首选项反复打开/关闭、页面切换：无 COMCTL32 崩溃；
- 长静态说明文字（如额外内存说明）自动换行，不再被右边界裁掉；
- 新建虚拟机向导的客户机系统页：无异常转圈图标，长说明正常换行。

### 26H2 实机验证（2026-12-18）

在 Windows 11 26300 x64 + VMware Workstation Pro 26H2（26.5.0 build 25993741）上，使用本分支构建
的 `VMLH-Setup-0.2.0.exe` 以当前用户安装后，通过 `vmlh-run.exe` 启动 x64 `vmware.exe` 进程：

- 日志出现 `hook_install_ok arch=64 profile=ui installed=36`，
  `redirect_create_file` 将 `messages\zh_CN\vmware.vmsg` 重定向到
  `%LOCALAPPDATA%\VMwareLocaleHook\cache\26.5.0.25993741\zh_CN-*.vmsg`，并启用字体回退/替换；
  本构建线初版还验证过两个实例同时注入成功；
- 运行缓存报告 `entries=7123, applied=6939, keys=6939`；Hook 不向安装目录写入文件；
- 主界面、顶部菜单、左侧“库”、虚拟机标签页、设备列表、状态与虚拟机详细信息均显示简体中文；
- 打开“编辑 > 首选项 > 优先级”：`抓取的输入内容` 的下拉项显示为 `正常`、`高`，
  `取消抓取的输入内容` 显示为 `低`、`正常`；选择 `高` 后收起状态正确回显 `高`（随后取消，未保存设置）。
  该下拉是系统 `ComboLBox`，此前绕过 GDI 文本 Hook；现由 `combo.rs` 在 ComboBox 消息边界翻译。
- 布局边界修复后复测：新建虚拟机向导与添加共享文件夹向导最右侧“取消”按钮的右边框回到窗口可见区域内；
  新建虚拟机向导的“下一步”和“取消”不再重叠，按钮行按约 6px 的最小间距从右向左重排。
  “虚拟机设置 > 选项 > 高级”中被推宽的“取消抓取的输入内容”“收集调试信息”下拉框右边框及箭头完整可见；
  “虚拟机设置 > 选项 > 元数据”的创建时间 `SysDateTimePick32` 右边框及日历下拉箭头完整可见。
  验证使用临时最小 `.vmx`，只读切换页面，未保存虚拟机设置；测试后已移除临时目录和清单项。
- “新建虚拟机向导 > 选择客户机操作系统”：改用字体替换后的真实字宽重测按钮型控件，四个大类的标签完整显示 `Microsoft Windows(W)`、`Linux(L)`、`VMware ESX(X)`、`其他(O)`，不再裁掉右括号。
- 对齐复测：虚拟机设置“处理器”的“处理器数量”和“每个处理器的内核数量”两个下拉框均为 `721..808`、宽 87；高级页进程优先级的“抓取的输入内容”和“取消抓取的输入内容”两个下拉框均为 `652..849`、宽 197。只读查看并取消，未保存任何设置。
- “编辑 > 首选项 > 工作区”的“将屏幕截图保存到”：修复前“剪贴板(C)”左边界 539、“文件(F):”左边界 535，右下位置下拉框在 614..759；修复后两个复选框左边界均为 539，同一行下拉框同步移到 618..763，与复选框保持 6px 间距。只读查看并取消，未保存首选项。
- 最终构建 UI 回归：在空的 Ubuntu 虚拟机上复测首选项工作区、优先级下拉（展开项为 `正常` / `高`），虚拟机设置的处理器、高级与元数据页面，以及新建虚拟机向导的大类标签与按钮间距，均正常。通过虚拟机右键菜单“管理 > 从磁盘中删除”打开确认框：警告正文完整，“是(Y)”和“否(N)”按钮均在对话框内且间距正常；点击“否(N)”取消，虚拟机未被删除。Hook 日志 `hook_install_ok arch=64 profile=ui installed=36`。
- 存储值安全收窄后复测：ComboBox 翻译只允许首选项优先级控件 `30158` / `30161`，其余控件不改写；优先级下拉仍显示 `正常` / `高`，虚拟机设置高级页的 `默认` / `正常` / `高` / `低` / `无` / `完整` / `统计信息` 仍由 catalog 正常显示，未依赖通用 ComboBox 存储翻译。
- 虚拟网络编辑器提权复测：未提权时 `vmnetcfg.exe` 界面为中文；点“更改设置”后，Hook 日志记录
  `elevate_redirect verb="runas" ... launcher=...\vmlh-run.exe` 与 `elevate_redirect_result ok=true`，
  启动器日志记录 `launch target=vmnetcfg.exe`、`hook injected into pid ...`；新的管理员窗口标题为“虚拟网络编辑器”，
  名称/类型/主机连接等控件仍为中文且可编辑。提权后的 `vmnetcfg.exe` 日志 `hook_install_ok arch=64 profile=ui installed=39 ... child=2`。
- 虚拟网络编辑器提权界面按钮列复测：修复前“自动设置”为 `1476..1567`（宽 91）、“NAT 设置”为 `1465..1558`（宽 93）、“DHCP 设置”为 `1456..1557`（宽 101），且“已桥接至”下拉框 `1099..1477` 与“自动设置”重叠 1px。最终三个按钮统一为 `1456..1557`、宽 101，左右边缘完全一致；下拉框缩短为 `1099..1452`、宽 353，与“自动设置”保持 4 个逻辑像素（6 个物理像素）间距，文字与下拉箭头完整。
- DHCP 租赁时间布局复测（相对对话框窗口）：未注入英文原版的“Days / Hours / Minutes”标题与两行输入列都从 `113 / 202 / 291` 开始。Hook 修复前标题列左移到 `104 / 193 / 282`，首行输入列在 `115 / 204 / 292`、次行在 `118 / 206 / 295`。修复后两行六个 Edit 均对齐到 `115 / 204 / 292`，两行 UpDown 均对齐到 `180 / 268 / 353`（原版为 `178 / 267 / 355` 的相邻列结构），三个标题也分别对齐到 `115 / 204 / 292`；只读打开并取消，未修改 DHCP 设置。
- 虚拟网络编辑器“DHCP 设置”窗口位置/Z-order 复测：修复前 Hook 日志出现 `composite_page_repaired parent=<VNE> page=<DHCP>`，窗口从父窗口附近跳到屏幕角落 `(32, 24)`（Hook 把顶层 DHCP 对话框误当子页，用父客户区坐标传给 `SetWindowPos` 并 `HWND_BOTTOM`）。修复后 `GetParent(DHCP)=VNE` 但 `IsChild(VNE, DHCP)=False`，当前 `vmnetcfg` Hook 日志不再出现该修复；窗口边界 `x=1506,y=696,w=553,h=427`，与未注入英文原版 `x=1506,y=698,w=567,h=419` 的居中位置一致，`GetForegroundWindow()==DHCP`，正常显示在编辑器前方。
- PR #1 新审查意见修复与验证：提权重定向日志包含 `state_file=...\vmlh-hook.json`；管理员启动器日志包含 `launch_state file=...\vmlh-hook.json install_dir=\\?\C:\Program Files\VMware\VMware Workstation locale=zh_CN catalog=\\?\...\zh_CN-<sha>.vmsg`，随后 `launch target=vmnetcfg.exe`、`hook injected into pid 5280`；新 `vmnetcfg` Hook 日志 `text_map_loaded entries=7802`、`hook_install_ok ... installed=39 ... locale=zh_CN`。按钮行中间重叠单测（`100..180, 175..255, 270..350` -> 左键移 11px）、spinner 垂直抖动行内左排序单测、launcher state 解析/缺失 catalog 失败单测、zh_TW reviewed key 缺失时中止且原文件不变的 Python 测试均通过；本地只读渲染现有 `zh_TW` 语言包校验 `loaded_reviewed=49 preserved=49`。
- 启动及主界面/虚拟机详情渲染期间未出现崩溃或明显布局错位。本次未逐个打开全部新增译文对应的
  对话框。

## 已知上游崩溃（与汉化无关）

在 VMware Workstation **26.0.1.25688693** + Windows 11 26100 上，以下操作即使用**未注入 Hook 的原版
英文界面**也会崩溃：

1. 新建虚拟机向导 → 选择“稍后安装操作系统” → 一路下一步到“配置加密”；
2. 不填写密码，直接点“下一步”。

WER 记录与汉化注入时完全一致（`vmware.exe`，`0xc0000409`，BEX64，`PCH_FE_FROM_unknown+0`），
同一故障存储段/偏移在无 Hook 基线中重复出现，因此不是语言包或 Hook 引入的。
本工具不会为规避它而猜测业务逻辑；如需该警告框，请向 Broadcom 报告或在不受影响的版本上验证。

## 繁体中文的状态

`zh_TW` 的历史条目由 `zh_CN` 经 OpenCC `s2twp` 派生并套用台湾术语表（虚拟机 → 虛擬機器、
客户机 → 客體、数据存储 → 資料存放區、清单 → 詳細目錄、首选项 → 偏好設定），状态为
`converted-official`。本次针对 26H2 新增或修正的 49 条**不使用 OpenCC 转换**，而是对照英文
原文逐条手写繁体中文并人工复核，状态为 `reviewed`，采用唯讀、唯寫、權限、連接埠、移轉、
記錄檔、範本等台湾用语。其余 7074 条仍保留若干大陆用语（如“配置”“訪問”“單擊”），
**未做逐条人工审校**，不能把整包 `zh_TW` 当作人工审校过的语言包发布。

## 其他版本与降级

25H2、26H1 及其后续版本沿用同一路径与格式契约。若未来版本改变资源布局，工具按以下顺序降级：

1. 文件访问 Hook 照常工作；
2. 目录属性探测仍返回目录，语言目录继续可见；
3. 注入失败时不注入，正常启动原版；
4. `vmlh doctor` 明确指出安装目录或 messages 目录缺失。

## 环境注意

运行目录应具有正常用户完整性标签，且当前用户可写。低完整性目录中的启动器会让 VMware 以低完整性运行，
VMware 自身可能无法初始化日志。
