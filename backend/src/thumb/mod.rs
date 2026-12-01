//! 磁盘缩略图缓存（`.linker/cache/thumbs/`）。
//!
//! 设计约束：
//! - **可重建**：`cache/` 整体删除不损失任何唯一数据（DATA_FORMAT §6），首次浏览变慢而已。
//! - **崩溃安全**：先写 `<目标>.<uuid>.tmp`，`fsync` 后同目录原子 rename；服务端永远不会读到
//!   半写的 JPEG。
//! - **有界**：先只读图片头拿到 (w,h)，超过像素上限直接拒绝，绝不把超大图整张解码进内存。
//! - **失败≠资产不可用**：无法解码或超出限制一律返回 [`AppError::Unsupported`]，调用方把它当作
//!   “没有预览”，而不是请求失败（BEHAVIOR §5：预览失败 ≠ 资产不可用）。
//!
//! 缓存文件名见 DATA_FORMAT §6：`<assetId>-<contentHash16>-<size>.jpg`。
//! 内容哈希参与键，所以文件内容一变就自然重新生成。

use crate::error::{AppError, Result};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{ExtendedColorType, ImageReader, RgbImage};
use std::io::Write;
use std::path::{Path, PathBuf};

/// 缓存目录容量上限：512 MiB。超过即按修改时间修剪（LRU 近似）。
const CACHE_CAP_BYTES: u64 = 512 * 1024 * 1024;

/// 修剪后的目标水位：上限的 60%，留出足够空间避免每次写入都修剪。
const PRUNE_TARGET_BYTES: u64 = CACHE_CAP_BYTES / 100 * 60;

/// 解码前的像素量上限（100 MP）。超过则不生成预览。
const MAX_PIXELS: u64 = 100_000_000;

/// JPEG 输出质量。
const JPEG_QUALITY: u8 = 80;

/// 修剪时允许回收的 `.tmp` 残留最小年龄（秒）。更年轻的临时文件可能属于正在渲染的并发请求。
const STALE_TMP_SECS: u64 = 300;

/// 缓存文件名中保留的内容哈希位数（十六进制字符）。
const HASH_PREFIX_LEN: usize = 16;

/// 缩略图边长档位。由 WebUI 的 `size` 查询参数选择。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThumbSize {
    /// 最长边 128 像素（网格小图）
    S128,
    /// 最长边 256 像素（默认）
    S256,
    /// 最长边 512 像素（详情/放大）
    S512,
}

impl ThumbSize {
    /// 从整数查询参数解析（128/256/512）；其它任何输入（含缺失、非数字）一律回落到 [`ThumbSize::S256`]。
    ///
    /// 缩略图只是展示优化，参数不合法不值得报错。
    pub fn parse(s: Option<&str>) -> Self {
        match s.map(str::trim) {
            Some("128") => Self::S128,
            Some("512") => Self::S512,
            _ => Self::S256,
        }
    }

    /// 该档位对应的最长边像素数。
    pub fn pixels(self) -> u32 {
        match self {
            Self::S128 => 128,
            Self::S256 => 256,
            Self::S512 => 512,
        }
    }

    /// 文件名中使用的档位标记（与 [`Self::pixels`] 一致）。
    fn tag(self) -> &'static str {
        match self {
            Self::S128 => "128",
            Self::S256 => "256",
            Self::S512 => "512",
        }
    }
}

/// 管理 `.linker/cache/thumbs/` 的缩略图缓存。
///
/// 无内部可变状态，可自由 clone 引用（`&self` 方法足够），多线程并发调用是安全的：
/// 同一目标并发渲染只会产生多个临时文件，最后一次 rename 胜出，读者始终看到完整文件。
pub struct ThumbCache {
    dir: PathBuf,
}

impl ThumbCache {
    /// 在 `linker_dir`（项目的 `.linker` 目录）下创建 `cache/thumbs/`。
    pub fn new(linker_dir: &Path) -> Result<Self> {
        let dir = linker_dir.join("cache").join("thumbs");
        std::fs::create_dir_all(&dir)?;
        Ok(Self { dir })
    }

