//! 云同步：把本地 SQLite 的变更（outbox）批量推送到 Cloudflare Worker。
//!
//! 设计上本地库仍是唯一权威：只有显式的用户操作（落单、删单、改规则…）
//! 才会在 `persist()` 里 diff 出变更写进 `sync_outbox`，后台线程按批取走、
//! 推送成功后删除对应行。渲染线程永远不会等待网络。

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::Connection;
use serde_json::{json, Map, Value};

/// 默认云端地址；可在设置页「云同步」里改，改后存进 settings 表。
pub const DEFAULT_BASE_URL: &str = "https://sanbiao-lite-sync.2411762397.workers.dev";

const PUSH_BATCH: usize = 200;
const IDLE_WAIT: Duration = Duration::from_secs(25);
const RETRY_WAIT: Duration = Duration::from_secs(15);

/// 后台线程上报给 UI 的结果。
#[derive(Clone, Debug)]
pub enum Event {
    Pushed,
    Failed(String),
}

/// UI 直接读的运行状态。
#[derive(Clone, Debug, Default)]
pub struct Status {
    pub enabled: bool,
    pub configured: bool,
    pub pending: usize,
    pub last_ok_ms: i64,
    pub last_error: String,
    pub last_rows: usize,
}

impl Status {
    pub fn summary(&self) -> String {
        if !self.configured {
            return "未配置地址或令牌".to_owned();
        }
        if !self.enabled {
            return "已关闭".to_owned();
        }
        if !self.last_error.is_empty() {
            return format!("同步失败：{}", self.last_error);
        }
        if self.last_ok_ms > 0 {
            let ago = (now_ms() - self.last_ok_ms).max(0) / 1000;
            if self.pending > 0 {
                return format!("{} 秒前同步 {} 行，待推 {} 行", ago, self.last_rows, self.pending);
            }
            return format!("{} 秒前已同步", ago);
        }
        if self.pending > 0 {
            return format!("待推 {} 行", self.pending);
        }
        "等待首次同步".to_owned()
    }
}

enum Command {
    Wake,
    Stop,
}

pub struct SyncHandle {
    tx: Option<Sender<Command>>,
    rx: Receiver<Event>,
    status: Arc<Mutex<Status>>,
}

impl SyncHandle {
    /// 读一次配置并启动后台线程；未配置时不启动，`status()` 会显示原因。
    pub fn start(db_path: PathBuf, platform: &'static str) -> Self {
        let (cmd_tx, cmd_rx) = channel::<Command>();
        let (evt_tx, evt_rx) = channel::<Event>();
        let status = Arc::new(Mutex::new(Status::default()));

        let cfg = read_config(&db_path);
        {
            let mut s = status.lock().unwrap_or_else(|e| e.into_inner());
            s.configured = cfg.is_some();
            s.enabled = cfg.as_ref().map(|c| c.enabled).unwrap_or(false);
            s.pending = count_outbox(&db_path);
        }

        // 线程总是起来：配置在设置页里改完立刻生效，不需要重启 App。
        {
            let status_bg = Arc::clone(&status);
            std::thread::Builder::new()
                .name("sanbiao-sync".to_owned())
                .spawn(move || worker(db_path, platform, cmd_rx, evt_tx, status_bg))
                .ok();
        }
        Self {
            tx: Some(cmd_tx),
            rx: evt_rx,
            status,
        }
    }

    /// 有新的 outbox 行时叫醒后台线程；没有线程时什么也不做。
    pub fn wake(&self) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(Command::Wake);
        }
    }

    pub fn status(&self) -> Status {
        self.status
            .lock()
            .map(|s| s.clone())
            .unwrap_or_else(|e| e.into_inner().clone())
    }

    /// 渲染线程每帧调用，取出后台结果。
    pub fn poll(&self) -> Vec<Event> {
        let mut events = Vec::new();
        loop {
            match self.rx.try_recv() {
                Ok(event) => events.push(event),
                Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
            }
        }
        events
    }
}

impl Drop for SyncHandle {
    fn drop(&mut self) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(Command::Stop);
        }
    }
}

struct Config {
    base_url: String,
    token: String,
    device_id: String,
    enabled: bool,
}

