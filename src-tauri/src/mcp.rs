//! MCP 服务：让 AI agent 通过 HTTP 增删改查任务（可选，默认关闭）
//!
//! - 传输：MCP Streamable HTTP 的无状态子集。`POST /mcp` 收一条 JSON-RPC 消息，直接回 JSON；
//!   不提供 SSE 推送（GET 返回 405）
//! - 认证：`Authorization: Bearer <key>` 或 `X-API-Key: <key>`
//! - 访问控制：只接受白名单内的来源 IP（按 TCP 连接的对端地址判断，不信任 X-Forwarded-For）
//! - 与界面在同一进程、共用数据锁；改动后通知界面刷新
//! - 配置保存在数据目录的 mcp.json（含 API key，不要提交到 git）

use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde_json::{json, Map, Value};

use super::*;

pub const MCP_FILE: &str = "mcp.json";
pub const DEFAULT_PORT: u16 = 7711;
/// 请求体上限：attach_file 用 base64 上传文件（上限 MCP_FILE_MAX），要留出编码膨胀的余量
const MAX_BODY: u64 = 32 * 1024 * 1024;
/// agent 上传文件的大小上限（解码后）
const MCP_FILE_MAX: usize = 20 * 1024 * 1024;
/// read_note_file 直接返回给 agent 的图片大小上限
const MCP_IMAGE_MAX: u64 = 5 * 1024 * 1024;
/// 支持的协议版本，第一个为首选
const PROTOCOL_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
/// write_note 带的 base_version 与笔记当前版本对不上
const NOTE_CHANGED: &str = "The note changed since you read it (probably edited by the user). \
Call read_note again, merge your changes into the current content and retry with the new version; \
or use append_note to just add to it.";

const INSTRUCTIONS: &str = "tinyTD is the user's personal to-do list (plain todo.txt files). \
Call list_tasks first: every task has a short `id` (6 hex chars, e.g. `a3f9c2`) that you pass to the other tools. \
The id is stable: it does not change when the task is edited, reordered, completed or restored. \
The user copies ids from the app as `tinytd:a3f9c2` (sometimes followed by the task title); when you see that, \
it refers to a task here, and you can pass it to the tools as is. A word like `+Work` in the text is a project tag. \
Status is `todo`, `doing` (timer running) or `paused`; completed tasks are in the done list. \
Notes are Markdown. Keep task text short, one line. \
Files and images are stored with a note and linked where they belong in the text: `[original name](<key>/<file>)` \
or `![](<key>/<file>)`. Keep those links when you rewrite a note with write_note, otherwise the files are deleted. \
To add to a note, prefer append_note (it adds a dated section at the end and never overwrites the user's edits); \
when you do rewrite it with write_note, pass the `version` you got from read_note as `base_version`, \
so the write fails instead of overwriting changes the user made in the meantime. \
Use attach_file to add a file (text or base64) and read_note_file to read one listed in read_note's `files`. \
When you mention a task to the user, you can link it as tinytd://task/<id>: clicking the link opens the task in tinyTD. \
\n\nRecords (the archive) keep finished knowledge that is not a to-do: the summary of a work session, the findings of an \
investigation, a decision and its reasons, a hand-off, release notes. Put those in a record with archive_record; \
use append_note for progress on a task and add_task for things still to be done. \
Start a record's content with a one-sentence takeaway: it is the summary list_records shows. \
Before archiving, search list_records for a record on the same topic and extend it (append_note / write_note) instead of creating a duplicate. \
Before starting work, search list_records (query, task_id or tag) to reuse what earlier sessions found. \
Records have ids like tasks; read_note, write_note, append_note, attach_file and read_note_file accept them. \
Link a record as tinytd://record/<id>.";

// ---------- 配置 ----------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct McpConfig {
    pub enabled: bool,
    /// 监听的 IP，如 `127.0.0.1`（仅本机）或 `0.0.0.0`（所有网卡）
    pub host: String,
    pub port: u16,
    /// API key；第一次启用时自动生成
    pub key: String,
    /// 允许访问的来源：IP 或网段（CIDR）；名单以外一律拒绝
    pub allowlist: Vec<String>,
}

impl Default for McpConfig {
    fn default() -> Self {
        McpConfig {
            enabled: false,
            host: "127.0.0.1".into(),
            port: DEFAULT_PORT,
            key: String::new(),
            allowlist: vec!["127.0.0.1".into(), "::1".into()],
        }
    }
}

pub fn load_config(dir: &Path) -> McpConfig {
    let mut c: McpConfig = fs::read_to_string(dir.join(MCP_FILE))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if !valid_key(&c.key) {
        c.key.clear();
    }
    if c.host.trim().parse::<IpAddr>().is_err() {
        c.host = McpConfig::default().host;
    }
    if c.port == 0 {
        c.port = DEFAULT_PORT;
    }
    c.allowlist.retain(|e| parse_net(e).is_some());
    c
}

pub fn save_config(dir: &Path, c: &McpConfig) -> R<()> {
    let json = serde_json::to_string_pretty(c).map_err(|e| format!("写入失败：{e}"))?;
    fs::write(dir.join(MCP_FILE), json).map_err(|e| format!("写入失败：{e}"))
}

/// 校验并规整来自界面的设置；白名单可用逗号、空白或换行分隔，重复的只留一个
pub fn checked(mut c: McpConfig) -> R<McpConfig> {
    c.host = c.host.trim().to_string();
    if c.host.parse::<IpAddr>().is_err() {
        return Err("监听地址无效，请填写 IP".into());
    }
    if c.port == 0 {
        return Err("端口无效".into());
    }
    let mut list: Vec<String> = Vec::new();
    for e in c
        .allowlist
        .iter()
        .flat_map(|s| s.split(|ch: char| ch == ',' || ch.is_whitespace()))
        .filter(|s| !s.is_empty())
    {
        if parse_net(e).is_none() {
            return Err(format!("白名单条目无效：{e}"));
        }
        if !list.iter().any(|x| x == e) {
            list.push(e.to_string());
        }
    }
    c.allowlist = list;
    Ok(c)
}

fn valid_key(k: &str) -> bool {
    (16..=256).contains(&k.len()) && k.bytes().all(|b| b.is_ascii_graphic())
}

pub fn new_key() -> String {
    let mut b = [0u8; 24];
    getrandom::fill(&mut b).expect("系统随机数不可用");
    let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("ttd_{hex}")
}

/// 常量时间比较，避免按响应时间逐字节猜 key
fn same_key(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

// ---------- IP 白名单 ----------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Net {
    addr: IpAddr,
    prefix: u8,
}

/// `1.2.3.4`、`192.168.1.0/24`、`::1`、`fd00::/8`
pub fn parse_net(s: &str) -> Option<Net> {
    let s = s.trim();
    let (a, p) = match s.split_once('/') {
        Some((a, p)) => (a, Some(p.parse::<u8>().ok()?)),
        None => (s, None),
    };
    let mut addr: IpAddr = a.parse().ok()?;
    if p.is_none() {
        addr = addr.to_canonical();
    }
    let max = if addr.is_ipv4() { 32 } else { 128 };
    let prefix = p.unwrap_or(max);
    (prefix <= max).then_some(Net { addr, prefix })
}

impl Net {
    fn contains(&self, ip: IpAddr) -> bool {
        match (self.addr, ip.to_canonical()) {
            (IpAddr::V4(n), IpAddr::V4(i)) => {
                let mask = u32::MAX.checked_shl(32 - u32::from(self.prefix)).unwrap_or(0);
                u32::from(n) & mask == u32::from(i) & mask
            }
            (IpAddr::V6(n), IpAddr::V6(i)) => {
                let mask = u128::MAX.checked_shl(128 - u32::from(self.prefix)).unwrap_or(0);
                u128::from(n) & mask == u128::from(i) & mask
            }
            _ => false,
        }
    }
}

fn allowed(list: &[Net], ip: IpAddr) -> bool {
    list.iter().any(|n| n.contains(ip))
}

// ---------- 服务 ----------

