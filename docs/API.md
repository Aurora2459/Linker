# Linker 本地 API 契约 v1

所有请求走 `http://127.0.0.1:<port>`，仅 loopback。WebUI 由同一服务内嵌提供（`/`）。

## 0. 认证与会话

- 启动时生成 32 字节随机 token（不可猜测）。WebUI 入口 URL 携带 `?t=<token>`，服务端换取 `HttpOnly; SameSite=Strict; Path=/` 的 cookie `linker_session`。
- 校验（全部写入与读取 API）：
  - `Host` 必须是 `127.0.0.1:<port>` 或 `localhost:<port>`（拒绝其它 ⇒ 403 DNS rebinding 防护）。
  - 状态改变请求必须带 `Origin`/`Referer` 且与 Host 一致，或带 `X-Linker-Request: 1`（拒绝跨源 ⇒ CSRF 防护）。
  - `GET /health` 与会话换取端点 `GET /auth/session?t=` 免 CSRF 检查但仍校验 Host。
- 任何路径都以「项目内相对路径」或「asset/version UUID」表达，服务端不接受绝对路径。
- 响应统一错误体：`{ "code": "conflict", "message": "…" }`，HTTP 状态码对应 400/403/404/409/413/501/500。

## 1. 应用与项目

| 方法 | 路径 | 说明 |
|---|---|---|
| GET | `/health` | `{"ok":true,"version":"0.1.0"}` 免认证，用于桌面窗健康探测 |
| GET | `/auth/session?t=<token>` | 换取会话 cookie，302 到 `/` |
| GET | `/api/status` | `{ running, version, port, project: ProjectInfo \| null }` |
| GET | `/api/project` | 当前项目信息或 `null` |
| POST | `/api/project/open` | body `{ "path": "D:/Aurora" }`（仅由桌面窗口的本地目录对话框产生，或已授权最近项目） |
| POST | `/api/project/pick` | 触发系统目录选择对话框（由桌面窗进程执行），返回 `{ "path": "..." }` |
| POST | `/api/project/close` | 关闭当前项目，释放监听器 |
| GET | `/api/project/recent` | 最近项目列表（全局配置） |
| GET | `/api/project/integrity` | 崩溃后遗留：`{ orphan_objects, orphan_tmp, pending_journal }` |
| POST | `/api/project/integrity/cleanup` | 显式确认后清理 `.linker/tmp`（不动 objects） |

`ProjectInfo`：
```json
{ "id":"uuid","name":"Aurora","root":"D:/Aurora","formatVersion":1,
  "readOnly":false,"assetCount":12,"missingCount":0 }
```

## 2. 文件树与浏览

| 方法 | 路径 | 说明 |
|---|---|---|
| GET | `/api/tree?path=` | 单层目录：`{ path, entries:[Entry] }`，`Entry` 见下 |
| GET | `/api/list?path=&sort=name|mtime|size&order=asc|desc&tag=&q=&status=` | 单层文件列表（含子目录项） |
| GET | `/api/assets?path=&tag=&q=&status=&limit=&offset=` | 递归 + 过滤的文件资产列表（搜索/标签视图用） |
| GET | `/api/asset/:id` | 文件详情（见 §4） |
| GET | `/api/search?q=` | `{ assets:[AssetBrief], tags:[Tag] }` 简名/路径/标签匹配 |

`Entry`：
```json
{ "name":"Q版设定.png","relPath":"视觉设定/Q版设定.png","isDir":false,
  "size":20480,"mtimeMs":1700000000000,"kind":"image",
  "mime":"image/png","assetId":"uuid|null",
  "versioned":true,"status":"present|modified|missing","versionCount":3,
  "tags":["角色","参考"] }
```

`kind` ∈ `image | video | audio | markdown | text | other | dir`（仅用于 UI 选择预览方式，不影响可管理性）。

## 3. 文件操作

