//! 云同步：outbox 增量推送 + 游标拉取。
//!
//! 设计上本地库仍是唯一权威：只有显式的用户操作（落单、删单、改规则…）才会
//! 在 `persist()` / `save_account_hierarchy()` 里 diff 出变更写进 `sync_outbox`，
//! 后台线程按批取走、推送成功后删除对应行。渲染线程永远不会等待网络。
//!
//! 拉取方向补上之后，两台设备的改动按行合并：每行记一个 `updated_at`
//! （毫秒，已用服务端时间校准），云端与本地谁新谁赢；本机还有未推出去的
//! 改动时，那一行一律以本地为准，等推送成功再接受远端版本。

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection};
use serde_json::{json, Map, Value};

/// 默认云端地址；可在设置页「云同步」里改，改后存进 settings 表。
pub const DEFAULT_BASE_URL: &str = "https://sync.sanbiaolaoduo.com";

const PUSH_BATCH: usize = 200;
const PULL_PAGE: i64 = 5_000;
const MAX_PULL_PAGES: usize = 20;
/// 同一行连续失败这么多次就进死信，不再堵在队头。
const MAX_ATTEMPTS: i64 = 5;
const IDLE_WAIT: Duration = Duration::from_secs(25);
const RETRY_WAIT: Duration = Duration::from_secs(15);
/// 连续失败时的退避上限：断网的手机不该每 15 秒重连一次。
const RETRY_MAX: Duration = Duration::from_secs(300);
/// 两次拉取的最小间隔（空闲时别把请求打得太密）。
const PULL_EVERY_MS: i64 = 20_000;

/// 云端 `settings` 里只认这些规则键，避免拉取时被别的键（比如同步令牌）覆盖。
const RULE_KEYS: &[&str] = &[
    "store_name",
    "lottery_name",
    "license_count",
    "license_amount",
    "price_two",
    "price_four",
    "limit_two",
    "limit_four",
    "seller_commission",
    "chance_first",
    "chance_second",
    "chance_third",
    "four_first_full",
    "four_first_three",
    "four_first_two",
    "four_first_last",
    "four_second_full",
    "four_second_three",
    "four_second_two",
    "four_third_full",
    "four_third_three",
    "four_third_two",
    "drawn_first",
    "drawn_second",
    "drawn_third",
    "event_name",
    "order_lock_at",
    "locked_numbers",
    "qr_enabled",
];

/// 后台线程上报给 UI 的结果。
#[derive(Clone, Debug)]
pub enum Event {
    Pushed,
    Pulled(usize),
    Failed(String),
    /// 有行连续失败被移出队列。
    DeadLettered(usize),
}

/// UI 直接读的运行状态。
#[derive(Clone, Debug, Default)]
pub struct Status {
    pub enabled: bool,
    pub configured: bool,
    pub pending: usize,
    /// 进死信的行数（需要人看一眼）。
    pub dead: usize,
    pub last_ok_ms: i64,
    pub last_pull_ms: i64,
    pub last_error: String,
    pub last_rows: usize,
    pub last_pulled: usize,
    /// 进程启动以来的累计行数：单次拉取常常是 0，只有累计数能说明「同步确实跑过」。
    pub pushed_total: usize,
    pub pulled_total: usize,
    /// `sync_state.revision`：变了说明本地库被拉取改写过，UI 要重载。
    pub revision: i64,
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
        let mut parts: Vec<String> = Vec::new();
        if self.last_ok_ms > 0 {
            let mut text = format!("{}前推送 {} 行", ago_text(self.last_ok_ms), self.last_rows);
            if self.pushed_total > self.last_rows {
                text.push_str(&format!("（累计 {} 行）", self.pushed_total));
            }
            parts.push(text);
        }
        if self.last_pull_ms > 0 {
            let mut text = format!("{}前拉取 {} 行", ago_text(self.last_pull_ms), self.last_pulled);
            if self.pulled_total > self.last_pulled {
                text.push_str(&format!("（累计 {} 行）", self.pulled_total));
            }
            parts.push(text);
        }
        if self.pending > 0 {
            parts.push(format!("待推 {} 行", self.pending));
        }
        if self.dead > 0 {
            parts.push(format!("死信 {} 行", self.dead));
        }
        if parts.is_empty() {
            return "等待首次同步".to_owned();
        }
        parts.join(" · ")
    }
}

fn ago_text(ms: i64) -> String {
    let seconds = (now_ms() - ms).max(0) / 1000;
    if seconds < 60 {
        format!("{seconds} 秒")
    } else if seconds < 3_600 {
        format!("{} 分钟", seconds / 60)
    } else {
        format!("{} 小时", seconds / 3_600)
    }
}

enum Command {
    Wake,
    /// 立即推 + 拉（设置页「立即同步」）。
    SyncNow,
    Stop,
}

pub struct SyncHandle {
    tx: Option<Sender<Command>>,
    rx: Receiver<Event>,
    status: Arc<Mutex<Status>>,
}

