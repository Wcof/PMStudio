//! 零新增依赖的标准 MCP 客户端：stdio JSON-RPC 2.0 常驻连接池与 loopback HTTP。
//!
//! 协议参考 MCP 2024-11-05：initialize → notifications/initialized → tools/list / tools/call。
//! 这里的池是进程内的；workbench_home / workbench_plugins 绝不调用本模块。

use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpStream, ToSocketAddrs},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{Mutex, OnceLock, mpsc},
    thread,
    time::{Duration, Instant},
};

pub const MCP_PROTOCOL_VERSION: &str = "2024-11-05";
pub const MAX_POOLED_PROCESSES: usize = 8;
pub const IDLE_TIMEOUT: Duration = Duration::from_secs(120);
const MAX_HTTP_RESPONSE: usize = 2 * 1024 * 1024;

/// 一个 v2 mcp 清单解析后的静态目标。
#[derive(Debug, Clone)]
pub struct McpTarget {
    pub plugin_id: String,
    pub dir: PathBuf,
    pub transport: String,
    pub command: Option<String>,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub url: Option<String>,
    pub timeout_ms: u64,
}

struct StdioConnection {
    child: Child,
    stdin: ChildStdin,
    rx: mpsc::Receiver<String>,
    next_id: u64,
    last_used: Instant,
}

impl StdioConnection {
    fn send_line(&mut self, value: &Value) -> Result<(), String> {
        let mut line = serde_json::to_string(value).map_err(|error| error.to_string())?;
        line.push('\n');
        self.stdin
            .write_all(line.as_bytes())
            .and_then(|_| self.stdin.flush())
            .map_err(|error| format!("写入 MCP 子进程失败：{error}"))
    }

    fn request(&mut self, method: &str, params: Value, timeout: Duration) -> Result<Value, String> {
        let id = self.next_id;
        self.next_id += 1;
        let message = json!({"jsonrpc":"2.0","id":id,"method":method,"params":params});
        self.send_line(&message)?;
        let deadline = Instant::now() + timeout;
        loop {
            let now = Instant::now();
            if now >= deadline {
                return Err(format!("MCP 子进程响应超时（{method}）"));
            }
            let remaining = deadline.saturating_duration_since(now);
            match self.rx.recv_timeout(remaining) {
                Ok(line) => {
                    let value: Value = match serde_json::from_str(&line) {
                        Ok(value) => value,
                        Err(_) => continue,
                    };
                    if value.get("id").and_then(Value::as_u64) != Some(id) {
                        continue;
                    }
                    if let Some(error) = value.get("error") {
                        return Err(format!("MCP 错误：{error}"));
                    }
                    return Ok(value.get("result").cloned().unwrap_or(Value::Null));
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    return Err(format!("MCP 子进程响应超时（{method}）"));
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err("MCP 子进程已退出".into());
                }
            }
        }
    }

    fn notify(&mut self, method: &str, params: Option<Value>) -> Result<(), String> {
        let mut message = json!({"jsonrpc":"2.0","method":method});
        if let Some(params) = params {
            message["params"] = params;
        }
        self.send_line(&message)
    }

    fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    fn kill(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct PoolState {
    clients: HashMap<String, StdioConnection>,
    tools: HashMap<String, Value>,
}

fn pool() -> &'static Mutex<PoolState> {
    static POOL: OnceLock<Mutex<PoolState>> = OnceLock::new();
    POOL.get_or_init(|| {
        Mutex::new(PoolState {
            clients: HashMap::new(),
            tools: HashMap::new(),
        })
    })
}

fn key(target: &McpTarget) -> String {
    format!("{}@{}", target.plugin_id, target.dir.display())
}

fn timeout(target: &McpTarget) -> Duration {
    Duration::from_millis(target.timeout_ms.max(1000))
}

fn spawn_stdio(target: &McpTarget) -> Result<StdioConnection, String> {
    let command_name = target
        .command
        .as_deref()
        .ok_or_else(|| "MCP stdio 缺少 command".to_owned())?;
    let mut command = Command::new(command_name);
    command
        .args(&target.args)
        .current_dir(match target.cwd.as_deref() {
            Some(cwd) => target.dir.join(cwd),
            None => target.dir.clone(),
        })
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|error| format!("无法启动 MCP 子进程 {}：{error}", target.plugin_id))?;
    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| "MCP 子进程 stdin 不可用".to_owned())?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "MCP 子进程 stdout 不可用".to_owned())?;
    if let Some(stderr) = child.stderr.take() {
        thread::spawn(move || {
            let mut sink = std::io::sink();
            let _ = std::io::copy(&mut BufReader::new(stderr), &mut sink);
        });
    }
    let (tx, rx) = mpsc::channel::<String>();
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            match line {
                Ok(line) => {
                    if tx.send(line).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });
    let mut connection = StdioConnection {
        child,
        stdin,
        rx,
        next_id: 1,
        last_used: Instant::now(),
    };
    let init = connection.request(
        "initialize",
        json!({
            "protocolVersion": MCP_PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": {"name": "pm-studio-workbench", "version": env!("CARGO_PKG_VERSION")}
        }),
        timeout(target),
    )?;
    if !init.is_object() && !init.is_null() {
        return Err("MCP initialize 结果无效".into());
    }
    connection.notify("notifications/initialized", None)?;
    Ok(connection)
}