| 方法 | 路径 | 说明 |
|---|---|---|
| POST | `/api/fs/mkdir` | `{ path:"目录" }` 相对当前目录 |
| POST | `/api/fs/rename` | `{ path, newName }` |
| POST | `/api/fs/move` | `{ path, destDir }` 同名冲突返回 409 |
| POST | `/api/fs/delete` | `{ paths:[...], toTrash:true }` 优先系统回收站 |
| POST | `/api/fs/import` | multipart：`file`（可多个）+ `dir`（目标目录）；同名返回 409 + `{conflict:["name"]}` |
| POST | `/api/fs/open-external` | `{ assetId }` 或 `{ path }`：系统默认软件打开 |
| POST | `/api/fs/reveal` | `{ assetId }` 或 `{ path }`：文件管理器定位 |
| POST | `/api/fs/rescan` | 强制重扫当前项目 |

同名冲突一律 409，绝不静默覆盖；由 UI 提供「改名 / 取消 / 作为已有文件新版本」。

## 4. 文件资产详情

`GET /api/asset/:id` 返回：
```json
{ "id":"uuid","relPath":"文字设定/核心设定.md","name":"核心设定.md",
  "status":"modified","kind":"markdown","mime":"text/markdown",
  "size":1024,"mtimeMs":1700,"contentHash":"hex|null",
  "versioned":true,
  "baseline":{ "versionId":"uuid","displayName":"2.2","hash":"hex" } | null,
  "dirtyVsBaseline": true,
  "versions":[ { "id":"uuid","displayName":"2.2","note":null,"createdAt":1700,
                 "size":1024,"mediaType":"text/markdown","objectHash":"hex" } ],
  "tags":[{ "id":"uuid","name":"角色" }],
  "relations":{ "out":[{Relation}], "in":[{Relation}] },
  "inlineRefs":{ "out":[{InlineRef}], "in":[{InlineRef}] },
  "rebindCandidates":[{ "id":"uuid","relPath":"...","reason":"...","evidence":"..." }],
  "previewable": true, "editable": true }
```

`Relation`：
```json
{ "id":"uuid","label":"参考","description":null,"origin":"manual",
  "source":{ "assetId":"uuid","assetName":"B.md","assetPath":"...","versionId":"uuid|null","versionName":"2.2|null" },
  "target":{ ...同结构... } }
```
`InlineRef` 同结构，额外 `occurrence`（出现次数）。

| 方法 | 路径 | 说明 |
|---|---|---|
| POST | `/api/asset/:id/version` | `{ displayName?, note? }` 保存新版本 |
| POST | `/api/asset/:id/version/from-file` | `{ sourcePath, displayName?, note? }` 用另一文件作为新版本 |
| POST | `/api/asset/:id/enable-versioning` | 开启版本管理（不自动建版本） |
| POST | `/api/asset/:id/rebind` | `{ path }` 手动绑定到新路径 |
| POST | `/api/asset/:id/dismiss-rebind` | 丢弃重绑候选 |
| PUT | `/api/asset/:id/tags` | `{ tags:["角色","参考"] }` 覆盖式设置 |

## 5. 版本

| 方法 | 路径 | 说明 |
|---|---|---|
| GET | `/api/version/:id` | 版本元信息 |
| GET | `/api/version/:id/content?disposition=inline\|attachment&name=` | 流式返回快照内容（Range 支持），历史只读 |
| GET | `/api/version/:id/download` | 导出为副本（Content-Disposition: attachment） |
| POST | `/api/version/:id/restore` | `{ onDirty:"save-current"|"overwrite"|"cancel", expectedHash? }` 恢复旧内容到工作文件 |
| PATCH | `/api/version/:id` | `{ displayName?, note? }` 修改元信息 |
| DELETE | `/api/version/:id` | 删除版本；有引用返回 409 `{ refs:{relations:[], inlineRefs:[]} }` |

恢复语义（BEHAVIOR §2）：先检查工作文件是否已修改/并发写入；有修改时必须显式 `onDirty`。
恢复只改工作文件字节，不改历史。

## 6. 关联

| 方法 | 路径 | 说明 |
|---|---|---|
| POST | `/api/relation` | `{ source:{assetId,versionId?}, target:{assetId,versionId?}, label?, description? }` |
| PATCH | `/api/relation/:id` | 修改 label/description/target |
| DELETE | `/api/relation/:id` | 删除一条手动关系 |
| GET | `/api/relation/for?assetId=&versionId=` | 出/入关系。`assetId` **必填**（定位资产）；`versionId` 可选，用于收窄到该具体版本（同时返回文件级关系需另传空）。缺 `assetId` 返回 400。见 DECISIONS D24 |

