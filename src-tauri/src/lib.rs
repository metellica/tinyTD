//! tinyTD · 基于 todo.txt 的极简桌面待办
//!
//! 数据格式（纯文本，每行一个任务，可直接用任何编辑器修改、可同步、可 grep）：
//!
//! - 待办：`<创建时间> <任务文本> id:<任务 ID> [doing:<本段开始时间>] [spent:<累计分钟>] [note:<笔记编号>] [mod:<最后修改时间>]`
//! - 已完成：`x <完成时间> <创建时间> <任务文本> id:<任务 ID> [spent:<累计分钟>] [note:<笔记编号>] [mod:<最后修改时间>]`
//! - 任务 ID：6 位十六进制短码，在待办与已完成中唯一，改文本、排序、完成、恢复都不变（给人和 agent 指代任务用）
//! - 状态：有 `doing:` 为进行中；只有 `spent:` 为已暂停；都没有为普通待办
//! - 时间格式：`YYYY-MM-DD` 或 `YYYY-MM-DDTHH:MM`（本地时间），行序即任务顺序
//! - 笔记：`notes/<编号>.md`（Markdown），其中引用的图片和文件复制一份存放在 `notes/<编号>/`，
//!   正文里写相对链接 `![](<编号>/<文件>)` / `[原文件名](<编号>/<文件>)`，链接所在位置即文件在笔记里的位置

mod mcp;

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::{Arc, Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, Manager, State, Theme, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent, Wry,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

const DEFAULT_HOTKEY: &str = "Ctrl+K";
const TODO_FILE: &str = "todo.txt";
const DONE_FILE: &str = "done.txt";
const RECORDS_FILE: &str = "records.txt";
const SETTINGS_FILE: &str = "settings.json";
const NOTES_DIR: &str = "notes";
/// 笔记 URI 协议：前端通过 `convertFileSrc("<编号>/<文件>", "tdnote")` 显示笔记里的图片
const NOTE_SCHEME: &str = "tdnote";
const NOTE_IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp"];
const NOTE_IMAGE_MAX: usize = 20 * 1024 * 1024;
/// 笔记里引用的其他文件（md、日志、pdf 等）的大小上限
const NOTE_FILE_MAX: usize = 50 * 1024 * 1024;
/// 文本预览 / agent 读取文件时最多读这么多字节
const NOTE_TEXT_MAX: usize = 1024 * 1024;
/// 这些类型交给系统打开可能直接被执行，只在文件夹中定位
const RISKY_EXTS: &[&str] = &[
    "exe", "msi", "msp", "bat", "cmd", "com", "scr", "pif", "cpl", "dll", "sys", "ps1", "psm1", "vbs", "vbe", "js",
    "jse", "wsf", "wsh", "hta", "lnk", "url", "reg", "inf", "scf", "msc", "jar", "gadget", "application", "appref-ms",
    "sh", "bash", "zsh", "csh", "command", "tool", "app", "pkg", "dmg", "desktop", "appimage", "run", "deb", "rpm",
    "py", "pyw", "pl", "rb", "php", "iso", "vhd", "vhdx",
];

/// 运行时状态：数据目录 + 文件读写锁（界面与 MCP 服务共用）+ 用户设置 + MCP 服务
pub struct AppData {
    dir: PathBuf,
    lock: Arc<Mutex<()>>,
    settings: Mutex<Settings>,
    mcp: Mutex<mcp::Service>,
    /// 通过 `tinytd://task/<id>` 链接启动时要打开的任务
    pending_task: Mutex<Option<String>>,
}

/// 托盘菜单项句柄，切换语言时用来更新文字
struct TrayItems {
    show: MenuItem<Wry>,
    quit: MenuItem<Wry>,
}

/// 用户设置，保存在数据目录的 settings.json
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// 关闭按钮行为：`minimize` 最小化到任务栏 | `tray` 隐藏到托盘 | `exit` 退出
    pub close_action: String,
    /// `auto` | `light` | `dark`
    pub theme: String,
    /// `zh` | `en`
    pub lang: String,
    /// 自定义字体族，空 = 默认
    pub font: String,
    pub font_size: u32,
    /// 全局唤起热键，如 `Ctrl+K`、`Ctrl+Alt+T`、`Cmd+Shift+Space`
    pub hotkey: String,
    /// 暂停（及隔天继续）时自动打开任务笔记
    pub auto_note: bool,
    /// 上次的窗口宽窄：`simple` 窄（只有列表，笔记打开时盖住列表）| `split` 宽（左边列表，右边笔记）
    pub layout: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            close_action: "minimize".into(),
            theme: "auto".into(),
            lang: "zh".into(),
            font: String::new(),
            font_size: 13,
            hotkey: DEFAULT_HOTKEY.into(),
            auto_note: true,
            layout: "simple".into(),
        }
    }
}

/// 解析热键字符串；全局热键必须带修饰键，否则会吞掉普通按键
fn parse_hotkey(s: &str) -> Result<Shortcut, String> {
    let sc = Shortcut::from_str(s.trim()).map_err(|e| format!("热键无效：{e}"))?;
    if sc.mods.is_empty() {
        return Err("热键必须包含 Ctrl / Alt / Shift / Cmd 中的至少一个".into());
    }
    Ok(sc)
}

impl Settings {
    /// 把来自前端/手工编辑的值规整到合法范围
    fn sanitized(mut self) -> Self {
        let pick = |v: &str, allowed: &[&str], default: &str| -> String {
            if allowed.contains(&v) { v.to_string() } else { default.to_string() }
        };
        self.close_action = pick(&self.close_action, &["minimize", "tray", "exit"], "minimize");
        self.theme = pick(&self.theme, &["auto", "light", "dark"], "auto");
        self.lang = pick(&self.lang, &["zh", "en"], "zh");
        self.layout = pick(&self.layout, &["simple", "split"], "simple");
        self.font = self
            .font
            .chars()
            .filter(|c| !matches!(c, ';' | '{' | '}' | '<' | '>' | '\\' | '\n' | '\r'))
            .take(120)
            .collect::<String>()
            .trim()
            .to_string();
        self.font_size = self.font_size.clamp(11, 20);
        if parse_hotkey(&self.hotkey).is_err() {
            self.hotkey = DEFAULT_HOTKEY.into();
        }
        self.hotkey = self.hotkey.trim().to_string();
        self
    }
}

fn load_settings(dir: &Path) -> Settings {
    fs::read_to_string(dir.join(SETTINGS_FILE))
        .ok()
        .and_then(|s| serde_json::from_str::<Settings>(&s).ok())
        .unwrap_or_default()
        .sanitized()
}

fn tray_labels(lang: &str, hotkey: &str) -> (String, &'static str) {
    if lang == "en" {
        (format!("Show tinyTD  ({hotkey})"), "Quit")
    } else {
        (format!("显示 tinyTD  ({hotkey})"), "退出")
    }
}

fn window_theme(s: &Settings) -> Option<Theme> {
    match s.theme.as_str() {
        "dark" => Some(Theme::Dark),
        "light" => Some(Theme::Light),
        _ => None,
    }
}