fn evict_locked(state: &mut PoolState, predicate: impl Fn(&str) -> bool) {
    let keys: Vec<String> = state
        .clients
        .keys()
        .filter(|key| predicate(key))
        .cloned()
        .collect();
    for key in keys {
        if let Some(connection) = state.clients.remove(&key) {
            connection.kill();
        }
        state.tools.remove(&key);
    }
}

/// 进程退出前的清理：终止所有池中的 stdio MCP 子进程。
pub fn shutdown_all() {
    let mut state = pool().lock().unwrap_or_else(|error| error.into_inner());
    evict_locked(&mut state, |_| true);
}

/// 停用或移除插件后立即终止池中的对应进程并清理工具缓存。
pub fn evict_plugin(plugin_id: &str) {
    let mut state = pool().lock().unwrap_or_else(|error| error.into_inner());
    evict_locked(&mut state, |key| key.split('@').next() == Some(plugin_id));
}

fn prune_idle(state: &mut PoolState) {
    let expired: Vec<String> = state
        .clients
        .iter()
        .filter(|(_, connection)| connection.last_used.elapsed() > IDLE_TIMEOUT)
        .map(|(key, _)| key.clone())
        .collect();
    for key in expired {
        if let Some(connection) = state.clients.remove(&key) {
            connection.kill();
        }
        state.tools.remove(&key);
    }
    while state.clients.len() >= MAX_POOLED_PROCESSES {
        let oldest = state
            .clients
            .iter()
            .min_by_key(|(_, connection)| connection.last_used)
            .map(|(key, _)| key.clone());
        match oldest {
            Some(key) => {
                if let Some(connection) = state.clients.remove(&key) {
                    connection.kill();
                }
                state.tools.remove(&key);
            }
            None => break,
        }
    }
}

fn get_stdio<'a>(
    state: &'a mut PoolState,
    target: &McpTarget,
) -> Result<&'a mut StdioConnection, String> {
    let key = key(target);
    let alive = state
        .clients
        .get_mut(&key)
        .map(|connection| connection.alive())
        .unwrap_or(false);
    if alive {
        let connection = state.clients.get_mut(&key).unwrap();
        connection.last_used = Instant::now();
        return Ok(connection);
    }
    if state.clients.remove(&key).is_some() {
        state.tools.remove(&key);
    }
    prune_idle(state);
    let connection = spawn_stdio(target)?;
    state.clients.insert(key.clone(), connection);
    Ok(state.clients.get_mut(&key).unwrap())
}

fn http_post(target: &McpTarget, payload: &Value) -> Result<Value, String> {
    let url = target
        .url
        .as_deref()
        .ok_or_else(|| "MCP http 缺少 url".to_owned())?;
    validate_loopback_url(url)?;
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| "只允许 http:// 回环 MCP URL".to_owned())?;
    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    };
    let (host, port_text) = authority
        .rsplit_once(':')
        .ok_or_else(|| "MCP URL 缺少端口".to_owned())?;
    let port: u16 = port_text
        .parse()
        .map_err(|_| "MCP URL 端口无效".to_owned())?;
    let address = if host == "localhost" {
        SocketAddr::from(([127, 0, 0, 1], port))
    } else if let Ok(ip) = host.parse::<std::net::Ipv4Addr>() {
        SocketAddr::from((ip, port))
    } else {
        let mut addresses = (host, port)
            .to_socket_addrs()
            .map_err(|error| error.to_string())?;
        addresses
            .next()
            .ok_or_else(|| "MCP URL 无法解析".to_owned())?
    };
    let wait = timeout(target);
    let mut stream = TcpStream::connect_timeout(&address, wait)
        .map_err(|error| format!("连接 MCP HTTP 失败：{error}"))?;
    let _ = stream.set_read_timeout(Some(wait));
    let _ = stream.set_write_timeout(Some(wait));
    let body = serde_json::to_string(payload).map_err(|error| error.to_string())?;
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: {host}:{port}\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream
        .write_all(request.as_bytes())
        .and_then(|_| stream.flush())
        .map_err(|error| format!("写入 MCP HTTP 失败：{error}"))?;
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 16 * 1024];
    loop {
        match stream.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => {
                bytes.extend_from_slice(&buffer[..count]);
                if bytes.len() > MAX_HTTP_RESPONSE {
                    return Err("MCP HTTP 响应超过 2 MiB".into());
                }
                if response_complete(&bytes) {
                    break;
                }
            }
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                break;
            }
            Err(error) => return Err(format!("读取 MCP HTTP 失败：{error}")),
        }
    }
    parse_http_response(&bytes)
}

