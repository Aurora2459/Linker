//! 内容寻址对象存储与崩溃安全的快照发布。
//!
//! 发布顺序（见 docs/DATA_FORMAT.md §4）：
//!   1. 流式复制 → tmp/<uuid>.part，同时算 BLAKE3 + size
//!   2. 校验源稳定性（复制前后 size+mtime 不变）
//!   3. fsync 后原子 rename 到 `objects/<h2>/<hash>`
//!   4. 事务内写 object + version + asset.baseline
//!
//!   ⇒ 已发布版本永不指向不存在的对象。

use crate::error::{AppError, Result};
use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};

/// 流式复制的块大小：8 MiB，兼顾大视频与内存。
const CHUNK: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct ObjectStore {
    objects_dir: PathBuf,
    tmp_dir: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishResult {
    pub hash: String,
    pub size: u64,
    /// 该对象此前是否已存在（内容去重命中）
    pub deduped: bool,
}

impl ObjectStore {
    pub fn new(linker_dir: &Path) -> Result<Self> {
        let objects_dir = linker_dir.join("objects");
        let tmp_dir = linker_dir.join("tmp");
        std::fs::create_dir_all(&objects_dir)?;
        std::fs::create_dir_all(&tmp_dir)?;
        Ok(Self {
            objects_dir,
            tmp_dir,
        })
    }

    pub fn objects_dir(&self) -> &Path {
        &self.objects_dir
    }

    pub fn tmp_dir(&self) -> &Path {
        &self.tmp_dir
    }

    /// 对象的磁盘路径（哈希分片）
    pub fn path_for(&self, hash: &str) -> Result<PathBuf> {
        if hash.len() < 3 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(AppError::bad("非法对象哈希"));
        }
        Ok(self.objects_dir.join(&hash[..2]).join(hash))
    }

    pub fn exists(&self, hash: &str) -> bool {
        self.path_for(hash).map(|p| p.is_file()).unwrap_or(false)
    }

    pub fn size_of(&self, hash: &str) -> Option<u64> {
        self.path_for(hash)
            .ok()
            .and_then(|p| std::fs::metadata(p).ok())
            .map(|m| m.len())
    }

    /// 从源文件发布对象。源可以是任意已授权路径。
    pub fn publish_from_file(&self, src: &Path) -> Result<PublishResult> {
        let before = std::fs::metadata(src)?;
        if !before.is_file() {
            return Err(AppError::bad("只能对普通文件创建快照"));
        }

        let tmp_path = self.tmp_dir.join(format!("{}.part", uuid::Uuid::new_v4()));
        let res = self.copy_hashing(src, &tmp_path);

        let (hash, size) = match res {
            Ok(v) => v,
            Err(e) => {
                let _ = std::fs::remove_file(&tmp_path);
                return Err(e);
            }
        };

        // 源稳定性：复制期间源被改动 ⇒ 拒绝发布（避免发布混合字节）
        let after = std::fs::metadata(src)?;
        if after.len() != before.len()
            || mtime_ms(&after) != mtime_ms(&before)
            || size != after.len()
        {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(AppError::conflict(
                "文件在读取过程中发生变化，未发布版本；请稍后重试",
            ));
        }

        self.publish_from_tmp(&tmp_path, &hash, size)
    }

    /// 把已算好哈希的暂存文件提升为对象。
    pub fn publish_from_tmp(&self, tmp_path: &Path, hash: &str, size: u64) -> Result<PublishResult> {
        let dest = self.path_for(hash)?;
        if dest.is_file() {
            // 内容已存在：去重，丢弃暂存
            let _ = std::fs::remove_file(tmp_path);
            return Ok(PublishResult {
                hash: hash.to_string(),
                size,
                deduped: true,
            });
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // 同目录 rename 在同一卷上是原子的；跨卷时 fs::rename 会失败，退回复制
        match std::fs::rename(tmp_path, &dest) {
            Ok(()) => {}
            Err(_) => {
                std::fs::copy(tmp_path, &dest)?;
                sync_file(&dest)?;
                let _ = std::fs::remove_file(tmp_path);
            }
        }
        sync_file(&dest)?;
        Ok(PublishResult {
            hash: hash.to_string(),
            size,
            deduped: false,
        })
    }

    /// 只读打开对象（历史上不可变，永远以只读方式使用）
    pub fn open(&self, hash: &str) -> Result<File> {
        let p = self.path_for(hash)?;
        File::open(&p).map_err(|_| AppError::not_found("内容对象缺失（可能被外部删除）"))
    }

    /// 以 UTF-8 读取对象（仅用于 Markdown/文本正文解析）；限制最大读取量。
    pub fn read_to_string(&self, hash: &str) -> Result<String> {
        const MAX_TEXT: u64 = 32 * 1024 * 1024;
        let size = self
            .size_of(hash)
            .ok_or_else(|| AppError::not_found("内容对象缺失"))?;
        if size > MAX_TEXT {
            return Err(AppError::too_large("文本超出可解析大小上限"));
        }
        let mut f = self.open(hash)?;
        let mut s = String::new();
        Read::read_to_string(&mut f, &mut s)?;
        Ok(s)
    }

    /// 校验对象完整性（大小 + 哈希）。用于启动自检与显式检查。
    pub fn verify(&self, hash: &str) -> Result<bool> {
        let p = self.path_for(hash)?;
        if !p.is_file() {
            return Ok(false);
        }
        let mut hasher = blake3::Hasher::new();
        let mut f = BufReader::new(File::open(&p)?);
        let mut buf = vec![0u8; CHUNK];
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        Ok(hasher.finalize().to_hex().as_str() == hash)
    }

    /// 计算文件哈希而不发布（用于检测外部变化）。
    pub fn hash_file(path: &Path) -> Result<(String, u64)> {
        let mut hasher = blake3::Hasher::new();
        let mut f = BufReader::new(File::open(path).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => AppError::not_found("文件不存在"),
            _ => e.into(),
        })?);
        let mut buf = vec![0u8; CHUNK];
        let mut total = 0u64;
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            total += n as u64;
        }
        Ok((hasher.finalize().to_hex().to_string(), total))
    }

    fn copy_hashing(&self, src: &Path, dst: &Path) -> Result<(String, u64)> {
        let mut hasher = blake3::Hasher::new();
        let mut input = BufReader::with_capacity(CHUNK, File::open(src)?);
        let mut out = File::create(dst)?;
        let mut buf = vec![0u8; CHUNK];
        let mut total = 0u64;
        loop {
            let n = input.read(&mut buf)?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n])?;
            hasher.update(&buf[..n]);
            total += n as u64;
        }
        out.flush()?;
        out.sync_all()?;
        Ok((hasher.finalize().to_hex().to_string(), total))
    }

    /// 清理遗留的 .part 暂存文件（仅 tmp 目录，不触碰 objects）。
    pub fn cleanup_tmp(&self) -> Result<usize> {
        let mut n = 0;
        if let Ok(rd) = std::fs::read_dir(&self.tmp_dir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_file() && std::fs::remove_file(&p).is_ok() {
                    n += 1;
                }
            }
        }
        Ok(n)
    }

    /// 列出所有对象哈希（用于完整性检查）
    pub fn list_all(&self) -> Result<Vec<String>> {
        let mut out = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&self.objects_dir) {
            for shard in rd.flatten() {
                if !shard.path().is_dir() {
                    continue;
                }
                if let Ok(rd2) = std::fs::read_dir(shard.path()) {
                    for f in rd2.flatten() {
                        if let Some(name) = f.file_name().to_str() {
                            if name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit()) {
                                out.push(name.to_string());
                            }
                        }
                    }
                }
            }
        }
        out.sort();
        Ok(out)
    }
}

