//! 暗黑喵喵桌面外壳（无第三方依赖）。
//!
//! 职责只有三件事：
//! 1. 在 `127.0.0.1` 上托管 `frontend/dist` 的静态产物（SPA 回退到 index.html）；
//! 2. 需要时拉起同目录或 `target/` 下的 `anhei-bridge.exe`（真实截图/点击/宏）；
//! 3. 打开系统默认浏览器指向本机地址。
//!
//! 它**不**承载业务逻辑：命令、事件、宏引擎、工作流都在 `anhei-miaomiao-lib` 与
//! `anhei-bridge` 里，这里只是一个可双击运行的入口，避免用户手工起两个进程。

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;

/// 外壳默认端口。与回环桥（17890）分开，避免抢占。
pub const DEFAULT_PORT: u16 = 17891;
/// 回环桥端口，与 `crates/anhei-bridge` 保持一致。
pub const BRIDGE_PORT: u16 = 17890;

/// 启动参数（全部可省略）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub port: u16,
    pub open_browser: bool,
    pub start_bridge: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            port: DEFAULT_PORT,
            open_browser: true,
            start_bridge: true,
        }
    }
}

/// 解析命令行。遇到未知参数直接报错，避免"看起来启动了其实参数没生效"。
pub fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<Options, String> {
    let mut options = Options::default();
    let mut iter = args.into_iter().skip(1);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--port" => {
                let value = iter.next().ok_or("--port 缺少端口号")?;
                options.port = value
                    .parse::<u16>()
                    .map_err(|_| format!("端口不是合法数字：{value}"))?;
            }
            "--no-open" => options.open_browser = false,
            "--no-bridge" => options.start_bridge = false,
            "--help" | "-h" => {
                return Err(
                    "用法：anhei-desktop [--port 17891] [--no-open] [--no-bridge]".to_owned(),
                )
            }
            other => return Err(format!("未知参数：{other}")),
        }
    }
    Ok(options)
}

/// 判断目录是否是"运行根"：交付包里没有 Cargo.toml，靠 `frontend/dist` + `data/offline` 识别。
fn looks_like_runtime_root(dir: &Path) -> bool {
    dir.join("frontend").join("dist").join("index.html").is_file()
        && dir.join("data").join("offline").is_dir()
}

/// 定位仓库/安装根：优先 `ANHEI_HOME`，其次向上找运行根，最后找源码根（`crates/` + `Cargo.toml`）。
pub fn locate_root(exe: &Path, env_home: Option<&str>) -> Option<PathBuf> {
    if let Some(home) = env_home {
        let path = PathBuf::from(home);
        if path.join("Cargo.toml").is_file() || looks_like_runtime_root(&path) {
            return Some(path);
        }
    }
    let mut current = exe.parent();
    while let Some(dir) = current {
        if looks_like_runtime_root(dir) || (dir.join("Cargo.toml").is_file() && dir.join("crates").is_dir())
        {
            return Some(dir.to_path_buf());
        }
        current = dir.parent();
    }
    None
}

/// 静态资源的 Content-Type。未知扩展名按二进制流处理。
pub fn content_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "wav" => "audio/wav",
        "woff2" => "font/woff2",
        "txt" | "md" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// 把请求路径映射到 dist 内的文件，越界或不存在返回 None。
///
/// 规则：拒绝 `..` 与反斜杠；目录/空路径回退 index.html；带扩展名的缺失资源返回 404，
/// 无扩展名的路径按 SPA 路由回退 index.html。
pub fn resolve_path(dist: &Path, request_path: &str) -> Option<PathBuf> {
    let path_only = request_path.split(['?', '#']).next().unwrap_or("/");
    let trimmed = path_only.trim_start_matches('/');
    if trimmed.split('/').any(|segment| segment == ".." || segment.contains('\\')) {
        return None;
    }
    let relative = if trimmed.is_empty() {
        PathBuf::from("index.html")
    } else {
        PathBuf::from(trimmed)
    };
    let candidate = dist.join(&relative);
    if candidate.is_file() {
        return Some(candidate);
    }
    if relative.extension().is_some() {
        return None;
    }
    let fallback = dist.join("index.html");
    if fallback.is_file() {
        Some(fallback)
    } else {
        None
    }
}

