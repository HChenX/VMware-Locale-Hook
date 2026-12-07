# 兼容性与验证

## 官方译文与覆盖

- 简体中文优先使用 VMware Workstation 17.6.4 官方 `vmware.vmsg`（7294 个 key）；
  官方 `vmui-zh_CN.dll` / `vmappsdk-zh_CN.dll` 的菜单、对话框、字符串表在构建期提取。
- 以 VMware Workstation 26.0.1 的英文参考（6912 个 key，其中 6907 个有非空英文原文）为准：

| 类别 | 条数 | 说明 |
|---|---|---|
| `imported-official` | 6715 | 官方译文与当前英文完全匹配（占 97.2%） |
| 官方修正 | 30 | 格式说明符、当前英文语义或助记符不一致，见 `official-overrides.jsonl` |
| 人工翻译 | 162 | 17.6.4 没有这些 key，见 `catalog-manual.jsonl` |
| UI 资源条目 | 184 | `channel: "ui"`，只进入运行时文本桥 |

合计 7091 条；`scripts/audit.py --strict` 为 **0 error / 0 warning**。
繁体中文 7091 条与之一一对应，同样为 0 error / 0 warning。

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

- VMware Workstation 25H2（25.0.0.24995812）：`vmware.exe` 是 **32 位**，`x64\vmware-vmx.exe` 是 64 位；
- VMware Workstation 26.0.1.25688693：`vmware.exe` 是 64 位；
- Windows 11 26100（x64），系统代码页 GBK。

在该环境下已验证：

- `vmlh-run.exe`（x64）检测到 32 位 `vmware.exe` 后会转交 `vmlh-run32.exe`，日志依次出现
  `delegating to ...\vmlh-run32.exe` 与 `hook injected into pid ...`；
- 32 位 Hook 在 `vmware.exe` 中安装全部 34 个钩子（`hook_install_ok arch=32 profile=ui`），
  文本桥与字体替换均生效；
- 用 32 位测试宿主验证文件重定向：同一路径在未注入时读出日文 `削除(_R)`，注入 32 位 Hook 后读出
  中文 `移除(_R)`，日志出现 `redirect_create_file`；
- `--locale zh_CN` 会打开 `messages\zh_CN\vmware.vmsg`；
- UTF-8 中文消息在 GBK 系统上正常显示；
- 缺少 `vmui-<locale>.dll` / `vmappsdk-<locale>.dll` 不阻止启动；
- Hook 日志出现 `redirect_create_file`，VMware 日志显示 `Msg_SetLocaleEx ... UserLocale=zh_CN`；
- 安装目录 `messages` 文件哈希在运行前后一致；
- `vmlh self-test` 用同一套“参数索引 → 类型”语义校验 VMware 自带的官方语言目录：es / fr / ja
  各 7073 条，与英文参考比对 6834 条，其中 es 2 条、fr 7 条、ja 2 条格式参数不匹配（官方译文自身的问题，
  与本工具无关）。

界面层面的验证点：

- 关于对话框、首选项的“更新/反馈/内存”页、CEIP 正文：中文完整显示，无方框；
- 首选项与英文资源对话框使用保留原始 LOGFONT 度量的字体替换，PNG/布局尺寸/Dialog 单位不变；
- 首选项反复打开/关闭、页面切换：无 COMCTL32 崩溃；
- 长静态说明文字（如额外内存说明）自动换行，不再被右边界裁掉；
- 新建虚拟机向导的客户机系统页：无异常转圈图标，长说明正常换行。

## 已知上游崩溃（与汉化无关）

在 VMware Workstation **26.0.1.25688693** + Windows 11 26100 上，以下操作即使用**未注入 Hook 的原版
英文界面**也会崩溃：

1. 新建虚拟机向导 → 选择“稍后安装操作系统” → 一路下一步到“配置加密”；
2. 不填写密码，直接点“下一步”。

WER 记录与汉化注入时完全一致（`vmware.exe`，`0xc0000409`，BEX64，`PCH_FE_FROM_unknown+0`），
同一故障存储段/偏移在无 Hook 基线中重复出现，因此不是语言包或 Hook 引入的。
本工具不会为规避它而猜测业务逻辑；如需该警告框，请向 Broadcom 报告或在不受影响的版本上验证。

## 繁体中文的状态

`zh_TW` 由官方 `zh_CN` 经 OpenCC `s2twp` 派生并套用台湾术语表（虚拟机 → 虛擬機器、
客户机 → 客體、数据存储 → 資料存放區、清单 → 詳細目錄、首选项 → 偏好設定），状态为
`converted-official`。审计已是 0 error / 0 warning，但仍保留了若干大陆用语（如“配置”“訪問”“單擊”），
**未做逐条人工审校**，不能当作人工审校过的语言包发布。

## 其他版本与降级

25H2、26H1 及其后续版本沿用同一路径与格式契约。若未来版本改变资源布局，工具按以下顺序降级：

1. 文件访问 Hook 照常工作；
2. 目录属性探测仍返回目录，语言目录继续可见；
3. 注入失败时不注入，正常启动原版；
4. `vmlh doctor` 明确指出安装目录或 messages 目录缺失。

## 环境注意

运行目录应具有正常用户完整性标签，且当前用户可写。低完整性目录中的启动器会让 VMware 以低完整性运行，
VMware 自身可能无法初始化日志。
