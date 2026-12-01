//! 安全路径解析。
//!
//! 规则（BEHAVIOR §7）：
//! - 所有文件访问都从「项目根 + 相对路径」解析，绝不接受任意绝对路径。
//! - 拒绝 `..` 穿越、盘符、UNC、根路径、以及解析后逃出项目根的任何目标。
//! - 拒绝进入管理目录 `.linker/`。
//! - 对已存在的目标，检查父链上是否有符号链接/重解析点逃逸（canonicalize 后仍须在根内）。

use crate::error::{AppError, Result};
use std::path::{Component, Path, PathBuf};

pub const MANAGED_DIR: &str = ".linker";

/// Windows 保留设备名（不区分大小写，含扩展名前的部分）
const RESERVED: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// 授权后的项目根目录。
#[derive(Debug, Clone)]
pub struct ProjectRoot {
    canonical: PathBuf,
}

impl ProjectRoot {
    /// 打开并规范化项目根。必须是已存在的目录。
    pub fn open(path: &Path) -> Result<Self> {
        let meta = std::fs::metadata(path)
            .map_err(|_| AppError::not_found("项目目录不存在或不可访问"))?;
        if !meta.is_dir() {
            return Err(AppError::bad("所选路径不是目录"));
        }
        let canonical = dunce_canonicalize(path)?;
        if canonical.parent().is_none() {
            return Err(AppError::bad("不能把磁盘根目录作为项目"));
        }
        Ok(Self { canonical })
    }

    pub fn as_path(&self) -> &Path {
        &self.canonical
    }

    /// 校验并规范相对路径形式：正斜杠、无 `..`、非空、不以 `.linker` 开头。
    pub fn normalize_rel(rel: &str) -> Result<String> {
        let trimmed = rel.trim();
        if trimmed.is_empty() {
            return Ok(String::new());
        }
        if trimmed.contains('\0') {
            return Err(AppError::bad("路径包含非法字符"));
        }
        // 拒绝绝对路径与盘符
        if trimmed.starts_with('/') || trimmed.starts_with('\\') || trimmed.contains(':') {
            return Err(AppError::bad("只接受项目内相对路径"));
        }
        let p = Path::new(trimmed);
        let mut parts: Vec<String> = Vec::new();
        for comp in p.components() {
            match comp {
                Component::Normal(s) => {
                    let s = s
                        .to_str()
                        .ok_or_else(|| AppError::bad("路径不是有效的 UTF-8"))?;
                    if s == ".." {
                        return Err(AppError::bad("路径不能包含上级目录引用"));
                    }
                    if s == "." {
                        continue;
                    }
                    validate_segment(s)?;
                    parts.push(s.to_string());
                }
                Component::CurDir => continue,
                _ => return Err(AppError::bad("只接受项目内相对路径")),
            }
        }
        if parts.is_empty() {
            return Ok(String::new());
        }
        if parts[0].eq_ignore_ascii_case(MANAGED_DIR) {
            return Err(AppError::Unauthorized(
                "管理目录不作为普通文件访问".into(),
            ));
        }
        Ok(parts.join("/"))
    }

