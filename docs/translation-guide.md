# 语言包与翻译指南

## 语言包结构

```text
packs/<locale>/
  pack.json                 # 元数据
  strings/*.jsonl           # 翻译条目
  text-map.json             # 运行时文本桥映射（生成物，勿手改）
  text-map-overrides.json   # 同一原文有多种译法时的显式选择
  glossary.json             # 可选：术语表
  audit-exceptions.json     # 可选：经审校的审计例外
```

`pack.json` 的主要字段：

```json
{
  "schema": 1,
  "id": "zh_CN",
  "locale": "zh_CN",
  "displayName": "简体中文",
  "version": "2.0.0",
  "priority": 100,
  "requires": { "min": "17.0.0" },
  "catalog": "vmware.vmsg"
}
```

优先级高的包覆盖优先级低的包；多个包可以叠加。

## 条目格式

```json
{"key":"msg.vmui.preferences","source":"Preferences","target":"首选项","module":"vmware.exe","status":"imported-official","channel":"catalog","sourceHash":"..."}
```

| 字段 | 说明 |
|---|---|
| `key` | VMware 消息键，与英文原文一一对应 |
| `source` | 当前版本的英文原文（来自 `vmlh extract`），用于变更检测和占位符校验 |
| `target` | 译文 |
| `module` | 首次出现该 key 的二进制，仅作参考 |
| `status` | 见下表 |
| `channel` | `catalog`（进入 `vmware.vmsg`）或 `ui`（只进入运行时文本桥） |
| `sourceHash` | `source` 的 SHA-256 前 16 位，用于追溯 |

### status 取值

| 值 | 含义 |
|---|---|
| `imported-official` | 与官方 17.6.4 译文逐字一致 |
| `reviewed` | 人工翻译或人工修正（官方缺失、官方英文已变更、官方格式参数不兼容） |
| `converted-official` | 由 `zh_CN` 经 OpenCC 派生，未经人工审校（`zh_TW`） |
| `todo` / `rejected` | 不参与构建 |
| `machine` | 禁止：`audit.py` 直接判错 |
| `raw` | 直接导入 `.vmsg` 语言包时生成 |

## 占位符规则

VMware 使用 printf 风格格式参数：

- 支持 `%s`、`%d`、`%u`、`%I64d`、`%1$s` 等；
- 可以用位置参数重排语序，但**参数索引与类型必须与英文原文一致**；
- 禁止 `%n`；
- 双引号写作 `|22`，换行写作 `|0A`，竖线写作 `|7C`，制表符写作 `|09`；
- 反斜杠按字面保留。

`vmlh check` 与 `scripts/audit.py` 比较的是“参数索引 → 类型”的映射，而不是逐字符比较。

> `vmlh check` 会把当前 VMware 二进制已不再引用的旧键列为 warning。语言包为兼容旧版保留的历史
> 条目（26H2 上为 71 条）属于预期警告，不计入漏译；是否补齐以 `vmlh check --require-coverage`
> 的 `missing` 计数为准。`scripts/audit.py --strict` 不检查这类历史键。

## 菜单与快捷键

- 英文 `&File` 对应中文 `文件(&F)`：把助记字母放进半角括号追加到词尾；
- 旧字符串的 `_File` 助记符写作 `文件(_F)`；
- **`&` 后必须是 ASCII 字母**。写成 `允许&内存页面修剪` 会让 Windows 把中文字符当作助记键，
  助记符失效；正确写法是 `允许内存页面修剪(&M)`。

## 生成运行时文本桥

```powershell
python scripts/build_text_map.py --pack packs/zh_CN --out packs/zh_CN/text-map.json --overrides packs/zh_CN/text-map-overrides.json
```

同一英文原文出现多个译文时构建失败（返回码 2），必须在 `text-map-overrides.json` 显式选择。
因此修改 `strings/*.jsonl` 后必须重新生成 `text-map.json`。

## 导入官方译文

```powershell
vmlh extract --out reference.json
python scripts/import_official.py --official "<官方目录>\vmware.vmsg" --reference reference.json --pack packs/zh_CN --out build/official-import
python scripts/build_text_map.py --pack packs/zh_CN --out packs/zh_CN/text-map.json --overrides packs/zh_CN/text-map-overrides.json
vmlh check --pack packs/zh_CN --reference reference.json --strict --require-coverage
```