    /// 缓存目录路径（诊断/测试用）。
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// 计算某个资产+内容哈希+尺寸档位的缓存路径（DATA_FORMAT §6 命名）。
    ///
    /// 传入的片段会做安全性过滤：只有 ASCII 字母数字、`-`、`_` 被保留，其余字符替换为 `_`，
    /// 因此任何输入都不会把路径带出缓存目录。
    pub fn path_for(&self, asset_id: &str, content_hash: &str, size: ThumbSize) -> PathBuf {
        self.dir.join(format!(
            "{}-{}-{}.jpg",
            sanitize_component(asset_id),
            hash_prefix(content_hash),
            size.tag()
        ))
    }

    /// 返回已存在的缓存缩略图；不存在则从 `source` 生成。
    ///
    /// `source` 必须是**已校验、已授权**的真实文件绝对路径（本函数不做授权判断）。
    ///
    /// 无法解码、尺寸为 0 或像素量超出上限时返回 [`AppError::Unsupported`]——
    /// 调用方应把它当作“无预览”，不要向用户报告为资产损坏。
    ///
    /// 命中已有非空缓存文件时完全不读取源文件、不重新解码（零成本路径）。
    pub fn get_or_create(
        &self,
        asset_id: &str,
        content_hash: &str,
        source: &Path,
        size: ThumbSize,
    ) -> Result<PathBuf> {
        let target = self.path_for(asset_id, content_hash, size);
        if is_usable_cache_file(&target) {
            return Ok(target);
        }

        self.render(&target, source, size)?;

        // 缓存上限维护：尽力而为，任何失败都不影响本次请求
        if let Ok(total) = self.size_on_disk() {
            if total > CACHE_CAP_BYTES {
                let _ = self.prune(total);
            }
        }
        Ok(target)
    }

    /// 清空整个缩略图缓存，返回实际删除的文件数。缓存可随时丢弃，此后按需重建。
    pub fn clear(&self) -> Result<usize> {
        let mut removed = 0usize;
        let entries = match std::fs::read_dir(&self.dir) {
            Ok(rd) => rd,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(e.into()),
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() && std::fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
        Ok(removed)
    }

    /// 当前缓存占用字节数（用于设置页/诊断展示）。
    pub fn size_on_disk(&self) -> Result<u64> {
        let mut total = 0u64;
        for entry in std::fs::read_dir(&self.dir)?.flatten() {
            if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    total = total.saturating_add(meta.len());
                }
            }
        }
        Ok(total)
    }

    /// 渲染并原子发布一张缩略图到 `target`。
    fn render(&self, target: &Path, source: &Path, size: ThumbSize) -> Result<()> {
        // 1) 只读图片头，拿尺寸并做上限校验——此时尚未解码任何像素
        let (w, h) = probe_dimensions(source)?;

        // 2) 通过上限后才真正解码
        let img = decode(source)?;

        // 3) 等比缩小到最长边 = size.pixels()；原图更小则保持原尺寸（不放大）
        let (tw, th) = scaled_dims(w, h, size.pixels());
        let rgba = if (tw, th) == (w, h) {
            img.to_rgba8()
        } else {
            image::imageops::resize(&img, tw, th, FilterType::Triangle)
        };

        // 4) JPEG 没有 alpha：把透明区域合成到白底，否则透明 PNG 会变成黑底
        let rgb = flatten_on_white(&rgba);

        // 5) 写临时文件 → fsync → 同目录原子 rename
        let tmp = self.tmp_path_for(target)?;
        if let Err(e) = write_jpeg(&tmp, &rgb) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        if let Err(e) = std::fs::rename(&tmp, target) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e.into());
        }
        Ok(())
    }

    /// 与目标同目录的临时文件名：`<目标文件名>.<uuid>.tmp`。
    fn tmp_path_for(&self, target: &Path) -> Result<PathBuf> {
        let name = target
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| AppError::internal("缩略图目标路径非法"))?;
        Ok(self
            .dir
            .join(format!("{name}.{}.tmp", uuid::Uuid::new_v4())))
    }

    /// 按修改时间从旧到新删除缓存文件，直到占用回落到 [`PRUNE_TARGET_BYTES`] 以下。
    fn prune(&self, current: u64) -> Result<u64> {
        self.prune_to(current, PRUNE_TARGET_BYTES)
    }

    /// 修剪到 `target_bytes` 以下，返回释放的字节数。
    ///
    /// 只删除 `.jpg` 缓存文件与**明显陈旧**的 `.tmp` 残留（超过
    /// [`STALE_TMP_SECS`]）：正在渲染的临时文件属于另一个并发请求，
    /// 删掉它会破坏那次 rename，所以从不参与 LRU 淘汰。
    ///
    /// 尽力而为：单次删除失败只跳过该文件，绝不向上返回错误。
    fn prune_to(&self, current: u64, target_bytes: u64) -> Result<u64> {
        let now = std::time::SystemTime::now();
        let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = Vec::new();
        for entry in std::fs::read_dir(&self.dir)?.flatten() {
            let path = entry.path();
            let Ok(meta) = entry.metadata() else { continue };
            if !meta.is_file() {
                continue;
            }
            let mtime = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
            let is_cache = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("jpg"));
            let is_stale_tmp = !is_cache
                && now
                    .duration_since(mtime)
                    .map(|d| d.as_secs() >= STALE_TMP_SECS)
                    .unwrap_or(false);
            if !is_cache && !is_stale_tmp {
                continue;
            }
            files.push((mtime, meta.len(), path));
        }
        // 最久未被修改的排在最前（LRU 近似）
        files.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.2.cmp(&b.2)));

        let mut total = current;
        let mut freed = 0u64;
        for (_mtime, len, path) in files {
            if total <= target_bytes {
                break;
            }
            if std::fs::remove_file(&path).is_ok() {
                total = total.saturating_sub(len);
                freed = freed.saturating_add(len);
            }
        }
        Ok(freed)
    }
}