fn worker(
    db_path: PathBuf,
    platform: &'static str,
    rx: Receiver<Command>,
    tx: Sender<Event>,
    status: Arc<Mutex<Status>>,
) {
    install_crypto();
    let mut wait = IDLE_WAIT;
    let mut first_round = true;
    loop {
        // 启动后的第一轮直接推，不等 25 秒超时：手机上打开 App 就能把积压的改动送出去。
        if first_round {
            first_round = false;
        } else {
            match rx.recv_timeout(wait) {
                Ok(Command::Stop) => break,
                Ok(Command::Wake) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }

        let cfg = read_config(&db_path);
        {
            let mut s = status.lock().unwrap_or_else(|e| e.into_inner());
            s.configured = cfg.is_some();
            s.enabled = cfg.as_ref().map(|c| c.enabled).unwrap_or(false);
            s.pending = count_outbox(&db_path);
            drop(s);
        }
        let Some(cfg) = cfg.filter(|c| c.enabled) else {
            wait = IDLE_WAIT;
            continue;
        };

        let pending = match push_once(&db_path, &cfg, platform) {
            Ok(rows) => {
                let left = count_outbox(&db_path);
                let mut s = status.lock().unwrap_or_else(|e| e.into_inner());
                s.pending = left;
                s.last_rows = rows;
                if rows > 0 {
                    s.last_ok_ms = now_ms();
                    s.last_error.clear();
                }
                drop(s);
                if rows > 0 {
                    log_line(&format!("[sync] pushed {rows} rows, {left} left"));
                    let _ = tx.send(Event::Pushed);
                }
                wait = IDLE_WAIT;
                left
            }
            Err(err) => {
                log_line(&format!("[sync] push failed: {err}"));
                let mut s = status.lock().unwrap_or_else(|e| e.into_inner());
                s.last_error = err.clone();
                s.pending = count_outbox(&db_path);
                drop(s);
                let _ = tx.send(Event::Failed(err));
                wait = RETRY_WAIT;
                count_outbox(&db_path)
            }
        };

        if pending == 0 {
            // 空转时多睡一会儿，避免无意义唤醒。
            wait = IDLE_WAIT;
        }
    }
}

/// 排查 / 手动同步用：一次性把 outbox 推完，返回行数。
pub fn push_blocking(db_path: &PathBuf) -> Result<usize, String> {
    install_crypto();
    let Some(cfg) = read_config(db_path) else {
        return Err("未配置同步令牌".to_owned());
    };
    if !cfg.enabled {
        return Err("同步未启用".to_owned());
    }
    push_once(db_path, &cfg, "manual")
}

/// 取一批 outbox，推送成功才删除；失败原样保留等下次重试。
fn push_once(db_path: &PathBuf, cfg: &Config, platform: &str) -> Result<usize, String> {
    let connection = Connection::open(db_path).map_err(|e| format!("打开本地库失败：{e}"))?;
    let _ = connection.busy_timeout(Duration::from_millis(3_000));

    let mut rows: Vec<(i64, String, String)> = Vec::new();
    {
        let mut stmt = connection
            .prepare("SELECT seq, tbl, payload FROM sync_outbox ORDER BY seq LIMIT ?1")
            .map_err(|e| format!("读取 outbox 失败：{e}"))?;
        let mapped = stmt
            .query_map([PUSH_BATCH as i64], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .map_err(|e| format!("读取 outbox 失败：{e}"))?;
        for item in mapped.flatten() {
            rows.push(item);
        }
    }
    if rows.is_empty() {
        return Ok(0);
    }

    let mut changes: Map<String, Value> = Map::new();
    let mut seqs: Vec<i64> = Vec::with_capacity(rows.len());
    for (seq, tbl, payload) in &rows {
        let value: Value = serde_json::from_str(payload)
            .map_err(|e| format!("outbox 内容损坏（seq {seq}）：{e}"))?;
        changes
            .entry(tbl.clone())
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .map(|list| list.push(value));
        seqs.push(*seq);
    }

    let body = json!({
        "device_id": cfg.device_id,
        "device_name": platform,
        "platform": platform,
        "changes": Value::Object(changes),
    })
    .to_string();

    let url = format!("{}/v1/push", cfg.base_url.trim_end_matches('/'));
    let text = http_post(&url, &cfg.token, &body)?;
    let parsed: Value = serde_json::from_str(&text).map_err(|e| format!("响应不是 JSON：{e}"))?;
    if parsed.get("ok").and_then(Value::as_bool) != Some(true) {
        return Err(parsed
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("云端拒绝")
            .to_owned());
    }

    // 只有确认落库才删本地队列，宁可重推也不丢数据。
    let _ = connection.execute_batch("BEGIN IMMEDIATE");
    for seq in &seqs {
        let _ = connection.execute("DELETE FROM sync_outbox WHERE seq = ?1", [seq]);
    }
    let _ = connection.execute_batch("COMMIT");

    Ok(seqs.len())
}

fn install_crypto() {
    // ureq 用的是 rustls-no-provider，必须显式装一次 ring 后端。
    let _ = rustls::crypto::ring::default_provider().install_default();
}

fn http_post(url: &str, token: &str, body: &str) -> Result<String, String> {
    let tls = ureq::tls::TlsConfig::builder()
        .root_certs(ureq::tls::RootCerts::WebPki)
        .build();
    let config = ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(Duration::from_secs(20)))
        .build();
    let agent: ureq::Agent = config.into();
    let mut response = agent
        .post(url)
        .header("Authorization", &format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .send(body)
        .map_err(|e| describe(&e))?;
    response.body_mut().read_to_string().map_err(|e| format!("读取响应失败：{e}"))
}

fn describe(err: &ureq::Error) -> String {
    match err {
        ureq::Error::StatusCode(code) => format!("HTTP {code}"),
        other => format!("{other}"),
    }
}

/// 同步日志：桌面走 stderr，Android 额外写 logcat（tag `sanbiao`）。
///
/// 手机上没有终端，出问题时只能靠 `adb logcat -s sanbiao` 看失败原因。
fn log_line(message: &str) {
    eprintln!("{message}");
    #[cfg(target_os = "android")]
    crate::input_log(message);
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn read_config(db_path: &PathBuf) -> Option<Config> {
    let connection = Connection::open(db_path).ok()?;
    let get = |key: &str| -> Option<String> {
        connection
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
                row.get::<_, String>(0)
            })
            .ok()
            .filter(|v| !v.trim().is_empty())
    };
    let base_url = get("sync_url").unwrap_or_else(|| DEFAULT_BASE_URL.to_owned());
    let token = get("sync_token")?;
    let device_id = match get("sync_device") {
        Some(id) => id,
        None => {
            // 任何入口（含 --sync-once）都要保证有稳定设备号。
            let seed = now_ms();
            let id = format!("{:x}{:06x}", seed, std::process::id() & 0xff_ffff);
            let _ = connection.execute(
                "INSERT INTO settings(key, value) VALUES ('sync_device', ?1)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [&id],
            );
            id
        }
    };
    let enabled = get("sync_enabled").map(|v| v == "1").unwrap_or(false);
    Some(Config {
        base_url,
        token,
        device_id,
        enabled,
    })
}

pub fn count_outbox(db_path: &PathBuf) -> usize {
    let Ok(connection) = Connection::open(db_path) else {
        return 0;
    };
    connection
        .query_row("SELECT COUNT(*) FROM sync_outbox", [], |row| {
            row.get::<_, i64>(0)
        })
        .map(|n| n.max(0) as usize)
        .unwrap_or(0)
}

/// 配置导入的候选位置。
///
/// 手机上敲 48 位令牌既慢又会被中文输入法的拼音合成搅乱，所以留一条纯文件
/// 通道：把 `sync.json`（内容 `{"url":"…","token":"…","enabled":true}`）推进
/// 去，下次启动自动写进 settings 并把文件改名成 `.imported`，不会覆盖设置页
/// 里后来的手工改动。
const PROVISION_PATHS: &[&str] = &[
    // Android：应用自己的外部目录，进程无需任何存储权限即可读写。
    "/storage/emulated/0/Android/data/com.sanbiao.lite/files/sync.json",
    "/sdcard/Android/data/com.sanbiao.lite/files/sync.json",
    // 桌面：工作目录下的同名文件，方便本地演示/排查。
    "sync.json",
];

/// 把一份配置 JSON 写进 settings。返回实际写入的键。
fn apply_provision_json(connection: &Connection, text: &str) -> Result<Vec<String>, String> {
    let value: Value = serde_json::from_str(text).map_err(|e| format!("JSON 解析失败：{e}"))?;
    let pick = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .map(|v| v.trim().to_owned())
            .unwrap_or_default()
    };
    let url = pick("url");
    let token = pick("token");
    if token.is_empty() {
        return Err("缺少 token".to_owned());
    }
    let enabled = value
        .get("enabled")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let mut wrote = Vec::new();
    if !url.is_empty() {
        write_setting(connection, "sync_url", &url);
        wrote.push("sync_url".to_owned());
    }
    write_setting(connection, "sync_token", &token);
    write_setting(connection, "sync_enabled", if enabled { "1" } else { "0" });
    wrote.push("sync_token".to_owned());
    wrote.push("sync_enabled".to_owned());
    Ok(wrote)
}

