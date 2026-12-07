# 官方译文导入

## 来源

- VMware Workstation 17.6.4 官方简体中文 `VMware Workstation Messages/zh_CN/vmware.vmsg`
- 官方 `vmui-zh_CN.dll`（对应 vmware.exe 的菜单/对话框资源）
- 官方 `vmappsdk-zh_CN.dll`（对应 vmapputil.dll 的菜单/对话框/字符串表资源）

官方 DLL 只用于构建期只读解析，不复制、不加载为运行时代码，也不修改安装目录。

## 导入 catalog

~~~powershell
python scripts/import_official.py --official "<官方目录>\vmware.vmsg" --reference reference.json --pack packs\zh_CN --out build\official-import
~~~

结果：
- `build/official-import/catalog-official.jsonl`：官方 key 匹配且格式参数兼容的条目；
- `build/official-import/manual-queue.json`：官方缺失或格式不兼容、需要人工翻译的 key；
- `build/official-import/report.json`：覆盖统计。

`packs/zh_CN/official-overrides.jsonl` 用于修正官方旧版的格式说明符或旧语义；每条必须写理由。
`packs/zh_CN/strings/catalog-manual.jsonl` 保存人工翻译，禁止机器翻译。

## 导入 UI 资源

~~~powershell
python scripts/extract_official_resources.py --official-vmui "<官方目录>\vmui-zh_CN.dll" --official-vmappsdk "<官方目录>\vmappsdk-zh_CN.dll" --current-exe "C:\Program Files\VMware\VMware Workstation\vmware.exe" --current-vmapputil "C:\Program Files\VMware\VMware Workstation\vmapputil.dll" --out build\official-import
~~~

脚本解析 RT_MENU/RT_DIALOG/RT_STRING，先按资源 ID、再按控件类/几何/序号配对；所有配对必须用
当前英文源文本校验。输出 `ui-official.jsonl`，资源 ID 不进入运行时映射。

## 构建 text-map

~~~powershell
python scripts/build_text_map.py --pack packs\zh_CN --out packs\zh_CN\text-map.json --overrides packs\zh_CN\text-map-overrides.json
~~~

同一英文源出现多个译文时构建失败，必须在 `text-map-overrides.json` 显式选择。

## 验收

~~~powershell
vmlh check --pack packs\zh_CN --reference reference.json --strict --require-coverage
python scripts/audit.py --pack packs\zh_CN --locale zh_CN --reference reference.json --text-map packs\zh_CN\text-map.json --strict
~~~
