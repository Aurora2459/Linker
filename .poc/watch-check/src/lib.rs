//! 临时验证用 crate：直接以 #[path] 引用真实 backend/src/{watch,paths}.rs，
//! 仅把 `crate::error` 换成行为等价的 stub（不修改 backend 任何文件）。

pub mod error;
#[path = "../../../backend/src/paths.rs"]
pub mod paths;
#[path = "../../../backend/src/watch/mod.rs"]
pub mod watch;