/// 缓存文件是否可直接复用（存在且非空）。
fn is_usable_cache_file(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|m| m.is_file() && m.len() > 0)
        .unwrap_or(false)
}

/// 只读图片头获取 (宽, 高) 并校验上限——**不解码像素**。
///
/// 任何 I/O 或格式错误都映射为 [`AppError::Unsupported`]（无预览），而不是内部错误。
pub(crate) fn probe_dimensions(source: &Path) -> Result<(u32, u32)> {
    let reader = ImageReader::open(source)
        .map_err(|e| AppError::unsupported(format!("无法打开图片: {e}")))?
        .with_guessed_format()
        .map_err(|e| AppError::unsupported(format!("无法识别图片格式: {e}")))?;
    let (w, h) = reader
        .into_dimensions()
        .map_err(|e| AppError::unsupported(format!("无法读取图片尺寸: {e}")))?;
    ensure_within_limits(w, h)?;
    Ok((w, h))
}

/// 尺寸上限校验：任一边为 0 或总像素数超过 [`MAX_PIXELS`] 即拒绝（避免无界内存分配）。
pub(crate) fn ensure_within_limits(w: u32, h: u32) -> Result<()> {
    if w == 0 || h == 0 {
        return Err(AppError::unsupported("图片尺寸为 0，无法生成缩略图"));
    }
    if (w as u64).saturating_mul(h as u64) > MAX_PIXELS {
        return Err(AppError::unsupported(format!(
            "图片过大（{w}x{h}，超过 {MAX_PIXELS} 像素上限），不生成预览"
        )));
    }
    Ok(())
}

/// 计算缩略图目标尺寸：最长边缩放到 `target`，等比；原图更小则原样返回（不放大）。
pub(crate) fn scaled_dims(w: u32, h: u32, target: u32) -> (u32, u32) {
    if w == 0 || h == 0 || target == 0 {
        return (w, h);
    }
    if w.max(h) <= target {
        return (w, h);
    }
    if w >= h {
        let nh = ((h as u64 * target as u64) / w as u64).max(1) as u32;
        (target, nh)
    } else {
        let nw = ((w as u64 * target as u64) / h as u64).max(1) as u32;
        (nw, target)
    }
}

/// 把任意 RGBA 图像合成到白色背景，得到可交给 JPEG 编码的 RGB8 缓冲。
fn flatten_on_white(rgba: &image::RgbaImage) -> RgbImage {
    let (w, h) = rgba.dimensions();
    let mut out = RgbImage::from_pixel(w, h, image::Rgb([255, 255, 255]));
    for (x, y, px) in rgba.enumerate_pixels() {
        let a = px[3] as u32;
        if a == 0 {
            continue; // 全透明：保留白底
        }
        let blend = |c: u8| -> u8 {
            if a == 255 {
                c
            } else {
                (((c as u32) * a + 255 * (255 - a)) / 255) as u8
            }
        };
        out.put_pixel(x, y, image::Rgb([blend(px[0]), blend(px[1]), blend(px[2])]));
    }
    out
}