impl SyncHandle {
    /// 读一次配置并启动后台线程；未配置时线程空转，`status()` 会显示原因。
    pub fn start(db_path: PathBuf, platform: &'static str) -> Self {
        let (cmd_tx, cmd_rx) = channel::<Command>();
        let (evt_tx, evt_rx) = channel::<Event>();
        let status = Arc::new(Mutex::new(Status::default()));

        let cfg = read_config(&db_path);
        refresh_status(&status, &cfg, &db_path);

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

    /// 立刻推一次再拉一次（不等空闲周期）。
    pub fn sync_now(&self) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(Command::SyncNow);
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
    let mut last_pull_ms = 0_i64;
    // 指数退避：15s → 30s → 60s → 120s → 300s，一旦成功就复位。
    let mut backoff = RETRY_WAIT;
    loop {
        // 启动后的第一轮直接推，不等 25 秒超时：手机上打开 App 就能把积压的改动送出去。
        if first_round {
            first_round = false;
        } else {
            match rx.recv_timeout(wait) {
                Ok(Command::Stop) => break,
                // 有新改动时缩短退避，但不必立刻重连。
                Ok(Command::Wake) => backoff = RETRY_WAIT,
                Ok(Command::SyncNow) => last_pull_ms = 0,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }

        let cfg = read_config(&db_path);
        refresh_status(&status, &cfg, &db_path);
        let Some(cfg) = cfg.filter(|c| c.enabled) else {
            wait = IDLE_WAIT;
            continue;
        };

        // ---- 推送 ----
        match push_once(&db_path, &cfg, platform) {
            Ok(outcome) => {
                let left = count_outbox(&db_path);
                {
                    let mut s = status.lock().unwrap_or_else(|e| e.into_inner());
                    s.pending = left;
                    s.last_rows = outcome.accepted;
                    s.pushed_total = s.pushed_total.saturating_add(outcome.accepted);
                    if outcome.accepted > 0 {
                        s.last_ok_ms = now_ms();
                        s.last_error.clear();
                    }
                    s.dead = outcome.dead_total;
                    drop(s);
                }
                if outcome.dead > 0 {
                    log_line(&format!(
                        "[sync] {} 行连续失败进死信（共 {}）",
                        outcome.dead, outcome.dead_total
                    ));
                    let _ = tx.send(Event::DeadLettered(outcome.dead_total));
                }
                if outcome.accepted > 0 {
                    log_line(&format!(
                        "[sync] pushed {} rows, {left} left",
                        outcome.accepted
                    ));
                    let _ = tx.send(Event::Pushed);
                }
                wait = IDLE_WAIT;
                backoff = RETRY_WAIT;
            }
            Err(err) => {
                log_line(&format!("[sync] push failed: {err}"));
                let mut s = status.lock().unwrap_or_else(|e| e.into_inner());
                s.last_error = err.clone();
                s.pending = count_outbox(&db_path);
                s.dead = dead_letter_count(&db_path);
                drop(s);
                let _ = tx.send(Event::Failed(err));
                wait = backoff;
                backoff = (backoff * 2).min(RETRY_MAX);
                continue;
            }
        }

        // ---- 拉取 ----
        if now_ms() - last_pull_ms >= PULL_EVERY_MS {
            last_pull_ms = now_ms();
            match pull_all(&db_path, &cfg) {
                Ok(rows) => {
                    let revision = read_revision(&db_path);
                    {
                        let mut s = status.lock().unwrap_or_else(|e| e.into_inner());
                        s.last_pull_ms = now_ms();
                        s.last_pulled = rows;
                        s.pulled_total = s.pulled_total.saturating_add(rows);
                        s.revision = revision;
                        s.last_error.clear();
                        drop(s);
                    }
                    if rows > 0 {
                        log_line(&format!("[sync] pulled {rows} rows"));
                        let _ = tx.send(Event::Pulled(rows));
                    }
                }
                Err(err) => {
                    log_line(&format!("[sync] pull failed: {err}"));
                    let mut s = status.lock().unwrap_or_else(|e| e.into_inner());
                    s.last_error = err.clone();
                    drop(s);
                    let _ = tx.send(Event::Failed(err));
                    wait = backoff;
                    backoff = (backoff * 2).min(RETRY_MAX);
                }
            }
        }
    }
}

fn refresh_status(status: &Arc<Mutex<Status>>, cfg: &Option<Config>, db_path: &PathBuf) {
    let (pending, dead, revision) = snapshot_counts(db_path);
    let mut s = status.lock().unwrap_or_else(|e| e.into_inner());
    s.configured = cfg.is_some();
    s.enabled = cfg.as_ref().map(|c| c.enabled).unwrap_or(false);
    s.pending = pending;
    s.dead = dead;
    s.revision = revision;
}

fn snapshot_counts(db_path: &PathBuf) -> (usize, usize, i64) {
    let Ok(connection) = Connection::open(db_path) else {
        return (0, 0, 0);
    };
    let pending = connection
        .query_row("SELECT COUNT(*) FROM sync_outbox", [], |row| {
            row.get::<_, i64>(0)
        })
        .map(|n| n.max(0) as usize)
        .unwrap_or(0);
    let dead = connection
        .query_row("SELECT COUNT(*) FROM sync_dead_letter", [], |row| {
            row.get::<_, i64>(0)
        })
        .map(|n| n.max(0) as usize)
        .unwrap_or(0);
    let revision = read_state_i64(&connection, "revision");
    (pending, dead, revision)
}

/// 排查 / 手动同步用：推一次再拉一次，返回一句人话。
pub fn run_once(db_path: &PathBuf) -> Result<String, String> {
    install_crypto();
    // `--sync-once` 走的是 UI 之前的入口，库结构还没人初始化过，先补一遍。
    {
        let connection = Connection::open(db_path).map_err(|e| format!("打开本地库失败：{e}"))?;
        crate::init_schema(&connection);
        // 账号体系首次同步时整份推上去（正常启动流程里也会调，幂等）。
        seed_accounts_once(&connection);
    }
    // 命令行入口可能还没走过启动流程，顺手把外置配置导入一次。
    let _ = import_provision_file(db_path);
    let Some(cfg) = read_config(db_path) else {
        return Err("未配置同步令牌".to_owned());
    };
    if !cfg.enabled {
        return Err("同步未启用".to_owned());
    }
    let pushed = push_once(db_path, &cfg, "manual")?;
    let pulled = pull_all(db_path, &cfg)?;
    Ok(format!(
        "推送 {} 行（死信 +{}），拉取 {} 行",
        pushed.accepted, pushed.dead, pulled
    ))
}

struct PushOutcome {
    accepted: usize,
    dead: usize,
    dead_total: usize,
}

/// 取一批 outbox，推送成功后按行删除。
///
/// 服务端会逐行回报是否收下（`rejected_rows`）：被拒的行不能删，累计失败
/// 到 `MAX_ATTEMPTS` 就移进 `sync_dead_letter`，免得一条脏数据永远堵住队头。
fn push_once(db_path: &PathBuf, cfg: &Config, platform: &str) -> Result<PushOutcome, String> {
    let connection = Connection::open(db_path).map_err(|e| format!("打开本地库失败：{e}"))?;
    let _ = connection.busy_timeout(Duration::from_millis(3_000));

    let mut rows: Vec<(i64, String, String, i64)> = Vec::new();
    {
        let mut stmt = connection
            .prepare(
                "SELECT seq, tbl, payload, attempts FROM sync_outbox ORDER BY seq LIMIT ?1",
            )
            .map_err(|e| format!("读取 outbox 失败：{e}"))?;
        let mapped = stmt
            .query_map([PUSH_BATCH as i64], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3).unwrap_or(0),
                ))
            })
            .map_err(|e| format!("读取 outbox 失败：{e}"))?;
        for item in mapped.flatten() {
            rows.push(item);
        }
    }
    let dead_total = dead_letter_count(db_path);
    if rows.is_empty() {
        return Ok(PushOutcome {
            accepted: 0,
            dead: 0,
            dead_total,
        });
    }

    let mut changes: Map<String, Value> = Map::new();
    // 每张表里 payload 的顺序必须和发送的数组一致，服务端才好用下标回报被拒的行。
    let mut order: HashMap<String, Vec<(i64, i64)>> = HashMap::new();
    for (seq, tbl, payload, attempts) in &rows {
        let value: Value = serde_json::from_str(payload)
            .map_err(|e| format!("outbox 内容损坏（seq {seq}）：{e}"))?;
        changes
            .entry(tbl.clone())
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .map(|list| list.push(value));
        order.entry(tbl.clone()).or_default().push((*seq, *attempts));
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
    note_clock(&connection, &parsed);

    // ---- 哪些行被拒 ----
    let mut rejected: HashMap<String, Vec<i64>> = HashMap::new();
    if let Some(list) = parsed.get("rejected_rows").and_then(Value::as_array) {
        for item in list {
            let table = item
                .get("table")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            if let Some(index) = index_of(item) {
                rejected.entry(table).or_default().push(index);
            }
        }
    }
    let reported = parsed
        .get("rejected")
        .and_then(Value::as_object)
        .map(|map| {
            map.iter()
                .map(|(k, v)| (k.clone(), v.as_str().unwrap_or("被拒").to_owned()))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    // 老版本 Worker 没有 rejected_rows：退化成按表拒收（整表都不删）。
    if rejected.is_empty() && !reported.is_empty() {
        for (key, _) in &reported {
            let table = key.split(':').next().unwrap_or(key).to_owned();
            if let Some(list) = order.get(&table) {
                rejected
                    .entry(table)
                    .or_default()
                    .extend(0..list.len() as i64);
            }
        }
    }
    let reason: String = reported
        .first()
        .map(|(k, v)| format!("{k} → {v}"))
        .unwrap_or_else(|| "云端拒收".to_owned());

    // ---- 按行结算 ----
    let mut accepted: Vec<i64> = Vec::new();
    let mut retry: Vec<(i64, i64)> = Vec::new();
    let mut dead: Vec<i64> = Vec::new();
    for (table, list) in &order {
        let rejected_indexes = rejected.get(table).cloned().unwrap_or_default();
        for (index, (seq, attempts)) in list.iter().enumerate() {
            if rejected_indexes.contains(&(index as i64)) {
                if attempts + 1 >= MAX_ATTEMPTS {
                    dead.push(*seq);
                } else {
                    retry.push((*seq, attempts + 1));
                }
            } else {
                accepted.push(*seq);
            }
        }
    }

    let accepted_count = accepted.len();
    let dead_count = dead.len();
    let _ = connection.execute_batch("BEGIN IMMEDIATE");
    for seq in &accepted {
        let _ = connection.execute("DELETE FROM sync_outbox WHERE seq = ?1", [seq]);
    }
    for (seq, attempts) in &retry {
        let _ = connection.execute(
            "UPDATE sync_outbox SET attempts = ?1, last_error = ?2 WHERE seq = ?3",
            params![attempts, reason, seq],
        );
    }
    for seq in &dead {
        let _ = connection.execute(
            "INSERT INTO sync_dead_letter(tbl, pk, payload, error, created_at)
             SELECT tbl, pk, payload, ?2, ?3 FROM sync_outbox WHERE seq = ?1",
            params![seq, reason, now_ms()],
        );
        let _ = connection.execute("DELETE FROM sync_outbox WHERE seq = ?1", [seq]);
    }
    let _ = connection.execute_batch("COMMIT");

    Ok(PushOutcome {
        accepted: accepted_count,
        dead: dead_count,
        dead_total: dead_letter_count(db_path),
    })
}

fn index_of(item: &Value) -> Option<i64> {
    item.get("index").and_then(|v| {
        v.as_i64()
            .or_else(|| v.as_f64().map(|f| f as i64))
            .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
    })
}

/// 拉取到本地为止的全部增量，返回应用了多少行。
///
/// 除了时间戳 `pull_since`，还按表保存复合游标 `pull_cursors`（上一页最后
/// 一行的 `updated_at` 与主键）。一次 push 的批量行共用一个时间戳，只靠
/// `updated_at > since` 会漏掉同一毫秒里排在后面的行；带上游标后服务端用
/// `(updated_at, pk...) > (?, ?...)` 精确续读。
fn pull_all(db_path: &PathBuf, cfg: &Config) -> Result<usize, String> {
    let connection = Connection::open(db_path).map_err(|e| format!("打开本地库失败：{e}"))?;
    let _ = connection.busy_timeout(Duration::from_millis(3_000));
    let mut since = read_state_i64(&connection, "pull_since");
    let mut cursors = read_state_json(&connection, "pull_cursors");
    let mut total = 0_usize;

    for _ in 0..MAX_PULL_PAGES {
        let cursor_param = if cursors.as_object().map(|m| m.is_empty()).unwrap_or(true) {
            String::new()
        } else {
            format!("&cursor={}", url_encode(&cursors.to_string()))
        };
        let url = format!(
            "{}/v1/pull?since={since}&limit={PULL_PAGE}{cursor_param}",
            cfg.base_url.trim_end_matches('/')
        );
        let text = http_get(&url, &cfg.token)?;
        let parsed: Value = serde_json::from_str(&text).map_err(|e| format!("响应不是 JSON：{e}"))?;
        if parsed.get("ok").and_then(Value::as_bool) != Some(true) {
            return Err(parsed
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("云端拒绝")
                .to_owned());
        }
        note_clock(&connection, &parsed);

        let next_since = parsed
            .get("next_since")
            .and_then(Value::as_i64)
            .unwrap_or(since);
        // 服务端按表返回的新游标：有返回的表更新，没有返回的表保留旧游标。
        if let (Some(map), Some(store)) = (
            parsed.get("cursors").and_then(Value::as_object),
            cursors.as_object_mut(),
        ) {
            for (table, cursor) in map {
                if cursor.is_object() {
                    store.insert(table.clone(), cursor.clone());
                }
            }
        }
        let applied = match parsed.get("changes").and_then(Value::as_object) {
            Some(changes) if !changes.is_empty() => apply_changes(&connection, changes)?,
            _ => 0,
        };
        total += applied;
        // 先落游标再下一页：中途崩了最多重放一页，合并是幂等的。
        write_state_i64(&connection, "pull_since", next_since);
        write_state_json(&connection, "pull_cursors", &cursors);
        since = next_since;
        if !parsed.get("has_more").and_then(Value::as_bool).unwrap_or(false) {
            break;
        }
    }

    if total > 0 {
        bump_revision(&connection);
    }
    Ok(total)
}

/// URL 查询参数百分号编码（游标 JSON 里含 `{`、`"`、`,` 等字符）。
fn url_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// 读取 JSON 形式的设置值；不存在或解析失败时返回空对象。
fn read_state_json(connection: &Connection, key: &str) -> Value {
    connection
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![key],
            |row| row.get::<_, String>(0),
        )
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| Value::Object(Map::new()))
}

fn write_state_json(connection: &Connection, key: &str, value: &Value) {
    let _ = connection.execute(
        "INSERT INTO settings(key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value.to_string()],
    );
}

/// 把一批远端行合并进本地库：本地还有未推送的改动时一律以本地为准。
fn apply_changes(connection: &Connection, changes: &Map<String, Value>) -> Result<usize, String> {
    let started = connection.execute_batch("BEGIN IMMEDIATE");
    if started.is_err() {
        return Err("本地库忙，稍后重试".to_owned());
    }
    let mut applied = 0_usize;
    for (table, rows) in changes {
        let Some(rows) = rows.as_array() else {
            continue;
        };
        for row in rows {
            let key = row_key(table, row);
            if key.is_empty() {
                continue;
            }
            // 本机这一行还没推出去 → 本地更新，忽略远端。
            if has_pending(connection, table, &key) {
                continue;
            }
            let remote_ts = row
                .get("updated_at")
                .and_then(Value::as_i64)
                .unwrap_or_default();
            if remote_ts <= local_version(connection, table, &key) {
                continue;
            }
            let deleted = row.get("deleted").and_then(Value::as_i64).unwrap_or(0) == 1;
            let outcome = if deleted {
                delete_row(connection, table, row)
            } else {
                upsert_row(connection, table, row)
            };
            if outcome.is_err() {
                let _ = connection.execute_batch("ROLLBACK");
                return Ok(applied);
            }
            set_version(connection, table, &key, remote_ts);
            applied += 1;
        }
    }
    if connection.execute_batch("COMMIT").is_err() {
        let _ = connection.execute_batch("ROLLBACK");
        return Err("提交拉取结果失败".to_owned());
    }
    Ok(applied)
}

/// 各表的主键拼成一个字符串，和 outbox 里 `pk` 的写法保持一致。
pub fn row_key(table: &str, row: &Value) -> String {
    let text = |key: &str| {
        row.get(key)
            .map(|v| match v {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                other => other.to_string(),
            })
            .unwrap_or_default()
    };
    match table {
        "orders" => text("id"),
        "tickets" => format!(
            "{}|{}|{}",
            text("order_id"),
            text("kind"),
            text("number")
        ),
        "sellers" | "stores" => text("name"),
        "accounts" => text("username"),
        "licenses" => text("account"),
        "manage_users" => text("account"),
        "user_limits" => format!("{}|{}", text("account"), text("digits")),
        "settings" => text("key"),
        "draws" => text("id"),
        _ => String::new(),
    }
}

