//! 本地 HTTP 安全层（BEHAVIOR §7）。
//!
//! - 绑定 loopback，但**不把本地地址等同于可信请求**：校验 Host（防 DNS rebinding）、
//!   校验 Origin/自定义头（防 CSRF）、使用不可猜测的会话令牌。
//! - 不对任何来源开放 CORS（不设置 Access-Control-Allow-Origin）。
//! - 所有响应附带严格 CSP 与 nosniff。

use crate::error::{AppError, Result};
use axum::{
    extract::{Request, State},
    http::{header, HeaderMap, HeaderValue, Method},
    middleware::Next,
    response::Response,
};
use std::sync::Arc;

/// 本次运行的会话凭据。启动时随机生成，进程结束即失效。
#[derive(Clone)]
pub struct Auth {
    pub token: String,
    pub port: u16,
    /// 允许的 Host 头集合（含端口）
    pub allowed_hosts: Vec<String>,
}

impl Auth {
    pub fn new(port: u16) -> Self {
        let mut buf = [0u8; 32];
        // getrandom 由 uuid/rand 间接提供；用系统熵源填充
        fill_random(&mut buf);
        let token = buf.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let allowed_hosts = vec![
            format!("127.0.0.1:{port}"),
            format!("localhost:{port}"),
            format!("[::1]:{port}"),
        ];
        Self {
            token,
            port,
            allowed_hosts,
        }
    }

    pub fn cookie_name() -> &'static str {
        "linker_session"
    }

    /// 校验 Host 头。缺失或不在白名单 ⇒ 拒绝（DNS rebinding 防护）。
    pub fn check_host(&self, headers: &HeaderMap) -> Result<()> {
        let host = headers
            .get(header::HOST)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| AppError::Unauthorized("缺少 Host 头".into()))?;
        if self.allowed_hosts.iter().any(|h| h.eq_ignore_ascii_case(host)) {
            Ok(())
        } else {
            Err(AppError::Unauthorized(
                "只接受来自本机 loopback 地址的请求".into(),
            ))
        }
    }

    /// 校验会话 cookie 或一次性 token。
    pub fn check_session(&self, headers: &HeaderMap) -> Result<()> {
        for (name, value) in headers.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|s| s.split(';').map(|x| x.trim().to_string()).collect::<Vec<_>>()).map(|pair| {
            let mut it = pair.splitn(2, '=');
            (
                it.next().unwrap_or("").trim().to_string(),
                it.next().unwrap_or("").trim().to_string(),
            )
        }) {
            if name == Self::cookie_name() && constant_eq(&value, &self.token) {
                return Ok(());
            }
        }
        // 也接受 Authorization: Bearer <token>（便于测试与脚本）
        if let Some(h) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
            if let Some(t) = h.strip_prefix("Bearer ") {
                if constant_eq(t.trim(), &self.token) {
                    return Ok(());
                }
            }
        }
        Err(AppError::Unauthorized("会话无效，请从桌面窗口重新打开 WebUI".into()))
    }

    /// 校验一次性 token（用于 /auth/session 握手）
    pub fn check_token(&self, t: &str) -> bool {
        constant_eq(t, &self.token)
    }

    /// CSRF：状态改变请求必须来自同源页面或带自定义头。
    pub fn check_csrf(&self, headers: &HeaderMap) -> Result<()> {
        // 自定义头无法由跨源表单/简单请求伪造（跨源需预检，而我们不响应预检）
        if headers
            .get("x-linker-request")
            .and_then(|v| v.to_str().ok())
            .map(|v| v == "1")
            .unwrap_or(false)
        {
            return Ok(());
        }
        let origin = headers
            .get(header::ORIGIN)
            .and_then(|v| v.to_str().ok())
            .or_else(|| headers.get(header::REFERER).and_then(|v| v.to_str().ok()));
        match origin {
            Some(o) => {
                if self.origin_allowed(o) {
                    Ok(())
                } else {
                    Err(AppError::Unauthorized("跨源请求被拒绝".into()))
                }
            }
            None => Err(AppError::Unauthorized(
                "缺少来源标识，已拒绝该写入请求".into(),
            )),
        }
    }

    fn origin_allowed(&self, origin: &str) -> bool {
        // Origin 形式：scheme://host[:port]；Referer 为完整 URL
        let after_scheme = match origin.split_once("://") {
            Some((_, rest)) => rest,
            None => return false,
        };
        let authority = after_scheme.split('/').next().unwrap_or("");
        self.allowed_hosts
            .iter()
            .any(|h| h.eq_ignore_ascii_case(authority))
    }
}

fn constant_eq(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.bytes().zip(b.bytes()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn fill_random(buf: &mut [u8]) {
    // 优先系统 CSPRNG
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        #[link(name = "bcrypt")]
        extern "system" {
            fn BCryptGenRandom(
                algo: *mut c_void,
                buf: *mut u8,
                len: u32,
                flags: u32,
            ) -> i32;
        }
        const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x00000002;
        let ok = unsafe {
            BCryptGenRandom(
                std::ptr::null_mut(),
                buf.as_mut_ptr(),
                buf.len() as u32,
                BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            ) == 0
        };
        if ok {
            return;
        }
    }
    #[cfg(unix)]
    {
        use std::io::Read;
        if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
            if f.read_exact(buf).is_ok() {
                return;
            }
        }
    }
    // 后备：UUID v4 拼接（仍具足够熵，但依赖系统随机源）
    let mut i = 0;
    while i < buf.len() {
        let u = uuid::Uuid::new_v4();
        for b in u.as_bytes() {
            if i >= buf.len() {
                break;
            }
            buf[i] = *b;
            i += 1;
        }
    }
}