pub fn mtime_ms(m: &std::fs::Metadata) -> i64 {
    m.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn sync_file(p: &Path) -> Result<()> {
    // Windows 上 File::open 需要写权限才能 sync；用读写打开，失败则跳过（非致命）
    if let Ok(f) = std::fs::OpenOptions::new().read(true).write(true).open(p) {
        let _ = f.sync_all();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, ObjectStore) {
        let td = tempfile::tempdir().unwrap();
        let s = ObjectStore::new(td.path()).unwrap();
        (td, s)
    }

    #[test]
    fn publish_is_content_addressed_and_immutable() {
        let (td, s) = store();
        let src = td.path().join("a.bin");
        std::fs::write(&src, b"hello").unwrap();
        let r1 = s.publish_from_file(&src).unwrap();
        assert!(!r1.deduped);
        assert_eq!(r1.size, 5);
        assert!(s.exists(&r1.hash));

        // 相同内容 ⇒ 去重
        let src2 = td.path().join("b.bin");
        std::fs::write(&src2, b"hello").unwrap();
        let r2 = s.publish_from_file(&src2).unwrap();
        assert_eq!(r1.hash, r2.hash);
        assert!(r2.deduped);

        // 对象不可被后续内容覆盖
        let objp = s.path_for(&r1.hash).unwrap();
        let original = std::fs::read(&objp).unwrap();
        std::fs::write(&src, b"changed").unwrap();
        let r3 = s.publish_from_file(&src).unwrap();
        assert_ne!(r3.hash, r1.hash);
        assert_eq!(std::fs::read(&objp).unwrap(), original);
        assert!(s.verify(&r1.hash).unwrap());
    }

    #[test]
    fn empty_file_snapshot_works() {
        let (td, s) = store();
        let src = td.path().join("empty.txt");
        std::fs::write(&src, b"").unwrap();
        let r = s.publish_from_file(&src).unwrap();
        assert_eq!(r.size, 0);
        assert!(s.exists(&r.hash));
    }

    #[test]
    fn non_file_rejected() {
        let (td, s) = store();
        let d = td.path().join("dir");
        std::fs::create_dir(&d).unwrap();
        assert!(s.publish_from_file(&d).is_err());
        assert!(s.publish_from_file(&td.path().join("nope")).is_err());
    }

    #[test]
    fn cleanup_tmp_does_not_touch_objects() {
        let (td, s) = store();
        let src = td.path().join("a.bin");
        std::fs::write(&src, b"x").unwrap();
        let r = s.publish_from_file(&src).unwrap();
        std::fs::write(s.tmp_dir().join("junk.part"), b"junk").unwrap();
        assert_eq!(s.cleanup_tmp().unwrap(), 1);
        assert!(s.exists(&r.hash));
    }

    #[test]
    fn list_all_finds_sharded_objects() {
        let (td, s) = store();
        for i in 0..3 {
            let p = td.path().join(format!("f{i}"));
            std::fs::write(&p, format!("data{i}")).unwrap();
            s.publish_from_file(&p).unwrap();
        }
        assert_eq!(s.list_all().unwrap().len(), 3);
    }

    #[test]
    fn bad_hash_rejected() {
        let (_td, s) = store();
        assert!(s.path_for("../../etc/passwd").is_err());
        assert!(s.path_for("zz").is_err());
        assert!(s.open("notahash").is_err());
    }
}