/// 把设置中需要原生层配合的部分（窗口标题栏主题、托盘文字）应用出去
fn apply_native(app: &AppHandle, s: &Settings) {
    for w in app.webview_windows().values() {
        let _ = w.set_theme(window_theme(s));
    }
    if let Some(items) = app.try_state::<TrayItems>() {
        let (show, quit) = tray_labels(&s.lang, &s.hotkey);
        let _ = items.show.set_text(show);
        let _ = items.quit.set_text(quit);
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Task {
    /// 行号（界面内部用，随排序、删除变化）
    pub id: usize,
    /// 任务 ID（稳定的短码，给人和 agent 用）
    pub uid: String,
    pub text: String,
    pub created: String,
    pub modified: Option<String>,
    /// 本段进行中的开始时间；有值即「进行中」
    pub doing: Option<String>,
    /// 之前各段累计的分钟数；没有 doing 但有 spent 即「已暂停」
    pub spent: Option<u32>,
    /// 笔记编号；第一次写笔记时才分配
    pub note: Option<String>,
    /// 笔记正文非空（主界面据此显示小标记）
    pub has_note: bool,
    /// 笔记第一句有内容的话（去掉 Markdown 标记），列表里显示为摘要
    pub note_summary: Option<String>,
    /// 正文里的 `+项目` 标记（不含 `+`）
    pub projects: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DoneTask {
    pub id: usize,
    pub uid: String,
    pub text: String,
    pub created: String,
    pub completed: String,
    pub modified: Option<String>,
    /// 实际投入的总分钟数（不含暂停时间）
    pub spent: Option<u32>,
    pub note: Option<String>,
    pub has_note: bool,
    pub note_summary: Option<String>,
    pub projects: Vec<String>,
}

/// 归档：总结、结论、决策等沉淀下来的内容，不在待办流里；正文是一篇笔记
#[derive(Debug, Clone, Serialize)]
pub struct Record {
    pub id: usize,
    pub uid: String,
    /// 标题
    pub text: String,
    pub created: String,
    pub modified: Option<String>,
    pub note: Option<String>,
    pub has_note: bool,
    pub note_summary: Option<String>,
    pub projects: Vec<String>,
    /// 关联的任务 ID
    pub tasks: Vec<String>,
}

/// todo.txt 的项目标记：空白分隔、以 `+` 开头、紧跟一个字母（含中文）的词，如 `+工作`、`+japan2026`
/// `+1`、`+5%`、`C++` 这类不算；重复的只取一次，保持出现顺序
fn projects_of(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        let Some(p) = word.strip_prefix('+') else { continue };
        if p.chars().next().is_some_and(char::is_alphabetic) && !out.iter().any(|x| x == p) {
            out.push(p.to_string());
        }
    }
    out
}

type R<T> = Result<T, String>;

// ---------- 时间 ----------

fn now_ts() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M").to_string()
}

fn parse_ts(s: &str) -> Option<chrono::NaiveDateTime> {
    use chrono::{NaiveDate, NaiveDateTime};
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S")
        .or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M"))
        .ok()
        .or_else(|| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()?.and_hms_opt(0, 0, 0))
}

/// 两个时间之间的整分钟数；无法解析或倒序时为 0
fn minutes_between(from: &str, to: &str) -> u32 {
    match (parse_ts(from), parse_ts(to)) {
        (Some(a), Some(b)) => u32::try_from((b - a).num_minutes()).unwrap_or(0),
        _ => 0,
    }
}

/// 判断是否形如 `YYYY-MM-DD` / `YYYY-MM-DDTHH:MM` / `YYYY-MM-DDTHH:MM:SS`
fn looks_like_ts(s: &str) -> bool {
    fn digits(b: &[u8], r: std::ops::Range<usize>) -> bool {
        b.get(r)
            .map(|x| x.iter().all(|c| c.is_ascii_digit()))
            .unwrap_or(false)
    }
    let b = s.as_bytes();
    let date_ok = b.len() >= 10
        && digits(b, 0..4)
        && b[4] == b'-'
        && digits(b, 5..7)
        && b[7] == b'-'
        && digits(b, 8..10);
    if !date_ok {
        return false;
    }
    match b.len() {
        10 => true,
        16 => b[10] == b'T' && digits(b, 11..13) && b[13] == b':' && digits(b, 14..16),
        19 => {
            b[10] == b'T'
                && digits(b, 11..13)
                && b[13] == b':'
                && digits(b, 14..16)
                && b[16] == b':'
                && digits(b, 17..19)
        }
        _ => false,
    }
}

// ---------- 行解析 ----------

/// 一条待办行的各个字段
///
/// 状态由标记推出：有 `doing:` 为进行中；只有 `spent:` 为已暂停；都没有为普通待办
#[derive(Debug, Default, PartialEq)]
struct ActiveLine {
    text: String,
    /// 任务 ID
    uid: Option<String>,
    created: Option<String>,
    modified: Option<String>,
    /// 本段进行中的开始时间
    doing: Option<String>,
    /// 之前各段累计投入的分钟数
    spent: Option<u32>,
    /// 笔记编号
    note: Option<String>,
}

/// 笔记编号：4~16 位小写字母或数字（也用作文件名，必须严格校验）
fn valid_note_key(s: &str) -> bool {
    (4..=16).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

/// 任务 ID：4~16 位小写字母或数字（自动生成的是 6 位十六进制；手工写的放宽一些）
fn valid_task_id(s: &str) -> bool {
    valid_note_key(s)
}

/// 把用户 / agent 给的 ID 规整成文件里的写法：转小写，去掉 `tinytd:` / `tinytd://task/` / `ttd:` / `#` 等前缀，
/// 只取第一个词（复制时可能连标题一起，如 `tinytd:a3f9c2 写周报`）
fn normalize_task_id(s: &str) -> String {
    let s = s.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
    let mut r = s.as_str();
    for p in ["tinytd://task/", "tinytd://record/", "tinytd://", "tinytd:", "ttd://task/", "ttd://", "ttd:"] {
        if let Some(x) = r.strip_prefix(p) {
            r = x;
            break;
        }
    }
    r.trim_start_matches('#').trim_end_matches('/').to_string()
}

/// 生成不在 `taken` 里的新任务 ID：6 位随机十六进制
fn new_task_id(taken: &HashSet<String>) -> String {
    loop {
        let mut b = [0u8; 3];
        getrandom::fill(&mut b).expect("系统随机数不可用");
        let id: String = b.iter().map(|x| format!("{x:02x}")).collect();
        if !taken.contains(&id) {
            return id;
        }
    }
}

/// 解析待办行
fn parse_active_line(line: &str) -> ActiveLine {
    let mut rest = line.trim_end();
    // 行尾的 id: / doing: / spent: / note: / mod: 标记，顺序不限（手工编辑可能产生多个，各取最后一个写入的）
    let (mut uid, mut modified, mut doing, mut spent, mut note) = (None, None, None, None, None);
    while let Some((head, tail)) = rest.rsplit_once(' ') {
        let ok = if let Some(v) = tail.strip_prefix("id:").filter(|v| valid_task_id(v)) {
            uid.get_or_insert_with(|| v.to_string());
            true
        } else if let Some(v) = tail.strip_prefix("mod:").filter(|v| looks_like_ts(v)) {
            modified.get_or_insert_with(|| v.to_string());
            true
        } else if let Some(v) = tail.strip_prefix("doing:").filter(|v| looks_like_ts(v)) {
            doing.get_or_insert_with(|| v.to_string());
            true
        } else if let Some(n) = tail.strip_prefix("spent:").and_then(|v| v.parse::<u32>().ok()) {
            spent.get_or_insert(n);
            true
        } else if let Some(v) = tail.strip_prefix("note:").filter(|v| valid_note_key(v)) {
            note.get_or_insert_with(|| v.to_string());
            true
        } else {
            false
        };
        if !ok {
            break;
        }
        rest = head.trim_end();
    }
    // 行首的创建时间
    let (text, created) = match rest.split_once(' ') {
        Some((first, other)) if looks_like_ts(first) => {
            (other.to_string(), Some(first.to_string()))
        }
        _ => (rest.to_string(), None),
    };
    ActiveLine { text, uid, created, modified, doing, spent, note }
}

impl ActiveLine {
    /// 拼装待办行；没有创建时间时补上当前时间
    fn to_line(&self) -> String {
        let created = self.created.clone().unwrap_or_else(now_ts);
        let mut line = format!("{created} {}", self.text);
        if let Some(u) = &self.uid {
            line.push_str(" id:");
            line.push_str(u);
        }
        if let Some(d) = &self.doing {
            line.push_str(" doing:");
            line.push_str(d);
        }
        if let Some(s) = self.spent {
            line.push_str(&format!(" spent:{s}"));
        }
        if let Some(n) = &self.note {
            line.push_str(" note:");
            line.push_str(n);
        }
        if let Some(m) = &self.modified {
            line.push_str(" mod:");
            line.push_str(m);
        }
        line
    }

    /// 结束当前进行段，计入累计时长
    fn fold_doing(&mut self, now: &str) {
        if let Some(start) = self.doing.take() {
            let total = self.spent.unwrap_or(0) + minutes_between(&start, now);
            self.spent = (total > 0).then_some(total);
        }
    }

    /// 切换到 doing / paused；不足 1 分钟就暂停也保持已暂停（记为 spent:0）
    fn set_status(&mut self, status: &str, now: &str) -> R<()> {
        match status {
            "doing" => {
                self.doing.get_or_insert_with(|| now.to_string());
            }
            "paused" => {
                if self.doing.is_some() {
                    self.fold_doing(now);
                    self.spent.get_or_insert(0);
                }
            }
            _ => return Err("状态无效".into()),
        }
        Ok(())
    }
}

/// 拆开“已完成”行 -> (完成时间, 原始的进行中行)
fn split_done_line(line: &str) -> (Option<String>, String) {
    let rest = match line.strip_prefix("x ") {
        Some(r) => r.trim_start(),
        None => line,
    };
    match rest.split_once(' ') {
        Some((first, other)) if looks_like_ts(first) => {
            (Some(first.to_string()), other.to_string())
        }
        _ => (None, rest.to_string()),
    }
}

/// 解析归档行：与待办行相同的标记，外加行尾的 `task:<ID>,<ID>`（关联的任务）
fn parse_record_line(line: &str) -> (ActiveLine, Vec<String>) {
    let mut rest = line.trim_end();
    let mut groups: Vec<Vec<String>> = Vec::new();
    while let Some((head, tail)) = rest.rsplit_once(' ') {
        let Some(v) = tail.strip_prefix("task:") else { break };
        if !v.split(',').all(valid_task_id) {
            break;
        }
        groups.push(v.split(',').map(str::to_string).collect());
        rest = head.trim_end();
    }
    let mut tasks: Vec<String> = Vec::new();
    for id in groups.into_iter().rev().flatten() {
        if !tasks.contains(&id) {
            tasks.push(id);
        }
    }
    (parse_active_line(rest), tasks)
}

fn record_line(l: &ActiveLine, tasks: &[String]) -> String {
    let mut line = l.to_line();
    if !tasks.is_empty() {
        line.push_str(" task:");
        line.push_str(&tasks.join(","));
    }
    line
}

// ---------- 文件读写 ----------

fn read_lines(path: &Path) -> Vec<String> {
    match fs::read_to_string(path) {
        Ok(s) => s
            .lines()
            .map(str::trim_end)
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect(),
        Err(_) => Vec::new(),
    }
}

fn write_lines(path: &Path, lines: &[String]) -> R<()> {
    let mut out = String::new();
    for l in lines {
        out.push_str(l);
        out.push('\n');
    }
    fs::write(path, out).map_err(|e| format!("写入失败：{e}"))
}

fn append_line(path: &Path, line: &str) -> R<()> {
    use std::io::Write;
    let mut f = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("打开文件失败：{e}"))?;
    f.write_all(format!("{line}\n").as_bytes())
        .map_err(|e| format!("写入失败：{e}"))
}

fn load_tasks(dir: &Path) -> Vec<Task> {
    read_lines(&dir.join(TODO_FILE))
        .iter()
        .enumerate()
        .map(|(id, line)| {
            let l = parse_active_line(line);
            let (has_note, note_summary) = note_info(dir, &l.note);
            Task {
                id,
                uid: l.uid.unwrap_or_default(),
                projects: projects_of(&l.text),
                text: l.text,
                created: l.created.unwrap_or_default(),
                modified: l.modified,
                doing: l.doing,
                spent: l.spent,
                has_note,
                note_summary,
                note: l.note,
            }
        })
        .collect()
}

fn load_done(dir: &Path) -> Vec<DoneTask> {
    read_lines(&dir.join(DONE_FILE))
        .iter()
        .enumerate()
        .map(|(id, line)| {
            let (completed, orig) = split_done_line(line);
            let mut l = parse_active_line(&orig);
            // 兼容完成时仍带 doing: 的旧记录：把这一段计到完成时间为止
            if let Some(c) = &completed {
                l.fold_doing(c);
            }
            let (has_note, note_summary) = note_info(dir, &l.note);
            DoneTask {
                id,
                uid: l.uid.unwrap_or_default(),
                projects: projects_of(&l.text),
                text: l.text,
                created: l.created.unwrap_or_default(),
                completed: completed.unwrap_or_default(),
                modified: l.modified,
                spent: l.spent,
                has_note,
                note_summary,
                note: l.note,
            }
        })
        .collect()
}

fn load_records(dir: &Path) -> Vec<Record> {
    read_lines(&dir.join(RECORDS_FILE))
        .iter()
        .enumerate()
        .map(|(id, line)| {
            let (l, tasks) = parse_record_line(line);
            let (has_note, note_summary) = note_info(dir, &l.note);
            Record {
                id,
                uid: l.uid.unwrap_or_default(),
                projects: projects_of(&l.text),
                text: l.text,
                created: l.created.unwrap_or_default(),
                modified: l.modified,
                has_note,
                note_summary,
                note: l.note,
                tasks,
            }
        })
        .collect()
}

// ---------- 笔记 ----------

fn notes_dir(dir: &Path) -> PathBuf {
    dir.join(NOTES_DIR)
}

/// 笔记有没有内容，以及列表里显示的摘要
fn note_info(dir: &Path, key: &Option<String>) -> (bool, Option<String>) {
    let Some(k) = key.as_deref() else { return (false, None) };
    match fs::read(notes_dir(dir).join(format!("{k}.md"))) {
        Ok(bytes) => (true, note_summary(&String::from_utf8_lossy(&bytes))),
        Err(_) => (false, None),
    }
}

const SUMMARY_MAX: usize = 120;

/// 分隔：暂停「⏸ 时间」、agent 追加「🤖 时间」、冲突时保留的「⇄ 我的版本 时间」
fn is_stamp(heading: &str) -> bool {
    heading.starts_with('⏸') || heading.starts_with('🤖') || heading.starts_with('⇄')
}

/// 笔记摘要：第一句有内容的话（跳过分隔、代码块、表格分隔行），去掉 Markdown 标记
fn note_summary(md: &str) -> Option<String> {
    let mut fence = false;
    for raw in md.lines() {
        let line = raw.trim();
        if line.starts_with("```") || line.starts_with("~~~") {
            fence = !fence;
            continue;
        }
        if fence || line.is_empty() {
            continue;
        }
        let head = line.trim_start_matches('#');
        if head.len() != line.len() && head.starts_with(' ') && is_stamp(head.trim_start()) {
            continue;
        }
        if line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ' | '*' | '_' | '=')) {
            continue;
        }
        let text = plain_md(line);
        if !text.is_empty() {
            let mut out: String = text.chars().take(SUMMARY_MAX).collect();
            if text.chars().count() > SUMMARY_MAX {
                out.push('…');
            }
            return Some(out);
        }
    }
    None
}

/// 一行 Markdown 去掉块级前缀（标题、引用、列表、任务框）和行内标记，链接只留文字，图片去掉
fn plain_md(line: &str) -> String {
    let mut s = line.trim();
    loop {
        let t = s.trim_start();
        let digits = t.len() - t.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let next = if let Some(r) = t.strip_prefix('>') {
            Some(r)
        } else if t.starts_with('#') && t.trim_start_matches('#').starts_with(' ') {
            Some(t.trim_start_matches('#'))
        } else if let Some(r) = ["- ", "* ", "+ ", "[ ] ", "[x] ", "[X] "].iter().find_map(|p| t.strip_prefix(p)) {
            Some(r)
        } else if digits > 0 && (t[digits..].starts_with(". ") || t[digits..].starts_with(") ")) {
            Some(&t[digits + 2..])
        } else {
            None
        };
        match next {
            Some(r) => s = r,
            None => {
                s = t;
                break;
            }
        }
    }
    let chars: Vec<char> = s.trim_matches('|').chars().collect();
    let find = |from: usize, c: char| (from..chars.len()).find(|&j| chars[j] == c);
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if c == '\\' && next.is_some_and(|n| n.is_ascii_punctuation()) {
            out.push(chars[i + 1]);
            i += 2;
            continue;
        }
        if c == '[' || (c == '!' && next == Some('[')) {
            let open = if c == '!' { i + 1 } else { i };
            if let Some(close) = find(open + 1, ']') {
                if chars.get(close + 1) == Some(&'(') {
                    if let Some(end) = find(close + 2, ')') {
                        if c == '[' {
                            out.extend(&chars[open + 1..close]);
                        }
                        i = end + 1;
                        continue;
                    }
                }
            }
        }
        match c {
            '*' | '`' => {}
            '~' if next == Some('~') => i += 1,
            '|' => out.push_str(" · "),
            _ => out.push(c),
        }
        i += 1;
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 笔记版本：正文的 FNV-1a 哈希，没有笔记时为空串。
/// 保存时带上打开 / 上次保存时的版本，对不上说明别处（agent、其他窗口）改过
fn note_version(content: &str) -> String {
    if content.is_empty() {
        return String::new();
    }
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in content.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// 生成新的笔记编号：当前毫秒数的 36 进制，已被占用时顺延
fn new_note_key(dir: &Path) -> String {
    let mut n = chrono::Local::now().timestamp_millis().max(0) as u64;
    loop {
        let mut key = String::new();
        let mut v = n;
        loop {
            let d = (v % 36) as u32;
            key.insert(0, char::from_digit(d, 36).unwrap_or('0'));
            v /= 36;
            if v == 0 {
                break;
            }
        }
        while key.len() < 4 {
            key.insert(0, '0');
        }
        let nd = notes_dir(dir);
        if !nd.join(format!("{key}.md")).exists() && !nd.join(&key).exists() {
            return key;
        }
        n += 1;
    }
}

fn check_note_key(key: &str) -> R<()> {
    if valid_note_key(key) {
        Ok(())
    } else {
        Err("笔记编号无效".into())
    }
}

/// 删除笔记正文与图片目录（不存在时忽略）
fn remove_note(dir: &Path, key: &str) {
    if !valid_note_key(key) {
        return;
    }
    let nd = notes_dir(dir);
    let _ = fs::remove_file(nd.join(format!("{key}.md")));
    let _ = fs::remove_dir_all(nd.join(key));
}

/// 笔记是否仍归某个待办 / 已完成任务或归档所有（删掉后不再接受写入，免得留下孤儿文件）
fn note_referenced(dir: &Path, key: &str) -> bool {
    let has = |file: &str, done: bool| {
        read_lines(&dir.join(file))
            .iter()
            .any(|l| note_of_line(l, done).as_deref() == Some(key))
    };
    has(TODO_FILE, false)
        || has(DONE_FILE, true)
        || read_lines(&dir.join(RECORDS_FILE))
            .iter()
            .any(|l| parse_record_line(l).0.note.as_deref() == Some(key))
}

fn note_window_label(key: &str) -> String {
    format!("note-{key}")
}

/// 笔记随任务被删除：通知它的独立窗口关闭
fn notify_note_deleted(app: &AppHandle, key: &str) {
    let label = note_window_label(key);
    if app.get_webview_window(&label).is_some() {
        let _ = app.emit_to(label.as_str(), "note-deleted", key);
    }
}

/// 从一行待办（`done = false`）或已完成（`done = true`）里取出笔记编号
fn note_of_line(line: &str, done: bool) -> Option<String> {
    if done {
        parse_active_line(&split_done_line(line).1).note
    } else {
        parse_active_line(line).note
    }
}

/// 删掉笔记文件目录里正文不再引用的文件（图片和其他文件）
fn prune_note_images(dir: &Path, key: &str, content: &str) {
    let img_dir = notes_dir(dir).join(key);
    let Ok(entries) = fs::read_dir(&img_dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !content.contains(&format!("{key}/{name}")) {
            let _ = fs::remove_file(e.path());
        }
    }
    let _ = fs::remove_dir(&img_dir); // 只在已空时成功
}

/// 笔记文件名只允许 `[0-9a-z-]+` 加可选的 `.[0-9a-z]+` 扩展名，避免路径穿越
fn valid_file_name(name: &str) -> bool {
    let part = |s: &str, max: usize, dash: bool| {
        !s.is_empty()
            && s.len() <= max
            && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || (dash && c == b'-'))
    };
    match name.split_once('.') {
        Some((stem, ext)) => part(stem, 40, true) && part(ext, 10, false),
        None => part(name, 40, true),
    }
}

fn file_ext(name: &str) -> &str {
    name.split_once('.').map_or("", |(_, e)| e)
}

fn is_image_name(name: &str) -> bool {
    NOTE_IMAGE_EXTS.contains(&file_ext(name))
}

/// 原文件名 -> (安全的文件名主干, 小写扩展名)。主干只留 ASCII 字母数字，其余字符折成 `-`；
/// 纯中文等取不出主干时返回空串，由调用方换成时间戳
fn file_slug(orig: &str) -> (String, String) {
    let base = orig.rsplit(['/', '\\']).next().unwrap_or_default().trim();
    let (stem, ext) = match base.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() && (1..=10).contains(&e.len()) && e.bytes().all(|c| c.is_ascii_alphanumeric()) => {
            (s, e.to_ascii_lowercase())
        }
        _ => (base, String::new()),
    };
    let mut slug = String::new();
    for c in stem.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.truncate(32);
    let mut slug = slug.trim_matches('-').to_string();
    // Windows 的保留设备名不能当文件名
    let reserved = matches!(slug.as_str(), "con" | "prn" | "aux" | "nul")
        || (slug.len() == 4 && (slug.starts_with("com") || slug.starts_with("lpt")) && slug.as_bytes()[3].is_ascii_digit());
    if reserved {
        slug.insert_str(0, "f-");
    }
    (slug, ext)
}