fn upsert_row(connection: &Connection, table: &str, row: &Value) -> rusqlite::Result<()> {
    let s = |key: &str| {
        row.get(key)
            .map(|v| match v {
                Value::String(text) => text.clone(),
                Value::Null => String::new(),
                other => other.to_string(),
            })
            .unwrap_or_default()
    };
    let f = |key: &str| row.get(key).and_then(Value::as_f64).unwrap_or_default();
    let i = |key: &str| {
        row.get(key)
            .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|x| x as i64)))
            .unwrap_or_default()
    };
    match table {
        "orders" => connection.execute(
            "INSERT INTO orders(id, date, seller, customer, total, commission, redeemed, voided, qr_token, ticket_no, voided_at, redeemed_at, remark)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
             ON CONFLICT(id) DO UPDATE SET
                date = excluded.date, seller = excluded.seller, customer = excluded.customer,
                total = excluded.total, commission = excluded.commission,
                redeemed = excluded.redeemed, voided = excluded.voided,
                qr_token = excluded.qr_token, ticket_no = excluded.ticket_no,
                voided_at = excluded.voided_at, redeemed_at = excluded.redeemed_at,
                remark = excluded.remark",
            params![
                s("id"),
                s("date"),
                s("seller"),
                s("customer"),
                f("total"),
                f("commission"),
                i("redeemed"),
                i("voided"),
                s("qr_token"),
                s("ticket_no"),
                s("voided_at"),
                s("redeemed_at"),
                s("remark")
            ],
        ),
        "tickets" => {
            // 本地 tickets 的自增 id 没有业务含义，先删同号再插，避免重复行。
            connection.execute(
                "DELETE FROM tickets WHERE order_id = ?1 AND kind = ?2 AND number = ?3",
                params![s("order_id"), s("kind"), s("number")],
            )?;
            connection.execute(
                "INSERT INTO tickets(order_id, kind, number, quantity) VALUES (?1, ?2, ?3, ?4)",
                params![s("order_id"), s("kind"), s("number"), i("quantity")],
            )
        }
        "sellers" => connection.execute(
            "INSERT INTO sellers(name, store, commission_rate, active) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(name) DO UPDATE SET
                store = excluded.store, commission_rate = excluded.commission_rate,
                active = excluded.active",
            params![s("name"), s("store"), f("commission_rate"), i("active")],
        ),
        "stores" => connection.execute(
            "INSERT INTO stores(name, manager, license_end, monthly_sales)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(name) DO UPDATE SET
                manager = excluded.manager, license_end = excluded.license_end,
                monthly_sales = excluded.monthly_sales",
            params![s("name"), s("manager"), s("license_end"), f("monthly_sales")],
        ),
        "accounts" => connection.execute(
            "INSERT INTO accounts(username, password, store, role, position)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(username) DO UPDATE SET
                password = excluded.password, store = excluded.store,
                role = excluded.role, position = excluded.position",
            params![s("username"), s("password"), s("store"), s("role"), i("position")],
        ),
        "manage_users" => connection.execute(
            "INSERT INTO manage_users(account, name, commission, license_start, license_end, active, position)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(account) DO UPDATE SET
                name = excluded.name, commission = excluded.commission,
                license_start = excluded.license_start, license_end = excluded.license_end,
                active = excluded.active, position = excluded.position",
            params![
                s("account"),
                s("name"),
                s("commission"),
                s("license_start"),
                s("license_end"),
                i("active"),
                i("position")
            ],
        ),
        // 只读镜像：后台写给「没有档案行」的账号（管理员）。本机不写这张表，
        // 所以 push 侧没有对应分支。
        "licenses" => connection.execute(
            "INSERT INTO licenses(account, license_start, license_end, active)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(account) DO UPDATE SET
                license_start = excluded.license_start, license_end = excluded.license_end,
                active = excluded.active",
            params![s("account"), s("license_start"), s("license_end"), i("active")],
        ),
        "user_limits" => connection.execute(
            "INSERT INTO user_limits(account, digits, limit_value) VALUES (?1, ?2, ?3)
             ON CONFLICT(account, digits) DO UPDATE SET limit_value = excluded.limit_value",
            params![s("account"), i("digits"), i("limit_value")],
        ),
        "draws" => connection.execute(
            "INSERT INTO draws(id, draw_date, limit_two, limit_four, lock_at, first, second, third, locked)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
                draw_date = excluded.draw_date, limit_two = excluded.limit_two,
                limit_four = excluded.limit_four, lock_at = excluded.lock_at,
                first = excluded.first, second = excluded.second, third = excluded.third,
                locked = excluded.locked",
            params![
                s("id"), s("draw_date"), i("limit_two"), i("limit_four"), s("lock_at"),
                s("first"), s("second"), s("third"), s("locked"),
            ],
        ),
        "settings" => {
            let key = s("key");
            if key == "rules" {
                apply_rules(connection, &s("value"))?;
                Ok(0)
            } else if key.starts_with("sync") {
                // 同步配置跟着设备走，不跨设备覆盖。
                Ok(0)
            } else {
                connection.execute(
                    "INSERT INTO settings(key, value) VALUES (?1, ?2)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    params![key, s("value")],
                )
            }
        }
        _ => Ok(0),
    }
    .map(|_| ())
}

fn delete_row(connection: &Connection, table: &str, row: &Value) -> rusqlite::Result<()> {
    let s = |key: &str| {
        row.get(key)
            .map(|v| match v {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            })
            .unwrap_or_default()
    };
    let i = |key: &str| {
        row.get(key)
            .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|x| x as i64)))
            .unwrap_or_default()
    };
    match table {
        "orders" => {
            // tickets 没有外键，删单时一起清。
            connection.execute("DELETE FROM tickets WHERE order_id = ?1", params![s("id")])?;
            connection.execute("DELETE FROM orders WHERE id = ?1", params![s("id")])
        }
        "tickets" => connection.execute(
            "DELETE FROM tickets WHERE order_id = ?1 AND kind = ?2 AND number = ?3",
            params![s("order_id"), s("kind"), s("number")],
        ),
        "sellers" => connection.execute("DELETE FROM sellers WHERE name = ?1", params![s("name")]),
        "stores" => connection.execute("DELETE FROM stores WHERE name = ?1", params![s("name")]),
        "accounts" => {
            // 外键级联只在本机开着 foreign_keys 时生效，这里显式清一遍更保险。
            connection.execute("DELETE FROM user_limits WHERE account = ?1", params![s("username")])?;
            connection.execute(
                "DELETE FROM manage_users WHERE account = ?1",
                params![s("username")],
            )?;
            connection.execute("DELETE FROM accounts WHERE username = ?1", params![s("username")])
        }
        "manage_users" => {
            connection.execute("DELETE FROM user_limits WHERE account = ?1", params![s("account")])?;
            connection.execute(
                "DELETE FROM manage_users WHERE account = ?1",
                params![s("account")],
            )
        }
        "licenses" => connection.execute(
            "DELETE FROM licenses WHERE account = ?1",
            params![s("account")],
        ),
        "user_limits" => connection.execute(
            "DELETE FROM user_limits WHERE account = ?1 AND digits = ?2",
            params![s("account"), i("digits")],
        ),
        "draws" => connection.execute("DELETE FROM draws WHERE id = ?1", params![s("id")]),
        "settings" => Ok(0),
        _ => Ok(0),
    }
    .map(|_| ())
}

/// 把 `settings.rules` 的整体 JSON 拆回各个键；只认白名单，避免被别的键覆盖。
fn apply_rules(connection: &Connection, text: &str) -> rusqlite::Result<()> {
    let Ok(parsed) = serde_json::from_str::<Value>(text) else {
        return Ok(());
    };
    let Some(map) = parsed.as_object() else {
        return Ok(());
    };
    for key in RULE_KEYS {
        let Some(value) = map.get(*key) else {
            continue;
        };
        let text = match value {
            Value::String(text) => text.clone(),
            Value::Number(number) => number.to_string(),
            Value::Bool(flag) => (if *flag { "1" } else { "0" }).to_owned(),
            // locked_numbers 是一组号码，落库时展开成逗号分隔，App 启动时解析回列表。
            Value::Array(items) => items
                .iter()
                .filter_map(|item| item.as_str())
                .collect::<Vec<_>>()
                .join(","),
            _ => continue,
        };
        connection.execute(
            "INSERT INTO settings(key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, text],
        )?;
    }
    Ok(())
}

fn has_pending(connection: &Connection, table: &str, key: &str) -> bool {
    connection
        .query_row(
            "SELECT 1 FROM sync_outbox WHERE tbl = ?1 AND pk = ?2 LIMIT 1",
            params![table, key],
            |_| Ok(()),
        )
        .is_ok()
}

fn local_version(connection: &Connection, table: &str, key: &str) -> i64 {
    connection
        .query_row(
            "SELECT updated_at FROM sync_row_version WHERE tbl = ?1 AND pk = ?2",
            params![table, key],
            |row| row.get::<_, i64>(0),
        )
        .unwrap_or(0)
}

fn set_version(connection: &Connection, table: &str, key: &str, ts: i64) {
    let _ = connection.execute(
        "INSERT INTO sync_row_version(tbl, pk, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(tbl, pk) DO UPDATE SET updated_at = excluded.updated_at",
        params![table, key, ts],
    );
}

/// 本地改了某一行：记下它的版本，之后拉取时更旧的远端行就不会覆盖它。
pub fn note_local_version(connection: &Connection, table: &str, key: &str, ts: i64) {
    set_version(connection, table, key, ts);
}

fn read_state_i64(connection: &Connection, key: &str) -> i64 {
    connection
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [key],
            |row| row.get::<_, String>(0),
        )
        .ok()
        .and_then(|text| text.parse::<i64>().ok())
        .unwrap_or(0)
}

/// 本机相对服务器的时钟偏差（毫秒）。锁单倒计时统一用它校准，
/// 避免各设备本机时间不一致导致剩余时间对不上。
pub fn clock_offset_ms(connection: &Connection) -> i64 {
    read_state_i64(connection, "clock_offset")
}

/// 用服务器下发的 UTC 毫秒校准本机时钟；供登录成功后立即调用。
/// 与 pull/push 响应里的 note_clock 同源，偏差小于 2 秒不写。
pub fn note_server_time(connection: &Connection, server_ms: i64) {
    note_clock(connection, &json!({ "server_time": server_ms }));
}

fn write_state_i64(connection: &Connection, key: &str, value: i64) {
    let _ = connection.execute(
        "INSERT INTO sync_state(key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value.to_string()],
    );
}

fn read_revision(db_path: &PathBuf) -> i64 {
    let Ok(connection) = Connection::open(db_path) else {
        return 0;
    };
    read_state_i64(&connection, "revision")
}

