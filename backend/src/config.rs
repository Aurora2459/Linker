//! 全局应用配置：最近项目、日志目录、单实例锁。
//!
//! 全部落在**项目目录内**（`.toolchain/appdata` 或可移植的 `data/`），
//! 不写系统盘、不写注册表。用户要求文件尽量留在项目目录中。

use crate::error::{AppError, Result};
use crate::model::RecentProject;
use std::path::PathBuf;

/// 应用数据根：优先 `LINKER_APPDATA`，否则可执行文件旁的 `data/`。
pub fn appdata_dir() -> PathBuf {
    if let Ok(p) = std::env::var("LINKER_APPDATA") {
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    // 便携模式：exe 所在目录的 data/
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            return dir.join("data");
        }
    }
    PathBuf::from("data")
}

pub fn logs_dir() -> PathBuf {
    let p = appdata_dir().join("logs");
    let _ = std::fs::create_dir_all(&p);
    p
}

fn recent_file() -> PathBuf {
    let d = appdata_dir();
    let _ = std::fs::create_dir_all(&d);
    d.join("recent.json")
}

/// 读取最近项目列表（读取失败时返回空列表，不阻断启动）。
pub fn recent_projects() -> Vec<RecentProject> {
    let p = recent_file();
    let Ok(raw) = std::fs::read_to_string(&p) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<RecentProject>>(&raw).unwrap_or_default()
}

/// 记录一个项目（按路径去重，最多保留 20 条）。
pub fn remember_project(path: &str, name: &str) -> Result<()> {
    let mut list = recent_projects();
    list.retain(|r| r.path != path);
    list.insert(
        0,
        RecentProject {
            path: path.to_string(),
            name: name.to_string(),
            opened_at: now_ms(),
        },
    );
    list.truncate(20);
    let p = recent_file();
    let data = serde_json::to_vec_pretty(&list)?;
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, &data)?;
    std::fs::rename(&tmp, &p)
        .map_err(|e| AppError::internal(format!("写入最近项目失败: {e}")))?;
    Ok(())
}

fn now_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 单实例锁：对锁文件加排他锁。第二个实例会失败并提示已有实例在运行。
pub struct InstanceLock {
    _file: std::fs::File,
    path: PathBuf,
}

impl InstanceLock {
    pub fn acquire() -> Result<Self> {
        use fs2::FileExt;
        let dir = appdata_dir();
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("linker.lock");
        let file = std::fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&path)?;
        file.try_lock_exclusive().map_err(|_| {
            AppError::conflict("Linker 已在运行。请查看已打开的控制窗口。")
        })?;
        // 写入 pid 便于诊断（非权威）
        use std::io::Write;
        let mut f = &file;
        let _ = f.set_len(0);
        let _ = write!(f, "{}", std::process::id());
        Ok(Self { _file: file, path })
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }
}

impl Drop for InstanceLock {
    fn drop(&mut self) {
        let _ = fs2::FileExt::unlock(&self._file);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `LINKER_APPDATA` 是进程级全局量；这两个测试各自 set/remove 它，
    /// 并行跑会互相破坏（一个测试的清空会让另一个落到可执行文件旁的 data/，
    /// 于是「第二个实例必须被拒绝」不再成立）。用互斥锁串行化。
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn env_guard() -> std::sync::MutexGuard<'static, ()> {
        ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn recent_projects_roundtrip() {
        let _g = env_guard();
        let td = tempfile::tempdir().unwrap();
        std::env::set_var("LINKER_APPDATA", td.path());
        remember_project("D:/A", "A").unwrap();
        remember_project("D:/B", "B").unwrap();
        remember_project("D:/A", "A2").unwrap(); // 去重并前移
        let list = recent_projects();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].path, "D:/A");
        assert_eq!(list[0].name, "A2");
        std::env::remove_var("LINKER_APPDATA");
    }

    #[test]
    fn single_instance_lock_is_exclusive() {
        let _g = env_guard();
        let td = tempfile::tempdir().unwrap();
        std::env::set_var("LINKER_APPDATA", td.path());
        let a = InstanceLock::acquire();
        assert!(a.is_ok());
        let b = InstanceLock::acquire();
        assert!(b.is_err(), "second instance must be refused");
        drop(a);
        let c = InstanceLock::acquire();
        assert!(c.is_ok(), "lock released after drop");
        std::env::remove_var("LINKER_APPDATA");
    }
}