/// 在目录里挑一个不重名的文件名：`stem.ext`、`stem-2.ext`……
fn unique_name(dir: &Path, stem: &str, ext: &str) -> String {
    let join = |s: &str| if ext.is_empty() { s.to_string() } else { format!("{s}.{ext}") };
    let mut name = join(stem);
    let mut n = 2;
    while dir.join(&name).exists() {
        name = join(&format!("{stem}-{n}"));
        n += 1;
    }
    name
}

/// 把文件复制进笔记目录，返回 `<编号>/<文件名>`；调用方须已持有数据锁
fn save_note_file_at(dir: &Path, key: &str, orig: &str, bytes: &[u8]) -> R<String> {
    check_note_key(key)?;
    if bytes.is_empty() {
        return Err("不能添加空文件或文件夹".into());
    }
    if bytes.len() > NOTE_FILE_MAX {
        return Err("文件过大（上限 50 MB）".into());
    }
    if !note_referenced(dir, key) {
        return Err("笔记所属的任务已被删除".into());
    }
    let (mut stem, ext) = file_slug(orig);
    if stem.is_empty() {
        stem = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    }
    let file_dir = notes_dir(dir).join(key);
    fs::create_dir_all(&file_dir).map_err(|e| format!("写入失败：{e}"))?;
    let name = unique_name(&file_dir, &stem, &ext);
    fs::write(file_dir.join(&name), bytes).map_err(|e| format!("写入失败：{e}"))?;
    Ok(format!("{key}/{name}"))
}

/// 笔记目录里的文件 -> [(文件名, 字节数)]，按文件名排序
fn note_files(dir: &Path, key: &str) -> Vec<(String, u64)> {
    let Ok(entries) = fs::read_dir(notes_dir(dir).join(key)) else { return Vec::new() };
    let mut out: Vec<(String, u64)> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let meta = e.metadata().ok().filter(|m| m.is_file())?;
            valid_file_name(&name).then_some((name, meta.len()))
        })
        .collect();
    out.sort();
    out
}

/// 读笔记里的文本文件：超过上限只取开头（第二项为是否截断）；含 NUL 视为二进制
fn read_text_file(path: &Path) -> R<(String, bool)> {
    use std::io::Read;
    let f = fs::File::open(path).map_err(|_| "文件不存在")?;
    let mut buf = Vec::new();
    f.take(NOTE_TEXT_MAX as u64 + 1)
        .read_to_end(&mut buf)
        .map_err(|e| format!("读取失败：{e}"))?;
    let truncated = buf.len() > NOTE_TEXT_MAX;
    buf.truncate(NOTE_TEXT_MAX);
    if buf.iter().take(8000).any(|&b| b == 0) {
        return Err("不是文本文件".into());
    }
    let mut text = String::from_utf8_lossy(&buf).into_owned();
    if truncated {
        // 截断处可能切开了一个多字节字符
        while text.ends_with('\u{FFFD}') {
            text.pop();
        }
    }
    Ok((text.trim_start_matches('\u{FEFF}').to_string(), truncated))
}

fn percent_decode(s: &str) -> String {
    let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push(h << 4 | l);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `<编号>/<文件名>`（可带前导 `/`、百分号编码）-> 笔记文件的绝对路径
fn note_file_path(dir: &Path, rel: &str) -> Option<PathBuf> {
    let p = percent_decode(rel.trim_start_matches('/'));
    let (key, name) = p.split_once('/')?;
    (valid_note_key(key) && valid_file_name(name)).then(|| notes_dir(dir).join(key).join(name))
}

/// `tdnote://localhost/<编号>/<文件>` -> 笔记图片的绝对路径（协议只提供图片）
fn note_image_path(dir: &Path, uri_path: &str) -> Option<PathBuf> {
    note_file_path(dir, uri_path).filter(|p| p.file_name().is_some_and(|n| is_image_name(&n.to_string_lossy())))
}

fn image_mime(name: &str) -> &'static str {
    match name.rsplit_once('.').map(|(_, e)| e) {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        _ => "application/octet-stream",
    }
}

// ---------- 数据操作（调用方须已持有数据锁；界面命令与 MCP 共用） ----------

const NOT_FOUND: &str = "任务不存在，可能刚被修改，请刷新后重试";
/// 保存笔记时发现它在打开之后被别处（agent、其他窗口）改过；前端据此提示冲突
const NOTE_CONFLICT: &str = "笔记已被其他地方修改";

/// todo.txt 一行一个任务：换行等控制字符换成空格，去掉首尾空白
fn clean_text(text: &str) -> R<String> {
    let text: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("内容不能为空".into());
    }
    Ok(text)
}

fn add_task_at(dir: &Path, text: &str) -> R<Task> {
    let text = clean_text(text)?;
    let created = now_ts();
    let uid = new_task_id(&task_ids(dir));
    let line = ActiveLine {
        text: text.clone(),
        uid: Some(uid.clone()),
        created: Some(created.clone()),
        ..ActiveLine::default()
    };
    append_line(&dir.join(TODO_FILE), &line.to_line())?;
    let id = read_lines(&dir.join(TODO_FILE)).len().saturating_sub(1);
    Ok(Task {
        id,
        uid,
        projects: projects_of(&text),
        text,
        created,
        modified: None,
        doing: None,
        spent: None,
        note: None,
        has_note: false,
        note_summary: None,
    })
}

fn update_task_at(dir: &Path, id: usize, text: &str) -> R<()> {
    let text = clean_text(text)?;
    let path = dir.join(TODO_FILE);
    let mut lines = read_lines(&path);
    let mut l = parse_active_line(lines.get(id).ok_or(NOT_FOUND)?);
    l.text = text;
    l.modified = Some(now_ts());
    lines[id] = l.to_line();
    write_lines(&path, &lines)
}

fn set_status_at(dir: &Path, id: usize, status: &str) -> R<()> {
    let path = dir.join(TODO_FILE);
    let mut lines = read_lines(&path);
    let mut l = parse_active_line(lines.get(id).ok_or(NOT_FOUND)?);
    l.set_status(status, &now_ts())?;
    lines[id] = l.to_line();
    write_lines(&path, &lines)
}

/// 删除待办；连同笔记一起删掉，返回被删笔记的编号
fn remove_task_at(dir: &Path, id: usize) -> R<Option<String>> {
    let path = dir.join(TODO_FILE);
    let mut lines = read_lines(&path);
    if id >= lines.len() {
        return Err(NOT_FOUND.into());
    }
    let line = lines.remove(id);
    write_lines(&path, &lines)?;
    let key = note_of_line(&line, false);
    if let Some(k) = &key {
        remove_note(dir, k);
    }
    Ok(key)
}

/// 把第 `from` 行移动到「原数组的第 `to` 个插槽」（0..=len，指向移动前的下标空间）
fn move_task_at(dir: &Path, from: usize, to: usize) -> R<()> {
    let path = dir.join(TODO_FILE);
    let mut lines = read_lines(&path);
    if from >= lines.len() || to > lines.len() {
        return Err("位置无效".into());
    }
    if from != to && to != from + 1 {
        let item = lines.remove(from);
        let insert_at = if to > from { to - 1 } else { to };
        lines.insert(insert_at.min(lines.len()), item);
    }
    write_lines(&path, &lines)
}

fn complete_task_at(dir: &Path, id: usize) -> R<()> {
    let todo = dir.join(TODO_FILE);
    let mut lines = read_lines(&todo);
    if id >= lines.len() {
        return Err(NOT_FOUND.into());
    }
    let mut line = lines.remove(id);
    write_lines(&todo, &lines)?;
    let now = now_ts();
    // 进行中的任务：把当前这一段计入累计用时
    let mut l = parse_active_line(&line);
    if l.doing.is_some() {
        l.fold_doing(&now);
        line = l.to_line();
    }
    append_line(&dir.join(DONE_FILE), &format!("x {now} {line}"))
}

fn restore_task_at(dir: &Path, id: usize) -> R<()> {
    let done = dir.join(DONE_FILE);
    let mut lines = read_lines(&done);
    if id >= lines.len() {
        return Err(NOT_FOUND.into());
    }
    let line = lines.remove(id);
    write_lines(&done, &lines)?;
    let (_, orig) = split_done_line(&line);
    let l = parse_active_line(&orig);
    // 恢复后回到普通待办：清掉进行中 / 累计用时，笔记保留
    let restored = ActiveLine {
        text: l.text,
        uid: l.uid,
        created: l.created,
        modified: Some(now_ts()),
        note: l.note,
        ..ActiveLine::default()
    };
    append_line(&dir.join(TODO_FILE), &restored.to_line())
}

/// 删除已完成任务；连同笔记一起删掉，返回被删笔记的编号
fn delete_done_at(dir: &Path, id: usize) -> R<Option<String>> {
    let path = dir.join(DONE_FILE);
    let mut lines = read_lines(&path);
    if id >= lines.len() {
        return Err(NOT_FOUND.into());
    }
    let line = lines.remove(id);
    write_lines(&path, &lines)?;
    let key = note_of_line(&line, true);
    if let Some(k) = &key {
        remove_note(dir, k);
    }
    Ok(key)
}

/// 取得第 `id` 行任务的笔记编号；没有时分配一个并写回该行（不算修改，不更新 mod:）
fn note_key_at(dir: &Path, done: bool, id: usize) -> R<String> {
    let path = dir.join(if done { DONE_FILE } else { TODO_FILE });
    let mut lines = read_lines(&path);
    let line = lines.get(id).ok_or(NOT_FOUND)?;
    if let Some(key) = note_of_line(line, done) {
        return Ok(key);
    }
    let key = new_note_key(dir);
    lines[id] = edit_line(line, done, |l| l.note = Some(key.clone()));
    write_lines(&path, &lines)?;
    Ok(key)
}

/// 改写一行待办（`done = false`）或已完成（`done = true`）里的字段，保留完成时间
fn edit_line(line: &str, done: bool, f: impl FnOnce(&mut ActiveLine)) -> String {
    if !done {
        let mut l = parse_active_line(line);
        f(&mut l);
        return l.to_line();
    }
    let (completed, orig) = split_done_line(line);
    let mut l = parse_active_line(&orig);
    f(&mut l);
    match completed {
        Some(c) => format!("x {c} {}", l.to_line()),
        None => format!("x {}", l.to_line()),
    }
}

/// 待办、已完成与归档里已有的全部 ID（三者共用一个空间，agent 拿一个 ID 就能找到它）
fn task_ids(dir: &Path) -> HashSet<String> {
    [(TODO_FILE, false), (DONE_FILE, true)]
        .iter()
        .flat_map(|&(file, done)| read_lines(&dir.join(file)).into_iter().map(move |l| (l, done)))
        .filter_map(|(l, done)| uid_of_line(&l, done))
        .chain(read_lines(&dir.join(RECORDS_FILE)).iter().filter_map(|l| parse_record_line(l).0.uid))
        .collect()
}

fn uid_of_line(line: &str, done: bool) -> Option<String> {
    if done {
        parse_active_line(&split_done_line(line).1).uid
    } else {
        parse_active_line(line).uid
    }
}

/// 给没有 ID（旧数据、手工添加）或 ID 重复（手工复制的行，保留先出现的）的任务补上 ID；
/// 只在确有改动时写文件，不算修改（不更新 mod:）
fn ensure_ids(dir: &Path) -> R<()> {
    let files = [(TODO_FILE, false), (DONE_FILE, true)];
    let mut all: Vec<Vec<String>> = files.iter().map(|(f, _)| read_lines(&dir.join(f))).collect();
    let mut taken = task_ids(dir);
    let mut seen = HashSet::new();
    for (&(file, done), lines) in files.iter().zip(all.iter_mut()) {
        let mut changed = false;
        for line in lines.iter_mut() {
            if let Some(u) = uid_of_line(line, done) {
                if seen.insert(u) {
                    continue;
                }
            }
            let u = new_task_id(&taken);
            taken.insert(u.clone());
            seen.insert(u.clone());
            *line = edit_line(line, done, |l| l.uid = Some(u));
            changed = true;
        }
        if changed {
            write_lines(&dir.join(file), lines)?;
        }
    }
    let path = dir.join(RECORDS_FILE);
    let mut lines = read_lines(&path);
    let mut changed = false;
    for line in lines.iter_mut() {
        let (mut l, tasks) = parse_record_line(line);
        if l.uid.as_ref().is_some_and(|u| seen.insert(u.clone())) {
            continue;
        }
        let u = new_task_id(&taken);
        taken.insert(u.clone());
        seen.insert(u.clone());
        l.uid = Some(u);
        *line = record_line(&l, &tasks);
        changed = true;
    }
    if changed {
        write_lines(&path, &lines)?;
    }
    Ok(())
}