/// 解码整张图片（调用前必须已通过 [`probe_dimensions`] 的上限校验）。
fn decode(source: &Path) -> Result<image::DynamicImage> {
    let reader = ImageReader::open(source)
        .map_err(|e| AppError::unsupported(format!("无法打开图片: {e}")))?
        .with_guessed_format()
        .map_err(|e| AppError::unsupported(format!("无法识别图片格式: {e}")))?;
    reader
        .decode()
        .map_err(|e| AppError::unsupported(format!("无法解码图片: {e}")))
}

/// 把 RGB 缓冲编码为 JPEG 写入 `path`（不负责 rename）。
fn write_jpeg(path: &Path, rgb: &RgbImage) -> Result<()> {
    let file = std::fs::File::create(path)?;
    let mut writer = std::io::BufWriter::new(file);
    let mut encoder = JpegEncoder::new_with_quality(&mut writer, JPEG_QUALITY);
    encoder
        .encode(
            rgb.as_raw(),
            rgb.width(),
            rgb.height(),
            ExtendedColorType::Rgb8,
        )
        .map_err(|e| AppError::internal(format!("JPEG 编码失败: {e}")))?;
    writer.flush()?;
    let file = writer
        .into_inner()
        .map_err(|_| AppError::internal("写入缩略图失败"))?;
    // fsync 失败不致命（部分文件系统/Windows 只读句柄不支持），rename 仍保证原子可见性
    let _ = file.sync_all();
    Ok(())
}

/// 文件名字段安全化：仅保留 ASCII 字母数字、`-`、`_`，其余替换为 `_`。
fn sanitize_component(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        out.push_str("unknown");
    }
    out
}

