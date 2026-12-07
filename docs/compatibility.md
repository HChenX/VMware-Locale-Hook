# 兼容性与验证

## 官方译文与覆盖

- 简体中文优先使用 VMware Workstation 17.6.4 官方 `vmware.vmsg`；当前 26.0.1 的
  6907 个非空 reference key 中，官方覆盖 6725 个，20 个格式/语义修正，162 个人工翻译。
- 官方 `vmui-zh_CN.dll` / `vmappsdk-zh_CN.dll` 的菜单、对话框、字符串表译文在构建期提取；
  运行时仍按英文源文本映射，不使用资源 ID。
- 官方 DLL 不进入安装产物，安装目录运行前后哈希一致。

## 语言资源契约

本工具依赖以下稳定契约，不依赖内部函数偏移或特征码：

- 语言目录：`messages/<locale>/`；
- 消息目录：`messages/<locale>/vmware.vmsg`；
- 文本格式：UTF-8、`key = "value"`、`|HH` 转义；
- 语言选择：`--locale <tag>`。

这三项在 VMware Workstation 17.x 到 26.x 之间保持一致；不同版本的 key 集合会变化，语言包以 key 为
单位覆盖，缺失的 key 自动回退英文。

## 已验证环境

- VMware Workstation 26.0.1（x64）；
- Windows 11（x64），系统代码页 GBK。

在该环境下已验证：

- `--locale zh_CN` 会打开 `messages/zh_CN/vmware.vmsg`；
- UTF-8 中文消息在 GBK 系统上正常显示；
- 缺少 `vmui-<locale>.dll` / `vmappsdk-<locale>.dll` 不阻止启动；
- Hook 日志出现 `redirect_create_file`，VMware 日志显示 `Msg_SetLocaleEx ... UserLocale=zh_CN`；
- 安装目录 `messages` 文件哈希在运行前后一致；
- 官方日文语言目录的 5,508 条译文按“参数索引 → 类型”语义比对，0 个格式参数不匹配。

### 本轮修复的验证点

- 关于对话框、首选项“更新/反馈/内存”页、CEIP 正文：中文完整显示，无方框；
- 首选项与英文资源对话框使用保留原始 LOGFONT 度量的字体替换，PNG/布局尺寸/Dialog 单位不再被缩小；
- 首选项 5 次打开/关闭、页面切换：无 COMCTL32 崩溃；
- 长静态说明文字（如额外内存说明）自动换行，不再被右边界裁掉；
- 新建虚拟机向导客户机系统页：不再出现异常转圈图标，长说明正常换行；
- 语言包审计：`python scripts/audit.py ... --strict` 对 zh_CN 为 0 error / 0 warning；zh_TW 为 OpenCC 派生，仍需人工审校。

## 已知上游崩溃（与汉化无关）

在 VMware Workstation **26.0.1.25688693** + Windows 11 26100 上，以下操作即使用**未注入 Hook 的原版
英文界面**也会崩溃：

1. 新建虚拟机向导 → 选择“稍后安装操作系统” → 一路下一步到“配置加密”；
2. 不填写密码，直接点“下一步”。

WER 记录与汉化注入时完全一致：

- `vmware.exe`，`0xc0000409`，BEX64，`PCH_FE_FROM_unknown+0`；
- 同一故障存储段/偏移在无 Hook 基线中重复出现。

因此该崩溃不是语言包或 Hook 引入的；本工具不通过猜测业务逻辑去“修复”它。若需要该警告框，请向
Broadcom 报告或在不受影响的 VMware 版本上验证。其余错误框由 `MessageBoxW` 拦截翻译，不会因为
汉化而改变崩溃行为。

## 其他版本

25H2、26H1 及其后续版本沿用同一路径与格式契约。若未来版本改变资源布局，工具会按以下顺序降级：

1. 文件访问 Hook；
2. 目录属性/枚举虚拟化（后续版本）；
3. 不注入并正常启动原版；
4. `vmlh doctor` 明确指出不兼容。

## 环境注意

运行目录应具有正常用户完整性标签，且当前用户可写。低完整性目录中的启动器会让 VMware 以低完整性运行，
VMware 自身可能无法初始化日志。

## 英文资源模式（已完成）

- 启动器默认把 `resources` 置空，不再重定向 vmui/vmappsdk；只有显式 `--legacy-ja` 才加载官方
  ja 卫星作为回退。
- 旧版对话框/菜单/字符串表使用 `vmware.exe` / `vmapputil.dll` 的内置英文资源；Hook 在对话框
  激活后翻译控件文本，并在 `LoadString`/`MessageBoxW`/`DrawText` 等边界兜底。
- `scripts/extract_official_resources.py` 从官方 vmui/vmappsdk 资源提取并配对 UI 文本；
  当前 `ui-resources.jsonl` 共 187 条（官方导入 + 人工补充），`channel: "ui"`。
- 语言包不再包含任何 VMware 派生资源 DLL；安装脚本会清理旧的 `resources/` 目录。
- 审计结果：zh_CN 0 error / 0 warning（7094 条，含 187 条 UI channel）；zh_TW 为 OpenCC 派生，仍需人工审校。