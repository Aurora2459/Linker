//! 文件监听：把原始 OS 事件收敛为**粗粒度刷新提示**。
//!
//! BEHAVIOR §1 明确要求：事件可能丢失、合并、乱序，监听**不是**事实来源，
//! 真正的对账由周期重扫 / 手动重扫完成。因此本模块只做三件事：
//! 消抖后告诉上层「项目里似乎有变化」，给出可能受影响的相对路径作为线索，
//! 并且绝不因为一次事件就改写元数据。
//!
//! 另外提供 `correlate_renames`：把同一消抖窗口里消失/出现的路径按
//! 「同名 + 大小」配成重命名/移动**候选**，仅作建议，是否采信由调用方决定。

use crate::error::{AppError, Result};
use crate::paths::ProjectRoot;
use notify_debouncer_full::notify::Watcher as NotifyWatcher;
use notify_debouncer_full::notify::{RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{new_debouncer, DebounceEventResult, Debouncer, FileIdMap};
use std::collections::HashSet;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// 消抖窗口：窗口内的一串原始事件合并成一次提示（400 ms）。
const DEBOUNCE_WINDOW: Duration = Duration::from_millis(400);

/// 单次提示最多携带的相对路径数；达到上限就停止收集，避免无界分配。
const MAX_REL_PATHS: usize = 512;

/// `stop()` 等待监听线程退出的上限；超时即放弃等待，绝不阻塞调用方。
const STOP_JOIN_TIMEOUT: Duration = Duration::from_millis(2000);

/// 粗粒度提示的类别。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FsEventKind {
    /// 项目内任意位置发生了创建/修改/删除/重命名；消费者应安排一次重扫。
    Any,
    /// 只有管理目录 `.linker/` 被改动；消费者必须忽略（不会回调，保留以便调用方自检）。
    Managed,
}

/// 一次消抖后的刷新提示。
#[derive(Debug, Clone)]
pub struct FsEvent {
    /// 提示类别。
    pub kind: FsEventKind,
    /// 看起来受影响的相对路径（正斜杠）；`Any` 时可能为空，表示「不确定具体位置」。
    pub rel_paths: Vec<String>,
}

/// 持有 OS 监听器与消抖线程；析构即停止监听。
pub struct Watcher {
    /// 消抖器；`None` 表示已停止。
    debouncer: Option<Debouncer<RecommendedWatcher, FileIdMap>>,
    /// 是否处于监听状态。
    active: bool,
}

impl Watcher {
    /// 开始监听 `root`（递归），`on_event` 在监听线程上被调用。
    ///
    /// 不进入 `.linker/`：管理目录内的事件被归为 `FsEventKind::Managed` 且不回调。
    /// 回调里发生 panic 会被隔离，不会杀死消抖线程。
    pub fn start<F>(root: &Path, on_event: F) -> Result<Self>
    where
        F: Fn(FsEvent) + Send + 'static,
    {
        let root = ProjectRoot::open(root)?;
        let watch_path: PathBuf = root.as_path().to_path_buf();

        let mut debouncer = new_debouncer(
            DEBOUNCE_WINDOW,
            None,
            move |result: DebounceEventResult| {
                let mut rels: Vec<String> = Vec::new();
                let mut seen: HashSet<String> = HashSet::new();
                let mut saw_project = false;
                let mut saw_managed = false;
                let mut lost_events = false;

                match result {
                    Ok(events) => {
                        'batch: for ev in events {
                            for abs in ev.event.paths.iter() {
                                // 项目外的路径一律丢弃（不改写、不猜测）
                                let Some(rel) = rel_of(&root, abs) else {
                                    continue;
                                };
                                if ProjectRoot::is_managed(&rel) {
                                    saw_managed = true;
                                    continue;
                                }
                                saw_project = true;
                                if rel.is_empty() {
                                    // 项目根本身被动到，无具体相对路径
                                    continue;
                                }
                                if !seen.insert(rel.clone()) {
                                    continue;
                                }
                                rels.push(rel);
                                if rels.len() >= MAX_REL_PATHS {
                                    break 'batch;
                                }
                            }
                        }
                    }
                    Err(errors) => {
                        // 事件可能丢失：宁可让上层多扫一次，也不要假装状态是最新的
                        lost_events = true;
                        for e in errors.iter().take(4) {
                            tracing::debug!(error = %e, "文件监听到错误，提示重扫");
                        }
                    }
                }

                let kind = if lost_events || saw_project {
                    FsEventKind::Any
                } else {
                    FsEventKind::Managed
                };
                if kind == FsEventKind::Managed {
                    if saw_managed {
                        tracing::trace!("忽略管理目录事件");
                    }
                    return;
                }

                let event = FsEvent {
                    kind,
                    rel_paths: rels,
                };
                // 用户回调 panic 不得杀死消抖线程
                let _ = catch_unwind(AssertUnwindSafe(|| on_event(event)));
            },
        )
        .map_err(|e| AppError::internal(format!("无法启动文件监听: {e}")))?;