/// 取内容哈希前 [`HASH_PREFIX_LEN`] 个字符（哈希短于该长度则原样使用，同样安全化）。
fn hash_prefix(content_hash: &str) -> String {
    let head: String = content_hash.chars().take(HASH_PREFIX_LEN).collect();
    sanitize_component(&head)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgb, Rgba};

    fn cache() -> (tempfile::TempDir, ThumbCache) {
        let td = tempfile::tempdir().unwrap();
        let c = ThumbCache::new(&td.path().join(".linker")).unwrap();
        (td, c)
    }

    fn write_png(path: &Path, img: &RgbImage) {
        img.save_with_format(path, ImageFormat::Png).unwrap();
    }

    fn gradient(w: u32, h: u32) -> RgbImage {
        RgbImage::from_fn(w, h, |x, y| {
            Rgb([(x % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8])
        })
    }

    /// (1) 合成 PNG → 生成缩略图：文件存在、是合法 JPEG、最长边等于请求档位
    #[test]
    fn generates_valid_jpeg_with_requested_longest_side() {
        let (td, c) = cache();
        let src = td.path().join("wide.png");
        write_png(&src, &gradient(800, 600));

        for size in [ThumbSize::S128, ThumbSize::S256, ThumbSize::S512] {
            let out = c
                .get_or_create("asset-1", "abcdef0123456789abcdef", &src, size)
                .unwrap();
            assert!(out.is_file(), "缩略图未生成: {}", out.display());
            assert!(std::fs::metadata(&out).unwrap().len() > 0);

            let reader = ImageReader::open(&out).unwrap();
            assert_eq!(reader.with_guessed_format().unwrap().format(), Some(ImageFormat::Jpeg));
            let (w, h) = ImageReader::open(&out)
                .unwrap()
                .with_guessed_format()
                .unwrap()
                .into_dimensions()
                .unwrap();
            assert_eq!(w.max(h), size.pixels(), "最长边应等于档位: {w}x{h}");
            // 800x600 等比到 128 → 128x96
            assert_eq!((w, h), (size.pixels(), size.pixels() * 3 / 4));
        }
    }

    /// 竖图按高度缩放到最长边
    #[test]
    fn portrait_scales_by_longest_side() {
        let (td, c) = cache();
        let src = td.path().join("tall.png");
        write_png(&src, &gradient(300, 900));
        let out = c
            .get_or_create("a", "0123456789abcdef", &src, ThumbSize::S256)
            .unwrap();
        let (w, h) = ImageReader::open(&out)
            .unwrap()
            .with_guessed_format()
            .unwrap()
            .into_dimensions()
            .unwrap();
        assert_eq!((w, h), (256 * 300 / 900, 256));
    }

    /// (2) 1x1 图片不放大
    #[test]
    fn tiny_image_is_not_upscaled() {
        let (td, c) = cache();
        let src = td.path().join("one.png");
        write_png(&src, &gradient(1, 1));
        let out = c
            .get_or_create("tiny", "hash-tiny", &src, ThumbSize::S512)
            .unwrap();
        let (w, h) = ImageReader::open(&out)
            .unwrap()
            .with_guessed_format()
            .unwrap()
            .into_dimensions()
            .unwrap();
        assert_eq!((w, h), (1, 1));
    }

    /// 透明 PNG 合成到白底（不是黑底）
    #[test]
    fn transparent_png_composited_on_white() {
        let (td, c) = cache();
        let src = td.path().join("alpha.png");
        let img = image::RgbaImage::from_pixel(16, 16, Rgba([0, 0, 0, 0]));
        img.save_with_format(&src, ImageFormat::Png).unwrap();

        let out = c
            .get_or_create("alpha", "hash-alpha", &src, ThumbSize::S128)
            .unwrap();
        let decoded = ImageReader::open(&out).unwrap().decode().unwrap().to_rgb8();
        let px = decoded.get_pixel(8, 8);
        assert!(
            px[0] > 240 && px[1] > 240 && px[2] > 240,
            "全透明像素应合成到白底，实际为 {px:?}"
        );
    }

    /// (3) 垃圾字节 → Err(Unsupported)，且不留下缓存文件
    #[test]
    fn corrupt_bytes_yield_unsupported() {
        let (td, c) = cache();
        let src = td.path().join("junk.png");
        std::fs::write(&src, b"Unsolicited garbage, definitely not an image").unwrap();

        let err = c
            .get_or_create("bad", "hash-bad", &src, ThumbSize::S256)
            .expect_err("垃圾字节必须报错");
        assert!(matches!(err, AppError::Unsupported(_)), "实际错误: {err:?}");
        assert!(!c.path_for("bad", "hash-bad", ThumbSize::S256).exists());

        // 不存在的源文件同样不产生内部错误
        let err2 = c
            .get_or_create("gone", "hash-gone", &td.path().join("nope.png"), ThumbSize::S256)
            .expect_err("缺失源文件必须报错");
        assert!(matches!(err2, AppError::Unsupported(_)));
    }

    /// (4) 缓存命中：返回同一文件、不重写（mtime 不变），即使源文件已被破坏
    #[test]
    fn cache_hit_does_not_redecode_or_rewrite() {
        let (td, c) = cache();
        let src = td.path().join("photo.png");
        write_png(&src, &gradient(640, 480));

        let first = c
            .get_or_create("hit", "hash-hit", &src, ThumbSize::S256)
            .unwrap();
        let meta1 = std::fs::metadata(&first).unwrap();
        let mtime1 = meta1.modified().unwrap();
        let len1 = meta1.len();

        // 破坏源文件：命中路径不应再碰它
        std::fs::write(&src, b"now broken").unwrap();

        let second = c
            .get_or_create("hit", "hash-hit", &src, ThumbSize::S256)
            .unwrap();
        assert_eq!(first, second, "命中应返回同一个缓存文件");
        let meta2 = std::fs::metadata(&second).unwrap();
        assert_eq!(meta2.len(), len1);
        assert_eq!(meta2.modified().unwrap(), mtime1, "命中不应重写文件");

        // 内容哈希变化 ⇒ 换新文件（键包含哈希）
        let other = c
            .get_or_create("hit", "hash-hit-changed", &first, ThumbSize::S256)
            .unwrap();
        assert_ne!(other, first);
        assert!(other.is_file());
    }

    /// (5) clear() 删除文件并返回数量
    #[test]
    fn clear_removes_files_and_reports_count() {
        let (td, c) = cache();
        for i in 0..3 {
            let src = td.path().join(format!("img{i}.png"));
            write_png(&src, &gradient(40 + i, 30));
            c.get_or_create(&format!("a{i}"), "hash-clear", &src, ThumbSize::S128)
                .unwrap();
        }
        assert!(c.size_on_disk().unwrap() > 0);
        assert_eq!(c.clear().unwrap(), 3);
        assert_eq!(c.size_on_disk().unwrap(), 0);
        assert_eq!(c.clear().unwrap(), 0, "空缓存清空返回 0");

        // 清空后仍可用（缓存可重建）
        let src = td.path().join("again.png");
        write_png(&src, &gradient(20, 20));
        let out = c
            .get_or_create("again", "hash-again", &src, ThumbSize::S128)
            .unwrap();
        assert!(out.is_file());
    }

    /// (6) ThumbSize::parse 映射，非法输入回落 S256
    #[test]
    fn thumb_size_parse_mapping() {
        assert_eq!(ThumbSize::parse(Some("128")), ThumbSize::S128);
        assert_eq!(ThumbSize::parse(Some("256")), ThumbSize::S256);
        assert_eq!(ThumbSize::parse(Some("512")), ThumbSize::S512);
        assert_eq!(ThumbSize::parse(Some(" 512 ")), ThumbSize::S512);
        assert_eq!(ThumbSize::parse(None), ThumbSize::S256);
        assert_eq!(ThumbSize::parse(Some("")), ThumbSize::S256);
        assert_eq!(ThumbSize::parse(Some("1024")), ThumbSize::S256);
        assert_eq!(ThumbSize::parse(Some("big")), ThumbSize::S256);
        assert_eq!(ThumbSize::parse(Some("-128")), ThumbSize::S256);
        assert_eq!(ThumbSize::S128.pixels(), 128);
        assert_eq!(ThumbSize::S256.pixels(), 256);
        assert_eq!(ThumbSize::S512.pixels(), 512);
    }

    /// (7) 超大尺寸在上限校验处被拒绝（在 decode 之前）
    #[test]
    fn oversized_dimensions_rejected_before_decode() {
        // 100 MP 恰好允许
        assert!(ensure_within_limits(10_000, 10_000).is_ok());
        // 超出上限
        assert!(matches!(
            ensure_within_limits(20_000, 20_000),
            Err(AppError::Unsupported(_))
        ));
        assert!(matches!(
            ensure_within_limits(100_001, 1_000),
            Err(AppError::Unsupported(_))
        ));
        // u32 极值不会溢出（saturating_mul）
        assert!(matches!(
            ensure_within_limits(u32::MAX, u32::MAX),
            Err(AppError::Unsupported(_))
        ));
        // 任一维为 0 拒绝
        assert!(matches!(
            ensure_within_limits(0, 10),
            Err(AppError::Unsupported(_))
        ));
        assert!(matches!(
            ensure_within_limits(10, 0),
            Err(AppError::Unsupported(_))
        ));

        // 一个声明巨大尺寸的伪造 PNG 头：probe_dimensions 在解码前就拒绝
        let td = tempfile::tempdir().unwrap();
        let fake = td.path().join("huge.png");
        let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        bytes.extend_from_slice(&13u32.to_be_bytes()); // IHDR 长度
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&60_000u32.to_be_bytes()); // 宽
        bytes.extend_from_slice(&60_000u32.to_be_bytes()); // 高
        bytes.push(8); // bit depth
        bytes.push(2); // color type = RGB
        bytes.extend_from_slice(&[0, 0, 0]); // compression/filter/interlace
        bytes.extend_from_slice(&[0, 0, 0, 0]); // CRC（不校验）
        std::fs::write(&fake, &bytes).unwrap();
        let err = probe_dimensions(&fake).expect_err("60000x60000 必须被拒绝");
        assert!(matches!(err, AppError::Unsupported(_)), "实际错误: {err:?}");
    }

    /// scaled_dims 边界：不放大、长边归一、极端长宽比至少 1 像素
    #[test]
    fn scaled_dims_edge_cases() {
        assert_eq!(scaled_dims(800, 600, 256), (256, 192));
        assert_eq!(scaled_dims(600, 800, 256), (192, 256));
        assert_eq!(scaled_dims(64, 64, 256), (64, 64));
        assert_eq!(scaled_dims(10_000, 1, 256), (256, 1));
        assert_eq!(scaled_dims(1, 10_000, 256), (1, 256));
    }

    /// 缓存键：哈希只取前 16 位，非法字符被安全化（不可能穿越目录）
    #[test]
    fn path_for_is_safe_and_keyed_by_hash() {
        let (_td, c) = cache();
        let p = c.path_for("asset-uuid", "0123456789abcdefFFFF", ThumbSize::S256);
        let name = p.file_name().unwrap().to_str().unwrap();
        assert_eq!(name, "asset-uuid-0123456789abcdef-256.jpg");
        assert_eq!(p.parent().unwrap(), c.dir());

        let evil = c.path_for("../../etc/passwd", "..\\..\\x", ThumbSize::S128);
        assert_eq!(evil.parent().unwrap(), c.dir());
        // 只看文件名本身：目录前缀在 Windows 上本来就含 `\`
        let evil_name = evil.file_name().unwrap().to_str().unwrap();
        assert!(!evil_name.contains(".."), "文件名不得含上级引用: {evil_name}");
        assert!(!evil_name.contains('/') && !evil_name.contains('\\'));
        assert_eq!(evil_name, "______etc_passwd-______x-128.jpg");
    }

    /// (6b) 超限修剪：按 mtime 从旧到新淘汰，回落到目标水位以下，且不碰新鲜的 .tmp
    #[test]
    fn prune_evicts_oldest_until_under_target() {
        let (_td, c) = cache();

        // 造 4 个 .jpg，mtime 递增（旧的先被淘汰）
        let mut paths = Vec::new();
        for i in 0..4u64 {
            let p = c.dir().join(format!("a{i}-hash-128.jpg"));
            std::fs::write(&p, vec![0u8; 1000]).unwrap();
            // 把 mtime 显式拉旧：i=0 最旧
            let t = std::time::SystemTime::now() - std::time::Duration::from_secs(400 - i * 100);
            set_mtime(&p, t);
            paths.push(p);
        }
        // 一个新鲜的 .tmp：属于并发中的渲染，绝不能被淘汰
        let fresh_tmp = c.dir().join("inflight-128.jpg.abc.tmp");
        std::fs::write(&fresh_tmp, vec![0u8; 500]).unwrap();
        // 一个陈旧的 .tmp：可以回收
        let stale_tmp = c.dir().join("leftover-128.jpg.def.tmp");
        std::fs::write(&stale_tmp, vec![0u8; 500]).unwrap();
        set_mtime(
            &stale_tmp,
            std::time::SystemTime::now() - std::time::Duration::from_secs(3600),
        );

        let total = c.size_on_disk().unwrap();
        assert_eq!(total, 5000);
        // 修剪到 1200 字节以下 ⇒ 需要淘汰最旧的几个
        let freed = c.prune_to(total, 1200).unwrap();
        assert!(freed >= total - 1200, "释放 {freed} 字节不足以回落");
        assert!(c.size_on_disk().unwrap() <= 1200);

        assert!(!paths[0].exists(), "最旧的文件应先被淘汰");
        assert!(fresh_tmp.exists(), "新鲜的临时文件必须保留");
        assert!(!stale_tmp.exists(), "陈旧临时残留应被回收");
    }

    /// 单文件超上限时也只会淘汰到目标水位，不会把缓存清空
    #[test]
    fn prune_under_cap_is_noop() {
        let (_td, c) = cache();
        let p = c.dir().join("keep-hash-256.jpg");
        std::fs::write(&p, vec![0u8; 100]).unwrap();
        let total = c.size_on_disk().unwrap();
        assert_eq!(c.prune_to(total, 1 << 20).unwrap(), 0);
        assert!(p.exists());
    }
}

/// 测试辅助：把文件 mtime 设为指定时刻（无需外部 crate）。
#[cfg(test)]
fn set_mtime(path: &Path, t: std::time::SystemTime) {
    // 24 小时后作为参照点，用相对偏移写入 atime/mtime。
    let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    file.set_modified(t).unwrap();
}