fn response_complete(bytes: &[u8]) -> bool {
    let Some(index) = bytes.windows(4).position(|window| window == b"\r\n\r\n") else {
        return false;
    };
    let headers = String::from_utf8_lossy(&bytes[..index]).to_ascii_lowercase();
    if headers.contains("transfer-encoding: chunked") {
        return bytes.ends_with(b"0\r\n\r\n") || bytes.windows(5).any(|w| w == b"\r\n0\r\n");
    }
    if let Some(length) = headers
        .lines()
        .find_map(|line| line.strip_prefix("content-length:"))
        .and_then(|value| value.trim().parse::<usize>().ok())
    {
        return bytes.len() >= index + 4 + length;
    }
    false
}

fn decode_chunked(body: &[u8]) -> Result<Vec<u8>, String> {
    let mut output = Vec::new();
    let mut offset = 0usize;
    loop {
        let Some(line_end) = body[offset..].windows(2).position(|w| w == b"\r\n") else {
            return Err("MCP HTTP chunked 响应不完整".into());
        };
        let line = std::str::from_utf8(&body[offset..offset + line_end])
            .map_err(|_| "chunk 长度编码无效".to_owned())?;
        let size_text = line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_text, 16).map_err(|_| "chunk 长度无效".to_owned())?;
        offset += line_end + 2;
        if size == 0 {
            break;
        }
        if offset + size > body.len() {
            return Err("MCP HTTP chunked 响应被截断".into());
        }
        output.extend_from_slice(&body[offset..offset + size]);
        offset += size + 2;
    }
    Ok(output)
}

fn parse_http_response(bytes: &[u8]) -> Result<Value, String> {
    let Some(index) = bytes.windows(4).position(|window| window == b"\r\n\r\n") else {
        return Err("MCP HTTP 响应头缺失".into());
    };
    let head = String::from_utf8_lossy(&bytes[..index]);
    let mut lines = head.split("\r\n");
    let status = lines.next().unwrap_or("");
    let code = status
        .split_whitespace()
        .nth(1)
        .and_then(|value| value.parse::<u16>().ok())
        .ok_or_else(|| "MCP HTTP 状态行无效".to_owned())?;
    if !(200..300).contains(&code) {
        return Err(format!("MCP HTTP 返回状态 {code}"));
    }
    let mut chunked = false;
    for line in lines {
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("transfer-encoding:") && lower.contains("chunked") {
            chunked = true;
        }
    }
    let body = &bytes[index + 4..];
    let decoded = if chunked {
        decode_chunked(body)?
    } else {
        body.to_vec()
    };
    if decoded.len() > MAX_HTTP_RESPONSE {
        return Err("MCP HTTP 响应超过 2 MiB".into());
    }
    serde_json::from_slice(&decoded).map_err(|error| format!("MCP HTTP 响应不是 JSON：{error}"))
}

fn http_initialize(target: &McpTarget) -> Result<(), String> {
    let init = http_post(
        target,
        &json!({
            "jsonrpc":"2.0","id":1,"method":"initialize",
            "params":{"protocolVersion":MCP_PROTOCOL_VERSION,"capabilities":{},"clientInfo":{"name":"pm-studio-workbench","version":env!("CARGO_PKG_VERSION")}}
        }),
    )?;
    if init.get("error").is_some() {
        return Err(format!("MCP initialize 错误：{}", init["error"]));
    }
    let _ = http_post(
        target,
        &json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
    );
    Ok(())
}

