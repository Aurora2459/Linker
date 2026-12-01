# Linker 数据格式规范 v1

本文是实现落地的持久化规范，由 Agent 定稿（依据 DESIGN/BEHAVIOR/DATA_MODEL 的产品语义）。
任何不兼容修改必须提升 `format_version` 并在启动时做显式迁移；未知的更高版本必须拒绝写入。

## 1. 项目磁盘布局

```text
<ProjectRoot>/
├── 视觉设定/Q版设定.png        # 真实工作文件，Linker 不移动、不重命名、不改写
├── 文字设定/核心设定.md
├── 音视频/参考视频.mp4
└── .linker/                    # 管理目录（内部名固定，不参与扫描/预览/监听）
    ├── project.json            # 项目标识与格式版本
    ├── metadata.sqlite         # 身份、版本、标签、关联（SQLite，WAL）
    ├── objects/                # 不可变内容快照，内容寻址
    │   └── ab/abcdef...        # <BLAKE3 前 2 位>/<BLAKE3 全 64 位 hex>
    ├── cache/                  # 可重建缓存（缩略图等），非唯一数据
    │   └── thumbs/<assetId>-<hash16>-<size>.jpg
    └── tmp/                    # 写入暂存区，启动时可安全清空
```

- `.linker/` 为保留名：扫描、文件树、预览一律排除；不做递归监听；不作为静态资源目录暴露。
- 原始文件位置、名称、字节完全由用户和外部软件掌握。Linker 只在用户显式编辑/恢复/新版本时写入工作文件。
- 删除 `.linker/` 会丢失身份/版本/标签/关联，原始文件仍可独立使用。不宣传为无损操作。

## 2. project.json

```json
{
  "app": "linker",
  "format_version": 1,
  "project_id": "0193f2c1-...-uuid-v4",
  "name": "Aurora",
  "created_at": "2026-11-24T12:00:00Z"
}
```

- 全部为项目内相对信息；不含绝对路径、设备 ID、全局缓存引用 ⇒ 项目目录整体复制后可直接使用。
- `format_version` 高于程序支持时：拒绝写入，只读打开或提示升级程序。

## 3. metadata.sqlite

- `PRAGMA journal_mode=WAL`, `foreign_keys=ON`, `synchronous=FULL`。
- 权威 schema 见 `backend/src/meta/schema.sql`；`schema_version` 存于 `meta` 表。
- 启动迁移前复制 `metadata.sqlite` 为 `metadata.sqlite.bak-<schema_version>`；迁移失败则停止并保留备份。

### 3.1 表概要

| 表 | 语义 |
|---|---|
| `meta(key,value)` | schema_version、project_id 等 |
| `asset(id, rel_path, kind, status, file_id, volume_id, size, mtime, content_hash, baseline_version_id, created_at, updated_at)` | 逻辑文件身份，路径可变 |
| `version(id, asset_id, seq, display_name, note, created_at, object_hash, original_name, size, media_type, pinned)` | 不可变快照的逻辑记录；`seq` 为本资产内自增序号（用于建议编号） |
| `object(hash, size, ref_count, created_at)` | 内容寻址对象（`objects/<h2>/<hash>`） |
| `tag(id, name, color)` / `asset_tag(asset_id, tag_id)` | 文件级标签；`color` 可空，`#RRGGBB` |
| `relation(id, source_asset_id, source_version_id, target_asset_id, target_version_id, label, description, origin, created_at)` | 有向关联，两端各可指向文件或具体版本 |
| `inline_ref(id, source_asset_id, source_version_id, target_asset_id, target_version_id, count, context)` | 正文引用派生索引（`origin='inline'`），与手动关系分表以便安全重建 |
| `op_journal(id, kind, payload, state, created_at)` | 跨存储操作日志（快照发布、恢复、编辑保存）用于崩溃后识别中断操作 |
| `edit_session(id, asset_id, opened_hash, opened_at, last_seen)` | 编辑会话，用于服务端可知的未保存状态与关闭确认 |

- `status` ∈ `present` | `modified` | `missing`
- `asset.file_id` / `volume_id` 为平台文件 ID 的可空字符串形式；跨卷/跨设备不可靠，仅作辅助线索。
- `version.pinned=1` 表示被正文引用/关系固定引用，删除前需要检查（不做自动传播）。

