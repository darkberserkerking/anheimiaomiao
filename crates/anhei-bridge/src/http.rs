//! 极简 HTTP 结构与来源校验（支持二进制响应与查询串）。

/// 一次请求。
#[derive(Debug, Clone)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub origin: Option<String>,
    pub body: Vec<u8>,
}

impl Request {
    /// 按名取查询参数。
    pub fn param(&self, name: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

/// 一次响应。
#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
}

impl Response {
    /// JSON 响应。
    pub fn json(status: u16, value: &serde_json::Value) -> Self {
        Self {
            status,
            content_type: "application/json; charset=utf-8".to_owned(),
            body: value.to_string().into_bytes(),
        }
    }

    /// 二进制响应。
    pub fn bytes(status: u16, content_type: &str, body: Vec<u8>) -> Self {
        Self {
            status,
            content_type: content_type.to_owned(),
            body,
        }
    }

    /// 空响应（用于预检）。
    pub fn empty(status: u16) -> Self {
        Self {
            status,
            content_type: "text/plain; charset=utf-8".to_owned(),
            body: Vec::new(),
        }
    }

    /// 状态码对应的原因短语。
    pub fn reason(&self) -> &'static str {
        match self.status {
            200 => "OK",
            204 => "No Content",
            400 => "Bad Request",
            403 => "Forbidden",
            404 => "Not Found",
            405 => "Method Not Allowed",
            413 => "Payload Too Large",
            500 => "Internal Server Error",
            _ => "OK",
        }
    }
}

/// 拆分 `path?query` 并对查询串做最小解码。
pub fn split_target(target: &str) -> (String, Vec<(String, String)>) {
    let (path, raw) = match target.split_once('?') {
        Some((path, raw)) => (path.to_owned(), raw),
        None => (target.to_owned(), ""),
    };
    let mut query = Vec::new();
    for pair in raw.split('&').filter(|pair| !pair.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        query.push((decode(key), decode(value)));
    }
    (path, query)
}

fn decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(value) => {
                        out.push(value);
                        index += 3;
                    }
                    Err(_) => {
                        out.push(b'%');
                        index += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            other => {
                out.push(other);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

/// 是否为本机页面来源。
pub fn origin_allowed(origin: Option<&str>) -> bool {
    let Some(origin) = origin else {
        return true;
    };
    let lower = origin.to_ascii_lowercase();
    lower.starts_with("http://localhost:")
        || lower.starts_with("http://127.0.0.1:")
        || lower == "http://localhost"
        || lower == "http://127.0.0.1"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_origins_are_allowed() {
        assert!(origin_allowed(None));
        assert!(origin_allowed(Some("http://localhost:5173")));
        assert!(origin_allowed(Some("http://127.0.0.1:4173")));
    }

    #[test]
    fn remote_origins_are_rejected() {
        assert!(!origin_allowed(Some("https://example.com")));
        assert!(!origin_allowed(Some("http://192.168.1.2:5173")));
    }

    #[test]
    fn target_splits_path_and_query() {
        let (path, query) = split_target("/api/shot?name=shot-1.bmp&x=2");
        assert_eq!(path, "/api/shot");
        assert_eq!(query.len(), 2);
        assert_eq!(query[0], ("name".to_owned(), "shot-1.bmp".to_owned()));
    }

    #[test]
    fn query_decodes_percent_and_plus() {
        let (_, query) = split_target("/x?a=%E4%BD%A0+ok");
        assert_eq!(query[0].1, "你 ok");
    }

    #[test]
    fn response_has_reason_phrase() {
        assert_eq!(Response::empty(204).reason(), "No Content");
        assert_eq!(Response::empty(413).reason(), "Payload Too Large");
    }
}