不检查循环、不做传递解析、不自动更新 —— 只做引用完整性（版本必须属于该 asset）与完全重复提示。

## 7. 标签

| 方法 | 路径 | 说明 |
|---|---|---|
| GET | `/api/tags` | `[{id,name,color,count}]` |
| POST | `/api/tags` | `{ name, color? }` 创建或复用 |
| PATCH | `/api/tags/:id` | `{ name?, color? }` 改名或改颜色 |
| DELETE | `/api/tags/:id` | 删除标签（连带移除引用） |

`color`：可空字符串。为空表示使用主题默认色；非空时必须是 `#RRGGBB` 形式，
服务端校验并拒绝其它格式（400）。它只影响显示，不构成业务分类语义。

## 7b. 批量操作

面向"多选后一次处理"，语义与单资产端点一致，只是原子性不同（见下）。

| 方法 | 路径 | 说明 |
|---|---|---|
| POST | `/api/batch/enable-versioning` | `{ assetIds: [] }` → `{ ok: [], failed: [{assetId, code, message}] }` |
| POST | `/api/batch/tags` | `{ assetIds: [], add?: [], remove?: [] }` → 同上 |

批量端点**不做全或无**：逐项执行，返回每一失败项及其原因。理由是本地单用户场景下
"部分成功"比"整批回滚"更符合预期（用户通常只关心哪一个没成）。调用方必须展示 `failed`，
不得静默忽略。

## 8. 预览与媒体

| 方法 | 路径 | 说明 |
|---|---|---|
| GET | `/api/media/asset/:id` | 工作文件流（Range 支持，授权路径） |
| GET | `/api/media/version/:id` | 历史快照流（Range 支持） |
| GET | `/api/thumb/asset/:id?size=256` | JPEG 缩略图；不可解码返回 415 |
| POST | `/api/thumb/warm` | `{ assetIds:[...] }` 预热 |

媒体响应头：`Accept-Ranges: bytes`、`Cache-Control: private, max-age=0, must-revalidate`、`ETag: "<hash>"`、
`Content-Security-Policy: default-src 'none'; sandbox`。绝不返回 `text/html` 内联。

## 9. 编辑（Markdown / 纯文本）

| 方法 | 路径 | 说明 |
|---|---|---|
| GET | `/api/edit/:assetId` | `{ content, openedHash, revision, mediaType }` 打开编辑会话 |
| POST | `/api/edit/:assetId/save` | `{ content, openedHash, clientId, force?:false }` 保存 |
| POST | `/api/edit/:assetId/heartbeat` | 会话保活（用于退出前确认） |
| POST | `/api/edit/:assetId/close` | 结束会话 |
| GET | `/api/edit/sessions` | 当前未保存编辑会话（退出确认用） |

保存冲突（BEHAVIOR §5）：服务端重新读取工作文件哈希，若 ≠ `openedHash` 则返回 409
`{ code:"conflict", current:{hash,content,revision} }`；除非 `force:true` 明确覆盖。
保存写入采用同目录临时文件 + 原子替换；保存正文与创建版本是两个独立操作。

## 10. 正文引用（Markdown）

| 方法 | 路径 | 说明 |
|---|---|---|
| GET | `/api/inline/refs?assetId=&versionId=` | 该正文解析出的引用 |
| POST | `/api/inline/resolve` | `{ text }` → 解析结果（不落库），供编辑器插入前预览 |

引用语法（详见 DATA_FORMAT.md §5）：标准 Markdown + `linker:` 标题元数据。

## 11. 事件

| 方法 | 路径 | 说明 |
|---|---|---|
| GET | `/api/events` | SSE：`{type:"fs-changed"|"project-changed"|"edit-conflict", payload}` |

## 12. 安全响应头（所有响应）

```
Content-Security-Policy: default-src 'self'; img-src 'self' data: blob:; media-src 'self' blob:;
  style-src 'self' 'unsafe-inline'; script-src 'self'; connect-src 'self'; object-src 'none';
  frame-ancestors 'none'; base-uri 'none'; form-action 'self'
X-Content-Type-Options: nosniff
Referrer-Policy: no-referrer
Cross-Origin-Opener-Policy: same-origin
Cross-Origin-Resource-Policy: same-origin
```
无任何远程资源引用；无宽松 CORS。