/// 一次工具调用对界面的影响
#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct Effects {
    /// 任务列表有变化
    pub changed: bool,
    /// 正文被改写的笔记
    pub notes: Vec<String>,
    /// 随任务一起删掉的笔记
    pub deleted: Vec<String>,
}

/// 服务运行所需：数据目录、与界面共用的数据锁、改动后的通知
pub struct Ctx {
    pub dir: PathBuf,
    pub lock: Arc<Mutex<()>>,
    pub notify: Box<dyn Fn(&Effects) + Send + Sync>,
}

#[derive(Debug, Clone, Serialize)]
pub struct McpStatus {
    pub running: bool,
    /// 本机访问用的地址
    pub url: Option<String>,
    pub error: Option<String>,
}

pub struct Service {
    pub config: McpConfig,
    ctx: Arc<Ctx>,
    running: Option<Running>,
    error: Option<String>,
}

impl Service {
    pub fn new(config: McpConfig, ctx: Arc<Ctx>) -> Self {
        Service { config, ctx, running: None, error: None }
    }

    pub fn status(&self) -> McpStatus {
        McpStatus {
            running: self.running.is_some(),
            url: self.running.as_ref().map(|r| local_url(r.addr)),
            error: self.error.clone(),
        }
    }

    /// 按当前配置停止 / （重新）启动；启用时还没有 key 就生成一个并保存
    pub fn apply(&mut self) {
        if let Some(r) = self.running.take() {
            r.stop();
        }
        self.error = None;
        if !self.config.enabled {
            return;
        }
        if self.config.key.is_empty() {
            self.config.key = new_key();
            if let Err(e) = save_config(&self.ctx.dir, &self.config) {
                self.error = Some(e);
                return;
            }
        }
        match start(&self.config, self.ctx.clone()) {
            Ok(r) => self.running = Some(r),
            Err(e) => self.error = Some(e),
        }
    }
}

fn local_url(addr: SocketAddr) -> String {
    let ip = match addr.ip() {
        IpAddr::V4(ip) if ip.is_unspecified() => IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(ip) if ip.is_unspecified() => IpAddr::V6(Ipv6Addr::LOCALHOST),
        ip => ip,
    };
    format!("http://{}/mcp", SocketAddr::new(ip, addr.port()))
}

struct Guard {
    key: String,
    allow: Vec<Net>,
}

struct Running {
    server: Arc<tiny_http::Server>,
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
    addr: SocketAddr,
}

fn start(cfg: &McpConfig, ctx: Arc<Ctx>) -> R<Running> {
    let ip: IpAddr = cfg.host.parse().map_err(|_| "监听地址无效，请填写 IP".to_string())?;
    // 刚停掉的旧服务可能还没释放端口，稍等重试
    let mut tries = 0;
    let server = loop {
        match tiny_http::Server::http(SocketAddr::new(ip, cfg.port)) {
            Ok(s) => break Arc::new(s),
            Err(e) => {
                tries += 1;
                if tries >= 10 {
                    return Err(format!("MCP 服务启动失败：{e}"));
                }
                thread::sleep(Duration::from_millis(60));
            }
        }
    };
    let addr = server.server_addr().to_ip().unwrap_or(SocketAddr::new(ip, cfg.port));
    let guard = Arc::new(Guard {
        key: cfg.key.clone(),
        allow: cfg.allowlist.iter().filter_map(|e| parse_net(e)).collect(),
    });
    let stop = Arc::new(AtomicBool::new(false));
    let (srv, flag) = (server.clone(), stop.clone());
    let thread = thread::spawn(move || loop {
        match srv.recv() {
            Ok(req) if !flag.load(Ordering::SeqCst) => {
                let (ctx, guard) = (ctx.clone(), guard.clone());
                thread::spawn(move || handle(&ctx, &guard, req));
            }
            _ if flag.load(Ordering::SeqCst) => break,
            _ => {}
        }
    });
    Ok(Running { server, stop, thread, addr })
}

impl Running {
    fn stop(self) {
        let Running { server, stop, thread, addr } = self;
        stop.store(true, Ordering::SeqCst);
        server.unblock();
        let _ = thread.join();
        // 最后一个引用：tiny_http 关闭监听并连一下自己，唤醒它的 accept 线程
        drop(server);
        // 监听 0.0.0.0 / :: 时它连不上自己（Windows），改连回环地址，端口才会释放
        if addr.ip().is_unspecified() {
            let lo = if addr.is_ipv4() { IpAddr::V4(Ipv4Addr::LOCALHOST) } else { IpAddr::V6(Ipv6Addr::LOCALHOST) };
            let _ = TcpStream::connect_timeout(&SocketAddr::new(lo, addr.port()), Duration::from_millis(300));
        }
    }
}

fn header(name: &str, value: &str) -> tiny_http::Header {
    tiny_http::Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("合法的响应头")
}

fn reply_text(req: tiny_http::Request, code: u16, text: &str, extra: Option<tiny_http::Header>) {
    let mut res = tiny_http::Response::from_string(text)
        .with_status_code(code)
        .with_header(header("Content-Type", "text/plain; charset=utf-8"));
    if let Some(h) = extra {
        res = res.with_header(h);
    }
    let _ = req.respond(res);
}

fn reply_json(req: tiny_http::Request, code: u16, body: &Value) {
    let res = tiny_http::Response::from_string(body.to_string())
        .with_status_code(code)
        .with_header(header("Content-Type", "application/json"));
    let _ = req.respond(res);
}

fn handle(ctx: &Ctx, guard: &Guard, mut req: tiny_http::Request) {
    if !req.remote_addr().is_some_and(|a| allowed(&guard.allow, a.ip())) {
        return reply_text(req, 403, "Forbidden: IP not in allowlist", None);
    }
    let find = |name: &'static str| {
        req.headers()
            .iter()
            .find(|h| h.field.equiv(name))
            .map(|h| h.value.as_str().trim().to_string())
    };
    let token = find("Authorization")
        .and_then(|v| {
            let (scheme, rest) = v.split_once(' ')?;
            scheme.eq_ignore_ascii_case("bearer").then(|| rest.trim().to_string())
        })
        .or_else(|| find("X-API-Key"));
    let ok = !guard.key.is_empty()
        && token.is_some_and(|t| same_key(t.as_bytes(), guard.key.as_bytes()));
    if !ok {
        let challenge = header("WWW-Authenticate", "Bearer realm=\"tinyTD\"");
        return reply_text(req, 401, "Unauthorized: missing or invalid API key", Some(challenge));
    }
    let path = req.url().split('?').next().unwrap_or_default();
    if path.trim_end_matches('/') != "/mcp" {
        return reply_text(req, 404, "Not found: use /mcp", None);
    }
    if *req.method() != tiny_http::Method::Post {
        return reply_text(req, 405, "Method not allowed", Some(header("Allow", "POST")));
    }
    let mut body = Vec::new();
    if req.as_reader().take(MAX_BODY + 1).read_to_end(&mut body).is_err() {
        return reply_text(req, 400, "Bad request", None);
    }
    if body.len() as u64 > MAX_BODY {
        return reply_text(req, 413, "Request too large", None);
    }
    match serde_json::from_slice::<Value>(&body) {
        Err(_) => reply_json(req, 400, &rpc_error(Value::Null, -32700, "Parse error")),
        Ok(msg) => match dispatch(ctx, msg) {
            Some(out) => reply_json(req, 200, &out),
            None => {
                let _ = req.respond(tiny_http::Response::empty(202));
            }
        },
    }
}

// ---------- JSON-RPC ----------

fn rpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// 处理一条（或一批）JSON-RPC 消息；通知和客户端发来的响应不需要回复，返回 None
pub fn dispatch(ctx: &Ctx, msg: Value) -> Option<Value> {
    if let Value::Array(items) = msg {
        let out: Vec<Value> = items.into_iter().filter_map(|m| dispatch_one(ctx, m)).collect();
        return (!out.is_empty()).then_some(Value::Array(out));
    }
    dispatch_one(ctx, msg)
}