fn write_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
    head_only: bool,
) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    if !head_only {
        stream.write_all(body)?;
    }
    stream.flush()
}

/// 处理一个连接。只支持 GET/HEAD；其余方法返回 405。
pub fn handle(dist: &Path, mut stream: TcpStream) {
    let mut reader = match stream.try_clone() {
        Ok(clone) => BufReader::new(clone),
        Err(_) => return,
    };
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).is_err() {
        return;
    }
    // 读完请求头，避免连接被对方以为还没结束。
    loop {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) if line == "\r\n" || line == "\n" => break,
            Ok(_) => continue,
            Err(_) => break,
        }
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");
    if method != "GET" && method != "HEAD" {
        let _ = write_response(&mut stream, "405 Method Not Allowed", "text/plain", b"method not allowed", false);
        return;
    }
    match resolve_path(dist, target) {
        Some(file) => match std::fs::read(&file) {
            Ok(body) => {
                let _ = write_response(&mut stream, "200 OK", content_type(&file), &body, method == "HEAD");
            }
            Err(_) => {
                let _ = write_response(&mut stream, "500 Internal Server Error", "text/plain", b"read failed", false);
            }
        },
        None => {
            let _ = write_response(&mut stream, "404 Not Found", "text/plain; charset=utf-8", "404 not found".as_bytes(), method == "HEAD");
        }
    }
}

fn port_in_use(port: u16) -> bool {
    TcpStream::connect(("127.0.0.1", port)).is_ok()
}

/// 找到可用的 `anhei-bridge` 可执行文件：同目录优先，其次 target/{release,debug}。
pub fn find_bridge(exe_dir: &Path, root: &Path) -> Option<PathBuf> {
    let name = if cfg!(windows) { "anhei-bridge.exe" } else { "anhei-bridge" };
    let candidates = [
        exe_dir.join(name),
        root.join("target").join("release").join(name),
        root.join("target").join("debug").join(name),
    ];
    candidates.into_iter().find(|path| path.is_file())
}

/// 拉起回环桥；已在运行或找不到可执行文件时返回 None。
pub fn start_bridge(root: &Path) -> Option<Child> {
    if port_in_use(BRIDGE_PORT) {
        return None;
    }
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| root.to_path_buf());
    let bridge = find_bridge(&exe_dir, root)?;
    Command::new(bridge)
        .current_dir(root)
        .env("ANHEI_HOME", root)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()
}

