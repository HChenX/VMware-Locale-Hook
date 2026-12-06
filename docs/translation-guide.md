# 语言包与翻译指南

## 语言包结构

```text
packs/<locale>/
  pack.json           # 元数据
  strings/*.jsonl     # 翻译条目
  resources/          # 可选：vmui-*.dll、vmappsdk-*.dll
  glossary.json       # 可选：术语表
```

`pack.json` 的主要字段：

```json
{
  "schema": 1,
  "id": "zh_CN",
  "locale": "zh_CN",
  "displayName": "简体中文",
  "version": "1.0.0",
  "priority": 100,
  "requires": { "min": "17.0.0" },
  "catalog": "vmware.vmsg"
}
```

优先级高的包覆盖优先级低的包；多个包可以叠加使用。

## JSONL 条目

```json
{"key":"msg.vmui.preferences","source":"Preferences","target":"首选项","module":"vmware.exe","status":"translated"}
```

- `key`：VMware 消息键；
- `source`：英文原文（来自 `vmlh extract`，用于变更检测与占位符校验）；
- `target`：译文；
- `status`：`todo`、`machine`、`translated`、`reviewed`、`imported-legacy`、`rejected`；
- `module`、`note`、`sourceHash`：可选元数据。

`todo` 与 `rejected` 不参与构建。

## 占位符规则

VMware 使用 printf 风格格式：

- 支持 `%s`、`%d`、`%u`、`%I64d`、`%1$s` 等；
- 允许用位置参数重排语序，但参数索引与类型必须与英文原文一致；
- 禁止 `%n`；
- `" ` 写为 `|22`，换行写为 `|0A`，竖线写为 `|7C`，制表符写为 `|09`；
- 反斜杠按字面保留。

`vmlh check` 会按语义比较参数映射，而不是逐字符比较。

## 菜单与快捷键

英文菜单中的 `&F` 对应中文的 `(&F)`，例如：

```text
&File                -> 文件(&F)
&New Virtual Machine -> 新建虚拟机(&N)...
```

部分旧字符串使用 `_F` 作为助记符，可写作 `(_F)`。翻译脚本会自动处理这两类标记。

## 生成与校验

```powershell
vmlh extract --out reference.json
python scripts/translate.py --reference reference.json --locale zh_CN \
    --out packs/zh_CN/strings --cache build/mt-cache-zh_CN.json
vmlh check --pack packs/zh_CN --reference reference.json --strict
vmlh build --pack packs/zh_CN --reference reference.json --out build/zh_CN.vmsg
```

翻译脚本使用公开翻译接口，需要网络；它会保护格式参数、转义和快捷键，应用术语表，
并缓存结果以支持中断续跑。输出是可用的机器翻译初稿，建议人工复核后将状态改为 `reviewed`。

## 旧版资源界面

首选项页签、虚拟网络编辑器等界面使用资源 DLL 或硬编码文本，需要额外两步：

```powershell
# 1. 从官方日文资源重建字符串表（只翻译字符串表，保留对话框/图标/XUI）
python scripts/localize_resources.py --source <...>/messages/ja/vmappsdk-ja.dll \
    --name vmappsdk --locale zh_CN --only strings \
    --output packs/zh_CN/resources/vmappsdk-zh_CN.dll \
    --cache build/res-cache-zh_CN.json --work build/res-zh_CN

# 2. 生成旧版界面文本桥映射
python scripts/build_text_map.py --locale zh_CN --reference reference.json \
    --pack packs/zh_CN --resource-cache build/res-cache-zh_CN.json \
    --out packs/zh_CN/text-map.json
```

`--only strings` 只替换字符串表，避免重编译对话框模板带来的兼容风险；对话框内的日文文本由
`text-map.json` 在绘制边界翻译。`--only dialogs` 可用于填充缓存，但不要把生成的完整资源 DLL
直接作为运行资源。

## 审校建议

- 优先审校主窗口、首选项、新建虚拟机向导、快照与错误对话框；
- 保持 VMware 产品名与技术名（VMware Tools、ESXi、vSphere、USB、TPM 等）不变；
- 简体中文使用大陆术语，繁体中文使用台湾术语；
- 检查长度是否导致按钮/标签截断；
- 修改后重新执行 `vmlh check --strict` 与 `vmlh build`。