fn dispatch_one(ctx: &Ctx, msg: Value) -> Option<Value> {
    let Some(obj) = msg.as_object() else {
        return Some(rpc_error(Value::Null, -32600, "Invalid Request"));
    };
    let Some(method) = obj.get("method").and_then(Value::as_str) else {
        if obj.contains_key("result") || obj.contains_key("error") {
            return None;
        }
        return Some(rpc_error(obj.get("id").cloned().unwrap_or(Value::Null), -32600, "Invalid Request"));
    };
    let id = obj.get("id").cloned()?;
    let params = obj.get("params").cloned().unwrap_or(Value::Null);
    let result = match method {
        "initialize" => Ok(initialize(&params)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tool_defs() })),
        "tools/call" => call_tool(ctx, &params),
        _ => Err((-32601, format!("Method not found: {method}"))),
    };
    Some(match result {
        Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
        Err((code, message)) => rpc_error(id, code, &message),
    })
}

fn initialize(params: &Value) -> Value {
    let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or_default();
    let version = PROTOCOL_VERSIONS.iter().find(|v| **v == asked).unwrap_or(&PROTOCOL_VERSIONS[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": "tinyTD", "version": env!("CARGO_PKG_VERSION") },
        "instructions": INSTRUCTIONS,
    })
}

fn call_tool(ctx: &Ctx, params: &Value) -> Result<Value, (i64, String)> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or((-32602, "Missing tool name".to_string()))?;
    if !TOOL_NAMES.contains(&name) {
        return Err((-32602, format!("Unknown tool: {name}")));
    }
    let empty = Map::new();
    let args = params.get("arguments").and_then(Value::as_object).unwrap_or(&empty);
    let out = {
        let _g = ctx.lock.lock().map_err(|_| (-32603, "Internal lock error".to_string()))?;
        run_tool(&ctx.dir, name, args)
    };
    Ok(match out {
        Ok((mut value, fx)) => {
            if fx != Effects::default() {
                (ctx.notify)(&fx);
            }
            // read_note_file 读到的图片作为 image 内容块返回，不放进结构化结果
            let image = value.as_object_mut().and_then(|o| o.remove("image"));
            let mut content = vec![json!({ "type": "text", "text": serde_json::to_string_pretty(&value).unwrap_or_default() })];
            if let Some(img) = image {
                content.push(json!({ "type": "image", "data": img["data"], "mimeType": img["mimeType"] }));
            }
            json!({
                "content": content,
                "structuredContent": value,
                "isError": false,
            })
        }
        Err(e) => json!({ "content": [{ "type": "text", "text": e }], "isError": true }),
    })
}

// ---------- 工具 ----------

const TOOL_NAMES: &[&str] = &[
    "list_tasks",
    "add_task",
    "update_task",
    "set_task_status",
    "complete_task",
    "restore_task",
    "delete_task",
    "archive_task",
    "move_task",
    "read_note",
    "write_note",
    "append_note",
    "attach_file",
    "read_note_file",
    "archive_record",
    "list_records",
];

fn tool_defs() -> Value {
    let id = json!({
        "type": "string",
        "description": "Task id, e.g. a3f9c2, from list_tasks. The user refers to tasks as tinytd:a3f9c2 (or #a3f9c2); those forms are accepted as is."
    });
    let note_id = json!({
        "type": "string",
        "description": "Task id (from list_tasks) or record id (from list_records), e.g. a3f9c2; tinytd:a3f9c2 and #a3f9c2 are accepted as is."
    });
    let obj = |props: Value, required: &[&str]| json!({ "type": "object", "properties": props, "required": required });
    let write = |read_only: bool, destructive: bool| {
        json!({ "readOnlyHint": read_only, "destructiveHint": destructive, "openWorldHint": false })
    };
    json!([
        {
            "name": "list_tasks",
            "title": "List tasks",
            "description": "List the user's tinyTD to-do tasks in their order (in-progress and paused ones included), optionally the done list too. Returns ids (e.g. a3f9c2; the user writes them as tinytd:a3f9c2) for the other tools.",
            "inputSchema": obj(json!({
                "project": { "type": "string", "description": "Only tasks tagged +project (with or without the +)" },
                "include_done": { "type": "boolean", "description": "Also return completed tasks (default false)" }
            }), &[]),
            "annotations": write(true, false)
        },
        {
            "name": "add_task",
            "title": "Add task",
            "description": "Append a new to-do task. Text is a single short line; put +project anywhere in it to tag it.",
            "inputSchema": obj(json!({
                "text": { "type": "string", "description": "Task text" },
                "project": { "type": "string", "description": "Project tag to add if the text has none, e.g. Work" }
            }), &["text"]),
            "annotations": write(false, false)
        },
        {
            "name": "update_task",
            "title": "Edit task text",
            "description": "Replace the text of a to-do task. Returns the updated task (its id stays the same).",
            "inputSchema": obj(json!({ "id": id, "text": { "type": "string", "description": "New task text" } }), &["id", "text"]),
            "annotations": write(false, false)
        },
        {
            "name": "set_task_status",
            "title": "Start or pause task",
            "description": "Start (doing, starts the timer) or pause (paused, keeps the time spent) a to-do task.",
            "inputSchema": obj(json!({ "id": id, "status": { "type": "string", "enum": ["doing", "paused"] } }), &["id", "status"]),
            "annotations": write(false, false)
        },
        {
            "name": "complete_task",
            "title": "Complete task",
            "description": "Mark a to-do task as done; it moves to the done list with the time spent.",
            "inputSchema": obj(json!({ "id": id }), &["id"]),
            "annotations": write(false, false)
        },
        {
            "name": "restore_task",
            "title": "Restore task",
            "description": "Move a completed task back to the to-do list.",
            "inputSchema": obj(json!({ "id": id }), &["id"]),
            "annotations": write(false, false)
        },
        {
            "name": "delete_task",
            "title": "Delete task",
            "description": "Permanently delete a to-do or completed task together with its note.",
            "inputSchema": obj(json!({ "id": id }), &["id"]),
            "annotations": write(false, true)
        },
        {
            "name": "archive_task",
            "title": "Move task to archive",
            "description": "Move a to-do or completed task into the archive as a record, only when the user asks for it. It keeps the same id, its text as the title, and its note with files; the timer, time spent and completion time are dropped. Returns the record.",
            "inputSchema": obj(json!({ "id": id }), &["id"]),
            "annotations": write(false, false)
        },
        {
            "name": "move_task",
            "title": "Reorder task",
            "description": "Move a to-do task to a 0-based position in the to-do list (the `position` field of list_tasks).",
            "inputSchema": obj(json!({ "id": id, "position": { "type": "integer", "minimum": 0 } }), &["id", "position"]),
            "annotations": write(false, false)
        },
        {
            "name": "read_note",
            "title": "Read note",
            "description": "Read the Markdown note of a to-do or completed task, or the content of a record (empty if none), plus the files stored with it (`files`: file paths and sizes in bytes, as linked in the note) and its `version` (pass it to write_note as base_version).",
            "inputSchema": obj(json!({ "id": note_id }), &["id"]),
            "annotations": write(true, false)
        },
        {
            "name": "write_note",
            "title": "Write note",
            "description": "Replace the whole Markdown note of a task or the content of a record (read it first to keep existing content; to just add something, use append_note). Supports headings, nested lists, task lists `- [ ]`, tables, quotes, bold, italic, strikethrough, code, links, images `![](<key>/<file>)` and file links `[name](<key>/<file>)`; keep the existing file and image links where they are, files no longer linked are deleted. Empty content deletes the note. Pass base_version (from read_note) to fail instead of overwriting changes made since you read it.",
            "inputSchema": obj(json!({
                "id": note_id,
                "content": { "type": "string" },
                "base_version": { "type": "string", "description": "The `version` returned by read_note; the write fails if the note changed since then" }
            }), &["id", "content"]),
            "annotations": write(false, true)
        },
        {
            "name": "append_note",
            "title": "Append to note",
            "description": "Add Markdown to the end of a task's note or a record (creating the note if needed) without touching the existing content. By default the text is preceded by a `### 🤖 <date time>` divider so the user can see what you added and when.",
            "inputSchema": obj(json!({
                "id": note_id,
                "content": { "type": "string", "description": "Markdown to append" },
                "stamp": { "type": "boolean", "description": "Precede it with a dated divider (default true)" }
            }), &["id", "content"]),
            "annotations": write(false, false)
        },
        {
            "name": "attach_file",
            "title": "Attach file to note",
            "description": "Store a copy of a file (a Markdown doc, log, screenshot, PDF ...) with the note of a task or record, max 20 MB. Pass `text` for text files or `base64` for binary ones. By default a link to it is appended to the end of the note; set append=false and put the returned `markdown` where it belongs with write_note instead.",
            "inputSchema": obj(json!({
                "id": note_id,
                "name": { "type": "string", "description": "Original file name with extension, e.g. design.md or crash.png; shown in the note" },
                "text": { "type": "string", "description": "File content as UTF-8 text" },
                "base64": { "type": "string", "description": "File content, base64-encoded" },
                "append": { "type": "boolean", "description": "Append the link to the end of the note (default true)" }
            }), &["id", "name"]),
            "annotations": write(false, false)
        },
        {
            "name": "read_note_file",
            "title": "Read note file",
            "description": "Read a file stored with the note of a task or record: text files are returned as text (first 1 MB), images (up to 5 MB) as image content; other binary files only report their size.",
            "inputSchema": obj(json!({
                "id": note_id,
                "file": { "type": "string", "description": "File path from read_note's `files` or the note link, e.g. mi2x8k0a/design.md" }
            }), &["id", "file"]),
            "annotations": write(true, false)
        },
        {
            "name": "archive_record",
            "title": "Archive a record",
            "description": "Save finished knowledge that is not a to-do as a record in the user's archive: a work-session summary, investigation findings, a decision and its reasons, a hand-off. Search list_records first and extend an existing record on the same topic (append_note / write_note) rather than creating a duplicate. Returns the record id, usable with read_note, write_note, append_note, attach_file and read_note_file.",
            "inputSchema": obj(json!({
                "title": { "type": "string", "description": "Short one-line title, e.g. Payment callback: root cause of duplicate refunds" },
                "content": { "type": "string", "description": "Markdown. Start with a one-sentence takeaway (shown as the summary in list_records), then the details: context, what was done, conclusions and reasons, open questions, links." },
                "task_ids": { "type": "array", "items": { "type": "string" }, "description": "Ids of related to-do or completed tasks" },
                "tags": { "type": "array", "items": { "type": "string" }, "description": "Tags, e.g. [\"Work\", \"payments\"]; added to the title as +tag like task projects" }
            }), &["title", "content"]),
            "annotations": write(false, false)
        },
        {
            "name": "list_records",
            "title": "Search records",
            "description": "Search the user's archive of records (summaries, findings, decisions), newest first. Returns ids, titles, tags, related task ids, dates and a one-line summary (plus a matching line for a query); read the full content with read_note.",
            "inputSchema": obj(json!({
                "query": { "type": "string", "description": "Words that must all appear in the title or content (case-insensitive)" },
                "task_id": { "type": "string", "description": "Only records related to this task" },
                "tag": { "type": "string", "description": "Only records tagged +tag (with or without the +)" },
                "since": { "type": "string", "description": "Only records created on or after this date, e.g. 2026-12-01" },
                "limit": { "type": "integer", "minimum": 1, "maximum": 100, "description": "Max records to return (default 20)" }
            }), &[]),
            "annotations": write(true, false)
        }
    ])
}