fn bump_revision(connection: &Connection) {
    let next = read_state_i64(connection, "revision") + 1;
    write_state_i64(connection, "revision", next);
}

/// 用服务端时间校准本机时钟偏差，写进 `sync_state.clock_offset`。
///
/// 冲突判定全看 `updated_at`，设备时间偏几分钟就会永远赢（或永远输）。
fn note_clock(connection: &Connection, parsed: &Value) {
    let Some(server) = parsed.get("server_time").and_then(Value::as_i64) else {
        return;
    };
    let drift = server - now_ms();
    // 网络往返有几十到几百毫秒误差，超过 2 秒才认为真的偏了。
    if drift.abs() > 2_000 {
        write_state_i64(connection, "clock_offset", drift);
    }
}

/// 打时间戳用：本机时间 + 校准过的偏差。
pub fn stamp_ms(connection: &Connection) -> i64 {
    now_ms() + read_state_i64(connection, "clock_offset")
}

/// 首次启用同步时把账号体系整体推一次，否则新设备拉不到登录账号。
pub fn seed_accounts_once(connection: &Connection) {
    if read_state_i64(connection, "accounts_seeded") == 1 {
        return;
    }
    let now = stamp_ms(connection);
    let _ = connection.execute_batch("BEGIN IMMEDIATE");
    let mut queued = 0_usize;
    {
        let mut collect = |table: &str, sql: &str, key_of: &dyn Fn(&rusqlite::Row) -> (String, Value)| {
            let Ok(mut stmt) = connection.prepare(sql) else {
                return;
            };
            let Ok(rows) = stmt.query_map([], |row| Ok(key_of(row))) else {
                return;
            };
            for (key, mut payload) in rows.flatten() {
                if let Some(map) = payload.as_object_mut() {
                    map.insert("updated_at".to_owned(), json!(now));
                }
                let _ = connection.execute(
                    "DELETE FROM sync_outbox WHERE tbl = ?1 AND pk = ?2",
                    params![table, key],
                );
                let _ = connection.execute(
                    "INSERT INTO sync_outbox(tbl, pk, payload, created_at) VALUES (?1, ?2, ?3, ?4)",
                    params![table, key, payload.to_string(), now],
                );
                set_version(connection, table, &key, now);
                queued += 1;
            }
        };
        collect(
            "accounts",
            "SELECT username, password, store, role, position FROM accounts ORDER BY position",
            &|row| {
                (
                    row.get::<_, String>(0).unwrap_or_default(),
                    json!({
                        "username": row.get::<_, String>(0).unwrap_or_default(),
                        "password": row.get::<_, String>(1).unwrap_or_default(),
                        "store": row.get::<_, String>(2).unwrap_or_default(),
                        "role": row.get::<_, String>(3).unwrap_or_default(),
                        "position": row.get::<_, i64>(4).unwrap_or_default(),
                    }),
                )
            },
        );
        collect(
            "manage_users",
            "SELECT account, name, commission, license_start, license_end, active, position
             FROM manage_users ORDER BY position",
            &|row| {
                (
                    row.get::<_, String>(0).unwrap_or_default(),
                    json!({
                        "account": row.get::<_, String>(0).unwrap_or_default(),
                        "name": row.get::<_, String>(1).unwrap_or_default(),
                        "commission": row.get::<_, String>(2).unwrap_or_default(),
                        "license_start": row.get::<_, String>(3).unwrap_or_default(),
                        "license_end": row.get::<_, String>(4).unwrap_or_default(),
                        "active": row.get::<_, i64>(5).unwrap_or_default(),
                        "position": row.get::<_, i64>(6).unwrap_or_default(),
                    }),
                )
            },
        );
        collect(
            "user_limits",
            "SELECT account, digits, limit_value FROM user_limits",
            &|row| {
                let account = row.get::<_, String>(0).unwrap_or_default();
                let digits = row.get::<_, i64>(1).unwrap_or_default();
                (
                    format!("{account}|{digits}"),
                    json!({
                        "account": account,
                        "digits": digits,
                        "limit_value": row.get::<_, i64>(2).unwrap_or_default(),
                    }),
                )
            },
        );
    }
    write_state_i64(connection, "accounts_seeded", 1);
    if connection.execute_batch("COMMIT").is_ok() && queued > 0 {
        log_line(&format!("[sync] seeded {queued} account rows"));
    }
}

#[allow(deprecated)]
fn install_crypto() {
    // ureq 用的是 rustls-no-provider，必须显式装一次 ring 后端。
    // OnceLock 保证进程内只装一次：重复 install_default 会返回 Err，
    // 但每次登录都跑一遍纯属浪费，也避免多线程同时抢初始化。
    CRYPTO_READY.get_or_init(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

/// 全局唯一 Agent：ureq 的 Agent 克隆共享连接池，登录和同步复用同一个
/// 实例才能把 TLS 握手摊薄到一次。每次请求新建 Agent = 每次重新握手，
/// 从大陆访问 Cloudflare 这一下就是 0.4–0.6 秒。
static CRYPTO_READY: OnceLock<()> = OnceLock::new();
static SHARED_AGENT: OnceLock<ureq::Agent> = OnceLock::new();

fn agent() -> &'static ureq::Agent {
    install_crypto();
    SHARED_AGENT.get_or_init(|| {
        let tls = ureq::tls::TlsConfig::builder()
            .root_certs(ureq::tls::RootCerts::WebPki)
            .build();
        let config = ureq::Agent::config_builder()
            .tls_config(tls)
            .timeout_global(Some(Duration::from_secs(20)))
            .build();
        config.into()
    })
}

/// 启动时后台预热连接：/v1/health 不需要令牌，比登录请求轻。
/// 用户填账号密码的几秒里 TCP+TLS 已经建好，点登录时直接复用，
/// 省掉最慢的那段握手。结果不重要，失败由真正的登录请求自己报错。
pub fn warmup_async(base_url: &str) {
    let url = format!("{}/v1/health", base_url.trim_end_matches('/'));
    let spawned = std::thread::Builder::new()
        .name("sanbiao-warmup".to_owned())
        .spawn(move || {
            if let Ok(mut response) = agent().get(&url).call() {
                let _ = response.body_mut().read_to_string();
            }
        });
    if let Err(err) = spawned {
        log_line(&format!("[warmup] 无法启动预热线程: {err}"));
    }
}

fn http_post(url: &str, token: &str, body: &str) -> Result<String, String> {
    let mut response = agent()
        .post(url)
        .header("Authorization", &format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .send(body)
        .map_err(|e| describe(&e))?;
    response
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("读取响应失败：{e}"))
}

/// 登录专用 POST：保留非 2xx 的响应体。ureq 默认把 4xx/5xx 直接变成 Err，
/// 会把服务器返回的「账号或密码错误」吞掉，只在界面上留下 HTTP 401。
/// 这里只对当前请求关掉状态码转错误，不影响同步通道原有的失败口径。
fn http_post_login(url: &str, token: &str, body: &str) -> Result<(u16, String), String> {
    let mut response = agent()
        .post(url)
        .header("Authorization", &format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .config()
        .http_status_as_error(false)
        .build()
        .send(body)
        .map_err(|e| describe(&e))?;
    let status = response.status().as_u16();
    let text = response
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("读取响应失败：{e}"))?;
    Ok((status, text))
}

fn http_get(url: &str, token: &str) -> Result<String, String> {
    let mut response = agent()
        .get(url)
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|e| describe(&e))?;
    response
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("读取响应失败：{e}"))
}

fn describe(err: &ureq::Error) -> String {
    match err {
        ureq::Error::StatusCode(code) => format!("HTTP {code}"),
        other => format!("{other}"),
    }
}

/* ------------------------------------------------------------------ 登录校验 */

/// 后台下发的许可镜像；None 表示没有期限行，按「放行」处理。
#[derive(Clone, Debug)]
pub struct AuthLicense {
    pub license_start: String,
    pub license_end: String,
    pub active: bool,
}

/// 一次登录校验的结果（后台线程 → UI）。账号密码一律由服务器裁决，
/// 本地旧副本哪怕还在，也不能让一个后台已删除/改密的账号登录。
#[derive(Clone, Debug)]
pub enum LoginOutcome {
    /// 校验通过，带回后台的账号画像（不含密码）与许可行。
    Authenticated {
        username: String,
        store: String,
        role: String,
        position: i64,
        license: Option<AuthLicense>,
        /// 服务器下发的 UTC 毫秒时间，用于校准各设备的锁单倒计时基准。
        server_time: i64,
        /// 登录成功后服务器下发的同步令牌；新设备无需预置 sync.json。
        sync_token: String,
    },
    /// 服务器明确拒绝：账号不存在、密码不符或账号已删除（带服务器文案）。
    BadCredentials(String),
    /// 断网 / 未配置令牌 / 服务器异常——一律禁止登录，绝不用本地缓存兜底。
    Error(String),
}

/// 向服务器发起一次登录校验。ureq 是阻塞的，放到专用后台线程；
/// 调用方持有返回的 Receiver，在渲染循环里 try_recv 取结果。
pub fn login_async(
    base_url: &str,
    token: &str,
    username: &str,
    password: &str,
) -> Receiver<LoginOutcome> {
    let (tx, rx) = channel();
    let url = format!("{}/v1/auth/login", base_url.trim_end_matches('/'));
    let token = token.to_owned();
    let username = username.to_owned();
    let password = password.to_owned();
    let spawned = std::thread::Builder::new()
        .name("sanbiao-login".to_owned())
        .spawn(move || {
            let outcome = login_once(&url, &token, &username, &password);
            let _ = tx.send(outcome);
        });
    if spawned.is_err() {
        // 线程都起不来时也要给 UI 一个明确结果，否则登录按钮会永远转圈。
        let (tx2, rx2) = channel();
        let _ = tx2.send(LoginOutcome::Error("无法启动校验线程".to_owned()));
        return rx2;
    }
    rx
}

fn login_once(url: &str, _token: &str, username: &str, password: &str) -> LoginOutcome {
    // 登录接口本身不需要本地令牌：服务器直接查 D1 校验账号密码，
    // 通过后会把同步令牌随响应下发。缺令牌不再挡在登录门口。
    let body = json!({ "username": username, "password": password }).to_string();
    let (status, text) = match http_post_login(url, _token, &body) {
        Ok(response) => response,
        Err(_err) => {
            // 断网 / 服务器不可达：用和「服务器返回错误」不同的文案，方便区分。
            // 断网一律拦住，绝不使用本地缓存放行。
            return LoginOutcome::Error("网络连接失败，请检查网络后重试".to_owned());
        }
    };
    parse_login_response_with_status(status, &text)
}

/// 服务器响应里的 error 文案；非 JSON 时留空，由调用方兜底展示 HTTP 状态。
fn response_error_reason(text: &str) -> String {
    serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|value| {
            value
                .get("error")
                .and_then(|error| error.as_str())
                .map(|reason| reason.to_owned())
        })
        .unwrap_or_default()
}

