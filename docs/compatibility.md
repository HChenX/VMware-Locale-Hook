# 兼容性与验证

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

## 其他版本

25H2、26H1 及其后续版本沿用同一路径与格式契约。若未来版本改变资源布局，工具会按以下顺序降级：

1. 文件访问 Hook；
2. 目录属性/枚举虚拟化（后续版本）；
3. 不注入并正常启动原版；
4. `vmlh doctor` 明确指出不兼容。

## 环境注意

运行目录应具有正常用户完整性标签，且当前用户可写。低完整性目录中的启动器会让 VMware 以低完整性运行，
VMware 自身可能无法初始化日志。