const RECORD_NOT_FOUND: &str = "归档不存在，可能已被删除";

/// 新建归档：分配 ID 和笔记编号，正文写进笔记；`tasks` 为关联的任务 ID
fn add_record_at(dir: &Path, title: &str, content: &str, tasks: &[String]) -> R<Record> {
    let text = clean_text(title)?;
    let uid = new_task_id(&task_ids(dir));
    let key = new_note_key(dir);
    let l = ActiveLine {
        text,
        uid: Some(uid.clone()),
        created: Some(now_ts()),
        note: Some(key.clone()),
        ..ActiveLine::default()
    };
    append_line(&dir.join(RECORDS_FILE), &record_line(&l, tasks))?;
    write_note_at(dir, &key, content, false, None)?;
    load_records(dir).into_iter().find(|r| r.uid == uid).ok_or_else(|| RECORD_NOT_FOUND.into())
}

/// 按 ID 找归档所在的行
fn record_line_of(dir: &Path, uid: &str) -> R<usize> {
    let uid = normalize_task_id(uid);
    read_lines(&dir.join(RECORDS_FILE))
        .iter()
        .position(|l| parse_record_line(l).0.uid.as_deref() == Some(uid.as_str()))
        .ok_or_else(|| RECORD_NOT_FOUND.into())
}

/// 改归档的标题和 / 或关联的任务
fn update_record_at(dir: &Path, id: usize, title: Option<&str>, tasks: Option<Vec<String>>) -> R<()> {
    let path = dir.join(RECORDS_FILE);
    let mut lines = read_lines(&path);
    let (mut l, old) = parse_record_line(lines.get(id).ok_or(RECORD_NOT_FOUND)?);
    if let Some(t) = title {
        l.text = clean_text(t)?;
    }
    l.modified = Some(now_ts());
    lines[id] = record_line(&l, &tasks.unwrap_or(old));
    write_lines(&path, &lines)
}

/// 删除归档；连同笔记一起删掉，返回被删笔记的编号
fn delete_record_at(dir: &Path, id: usize) -> R<Option<String>> {
    let path = dir.join(RECORDS_FILE);
    let mut lines = read_lines(&path);
    if id >= lines.len() {
        return Err(RECORD_NOT_FOUND.into());
    }
    let line = lines.remove(id);
    write_lines(&path, &lines)?;
    let key = parse_record_line(&line).0.note;
    if let Some(k) = &key {
        remove_note(dir, k);
    }
    Ok(key)
}

/// 把待办（`done = false`）或已完成（`done = true`）任务移到归档：ID、标题和笔记（正文与文件原地不动）都保留，
/// 链接照样能用；归档时间记为创建时间，进行中 / 用时 / 完成时间不再保留。返回新的归档
fn archive_task_at(dir: &Path, done: bool, id: usize) -> R<Record> {
    let path = dir.join(if done { DONE_FILE } else { TODO_FILE });
    let mut lines = read_lines(&path);
    if id >= lines.len() {
        return Err(NOT_FOUND.into());
    }
    let line = lines.remove(id);
    let l = if done { parse_active_line(&split_done_line(&line).1) } else { parse_active_line(&line) };
    let uid = l.uid.unwrap_or_else(|| new_task_id(&task_ids(dir)));
    let rec = ActiveLine {
        text: l.text,
        uid: Some(uid.clone()),
        created: Some(now_ts()),
        note: l.note,
        ..ActiveLine::default()
    };
    // 先写归档再删任务行：中途失败最多多出一条，不会丢
    append_line(&dir.join(RECORDS_FILE), &record_line(&rec, &[]))?;
    write_lines(&path, &lines)?;
    load_records(dir).into_iter().find(|r| r.uid == uid).ok_or_else(|| RECORD_NOT_FOUND.into())
}

/// 归档的笔记编号；手工编辑丢了 `note:` 时补一个
fn record_note_key_at(dir: &Path, id: usize) -> R<String> {
    let path = dir.join(RECORDS_FILE);
    let mut lines = read_lines(&path);
    let (mut l, tasks) = parse_record_line(lines.get(id).ok_or(RECORD_NOT_FOUND)?);
    if let Some(k) = l.note {
        return Ok(k);
    }
    let key = new_note_key(dir);
    l.note = Some(key.clone());
    lines[id] = record_line(&l, &tasks);
    write_lines(&path, &lines)?;
    Ok(key)
}

/// 保存笔记正文；内容为空则删除文件。`prune` 时顺带清理不再引用的图片和文件。
/// 给了 `base`（打开 / 上次保存时的版本）而笔记已被别处改过时返回 [`NOTE_CONFLICT`]，不写入。
/// 返回（「有没有笔记」是否因此改变，新版本）
fn write_note_at(dir: &Path, key: &str, content: &str, prune: bool, base: Option<&str>) -> R<(bool, String)> {
    check_note_key(key)?;
    if !note_referenced(dir, key) {
        return Err("笔记所属的任务已被删除".into());
    }
    if let Some(base) = base {
        if note_version(&read_note_at(dir, key)?) != base {
            return Err(NOTE_CONFLICT.into());
        }
    }
    let nd = notes_dir(dir);
    let file = nd.join(format!("{key}.md"));
    let existed = file.is_file();
    let mut body = String::new();
    if content.trim().is_empty() {
        let _ = fs::remove_file(&file);
    } else {
        fs::create_dir_all(&nd).map_err(|e| format!("写入失败：{e}"))?;
        body = content.trim_end().to_string();
        body.push('\n');
        fs::write(&file, &body).map_err(|e| format!("写入失败：{e}"))?;
    }
    if prune {
        prune_note_images(dir, key, content);
    }
    Ok((existed != file.is_file(), note_version(&body)))
}

/// 在笔记末尾追加一段；`stamp` 时先加一行「### 🤖 时间」分隔。返回新版本
fn append_note_at(dir: &Path, key: &str, text: &str, stamp: bool) -> R<String> {
    let note = read_note_at(dir, key)?;
    let note = note.trim_end();
    let text = text.trim_matches('\n').trim_end();
    let mut parts: Vec<String> = Vec::new();
    if !note.is_empty() {
        parts.push(note.to_string());
    }
    if stamp {
        let ts = chrono::Local::now().format("%Y-%m-%d %H:%M");
        parts.push(format!("### 🤖 {ts}"));
    }
    if !text.is_empty() {
        parts.push(text.to_string());
    }
    let content = parts.join("\n");
    Ok(write_note_at(dir, key, &content, false, None)?.1)
}

fn read_note_at(dir: &Path, key: &str) -> R<String> {
    check_note_key(key)?;
    Ok(fs::read_to_string(notes_dir(dir).join(format!("{key}.md"))).unwrap_or_default())
}

fn guard<'a, 'r>(state: &'a State<'r, AppData>) -> R<MutexGuard<'a, ()>> {
    state.lock.lock().map_err(|_| "内部锁异常".to_string())
}

// ---------- 命令 ----------

#[tauri::command]
fn list_tasks(state: State<AppData>) -> R<Vec<Task>> {
    let _g = guard(&state)?;
    ensure_ids(&state.dir)?;
    Ok(load_tasks(&state.dir))
}

#[tauri::command]
fn list_done(state: State<AppData>) -> R<Vec<DoneTask>> {
    let _g = guard(&state)?;
    ensure_ids(&state.dir)?;
    Ok(load_done(&state.dir))
}

#[tauri::command]
fn add_task(state: State<AppData>, text: String) -> R<Task> {
    clean_text(&text)?;
    let _g = guard(&state)?;
    add_task_at(&state.dir, &text)
}

/// 界面按行号操作，但文件可能刚被 MCP 改过：按 行号 + 创建时间 + 原文本 核对，行序变了就按后两者找回
fn locate(dir: &Path, done: bool, id: usize, created: &str, text: &str) -> R<usize> {
    let lines = read_lines(&dir.join(if done { DONE_FILE } else { TODO_FILE }));
    locate_line(&lines, done, id, created, text).ok_or_else(|| NOT_FOUND.to_string())
}

/// `created` + `orig`（修改前的文本）用来确认是同一个任务
#[tauri::command]
fn update_task(state: State<AppData>, id: usize, created: String, orig: String, text: String) -> R<()> {
    clean_text(&text)?;
    let _g = guard(&state)?;
    let id = locate(&state.dir, false, id, &created, &orig)?;
    update_task_at(&state.dir, id, &text)
}

/// 切换进行中 / 已暂停（status 为 "doing" 或 "paused"）；只是状态变化，不更新 mod:
#[tauri::command]
fn set_status(state: State<AppData>, id: usize, created: String, text: String, status: String) -> R<()> {
    let _g = guard(&state)?;
    let id = locate(&state.dir, false, id, &created, &text)?;
    set_status_at(&state.dir, id, &status)
}

#[tauri::command]
fn remove_task(app: AppHandle, state: State<AppData>, id: usize, created: String, text: String) -> R<()> {
    let _g = guard(&state)?;
    let id = locate(&state.dir, false, id, &created, &text)?;
    if let Some(key) = remove_task_at(&state.dir, id)? {
        notify_note_deleted(&app, &key);
    }
    Ok(())
}

/// `to` 是基于界面所见行序的插槽：被拖动的任务不在原位（行序已变）时放弃，让界面刷新后重来
#[tauri::command]
fn move_task(state: State<AppData>, from: usize, to: usize, created: String, text: String) -> R<()> {
    let _g = guard(&state)?;
    if locate(&state.dir, false, from, &created, &text)? != from {
        return Err(NOT_FOUND.into());
    }
    move_task_at(&state.dir, from, to)
}

#[tauri::command]
fn complete_task(state: State<AppData>, id: usize, created: String, text: String) -> R<()> {
    let _g = guard(&state)?;
    let id = locate(&state.dir, false, id, &created, &text)?;
    complete_task_at(&state.dir, id)
}

#[tauri::command]
fn restore_task(state: State<AppData>, id: usize, created: String, text: String) -> R<()> {
    let _g = guard(&state)?;
    let id = locate(&state.dir, true, id, &created, &text)?;
    restore_task_at(&state.dir, id)
}

#[tauri::command]
fn delete_done(app: AppHandle, state: State<AppData>, id: usize, created: String, text: String) -> R<()> {
    let _g = guard(&state)?;
    let id = locate(&state.dir, true, id, &created, &text)?;
    if let Some(key) = delete_done_at(&state.dir, id)? {
        notify_note_deleted(&app, &key);
    }
    Ok(())
}

/// 清空已完成；给了 `project` 时只清掉带该项目标记的
#[tauri::command]
fn clear_done(app: AppHandle, state: State<AppData>, project: Option<String>) -> R<()> {
    let _g = guard(&state)?;
    let path = state.dir.join(DONE_FILE);
    let (removed, kept) = split_by_project(read_lines(&path), project.as_deref());
    write_lines(&path, &kept)?;
    for key in removed.iter().filter_map(|l| note_of_line(l, true)) {
        remove_note(&state.dir, &key);
        notify_note_deleted(&app, &key);
    }
    Ok(())
}

/// 把任务移到归档；`scope` 为 `todo` 或 `done`，`created` + `text` 用来确认是同一个任务
#[tauri::command]
fn archive_task(state: State<AppData>, scope: String, id: usize, created: String, text: String) -> R<Record> {
    let done = match scope.as_str() {
        "todo" => false,
        "done" => true,
        _ => return Err("参数无效".into()),
    };
    let _g = guard(&state)?;
    let id = locate(&state.dir, done, id, &created, &text)?;
    archive_task_at(&state.dir, done, id)
}

#[tauri::command]
fn list_records(state: State<AppData>) -> R<Vec<Record>> {
    let _g = guard(&state)?;
    ensure_ids(&state.dir)?;
    Ok(load_records(&state.dir))
}

/// 在界面里新建一条空白归档（正文随后在笔记里写）
#[tauri::command]
fn add_record(state: State<AppData>, text: String) -> R<Record> {
    clean_text(&text)?;
    let _g = guard(&state)?;
    add_record_at(&state.dir, &text, "", &[])
}

#[tauri::command]
fn rename_record(state: State<AppData>, uid: String, text: String) -> R<()> {
    clean_text(&text)?;
    let _g = guard(&state)?;
    let id = record_line_of(&state.dir, &uid)?;
    update_record_at(&state.dir, id, Some(&text), None)
}

#[tauri::command]
fn delete_record(app: AppHandle, state: State<AppData>, uid: String) -> R<()> {
    let _g = guard(&state)?;
    let id = record_line_of(&state.dir, &uid)?;
    if let Some(key) = delete_record_at(&state.dir, id)? {
        notify_note_deleted(&app, &key);
    }
    Ok(())
}

/// 把已完成行分成 (要清掉的, 保留的)；`project` 为空时全部清掉
fn split_by_project(lines: Vec<String>, project: Option<&str>) -> (Vec<String>, Vec<String>) {
    match project {
        None => (lines, Vec::new()),
        Some(p) => lines.into_iter().partition(|line| {
            let text = parse_active_line(&split_done_line(line).1).text;
            projects_of(&text).iter().any(|x| x == p)
        }),
    }
}