        debouncer
            .watcher()
            .watch(&watch_path, RecursiveMode::Recursive)
            .map_err(|e| AppError::internal(format!("无法监听项目目录: {e}")))?;
        debouncer
            .cache()
            .add_root(&watch_path, RecursiveMode::Recursive);

        Ok(Self {
            debouncer: Some(debouncer),
            active: true,
        })
    }

    /// 停止监听并尽量等待消抖线程退出（有界等待，不会挂死）。
    pub fn stop(&mut self) {
        if let Some(debouncer) = self.debouncer.take() {
            let (tx, rx) = std::sync::mpsc::channel::<()>();
            let spawned = std::thread::Builder::new()
                .name("linker-watch-stop".into())
                .spawn(move || {
                    debouncer.stop();
                    let _ = tx.send(());
                });
            match spawned {
                Ok(handle) => {
                    if rx.recv_timeout(STOP_JOIN_TIMEOUT).is_err() {
                        // 线程未在期限内退出：放弃等待，让句柄被丢弃（detach）
                        tracing::debug!("文件监听线程未在超时内退出，已放弃等待");
                    }
                    drop(handle);
                }
                Err(e) => {
                    // 无法派生等待线程时，监听器随闭包一起被丢弃（Drop 只置停止标志，非阻塞）
                    tracing::debug!(error = %e, "无法创建停止线程，监听器已丢弃");
                }
            }
        }
        self.active = false;
    }

    /// 当前是否处于监听状态。
    pub fn is_active(&self) -> bool {
        self.active && self.debouncer.is_some()
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop();
    }
}

/// 重命名/移动候选（纯建议，本模块从不搬运元数据）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameCandidate {
    /// 消失的相对路径（原位置）。
    pub from_rel: String,
    /// 出现的相对路径（新位置）。
    pub to_rel: String,
    /// 文件名（规范化后）是否相同；只有同名才会产生候选，因此恒为 `true`。
    pub name_matches: bool,
    /// 字节大小是否相同；为 `false` 时只是弱线索。
    pub size_matches: bool,
}

/// 在同一消抖窗口的「消失」「出现」集合间配对，给出重命名/移动候选。
///
/// `vanished`/`appeared` 为 `(相对路径, 字节大小)`。文件名（取末段并规范化，大小写不敏感）
/// 不同则不产生候选；同名时优先选大小相同的目标。每个消失路径最多产生一个候选，
/// 输出按 `from_rel` 排序以保证确定性。
pub fn correlate_renames(
    vanished: &[(String, i64)],
    appeared: &[(String, i64)],
) -> Vec<RenameCandidate> {
    if vanished.is_empty() || appeared.is_empty() {
        return Vec::new();
    }

    let mut gone: Vec<&(String, i64)> = vanished.iter().collect();
    gone.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut new: Vec<&(String, i64)> = appeared.iter().collect();
    new.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));

    let mut out: Vec<RenameCandidate> = Vec::new();
    for (from_rel, from_size) in gone {
        let from_name = file_name_key(from_rel);
        if from_name.is_empty() {
            continue;
        }
        // 同名候选里挑一个：大小相同优先，其次按路径字典序取第一个
        let mut best: Option<(&str, bool)> = None;
        for (to_rel, to_size) in &new {
            if file_name_key(to_rel) != from_name {
                continue;
            }
            let size_matches = *to_size == *from_size;
            let better = match best {
                None => true,
                Some((_, best_size)) => size_matches && !best_size,
            };
            if better {
                best = Some((to_rel.as_str(), size_matches));
            }
        }
        if let Some((to_rel, size_matches)) = best {
            out.push(RenameCandidate {
                from_rel: from_rel.clone(),
                to_rel: to_rel.to_string(),
                name_matches: true,
                size_matches,
            });
        }
    }

    out.sort_by(|a, b| a.from_rel.cmp(&b.from_rel).then(a.to_rel.cmp(&b.to_rel)));
    out
}

