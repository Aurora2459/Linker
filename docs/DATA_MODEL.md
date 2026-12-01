# 数据模型与磁盘布局

本文是逻辑设计而非最终 SQL schema。Agent 可根据 PoC 调整字段、索引、数据访问方式；不得改变 DESIGN / BEHAVIOR 的产品语义。

## 1. 项目磁盘布局 [DEFAULT]

```text
Aurora/
├── 视觉设定/
│   └── Q版设定.png           # 真实工作文件
├── 文字设定/
│   └── 核心设定.md           # 真实工作文件
├── 音视频/
│   └── 参考视频.mp4
└── .linker/
    ├── project.json          # 项目标识、格式版本、必要项目配置
    ├── metadata.sqlite       # 文件身份、版本、标签、关系
    ├── objects/              # 不可变文件快照，内容寻址
    │   └── ab/ab...          # 可采用哈希分片
    └── cache/                # 可重建缩略图等
```

内部目录名暂定 `.linker/`。全局应用配置、最近项目列表与日志放系统应用数据目录，不混入项目；项目配置使用相对路径或与根目录无关的 ID。项目可完整迁移，不依赖原绝对路径、设备文件 ID 或全局缓存。移除 `.linker/` 将失去历史和关系等管理信息，当前原始文件仍独立可用；不要将删除管理目录宣传为无损操作。

## 2. 核心实体

| 实体 | 建议字段 | 语义 |
|---|---|---|
| Project | id, format_version, name | 独立项目根目录 |
| Asset | id, relative_path, status, optional_file_identity, last_observed_size/mtime/hash, baseline_version_id | 逻辑文件身份，路径可变；缺失状态保留 |
| Version | id, asset_id, display_name, created_at, note, object_hash, original_name, size, media_type | 一份不可变内容快照的逻辑记录 |
| Object | hash, size, storage_path | 内容寻址、可跨同项目版本去重 |
| Tag | id, name | 用户定义标签 |
| AssetTag | asset_id, tag_id | 多对多关系 |
| Relation | id, source_asset_id, source_version_id?, target_asset_id, target_version_id?, label?, description?, origin | 一条有向关系；两端可独立选版本 |

`origin` 可区分 manual、inline 等来源。正文引用索引也可采用独立表，但对 UI 提供统一视图。工作文件正文引用使用文件级来源和 inline 来源标记，历史正文使用具体版本来源。若需区分工作副本与纯文件级手动关系，应明确展示，不改变用户理解。

逻辑关系：Asset 1:N Version；Version N:1 Object；Asset N:M Tag；Relation 两端各指向 Asset 或其 Version。数据层验证版本确实属于指定资产，禁止错误归属。版本显示名不是主键；关系使用稳定 ID。查询正向/反向均走索引，无需存两份互逆记录。

## 3. 关系示例

```json
[
  {"id":"r1","source":{"assetId":"B","versionId":"B-22"},"target":{"assetId":"A","versionId":"A-11"},"label":"参考","origin":"inline"},
  {"id":"r2","source":{"assetId":"B","versionId":"B-22"},"target":{"assetId":"C","versionId":null},"origin":"inline"},
  {"id":"r3","source":{"assetId":"C","versionId":null},"target":{"assetId":"A","versionId":"A-12"},"origin":"manual"}
]
```

示例 ID 为可读占位符，实际使用 UUID 等稳定 ID；`null` 表示文件本身，打开工作文件而非自动选择某固定版本。关系名不触发业务处理。

## 4. 一致性与持久化

- SQLite 启用外键并为路径、资产/版本归属、标签及关系两端建立必要索引。跨平台路径大小写规则需根据目标系统处理，保留原始显示形式；避免大小写冲突或路径别名导致错误覆盖。
- 快照写入先流式复制到暂存文件并计算哈希；验证源稳定及快照完整；安全发布对象后再提交可见版本记录。共享对象只读、不可覆盖。失败/崩溃遗留对象可以保留待显式检查，不发布破损版本。
- 更新工作文件与创建版本涉及两个持久化系统；设计事务式操作日志或等效恢复机制，使重启能识别中断操作。数据库事务本身不保证文件系统原子性。
- 版本恢复及 Markdown 编辑采用同目录临时写入、安全替换及冲突检测，尽量保留文件权限等必要属性；不同 OS 的原子替换能力需要验证。
- 默认不自动清理历史快照。确有清理操作时先核实所有版本和正文引用，再由用户确认。缓存目录不存唯一数据。
- 明确 schema/format 版本，启动迁移前备份，失败可恢复；不支持较新格式时拒绝写入而非降级覆盖。

## 5. 规模与扩展性

第一版完整快照 + 内容哈希去重即可，不实现二进制增量或 Git 提交树。音视频/模型可能较大，应显示大小并按需流式处理，不把完整文件放入数据库或 JS 内存。全文搜索、额外预览格式、图谱可在不改变核心实体语义的前提下增量加入。