/// 结合 HTTP 状态判断失败类型：401 是账号密码被拒（令牌自身错误也是 401，
/// 要通过文案区分），其他非 2xx 是服务器/网络异常，绝不当成凭据错误。
fn parse_login_response_with_status(status: u16, text: &str) -> LoginOutcome {
    if status == 401 {
        let reason = response_error_reason(text);
        let lower = reason.to_ascii_lowercase();
        if lower.contains("bearer") || lower.contains("token") || reason.contains("未授权") {
            return LoginOutcome::Error("服务器令牌校验失败，请联系管理员".to_owned());
        }
        return LoginOutcome::BadCredentials("账号或密码错误".to_owned());
    }
    if !(200..300).contains(&status) {
        let reason = response_error_reason(text);
        if !reason.is_empty() {
            return LoginOutcome::Error(reason);
        }
        return LoginOutcome::Error(if status >= 500 {
            format!("服务器暂时不可用（HTTP {status}），请稍后重试")
        } else {
            format!("服务器返回错误（HTTP {status}），请稍后重试")
        });
    }
    parse_login_response(text)
}

/// 纯解析：服务器响应 → 登录结果。抽出来单独测试「拒绝 / 成功 / 坏响应」三条路。
fn parse_login_response(text: &str) -> LoginOutcome {
    let value: Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(_) => return LoginOutcome::Error("服务器返回异常，请稍后重试".to_owned()),
    };
    match value.get("ok").and_then(|v| v.as_bool()) {
        Some(true) => {}
        // 服务器明确返回 ok:false —— 账号密码被拒（账号不存在/密码不符/已删）。
        Some(false) => {
            let reason = value
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("账号或密码不正确")
                .to_owned();
            return LoginOutcome::BadCredentials(reason);
        }
        // 缺 ok 字段或结构异常一律当错误处理，绝不误判成「凭据错误」，
        // 更不能被当成放行。
        None => return LoginOutcome::Error("服务器返回异常，请稍后重试".to_owned()),
    }
    let account = match value.get("account") {
        Some(account) => account,
        None => return LoginOutcome::Error("服务器返回缺少账号信息".to_owned()),
    };
    let license = value.get("license").and_then(|lic| {
        if lic.is_null() {
            None
        } else {
            Some(AuthLicense {
                license_start: lic.get("license_start").and_then(|v| v.as_str()).unwrap_or("").to_owned(),
                license_end: lic.get("license_end").and_then(|v| v.as_str()).unwrap_or("").to_owned(),
                active: lic.get("active").and_then(|v| v.as_bool()).unwrap_or(true),
            })
        }
    });
    LoginOutcome::Authenticated {
        username: account.get("username").and_then(|v| v.as_str()).unwrap_or("").to_owned(),
        store: account.get("store").and_then(|v| v.as_str()).unwrap_or("").to_owned(),
        role: account.get("role").and_then(|v| v.as_str()).unwrap_or("employee").to_owned(),
        position: account.get("position").and_then(|v| v.as_i64()).unwrap_or(0),
        license,
        // 服务器 UTC 毫秒；响应缺失时为 0，调用方据此决定是否校准。
        server_time: value.get("server_time").and_then(|v| v.as_i64()).unwrap_or(0),
        // 新版本 Worker 在登录成功时下发；老版本缺失时保持空，由 sync.json 兜底。
        sync_token: value
            .get("sync_token")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_owned(),
    }
}

/* ------------------------------------------------------------------ 修改密码 */

/// 改密结果（后台线程 → UI）。与登录一样，密码由服务器 D1 裁决。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChangePasswordOutcome {
    /// 改密成功，带回服务器时间用于校准与服务器生成的新密码哈希。
    Ok {
        server_time: i64,
        password_hash: String,
    },
    /// 旧密码不符 / 账号不存在 / 新密码不合规（服务器明确拒绝）。
    Rejected(String),
    /// 断网 / 令牌错误 / 服务器异常。
    Error(String),
}

/// 向服务器发起一次改密请求。ureq 阻塞，放到专用后台线程；
/// 调用方在渲染循环里 `try_recv` 取结果。
pub fn change_password_async(
    base_url: &str,
    token: &str,
    username: &str,
    old_password: &str,
    new_password: &str,
) -> Receiver<ChangePasswordOutcome> {
    let (tx, rx) = channel();
    let url = format!("{}/v1/auth/change-password", base_url.trim_end_matches('/'));
    let token = token.to_owned();
    let username = username.to_owned();
    let old_password = old_password.to_owned();
    let new_password = new_password.to_owned();
    let spawned = std::thread::Builder::new()
        .name("sanbiao-change-pwd".to_owned())
        .spawn(move || {
            let outcome = change_password_once(
                &url,
                &token,
                &username,
                &old_password,
                &new_password,
            );
            let _ = tx.send(outcome);
        });
    if spawned.is_err() {
        let (tx2, rx2) = channel();
        let _ = tx2.send(ChangePasswordOutcome::Error("无法启动改密线程".to_owned()));
        return rx2;
    }
    rx
}

fn change_password_once(
    url: &str,
    token: &str,
    username: &str,
    old_password: &str,
    new_password: &str,
) -> ChangePasswordOutcome {
    let body = json!({
        "username": username,
        "old_password": old_password,
        "new_password": new_password,
    })
    .to_string();
    let (status, text) = match http_post_login(url, token, &body) {
        Ok(response) => response,
        Err(err) => {
            return ChangePasswordOutcome::Error(format!("无法连接服务器：{err}"));
        }
    };
    parse_change_password_response(status, &text)
}

/// 纯解析：结合 HTTP 状态与响应体判断改密结果，抽出来单独测试。
/// 401 里若带令牌字样说明是令牌错误（Error），否则是旧密码不符（Rejected）。
fn parse_change_password_response(status: u16, text: &str) -> ChangePasswordOutcome {
    let reason = response_error_reason(text);
    if status == 401 {
        let lower = reason.to_ascii_lowercase();
        if lower.contains("bearer") || lower.contains("token") || reason.contains("未授权") {
            return ChangePasswordOutcome::Error("服务器令牌校验失败，请联系管理员".to_owned());
        }
        return ChangePasswordOutcome::Rejected(reason);
    }
    if !(200..300).contains(&status) {
        return ChangePasswordOutcome::Error(if reason.is_empty() {
            format!("服务器改密失败（HTTP {status}）")
        } else {
            reason
        });
    }
    let value: Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(_) => return ChangePasswordOutcome::Error("服务器返回异常，请稍后重试".to_owned()),
    };
    match value.get("ok").and_then(|v| v.as_bool()) {
        Some(true) => ChangePasswordOutcome::Ok {
            server_time: value.get("server_time").and_then(|v| v.as_i64()).unwrap_or(0),
            // 新版本 Worker 返回新密码的 p2$ 哈希；老版本没有该字段时为空串，
            // 由调用方用同一算法在本地生成（见 poll_password_change）。
            password_hash: value
                .get("password_hash")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_owned(),
        },
        _ => ChangePasswordOutcome::Rejected(if reason.is_empty() {
            "改密失败，请重试".to_owned()
        } else {
            reason
        }),
    }
}

/* ------------------------------------------------------------------ 版本检查 */

/// 后台「版本发布」生成的线上清单地址（admin 后台静态目录）。
pub const DEFAULT_UPDATE_URL: &str = "https://admin.sanbiaolaoduo.com/download/version.json";

/// 线上版本清单（后台 `public/download/version.json`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateInfo {
    pub version_code: u32,
    pub version_name: String,
    pub apk_url: String,
    pub sha256: String,
    pub notes: String,
    pub min_version_code: u32,
    pub published_at: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateCheckOutcome {
    /// 线上有比本机更新的版本。
    Available(UpdateInfo),
    /// 已是最新，或清单本身不合法（静默忽略）。
    UpToDate,
    Error(String),
}

/// 是否需要弹更新窗：不提示 / 可选更新 / 强制更新。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdatePrompt {
    None,
    Optional,
    Forced,
}

/// 解析线上版本清单；字段缺失、类型不对或下载地址不是 http(s) 都视为无效。
pub fn parse_update_manifest(text: &str) -> Result<UpdateInfo, String> {
    let value: Value = serde_json::from_str(text)
        .map_err(|e| format!("版本清单不是合法 JSON：{e}"))?;
    let version_code = value
        .get("versionCode")
        .and_then(Value::as_u64)
        .ok_or_else(|| "缺少 versionCode".to_owned())?;
    if version_code == 0 || version_code > u32::MAX as u64 {
        return Err("versionCode 无效".to_owned());
    }
    let version_name = value
        .get("versionName")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    if version_name.is_empty() {
        return Err("缺少 versionName".to_owned());
    }
    let apk_url = value
        .get("apkUrl")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    if !(apk_url.starts_with("https://") || apk_url.starts_with("http://")) {
        return Err("apkUrl 无效".to_owned());
    }
    let sha256 = value
        .get("sha256")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    let notes = value
        .get("notes")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    let min_version_code = value
        .get("minVersionCode")
        .and_then(Value::as_u64)
        .unwrap_or(0)
        .min(u32::MAX as u64) as u32;
    let published_at = value
        .get("publishedAt")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    Ok(UpdateInfo {
        version_code: version_code as u32,
        version_name,
        apk_url,
        sha256,
        notes,
        min_version_code,
        published_at,
    })
}

/// 根据当前版本、用户跳过的版本和线上清单决定是否提示更新。
/// 线上不比本机新 → 不提示；本机低于最低可用版本 → 强制；该版本已点过「稍后」→ 不提示。
pub fn update_prompt(current_code: u32, skipped_code: u32, info: &UpdateInfo) -> UpdatePrompt {
    if info.version_code <= current_code {
        return UpdatePrompt::None;
    }
    if current_code < info.min_version_code {
        return UpdatePrompt::Forced;
    }
    if info.version_code == skipped_code {
        return UpdatePrompt::None;
    }
    UpdatePrompt::Optional
}

/// 启动时后台查一次线上版本清单；网络失败只回 Error，由调用方静默忽略。
pub fn check_update_async(url: &str, current_code: u32) -> Receiver<UpdateCheckOutcome> {
    let (tx, rx) = channel();
    let url = url.to_owned();
    let spawned = std::thread::Builder::new()
        .name("sanbiao-update".to_owned())
        .spawn(move || {
            let outcome = check_update_once(&url, current_code);
            let _ = tx.send(outcome);
        });
    if spawned.is_err() {
        let (tx2, rx2) = channel();
        let _ = tx2.send(UpdateCheckOutcome::Error("无法启动版本检查线程".to_owned()));
        return rx2;
    }
    rx
}

