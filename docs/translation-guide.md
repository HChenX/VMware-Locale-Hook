# 语言包与翻译指南

## 语言包结构

```text
packs/<locale>/
  pack.json           # 元数据
  strings/*.jsonl     # 翻译条目
  text-map.json       # 运行时文本桥映射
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

首选项页签、虚拟网络编辑器等界面使用编译进程序的英文对话框/菜单/字符串表；不再重建或替换
任何 VMware DLL。流程：

```powershell
# 1. 用 MinGW windres 转储英文资源（仅开发期需要）
windres -i "C:\Program Files\VMware\VMware Workstation\vmware.exe" -o build/vmware-en.rc
windres -i "C:\Program Files\VMware\VMware Workstation\vmapputil.dll" -o build/vmapputil-en.rc

# 2. 提取英文 UI 原文
python scripts/extract_ui.py --rc "vmware.exe=build/vmware-en.rc" \
  --rc "vmapputil.dll=build/vmapputil-en.rc" --out build/reference-ui-en.json

# 3. 写入 channel: "ui" 的条目（不进入 vmsg）
python scripts/add_ui_translations.py
python scripts/fix_known_terms.py     # 重新生成 text-map.json
```

`channel: "ui"` 的条目只进入运行时文本桥；`channel: "catalog"` 才进入 `vmware.vmsg`。
对话框模板中的英文在激活后由 Hook 翻译，因此不再需要 `localize_resources.py` 或
`packs/*/resources`。

## 审校建议

- 优先审校主窗口、首选项、新建虚拟机向导、快照与错误对话框；
- 保持 VMware 产品名与技术名（VMware Tools、ESXi、vSphere、USB、TPM 等）不变；
- 简体中文使用大陆术语，繁体中文使用台湾术语；
- 检查长度是否导致按钮/标签截断；
- 修改后重新执行 `vmlh check --strict`、`vmlh audit --strict` 与 `vmlh build`。

## 自动审校

`scripts/audit.py` 检查占位符、品牌词、术语、同源多译、长度、纯 ASCII 未翻译、日文假名/替换字符、
text-map 与 catalog 冲突等：

```powershell
python scripts/audit.py --pack packs/zh_CN --locale zh_CN \
  --reference build/reference-current.json --text-map packs/zh_CN/text-map.json \
  --json-out build/audit-zh_CN.json --markdown-out build/audit-zh_CN.md --strict
```

当前 zh_CN / zh_TW 均为 **0 error / 0 warning**（7035 条，含 123 条 `ui` 条目）。已修正的典型问题：

- “VMware Workstation”被机器翻译成“VMware 工作站”；
- “guest operating system”被译成“客户操作系统”（统一为“客户机操作系统”）；
- 同源多译（&Password:、&User name:、&Scan for Virtual Machines...、Suspended、&Remove）；
- 一条整段未翻译的 `msg.vmhs.maxOpenVMs`。

`scripts/fix_known_terms.py` 是可复现的术语修正脚本。人工审校仍建议以它产出的审计报告为入口，
修改 pack 后重跑 `--strict`；当前 `reviewed` 比例仍较低（约 1–2%），发布前应优先把
UI 实际使用到的条目提升为 `reviewed`。
