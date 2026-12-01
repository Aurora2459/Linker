-- Linker metadata schema, version 2
-- 权威定义；变更必须提升 meta.schema_version 并附迁移脚本（见 meta/db.rs 的 run_steps）。
PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

-- 逻辑文件身份。路径可变，身份用 UUID。
CREATE TABLE IF NOT EXISTS asset (
    id                  TEXT PRIMARY KEY,
    rel_path            TEXT NOT NULL,              -- 原始显示形式，正斜杠分隔，相对项目根
    rel_path_norm       TEXT NOT NULL,              -- 小写 + NFC，用于跨平台大小写/别名去重
    kind                TEXT NOT NULL DEFAULT 'file' CHECK (kind IN ('file')),
    status              TEXT NOT NULL DEFAULT 'present'
                          CHECK (status IN ('present','modified','missing')),
    file_id             TEXT,                       -- 平台文件 ID（可空，仅线索）
    volume_id           TEXT,
    size                INTEGER NOT NULL DEFAULT 0,
    mtime_ms            INTEGER NOT NULL DEFAULT 0,
    content_hash        TEXT,                       -- 最近观测到的内容哈希（工作文件）
    baseline_hash       TEXT,                       -- 最近保存版本的哈希（用于判定已修改）
    baseline_version_id TEXT,
    versioned           INTEGER NOT NULL DEFAULT 0, -- 是否启用版本管理
    created_at          INTEGER NOT NULL,
    updated_at          INTEGER NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_asset_path ON asset(rel_path_norm);
CREATE INDEX IF NOT EXISTS idx_asset_status ON asset(status);

-- 不可变内容快照的逻辑记录。
CREATE TABLE IF NOT EXISTS version (
    id            TEXT PRIMARY KEY,
    asset_id      TEXT NOT NULL REFERENCES asset(id) ON DELETE CASCADE,
    seq           INTEGER NOT NULL,                 -- 资产内自增序号，用于建议显示编号
    display_name  TEXT NOT NULL,
    note          TEXT,
    created_at    INTEGER NOT NULL,
    object_hash   TEXT NOT NULL,
    original_name TEXT NOT NULL,
    size          INTEGER NOT NULL,
    media_type    TEXT
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_version_asset_seq ON version(asset_id, seq);
CREATE INDEX IF NOT EXISTS idx_version_object ON version(object_hash);

-- 内容寻址对象；ref_count 仅作统计，删除以显式检查为准。
CREATE TABLE IF NOT EXISTS object (
    hash       TEXT PRIMARY KEY,
    size       INTEGER NOT NULL,
    ref_count  INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS tag (
    id    TEXT PRIMARY KEY,
    name  TEXT NOT NULL,
    color TEXT                                   -- #RRGGBB；NULL = 使用主题默认色
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_tag_name ON tag(name);

CREATE TABLE IF NOT EXISTS asset_tag (
    asset_id TEXT NOT NULL REFERENCES asset(id) ON DELETE CASCADE,
    tag_id   TEXT NOT NULL REFERENCES tag(id) ON DELETE CASCADE,
    PRIMARY KEY (asset_id, tag_id)
);
CREATE INDEX IF NOT EXISTS idx_asset_tag_tag ON asset_tag(tag_id);

-- 有向关联：两端各可指向文件本身（version=NULL）或具体版本。
CREATE TABLE IF NOT EXISTS relation (
    id                TEXT PRIMARY KEY,
    source_asset_id   TEXT NOT NULL REFERENCES asset(id) ON DELETE CASCADE,
    source_version_id TEXT REFERENCES version(id),
    target_asset_id   TEXT NOT NULL REFERENCES asset(id) ON DELETE CASCADE,
    target_version_id TEXT REFERENCES version(id),
    label             TEXT,
    description       TEXT,
    origin            TEXT NOT NULL DEFAULT 'manual' CHECK (origin IN ('manual','inline')),
    created_at        INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_rel_src ON relation(source_asset_id, source_version_id);
CREATE INDEX IF NOT EXISTS idx_rel_tgt ON relation(target_asset_id, target_version_id);

-- 正文引用派生索引（可从 Markdown 正文重建，与手动关系分离）
CREATE TABLE IF NOT EXISTS inline_ref (
    id                TEXT PRIMARY KEY,
    source_asset_id   TEXT NOT NULL REFERENCES asset(id) ON DELETE CASCADE,
    source_version_id TEXT REFERENCES version(id),
    target_asset_id   TEXT NOT NULL REFERENCES asset(id) ON DELETE CASCADE,
    target_version_id TEXT REFERENCES version(id),
    occurrence        INTEGER NOT NULL DEFAULT 1,
    context           TEXT,
    updated_at        INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_inline_src ON inline_ref(source_asset_id, source_version_id);
CREATE INDEX IF NOT EXISTS idx_inline_tgt ON inline_ref(target_asset_id, target_version_id);

-- 跨存储操作日志：识别崩溃/中断的发布、恢复、编辑保存
CREATE TABLE IF NOT EXISTS op_journal (
    id         TEXT PRIMARY KEY,
    kind       TEXT NOT NULL,
    payload    TEXT NOT NULL,
    state      TEXT NOT NULL DEFAULT 'pending'
                 CHECK (state IN ('pending','committed','failed')),
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_journal_state ON op_journal(state, created_at);

-- 编辑会话：服务端可知的未保存状态，用于退出前确认
CREATE TABLE IF NOT EXISTS edit_session (
    id           TEXT PRIMARY KEY,
    asset_id     TEXT NOT NULL REFERENCES asset(id) ON DELETE CASCADE,
    client_id    TEXT NOT NULL,
    opened_hash  TEXT NOT NULL,
    dirty        INTEGER NOT NULL DEFAULT 0,
    opened_at    INTEGER NOT NULL,
    last_seen    INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_edit_asset ON edit_session(asset_id);

-- 缺失记录的手动重绑候选（外部变化导致身份无法唯一确定时）
CREATE TABLE IF NOT EXISTS rebind_candidate (
    id          TEXT PRIMARY KEY,
    asset_id    TEXT NOT NULL REFERENCES asset(id) ON DELETE CASCADE,
    rel_path    TEXT NOT NULL,
    reason      TEXT NOT NULL,
    evidence    TEXT,
    created_at  INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_rebind_asset ON rebind_candidate(asset_id);
