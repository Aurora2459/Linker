//! 受控文件与媒体流服务。
//!
//! 规则（BEHAVIOR §7）：所有读取经项目授权与路径解析；支持 Range 但必须同样授权；
//! 绝不以 `text/html` 内联返回用户内容；大文件流式传输，不整体读入内存。

use crate::error::{AppError, Result};
use axum::{
    body::Body,
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// 允许内联展示的类型白名单；其余一律 attachment。避免 HTML/SVG 脚本执行。
pub fn inline_safe(media_type: &str) -> bool {
    let mt = media_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    matches!(
        mt.as_str(),
        "image/png"
            | "image/jpeg"
            | "image/gif"
            | "image/webp"
            | "image/bmp"
            | "image/avif"
            | "video/mp4"
            | "video/webm"
            | "video/ogg"
            | "audio/mpeg"
            | "audio/mp4"
            | "audio/ogg"
            | "audio/wav"
            | "audio/webm"
            | "audio/flac"
            | "text/plain"
            | "text/markdown"
    )
}

/// 用于 <img>/<video> 的响应：强制 nosniff + 严格 CSP，禁止被当作文档执行。
pub fn media_headers(media_type: &str, etag: &str, size: u64, allow_range: bool) -> axum::http::HeaderMap {
    let mut h = axum::http::HeaderMap::new();
    let safe = inline_safe(media_type);
    let ct = if safe { media_type } else { "application/octet-stream" };
    if let Ok(v) = HeaderValue::from_str(ct) {
        h.insert(header::CONTENT_TYPE, v);
    }
    if let Ok(v) = HeaderValue::from_str(&format!("\"{etag}\"")) {
        h.insert(header::ETAG, v);
    }
    if let Ok(v) = HeaderValue::from_str(if allow_range { "bytes" } else { "none" }) {
        h.insert(header::ACCEPT_RANGES, v);
    }
    if let Ok(v) = HeaderValue::from_str("private, max-age=0, must-revalidate") {
        h.insert(header::CACHE_CONTROL, v);
    }
    if let Ok(v) = HeaderValue::from_str("nosniff") {
        h.insert(header::X_CONTENT_TYPE_OPTIONS, v);
    }
    if let Ok(v) = HeaderValue::from_str("default-src 'none'; sandbox; frame-ancestors 'none'") {
        h.insert(header::CONTENT_SECURITY_POLICY, v);
    }
    if !safe {
        if let Ok(v) = HeaderValue::from_str("attachment") {
            h.insert(header::CONTENT_DISPOSITION, v);
        }
    }
    let _ = size;
    h
}

/// 解析 `Range: bytes=start-end`（只支持单段，符合 HTML5 媒体播放需要）。
pub enum RangeSpec {
    None,
    /// 闭区间 [start, end]
    Range(u64, u64),
    /// 无法满足
    Unsatisfiable,
}

pub fn parse_range(header_value: Option<&str>, file_size: u64) -> RangeSpec {
    let raw = match header_value {
        Some(v) => v.trim(),
        None => return RangeSpec::None,
    };
    let rest = match raw.strip_prefix("bytes=") {
        Some(r) => r.trim(),
        None => return RangeSpec::None,
    };
    // 多段 Range 退化为整文件（浏览器 <video> 只需要单段）
    if rest.contains(',') {
        return RangeSpec::None;
    }
    let (a, b) = match rest.split_once('-') {
        Some(x) => x,
        None => return RangeSpec::Unsatisfiable,
    };
    let (a, b) = (a.trim(), b.trim());
    if a.is_empty() {
        // 后缀形式：bytes=-N（最后 N 字节）
        match b.parse::<u64>() {
            Ok(n) if n > 0 => {
                if file_size == 0 {
                    return RangeSpec::Unsatisfiable;
                }
                let start = file_size.saturating_sub(n);
                return RangeSpec::Range(start, file_size - 1);
            }
            _ => return RangeSpec::Unsatisfiable,
        }
    }
    let start = match a.parse::<u64>() {
        Ok(v) => v,
        Err(_) => return RangeSpec::Unsatisfiable,
    };
    if start >= file_size {
        return RangeSpec::Unsatisfiable;
    }
    let end = if b.is_empty() {
        file_size - 1
    } else {
        match b.parse::<u64>() {
            Ok(v) => v.min(file_size - 1),
            Err(_) => return RangeSpec::Unsatisfiable,
        }
    };
    if end < start {
        return RangeSpec::Unsatisfiable;
    }
    RangeSpec::Range(start, end)
}

/// 从文件路径流式产出响应，支持 Range。
pub fn serve_file(
    path: &Path,
    media_type: &str,
    etag: &str,
    range_header: Option<&str>,
    download_name: Option<&str>,
) -> Result<Response> {
    let md = std::fs::metadata(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => AppError::not_found("文件不存在"),
        _ => AppError::from(e),
    })?;
    if !md.is_file() {
        return Err(AppError::bad("只能读取普通文件"));
    }
    let size = md.len();
    let mut f = std::fs::File::open(path)?;

    let mut headers = media_headers(media_type, etag, size, true);
    if let Some(name) = download_name {
        let enc = content_disposition_attachment(name);
        if let Ok(v) = HeaderValue::from_str(&enc) {
            headers.insert(header::CONTENT_DISPOSITION, v);
        }
    }

    match parse_range(range_header, size) {
        RangeSpec::Unsatisfiable => {
            let mut h = headers.clone();
            if let Ok(v) = HeaderValue::from_str(&format!("bytes */{size}")) {
                h.insert(header::CONTENT_RANGE, v);
            }
            Ok((StatusCode::RANGE_NOT_SATISFIABLE, h).into_response())
        }
        RangeSpec::None => {
            if let Ok(v) = HeaderValue::from_str(&size.to_string()) {
                headers.insert(header::CONTENT_LENGTH, v);
            }
            let body = body_from_file(f, size);
            Ok((StatusCode::OK, headers, body).into_response())
        }
        RangeSpec::Range(start, end) => {
            let len = end - start + 1;
            if let Ok(v) = HeaderValue::from_str(&format!("bytes {start}-{end}/{size}")) {
                headers.insert(header::CONTENT_RANGE, v);
            }
            if let Ok(v) = HeaderValue::from_str(&len.to_string()) {
                headers.insert(header::CONTENT_LENGTH, v);
            }
            f.seek(SeekFrom::Start(start))?;
            let body = body_from_file(f, len);
            Ok((StatusCode::PARTIAL_CONTENT, headers, body).into_response())
        }
    }
}