### 3.2 引用完整性

- `version.asset_id → asset.id ON DELETE CASCADE`。
- `relation.source_version_id → version.id`，且应用层校验 `version.asset_id == relation.source_asset_id`（目标端同理）。
- 删除版本前检查：`relation` 两端、`inline_ref` 两端被引用则默认拒绝（返回冲突，要求先处理）。

## 4. 内容对象与快照发布顺序

发布顺序（崩溃安全）：
1. 流式复制工作文件 → `.linker/tmp/<uuid>.part`，同时计算 BLAKE3 与大小。
2. 校验源稳定性（复制前后 size+mtime 一致；必要时重试，最多 2 次）。
3. `fsync` 后原子 rename 到 `objects/<h2>/<hash>`（若已存在则丢弃暂存，复用已有对象）。
4. `INSERT OR IGNORE object`，再在单个事务内插入 `version` 并更新 `asset.baseline_version_id`。
5. 删除 `op_journal` 记录。

⇒ 版本记录永不指向不存在的对象；崩溃只会遗留可识别的孤儿对象或 `.tmp` 残留，不影响已发布版本。
孤儿对象仅供显式检查/清理，MVP 不自动回收。

## 5. Markdown 正文引用编码（D18 定案）

**采用标准 Markdown 链接/图片语法 + `linker:` 前缀标题元数据。**

```markdown
![Q版设定 v1.1](../../视觉设定/Q版设定.png "linker:a=ASSET_UUID v=VERSION_UUID n=Q版设定")
[参考视频](../../音视频/参考视频.mp4 "linker:a=ASSET_UUID")
```

规则：
- 链接目标保持普通相对路径 ⇒ 外部编辑器、GitHub、Typora 等可正常渲染/打开；Linker 移动文件时可重写路径。
- 标题串以 `linker:` 开头，空格分隔 `k=v`：
  - `a` = asset UUID（稳定身份，路径移动后仍可解析）
  - `v` = version UUID（可省略 ⇒ 文件级引用，打开当前工作文件）
  - `n` = 可选可读名称，供目标缺失时显示占位
- 解析优先级：`a`（+`v`）→ 回退到相对路径解析 → 仍失败则显示缺失占位，不自动改指其他版本。
- 不使用自定义 fenced 块、不引入脚本、不依赖远程资源 ⇒ 满足"普通 Markdown 仍可由外部编辑器读取"。
- 历史版本的正文引用在版本发布时固化到 `inline_ref(source_version_id=...)`；工作文件正文引用以 `source_version_id=NULL` 记录。
- 移除正文引用时只删除对应 `inline_ref` 行；不触碰 `relation` 表的手动关系。

解析与序列化实现见 `backend/src/meta/inline.rs`，测试见同文件 `#[cfg(test)]`。

## 6. 缓存

- `cache/thumbs/<assetId>-<contenthash16>-<size>.jpg`：JPEG 缩略图，可随时删除重建。
- 缓存不含唯一数据；`cache/` 删除后仅影响首次浏览速度。

## 7. 迁移与备份

- `schema_version` 与 `format_version` 同时存在于 sqlite `meta` 表与 `project.json`；以 `project.json` 为准判断只读/拒绝。
- 迁移步骤：备份 sqlite → 在事务内执行迁移脚本 → 更新 `meta.schema_version` → 失败则回滚并保留备份。

### 7.1 版本历史

| schema_version | 变更 |
|---|---|
| 1 | 初始结构 |
| 2 | `tag` 增加 `color TEXT`（可空）。旧库迁移时补列，已有标签 `color = NULL` |

### 7.2 迁移实现约定

- 需要迁移时（库里版本 < 程序版本），**先把 `metadata.sqlite` 复制为
  `metadata.sqlite.bak-<旧版本号>`**，再执行迁移；备份失败则中止，不带着未备份的库继续改。
- 每一步迁移在事务内执行；任何一步失败即回滚并返回错误，保留备份供人工恢复。
- 迁移完成后才更新 `meta.schema_version`。写入新版本号必须与结构变更处于同一事务边界内，
  避免"列已加、版本号没写"导致下次启动重复执行 ALTER 而报错。
- 数据格式文档（本文）随 schema 变更同步更新，禁止只有代码、没有文档的格式变更。
