# 架构与设计

## 数据流

```text
packs/*/strings/*.jsonl ──check──┐
packs/*/vmware.vmsg（可选）       ├─ compose ─► <data>/cache/<version>/<locale>-<sha>.vmsg
reference.json（extract）         ┘                 └─ <locale>-<sha>.report.json
                                                      │
vmlh-run ─► 写 vmlh-hook.json ─► ShellExecuteEx(vmware.exe --locale <tag>)
          ─► CreateRemoteThread(LoadLibraryW(vmlh-hook.dll))
                                                      ▼
vmware.exe ─► CreateFileW(.../messages/<tag>/vmware.vmsg)
                └─ vmlh-hook: 后缀匹配 → 改开 <catalog>
                                                      ▼
                                    VMware 自己的 vmsg 解析器读取合并目录
```

## Hook 模块

`vmlh-hook` 由多个独立层组成：

| 模块 | 作用 |
|---|---|
| 文件/加载器 Hook | 把 `messages/<locale>/*.vmsg` 与资源 DLL 重定向到语言包 |
| 子进程注入 | 拦截 `CreateProcessW`，向 `vmnetcfg.exe` 注入 Hook 并补充 `--locale` |
| locale Hook | 修正 `vmnetcfg.exe` 的 `Msg_SetLocale` / `Locale_GetUserLanguage` 行为 |
| 字体 Hook | `CreateFont*` 将 shell 对话框字体替换为 CJK 字体 |
| GDI 文本 Hook | 绘制 CJK 文本时临时选择 CJK 字体并应用文本桥 |
| 文本桥 | 对资源/硬编码界面在 `SetWindowText`、`DrawText`、`TextOut` 边界替换原文 |

## 启动方式

- 启动器用 `ShellExecuteExW` + `SEE_MASK_NOCLOSEPROCESS` 启动 VMware。这种普通用户启动语义能避免
  直接 `CreateProcess` 时可能出现的启动环境差异。
- 启动后立即注入 Hook DLL，使 Hook 在 VMware 读取语言目录之前生效；启动器不等待 VMware 退出。
- `ShellExecuteEx` 不保证传递启动器设置的 `VMLH_*` 环境变量，因此启动器把配置写到 Hook DLL
  同目录的 `vmlh-hook.json`，并额外写到用户数据目录 `hook.json` 作为后备。Hook 优先读环境变量，
  其次读这两个文件。
- 注入失败不会终止 VMware；启动器记录日志后让 VMware 以原版英文运行。

## Hook 匹配规则（vmlh-core::paths）

- 后缀匹配 `/messages/<tag>/vmware.vmsg`，不依赖安装根目录；兼容长路径前缀与 `x64` 子目录进程。
- `tag` 只允许 `[A-Za-z0-9_-]{1,32}`，拒绝路径穿越。
- 只重定向只读打开（无写/删除权限，且 disposition 不是 `CREATE_ALWAYS` / `TRUNCATE_EXISTING`）。
- 资源 DLL 只在语言包内确实存在时重定向；目录属性探测返回目录属性。
- 其他路径原样调用原函数。

## 旧版资源层

`messages/<locale>/` 下还可能出现 `vmui-<locale>.dll`、`vmappsdk-<locale>.dll` 以及
`(null).vmsg` 这类名称。Hook 对 locale 目录下的任意 `.vmsg` 做统一重定向；资源 DLL 只在语言包
提供时重定向。语言包中的 `text-map.json` 为未经过 vmsg 的旧版界面提供原文到译文的映射。

## 配置（vmlh-hook.json）

```json
{
  "locale": "zh_CN",
  "catalog": "<data>/cache/<version>/zh_CN-<sha>.vmsg",
  "packDir": "",
  "logDir": "<data>/logs",
  "resources": {},
  "textMap": "<data>/packs/<locale>/text-map.json"
}
```

环境变量（`VMLH_HOOK_ABI`、`VMLH_CATALOG`、`VMLH_LOCALE`、`VMLH_LOG_DIR`、`VMLH_RES_*`）优先。

## 失败语义

| 场景 | 行为 |
|---|---|
| 缺少 ABI、配置或 catalog | Hook 立即 no-op |
| 注入失败 | VMware 继续以原版启动，启动器记录原因 |
| 部分 Hook 安装失败 | 已安装的生效，日志记录，不崩溃 |
| 未知版本/布局 | 后缀不命中，原版运行 |
| 翻译格式参数错误 | build/check 拒绝发布 |

## 扩展方向

- 子进程注入（辅助 UI 进程）。
- `NtCreateFile` 后备后端。
- 目录枚举虚拟化，使新语言出现在首选项列表。
- 翻译资源 DLL（对话框/菜单）。
- 硬编码文本桥接（默认关闭）。