    /// 把项目内相对路径解析为绝对路径，并做越界与符号链接检查。
    ///
    /// `must_exist=false` 用于将要创建的目标（写文件/建目录），此时检查最近的已存在祖先。
    pub fn resolve(&self, rel: &str, must_exist: bool) -> Result<PathBuf> {
        let rel = Self::normalize_rel(rel)?;
        let mut out = self.canonical.clone();
        if !rel.is_empty() {
            for seg in rel.split('/') {
                out.push(seg);
            }
        }

        // 词法上已经在根内（normalize_rel 已排除 .. 与绝对路径），这里再确认一次
        if !out.starts_with(&self.canonical) {
            return Err(AppError::Unauthorized("路径越出项目范围".into()));
        }

        match std::fs::symlink_metadata(&out) {
            Ok(m) => {
                if m.file_type().is_symlink() {
                    // 明确的符号链接目标：仅当解析后仍在根内才允许
                    let real = dunce_canonicalize(&out)
                        .map_err(|_| AppError::Unauthorized("无法解析该链接目标".into()))?;
                    if !real.starts_with(&self.canonical) {
                        return Err(AppError::Unauthorized("链接目标在项目范围之外".into()));
                    }
                    return Ok(real);
                }
                if must_exist {
                    Ok(out)
                } else {
                    Ok(out)
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if must_exist {
                    return Err(AppError::NotFound("目标不存在".into()));
                }
                self.check_existing_ancestor(&out)?;
                Ok(out)
            }
            Err(e) => Err(e.into()),
        }
    }

    /// 目标不存在时，确认最近的已存在祖先解析后仍在项目根内（防重解析点逃逸）。
    fn check_existing_ancestor(&self, target: &Path) -> Result<()> {
        let mut cur = target.parent();
        while let Some(p) = cur {
            if p == self.canonical {
                return Ok(());
            }
            if p.exists() {
                let real = dunce_canonicalize(p)
                    .map_err(|_| AppError::Unauthorized("无法解析目录路径".into()))?;
                if !real.starts_with(&self.canonical) {
                    return Err(AppError::Unauthorized("目录链接目标在项目范围之外".into()));
                }
                return Ok(());
            }
            if !p.starts_with(&self.canonical) {
                return Err(AppError::Unauthorized("路径越出项目范围".into()));
            }
            cur = p.parent();
        }
        Err(AppError::Unauthorized("路径越出项目范围".into()))
    }

    /// 判断相对路径是否位于管理目录内。
    pub fn is_managed(rel: &str) -> bool {
        let first = rel.split('/').next().unwrap_or("");
        first.eq_ignore_ascii_case(MANAGED_DIR)
    }

    /// 把绝对路径转换为项目内相对路径（正斜杠）。
    pub fn to_rel(&self, abs: &Path) -> Result<String> {
        let rel = abs
            .strip_prefix(&self.canonical)
            .map_err(|_| AppError::Unauthorized("路径不在项目内".into()))?;
        let mut parts: Vec<String> = Vec::new();
        for c in rel.components() {
            if let Component::Normal(s) = c {
                parts.push(s.to_string_lossy().to_string());
            }
        }
        Ok(parts.join("/"))
    }
}

fn validate_segment(seg: &str) -> Result<()> {
    if seg.is_empty() || seg == "." || seg == ".." {
        return Err(AppError::bad("路径段不合法"));
    }
    // 平台非法字符（占比很小，但拒绝以免写出意外位置）
    for ch in ['<', '>', '"', '|', '?', '*', '\u{0}'] {
        if seg.contains(ch) {
            return Err(AppError::bad(format!("路径段含非法字符: {ch}")));
        }
    }
    if seg.ends_with(' ') || seg.ends_with('.') {
        return Err(AppError::bad("文件名不能以空格或点结尾"));
    }
    let stem = seg.split('.').next().unwrap_or(seg).to_ascii_lowercase();
    if RESERVED.contains(&stem.as_str()) {
        return Err(AppError::bad(format!("系统保留名称: {seg}")));
    }
    Ok(())
}

/// 跨平台规范化（Windows 上去除 `\\?\` 前缀以便比较与展示）。
fn dunce_canonicalize(p: &Path) -> Result<PathBuf> {
    let c = std::fs::canonicalize(p)
        .map_err(|_| AppError::not_found("无法解析路径"))?;
    #[cfg(windows)]
    {
        let s = c.to_string_lossy();
        if let Some(stripped) = s.strip_prefix(r"\\?\") {
            // UNC 形式 \\?\UNC\server\share 需保留 server 部分
            if let Some(unc) = stripped.strip_prefix(r"UNC\") {
                return Ok(PathBuf::from(format!(r"\\{unc}")));
            }
            return Ok(PathBuf::from(stripped));
        }
    }
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root() -> (tempfile::TempDir, ProjectRoot) {
        let td = tempfile::tempdir().unwrap();
        let root = ProjectRoot::open(td.path()).unwrap();
        (td, root)
    }

    #[test]
    fn normalize_rejects_traversal_and_absolute() {
        assert!(ProjectRoot::normalize_rel("../etc/passwd").is_err());
        assert!(ProjectRoot::normalize_rel("a/../../b").is_err());
        assert!(ProjectRoot::normalize_rel("/abs/path").is_err());
        assert!(ProjectRoot::normalize_rel("C:/win").is_err());
        assert!(ProjectRoot::normalize_rel("..\\up").is_err());
        assert!(ProjectRoot::normalize_rel("a\0b").is_err());
    }

    #[test]
    fn normalize_accepts_unicode_and_spaces() {
        assert_eq!(
            ProjectRoot::normalize_rel("视觉设定/Q版 设定.png").unwrap(),
            "视觉设定/Q版 设定.png"
        );
        assert_eq!(ProjectRoot::normalize_rel("./a//b").unwrap(), "a/b");
        assert_eq!(ProjectRoot::normalize_rel("").unwrap(), "");
    }

    #[test]
    fn managed_dir_is_never_accessible() {
        assert!(ProjectRoot::normalize_rel(".linker/metadata.sqlite").is_err());
        assert!(ProjectRoot::normalize_rel(".LINKER/x").is_err());
        assert!(ProjectRoot::is_managed(".linker/x"));
        assert!(!ProjectRoot::is_managed("a/.linker"));
    }

    #[test]
    fn reserved_names_rejected() {
        assert!(ProjectRoot::normalize_rel("con.txt").is_err());
        assert!(ProjectRoot::normalize_rel("a/NUL").is_err());
        assert!(ProjectRoot::normalize_rel("console.txt").is_ok());
    }

    #[test]
    fn resolve_stays_inside_root() {
        let (_td, root) = temp_root();
        std::fs::write(root.as_path().join("a.txt"), b"x").unwrap();
        let p = root.resolve("a.txt", true).unwrap();
        assert!(p.starts_with(root.as_path()));
        assert!(root.resolve("missing.txt", true).is_err());
        assert!(root.resolve("newdir/new.txt", false).is_ok());
    }

    #[test]
    fn to_rel_roundtrip() {
        let (_td, root) = temp_root();
        std::fs::create_dir_all(root.as_path().join("视觉设定")).unwrap();
        let f = root.as_path().join("视觉设定").join("图.png");
        std::fs::write(&f, b"x").unwrap();
        assert_eq!(root.to_rel(&f).unwrap(), "视觉设定/图.png");
    }

    #[cfg(unix)]
    #[test]
    fn symlink_escape_rejected() {
        let (_td, root) = temp_root();
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), root.as_path().join("esc")).unwrap();
        assert!(root.resolve("esc/secret.txt", false).is_err());
    }
}
