//! 隔离编译校验用的最小 error shim（仅形状与 backend/src/error.rs 对齐，不含 axum/rusqlite）。

#[derive(Debug)]
pub enum AppError {
    Unsupported(String),
    Internal(String),
}

pub type Result<T> = std::result::Result<T, AppError>;

impl AppError {
    pub fn internal(msg: impl Into<String>) -> Self {
        Self::Internal(msg.into())
    }
    pub fn unsupported(msg: impl Into<String>) -> Self {
        Self::Unsupported(msg.into())
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unsupported(m) => write!(f, "[unsupported] {m}"),
            Self::Internal(m) => write!(f, "[internal] {m}"),
        }
    }
}

impl std::error::Error for AppError {}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        Self::Internal(format!("文件系统错误: {e}"))
    }
}