/// 用系统默认浏览器打开地址。
pub fn open_browser(url: &str) {
    #[cfg(windows)]
    {
        let _ = Command::new("cmd")
            .args(["/c", "start", "", url])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(url).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
}

fn main() {
    let options = match parse_args(std::env::args()) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(2);
        }
    };

    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    let root = locate_root(&exe, std::env::var("ANHEI_HOME").ok().as_deref()).unwrap_or_else(|| {
        eprintln!("错误：找不到仓库根目录。请设置 ANHEI_HOME，或在仓库内运行。");
        std::process::exit(2);
    });
    let dist = root.join("frontend").join("dist");
    if !dist.join("index.html").is_file() {
        eprintln!(
            "错误：缺少前端产物 {}\n请先执行：cd frontend && npm install && npm run build",
            dist.display()
        );
        std::process::exit(2);
    }

    let _bridge = if options.start_bridge { start_bridge(&root) } else { None };
    if options.start_bridge && !port_in_use(BRIDGE_PORT) {
        eprintln!("提示：未找到 anhei-bridge，真实截图/点击将不可用（界面会显示未连接）。");
    }

    let listener = match TcpListener::bind(("127.0.0.1", options.port)) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("错误：端口 {} 不可用：{error}", options.port);
            std::process::exit(1);
        }
    };
    let url = format!("http://127.0.0.1:{}", options.port);
    println!("暗黑喵喵已启动：{url}");
    println!("仓库根：{}", root.display());
    if options.open_browser {
        open_browser(&url);
    }

    let dist = Arc::new(dist);
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let dist = Arc::clone(&dist);
                std::thread::spawn(move || handle(&dist, stream));
            }
            Err(_) => continue,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_local_and_separate_from_bridge() {
        let options = Options::default();
        assert_eq!(options.port, DEFAULT_PORT);
        assert_ne!(options.port, BRIDGE_PORT);
        assert!(options.open_browser);
        assert!(options.start_bridge);
    }

    #[test]
    fn parses_known_flags() {
        let options = parse_args(
            ["anhei-desktop", "--port", "18000", "--no-open", "--no-bridge"]
                .into_iter()
                .map(str::to_owned),
        )
        .expect("parse");
        assert_eq!(options.port, 18000);
        assert!(!options.open_browser);
        assert!(!options.start_bridge);
    }

    #[test]
    fn rejects_unknown_and_bad_port() {
        assert!(parse_args(["x", "--port"].into_iter().map(str::to_owned)).is_err());
        assert!(parse_args(["x", "--port", "http"].into_iter().map(str::to_owned)).is_err());
        assert!(parse_args(["x", "--wat"].into_iter().map(str::to_owned)).is_err());
    }

    #[test]
    fn maps_content_types() {
        assert_eq!(content_type(Path::new("a.js")), "text/javascript; charset=utf-8");
        assert_eq!(content_type(Path::new("a.CSS")), "text/css; charset=utf-8");
        assert_eq!(content_type(Path::new("a.wav")), "audio/wav");
        assert_eq!(content_type(Path::new("a.bin")), "application/octet-stream");
    }

    fn temp_dist(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("anhei-desktop-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("assets")).expect("mkdir");
        std::fs::write(dir.join("index.html"), "<html></html>").expect("index");
        std::fs::write(dir.join("assets").join("app.js"), "console.log(1)").expect("asset");
        dir
    }

    #[test]
    fn resolves_assets_and_spa_fallback() {
        let dist = temp_dist("resolve");
        assert!(resolve_path(&dist, "/").expect("root").ends_with("index.html"));
        assert!(resolve_path(&dist, "/assets/app.js").expect("asset").ends_with("app.js"));
        assert!(resolve_path(&dist, "/loot?tab=1").expect("spa").ends_with("index.html"));
        assert!(resolve_path(&dist, "/assets/missing.js").is_none());
        let _ = std::fs::remove_dir_all(&dist);
    }

    #[test]
    fn blocks_traversal() {
        let dist = temp_dist("traversal");
        assert!(resolve_path(&dist, "/../Cargo.toml").is_none());
        assert!(resolve_path(&dist, "/assets/../../etc/passwd").is_none());
        assert!(resolve_path(&dist, "/..\\windows\\win.ini").is_none());
        let _ = std::fs::remove_dir_all(&dist);
    }

    #[test]
    fn locates_root_from_env() {
        let dir = temp_dist("root");
        std::fs::write(dir.join("Cargo.toml"), "[workspace]").expect("toml");
        std::fs::create_dir_all(dir.join("crates")).expect("crates");
        let found = locate_root(Path::new("C:/nowhere/anhei-desktop.exe"), Some(dir.to_str().unwrap()));
        assert_eq!(found.as_deref(), Some(dir.as_path()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn locates_packaged_root_without_cargo_manifest() {
        // 交付包布局：可执行文件旁边就是 frontend/dist 与 data/offline。
        let dir = std::env::temp_dir().join(format!("anhei-packaged-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("frontend").join("dist")).expect("dist");
        std::fs::write(dir.join("frontend").join("dist").join("index.html"), "<html></html>")
            .expect("index");
        std::fs::create_dir_all(dir.join("data").join("offline")).expect("data");
        let found = locate_root(&dir.join("anhei-desktop.exe"), None);
        assert_eq!(found.as_deref(), Some(dir.as_path()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