/// 在行列表里定位任务：先看 `id` 这一行，对不上（行序已变）再按创建时间 + 文本查找
fn locate_line(lines: &[String], done: bool, id: usize, created: &str, text: &str) -> Option<usize> {
    let matches = |line: &String| {
        let l = if done { parse_active_line(&split_done_line(line).1) } else { parse_active_line(line) };
        l.text == text && l.created.as_deref().unwrap_or("") == created
    };
    if lines.get(id).is_some_and(matches) {
        return Some(id);
    }
    lines.iter().position(matches)
}

/// 取得任务的笔记编号；没有时分配一个并写回该行（不算修改，不更新 mod:）
/// `scope` 为 `todo` 或 `done`；`created` + `text` 用来确认是同一个任务
#[tauri::command]
fn note_key(
    state: State<AppData>,
    scope: String,
    id: usize,
    created: String,
    text: String,
) -> R<String> {
    let _g = guard(&state)?;
    let done = match scope.as_str() {
        "todo" => false,
        "done" => true,
        "record" => {
            let rs = load_records(&state.dir);
            let same = |r: &&Record| r.created == created && r.text == text;
            let r = rs.get(id).filter(same).or_else(|| rs.iter().find(same)).ok_or(RECORD_NOT_FOUND)?;
            return record_note_key_at(&state.dir, r.id);
        }
        _ => return Err("参数无效".into()),
    };
    let lines = read_lines(&state.dir.join(if done { DONE_FILE } else { TODO_FILE }));
    let id = locate_line(&lines, done, id, &created, &text).ok_or(NOT_FOUND)?;
    note_key_at(&state.dir, done, id)
}

#[derive(Serialize)]
struct NoteDoc {
    content: String,
    /// 见 [`note_version`]；保存时原样带回
    version: String,
}

#[tauri::command]
fn read_note(state: State<AppData>, key: String) -> R<NoteDoc> {
    check_note_key(&key)?;
    let _g = guard(&state)?;
    let content = read_note_at(&state.dir, &key)?;
    Ok(NoteDoc { version: note_version(&content), content })
}

#[derive(Clone, Serialize)]
struct NoteSaved {
    key: String,
    /// 「有没有笔记」变了（主窗口要刷新列表上的标记）
    changed: bool,
}

/// 保存笔记正文；内容为空则删除文件。`prune` 时顺带清理不再引用的图片和文件（关闭笔记时）。
/// `base` 为打开 / 上次保存时的版本：笔记在此之后被别处改过时报 [`NOTE_CONFLICT`]，不写入。
/// 返回新版本。独立笔记窗口保存后通知主窗口（刷新标记、右栏里正在看的这篇）
#[tauri::command]
fn write_note(
    window: WebviewWindow,
    state: State<AppData>,
    key: String,
    content: String,
    prune: bool,
    base: Option<String>,
) -> R<String> {
    check_note_key(&key)?;
    let _g = guard(&state)?;
    let (changed, version) = write_note_at(&state.dir, &key, &content, prune, base.as_deref())?;
    if window.label() != "main" {
        let _ = window.emit_to("main", "note-saved", NoteSaved { key, changed });
    }
    Ok(version)
}

/// 保存粘贴/拖入的图片。请求体为图片原始字节，
/// 请求头 `x-note-key` 为笔记编号、`x-ext` 为扩展名；返回 `<编号>/<文件名>`
#[tauri::command]
fn save_note_image(state: State<AppData>, request: tauri::ipc::Request) -> R<String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("参数无效".into());
    };
    let header = |k: &str| {
        request
            .headers()
            .get(k)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_ascii_lowercase()
    };
    let key = header("x-note-key");
    check_note_key(&key)?;
    let ext = match header("x-ext").as_str() {
        "jpeg" => "jpg".to_string(),
        e if NOTE_IMAGE_EXTS.contains(&e) => e.to_string(),
        _ => return Err("不支持的图片格式".into()),
    };
    if bytes.is_empty() || bytes.len() > NOTE_IMAGE_MAX {
        return Err("图片过大（上限 20 MB）".into());
    }
    let _g = guard(&state)?;
    if !note_referenced(&state.dir, &key) {
        return Err("笔记所属的任务已被删除".into());
    }
    let img_dir = notes_dir(&state.dir).join(&key);
    fs::create_dir_all(&img_dir).map_err(|e| format!("写入失败：{e}"))?;
    let stem = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let name = unique_name(&img_dir, &stem, &ext);
    fs::write(img_dir.join(&name), bytes).map_err(|e| format!("写入失败：{e}"))?;
    Ok(format!("{key}/{name}"))
}

/// 保存粘贴/拖入/选择的文件（复制一份到笔记目录）。请求体为文件原始字节，
/// 请求头 `x-note-key` 为笔记编号、`x-name` 为百分号编码的原文件名；返回 `<编号>/<文件名>`
#[tauri::command]
fn save_note_file(state: State<AppData>, request: tauri::ipc::Request) -> R<String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("参数无效".into());
    };
    let header = |k: &str| {
        request
            .headers()
            .get(k)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_string()
    };
    let key = header("x-note-key").to_ascii_lowercase();
    let name = percent_decode(&header("x-name"));
    let _g = guard(&state)?;
    save_note_file_at(&state.dir, &key, &name, bytes)
}

#[derive(Serialize)]
struct NoteText {
    text: String,
    truncated: bool,
}

/// 读笔记里的文本文件用于应用内预览（`<编号>/<文件名>`，超过 1 MB 只取开头）
#[tauri::command]
fn read_note_text(state: State<AppData>, rel: String) -> R<NoteText> {
    let path = note_file_path(&state.dir, &rel).ok_or("参数无效")?;
    let _g = guard(&state)?;
    let (text, truncated) = read_text_file(&path)?;
    Ok(NoteText { text, truncated })
}

#[tauri::command]
fn get_settings(state: State<AppData>) -> R<Settings> {
    Ok(state.settings.lock().map_err(|_| "内部锁异常".to_string())?.clone())
}

#[tauri::command]
fn set_settings(app: AppHandle, state: State<AppData>, settings: Settings) -> R<Settings> {
    let new_hotkey = parse_hotkey(&settings.hotkey)?;
    let s = settings.sanitized();
    let old_hotkey = {
        let cur = state.settings.lock().map_err(|_| "内部锁异常".to_string())?;
        parse_hotkey(&cur.hotkey).ok()
    };
    if old_hotkey != Some(new_hotkey) {
        // 先注册新热键：被占用时报错并保留旧热键，设置不落盘
        app.global_shortcut()
            .register(new_hotkey)
            .map_err(|e| format!("热键注册失败（可能已被其他程序占用）：{e}"))?;
        if let Some(old) = old_hotkey {
            let _ = app.global_shortcut().unregister(old);
        }
    }
    let json = serde_json::to_string_pretty(&s).map_err(|e| format!("写入失败：{e}"))?;
    fs::write(state.dir.join(SETTINGS_FILE), json).map_err(|e| format!("写入失败：{e}"))?;
    *state.settings.lock().map_err(|_| "内部锁异常".to_string())? = s.clone();
    apply_native(&app, &s);
    // 独立笔记窗口跟着换主题 / 字体 / 语言
    let _ = app.emit("settings-changed", &s);
    Ok(s)
}

#[tauri::command]
fn data_dir(state: State<AppData>) -> R<String> {
    Ok(state.dir.to_string_lossy().into_owned())
}

#[derive(Serialize)]
struct McpView {
    config: mcp::McpConfig,
    status: mcp::McpStatus,
}

fn mcp_view(svc: &mcp::Service) -> McpView {
    McpView { config: svc.config.clone(), status: svc.status() }
}

#[tauri::command]
fn get_mcp(state: State<AppData>) -> R<McpView> {
    let svc = state.mcp.lock().map_err(|_| "内部锁异常".to_string())?;
    Ok(mcp_view(&svc))
}

/// 保存 MCP 设置，有变化时重启服务。API key 由后端生成，界面不能直接修改。
/// 异步执行：停止 / 绑定端口可能要等一会儿，不能卡住界面
#[tauri::command]
async fn set_mcp(
    state: State<'_, AppData>,
    enabled: bool,
    host: String,
    port: u16,
    allowlist: Vec<String>,
) -> R<McpView> {
    let mut svc = state.mcp.lock().map_err(|_| "内部锁异常".to_string())?;
    let next = mcp::checked(mcp::McpConfig { enabled, host, port, allowlist, key: svc.config.key.clone() })?;
    if next == svc.config && (svc.status().running || !next.enabled) {
        return Ok(mcp_view(&svc));
    }
    mcp::save_config(&state.dir, &next)?;
    svc.config = next;
    svc.apply();
    Ok(mcp_view(&svc))
}

/// 重新生成 API key：旧 key 立即失效
#[tauri::command]
async fn reset_mcp_key(state: State<'_, AppData>) -> R<McpView> {
    let mut svc = state.mcp.lock().map_err(|_| "内部锁异常".to_string())?;
    let mut next = svc.config.clone();
    next.key = mcp::new_key();
    mcp::save_config(&state.dir, &next)?;
    svc.config = next;
    svc.apply();
    Ok(mcp_view(&svc))
}

// 异步执行：macOS 上会等待 `open` 退出，避免阻塞主线程
#[tauri::command]
async fn open_data_dir(state: State<'_, AppData>) -> R<()> {
    spawn_opener(&state.dir.to_string_lossy())
}

/// 用系统默认浏览器打开笔记里的链接（仅 http/https/mailto）
#[tauri::command]
async fn open_link(url: String) -> R<()> {
    let lower = url.to_ascii_lowercase();
    let ok = ["http://", "https://", "mailto:"].iter().any(|p| lower.starts_with(p))
        && !url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"');
    if !ok {
        return Err("参数无效".into());
    }
    spawn_opener(&url)
}

/// 用系统默认程序打开笔记里的文件（`<编号>/<文件名>`）。可能被直接执行的类型和无扩展名的文件
/// 不打开，改为在文件夹中定位；返回是否真的打开了
#[tauri::command]
async fn open_note_file(state: State<'_, AppData>, rel: String) -> R<bool> {
    let path = note_file_path(&state.dir, &rel).ok_or("参数无效")?;
    if !path.is_file() {
        return Err("文件不存在".into());
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = file_ext(&name);
    if ext.is_empty() || RISKY_EXTS.contains(&ext) {
        reveal_path(&path)?;
        return Ok(false);
    }
    spawn_opener(&path.to_string_lossy())?;
    Ok(true)
}

/// 在系统文件管理器里定位笔记里的文件
#[tauri::command]
async fn reveal_note_file(state: State<'_, AppData>, rel: String) -> R<()> {
    let path = note_file_path(&state.dir, &rel).ok_or("参数无效")?;
    if !path.is_file() {
        return Err("文件不存在".into());
    }
    reveal_path(&path)
}

#[cfg(windows)]
fn reveal_path(path: &Path) -> R<()> {
    use std::os::windows::process::CommandExt;
    // explorer 自己解析 /select, 后面的路径，交给 Rust 加引号会把整个参数当成路径
    std::process::Command::new("explorer")
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("打开失败：{e}"))
}

