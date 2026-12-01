//! 统一错误类型。对外 API 使用稳定 code + 人类可读中文消息，日志保留定位信息。

use serde::Serialize;

#[derive(Debug)]
pub enum AppError {
    /// 参数或客户端状态不合法
    BadRequest(String),
    /// 未授权（会话、项目、路径）
    Unauthorized(String),
    /// 未找到
    NotFound(String),
    /// 与当前状态冲突（覆盖、引用、并发、同名）
    Conflict(String),
    /// 请求体过大 / 资源限制
    TooLarge(String),
    /// 能力不支持（回收站、编解码）
    Unsupported(String),
    /// 内部错误（IO、数据库、序列化）
    Internal(String),
}

pub type Result<T> = std::result::Result<T, AppError>;

impl AppError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::BadRequest(_) => "bad_request",
            Self::Unauthorized(_) => "unauthorized",
            Self::NotFound(_) => "not_found",
            Self::Conflict(_) => "conflict",
            Self::TooLarge(_) => "too_large",
            Self::Unsupported(_) => "unsupported",
            Self::Internal(_) => "internal",
        }
    }

    pub fn status(&self) -> u16 {
        match self {
            Self::BadRequest(_) => 400,
            Self::Unauthorized(_) => 403,
            Self::NotFound(_) => 404,
            Self::Conflict(_) => 409,
            Self::TooLarge(_) => 413,
            Self::Unsupported(_) => 501,
            Self::Internal(_) => 500,
        }
    }

    pub fn message(&self) -> &str {
        match self {
            Self::BadRequest(m)
            | Self::Unauthorized(m)
            | Self::NotFound(m)
            | Self::Conflict(m)
            | Self::TooLarge(m)
            | Self::Unsupported(m)
            | Self::Internal(m) => m,
        }
    }

    pub fn bad(msg: impl Into<String>) -> Self {
        Self::BadRequest(msg.into())
    }
    pub fn not_found(msg: impl Into<String>) -> Self {
        Self::NotFound(msg.into())
    }
    pub fn conflict(msg: impl Into<String>) -> Self {
        Self::Conflict(msg.into())
    }
    pub fn internal(msg: impl Into<String>) -> Self {
        Self::Internal(msg.into())
    }
    pub fn unsupported(msg: impl Into<String>) -> Self {
        Self::Unsupported(msg.into())
    }
    pub fn too_large(msg: impl Into<String>) -> Self {
        Self::TooLarge(msg.into())
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.code(), self.message())
    }
}

impl std::error::Error for AppError {}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        use std::io::ErrorKind as K;
        match e.kind() {
            K::NotFound => Self::NotFound("文件或目录不存在".into()),
            K::PermissionDenied => Self::Unauthorized("没有访问权限".into()),
            _ => Self::Internal(format!("文件系统错误: {e}")),
        }
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Internal(format!("数据库错误: {e}"))
    }
}

impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        Self::Internal(format!("JSON 错误: {e}"))
    }
}

/// API 错误响应体
#[derive(Debug, Serialize)]
pub struct ErrorBody {
    pub code: &'static str,
    pub message: String,
}

impl axum::response::IntoResponse for AppError {
    fn into_response(self) -> axum::response::Response {
        let status = self.status();
        if status >= 500 {
            tracing::error!(code = self.code(), detail = self.message(), "内部错误");
        } else {
            tracing::debug!(code = self.code(), detail = self.message(), "请求被拒绝");
        }
        let body = ErrorBody {
            code: self.code(),
            message: self.message().to_string(),
        };
        (axum::http::StatusCode::from_u16(status).unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
         axum::Json(body))
            .into_response()
    }
}