fn write_setting(connection: &Connection, key: &str, value: &str) {
    let _ = connection.execute(
        "INSERT INTO settings(key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [key, value],
    );
}

/// 启动时尝试从外部配置文件导入云同步配置，返回给日志/提示用的一句话。
pub fn import_provision_file(db_path: &PathBuf) -> Option<String> {
    let (path, text) = PROVISION_PATHS
        .iter()
        .find_map(|path| std::fs::read_to_string(path).ok().map(|text| (*path, text)))?;
    let connection = Connection::open(db_path).ok()?;
    let note = match apply_provision_json(&connection, &text) {
        Ok(keys) => format!("已从 {path} 导入云同步配置（{}）", keys.join("、")),
        Err(err) => format!("{path} 导入失败：{err}"),
    };
    // 无论成功失败都改名，避免每次启动反复覆盖设置页里的手工修改。
    let imported = PathBuf::from(format!("{path}.imported"));
    let _ = std::fs::rename(path, imported);
    Some(note)
}

/// 首次运行时生成一个稳定的设备标识，写进 settings。
pub fn ensure_device_id(connection: &Connection) -> String {
    if let Ok(id) = connection.query_row(
        "SELECT value FROM settings WHERE key = 'sync_device'",
        [],
        |row| row.get::<_, String>(0),
    ) {
        if !id.trim().is_empty() {
            return id;
        }
    }
    let seed = now_ms();
    let id = format!("{:x}{:06x}", seed, std::process::id() & 0xff_ffff);
    let _ = connection.execute(
        "INSERT INTO settings(key, value) VALUES ('sync_device', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [&id],
    );
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings_db() -> Connection {
        let connection = Connection::open_in_memory().expect("open memory db");
        connection
            .execute_batch("CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);")
            .expect("schema");
        connection
    }

    fn value(connection: &Connection, key: &str) -> String {
        connection
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
                row.get::<_, String>(0)
            })
            .unwrap_or_default()
    }

    #[test]
    fn provision_json_writes_url_token_and_flag() {
        let connection = settings_db();
        let keys = apply_provision_json(
            &connection,
            r#"{"url":"https://example.test","token":"abc123","enabled":true}"#,
        )
        .expect("apply");
        assert_eq!(keys.len(), 3);
        assert_eq!(value(&connection, "sync_url"), "https://example.test");
        assert_eq!(value(&connection, "sync_token"), "abc123");
        assert_eq!(value(&connection, "sync_enabled"), "1");
    }

    #[test]
    fn provision_json_keeps_url_when_absent_and_honours_disabled() {
        let connection = settings_db();
        write_setting(&connection, "sync_url", "https://keep.test");
        apply_provision_json(&connection, r#"{"token":"xyz","enabled":false}"#).expect("apply");
        assert_eq!(value(&connection, "sync_url"), "https://keep.test");
        assert_eq!(value(&connection, "sync_enabled"), "0");
    }

    #[test]
    fn provision_json_rejects_missing_token() {
        let connection = settings_db();
        let err =
            apply_provision_json(&connection, r#"{"url":"https://example.test"}"#).unwrap_err();
        assert!(err.contains("token"), "{err}");
        assert!(value(&connection, "sync_token").is_empty());
    }
}
