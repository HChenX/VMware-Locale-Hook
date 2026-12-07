# 官方译文导入

简体中文语言包的译文有两个官方来源，导入完全在构建期完成；官方文件只被只读解析，
不会被复制、加载为运行时代码，也不会写入 VMware 安装目录。

| 来源 | 内容 |
|---|---|
| `VMware Workstation Messages/zh_CN/vmware.vmsg` | Workstation 17.6.4 官方消息目录（7294 个 key） |
| `vmui-zh_CN.dll` | `vmware.exe` 的菜单/对话框/字符串表 |
| `vmappsdk-zh_CN.dll` | `vmapputil.dll` 的菜单/对话框/字符串表 |

## 导入消息目录

```powershell
python scripts/import_official.py --official "<官方目录>\vmware.vmsg" --reference reference.json --pack packs/zh_CN --out build/official-import
```

脚本按 key 匹配当前英文参考，并用“参数索引 → 类型”的语义比较格式参数：

- 匹配且参数兼容 → `catalog-official.jsonl`（`status: imported-official`）；
- 参数不兼容，或当前英文已改变语义 → 进入 `manual-queue.json`，等待人工处理；
- `packs/zh_CN/official-overrides.jsonl` 中的 key 优先于官方原文，每条必须写 `reason`；
- `packs/zh_CN/strings/catalog-manual.jsonl` 中的 key 完全由人工维护（官方缺失）。

产物：

```text
build/official-import/catalog-official.jsonl   可直接并入语言包的条目
build/official-import/manual-queue.json        官方缺失或格式不兼容、需人工翻译的 key
build/official-import/report.json              覆盖统计
```

## 导入 UI 资源

```powershell
python scripts/extract_official_resources.py \
  --official-vmui "<官方目录>\vmui-zh_CN.dll" \
  --official-vmappsdk "<官方目录>\vmappsdk-zh_CN.dll" \
  --current-exe "<安装目录>\vmware.exe" \
  --current-vmapputil "<安装目录>\vmapputil.dll" \
  --pack packs/zh_CN --out build/official-import
```

脚本解析 RT_MENU / RT_DIALOG / RT_STRING，先按资源 ID、再按控件类/几何/序号配对，
并用当前英文源文本校验配对结果。资源 ID 只用于构建期定位，不进入运行时映射。

产物：

```text
build/official-import/ui-official.jsonl   配对成功的官方 UI 译文（channel: "ui"）
build/official-import/ui-report.json      统计与冲突样例（首个译文生效，其余列入 conflictSamples）
```

`ui-official.jsonl` 不会直接写入语言包：由人工挑选后合并进
`packs/zh_CN/strings/ui-resources.jsonl`，官方缺失的 UI 文本同样在該文件人工维护。

## 构建运行时文本桥

```powershell
python scripts/build_text_map.py --pack packs/zh_CN --out packs/zh_CN/text-map.json --overrides packs/zh_CN/text-map-overrides.json
```

同一英文原文出现多个译文时构建失败，必须在 `text-map-overrides.json` 显式选择。

## 验收

```powershell
vmlh check --pack packs/zh_CN --reference reference.json --strict --require-coverage
python scripts/audit.py --pack packs/zh_CN --locale zh_CN --reference reference.json --text-map packs/zh_CN/text-map.json --strict
```

两条命令都必须以 0 退出。语言包中不允许出现 `status: machine` 的条目。