fn task_json(t: &Task) -> Value {
    let status = if t.doing.is_some() {
        "doing"
    } else if t.spent.is_some() {
        "paused"
    } else {
        "todo"
    };
    let mut v = json!({
        "id": t.uid,
        "position": t.id,
        "text": t.text,
        "status": status,
        "projects": t.projects,
        "created": t.created,
        "has_note": t.has_note,
    });
    if let Some(m) = &t.modified {
        v["modified"] = json!(m);
    }
    if let Some(d) = &t.doing {
        v["started"] = json!(d);
    }
    if status != "todo" {
        let running = t.doing.as_deref().map_or(0, |d| minutes_between(d, &now_ts()));
        v["spent_minutes"] = json!(t.spent.unwrap_or(0) + running);
    }
    v
}

fn done_json(t: &DoneTask) -> Value {
    let mut v = json!({
        "id": t.uid,
        "text": t.text,
        "status": "done",
        "projects": t.projects,
        "created": t.created,
        "completed": t.completed,
        "has_note": t.has_note,
    });
    if let Some(m) = &t.modified {
        v["modified"] = json!(m);
    }
    if let Some(s) = t.spent {
        v["spent_minutes"] = json!(s);
    }
    v
}

fn not_found(id: &str) -> String {
    format!("Task not found: {id}. Call list_tasks (with include_done) to see current ids.")
}

fn find_todo(dir: &Path, id: &str) -> R<Task> {
    let id = normalize_task_id(id);
    load_tasks(dir).into_iter().find(|t| t.uid == id).ok_or_else(|| not_found(&id))
}

fn find_done(dir: &Path, id: &str) -> R<DoneTask> {
    let id = normalize_task_id(id);
    load_done(dir).into_iter().find(|t| t.uid == id).ok_or_else(|| not_found(&id))
}

/// 在待办和已完成里找任务 -> (是否已完成, 行号, 笔记编号)
fn find_any(dir: &Path, id: &str) -> R<(bool, usize, Option<String>)> {
    if let Ok(t) = find_todo(dir, id) {
        return Ok((false, t.id, t.note));
    }
    find_done(dir, id).map(|t| (true, t.id, t.note))
}

/// 笔记的主人：任务（是否已完成, 行号）或归档（行号）
enum Owner {
    Task(bool, usize),
    Record(usize),
}

/// 按 ID 在任务和归档里找笔记 -> (主人, 笔记编号)
fn find_owner(dir: &Path, id: &str) -> R<(Owner, Option<String>)> {
    if let Ok((done, line, key)) = find_any(dir, id) {
        return Ok((Owner::Task(done, line), key));
    }
    let id = normalize_task_id(id);
    match load_records(dir).into_iter().find(|r| r.uid == id) {
        Some(r) => Ok((Owner::Record(r.id), r.note)),
        None => Err(format!(
            "Task or record not found: {id}. Call list_tasks (with include_done) or list_records to see current ids."
        )),
    }
}

/// 笔记编号；还没有就分配一个
fn owner_key(dir: &Path, owner: &Owner, key: Option<String>) -> R<String> {
    match (key, owner) {
        (Some(k), _) => Ok(k),
        (None, Owner::Task(done, line)) => note_key_at(dir, *done, *line),
        (None, Owner::Record(line)) => record_note_key_at(dir, *line),
    }
}

fn record_json(r: &Record) -> Value {
    let mut v = json!({
        "id": r.uid,
        "title": r.text,
        "tags": r.projects,
        "tasks": r.tasks,
        "created": r.created,
        "summary": r.note_summary,
    });
    if let Some(m) = &r.modified {
        v["modified"] = json!(m);
    }
    v
}

/// 字符串数组参数；没给时为空
fn arg_list(args: &Map<String, Value>, k: &str) -> R<Vec<String>> {
    match args.get(k) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(a)) => a
            .iter()
            .map(|v| v.as_str().map(str::to_string).ok_or_else(|| format!("Invalid argument: {k} must be a list of strings")))
            .collect(),
        Some(_) => Err(format!("Invalid argument: {k} must be a list of strings")),
    }
}

/// 标题里补上 `+tag`（已有的不重复加）
fn with_tags(mut title: String, tags: &[String]) -> R<String> {
    for tag in tags {
        let p = tag.trim().trim_start_matches('+');
        if p.is_empty() {
            continue;
        }
        if projects_of(&format!("+{p}")) != [p.to_string()] {
            return Err(format!("Invalid tag: {p}"));
        }
        if !projects_of(&title).iter().any(|x| x == p) {
            title = format!("{title} +{p}");
        }
    }
    Ok(title)
}