fn check_update_once(url: &str, current_code: u32) -> UpdateCheckOutcome {
    let mut response = match agent().get(url).call() {
        Ok(response) => response,
        Err(err) => return UpdateCheckOutcome::Error(describe(&err)),
    };
    let text = match response.body_mut().read_to_string() {
        Ok(text) => text,
        Err(err) => return UpdateCheckOutcome::Error(format!("读取版本清单失败：{err}")),
    };
    match parse_update_manifest(&text) {
        Ok(info) if info.version_code > current_code => UpdateCheckOutcome::Available(info),
        Ok(_) => UpdateCheckOutcome::UpToDate,
        Err(err) => UpdateCheckOutcome::Error(err),
    }
}

/* ------------------------------------------------------------ 更新包下载校验 */

/// 应用内下载更新包并校验 SHA-256 的结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateDownloadOutcome {
    /// 下载完成且摘要一致，文件已落在该路径。
    Ready(String),
    /// 摘要不一致：安装包被篡改或下载损坏，拒绝安装。
    HashMismatch { expected: String, actual: String },
    /// 网络或写文件失败。
    Error(String),
}

/// 校验下载内容是否与清单里的 SHA-256 一致；空摘要视为清单无效。
pub fn verify_update_digest(bytes: &[u8], expected: &str) -> Result<(), (String, String)> {
    let expected_norm = expected.trim().to_ascii_lowercase();
    let actual = crate::password::sha256_hex(bytes);
    if expected_norm.is_empty() || actual != expected_norm {
        return Err((expected_norm, actual));
    }
    Ok(())
}

/// 后台线程下载更新包：读入内存（上限 100MB）→ 校验 SHA-256 → 写临时文件 →
/// 原子改名到目标路径。校验不通过绝不落盘为正式文件，避免装到坏包。
pub fn download_update_async(
    url: &str,
    expected_sha256: &str,
    dest: PathBuf,
) -> Receiver<UpdateDownloadOutcome> {
    let (tx, rx) = channel();
    let url = url.to_owned();
    let expected = expected_sha256.to_owned();
    let spawned = std::thread::Builder::new()
        .name("sanbiao-apk-download".to_owned())
        .spawn(move || {
            let outcome = download_update_once(&url, &expected, &dest);
            let _ = tx.send(outcome);
        });
    if spawned.is_err() {
        let (tx2, rx2) = channel();
        let _ = tx2.send(UpdateDownloadOutcome::Error("无法启动下载线程".to_owned()));
        return rx2;
    }
    rx
}

fn download_update_once(url: &str, expected: &str, dest: &PathBuf) -> UpdateDownloadOutcome {
    if expected.trim().is_empty() {
        return UpdateDownloadOutcome::Error("版本清单缺少校验值，无法验证安装包".to_owned());
    }
    install_crypto();
    let tls = ureq::tls::TlsConfig::builder()
        .root_certs(ureq::tls::RootCerts::WebPki)
        .build();
    let config = ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(Duration::from_secs(180)))
        .build();
    let agent: ureq::Agent = config.into();
    let mut response = match agent.get(url).call() {
        Ok(response) => response,
        Err(err) => return UpdateDownloadOutcome::Error(format!("下载失败：{}", describe(&err))),
    };
    let bytes = match response
        .body_mut()
        .with_config()
        .limit(100 * 1024 * 1024)
        .read_to_vec()
    {
        Ok(bytes) => bytes,
        Err(err) => return UpdateDownloadOutcome::Error(format!("读取安装包失败：{err}")),
    };
    if let Err((expected_norm, actual)) = verify_update_digest(&bytes, expected) {
        return UpdateDownloadOutcome::HashMismatch {
            expected: expected_norm,
            actual,
        };
    }
    let Some(parent) = dest.parent() else {
        return UpdateDownloadOutcome::Error("安装包保存路径无效".to_owned());
    };
    if let Err(err) = std::fs::create_dir_all(parent) {
        return UpdateDownloadOutcome::Error(format!("创建目录失败：{err}"));
    }
    let temp = dest.with_extension("apk.part");
    if let Err(err) = std::fs::write(&temp, &bytes) {
        return UpdateDownloadOutcome::Error(format!("写入安装包失败：{err}"));
    }
    if let Err(err) = std::fs::rename(&temp, dest) {
        let _ = std::fs::remove_file(&temp);
        return UpdateDownloadOutcome::Error(format!("保存安装包失败：{err}"));
    }
    UpdateDownloadOutcome::Ready(dest.to_string_lossy().into_owned())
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

pub fn dead_letter_count(db_path: &PathBuf) -> usize {
    let Ok(connection) = Connection::open(db_path) else {
        return 0;
    };
    connection
        .query_row("SELECT COUNT(*) FROM sync_dead_letter", [], |row| {
            row.get::<_, i64>(0)
        })
        .map(|n| n.max(0) as usize)
        .unwrap_or(0)
}

/// 死信明细：一条被云端连续拒收、已移出队列的记录。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeadLetter {
    pub seq: i64,
    pub tbl: String,
    pub pk: String,
    pub error: String,
    pub created_at: i64,
}

/// 读取死信明细（最新 50 条），供设置页「查看明细」展示。
pub fn dead_letters(db_path: &PathBuf) -> Vec<DeadLetter> {
    let Ok(connection) = Connection::open(db_path) else {
        return Vec::new();
    };
    let Ok(mut stmt) = connection.prepare(
        "SELECT seq, tbl, pk, error, created_at FROM sync_dead_letter ORDER BY seq DESC LIMIT 50",
    ) else {
        return Vec::new();
    };
    let Ok(rows) = stmt.query_map([], |row| {
        Ok(DeadLetter {
            seq: row.get(0)?,
            tbl: row.get(1)?,
            pk: row.get(2)?,
            error: row.get(3)?,
            created_at: row.get(4)?,
        })
    }) else {
        return Vec::new();
    };
    rows.flatten().collect()
}

/// 按 seq 删除一条死信，返回是否真的删掉了。
pub fn delete_dead_letter(db_path: &PathBuf, seq: i64) -> bool {
    let Ok(connection) = Connection::open(db_path) else {
        return false;
    };
    connection
        .execute("DELETE FROM sync_dead_letter WHERE seq = ?1", [seq])
        .map(|n| n > 0)
        .unwrap_or(false)
}

/// 清空全部死信，返回删除的行数。
pub fn clear_dead_letters(db_path: &PathBuf) -> usize {
    let Ok(connection) = Connection::open(db_path) else {
        return 0;
    };
    connection
        .execute("DELETE FROM sync_dead_letter", [])
        .unwrap_or(0)
}

