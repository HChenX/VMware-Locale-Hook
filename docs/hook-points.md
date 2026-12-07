# Hook 点位与映射策略

## 稳定性原则

只 Hook 文档化的 Win32 导出函数，不依赖内部函数偏移、特征码或资源 ID。
资源 ID、控件 ID、对话框 ID 只在构建期用于寻找官方译文候选；所有候选必须用当前英文源文本校验后
才写入语言包。运行时以英文源文本为键（`text-map.json`），hash key 只作为条目身份。

## 文件与加载器

- `CreateFileW` / `GetFileAttributesW` / `LoadLibraryExW`：后缀匹配
  `messages/<locale>/*.vmsg`，重定向到合并 catalog；不修改安装目录。
- UI profile 进程允许任意 `messages/<locale>/*.vmsg`；非 UI profile 只重定向明确目录。

## 文本产生边界

- `LoadStringW/A`：资源字符串。
- `CreateWindowExW`：Static/Button/SysLink/#32770 的初始标题；遇到整数 atom 时不当作字符串指针。
- `SetWindowTextW/A`、`SetDlgItemTextW/A`：UI 控件文本；跳过 Edit/ComboBox/ListBox/RichEdit 等用户数据。
- `MessageBoxW/A`：正文与标题；模态期间不做布局。
- `ModifyMenuW` / `InsertMenuW` / `AppendMenuW` / `InsertMenuItemW` /
  `SetMenuItemInfoW` / `LoadMenuW`：菜单项插入/加载时翻译，Windows 自行计算菜单宽度。
- `DrawTextW/Ex`、`TextOutW`、`ExtTextOutW`：硬编码文本最后兜底；只替换文本，绝不修改
  RECT、字号或字宽；List/Tree/Combo 的 DC 允许翻译 UI 文本，Edit/RichEdit 跳过。
- `CB_ADDSTRING` 等组合框选项通过 `SendMessageW` 过滤翻译（当前版本保留 DrawText 兜底）。

## 字体

- `CreateFontIndirectW` / `GetStockObject` / `SelectObject` / `GdipCreateFontFromLogfontW`：
  保持全部度量字段，只替换 face/charset；阴影和前景使用同一替代字体。
- `VMwareStaticLink` 等忽略 `WM_SETFONT` 的控件通过全局字体替换解决，不回退英文。

## 布局

- 使用 `SetTimer` 延迟布局，`ShowWindow`、`SetWindowPos`、`CreateWindowExW` 和 `SetWindowText` 触发布局。
- 标准控件按真实字体测量，右对齐标签向左扩展，超宽文本换行并下移后续行；对话框限制在 work area。
- Static 与 GroupBox 在 Win32 中是兄弟窗口；换行宽度会限制到所属 GroupBox 内部，避免最后一个字画到分组框外。
- 延迟布局结束时对整个对话框做一次 InvalidateRect，清除控件收缩/移动后留下的旧字形像素；不强制同步重绘。
- 对话框扩展只处理超过 64px 的真实溢出，忽略右/下锚定控件的窗口边框/滚动条偏差；布局期间调用
  SetWindowPos/ShowWindow 不会再次调度布局；同一对话框最多扩展 3 次，防止自触发循环和持续变大。
- 布局只做一次延迟修复，不在 ShowWindow/SetWindowPos 内同步强制重绘，也不对每次 Button/Static
  的 MoveWindow/SetWindowPos 重新调度。否则向导/属性页快速切换会同时绘制多个层级并最终空白。
- 对 win32u 的有限内部观察层：只按导出名 Hook `NtUserShowWindow`、`NtUserSetWindowPos`、
  `NtUserMoveWindow`；GetProcAddress/MinHook 失败自动回退公开 API，不按 syscall 号、偏移或
  mangled C++ 名称 Hook。
- 复合向导（外层 #32770 + 嵌套 #32770 页面）在页面覆盖可见按钮行时，裁剪页面并置于按钮下方；
  只做一次失效重绘，不同步强制绘制。克隆/新建虚拟机向导都走这条窄规则。
- XUI 自绘控件不修改内部布局；仅当其暴露窗口文本时按控件宽度调整。

## 子进程

- `CreateProcessW`（主路径）拦截后代进程；目标必须位于 VMware 安装目录。
- UI profile：vmware.exe / vmnetcfg.exe / vmware-tray.exe / vmware-kvm.exe / vmware-remotemks.exe，
  安装全部 Hook；其他安装目录下 exe 为 FileOnly。
- 注入使用 CREATE_SUSPENDED + CreateRemoteThread(LoadLibraryW)，失败恢复线程并记录。