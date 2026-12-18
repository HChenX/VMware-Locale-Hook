# Hook 点位与映射策略

## 稳定性原则

只 Hook 有文档的 Win32 导出函数，不依赖内部函数地址、特征码、序号或 mangled C++ 名称。
资源 ID、控件 ID、对话框 ID 只在构建期用于寻找官方译文候选，所有候选都要用当前英文源文本校验后才
写入语言包。运行时以英文源文本为键（`text-map.json`），hash key 只作为条目身份。

## 文件与加载器

- `CreateFileW` / `GetFileAttributesW` / `LoadLibraryExW`：后缀匹配
  `messages\<locale>\*.vmsg`，重定向到合并后的 catalog；不写入安装目录。
- UI 进程允许任意 `messages\<locale>\*.vmsg`；非 UI 进程只重定向 `vmware.vmsg`，
  并对跳过的文件记一次日志。

## 文本产生边界

| API | 处理 |
|---|---|
| `LoadStringW/A` | 资源字符串；返回译文，长度不足时保留原文 |
| `CreateWindowExW` | Static/Button/SysLink/#32770 的初始标题；类名是整数 atom 时不做字符串解引用 |
| `SetWindowTextW/A`、`SetDlgItemTextW/A` | 窗口文本；跳过 Edit/ComboBox/ListBox/RichEdit 等承载用户数据的控件 |
| `MessageBoxW` | 正文与标题；模态期间不做字体/布局修改 |
| `ModifyMenuW`、`InsertMenuW`、`AppendMenuW`、`InsertMenuItemW`、`SetMenuItemInfoW`、`LoadMenuW` | 菜单项插入/加载时翻译，Windows 自行按中文宽度计算菜单 |
| `DrawTextW/Ex`、`TextOutW`、`ExtTextOutW` | 硬编码文本的兜底；只替换文本，绝不修改 RECT、字号或字宽 |
| `SendMessageW/A`（ComboBox 文本项消息） | `CB_ADDSTRING` / `CB_INSERTSTRING` 时翻译项文本，`CB_FINDSTRING` / `CB_SELECTSTRING` / `CB_FINDSTRINGEXACT` 时同步翻译查找串。存储值会通过 `CB_GETLBTEXT` / `WM_GETTEXT` 暴露给应用，因此只处理明确列入白名单的固定 UI 选项控件：首选项“优先级”的控件 ID `30158`、`30161`（直接父窗口为 `#32770`）；其他 ComboBox（包括承载虚拟机名、路径等用户数据的控件）不改存储值。Owner-drawn（`CBS_OWNERDRAWFIXED` / `CBS_OWNERDRAWVARIABLE`）且未设置 `CBS_HASSTRINGS` 的控件中 `lParam` 是应用自定义数据而非字符串指针，也直接跳过以避免解引用崩溃。系统 `ComboLBox` 下拉列表不走已 Hook 的 GDI 导出，需在消息边界翻译 |

对话框模板里的文本不经过 `SetWindowText`，由对话框激活后的控件遍历翻译（Static/Button/SysLink）。

## 字体

- `CreateFontIndirectW` / `GetStockObject` / `SelectObject` / `GdipCreateFontFromLogfontW`：
  保留全部度量字段（高度、宽度、字重、质量、间距），只替换 face 与 charset。
- 逐控件回退覆盖 user32/comctl32 自己绘制的 Static/Button；GroupBox、图标、owner-draw 控件跳过。
- `VMwareStaticLink` 等忽略 `WM_SETFONT` 的控件通过 `SelectObject` 级替换解决。
- 成对的阴影/前景文本使用同一个替代字体，避免错位。

## 布局