fn http_request(target: &McpTarget, method: &str, params: Value) -> Result<Value, String> {
    http_initialize(target)?;
    let response = http_post(
        target,
        &json!({"jsonrpc":"2.0","id":2,"method":method,"params":params}),
    )?;
    if let Some(error) = response.get("error") {
        return Err(format!("MCP 错误：{error}"));
    }
    Ok(response.get("result").cloned().unwrap_or(Value::Null))
}

/// 懒启动并返回 tools/list 结果；refresh=true 时绕过内存缓存重新询问。
pub fn list_tools(target: &McpTarget, refresh: bool) -> Result<Value, String> {
    let cache_key = key(target);
    if !refresh {
        let state = pool().lock().unwrap_or_else(|error| error.into_inner());
        if let Some(tools) = state.tools.get(&cache_key) {
            return Ok(json!({"cached": true, "tools": tools}));
        }
    }
    let tools = if target.transport == "stdio" {
        let mut state = pool().lock().unwrap_or_else(|error| error.into_inner());
        let connection = get_stdio(&mut state, target)?;
        let result = connection.request("tools/list", json!({}), timeout(target))?;
        result.get("tools").cloned().unwrap_or(result)
    } else if target.transport == "http" {
        let result = http_request(target, "tools/list", json!({}))?;
        result.get("tools").cloned().unwrap_or(result)
    } else {
        return Err("未知 MCP transport".into());
    };
    let mut state = pool().lock().unwrap_or_else(|error| error.into_inner());
    state.tools.insert(cache_key, tools.clone());
    Ok(json!({"cached": false, "tools": tools}))
}

/// 通过标准 MCP tools/call 调用本插件的工具。
pub fn call_tool(target: &McpTarget, name: &str, arguments: Value) -> Result<Value, String> {
    let params = json!({"name": name, "arguments": arguments});
    if target.transport == "stdio" {
        let mut state = pool().lock().unwrap_or_else(|error| error.into_inner());
        let connection = get_stdio(&mut state, target)?;
        connection.request("tools/call", params, timeout(target))
    } else if target.transport == "http" {
        http_request(target, "tools/call", params)
    } else {
        Err("未知 MCP transport".into())
    }
}

/// 仅供测试与诊断：当前池中活跃 stdio 数量。
pub fn pool_size() -> usize {
    pool()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clients
        .len()
}

/// `^http://(127.0.0.1|localhost):\d{1,5}(/.*)?$` 的严格实现。
/// 拒绝非回环主机、非 HTTP、认证信息 `@` 与任何控制字符。
pub fn validate_loopback_url(url: &str) -> Result<(), String> {
    if url.is_empty()
        || url.len() > 2048
        || url.contains('@')
        || url.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err("MCP HTTP URL 必须是回环 http 地址且不含认证信息".into());
    }
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| "MCP HTTP URL 只允许 http://".to_owned())?;
    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    let Some((host, port_text)) = authority.rsplit_once(':') else {
        return Err("MCP HTTP URL 必须带端口".into());
    };
    if host != "127.0.0.1" && host != "localhost" {
        return Err("MCP HTTP URL 主机必须是 127.0.0.1 或 localhost".into());
    }
    if port_text.is_empty()
        || port_text.len() > 5
        || !port_text.bytes().all(|b| b.is_ascii_digit())
        || port_text.parse::<u16>().unwrap_or(0) == 0
    {
        return Err("MCP HTTP URL 端口必须是 1 至 5 位数字".into());
    }
    if !path.is_empty() && !path.starts_with('/') {
        return Err("MCP HTTP URL 路径无效".into());
    }
    Ok(())
}

/// 兼容性辅助：URL 是否作为 manifest 的合法 loopback 地址。
pub fn is_loopback_url(url: &str) -> bool {
    validate_loopback_url(url).is_ok()
}

#[cfg(test)]
mod tests {
    use super::validate_loopback_url;

    #[test]
    fn loopback_url_validation_rejects_outer_hosts_and_userinfo() {
        assert!(validate_loopback_url("http://127.0.0.1:8123/mcp").is_ok());
        assert!(validate_loopback_url("http://localhost:9/x?y=1").is_ok());
        for url in [
            "https://127.0.0.1:8000/mcp",
            "http://example.com:80/mcp",
            "http://127.0.0.1.evil.com:80/mcp",
            "http://user@127.0.0.1:80/mcp",
            "http://127.0.0.1:80bad/mcp",
            "http://127.0.0.1/mcp",
            "http://[::1]:80/mcp",
            "http://127.0.0.1:80/a\nb",
        ] {
            assert!(validate_loopback_url(url).is_err(), "{url}");
        }
    }
}