#[cfg(target_os = "macos")]
fn reveal_path(path: &Path) -> R<()> {
    let out = std::process::Command::new("/usr/bin/open")
        .arg("-R")
        .arg(path)
        .output()
        .map_err(|e| format!("打开失败：{e}"))?;
    if !out.status.success() {
        return Err(format!("打开失败：{}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn reveal_path(path: &Path) -> R<()> {
    spawn_opener(&path.parent().unwrap_or(path).to_string_lossy())
}

/// 在独立窗口打开笔记（每篇笔记一个窗口，已打开则切过去）。
/// 创建窗口须在异步命令里进行，否则 Windows 上会卡死
#[tauri::command]
async fn open_note_window(
    app: AppHandle,
    state: State<'_, AppData>,
    key: String,
    title: String,
    width: f64,
    height: f64,
) -> R<()> {
    check_note_key(&key)?;
    if focus_note_window(app.clone(), key.clone(), false) {
        return Ok(());
    }
    let theme = state
        .settings
        .lock()
        .map(|s| window_theme(&s))
        .map_err(|_| "内部锁异常".to_string())?;
    let title: String = title.chars().filter(|c| !c.is_control()).take(80).collect();
    let init = format!(
        "window.__TINYTD_NOTE__ = {};",
        serde_json::json!({ "key": key, "title": title })
    );
    let clamp = |v: f64, min: f64, max: f64| if v.is_finite() { v.clamp(min, max) } else { min };
    WebviewWindowBuilder::new(&app, note_window_label(&key), WebviewUrl::App("note.html".into()))
        .title(format!("{title} · tinyTD"))
        .inner_size(clamp(width, 420.0, 4000.0), clamp(height, 360.0, 3000.0))
        .min_inner_size(360.0, 300.0)
        .theme(theme)
        .disable_drag_drop_handler()
        .initialization_script(&init)
        .build()
        .map_err(|e| format!("打开窗口失败：{e}"))?;
    Ok(())
}

/// 笔记已在独立窗口打开时切过去并返回 true；`stamp` 时让它在顶部插入暂停分隔
#[tauri::command]
fn focus_note_window(app: AppHandle, key: String, stamp: bool) -> bool {
    let label = note_window_label(&key);
    let Some(w) = app.get_webview_window(&label) else {
        return false;
    };
    let _ = w.unminimize();
    let _ = w.show();
    let _ = w.set_focus();
    if stamp {
        let _ = app.emit_to(label.as_str(), "note-stamp", &key);
    }
    true
}

/// 笔记是否在独立窗口里打开着（左右模式下右栏据此只读，免得两处同时编辑互相覆盖）
#[tauri::command]
fn note_window_open(app: AppHandle, key: String) -> bool {
    app.get_webview_window(&note_window_label(&key)).is_some()
}

/// 切换窗口模式时调整主窗口大小（逻辑像素，不含边框）。
/// 窗口贴着屏幕右边时向左扩、右边缘不动，否则左边缘不动；超出屏幕就往里挪。
/// `min_*` 为该模式下的最小尺寸
#[tauri::command]
fn resize_main(app: AppHandle, width: f64, height: f64, min_width: f64, min_height: f64) -> R<()> {
    use tauri::{LogicalSize, PhysicalPosition, PhysicalSize};
    let w = app.get_webview_window("main").ok_or("窗口不存在")?;
    let err = |e: tauri::Error| format!("调整窗口失败：{e}");
    let fin = |v: f64, min: f64| if v.is_finite() { v.clamp(min, 8000.0) } else { min };
    let (min_width, min_height) = (fin(min_width, 300.0), fin(min_height, 300.0));
    let (width, height) = (fin(width, min_width), fin(height, min_height));
    if w.is_maximized().unwrap_or(false) {
        let _ = w.unmaximize();
    }
    let scale = w.scale_factor().map_err(err)?;
    let pos = w.outer_position().map_err(err)?;
    let outer = w.outer_size().map_err(err)?;
    let inner = w.inner_size().map_err(err)?;
    let frame_w = outer.width.saturating_sub(inner.width) as i32;
    let frame_h = outer.height.saturating_sub(inner.height) as i32;
    let mut iw = (width * scale).round() as i32;
    let mut ih = (height * scale).round() as i32;
    let mut x = pos.x;
    let mut y = pos.y;
    if let Some(m) = w.current_monitor().ok().flatten() {
        let area = m.work_area();
        let (mx, my) = (area.position.x, area.position.y);
        let (mw, mh) = (area.size.width as i32, area.size.height as i32);
        iw = iw.min(mw - frame_w);
        ih = ih.min(mh - frame_h);
        let right = pos.x + outer.width as i32;
        let docked_right = (mx + mw - right).abs() <= (16.0 * scale) as i32;
        if docked_right {
            x = right - (iw + frame_w);
        }
        x = x.clamp(mx, (mx + mw - iw - frame_w).max(mx));
        y = y.clamp(my, (my + mh - ih - frame_h).max(my));
    }
    // 先放开最小尺寸，缩小时才不会被旧的下限卡住
    let _ = w.set_min_size(Some(LogicalSize::new(300.0, 300.0)));
    w.set_size(PhysicalSize::new(iw.max(1) as u32, ih.max(1) as u32)).map_err(err)?;
    w.set_position(PhysicalPosition::new(x, y)).map_err(err)?;
    w.set_min_size(Some(LogicalSize::new(min_width, min_height))).map_err(err)?;
    Ok(())
}

/// 从 `tinytd://task/<id>`（或 `tinytd:<id>`）链接里取出任务 ID
fn task_link_id(url: &str) -> Option<String> {
    if !url.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("tinytd:")) {
        return None;
    }
    let id = normalize_task_id(url.split(['?', '#']).next().unwrap_or(url));
    let id = id.strip_prefix("task/").or_else(|| id.strip_prefix("record/")).unwrap_or(&id).to_string();
    valid_task_id(&id).then_some(id)
}

/// 打开链接指向的任务：唤起主窗口并让界面定位过去
fn open_task_link(app: &AppHandle, url: &str) {
    let Some(id) = task_link_id(url) else { return };
    show_main(app);
    let _ = app.emit_to("main", "open-task", &id);
}

/// 启动时（通过链接启动）还没处理的任务 ID：界面加载好后取走
#[tauri::command]
fn take_open_task(state: State<AppData>) -> Option<String> {
    state.pending_task.lock().ok().and_then(|mut p| p.take())
}

/// 用系统默认程序打开目录 / 文件 / 链接，失败时返回错误供前端提示。
/// macOS 从 Finder 启动时 PATH 很精简，用绝对路径并检查退出码，避免静默失败
#[cfg(target_os = "macos")]
fn spawn_opener(target: &str) -> R<()> {
    use std::process::{Command, Stdio};
    let out = Command::new("/usr/bin/open")
        .arg(target)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("打开失败：{e}"))?;
    if !out.status.success() {
        return Err(format!(
            "打开失败：{}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn spawn_opener(target: &str) -> R<()> {
    use std::process::{Command, Stdio};
    let opener = if cfg!(windows) { "explorer" } else { "xdg-open" };
    Command::new(opener)
        .arg(target)
        .stdin(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("打开失败：{e}"))
}

// ---------- 入口 ----------

/// WebView2 数据目录：默认的 %LOCALAPPDATA% 在部分受限环境（如终端防护软件）下无法创建，
/// 导致窗口空白且进程挂起。优先放到 TINYTD_DATA_DIR，否则放到 exe 旁边；
/// 用户已设置 WEBVIEW2_USER_DATA_FOLDER 时不覆盖。
#[cfg(windows)]
fn init_webview_dir() {
    if std::env::var_os("WEBVIEW2_USER_DATA_FOLDER").is_some() {
        return;
    }
    let base = match std::env::var_os("TINYTD_DATA_DIR") {
        Some(p) if !p.is_empty() => Some(PathBuf::from(p)),
        _ => std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(Path::to_path_buf)),
    };
    if let Some(base) = base {
        let dir = base.join(".webview");
        if fs::create_dir_all(&dir).is_ok() {
            std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", dir);
        }
    }
}

fn dir_writable(dir: &Path) -> bool {
    fs::create_dir_all(dir).is_ok() && {
        let probe = dir.join(".write-test");
        let ok = fs::write(&probe, b"").is_ok();
        let _ = fs::remove_file(&probe);
        ok
    }
}

/// macOS 上仅 `hide()` 不会移除 Dock 图标，需切换激活策略：
/// 没有可见窗口时设为 Accessory（只留菜单栏托盘），否则恢复 Regular
#[cfg(target_os = "macos")]
fn sync_dock(app: &AppHandle, closing: Option<&str>) {
    let any_visible = app
        .webview_windows()
        .values()
        .any(|w| Some(w.label()) != closing && w.is_visible().unwrap_or(false));
    let policy = if any_visible {
        tauri::ActivationPolicy::Regular
    } else {
        tauri::ActivationPolicy::Accessory
    };
    let _ = app.set_activation_policy(policy);
}

fn show_main(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn close_action(app: &AppHandle) -> String {
    app.try_state::<AppData>()
        .and_then(|s| s.settings.lock().ok().map(|g| g.close_action.clone()))
        .unwrap_or_else(|| "minimize".into())
}

/// 收起窗口：`tray` 模式隐藏到托盘，其余模式最小化（保留在任务栏）
fn dismiss_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        if close_action(app) == "tray" {
            let _ = w.hide();
            #[cfg(target_os = "macos")]
            sync_dock(app, None);
        } else {
            let _ = w.minimize();
        }
    }
}

/// 在前台则收起，否则唤起
fn toggle_main(app: &AppHandle) {
    match app.get_webview_window("main") {
        Some(w) if w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false) => {
            dismiss_main(app)
        }
        _ => show_main(app),
    }
}

pub fn run() {
    #[cfg(windows)]
    init_webview_dir();
    tauri::Builder::default()
        // 必须最先注册：重复启动时把已运行的实例唤起，新进程随即退出；
        // 带着 tinytd:// 链接的重复启动由 deep-link 插件转交给下面的 on_open_url
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main(app);
        }))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                // 只会注册当前设置里的那一个热键，按下即切换窗口
                .with_handler(|app, _sc, ev| {
                    if ev.state() == ShortcutState::Pressed {
                        toggle_main(app);
                    }
                })
                .build(),
        )
        .register_uri_scheme_protocol(NOTE_SCHEME, |ctx, req| {
            use tauri::http::{header::CONTENT_TYPE, Response, StatusCode};
            let not_found = || {
                Response::builder()
                    .status(StatusCode::NOT_FOUND)
                    .body(Vec::new())
                    .unwrap()
            };
            let Some(state) = ctx.app_handle().try_state::<AppData>() else {
                return not_found();
            };
            let Some(path) = note_image_path(&state.dir, req.uri().path()) else {
                return not_found();
            };
            match fs::read(&path) {
                Ok(bytes) => Response::builder()
                    .header(CONTENT_TYPE, image_mime(&path.to_string_lossy()))
                    .body(bytes)
                    .unwrap_or_else(|_| not_found()),
                Err(_) => not_found(),
            }
        })
        .on_window_event(|w, e| {
            if let WindowEvent::Destroyed = e {
                // 独立笔记窗口关了：主窗口右栏里这篇笔记不再只读
                if let Some(key) = w.label().strip_prefix("note-") {
                    let _ = w.app_handle().emit_to("main", "note-window-closed", key);
                }
                // 主窗口已隐藏到托盘时，最后一个笔记窗口关闭后也要隐藏 Dock 图标
                #[cfg(target_os = "macos")]
                if w.label() != "main" {
                    sync_dock(w.app_handle(), Some(w.label()));
                }
                return;
            }
            // 主窗口关闭按钮的行为由设置决定；`exit` 时连同独立笔记窗口一起退出
            if let WindowEvent::CloseRequested { api, .. } = e {
                if w.label() != "main" {
                    return;
                }
                let app = w.app_handle();
                api.prevent_close();
                if close_action(app) == "exit" {
                    app.exit(0);
                } else {
                    dismiss_main(app);
                }
            }
        })
        .setup(|app| {
            // 数据目录：默认 AppData；设置 TINYTD_DATA_DIR 可重定向（便携 / 网盘同步场景）
            let dir = match std::env::var_os("TINYTD_DATA_DIR") {
                Some(p) if !p.is_empty() => p.into(),
                _ => {
                    let cfg = app.path().app_config_dir()?;
                    // 用户目录在部分受限环境下不可写，此时回退到 exe 旁边的 data 目录
                    if dir_writable(&cfg) {
                        cfg
                    } else {
                        std::env::current_exe()
                            .ok()
                            .and_then(|e| e.parent().map(|p| p.join("data")))
                            .unwrap_or(cfg)
                    }
                }
            };
            fs::create_dir_all(&dir)?;
            let settings = load_settings(&dir);

            // 热键被其他程序占用时只是不可用，不影响启动
            if let Ok(hotkey) = parse_hotkey(&settings.hotkey) {
                let _ = app.global_shortcut().register(hotkey);
            }

            let (show_label, quit_label) = tray_labels(&settings.lang, &settings.hotkey);
            let show = MenuItem::with_id(app, "show", show_label, true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", quit_label, true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &quit])?;
            let tray = TrayIconBuilder::new()
                .tooltip("tinyTD")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, ev| match ev.id().as_ref() {
                    "show" => show_main(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, ev| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = ev
                    {
                        show_main(tray.app_handle());
                    }
                });
            #[cfg(target_os = "macos")]
            let tray = tray
                .icon(tauri::include_image!("icons/tray-template.png"))
                .icon_as_template(true);
            #[cfg(not(target_os = "macos"))]
            let tray = tray.icon(tauri::include_image!("icons/tray.png"));
            let tray = tray.build(app)?;
            // 持有托盘句柄，避免被提前 drop 导致图标消失
            app.manage(tray);
            app.manage(TrayItems { show, quit });

            apply_native(app.handle(), &settings);
            // 主窗口以隐藏状态创建，先设好标题栏主题再显示：
            // Windows 上对已显示的窗口设主题，标题栏要等下次激活才会重绘
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.set_focus();
            }
            let lock = Arc::new(Mutex::new(()));
            // MCP 服务改了数据：通知界面刷新，笔记窗口重新载入 / 随任务删除而关闭
            let handle = app.handle().clone();
            let notify = move |fx: &mcp::Effects| {
                for key in &fx.deleted {
                    notify_note_deleted(&handle, key);
                }
                for key in &fx.notes {
                    let label = note_window_label(key);
                    if handle.get_webview_window(&label).is_some() {
                        let _ = handle.emit_to(label.as_str(), "note-changed", key);
                    }
                }
                let _ = handle.emit_to("main", "data-changed", fx);
            };
            let ctx = Arc::new(mcp::Ctx { dir: dir.clone(), lock: lock.clone(), notify: Box::new(notify) });
            let mut service = mcp::Service::new(mcp::load_config(&dir), ctx);
            service.apply();
            app.manage(AppData {
                dir,
                lock,
                settings: Mutex::new(settings),
                mcp: Mutex::new(service),
                pending_task: Mutex::new(None),
            });

            // tinytd://task/<id> 链接：Windows / Linux 运行时登记协议（安装包也会登记；失败不影响使用）
            {
                use tauri_plugin_deep_link::DeepLinkExt;
                #[cfg(any(windows, target_os = "linux"))]
                let _ = app.deep_link().register_all();
                let handle = app.handle().clone();
                app.deep_link().on_open_url(move |ev| {
                    for url in ev.urls() {
                        open_task_link(&handle, url.as_str());
                    }
                });
                let first = app.deep_link().get_current().ok().flatten().and_then(|urls| {
                    urls.iter().find_map(|u| task_link_id(u.as_str()))
                });
                if let (Some(id), Some(state)) = (first, app.try_state::<AppData>()) {
                    if let Ok(mut p) = state.pending_task.lock() {
                        *p = Some(id);
                    }
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_tasks,
            list_done,
            add_task,
            update_task,
            set_status,
            remove_task,
            move_task,
            complete_task,
            restore_task,
            delete_done,
            clear_done,
            archive_task,
            list_records,
            add_record,
            rename_record,
            delete_record,
            note_key,
            read_note,
            write_note,
            save_note_image,
            save_note_file,
            read_note_text,
            get_settings,
            set_settings,
            data_dir,
            get_mcp,
            set_mcp,
            reset_mcp_key,
            open_data_dir,
            open_link,
            open_note_file,
            reveal_note_file,
            open_note_window,
            focus_note_window,
            note_window_open,
            resize_main,
            take_open_task
        ])
        .run(tauri::generate_context!())
        .expect("tinyTD 启动失败");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ts_shapes() {
        assert!(looks_like_ts("2026-11-25"));
        assert!(looks_like_ts("2026-11-25T16:09"));
        assert!(looks_like_ts("2026-11-25T16:09:33"));
        assert!(!looks_like_ts("hello"));
        assert!(!looks_like_ts("2026-11-2"));
        assert!(!looks_like_ts("2026-11-25T16"));
        assert!(!looks_like_ts("2026-11-25T16:09:3"));
        assert!(!looks_like_ts(""));
    }

    #[test]
    fn active_roundtrip() {
        let line = "2026-11-25T16:09 写周报 mod:2026-11-25T18:02";
        let l = parse_active_line(line);
        assert_eq!(l.text, "写周报");
        assert_eq!(l.created.as_deref(), Some("2026-11-25T16:09"));
        assert_eq!(l.modified.as_deref(), Some("2026-11-25T18:02"));
        assert_eq!(l.doing, None);
        assert_eq!(l.to_line(), line);
    }

    #[test]
    fn status_markers_roundtrip() {
        let line = "2026-11-25T16:09 写周报 doing:2026-11-27T10:30 spent:45 mod:2026-11-25T18:02";
        let l = parse_active_line(line);
        assert_eq!(l.text, "写周报");
        assert_eq!(l.doing.as_deref(), Some("2026-11-27T10:30"));
        assert_eq!(l.spent, Some(45));
        assert_eq!(l.modified.as_deref(), Some("2026-11-25T18:02"));
        assert_eq!(l.to_line(), line);
        // 手工编辑后标记顺序颠倒也能识别
        let l = parse_active_line("2026-11-25 写周报 mod:2026-11-26 spent:3 doing:2026-11-27T10:30");
        assert_eq!(l.text, "写周报");
        assert_eq!(l.doing.as_deref(), Some("2026-11-27T10:30"));
        assert_eq!(l.spent, Some(3));
        assert_eq!(l.modified.as_deref(), Some("2026-11-26"));
        // 正文中的、或值不合法的标记不算
        let l = parse_active_line("2026-11-25 记录 doing:xxx 的含义 spent:abc");
        assert_eq!(l.text, "记录 doing:xxx 的含义 spent:abc");
        assert_eq!((l.doing, l.spent), (None, None));
    }

    #[test]
    fn status_transitions() {
        let mut l = parse_active_line("2026-11-25T16:09 写周报");
        // 开始
        l.set_status("doing", "2026-11-27T10:00").unwrap();
        assert_eq!(l.doing.as_deref(), Some("2026-11-27T10:00"));
        // 重复开始不会重置开始时间
        l.set_status("doing", "2026-11-27T10:05").unwrap();
        assert_eq!(l.doing.as_deref(), Some("2026-11-27T10:00"));
        // 暂停：计入累计
        l.set_status("paused", "2026-11-27T10:45").unwrap();
        assert_eq!((l.doing.as_deref(), l.spent), (None, Some(45)));
        // 继续 -> 再暂停（跨天）：继续累加
        l.set_status("doing", "2026-11-27T23:50").unwrap();
        l.set_status("paused", "2026-11-28T00:20").unwrap();
        assert_eq!(l.spent, Some(75));
        // 已暂停时再暂停无变化
        l.set_status("paused", "2026-11-28T09:00").unwrap();
        assert_eq!(l.spent, Some(75));
        assert!(l.set_status("bogus", "2026-11-28T09:00").is_err());
    }

    #[test]
    fn quick_pause_stays_paused() {
        let mut l = parse_active_line("2026-11-25T16:09 写周报");
        l.set_status("doing", "2026-11-27T10:00").unwrap();
        l.set_status("paused", "2026-11-27T10:00").unwrap();
        assert_eq!((l.doing.as_deref(), l.spent), (None, Some(0)));
        assert_eq!(l.to_line(), "2026-11-25T16:09 写周报 spent:0");
        assert_eq!(parse_active_line(&l.to_line()).spent, Some(0));
    }

    #[test]
    fn minutes_between_shapes() {
        assert_eq!(minutes_between("2026-11-27T10:00", "2026-11-27T11:30"), 90);
        assert_eq!(minutes_between("2026-11-27", "2026-11-27T01:00"), 60);
        assert_eq!(minutes_between("2026-11-27T11:00", "2026-11-27T10:00"), 0);
        assert_eq!(minutes_between("garbage", "2026-11-27T10:00"), 0);
    }

    #[test]
    fn plain_and_legacy() {
        let l = parse_active_line("买牛奶");
        assert_eq!(l, ActiveLine { text: "买牛奶".into(), ..ActiveLine::default() });
        // 兼容只有日期的老式 todo.txt 行
        let l = parse_active_line("2026-11-25 买牛奶");
        assert_eq!(l.text, "买牛奶");
        assert_eq!(l.created.as_deref(), Some("2026-11-25"));
    }

    #[test]
    fn text_with_mod_colon_inside() {
        let l = parse_active_line("2026-11-25 修复 mod:xxx 的解析 bug");
        assert_eq!(l.text, "修复 mod:xxx 的解析 bug");
        assert_eq!(l.modified, None);
    }

    #[test]
    fn project_markers() {
        assert_eq!(projects_of("订酒店 +日本旅行 +work +日本旅行"), ["日本旅行", "work"]);
        assert_eq!(projects_of("+生活 买牛奶"), ["生活"]);
        // 数字、符号、词中间的 + 都不算
        assert!(projects_of("学 C++ 加班 +1 涨幅 +5% a+b + ++x").is_empty());
        // 项目标记是正文的一部分，行尾标记照常解析
        let l = parse_active_line("2026-11-25T16:09 订机票 +旅行 spent:5");
        assert_eq!((l.text.as_str(), l.spent), ("订机票 +旅行", Some(5)));
    }

    #[test]
    fn clear_done_by_project() {
        let lines = vec![
            "x 2026-11-26T10:00 2026-11-25T16:09 订机票 +旅行".to_string(),
            "x 2026-11-26T11:00 2026-11-25T16:10 写周报 +工作 note:abcd1234".to_string(),
            "x 2026-11-26T12:00 2026-11-25T16:11 +旅行2 换汇".to_string(),
        ];
        let (removed, kept) = split_by_project(lines.clone(), Some("旅行"));
        assert_eq!(removed, [lines[0].clone()]);
        assert_eq!(kept, [lines[1].clone(), lines[2].clone()]);
        let (removed, kept) = split_by_project(lines.clone(), None);
        assert_eq!((removed.len(), kept.len()), (3, 0));
    }

    #[test]
    fn done_roundtrip() {
        let active = ActiveLine {
            text: "写周报".into(),
            created: Some("2026-11-25T16:09".into()),
            spent: Some(70),
            ..ActiveLine::default()
        };
        let done = format!("x 2026-11-25T20:15 {}", active.to_line());
        let (completed, orig) = split_done_line(&done);
        assert_eq!(completed.as_deref(), Some("2026-11-25T20:15"));
        let l = parse_active_line(&orig);
        assert_eq!(l.text, "写周报");
        assert_eq!(l.created.as_deref(), Some("2026-11-25T16:09"));
        assert_eq!(l.spent, Some(70));
    }

    #[test]
    fn legacy_done_with_doing_counts_until_completion() {
        let (completed, orig) =
            split_done_line("x 2026-11-25T20:15 2026-11-25T16:09 写周报 doing:2026-11-25T19:00");
        let mut l = parse_active_line(&orig);
        l.fold_doing(completed.as_deref().unwrap());
        assert_eq!((l.doing, l.spent), (None, Some(75)));
    }

    #[test]
    fn hotkey_parsing() {
        assert!(parse_hotkey(DEFAULT_HOTKEY).is_ok());
        assert!(parse_hotkey("Ctrl+Alt+T").is_ok());
        assert!(parse_hotkey("Cmd+Shift+Space").is_ok());
        assert!(parse_hotkey("Ctrl+F5").is_ok());
        assert!(parse_hotkey("K").is_err());
        assert!(parse_hotkey("Ctrl+").is_err());
        assert!(parse_hotkey("").is_err());
        let bad = Settings { hotkey: "nope".into(), ..Settings::default() }.sanitized();
        assert_eq!(bad.hotkey, DEFAULT_HOTKEY);
    }

    #[test]
    fn done_without_timestamp() {
        let (completed, orig) = split_done_line("x 写周报");
        assert_eq!(completed, None);
        assert_eq!(orig, "写周报");
    }

    #[test]
    fn settings_sanitized() {
        let s = Settings {
            close_action: "bogus".into(),
            theme: "dark".into(),
            lang: "fr".into(),
            font: " Foo; } <b> ".into(),
            font_size: 99,
            hotkey: " Ctrl+Alt+T ".into(),
            auto_note: false,
            layout: "grid".into(),
        }
        .sanitized();
        assert_eq!(s.close_action, "minimize");
        assert_eq!(s.layout, "simple");
        assert_eq!(s.theme, "dark");
        assert_eq!(s.lang, "zh");
        assert_eq!(s.font, "Foo  b");
        assert_eq!(s.font_size, 20);
        assert_eq!(s.hotkey, "Ctrl+Alt+T");
        // 旧版/缺字段的 settings.json 仍可解析，热键回落到默认
        let d: Settings = serde_json::from_str(r#"{"theme":"light"}"#).unwrap();
        assert_eq!(d.theme, "light");
        assert_eq!(d.close_action, "minimize");
        assert_eq!(d.hotkey, DEFAULT_HOTKEY);
        assert!(d.auto_note);
    }

    #[test]
    fn note_marker_roundtrip() {
        let line = "2026-11-25T16:09 对接支付回调 spent:130 note:mi2x8k0a mod:2026-11-26T09:00";
        let l = parse_active_line(line);
        assert_eq!(l.text, "对接支付回调");
        assert_eq!(l.note.as_deref(), Some("mi2x8k0a"));
        assert_eq!(l.spent, Some(130));
        assert_eq!(l.to_line(), line);
        // 编号不合法时不算标记，留在正文里
        let l = parse_active_line("2026-11-25 看 note:../x 和 note:AB");
        assert_eq!(l.text, "看 note:../x 和 note:AB");
        assert_eq!(l.note, None);
        // 已完成行
        let done = format!("x 2026-11-27T10:00 {line}");
        assert_eq!(note_of_line(&done, true).as_deref(), Some("mi2x8k0a"));
        assert_eq!(note_of_line(line, false).as_deref(), Some("mi2x8k0a"));
    }

    #[test]
    fn note_image_paths_are_confined() {
        let dir = Path::new("data");
        let ok = note_image_path(dir, "/mi2x8k0a%2F20261127-184012.png").unwrap();
        assert_eq!(ok, dir.join("notes").join("mi2x8k0a").join("20261127-184012.png"));
        assert!(note_image_path(dir, "/mi2x8k0a/20261127-184012-2.jpg").is_some());
        for bad in [
            "/mi2x8k0a%2F..%2F..%2Fsettings.json",
            "/..%2Ftodo.txt",
            "/mi2x8k0a/a.exe",
            "/mi2x8k0a/sub/a.png",
            "/MI2X8K0A/a.png",
            "/mi2x8k0a",
            "/",
        ] {
            assert!(note_image_path(dir, bad).is_none(), "{bad}");
        }
        assert_eq!(percent_decode("a%2Fb%zz%2"), "a/b%zz%2");
    }

    #[test]
    fn note_file_names_are_safe() {
        assert_eq!(file_slug("退款 API 说明 v2.MD"), ("api-v2".into(), "md".into()));
        assert_eq!(file_slug("C:\\work\\..\\crash.log"), ("crash".into(), "log".into()));
        assert_eq!(file_slug("设计稿.pdf"), (String::new(), "pdf".into()));
        assert_eq!(file_slug("Makefile"), ("makefile".into(), String::new()));
        assert_eq!(file_slug(".bashrc"), ("bashrc".into(), String::new()));
        assert_eq!(file_slug("con.txt").0, "f-con", "Windows 保留名");
        assert_eq!(file_slug("x.tar.gz"), ("x-tar".into(), "gz".into()));
        for ok in ["api-v2.md", "makefile", "20261127-184012.png"] {
            assert!(valid_file_name(ok), "{ok}");
        }
        for bad in ["", ".md", "a.", "a.b.c", "A.md", "a/b.md", "..", "a.abcdefghijk"] {
            assert!(!valid_file_name(bad), "{bad}");
        }
        let dir = Path::new("data");
        assert!(note_file_path(dir, "mi2x8k0a/api-v2.md").is_some());
        assert!(note_file_path(dir, "mi2x8k0a/..%2Ftodo.txt").is_none());
        assert!(note_image_path(dir, "/mi2x8k0a/api-v2.md").is_none(), "协议只提供图片");
    }

    #[test]
    fn note_files_saved_and_read() {
        let dir = std::env::temp_dir().join(format!("tinytd-files-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(TODO_FILE), "2026-11-25T10:00 写周报 note:abcd\n").unwrap();
        let a = save_note_file_at(&dir, "abcd", "设计 Spec.md", "# 标题\n".as_bytes()).unwrap();
        let b = save_note_file_at(&dir, "abcd", "spec.md", b"x").unwrap();
        assert_eq!((a.as_str(), b.as_str()), ("abcd/spec.md", "abcd/spec-2.md"), "重名顺延");
        let c = save_note_file_at(&dir, "abcd", "说明.txt", b"y").unwrap();
        assert!(c.starts_with("abcd/") && c.ends_with(".txt") && valid_file_name(&c[5..]), "{c}");
        assert!(save_note_file_at(&dir, "abcd", "x.md", b"").is_err(), "空文件 / 文件夹");
        assert!(save_note_file_at(&dir, "zzzz", "x.md", b"x").is_err(), "没有任务的笔记");
        assert_eq!(note_files(&dir, "abcd").len(), 3);

        let path = note_file_path(&dir, &a).unwrap();
        assert_eq!(read_text_file(&path).unwrap(), ("# 标题\n".to_string(), false));
        fs::write(&path, b"\x89PNG\0\0").unwrap();
        assert!(read_text_file(&path).is_err(), "二进制");
        let mut big = "中".repeat(NOTE_TEXT_MAX / 3 + 1).into_bytes();
        big.extend_from_slice(b"tail");
        fs::write(&path, &big).unwrap();
        let (text, cut) = read_text_file(&path).unwrap();
        assert!(cut && text.len() <= NOTE_TEXT_MAX && !text.ends_with('\u{FFFD}'));

        // 正文不再引用的文件在清理时删掉
        prune_note_images(&dir, "abcd", &format!("见 [设计 Spec.md]({a})"));
        assert_eq!(note_files(&dir, "abcd"), vec![("spec.md".to_string(), big.len() as u64)]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn note_keys_are_unique_and_valid() {
        let dir = std::env::temp_dir().join(format!("tinytd-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(notes_dir(&dir)).unwrap();
        let a = new_note_key(&dir);
        assert!(valid_note_key(&a), "{a}");
        fs::write(notes_dir(&dir).join(format!("{a}.md")), "x").unwrap();
        let b = new_note_key(&dir);
        assert!(valid_note_key(&b) && a != b);

        // 清理不再引用的图片，引用中的保留
        let img = notes_dir(&dir).join(&a);
        fs::create_dir_all(&img).unwrap();
        fs::write(img.join("1.png"), "").unwrap();
        fs::write(img.join("2.png"), "").unwrap();
        prune_note_images(&dir, &a, &format!("![]({a}/1.png)"));
        assert!(img.join("1.png").exists() && !img.join("2.png").exists());
        prune_note_images(&dir, &a, "");
        assert!(!img.exists());
        remove_note(&dir, &a);
        assert!(!notes_dir(&dir).join(format!("{a}.md")).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn note_summaries() {
        let md = "### ⏸ 2026-11-28 11:40\n\n```js\nconst a = 1;\n```\n- [ ] 等 **张三** 给 [退款 API](mi2x8k0a/api.md) 文档 ![](mi2x8k0a/1.png)\n第二行";
        assert_eq!(note_summary(md).as_deref(), Some("等 张三 给 退款 API 文档"));
        assert_eq!(note_summary("### 🤖 2026-12-09 10:00\n> 1. `a\\*b` ~~旧~~").as_deref(), Some("a*b 旧"));
        assert_eq!(note_summary("| 项 | 值 |\n|---|---|\n").as_deref(), Some("项 · 值"));
        assert_eq!(note_summary("## 计划").as_deref(), Some("计划"));
        assert_eq!(note_summary("### ⏸ 2026-11-28 11:40\n\n"), None);
        let long = note_summary(&"字".repeat(200)).unwrap();
        assert_eq!(long.chars().count(), SUMMARY_MAX + 1);
        assert!(long.ends_with('…'));
    }

    #[test]
    fn note_versions_guard_writes() {
        let dir = std::env::temp_dir().join(format!("tinytd-ver-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(TODO_FILE), "2026-11-25T10:00 写周报 note:abcd\n").unwrap();
        assert_eq!(note_version(""), "", "没有笔记的版本为空");
        let (changed, v1) = write_note_at(&dir, "abcd", "a", false, Some("")).unwrap();
        assert!(changed);
        assert_eq!(v1, note_version(&read_note_at(&dir, "abcd").unwrap()));
        // 别处改过之后，带旧版本的保存被拒绝，内容不变
        let (_, v2) = write_note_at(&dir, "abcd", "b", false, None).unwrap();
        assert_ne!(v1, v2);
        assert_eq!(write_note_at(&dir, "abcd", "c", false, Some(&v1)).unwrap_err(), NOTE_CONFLICT);
        assert_eq!(read_note_at(&dir, "abcd").unwrap(), "b\n");
        let (_, v3) = write_note_at(&dir, "abcd", "c", false, Some(&v2)).unwrap();
        // 追加：保留原文，加分隔
        let v4 = append_note_at(&dir, "abcd", "\n新进展\n", true).unwrap();
        let note = read_note_at(&dir, "abcd").unwrap();
        assert!(note.starts_with("c\n### 🤖 ") && note.ends_with("\n新进展\n"), "{note}");
        assert_eq!(v4, note_version(&note));
        assert_ne!(v3, v4);
        append_note_at(&dir, "abcd", "x", false).unwrap();
        assert!(read_note_at(&dir, "abcd").unwrap().ends_with("新进展\nx\n"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn task_links() {
        assert_eq!(task_link_id("tinytd://task/3F9A1C").as_deref(), Some("3f9a1c"));
        assert_eq!(task_link_id("tinytd://task/3f9a1c/?from=x").as_deref(), Some("3f9a1c"));
        assert_eq!(task_link_id("tinytd:3f9a1c").as_deref(), Some("3f9a1c"));
        assert_eq!(task_link_id("TINYTD://3f9a1c#top").as_deref(), Some("3f9a1c"));
        assert_eq!(task_link_id("tinytd://record/7b2e0d").as_deref(), Some("7b2e0d"));
        for bad in ["https://x.com/3f9a1c", "tinytd://task/../x", "tinytd:", "ttd:3f9a1c", "tiny"] {
            assert_eq!(task_link_id(bad), None, "{bad}");
        }
    }

    #[test]
    fn record_lines_and_ids() {
        let line = "2026-12-10T16:01 评审 +mcp id:7b2e0d note:mi2x8k0a mod:2026-12-11T09:00 task:3f9a1c,91b3d7";
        let (l, tasks) = parse_record_line(line);
        assert_eq!((l.text.as_str(), l.uid.as_deref(), l.note.as_deref()), ("评审 +mcp", Some("7b2e0d"), Some("mi2x8k0a")));
        assert_eq!(tasks, ["3f9a1c", "91b3d7"]);
        assert_eq!(record_line(&l, &tasks), line, "原样写回");
        assert_eq!(parse_record_line("看 task:不是ID").0.text, "看 task:不是ID");

        let dir = std::env::temp_dir().join(format!("tinytd-records-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        // 手工加的行没有 ID、与任务 ID 撞了：补上新的，任务的不动
        fs::write(dir.join(TODO_FILE), "2026-12-01T09:00 任务 id:aaaaaa\n").unwrap();
        fs::write(dir.join(RECORDS_FILE), "2026-12-01T10:00 手写的归档\n2026-12-01T11:00 撞号 id:aaaaaa\n").unwrap();
        ensure_ids(&dir).unwrap();
        let rs = load_records(&dir);
        assert!(rs.iter().all(|r| valid_task_id(&r.uid) && r.uid != "aaaaaa"), "{rs:?}");
        assert_eq!(load_tasks(&dir)[0].uid, "aaaaaa");

        // 归档的笔记可写；删掉归档后笔记一起删
        let key = record_note_key_at(&dir, 0).unwrap();
        write_note_at(&dir, &key, "结论", false, None).unwrap();
        let r = add_record_at(&dir, "新归档", "正文", &["aaaaaa".into()]).unwrap();
        assert_eq!((r.has_note, r.tasks.as_slice()), (true, &["aaaaaa".to_string()][..]));
        update_record_at(&dir, r.id, Some("改名"), None).unwrap();
        let r2 = load_records(&dir).pop().unwrap();
        assert_eq!((r2.text.as_str(), r2.tasks.len(), r2.modified.is_some()), ("改名", 1, true));
        assert_eq!(delete_record_at(&dir, 0).unwrap(), Some(key.clone()));
        assert!(!notes_dir(&dir).join(format!("{key}.md")).exists());
        assert!(write_note_at(&dir, &key, "x", false, None).is_err(), "归档删了，笔记不再接受写入");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn archive_task_keeps_id_and_note() {
        let dir = std::env::temp_dir().join(format!("tinytd-archive-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(TODO_FILE), "2026-12-01T09:00 留着\n2026-12-01T10:00 调研 +work id:aaaaaa doing:2026-12-01T11:00 note:abcd\n").unwrap();
        fs::write(dir.join(DONE_FILE), "x 2026-12-02T10:00 2026-12-01T08:00 写周报 id:bbbbbb spent:30\n").unwrap();
        fs::create_dir_all(notes_dir(&dir).join("abcd")).unwrap();
        fs::write(notes_dir(&dir).join("abcd.md"), "结论 ![](abcd/a.png)\n").unwrap();
        fs::write(notes_dir(&dir).join("abcd").join("a.png"), b"png").unwrap();

        let r = archive_task_at(&dir, false, 1).unwrap();
        assert_eq!((r.uid.as_str(), r.text.as_str(), r.note.as_deref()), ("aaaaaa", "调研 +work", Some("abcd")));
        assert_eq!((r.has_note, r.projects.as_slice(), r.tasks.len()), (true, &["work".to_string()][..], 0));
        assert_ne!(r.created, "2026-12-01T10:00", "创建时间记为归档时间");
        assert_eq!(read_lines(&dir.join(TODO_FILE)), ["2026-12-01T09:00 留着"]);
        assert!(notes_dir(&dir).join("abcd").join("a.png").is_file(), "文件原地保留");
        assert!(write_note_at(&dir, "abcd", "续写", false, None).is_ok(), "笔记仍然有主");

        // 已完成的也行；没有笔记就是一条空正文的归档
        let r = archive_task_at(&dir, true, 0).unwrap();
        assert_eq!((r.uid.as_str(), r.text.as_str(), r.note, r.has_note), ("bbbbbb", "写周报", None, false));
        assert!(read_lines(&dir.join(DONE_FILE)).is_empty());
        assert_eq!(load_records(&dir).iter().map(|r| r.uid.as_str()).collect::<Vec<_>>(), ["aaaaaa", "bbbbbb"]);
        assert!(archive_task_at(&dir, true, 0).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn note_reference_follows_task_lines() {
        let dir = std::env::temp_dir().join(format!("tinytd-ref-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(TODO_FILE), "2026-11-25T10:00 写周报 note:abcd\n").unwrap();
        fs::write(dir.join(DONE_FILE), "x 2026-11-27T10:00 2026-11-25T09:00 对接 note:ef01\n").unwrap();
        assert!(note_referenced(&dir, "abcd"));
        assert!(note_referenced(&dir, "ef01"));
        // 任务删掉后，笔记不再算有主
        fs::write(dir.join(TODO_FILE), "").unwrap();
        assert!(!note_referenced(&dir, "abcd"));
        assert!(!note_referenced(&dir, "zzzz"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn locate_line_by_identity() {
        let lines: Vec<String> = vec![
            "2026-11-25T10:00 写周报".into(),
            "2026-11-25T11:00 对接支付回调 spent:5".into(),
        ];
        assert_eq!(locate_line(&lines, false, 1, "2026-11-25T11:00", "对接支付回调"), Some(1));
        // 行序变了：按创建时间 + 文本找回
        assert_eq!(locate_line(&lines, false, 0, "2026-11-25T11:00", "对接支付回调"), Some(1));
        assert_eq!(locate_line(&lines, false, 0, "2026-11-25T11:00", "别的任务"), None);
        let done: Vec<String> = vec!["x 2026-11-27T10:00 2026-11-25T10:00 写周报 spent:3".into()];
        assert_eq!(locate_line(&done, true, 5, "2026-11-25T10:00", "写周报"), Some(0));
    }

    #[test]
    fn task_ids_are_assigned_once_and_kept() {
        let dir = std::env::temp_dir().join(format!("tinytd-ids-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        // 旧数据没有 ID；手工复制的行 ID 重复
        fs::write(
            dir.join(TODO_FILE),
            "2026-11-25T10:00 写周报 spent:5\n2026-11-25T11:00 对接 id:abc123\n2026-11-25T12:00 对接副本 id:abc123\n",
        )
        .unwrap();
        fs::write(dir.join(DONE_FILE), "x 2026-11-27T10:00 2026-11-25T09:00 订酒店 id:ABC123\n").unwrap();
        ensure_ids(&dir).unwrap();
        let tasks = load_tasks(&dir);
        let done = load_done(&dir);
        assert_eq!(tasks[1].uid, "abc123", "先出现的保留");
        let mut all: Vec<&str> = tasks.iter().map(|t| t.uid.as_str()).chain(done.iter().map(|t| t.uid.as_str())).collect();
        assert!(all.iter().all(|u| u.len() >= 4 && valid_task_id(u)), "{all:?}");
        assert_eq!(done[0].text, "订酒店 id:ABC123", "大写不是合法标记，留在正文里");
        assert!(read_lines(&dir.join(DONE_FILE))[0].starts_with("x 2026-11-27T10:00 2026-11-25T09:00 "));
        assert_eq!(tasks[0].spent, Some(5));
        assert_eq!(tasks[0].modified, None, "补 ID 不算修改");
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), 4, "全部唯一");

        // 已经齐全：不改文件；ID 在改文本、完成、恢复后不变
        let before = fs::read_to_string(dir.join(TODO_FILE)).unwrap();
        ensure_ids(&dir).unwrap();
        assert_eq!(fs::read_to_string(dir.join(TODO_FILE)).unwrap(), before);
        let uid = tasks[0].uid.clone();
        update_task_at(&dir, 0, "写月报").unwrap();
        complete_task_at(&dir, 0).unwrap();
        assert_eq!(load_done(&dir).pop().unwrap().uid, uid);
        restore_task_at(&dir, 1).unwrap();
        let t = load_tasks(&dir).pop().unwrap();
        assert_eq!((t.uid.as_str(), t.text.as_str()), (uid.as_str(), "写月报"));
        let added = add_task_at(&dir, "新任务").unwrap();
        assert_eq!(added.uid.len(), 6);
        assert_eq!(load_tasks(&dir).pop().unwrap().uid, added.uid);
        assert_eq!(normalize_task_id(" #A3F9C2 "), "a3f9c2");
        for s in ["tinytd:a3f9c2", "TinyTD:#a3f9c2", "tinytd://task/a3f9c2/", "ttd://a3f9c2", "tinytd:a3f9c2 写周报"] {
            assert_eq!(normalize_task_id(s), "a3f9c2", "{s}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn not_done_marker() {
        let (completed, orig) = split_done_line("x-box 买牛奶");
        assert_eq!(completed, None);
        assert_eq!(orig, "x-box 买牛奶");
    }
}