/// 规整并核对关联的任务 ID（须是现有的待办或已完成任务），去重
fn task_refs(dir: &Path, ids: &[String]) -> R<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for raw in ids {
        let id = normalize_task_id(raw);
        find_any(dir, &id)?;
        if !out.contains(&id) {
            out.push(id);
        }
    }
    Ok(out)
}

/// 正文里含查询词最多的一行（同样多取靠前的；去掉 Markdown 标记，截短），给 agent 判断是否值得读全文
fn match_line(content: &str, terms: &[String]) -> Option<String> {
    let mut best: Option<(usize, &str)> = None;
    for l in content.lines() {
        let lower = l.to_lowercase();
        let n = terms.iter().filter(|t| lower.contains(t.as_str())).count();
        if n > 0 && best.map_or(true, |(b, _)| n > b) {
            best = Some((n, l));
        }
    }
    let text = plain_md(best?.1);
    let mut out: String = text.chars().take(200).collect();
    if text.chars().count() > 200 {
        out.push('…');
    }
    (!out.is_empty()).then_some(out)
}

fn arg_str<'a>(args: &'a Map<String, Value>, k: &str) -> R<&'a str> {
    args.get(k)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("Missing or invalid argument: {k}"))
}

fn changed() -> Effects {
    Effects { changed: true, ..Effects::default() }
}

fn files_json(dir: &Path, key: &str) -> Vec<Value> {
    note_files(dir, key)
        .into_iter()
        .map(|(name, size)| json!({ "file": format!("{key}/{name}"), "size": size }))
        .collect()
}

/// 笔记里引用文件的 Markdown：图片 `![](rel)`，其他 `[原文件名](rel)`（转义方式与前端 md.js 一致）
fn file_link(name: &str, rel: &str) -> String {
    if is_image_name(rel.rsplit('/').next().unwrap_or_default()) {
        return format!("![]({rel})");
    }
    let mut label = String::new();
    for c in name.rsplit(['/', '\\']).next().unwrap_or_default().trim().chars() {
        if c.is_control() {
            continue;
        }
        if matches!(c, '\\' | '`' | '*' | '~' | '[' | ']') {
            label.push('\\');
        }
        label.push(c);
    }
    if label.is_empty() {
        label = rel.rsplit('/').next().unwrap_or_default().to_string();
    }
    format!("[{label}]({rel})")
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, &b)| n | u32::from(b) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// 解码 base64（也接受 URL 安全字母表、省略的 `=`、空白和 `data:...;base64,` 前缀）
fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let s = s.split_once(";base64,").map_or(s, |(_, b)| b);
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            c if c.is_ascii_whitespace() => continue,
            _ => return None,
        };
        acc = acc << 6 | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// 执行工具；调用方须已持有数据锁