- `SetTimer` 延迟一次布局，`ShowWindow`、`SetWindowPos`、`CreateWindowExW`、`SetWindowText` 触发调度。
- 标准控件按真实字体测量：右对齐标签向左扩展，超宽文本换行并下移后续控件，对话框限制在工作区。全局字体替换也会撑宽纯拉丁字母的按钮/单选项（如选择客户机操作系统的 `Microsoft Windows(W)` 等），所以按钮类即便不含 CJK 也参与测量与扩宽。
- 同排控件被更宽的译文向右推移后，按父窗口客户区/所属 GroupBox 的可用右边界钳制：按钮保留宽度并回退位移，ComboBox、Edit、DateTimePicker 等保留左侧间距并最多收缩到原宽度的 2/3（不低于 48px），避免右边框和下拉箭头被裁掉。右对齐按钮（含 `CNoFlickerButton`）以可用右边界为锚向左扩展。
- 布局收尾时对右对齐的命令按钮行（`Button` 的 `BS_PUSHBUTTON` / `BS_DEFPUSHBUTTON` 与 `CNoFlickerButton`）从右向左补足至少 6px 的横向间距：最右按钮贴住可用右边界，左边相邻的“上一步/下一步/完成”等按钮同步左移，避免被更宽的邻居挤压或覆盖。即使当前按钮与右侧间距已足够，也继续向左更新右边界并检查更早的按钮，避免中间无重叠但最左两枚重叠时提前停止。
- 按钮行分组允许最多 4px 的顶边误差；行内随后按 `rect.left` 重新排序，再确定最右按钮与左移量，避免顶边略有高低时把顺序排反。
- 布局收尾时还将同一父页面内纵向连续、横向同列的 ComboBox 成组对齐：共享左边缘取组内最大左边界（左侧避开所有标签），共享宽度取组内最大宽度并限制在父客户区/所属 GroupBox 的可用右边界内。高级设置的进程优先级两个下拉框、处理器数量的两个下拉框因此等宽且左右边缘一致。
- 布局收尾时还会对齐同一 GroupBox 内纵向排列、右边缘相近的命令按钮列：共享右边界取当前右边缘的中位数（避免被单个外移按钮带偏），宽度取列内最大按钮宽度，使各按钮左右边缘一致。宽高比（最大/最小宽度）限制在 1.5 以内，且只处理不重叠的上下行。
- 完成按钮列对齐后再检查 ComboBox 与同一行右侧命令按钮的横向间距；若小于 6px（含重叠），保持下拉框左边界和按钮位置，收窄下拉框宽度补足间距，但不低于原宽度的 2/3（且不低于 48px）。虚拟网络编辑器的“已桥接至”下拉框与“自动设置”按钮因此不再贴靠。
- 布局收尾时还会识别多行多列的 spinner 网格：把同一行的 `Edit` 与紧邻的 `msctls_updown32` 配成一组；按 `top` 分组（允许 4px 垂直抖动）后，每行必须再按 `left` 从左到右排序，避免右侧控件高 1px 时被当成左列。各列跨行对齐 `Edit` 左边界和 UpDown 左边界；再把紧贴首行上方（间距 0–16px）且与列水平重叠超过自身宽度一半的 `SS_LEFT` Static 标题对齐到该列左边界。DHCP 设置的“天 / 小时 / 分钟”与两行租用时间输入框因此按列对齐。
- 纵向相邻的复选框（`BS_CHECKBOX` / `BS_AUTOCHECKBOX` / `BS_3STATE` / `BS_AUTO3STATE`）也按列对齐到组内最大左边界；复选框右移时，同一行右侧的控件（例如“保存到”位置下拉框）通过 `shift_following` 同步平移，保持原有间距。行分组阈值使用 DPI-aware 物理像素（48px），避免高缩放下漏掉相邻两行。
- Static 与 GroupBox 在 Win32 中是兄弟窗口；换行宽度会收窄到所属 GroupBox 内部，避免最后一个字
  画到分组框外。
- 延迟布局结束时对整个对话框 `InvalidateRect` 一次，清除控件收缩/移动后留下的旧像素；不强制同步重绘。
- 只处理超过 64px 的真实溢出，忽略右/下锚定控件常见的边框/滚动条偏差；同一对话框最多扩展 3 次。
- 布局只做一次延迟修复，不在 `ShowWindow`/`SetWindowPos` 内同步强制重绘，否则向导/属性页快速切换
  会同时绘制多个层级并最终空白。
- 复合向导中只有真正的 `WS_CHILD` 内嵌 #32770 页面才参与“裁剪并置于按钮下方”的修复，
  判断同时要求 `IsChild(parent, page)` 为真；`GetParent` 对有 owner 的顶层弹出对话框也会返回 owner，
  因此不能仅凭 `GetParent` 是 #32770 就当成子页。DHCP 设置等顶层弹出对话框保留自己的屏幕坐标与正常 Z-order。
  子页修复只做一次失效重绘，不同步强制绘制。
- XUI 自绘控件不修改内部布局；仅当其暴露窗口文本时按控件宽度调整。

## 子进程

- `CreateProcessW`（主路径）拦截后代进程；目标必须位于 VMware 安装目录内，且 PE 架构必须与 Hook DLL 相同
  （32 位 VMware 启动的 `x64\vmware-vmx.exe` 会被跳过，日志记录 `inject_skip_bitness`）。
- UI profile：`vmware.exe`、`vmnetcfg.exe`、`vmware-tray.exe`、`vmware-kvm.exe`、
  `vmware-remotemks.exe`，安装全部 Hook；安装目录下的其他 exe 为 file-only profile。
- 虚拟网络编辑器的“更改设置”由 `vmnetcfg.exe` 调用 `ShellExecuteExW("runas", ...)` 触发 UAC。
  未提权的 `vmnetcfg.exe` 会把这个请求重定向到 `vmlh-run.exe --vmnetcfg --state-file <vmlh-hook.json>`；UAC 提升的是启动器，
  启动器读取 Hook 当前生效的 sidecar state（`installDir` / `locale` / `catalog` / `resources` / `textMap`，即最初解析出的安装与本地化状态），
  再用管理员令牌启动同架构的 `vmnetcfg.exe` 并注入 Hook（高完整性到高完整性）。`--state-file` 缺失 catalog 等文件时直接报错，不回退到默认安装或默认语言包。
  提权后的进程不再重定向，避免递归。
- 注入使用 `CREATE_SUSPENDED` + `CreateRemoteThread(LoadLibraryW)`；调用方没有要求挂起时，
  注入结束后恢复线程，失败同样恢复并记录。

## win32u 观察层

部分向导/属性页代码直接调用 win32u，绕过 user32 的窗口生命周期导出。该层只按导出名 Hook
`NtUserShowWindow`、`NtUserSetWindowPos`、`NtUserMoveWindow` 用于发现窗口；
`GetProcAddress`/MinHook 失败时自动回退到公开 API 路径，不按 syscall 号或偏移 Hook。