/// 全局安全中间件：Host → 会话 → CSRF（按需）→ 安全响应头。
pub async fn guard(
    State(st): State<Arc<crate::api::AppState>>,
    req: Request,
    next: Next,
) -> std::result::Result<Response, AppError> {
    let path = req.uri().path().to_string();
    let method = req.method().clone();
    let headers = req.headers().clone();

    // 1) Host 校验：所有请求（含健康检查）
    st.auth.check_host(&headers)?;

    // 2) 免认证端点
    let is_public = path == "/health" || path == "/auth/session" || path.starts_with("/assets/")
        || path == "/favicon.ico" || path == "/" || path == "/index.html";
    if !is_public {
        st.auth.check_session(&headers)?;
        // 3) CSRF：仅状态改变方法
        if !matches!(method, Method::GET | Method::HEAD | Method::OPTIONS) {
            st.auth.check_csrf(&headers)?;
        }
    }

    let mut resp = next.run(req).await;
    apply_security_headers(resp.headers_mut());
    Ok(resp)
}

fn apply_security_headers(h: &mut HeaderMap) {
    let set = |h: &mut HeaderMap, k: header::HeaderName, v: &str| {
        if let Ok(val) = HeaderValue::from_str(v) {
            h.insert(k, val);
        }
    };
    set(
        h,
        header::CONTENT_SECURITY_POLICY,
        "default-src 'self'; img-src 'self' data: blob:; media-src 'self' blob:; \
         style-src 'self' 'unsafe-inline'; script-src 'self'; connect-src 'self'; \
         font-src 'self'; object-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'",
    );
    set(h, header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    set(h, header::REFERRER_POLICY, "no-referrer");
    set(h, header::X_FRAME_OPTIONS, "DENY");
    let co = HeaderValue::from_static("same-origin");
    h.insert(
        header::HeaderName::from_static("cross-origin-opener-policy"),
        co.clone(),
    );
    h.insert(header::HeaderName::from_static("cross-origin-resource-policy"), co);
    // 明确不缓存 API 响应
    set(h, header::CACHE_CONTROL, "no-store");
}

/// 供 /auth/session 使用的 Cookie 串
pub fn session_cookie(token: &str, port: u16) -> String {
    format!(
        "{}={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age=86400",
        Auth::cookie_name()
    )
    .replace("{port}", &port.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hdrs(pairs: &[(&'static str, &str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.insert(
                header::HeaderName::from_static(k),
                HeaderValue::from_str(v).unwrap(),
            );
        }
        h
    }

    #[test]
    fn token_is_random_and_long() {
        let a = Auth::new(8080);
        let b = Auth::new(8080);
        assert_eq!(a.token.len(), 64);
        assert_ne!(a.token, b.token);
    }

    #[test]
    fn host_validation_rejects_foreign_hosts() {
        let a = Auth::new(8080);
        assert!(a.check_host(&hdrs(&[("host", "127.0.0.1:8080")])).is_ok());
        assert!(a.check_host(&hdrs(&[("host", "localhost:8080")])).is_ok());
        // DNS rebinding 攻击面
        assert!(a.check_host(&hdrs(&[("host", "evil.com:8080")])).is_err());
        assert!(a.check_host(&hdrs(&[("host", "127.0.0.1:9999")])).is_err());
        assert!(a.check_host(&hdrs(&[])).is_err());
    }

    #[test]
    fn session_requires_matching_token() {
        let a = Auth::new(8080);
        let good = format!("{}={}", Auth::cookie_name(), a.token);
        assert!(a
            .check_session(&hdrs(&[("cookie", &good)]))
            .is_ok());
        assert!(a
            .check_session(&hdrs(&[("cookie", "linker_session=deadbeef")]))
            .is_err());
        assert!(a.check_session(&hdrs(&[])).is_err());
        let bearer = format!("Bearer {}", a.token);
        assert!(a.check_session(&hdrs(&[("authorization", &bearer)])).is_ok());
    }

    #[test]
    fn csrf_rejects_cross_origin_without_header() {
        let a = Auth::new(8080);
        assert!(a
            .check_csrf(&hdrs(&[("x-linker-request", "1")]))
            .is_ok());
        assert!(a
            .check_csrf(&hdrs(&[("origin", "http://127.0.0.1:8080")]))
            .is_ok());
        assert!(a
            .check_csrf(&hdrs(&[("origin", "http://evil.com")]))
            .is_err());
        assert!(a.check_csrf(&hdrs(&[])).is_err());
        // Referer 也可作为来源证明
        assert!(a
            .check_csrf(&hdrs(&[("referer", "http://localhost:8080/app?x=1")]))
            .is_ok());
    }

    #[test]
    fn constant_eq_works() {
        assert!(constant_eq("abc", "abc"));
        assert!(!constant_eq("abc", "abd"));
        assert!(!constant_eq("abc", "ab"));
    }
}