/// 取路径末段并规范化（小写），用于同名比较。
fn file_name_key(rel: &str) -> String {
    let name = rel.rsplit(['/', '\\']).next().unwrap_or(rel);
    name.trim().to_lowercase()
}

/// 绝对路径 → 项目内相对路径（正斜杠）；项目外返回 `None`。
fn rel_of(root: &ProjectRoot, abs: &Path) -> Option<String> {
    if let Ok(rel) = root.to_rel(abs) {
        return Some(rel);
    }
    #[cfg(windows)]
    {
        // Windows 事件可能带回 `\\?\` 逐字前缀，去掉后再试一次
        let s = abs.to_string_lossy();
        if let Some(rest) = s.strip_prefix(r"\\?\") {
            let fixed = match rest.strip_prefix(r"UNC\") {
                Some(unc) => format!(r"\\{unc}"),
                None => rest.to_string(),
            };
            return root.to_rel(Path::new(&fixed)).ok();
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(items: &[(&str, i64)]) -> Vec<(String, i64)> {
        items.iter().map(|(p, s)| (p.to_string(), *s)).collect()
    }

    #[test]
    fn matches_identical_name_and_size() {
        let gone = pairs(&[("视觉设定/旧图.png", 2048)]);
        let new = pairs(&[("归档/旧图.png", 2048)]);
        let got = correlate_renames(&gone, &new);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].from_rel, "视觉设定/旧图.png");
        assert_eq!(got[0].to_rel, "归档/旧图.png");
        assert!(got[0].name_matches);
        assert!(got[0].size_matches);
    }

    #[test]
    fn rejects_different_names() {
        let gone = pairs(&[("a/one.png", 10)]);
        let new = pairs(&[("b/two.png", 10)]);
        assert!(correlate_renames(&gone, &new).is_empty());

        // 同名不同扩展名也不算同名
        let new = pairs(&[("b/one.png.bak", 10)]);
        assert!(correlate_renames(&gone, &new).is_empty());
    }

    #[test]
    fn prefers_size_match_over_lexical_order() {
        // 字典序更小的 b/x.png 大小不同；应选大小相同的 c/x.png
        let gone = pairs(&[("a/x.png", 100)]);
        let new = pairs(&[("b/x.png", 999), ("c/x.png", 100)]);
        let got = correlate_renames(&gone, &new);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].to_rel, "c/x.png");
        assert!(got[0].size_matches);

        // 没有大小相同的候选时仍给出弱线索，并如实标记 size_matches=false
        let new = pairs(&[("b/x.png", 999)]);
        let got = correlate_renames(&gone, &new);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].to_rel, "b/x.png");
        assert!(!got[0].size_matches);
    }

    #[test]
    fn empty_inputs_yield_empty_output() {
        assert!(correlate_renames(&[], &[]).is_empty());
        assert!(correlate_renames(&pairs(&[("a/x.png", 1)]), &[]).is_empty());
        assert!(correlate_renames(&[], &pairs(&[("b/x.png", 1)])).is_empty());
    }

    #[test]
    fn output_is_deterministic_and_sorted() {
        let gone = pairs(&[("z/x.png", 5), ("a/x.png", 7), ("m/y.txt", 3)]);
        let new = pairs(&[("q/x.png", 7), ("q2/x.png", 5), ("q/y.txt", 3)]);

        let first = correlate_renames(&gone, &new);
        let second = correlate_renames(&gone, &new);
        assert_eq!(first, second);

        let froms: Vec<&str> = first.iter().map(|c| c.from_rel.as_str()).collect();
        assert_eq!(froms, vec!["a/x.png", "m/y.txt", "z/x.png"]);
        // 每个消失路径最多一个候选
        assert_eq!(first.iter().filter(|c| c.from_rel == "a/x.png").count(), 1);
        for c in &first {
            assert!(c.name_matches);
        }
        // 大小优先：a/x.png(7) 配到大小相同的 q/x.png(7)
        let a = first.iter().find(|c| c.from_rel == "a/x.png").unwrap();
        assert_eq!(a.to_rel, "q/x.png");
        assert!(a.size_matches);
    }
}