/// 把死信搬回 outbox 重试，返回搬了多少行。
pub fn retry_dead_letters(db_path: &PathBuf) -> usize {
    let Ok(connection) = Connection::open(db_path) else {
        return 0;
    };
    let _ = connection.execute_batch("BEGIN IMMEDIATE");
    let moved = connection
        .execute(
            "INSERT INTO sync_outbox(tbl, pk, payload, created_at)
             SELECT tbl, pk, payload, ?1 FROM sync_dead_letter",
            params![now_ms()],
        )
        .unwrap_or(0);
    let _ = connection.execute("DELETE FROM sync_dead_letter", []);
    let _ = connection.execute_batch("COMMIT");
    moved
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

/// 登录成功后把服务器下发的令牌写进 settings 并开启同步。
/// 服务器是令牌的权威来源，所以这里会覆盖 sync.json 导入的旧值。
pub fn remember_login_token(connection: &Connection, token: &str) {
    let token = token.trim();
    if token.is_empty() {
        return;
    }
    write_setting(connection, "sync_token", token);
    write_setting(connection, "sync_enabled", "1");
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

    #[test]
    fn login_response_success_carries_account_and_license() {
        let text = r#"{"ok":true,"account":{"username":"admin","store":"中心店","role":"admin","position":3},"license":{"license_start":"1/1/2026","license_end":"12/1/2026","active":true},"server_time":1,"sync_token":"server-token"}"#;
        match parse_login_response(text) {
            LoginOutcome::Authenticated { username, store, role, position, license, server_time, sync_token } => {
                assert_eq!(username, "admin");
                assert_eq!(store, "中心店");
                assert_eq!(role, "admin");
                assert_eq!(position, 3);
                assert_eq!(server_time, 1);
                assert_eq!(sync_token, "server-token");
                let lic = license.expect("许可行");
                assert_eq!(lic.license_end, "12/1/2026");
                assert!(lic.active);
            }
            other => panic!("期望成功，实得 {other:?}"),
        }
    }

    #[test]
    fn login_response_null_license_is_allowed() {
        let text = r#"{"ok":true,"account":{"username":"boss","role":"admin"},"license":null}"#;
        match parse_login_response(text) {
            LoginOutcome::Authenticated { license, .. } => assert!(license.is_none()),
            other => panic!("期望成功，实得 {other:?}"),
        }
    }

    #[test]
    fn login_response_rejection_keeps_server_reason() {
        let text = r#"{"ok":false,"error":"账号或密码不正确，或账号不存在"}"#;
        match parse_login_response(text) {
            LoginOutcome::BadCredentials(reason) => assert!(reason.contains("账号或密码")),
            other => panic!("期望拒绝，实得 {other:?}"),
        }
    }

    #[test]
    fn login_401_shows_friendly_bad_credentials() {
        let text = r#"{"ok":false,"error":"账号或密码不正确，或账号不存在"}"#;
        match parse_login_response_with_status(401, text) {
            LoginOutcome::BadCredentials(reason) => assert_eq!(reason, "账号或密码错误"),
            other => panic!("期望友好的凭据错误，实得 {other:?}"),
        }
    }

    #[test]
    fn login_401_token_failure_is_server_error() {
        let text = r#"{"ok":false,"error":"未授权：缺少或错误的 Bearer token"}"#;
        match parse_login_response_with_status(401, text) {
            LoginOutcome::Error(reason) => assert!(reason.contains("令牌")),
            other => panic!("期望令牌错误，实得 {other:?}"),
        }
    }

    #[test]
    fn login_other_status_is_error_not_bad_credentials() {
        let text = r#"{"ok":false,"error":"服务暂时不可用"}"#;
        match parse_login_response_with_status(503, text) {
            LoginOutcome::Error(reason) => assert_eq!(reason, "服务暂时不可用"),
            other => panic!("期望服务器错误，实得 {other:?}"),
        }
        assert!(matches!(
            parse_login_response_with_status(500, "not json"),
            LoginOutcome::Error(_)
        ));
    }

    #[test]
    fn login_429_keeps_lockout_reason() {
        let text = r#"{"ok":false,"error":"失败次数过多，请 60 秒后再试","retry_after":60}"#;
        match parse_login_response_with_status(429, text) {
            LoginOutcome::Error(reason) => assert!(reason.contains("失败次数过多")),
            other => panic!("期望限流错误，实得 {other:?}"),
        }
    }

    #[test]
    fn login_5xx_without_body_uses_server_unavailable_wording() {
        match parse_login_response_with_status(502, "") {
            LoginOutcome::Error(reason) => assert!(reason.contains("服务器暂时不可用")),
            other => panic!("期望服务器不可用，实得 {other:?}"),
        }
        match parse_login_response_with_status(404, "not json") {
            LoginOutcome::Error(reason) => assert!(reason.contains("服务器返回错误")),
            other => panic!("期望服务器返回错误，实得 {other:?}"),
        }
    }

    #[test]
    fn login_response_garbage_is_error_not_authenticated() {
        // 坏响应绝不能被当成放行（否则断网/中间人返回垃圾就能进系统）。
        assert!(matches!(parse_login_response("not json"), LoginOutcome::Error(_)));
        assert!(matches!(parse_login_response("{}"), LoginOutcome::Error(_)));
    }

    fn settings_db() -> Connection {
        let connection = Connection::open_in_memory().expect("open memory db");
        connection
            .execute_batch("CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);")
            .expect("schema");
        connection
    }

    #[test]
    fn login_token_is_remembered_and_enabled() {
        let connection = settings_db();
        remember_login_token(&connection, "  server-token  ");
        assert_eq!(value(&connection, "sync_token"), "server-token");
        assert_eq!(value(&connection, "sync_enabled"), "1");
        // 空令牌不能把已有配置关掉或清空。
        remember_login_token(&connection, "   ");
        assert_eq!(value(&connection, "sync_token"), "server-token");
        assert_eq!(value(&connection, "sync_enabled"), "1");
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

    /// 完整的最小本地库，用来测拉取合并。
    fn sync_db() -> Connection {
        let connection = Connection::open_in_memory().expect("open memory db");
        connection
            .execute_batch(
                "CREATE TABLE orders(id TEXT PRIMARY KEY, date TEXT NOT NULL, seller TEXT NOT NULL,
                    customer TEXT NOT NULL, total REAL NOT NULL, commission REAL NOT NULL,
                    redeemed INTEGER NOT NULL, voided INTEGER NOT NULL DEFAULT 0,
                    qr_token TEXT NOT NULL DEFAULT '', ticket_no TEXT NOT NULL DEFAULT '',
                    voided_at TEXT NOT NULL DEFAULT '', redeemed_at TEXT NOT NULL DEFAULT '',
                    remark TEXT NOT NULL DEFAULT '');
                 CREATE TABLE tickets(id INTEGER PRIMARY KEY AUTOINCREMENT, order_id TEXT NOT NULL,
                    kind TEXT NOT NULL, number TEXT NOT NULL, quantity INTEGER NOT NULL);
                 CREATE TABLE sellers(name TEXT PRIMARY KEY, store TEXT NOT NULL,
                    commission_rate REAL NOT NULL, active INTEGER NOT NULL);
                 CREATE TABLE stores(name TEXT PRIMARY KEY, manager TEXT NOT NULL,
                    license_end TEXT NOT NULL, monthly_sales REAL NOT NULL);
                 CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 CREATE TABLE sync_outbox(seq INTEGER PRIMARY KEY AUTOINCREMENT, tbl TEXT NOT NULL,
                    pk TEXT NOT NULL, payload TEXT NOT NULL, created_at INTEGER NOT NULL,
                    attempts INTEGER NOT NULL DEFAULT 0, last_error TEXT NOT NULL DEFAULT '');
                 CREATE TABLE sync_dead_letter(seq INTEGER PRIMARY KEY AUTOINCREMENT, tbl TEXT NOT NULL,
                    pk TEXT NOT NULL, payload TEXT NOT NULL, error TEXT NOT NULL,
                    created_at INTEGER NOT NULL);
                 CREATE TABLE sync_state(key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 CREATE TABLE sync_row_version(tbl TEXT NOT NULL, pk TEXT NOT NULL,
                    updated_at INTEGER NOT NULL, PRIMARY KEY(tbl, pk));",
            )
            .expect("schema");
        connection
    }

    fn order_row(id: &str, total: f64, updated_at: i64) -> Value {
        json!({
            "id": id, "date": "2026-12-14 10:00", "seller": "陈晨", "customer": "散客",
            "total": total, "commission": 0.25, "redeemed": 0, "updated_at": updated_at,
        })
    }

    fn changes(rows: Value) -> Map<String, Value> {
        let mut map = Map::new();
        map.insert("orders".to_owned(), rows);
        map
    }

    fn count_orders(connection: &Connection) -> i64 {
        connection
            .query_row("SELECT COUNT(*) FROM orders", [], |row| row.get(0))
            .unwrap_or(0)
    }

    #[test]
    fn pull_inserts_new_rows_and_records_version() {
        let connection = sync_db();
        let applied =
            apply_changes(&connection, &changes(json!([order_row("127-1", 2.5, 1_000)])))
                .expect("apply");
        assert_eq!(applied, 1);
        assert_eq!(count_orders(&connection), 1);
        assert_eq!(local_version(&connection, "orders", "127-1"), 1_000);
    }

    #[test]
    fn pull_applies_voided_soft_delete_flag() {
        let connection = sync_db();
        let row = json!({
            "id": "127-9", "date": "2026-12-18 01:04:12", "seller": "tommy", "customer": "散客",
            "total": 3.75, "commission": 0.375, "redeemed": 0, "voided": 1,
            "qr_token": "tok", "ticket_no": "Y797579333034", "voided_at": "12/18 15:35",
            "updated_at": 1_000,
        });
        apply_changes(&connection, &changes(json!([row]))).expect("apply");
        let (voided, voided_at, ticket_no, qr_token): (i64, String, String, String) = connection
            .query_row(
                "SELECT voided, voided_at, ticket_no, qr_token FROM orders WHERE id='127-9'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .expect("row");
        assert_eq!(voided, 1, "作废标记要随云同步落到本地");
        assert_eq!(voided_at, "12/18 15:35", "删除时间要随云同步落到本地");
        assert_eq!(ticket_no, "Y797579333034");
        assert_eq!(qr_token, "tok");
    }

    #[test]
    fn pull_applies_redeemed_timestamp() {
        let connection = sync_db();
        let row = json!({
            "id": "127-10", "date": "2026-12-16 18:05:11", "seller": "tommy", "customer": "散客",
            "total": 0.75, "commission": 0.0375, "redeemed": 1, "voided": 0,
            "qr_token": "", "ticket_no": "L797449780187",
            "voided_at": "", "redeemed_at": "2026-12-17 04:52:40.824",
            "updated_at": 1_000,
        });
        apply_changes(&connection, &changes(json!([row]))).expect("apply");
        let (redeemed, redeemed_at): (i64, String) = connection
            .query_row(
                "SELECT redeemed, redeemed_at FROM orders WHERE id='127-10'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .expect("row");
        assert_eq!(redeemed, 1);
        assert_eq!(redeemed_at, "2026-12-17 04:52:40.824", "兑奖时间要随云同步落到本地");
    }

    #[test]
    fn pull_keeps_newer_local_row() {
        let connection = sync_db();
        connection
            .execute(
                "INSERT INTO orders(id, date, seller, customer, total, commission, redeemed, voided)
                 VALUES ('127-1','2026-12-14 10:00','陈晨','散客',2.5,0.25,0,0)",
                [],
            )
            .expect("seed");
        set_version(&connection, "orders", "127-1", 5_000);
        apply_changes(&connection, &changes(json!([order_row("127-1", 9.9, 4_000)])))
            .expect("apply");
        let total: f64 = connection
            .query_row("SELECT total FROM orders WHERE id='127-1'", [], |row| row.get(0))
            .expect("row");
        assert_eq!(total, 2.5);
    }

    #[test]
    fn pull_skips_rows_with_pending_local_change() {
        let connection = sync_db();
        connection
            .execute(
                "INSERT INTO sync_outbox(tbl, pk, payload, created_at) VALUES ('orders','127-1','{}',1)",
                [],
            )
            .expect("outbox");
        let applied =
            apply_changes(&connection, &changes(json!([order_row("127-1", 3.0, 9_000)])))
                .expect("apply");
        assert_eq!(applied, 0);
        assert_eq!(count_orders(&connection), 0);
    }

    #[test]
    fn pull_applies_tombstone_as_delete() {
        let connection = sync_db();
        connection
            .execute(
                "INSERT INTO orders(id, date, seller, customer, total, commission, redeemed, voided)
                 VALUES ('127-1','2026-12-14 10:00','陈晨','散客',2.5,0.25,0,0)",
                [],
            )
            .expect("seed");
        connection
            .execute("INSERT INTO tickets(order_id,kind,number,quantity) VALUES ('127-1','two','27',1)", [])
            .expect("ticket");
        set_version(&connection, "orders", "127-1", 1_000);
        apply_changes(
            &connection,
            &changes(json!([{
                "id": "127-1", "date": "2026-12-14 10:00", "seller": "陈晨", "customer": "散客",
                "total": 2.5, "commission": 0.25, "redeemed": 0,
                "updated_at": 2_000, "deleted": 1,
            }])),
        )
        .expect("apply");
        assert_eq!(count_orders(&connection), 0);
        let tickets: i64 = connection
            .query_row("SELECT COUNT(*) FROM tickets", [], |row| row.get(0))
            .unwrap_or(0);
        assert_eq!(tickets, 0);
    }

    #[test]
    fn pulled_rules_only_touch_whitelisted_keys() {
        let connection = sync_db();
        write_setting(&connection, "sync_token", "keep-me");
        // 打印设备按本机独立：云端旧 rules 里带来的 printer_device 不能覆盖本地。
        write_setting(&connection, "printer_device", "本机打印机|AA:BB:CC:DD:EE:01");
        let mut map = Map::new();
        map.insert(
            "settings".to_owned(),
            json!([{
                "key": "rules",
                "value": serde_json::json!({"price_two": 0.5, "drawn_first": "9999",
                    "printer_device": "POS-58 蓝牙打印机", "qr_enabled": false, "sync_token": "hacked"}).to_string(),
                "updated_at": 10,
            }]),
        );
        apply_changes(&connection, &map).expect("apply");
        assert_eq!(value(&connection, "price_two"), "0.5");
        assert_eq!(value(&connection, "drawn_first"), "9999");
        assert_eq!(
            value(&connection, "printer_device"),
            "本机打印机|AA:BB:CC:DD:EE:01",
            "云端 rules 里的 printer_device 必须被忽略"
        );
        assert_eq!(value(&connection, "qr_enabled"), "0", "bool 应转成 0");
        assert_eq!(value(&connection, "sync_token"), "keep-me");
    }

    #[test]
    fn row_key_matches_outbox_pk_for_every_table() {
        assert_eq!(row_key("orders", &json!({"id": "127-1"})), "127-1");
        assert_eq!(
            row_key("tickets", &json!({"order_id": "127-1", "kind": "two", "number": "27"})),
            "127-1|two|27"
        );
        assert_eq!(row_key("sellers", &json!({"name": "陈晨"})), "陈晨");
        assert_eq!(row_key("stores", &json!({"name": "中心店"})), "中心店");
        assert_eq!(row_key("accounts", &json!({"username": "admin"})), "admin");
        assert_eq!(row_key("manage_users", &json!({"account": "c001"})), "c001");
        assert_eq!(
            row_key("user_limits", &json!({"account": "c001", "digits": 2})),
            "c001|2"
        );
        assert_eq!(row_key("settings", &json!({"key": "rules"})), "rules");
    }

    /// 单次拉取经常是 0 行，卡片必须靠累计数才看得出「同步确实跑过」。
    #[test]
    fn summary_carries_cumulative_row_counts() {
        let status = Status {
            configured: true,
            enabled: true,
            last_ok_ms: now_ms(),
            last_rows: 0,
            pushed_total: 17,
            last_pull_ms: now_ms(),
            last_pulled: 0,
            pulled_total: 18,
            ..Status::default()
        };
        let text = status.summary();
        assert!(text.contains("累计 17 行"), "{text}");
        assert!(text.contains("累计 18 行"), "{text}");
        // 单次就等于累计时不再重复括号，避免「1 行（累计 1 行）」这种噪音。
        let fresh = Status {
            configured: true,
            enabled: true,
            last_pull_ms: now_ms(),
            last_pulled: 3,
            pulled_total: 3,
            ..Status::default()
        };
        assert!(!fresh.summary().contains("累计"), "{}", fresh.summary());
    }

    #[test]
    fn clock_offset_shifts_stamp() {
        let connection = sync_db();
        let before = stamp_ms(&connection);
        note_clock(&connection, &json!({"server_time": now_ms() + 60_000}));
        let after = stamp_ms(&connection);
        assert!(after - before > 50_000, "{before} -> {after}");
        // 几毫秒的抖动不算偏移。
        write_state_i64(&connection, "clock_offset", 0);
        note_clock(&connection, &json!({"server_time": now_ms() + 500}));
        assert_eq!(read_state_i64(&connection, "clock_offset"), 0);
    }

    /// 登录响应里的 server_time 必须能直接校准时钟，供锁单倒计时共用。
    #[test]
    fn note_server_time_sets_offset_for_lock_countdown() {
        let connection = sync_db();
        note_server_time(&connection, now_ms() + 120_000);
        let offset = clock_offset_ms(&connection);
        assert!(offset > 110_000, "偏差应写入 clock_offset，实得 {offset}");
        // 偏差小于 2 秒不动，避免网络抖动把校准值清零。
        write_state_i64(&connection, "clock_offset", 90_000);
        note_server_time(&connection, now_ms() + 300);
        assert_eq!(clock_offset_ms(&connection), 90_000);
    }

    /// `licenses` 是后台单向下发的镜像：pull 要能落行，墓碑要能删行。
    #[test]
    fn pull_mirrors_licence_rows_and_tombstones() {
        let connection = Connection::open_in_memory().expect("open memory db");
        connection
            .execute_batch(
                "CREATE TABLE licenses(account TEXT PRIMARY KEY, license_start TEXT NOT NULL,
                    license_end TEXT NOT NULL, active INTEGER NOT NULL DEFAULT 1);
                 CREATE TABLE sync_row_version(tbl TEXT NOT NULL, pk TEXT NOT NULL,
                    updated_at INTEGER NOT NULL, PRIMARY KEY(tbl, pk));",
            )
            .expect("schema");

        let row = json!({
            "account": "boss", "license_start": "1/1/2026",
            "license_end": "12/1/2026", "active": 1, "updated_at": 10,
        });
        assert_eq!(row_key("licenses", &row), "boss");

        let mut map = Map::new();
        map.insert("licenses".to_owned(), json!([row]));
        assert_eq!(apply_changes(&connection, &map).expect("apply"), 1);
        let got: (String, String, i64) = connection
            .query_row(
                "SELECT license_start, license_end, active FROM licenses WHERE account = 'boss'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .expect("读回");
        assert_eq!(got, ("1/1/2026".to_owned(), "12/1/2026".to_owned(), 1));

        let mut tomb = Map::new();
        tomb.insert(
            "licenses".to_owned(),
            json!([{"account": "boss", "updated_at": 20, "deleted": 1}]),
        );
        assert_eq!(apply_changes(&connection, &tomb).expect("apply tomb"), 1);
        let left: i64 = connection
            .query_row("SELECT COUNT(*) FROM licenses", [], |r| r.get(0))
            .expect("count");
        assert_eq!(left, 0);
    }


    #[test]
    fn change_password_response_ok_carries_server_time() {
        let text = r#"{"ok":true,"server_time":12345,"password_hash":"p2$10000$aa$bb"}"#;
        assert_eq!(
            parse_change_password_response(200, text),
            ChangePasswordOutcome::Ok {
                server_time: 12345,
                password_hash: "p2$10000$aa$bb".to_owned(),
            }
        );
        // 老版本 Worker 不带 password_hash 时为空串。
        assert_eq!(
            parse_change_password_response(200, r#"{"ok":true,"server_time":1}"#),
            ChangePasswordOutcome::Ok {
                server_time: 1,
                password_hash: String::new(),
            }
        );
    }

    #[test]
    fn change_password_401_bad_old_password_is_rejected() {
        let text = r#"{"ok":false,"error":"旧密码不正确"}"#;
        match parse_change_password_response(401, text) {
            ChangePasswordOutcome::Rejected(reason) => assert!(reason.contains("旧密码")),
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn change_password_401_token_failure_is_error() {
        let text = r#"{"ok":false,"error":"未授权：缺少或错误的 Bearer token"}"#;
        match parse_change_password_response(401, text) {
            ChangePasswordOutcome::Error(reason) => assert!(reason.contains("令牌")),
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn change_password_server_reason_is_kept() {
        let text = r#"{"ok":false,"error":"新密码长度需在 4 到 64 位之间"}"#;
        match parse_change_password_response(400, text) {
            ChangePasswordOutcome::Error(reason) => assert!(reason.contains("4")),
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn change_password_garbage_is_error_not_ok() {
        assert!(matches!(
            parse_change_password_response(200, "not json"),
            ChangePasswordOutcome::Error(_)
        ));
    }

    #[test]
    fn update_manifest_parses_release_json() {
        let text = r#"{
            "versionCode": 93,
            "versionName": "0.11.28",
            "apkUrl": "https://admin.sanbiaolaoduo.com/download/sanbiao-lite-0.11.28-arm64.apk",
            "sha256": "abc123",
            "notes": "1. 新增版本检查\n2. 修复……",
            "minVersionCode": 91,
            "publishedAt": "2026-12-19 10:00"
        }"#;
        let info = parse_update_manifest(text).expect("合法清单");
        assert_eq!(info.version_code, 93);
        assert_eq!(info.version_name, "0.11.28");
        assert!(info.apk_url.ends_with("sanbiao-lite-0.11.28-arm64.apk"));
        assert_eq!(info.min_version_code, 91);
        assert_eq!(info.notes, "1. 新增版本检查\n2. 修复……");
        // minVersionCode 缺省按 0（不强制）处理。
        let no_min = r#"{"versionCode":93,"versionName":"0.11.28","apkUrl":"https://x/a.apk"}"#;
        assert_eq!(parse_update_manifest(no_min).unwrap().min_version_code, 0);
    }

    #[test]
    fn update_manifest_rejects_broken_input() {
        assert!(parse_update_manifest("not json").is_err());
        assert!(parse_update_manifest(r#"{"versionName":"0.11.28","apkUrl":"https://x/a.apk"}"#).is_err());
        assert!(parse_update_manifest(r#"{"versionCode":93,"apkUrl":"https://x/a.apk"}"#).is_err());
        assert!(parse_update_manifest(r#"{"versionCode":93,"versionName":"0.11.28","apkUrl":"ftp://x/a.apk"}"#).is_err());
        assert!(parse_update_manifest(r#"{"versionCode":0,"versionName":"0.11.28","apkUrl":"https://x/a.apk"}"#).is_err());
    }

    #[test]
    fn update_prompt_handles_newer_skipped_and_forced() {
        let info = UpdateInfo {
            version_code: 93,
            version_name: "0.11.28".to_owned(),
            apk_url: "https://admin.sanbiaolaoduo.com/download/a.apk".to_owned(),
            sha256: String::new(),
            notes: String::new(),
            min_version_code: 0,
            published_at: String::new(),
        };
        // 本机已是同版本或更新 → 不提示。
        assert_eq!(update_prompt(93, 0, &info), UpdatePrompt::None);
        assert_eq!(update_prompt(94, 0, &info), UpdatePrompt::None);
        // 新版本未跳过 → 可选更新；点过「稍后」→ 不提示。
        assert_eq!(update_prompt(92, 0, &info), UpdatePrompt::Optional);
        assert_eq!(update_prompt(92, 93, &info), UpdatePrompt::None);
        // 低于最低可用版本 → 强制更新，即使点过「稍后」也要提示。
        let mut forced = info.clone();
        forced.min_version_code = 93;
        assert_eq!(update_prompt(92, 93, &forced), UpdatePrompt::Forced);
        // 本机达到最低可用版本 → 恢复可选。
        assert_eq!(update_prompt(93, 0, &forced), UpdatePrompt::None);
    }

    #[test]
    fn update_digest_must_match_manifest_sha256() {
        // sha256("hello")
        let expected = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
        assert!(verify_update_digest(b"hello", expected).is_ok());
        assert!(verify_update_digest(b"hello", &expected.to_uppercase()).is_ok());
        let (exp, actual) = verify_update_digest(b"tampered", expected).unwrap_err();
        assert_eq!(exp, expected);
        assert_ne!(actual, expected);
        // 清单缺少校验值时同样拒绝。
        assert!(verify_update_digest(b"hello", "").is_err());
    }

    #[test]
    fn pull_cursor_is_url_encoded() {
        assert_eq!(
            url_encode(r#"{"orders":{"ts":1,"pk":["a b"]}}"#),
            "%7B%22orders%22%3A%7B%22ts%22%3A1%2C%22pk%22%3A%5B%22a%20b%22%5D%7D%7D"
        );
    }

    #[test]
    fn dead_letters_can_be_deleted_and_cleared() {
        let path = std::env::temp_dir().join(format!("sanbiao-dead-letter-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        {
            let conn = Connection::open(&path).expect("open");
            conn.execute_batch(
                "CREATE TABLE sync_dead_letter(seq INTEGER PRIMARY KEY AUTOINCREMENT, tbl TEXT NOT NULL,
                    pk TEXT NOT NULL, payload TEXT NOT NULL, error TEXT NOT NULL, created_at INTEGER NOT NULL);
                 INSERT INTO sync_dead_letter(tbl, pk, payload, error, created_at) VALUES
                    ('orders','a','{}','bad',1), ('orders','b','{}','bad',2), ('tickets','c','{}','bad',3);",
            )
            .expect("schema");
        }
        let items = dead_letters(&path);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].pk, "c", "最新一条排最前");
        assert!(delete_dead_letter(&path, items[0].seq));
        assert!(!delete_dead_letter(&path, 99_999), "不存在的 seq 返回 false");
        assert_eq!(dead_letters(&path).len(), 2);
        assert_eq!(clear_dead_letters(&path), 2);
        assert!(dead_letters(&path).is_empty());
        let _ = std::fs::remove_file(&path);
    }
}