fn run_tool(dir: &Path, name: &str, args: &Map<String, Value>) -> R<(Value, Effects)> {
    ensure_ids(dir)?;
    match name {
        "list_tasks" => {
            let project = args
                .get("project")
                .and_then(Value::as_str)
                .map(|p| p.trim().trim_start_matches('+'))
                .filter(|p| !p.is_empty());
            let keep = |ps: &Vec<String>| project.map_or(true, |p| ps.iter().any(|x| x == p));
            let tasks: Vec<Value> = load_tasks(dir).iter().filter(|t| keep(&t.projects)).map(task_json).collect();
            let mut out = json!({ "tasks": tasks });
            if args.get("include_done").and_then(Value::as_bool).unwrap_or(false) {
                let done: Vec<Value> = load_done(dir).iter().filter(|t| keep(&t.projects)).map(done_json).collect();
                out["done"] = json!(done);
            }
            Ok((out, Effects::default()))
        }
        "add_task" => {
            let mut text = clean_text(arg_str(args, "text")?)?;
            if let Some(p) = args.get("project").and_then(Value::as_str) {
                let p = p.trim().trim_start_matches('+');
                if !p.is_empty() {
                    if projects_of(&format!("+{p}")) != [p.to_string()] {
                        return Err(format!("Invalid project name: {p}"));
                    }
                    if !projects_of(&text).iter().any(|x| x == p) {
                        text = format!("{text} +{p}");
                    }
                }
            }
            let t = add_task_at(dir, &text)?;
            Ok((json!({ "task": task_json(&t) }), changed()))
        }
        "update_task" => {
            let t = find_todo(dir, arg_str(args, "id")?)?;
            update_task_at(dir, t.id, arg_str(args, "text")?)?;
            let t = load_tasks(dir).into_iter().nth(t.id).ok_or(NOT_FOUND)?;
            Ok((json!({ "task": task_json(&t) }), changed()))
        }
        "set_task_status" => {
            let status = arg_str(args, "status")?;
            if !matches!(status, "doing" | "paused") {
                return Err("status must be \"doing\" or \"paused\"".into());
            }
            let t = find_todo(dir, arg_str(args, "id")?)?;
            set_status_at(dir, t.id, status)?;
            let t = load_tasks(dir).into_iter().nth(t.id).ok_or(NOT_FOUND)?;
            Ok((json!({ "task": task_json(&t) }), changed()))
        }
        "complete_task" => {
            let t = find_todo(dir, arg_str(args, "id")?)?;
            complete_task_at(dir, t.id)?;
            let d = load_done(dir).pop().ok_or(NOT_FOUND)?;
            Ok((json!({ "task": done_json(&d) }), changed()))
        }
        "restore_task" => {
            let d = find_done(dir, arg_str(args, "id")?)?;
            restore_task_at(dir, d.id)?;
            let t = load_tasks(dir).pop().ok_or(NOT_FOUND)?;
            Ok((json!({ "task": task_json(&t) }), changed()))
        }
        "delete_task" => {
            let id = normalize_task_id(arg_str(args, "id")?);
            let (done, line, _) = find_any(dir, &id)?;
            let key = if done { delete_done_at(dir, line)? } else { remove_task_at(dir, line)? };
            let fx = Effects { changed: true, deleted: key.into_iter().collect(), ..Effects::default() };
            Ok((json!({ "deleted": id }), fx))
        }
        "archive_task" => {
            let (done, line, _) = find_any(dir, arg_str(args, "id")?)?;
            let r = archive_task_at(dir, done, line)?;
            Ok((json!({ "record": record_json(&r) }), changed()))
        }
        "move_task" => {
            let t = find_todo(dir, arg_str(args, "id")?)?;
            let position = args
                .get("position")
                .and_then(Value::as_u64)
                .ok_or("Missing or invalid argument: position")?;
            let len = read_lines(&dir.join(TODO_FILE)).len();
            let pos = usize::try_from(position).unwrap_or(usize::MAX).min(len.saturating_sub(1));
            let to = if pos <= t.id { pos } else { pos + 1 };
            move_task_at(dir, t.id, to)?;
            Ok((json!({ "id": t.uid, "position": pos }), changed()))
        }
        "read_note" => {
            let id = normalize_task_id(arg_str(args, "id")?);
            let (_, key) = find_owner(dir, &id)?;
            let (note, files) = match key {
                Some(k) => (read_note_at(dir, &k)?, files_json(dir, &k)),
                None => (String::new(), Vec::new()),
            };
            let version = note_version(&note);
            Ok((json!({ "id": id, "note": note, "version": version, "files": files }), Effects::default()))
        }
        "write_note" => {
            let id = normalize_task_id(arg_str(args, "id")?);
            let content = arg_str(args, "content")?;
            let base = args.get("base_version").and_then(Value::as_str);
            let (owner, key) = find_owner(dir, &id)?;
            if key.is_none() && content.trim().is_empty() {
                return Ok((json!({ "id": id, "has_note": false, "version": "" }), Effects::default()));
            }
            if key.is_none() && base.is_some_and(|b| !b.is_empty()) {
                return Err(NOTE_CHANGED.into());
            }
            let key = owner_key(dir, &owner, key)?;
            let (_, version) = write_note_at(dir, &key, content, false, base).map_err(|e| {
                if e == NOTE_CONFLICT { NOTE_CHANGED.to_string() } else { e }
            })?;
            let fx = Effects { changed: true, notes: vec![key], ..Effects::default() };
            Ok((json!({ "id": id, "has_note": !content.trim().is_empty(), "version": version }), fx))
        }
        "append_note" => {
            let id = normalize_task_id(arg_str(args, "id")?);
            let content = arg_str(args, "content")?;
            if content.trim().is_empty() {
                return Err("Nothing to append: content is empty".into());
            }
            let stamp = args.get("stamp").and_then(Value::as_bool).unwrap_or(true);
            let (owner, key) = find_owner(dir, &id)?;
            let key = owner_key(dir, &owner, key)?;
            let version = append_note_at(dir, &key, content, stamp)?;
            let fx = Effects { changed: true, notes: vec![key], ..Effects::default() };
            Ok((json!({ "id": id, "version": version }), fx))
        }
        "attach_file" => {
            let id = normalize_task_id(arg_str(args, "id")?);
            let name = arg_str(args, "name")?.trim();
            let bytes = match (args.get("text").and_then(Value::as_str), args.get("base64").and_then(Value::as_str)) {
                (Some(t), None) => t.as_bytes().to_vec(),
                (None, Some(b)) => base64_decode(b).ok_or("Invalid base64 content")?,
                _ => return Err("Pass exactly one of text or base64".into()),
            };
            if bytes.len() > MCP_FILE_MAX {
                return Err("File too large (max 20 MB)".into());
            }
            let (owner, key) = find_owner(dir, &id)?;
            let key = owner_key(dir, &owner, key)?;
            let rel = save_note_file_at(dir, &key, name, &bytes)?;
            let markdown = file_link(name, &rel);
            let append = args.get("append").and_then(Value::as_bool).unwrap_or(true);
            if append {
                let note = read_note_at(dir, &key)?;
                let note = note.trim_end();
                let content = if note.is_empty() { markdown.clone() } else { format!("{note}\n{markdown}") };
                write_note_at(dir, &key, &content, false, None)?;
            }
            let fx = Effects { changed: true, notes: vec![key], ..Effects::default() };
            Ok((json!({ "id": id, "file": rel, "markdown": markdown, "appended": append }), fx))
        }
        "read_note_file" => {
            let id = normalize_task_id(arg_str(args, "id")?);
            let (_, key) = find_owner(dir, &id)?;
            let file = arg_str(args, "file")?.trim();
            // 也接受整条 Markdown 链接，如 [design.md](mi2x8k0a/design.md)
            let file = file.rsplit_once('(').map_or(file, |(_, r)| r.trim_end_matches(')'));
            let name = file.rsplit('/').next().unwrap_or_default();
            let key = key.ok_or_else(|| format!("{id} has no note"))?;
            let missing = || format!("File not found in this note: {file}. Call read_note to see its files.");
            if file.contains('/') && file.rsplit_once('/').map(|(k, _)| k) != Some(key.as_str()) {
                return Err(missing());
            }
            let rel = format!("{key}/{name}");
            let path = note_file_path(dir, &rel).filter(|p| p.is_file()).ok_or_else(missing)?;
            let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let mut out = json!({ "id": id, "file": rel, "size": size });
            if is_image_name(name) {
                if size > MCP_IMAGE_MAX {
                    out["note"] = json!("Image too large to return (max 5 MB)");
                } else {
                    let bytes = fs::read(&path).map_err(|e| format!("Read failed: {e}"))?;
                    out["image"] = json!({ "data": base64_encode(&bytes), "mimeType": image_mime(name) });
                }
            } else {
                match read_text_file(&path) {
                    Ok((text, truncated)) => {
                        out["text"] = json!(text);
                        out["truncated"] = json!(truncated);
                    }
                    Err(_) => out["note"] = json!("Binary file; only text files and images can be read"),
                }
            }
            Ok((out, Effects::default()))
        }
        "archive_record" => {
            let content = arg_str(args, "content")?;
            if content.trim().is_empty() {
                return Err("content is empty: put the summary in content".into());
            }
            let title = with_tags(clean_text(arg_str(args, "title")?)?, &arg_list(args, "tags")?)?;
            let tasks = task_refs(dir, &arg_list(args, "task_ids")?)?;
            let r = add_record_at(dir, &title, content, &tasks)?;
            let version = note_version(&read_note_at(dir, r.note.as_deref().unwrap_or_default())?);
            let fx = Effects { changed: true, notes: r.note.clone().into_iter().collect(), ..Effects::default() };
            Ok((json!({ "record": record_json(&r), "version": version, "link": format!("tinytd://record/{}", r.uid) }), fx))
        }
        "list_records" => {
            let terms: Vec<String> = args
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .split_whitespace()
                .map(str::to_lowercase)
                .collect();
            let task = args.get("task_id").and_then(Value::as_str).map(normalize_task_id).filter(|t| !t.is_empty());
            let tag = args
                .get("tag")
                .and_then(Value::as_str)
                .map(|p| p.trim().trim_start_matches('+'))
                .filter(|p| !p.is_empty());
            let since = args.get("since").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
            if since.is_some_and(|s| !looks_like_ts(s)) {
                return Err("since must be a date like 2026-12-01".into());
            }
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(20).clamp(1, 100) as usize;
            let mut found: Vec<Value> = Vec::new();
            let mut total = 0;
            for r in load_records(dir).iter().rev() {
                if task.as_ref().is_some_and(|t| !r.tasks.contains(t))
                    || tag.is_some_and(|p| !r.projects.iter().any(|x| x == p))
                    || since.is_some_and(|s| r.created.as_str() < s)
                {
                    continue;
                }
                let content = match (&r.note, terms.is_empty()) {
                    (Some(k), false) => read_note_at(dir, k)?,
                    _ => String::new(),
                };
                let hay = format!("{}\n{}", r.text, content).to_lowercase();
                if !terms.iter().all(|t| hay.contains(t.as_str())) {
                    continue;
                }
                total += 1;
                if found.len() < limit {
                    let mut v = record_json(r);
                    if let Some(m) = match_line(&content, &terms) {
                        v["match"] = json!(m);
                    }
                    found.push(v);
                }
            }
            Ok((json!({ "records": found, "total": total }), Effects::default()))
        }
        _ => Err(format!("Unknown tool: {name}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn test_ctx(name: &str) -> Ctx {
        let dir = std::env::temp_dir().join(format!("tinytd-mcp-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Ctx { dir, lock: Arc::new(Mutex::new(())), notify: Box::new(|_| {}) }
    }

    fn call(ctx: &Ctx, name: &str, args: Value) -> Value {
        let msg = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": args } });
        dispatch(ctx, msg).unwrap()["result"].clone()
    }

    fn ok(ctx: &Ctx, name: &str, args: Value) -> Value {
        let r = call(ctx, name, args);
        assert_eq!(r["isError"], false, "{name}: {r}");
        r["structuredContent"].clone()
    }

    #[test]
    fn allowlist_matching() {
        let list: Vec<Net> = ["127.0.0.1", "192.168.1.0/24", "fd00::/8"].iter().filter_map(|s| parse_net(s)).collect();
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        assert!(allowed(&list, ip("127.0.0.1")));
        assert!(allowed(&list, ip("::ffff:127.0.0.1")), "双栈监听时的 IPv4 映射地址");
        assert!(allowed(&list, ip("192.168.1.200")));
        assert!(!allowed(&list, ip("192.168.2.1")));
        assert!(allowed(&list, ip("fd12::1")));
        assert!(!allowed(&list, ip("::1")));
        assert!(!allowed(&[], ip("127.0.0.1")), "空名单拒绝所有请求");
        let any = [parse_net("0.0.0.0/0").unwrap()];
        assert!(allowed(&any, ip("8.8.8.8")));
        for bad in ["", "abc", "10.0.0.0/33", "10.0.0.0/", "::/129", "1.2.3.4/x"] {
            assert!(parse_net(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn config_checked() {
        let c = checked(McpConfig {
            host: " 0.0.0.0 ".into(),
            allowlist: vec!["127.0.0.1, 10.0.0.0/8\n127.0.0.1".into(), "  ".into()],
            ..McpConfig::default()
        })
        .unwrap();
        assert_eq!(c.host, "0.0.0.0");
        assert_eq!(c.allowlist, ["127.0.0.1", "10.0.0.0/8"]);
        assert!(checked(McpConfig { host: "localhost".into(), ..McpConfig::default() }).is_err());
        assert!(checked(McpConfig { port: 0, ..McpConfig::default() }).is_err());
        let bad = checked(McpConfig { allowlist: vec!["10.0.0.1/40".into()], ..McpConfig::default() });
        assert_eq!(bad.unwrap_err(), "白名单条目无效：10.0.0.1/40");
        assert!(!McpConfig::default().enabled, "默认关闭");
        assert!(valid_key(&new_key()) && new_key() != new_key());
    }

    #[test]
    fn protocol_basics() {
        let ctx = test_ctx("rpc");
        let init = |v: &str| {
            let msg = json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": { "protocolVersion": v } });
            dispatch(&ctx, msg).unwrap()["result"]["protocolVersion"].clone()
        };
        assert_eq!(init("2025-06-18"), "2025-06-18");
        assert_eq!(init("1999-01-01"), PROTOCOL_VERSIONS[0]);
        assert!(dispatch(&ctx, json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
        let tools = dispatch(&ctx, json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" })).unwrap();
        let names: Vec<&str> = tools["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(names, TOOL_NAMES);
        let unknown = dispatch(&ctx, json!({ "jsonrpc": "2.0", "id": 3, "method": "nope" })).unwrap();
        assert_eq!(unknown["error"]["code"], -32601);
        let bad_tool = json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": "rm_rf" } });
        assert_eq!(dispatch(&ctx, bad_tool).unwrap()["error"]["code"], -32602);
        let _ = fs::remove_dir_all(&ctx.dir);
    }

    #[test]
    fn task_lifecycle() {
        let ctx = test_ctx("tools");
        let a = ok(&ctx, "add_task", json!({ "text": "write\nreport", "project": "+Work" }))["task"].clone();
        assert_eq!(a["text"], "write report +Work", "换行会破坏 todo.txt，必须去掉");
        assert_eq!(a["projects"], json!(["Work"]));
        ok(&ctx, "add_task", json!({ "text": "buy milk" }));

        let listed = ok(&ctx, "list_tasks", json!({ "project": "Work" }));
        assert_eq!(listed["tasks"].as_array().unwrap().len(), 1);
        let id = listed["tasks"][0]["id"].as_str().unwrap().to_string();

        let u = ok(&ctx, "update_task", json!({ "id": id, "text": "write weekly report +Work" }))["task"].clone();
        assert_eq!(u["id"], id.as_str(), "改文本不改 ID");
        let id2 = format!("tinytd:{} write weekly report", id.to_uppercase());
        assert_eq!(ok(&ctx, "list_tasks", json!({}))["tasks"][0]["text"], "write weekly report +Work");
        assert_eq!(call(&ctx, "update_task", json!({ "id": "000000", "text": "x" }))["isError"], true);

        let s = ok(&ctx, "set_task_status", json!({ "id": id2, "status": "doing" }))["task"].clone();
        assert_eq!(s["status"], "doing");
        assert_eq!(call(&ctx, "set_task_status", json!({ "id": id2, "status": "done" }))["isError"], true);

        ok(&ctx, "write_note", json!({ "id": id2, "content": "# Plan\n- draft" }));
        let read = ok(&ctx, "read_note", json!({ "id": id2 }));
        assert_eq!(read["note"], "# Plan\n- draft\n");

        // base_version：读完之后笔记又被改过，写入失败；append_note 不受影响
        let v = read["version"].as_str().unwrap().to_string();
        let appended = ok(&ctx, "append_note", json!({ "id": id2, "content": "- next", "stamp": false }));
        let stale = call(&ctx, "write_note", json!({ "id": id2, "content": "# Plan", "base_version": v }));
        assert_eq!(stale["isError"], true);
        assert!(stale["content"][0]["text"].as_str().unwrap().contains("read_note again"));
        assert_eq!(ok(&ctx, "read_note", json!({ "id": id2 }))["note"], "# Plan\n- draft\n- next\n");
        let w = ok(&ctx, "write_note", json!({ "id": id2, "content": "# Plan\n- draft", "base_version": appended["version"] }));
        assert_eq!(w["version"], v, "内容回到原样，版本也一样");
        assert_eq!(call(&ctx, "append_note", json!({ "id": id2, "content": "  " }))["isError"], true);

        let moved = ok(&ctx, "move_task", json!({ "id": id2, "position": 5 }));
        assert_eq!(moved["position"], 1);
        assert_eq!(read_lines(&ctx.dir.join(TODO_FILE))[1].contains("weekly"), true);

        let d = ok(&ctx, "complete_task", json!({ "id": id2 }))["task"].clone();
        assert_eq!(d["status"], "done");
        assert_eq!(d["has_note"], true);
        let all = ok(&ctx, "list_tasks", json!({ "include_done": true }));
        assert_eq!(all["tasks"].as_array().unwrap().len(), 1);
        assert_eq!(all["done"][0]["id"], id.as_str(), "完成后 ID 不变");

        let r = ok(&ctx, "restore_task", json!({ "id": id2 }))["task"].clone();
        assert_eq!(r["status"], "todo");
        assert_eq!(r["id"], id.as_str(), "恢复后 ID 不变");
        let key = load_tasks(&ctx.dir).pop().unwrap().note.unwrap();
        assert!(notes_dir(&ctx.dir).join(format!("{key}.md")).is_file());
        ok(&ctx, "delete_task", json!({ "id": id2 }));
        assert!(!notes_dir(&ctx.dir).join(format!("{key}.md")).exists(), "笔记随任务删除");
        assert_eq!(load_tasks(&ctx.dir).len(), 1);
        let _ = fs::remove_dir_all(&ctx.dir);
    }

    #[test]
    fn note_files_via_tools() {
        let ctx = test_ctx("files");
        let id = ok(&ctx, "add_task", json!({ "text": "pay callback" }))["task"]["id"].as_str().unwrap().to_string();
        ok(&ctx, "write_note", json!({ "id": id, "content": "waiting on the API doc" }));
        let a = ok(&ctx, "attach_file", json!({ "id": id, "name": "退款 API [v2].md", "text": "# Refund\n" }));
        let rel = a["file"].as_str().unwrap().to_string();
        assert!(rel.ends_with("/api-v2.md"), "{rel}");
        assert_eq!(a["markdown"], format!("[退款 API \\[v2\\].md]({rel})"));
        let note = ok(&ctx, "read_note", json!({ "id": id }));
        assert_eq!(note["note"], format!("waiting on the API doc\n{}\n", a["markdown"].as_str().unwrap()), "默认追加到末尾");
        assert_eq!(note["files"], json!([{ "file": rel, "size": 9 }]));

        let png = [0x89u8, b'P', b'N', b'G', 0, 1, 2];
        let b = ok(&ctx, "attach_file", json!({ "id": id, "name": "shot.png", "base64": base64_encode(&png), "append": false }));
        assert_eq!(b["markdown"], format!("![]({})", b["file"].as_str().unwrap()));
        assert!(!ok(&ctx, "read_note", json!({ "id": id }))["note"].as_str().unwrap().contains("shot"), "append=false 不改正文");

        let t = ok(&ctx, "read_note_file", json!({ "id": id, "file": a["markdown"] }));
        assert_eq!((t["text"].as_str(), t["truncated"].as_bool()), (Some("# Refund\n"), Some(false)));
        let r = call(&ctx, "read_note_file", json!({ "id": id, "file": "shot.png" }));
        assert_eq!(r["content"][1]["type"], "image");
        assert_eq!(base64_decode(r["content"][1]["data"].as_str().unwrap()).unwrap(), png);
        assert!(r["structuredContent"].get("image").is_none());
        for bad in ["zzzz/api-v2.md", "../todo.txt", "nope.md"] {
            assert_eq!(call(&ctx, "read_note_file", json!({ "id": id, "file": bad }))["isError"], true, "{bad}");
        }
        assert_eq!(call(&ctx, "attach_file", json!({ "id": id, "name": "x", "text": "a", "base64": "YQ==" }))["isError"], true);
        assert_eq!(call(&ctx, "attach_file", json!({ "id": id, "name": "x", "base64": "@@" }))["isError"], true);

        // 没有笔记的任务：上传时自动建笔记
        let id2 = ok(&ctx, "add_task", json!({ "text": "other" }))["task"]["id"].as_str().unwrap().to_string();
        ok(&ctx, "attach_file", json!({ "id": id2, "name": "log.txt", "base64": "data:text/plain;base64,aGk" }));
        let n2 = ok(&ctx, "read_note", json!({ "id": id2 }));
        assert!(n2["note"].as_str().unwrap().starts_with("[log.txt]("));
        assert_eq!(n2["files"][0]["size"], 2);
        let _ = fs::remove_dir_all(&ctx.dir);
    }

    #[test]
    fn records_via_tools() {
        let ctx = test_ctx("records");
        let task = ok(&ctx, "add_task", json!({ "text": "pay callback" }))["task"]["id"].as_str().unwrap().to_string();
        let a = ok(&ctx, "archive_record", json!({
            "title": "Refund\nroot cause",
            "content": "Duplicate refunds come from retried callbacks.\n\n## Details\n- idempotency key missing",
            "task_ids": [format!("tinytd:{task}")],
            "tags": ["+payments", "Work"]
        }));
        let rec = a["record"].clone();
        let rid = rec["id"].as_str().unwrap().to_string();
        assert_ne!(rid, task, "归档与任务共用 ID 空间，不会重复");
        assert_eq!(rec["title"], "Refund root cause +payments +Work");
        assert_eq!(rec["tasks"], json!([task]));
        assert_eq!(rec["summary"], "Duplicate refunds come from retried callbacks.");
        assert_eq!(a["link"], format!("tinytd://record/{rid}"));
        assert!(load_tasks(&ctx.dir).iter().all(|t| t.uid != rid), "归档不进待办");

        for bad in [
            json!({ "title": "x", "content": "  " }),
            json!({ "title": "x", "content": "y", "task_ids": ["000000"] }),
            json!({ "title": "x", "content": "y", "tags": ["5%"] }),
        ] {
            assert_eq!(call(&ctx, "archive_record", bad.clone())["isError"], true, "{bad}");
        }
        ok(&ctx, "archive_record", json!({ "title": "Weekly sync", "content": "Nothing about refunds." }));

        // 笔记工具都认归档 ID
        let link = format!("tinytd://record/{rid}");
        let read = ok(&ctx, "read_note", json!({ "id": link }));
        assert!(read["note"].as_str().unwrap().contains("idempotency key"));
        assert_eq!(read["version"], a["version"]);
        ok(&ctx, "append_note", json!({ "id": rid, "content": "Fixed in PR 42", "stamp": false }));
        ok(&ctx, "attach_file", json!({ "id": rid, "name": "trace.log", "text": "boom" }));
        let note = ok(&ctx, "read_note", json!({ "id": rid }));
        let file = note["files"][0]["file"].as_str().unwrap().to_string();
        assert_eq!(ok(&ctx, "read_note_file", json!({ "id": rid, "file": file }))["text"], "boom");

        let all = ok(&ctx, "list_records", json!({}));
        assert_eq!(all["total"], 2);
        assert_eq!(all["records"][0]["title"], "Weekly sync", "新的在前");
        let q = ok(&ctx, "list_records", json!({ "query": "IDEMPOTENCY refund" }));
        assert_eq!(q["total"], 1, "所有词都要出现（标题或正文，不分大小写）");
        let q = ok(&ctx, "list_records", json!({ "query": "missing idempotency" }));
        assert_eq!(q["records"][0]["match"], "idempotency key missing", "返回含查询词最多的一行");
        assert_eq!(ok(&ctx, "list_records", json!({ "query": "PR 42" }))["total"], 1, "追加的内容也能搜到");
        assert_eq!(ok(&ctx, "list_records", json!({ "task_id": format!("#{task}") }))["total"], 1);
        assert_eq!(ok(&ctx, "list_records", json!({ "tag": "+payments" }))["total"], 1);
        assert_eq!(ok(&ctx, "list_records", json!({ "since": "2999-01-01" }))["total"], 0);
        assert_eq!(ok(&ctx, "list_records", json!({ "limit": 1 }))["records"].as_array().unwrap().len(), 1);
        assert_eq!(call(&ctx, "list_records", json!({ "since": "last week" }))["isError"], true);

        // agent 删不了归档；任务删了归档还在
        assert_eq!(call(&ctx, "delete_task", json!({ "id": rid }))["isError"], true);
        ok(&ctx, "delete_task", json!({ "id": task }));
        assert_eq!(ok(&ctx, "list_records", json!({ "query": "idempotency" }))["records"][0]["id"], rid.as_str());

        // 任务移到归档：同一个 ID，笔记跟着走
        let t = ok(&ctx, "add_task", json!({ "text": "Spike +payments" }))["task"]["id"].as_str().unwrap().to_string();
        ok(&ctx, "append_note", json!({ "id": t, "content": "Stripe works", "stamp": false }));
        let moved = ok(&ctx, "archive_task", json!({ "id": format!("tinytd:{t}") }));
        assert_eq!((moved["record"]["id"].as_str(), moved["record"]["title"].as_str()), (Some(t.as_str()), Some("Spike +payments")));
        assert_eq!(ok(&ctx, "list_tasks", json!({}))["tasks"].as_array().unwrap().len(), 0);
        assert!(ok(&ctx, "read_note", json!({ "id": t }))["note"].as_str().unwrap().contains("Stripe works"));
        assert_eq!(call(&ctx, "archive_task", json!({ "id": rid }))["isError"], true, "归档不能再归档");
        let _ = fs::remove_dir_all(&ctx.dir);
    }

    #[test]
    fn base64_roundtrip() {
        for s in ["", "f", "fo", "foo", "foob", "fooba", "foobar"] {
            assert_eq!(base64_decode(&base64_encode(s.as_bytes())).unwrap(), s.as_bytes());
        }
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64_decode("Zm9v\nYg").unwrap(), b"foob");
    }

    fn http(addr: SocketAddr, auth: Option<&str>, body: &str) -> String {
        let mut s = TcpStream::connect(addr).unwrap();
        let auth = auth.map(|k| format!("Authorization: Bearer {k}\r\n")).unwrap_or_default();
        write!(
            s,
            "POST /mcp HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\n{auth}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }

    #[test]
    fn http_auth_and_allowlist() {
        let ctx = Arc::new(test_ctx("http"));
        let ping = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
        let cfg = McpConfig { enabled: true, port: 0, key: new_key(), ..McpConfig::default() };
        let r = start(&cfg, ctx.clone()).unwrap();
        assert!(http(r.addr, None, ping).starts_with("HTTP/1.1 401"));
        assert!(http(r.addr, Some("ttd_wrong_key_0000000"), ping).starts_with("HTTP/1.1 401"));
        let good = http(r.addr, Some(&cfg.key), ping);
        assert!(good.starts_with("HTTP/1.1 200") && good.contains(r#""result":{}"#), "{good}");
        let note = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
        assert!(http(r.addr, Some(&cfg.key), note).starts_with("HTTP/1.1 202"));
        let port = r.addr.port();
        r.stop();

        // 重启在同一端口（端口已释放）；白名单不含本机时一律 403
        let cfg = McpConfig { port, allowlist: vec!["10.0.0.0/8".into()], ..cfg };
        let r = start(&cfg, ctx.clone()).unwrap();
        assert!(http(r.addr, Some(&cfg.key), ping).starts_with("HTTP/1.1 403"));
        r.stop();
        let _ = fs::remove_dir_all(&ctx.dir);
    }
}