/// 用有界异步流构造响应体，避免把大文件读入内存。
///
/// `std::fs::File` 已同步定位到起始偏移后交给 tokio，再用 `take(len)` 限界读取，
/// 由 `ReaderStream` 以 256 KiB 块流式产出。
fn body_from_file(f: std::fs::File, len: u64) -> Body {
    use tokio_util::io::ReaderStream;
    let af = tokio::fs::File::from_std(f);
    let limited = tokio::io::AsyncReadExt::take(af, len);
    Body::from_stream(ReaderStream::with_capacity(limited, 256 * 1024))
}

/// RFC 5987/6266 兼容的下载头（支持中文文件名）
pub fn content_disposition_attachment(name: &str) -> String {
    let ascii: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || " ._-()[]".contains(c) { c } else { '_' })
        .collect();
    let encoded = percent_encode(name);
    format!("attachment; filename=\"{ascii}\"; filename*=UTF-8''{encoded}")
}

fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(*b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// 安全写入：同目录临时文件 + 校验 + 原子替换（用于 Markdown/纯文本编辑保存）。
///
/// 不使用 `fs::write` 直接覆盖，避免中断后留下半截文件。
pub fn write_file_atomic(target: &Path, data: &[u8]) -> Result<()> {
    let parent = target.parent().ok_or_else(|| AppError::internal("无父目录"))?;
    std::fs::create_dir_all(parent)?;
    let tmp: PathBuf = parent.join(format!(".linker-edit-{}.tmp", uuid::Uuid::new_v4()));
    let res = (|| -> Result<()> {
        use std::io::Write;
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.flush()?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if let Ok(md) = std::fs::metadata(target) {
        let _ = std::fs::set_permissions(&tmp, md.permissions());
    }
    // Windows: rename 不可覆盖，需先删除目标
    if target.exists() {
        if let Err(e) = std::fs::remove_file(target) {
            let _ = std::fs::remove_file(&tmp);
            return Err(AppError::internal(format!(
                "无法写入目标文件（可能被其他程序占用）: {e}"
            )));
        }
    }
    std::fs::rename(&tmp, target).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        AppError::internal(format!("保存文件失败: {e}"))
    })?;
    Ok(())
}

/// 读取文件并计算哈希（用于编辑前快照）
pub fn read_with_hash(path: &Path, max: u64) -> Result<(String, String)> {
    let md = std::fs::metadata(path)?;
    if md.len() > max {
        return Err(AppError::too_large("文件过大，无法在编辑器中打开"));
    }
    let mut f = std::fs::File::open(path)?;
    let mut buf = Vec::with_capacity(md.len() as usize);
    f.read_to_end(&mut buf)?;
    let hash = blake3::hash(&buf).to_hex().to_string();
    let content = String::from_utf8(buf)
        .map_err(|_| AppError::bad("该文件不是有效的 UTF-8 文本，无法编辑"))?;
    Ok((content, hash))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_parsing() {
        assert!(matches!(parse_range(None, 100), RangeSpec::None));
        match parse_range(Some("bytes=0-49"), 100) {
            RangeSpec::Range(a, b) => {
                assert_eq!((a, b), (0, 49));
            }
            _ => panic!("expected range"),
        }
        match parse_range(Some("bytes=50-"), 100) {
            RangeSpec::Range(a, b) => assert_eq!((a, b), (50, 99)),
            _ => panic!(),
        }
        match parse_range(Some("bytes=-10"), 100) {
            RangeSpec::Range(a, b) => assert_eq!((a, b), (90, 99)),
            _ => panic!(),
        }
        assert!(matches!(
            parse_range(Some("bytes=100-"), 100),
            RangeSpec::Unsatisfiable
        ));
        assert!(matches!(
            parse_range(Some("bytes=abc"), 100),
            RangeSpec::Unsatisfiable
        ));
        // 结束越界被裁剪
        match parse_range(Some("bytes=90-999"), 100) {
            RangeSpec::Range(a, b) => assert_eq!((a, b), (90, 99)),
            _ => panic!(),
        }
        // 多段退化为整文件
        assert!(matches!(
            parse_range(Some("bytes=0-1,5-6"), 100),
            RangeSpec::None
        ));
    }

    #[test]
    fn html_is_never_inline() {
        assert!(!inline_safe("text/html"));
        assert!(!inline_safe("image/svg+xml"));
        assert!(!inline_safe("application/xhtml+xml"));
        assert!(!inline_safe("application/javascript"));
        assert!(inline_safe("image/png"));
        assert!(inline_safe("video/mp4"));
        assert!(inline_safe("text/markdown"));
        // 参数被忽略
        assert!(inline_safe("text/plain; charset=utf-8"));
    }

    #[test]
    fn atomic_write_preserves_content() {
        let td = tempfile::tempdir().unwrap();
        let f = td.path().join("a.md");
        std::fs::write(&f, b"old").unwrap();
        write_file_atomic(&f, "新的内容 test".as_bytes()).unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "新的内容 test");
        // 不留临时文件
        let leftovers: Vec<_> = std::fs::read_dir(td.path())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp"))
            .collect();
        assert!(leftovers.is_empty());
    }

    #[test]
    fn read_with_hash_detects_non_utf8() {
        let td = tempfile::tempdir().unwrap();
        let f = td.path().join("bin.dat");
        std::fs::write(&f, [0xff, 0xfe, 0x00]).unwrap();
        assert!(read_with_hash(&f, 1024).is_err());
    }

    #[test]
    fn content_disposition_handles_unicode() {
        let s = content_disposition_attachment("设定.png");
        assert!(s.starts_with("attachment;"));
        assert!(s.contains("filename*=UTF-8''"));
    }
}