- 官方存在且格式参数兼容的 key → `catalog-official.jsonl`，`status: imported-official`；
- 官方缺失，或官方英文/格式参数与当前版本不一致 → 人工处理：
  - 格式参数修正（例如官方 `%1$Id`、当前英文 `%1$I64d`）写入 `official-overrides.jsonl`，
    每条必须写 `reason`；
  - 当前英文已改变语义（官方多出或缺少参数）同样写入 `official-overrides.jsonl`；
  - 官方完全没有的 key 写入 `catalog-manual.jsonl`，`status: reviewed`。
- 禁止机器翻译（包括在线翻译与翻译缓存）。

## 审校

```powershell
python scripts/audit.py --pack packs/zh_CN --locale zh_CN \
  --reference reference.json --text-map packs/zh_CN/text-map.json \
  --json-out build/audit-zh_CN.json --markdown-out build/audit-zh_CN.md --strict
```

审计规则：

| 规则 | 级别 | 检查内容 |
|---|---|---|
| `machine` | error | 条目 `status` 为 `machine` 或 note 声明机器翻译 |
| `empty-target` | error | 非 `todo`/`rejected` 条目译文为空 |
| `arguments` | error | 占位符索引/类型与英文原文不一致 |
| `percent-n` | error | 译文含 `%n` |
| `japanese` | error | 译文含日文假名 |
| `bad-codepoint` | error | 译文含替换字符或私用区字符 |
| `brand` | error | 品牌词被翻译（如 VMware Workstation → VMware 工作站） |
| `term` | error | 命中已知错译（如 客户操作系统、首选项设置） |
| `same-source` | error | 同一英文原文出现多种译文 |
| `text-map` | error | 条目译文与 `text-map.json` 不一致 |
| `glossary` | warning | 术语表条目未按约定翻译 |
| `untranslated` | warning | 译文不含中文 |
| `identity` | warning | 译文与英文原文相同 |
| `length` | warning | 译文长度超过原文 2.2 倍 |
| `source-drift` | warning | `source` 与当前安装的英文原文不一致 |

返回码：`0` 通过，`1` 有警告且使用 `--strict`，`2` 有错误。产品名、平台名、
路径/URL 语法等确属无需翻译的条目，在 `audit-exceptions.json` 中按
`{"key":..., "rule":..., "reason":...}` 记录例外并写明原因。

审校建议：

- 优先审校主窗口、首选项、新建虚拟机向导、快照与错误对话框；
- 保留产品名与技术名（VMware Tools、ESXi、vSphere、USB、TPM 等）；
- 简体中文用大陆术语，繁体中文用台湾术语；
- 检查译文是否会导致按钮/标签截断；
- 改完重新执行 `vmlh check --strict`、`scripts/audit.py --strict` 与 `vmlh build`。

## 繁体中文语言包

`zh_TW` 的历史条目由 `zh_CN` 经 OpenCC `s2twp` 派生，再套用台湾术语表
（`scripts/convert_zh_tw.py`），状态为 `converted-official`，**不冒充人工审校**。
针对 VMware Workstation 26H2 新增或修正的条目由人工直接撰写繁体中文，不得用 OpenCC 结果
冒充审校；这些条目状态为 `reviewed`，并在 `note` 中注明。`convert_zh_tw.py` 会原样保留已有
的 `reviewed` 条目，只重建其余草稿。脚本先在内存中校验全部 `reviewed` 条目的英文源文并生成完整输出，
确认无冲突后才替换目标文件；源文不一致时保留原目标文件并中止。若某个已审校 key 在 `zh_CN` 被删除或改名，
导致它没有出现在本次渲染结果中，脚本同样在写目标前中止并保留原目标文件；删除或改名这些人工译文必须显式复核。
术语差异示例：虚拟机 → 虛擬機器、客户机 → 客體、数据存储 → 資料存放區、
清单 → 詳細目錄、首选项 → 偏好設定；人工繁体条目还使用唯讀、唯寫、權限、連接埠、移轉、
記錄檔、範本等台湾用语。
