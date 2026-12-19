/**
 * 后台 ⇄ Cloudflare D1 云同步
 *
 * 会员在后台是「一行」，在云端是 App 的三张表：
 *   accounts（登录：账号/密码/门店/角色）
 *   manage_users（档案：姓名/佣金/有效期/启停）
 *   user_limits（2 位数 / 4 位数限额）
 * 所以推的时候要拆行，拉的时候要拼回来。
 *
 * 协议与 App 端一致：按行 last-write-wins（updated_at 毫秒）+ 软删除（deleted=1）。
 * 出网优先用 curl（本机走 socks5h 代理时 Node 自带 fetch 不支持），没有 curl 才退回 fetch。
 */

import { spawn, spawnSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';

const DEVICE_ID = 'admin-console';
const DEVICE_NAME = '后台管理';
const PULL_LIMIT = 500;
const PUSH_DEBOUNCE_MS = 800;

export function createSync(db, dataDir, log = () => {}) {
  const cfgPath = path.join(dataDir, 'sync.json');
  let cfg = { url: '', token: '', proxy: '', enabled: false };
  if (existsSync(cfgPath)) {
    try {
      cfg = { ...cfg, ...JSON.parse(readFileSync(cfgPath, 'utf8')) };
    } catch {
      log('[sync] sync.json 解析失败，按未配置处理');
    }
  }
  const hasCurl = spawnSync('curl', ['--version'], { windowsHide: true }).status === 0;

  let timer = null;
  let running = false;
  let retryTimer = null;
  let retryDelay = 2000;

  /* ------------------------------------------------------------- 状态存取 */

  const stateGet = (key) => db.prepare('SELECT value FROM sync_state WHERE key = ?').get(key)?.value;
  const stateSet = (key, value) =>
    db.prepare(
      'INSERT INTO sync_state(key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value',
    ).run(key, String(value));
  const bumpState = (key, delta) => {
    stateSet(key, Number(stateGet(key) || 0) + delta);
  };

  /* ---------------------------------------------------------------- 日期 */

  /** `2026-02-06` → `2/6/2026`（App / D1 里的格式，无前导零） */
  function toAppDate(iso) {
    const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(String(iso || ''));
    if (!m) return '待设置';
    return `${Number(m[2])}/${Number(m[3])}/${m[1]}`;
  }

  /** `2/6/2026` 或 `2026-02-06` → `2026-02-06`；认不出就空串 */
  function fromAppDate(text) {
    const t = String(text || '').trim();
    let m = /^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(t);
    if (m) return `${m[1]}-${String(m[2]).padStart(2, '0')}-${String(m[3]).padStart(2, '0')}`;
    m = /^(\d{1,2})\/(\d{1,2})\/(\d{4})$/.exec(t);
    if (m) return `${m[3]}-${String(m[1]).padStart(2, '0')}-${String(m[2]).padStart(2, '0')}`;
    return '';
  }

  /* ---------------------------------------------------------------- 出网 */

  function httpError(status, payload) {
    let message = String(payload || '').slice(0, 200);
    try {
      message = JSON.parse(payload)?.error || message;
    } catch {
      /* 非 JSON，原样带出 */
    }
    return new Error(`云端 ${status}：${message}`);
  }

  function viaCurl(method, url, headers, body) {
    return new Promise((resolve, reject) => {
      const args = ['-sS', '--max-time', '40', '-X', method, url, '-w', '\n%{http_code}'];
      if (cfg.proxy) args.unshift('--proxy', cfg.proxy);
      for (const [name, value] of Object.entries(headers)) args.push('-H', `${name}: ${value}`);
      if (body) args.push('--data-binary', '@-');

      const child = spawn('curl', args, { windowsHide: true });
      let out = '';
      let err = '';
      child.stdout.setEncoding('utf8');
      child.stderr.setEncoding('utf8');
      child.stdout.on('data', (chunk) => (out += chunk));
      child.stderr.on('data', (chunk) => (err += chunk));
      child.on('error', (e) => reject(new Error(`curl 启动失败：${e.message}`)));
      child.on('close', (code) => {
        if (code !== 0) return reject(new Error(err.trim() || `curl 退出码 ${code}`));
        const cut = out.lastIndexOf('\n');
        const status = Number(out.slice(cut + 1).trim());
        const payload = out.slice(0, cut);
        if (!status || status >= 400) return reject(httpError(status, payload));
        resolve(payload);
      });
      child.stdin.end(body || '');
    });
  }

  async function request(method, pathname, body) {
    if (!cfg.url) throw new Error('还没有填同步地址');
    if (!cfg.token) throw new Error('还没有填同步令牌');
    const url = cfg.url.replace(/\/+$/, '') + pathname;
    const headers = {
      Authorization: `Bearer ${cfg.token}`,
      'Content-Type': 'application/json; charset=utf-8',
    };
    const text = body === undefined ? '' : JSON.stringify(body);

    let raw;
    if (hasCurl) {
      raw = await viaCurl(method, url, headers, text);
    } else {
      const res = await fetch(url, { method, headers, body: text || undefined });
      raw = await res.text();
      if (!res.ok) throw httpError(res.status, raw);
    }
    let data;
    try {
      data = JSON.parse(raw);
    } catch {
      throw new Error(`云端返回的不是 JSON：${String(raw).slice(0, 120)}`);
    }
    if (data && data.ok === false) throw new Error(data.error || '云端返回失败');
    return data;
  }

  /* ---------------------------------------------------------- 会员 → 行 */

  function rowKey(tbl, row) {
    if (tbl === 'accounts') return row.username;
    if (tbl === 'manage_users' || tbl === 'licenses') return row.account;
    return `${row.account}|${row.digits}`;
  }

  function rowsFor(member, deleted) {
    const stamp = Number(member.updated_at) || Date.now();
    const position = Number(member.id) || 0;
    const rows = { accounts: [], manage_users: [], user_limits: [], licenses: [] };

    rows.accounts.push({
      username: member.account,
      password: member.password,
      store: member.store,
      role: member.role,
      position,
      updated_at: stamp,
      deleted,
      device_id: DEVICE_ID,
    });

    // 有效期要跟着登录走，所以两类角色都得下发：管理员没有 manage_users
    // 档案行，只能靠 licenses 这张只读镜像；员工两边都有，App 以它为准。
    rows.licenses.push({
      account: member.account,
      license_start: toAppDate(member.license_start),
      license_end: toAppDate(member.license_end),
      active: member.active ? 1 : 0,
      updated_at: stamp,
      deleted,
      device_id: DEVICE_ID,
    });

    if (member.role === 'employee') {
      rows.manage_users.push({
        account: member.account,
        name: member.name,
        commission: member.commission || '0',
        license_start: toAppDate(member.license_start),
        license_end: toAppDate(member.license_end),
        active: member.active ? 1 : 0,
        position,
        updated_at: stamp,
        deleted,
        device_id: DEVICE_ID,
      });
      for (const [digits, value] of [
        [2, member.limit_two],
        [4, member.limit_four],
      ]) {
        rows.user_limits.push({
          account: member.account,
          digits,
          limit_value: Number(value) || 0,
          updated_at: stamp,
          deleted,
          device_id: DEVICE_ID,
        });
      }
    }
    return rows;
  }

  function storeRows(rows) {
    const stmt = db.prepare(
      `INSERT INTO sync_outbox(tbl, pk, payload, created_at) VALUES (?, ?, ?, ?)
       ON CONFLICT(tbl, pk) DO UPDATE SET payload = excluded.payload, created_at = excluded.created_at`,
    );
    let count = 0;
    for (const [tbl, list] of Object.entries(rows)) {
      for (const row of list) {
        stmt.run(tbl, rowKey(tbl, row), JSON.stringify(row), Date.now());
        count += 1;
      }
    }
    return count;
  }

  /** 会员新增/修改后调用：把三类行塞进待推队列。 */
  function enqueue(member, previous = null) {
    const rows = rowsFor(member, 0);
    // 员工降级成管理员：旧的档案行与额度行要留墓碑，否则 App 里还留着这条员工档案。
    if (previous && previous.role === 'employee' && member.role === 'admin') {
      const tomb = rowsFor({ ...previous, updated_at: member.updated_at }, 1);
      rows.manage_users.push(...tomb.manage_users);
      rows.user_limits.push(...tomb.user_limits);
    }
    return storeRows(rows);
  }

  /** 会员删除：三类行都推墓碑。 */
  function enqueueDelete(member) {
    return storeRows(rowsFor(member, 1));
  }

  function pendingCount() {
    return Number(db.prepare('SELECT COUNT(*) AS n FROM sync_outbox').get()?.n || 0);
  }

  /* ---------------------------------------------------------------- 推 */

  async function push() {
    const queued = db.prepare('SELECT tbl, pk, payload FROM sync_outbox').all();
    if (!queued.length) return { written: 0, pending: 0 };

    const changes = {};
    const index = [];
    for (const row of queued) {
      const list = (changes[row.tbl] ||= []);
      list.push(JSON.parse(row.payload));
      index.push({ tbl: row.tbl, index: list.length - 1, pk: row.pk });
    }

    const res = await request('POST', '/v1/push', {
      device_id: DEVICE_ID,
      device_name: DEVICE_NAME,
      platform: 'admin',
      changes,
    });

    // Worker 会用 `表[下标]` 回报被拒的行；只删成功的，被拒的留在队列里。
    const rejected = new Set(
      (res.rejected_rows || []).map((item) => `${item.table}[${item.index}]`),
    );
    const del = db.prepare('DELETE FROM sync_outbox WHERE tbl = ? AND pk = ?');
    let kept = 0;
    for (const item of index) {
      if (rejected.has(`${item.tbl}[${item.index}]`)) {
        kept += 1;
        continue;
      }
      del.run(item.tbl, item.pk);
    }

    const written = index.length - kept;
    bumpState('push_total', written);
    stateSet('last_push_at', Date.now());
    if (kept) {
      const first = (res.rejected_rows || [])[0];
      stateSet('last_error', `有 ${kept} 行被云端拒绝：${first?.error || ''}`);
    } else {
      stateSet('last_error', '');
    }
    log(`[sync] pushed ${written} rows${kept ? `, ${kept} rejected` : ''}`);
    return { written, pending: pendingCount(), rejected: kept };
  }

  /* ---------------------------------------------------------------- 拉 */

  function applyChanges(changes) {
    const accounts = changes?.accounts || [];
    const users = changes?.manage_users || [];
    const limits = changes?.user_limits || [];

    // 首次同步：把从没编辑过的种子会员清掉，否则本地更新的时间戳会把云端真数据挡在外面。
    if (stateGet('initialized') !== '1' && (accounts.length || users.length)) {
      const removed = db.prepare('DELETE FROM members WHERE updated_at = created_at').run();
      if (removed.changes) log(`[sync] 首次同步，清掉 ${removed.changes} 个未编辑的种子会员`);
    }

    const merged = new Map();
    const slot = (account) => {
      const key = String(account || '');
      if (!merged.has(key)) {
        merged.set(key, { account: key, limits: {}, updated_at: 0, deleted: 0 });
      }
      return merged.get(key);
    };
    // 每个账号的删除状态由「时间戳最新的那一行」决定。
    const settle = (entry, row) => {
      const stamp = Number(row.updated_at) || 0;
      if (stamp >= entry.updated_at) {
        entry.updated_at = stamp;
        entry.deleted = row.deleted ? 1 : 0;
      }
    };

    for (const row of accounts) {
      const entry = slot(row.username);
      entry.password = row.password;
      entry.store = row.store;
      entry.role = row.role;
      settle(entry, row);
    }
    for (const row of users) {
      const entry = slot(row.account);
      entry.name = row.name;
      entry.commission = row.commission;
      entry.license_start = fromAppDate(row.license_start);
      entry.license_end = fromAppDate(row.license_end);
      entry.active = row.active ? 1 : 0;
      settle(entry, row);
    }
    for (const row of limits) {
      const entry = slot(row.account);
      entry.limits[Number(row.digits)] = Number(row.limit_value) || 0;
      settle(entry, row);
    }

    const findLive = db.prepare('SELECT * FROM members WHERE account = ? AND deleted = 0');
    const findAny = db.prepare('SELECT id, deleted FROM members WHERE account = ? ORDER BY deleted ASC, id DESC');
    const hasPending = db.prepare(
      "SELECT 1 AS x FROM sync_outbox WHERE tbl = 'accounts' AND pk = ?",
    );
    const insert = db.prepare(
      `INSERT INTO members(account, name, role, store, password, commission,
         license_start, license_end, active, note, limit_two, limit_four, created_at, updated_at, deleted)
       VALUES (?,?,?,?,?,?,?,?,?,'',?,?,?,?,?)`,
    );
    const update = db.prepare(
      `UPDATE members SET name = ?, role = ?, store = ?, password = ?, commission = ?,
         license_start = ?, license_end = ?, active = ?, limit_two = ?, limit_four = ?,
         updated_at = ?, deleted = 0
       WHERE id = ?`,
    );

    let applied = 0;
    for (const entry of merged.values()) {
      if (!entry.account) continue;
      const owned = hasPending.get(entry.account);
      if (owned) continue; // 本地还有没推出去的改动，远端更旧的版本不许盖

      const live = findLive.get(entry.account);

      if (!live) {
        if (entry.deleted) continue;
        insert.run(
          entry.account,
          entry.name || entry.account,
          entry.role === 'admin' ? 'admin' : 'employee',
          entry.store || '中心店',
          entry.password || '',
          entry.commission || '0',
          entry.license_start || '',
          entry.license_end || '',
          entry.active ? 1 : 0,
          Number(entry.limits[2]) || 0,
          Number(entry.limits[4]) || 0,
          Date.now(),
          entry.updated_at || Date.now(),
          entry.deleted,
        );
        applied += 1;
        continue;
      }

      if (entry.updated_at <= Number(live.updated_at)) continue;

      if (entry.deleted) {
        db.prepare('UPDATE members SET deleted = 1, updated_at = ? WHERE id = ?').run(
          entry.updated_at,
          live.id,
        );
      } else {
        update.run(
          entry.name || live.name,
          entry.role === 'admin' ? 'admin' : 'employee',
          entry.store || live.store,
          entry.password || live.password,
          entry.commission || live.commission,
          entry.license_start || live.license_start,
          entry.license_end || live.license_end,
          entry.active ? 1 : 0,
          Number(entry.limits[2]) || 0,
          Number(entry.limits[4]) || 0,
          entry.updated_at,
          live.id,
        );
      }
      applied += 1;
    }
    // 同一账号被软删后又有新行进来时，旧行仍在；顺手清掉重复的已删残留。
    db.prepare(
      `DELETE FROM members WHERE deleted = 1 AND account IN
         (SELECT account FROM members WHERE deleted = 0)
       AND id NOT IN (SELECT MIN(id) FROM members WHERE deleted = 1 GROUP BY account)`,
    ).run();
    return applied;
  }

  async function pull() {
    let since = Number(stateGet('pull_cursor') || 0);
    let cursors = {};
    try {
      const parsed = JSON.parse(stateGet('pull_cursors') || '{}');
      if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) cursors = parsed;
    } catch {
      cursors = {};
    }
    let applied = 0;
    for (let guard = 0; guard < 60; guard += 1) {
      const cursorQuery = Object.keys(cursors).length
        ? `&cursor=${encodeURIComponent(JSON.stringify(cursors))}`
        : '';
      const res = await request('GET', `/v1/pull?since=${since}&limit=${PULL_LIMIT}${cursorQuery}`);
      applied += applyChanges(res.changes);
      if (res.cursors && typeof res.cursors === 'object') {
        for (const [table, cursor] of Object.entries(res.cursors)) {
          if (cursor && typeof cursor === 'object') cursors[table] = cursor;
        }
      }
      since = Number(res.next_since ?? since);
      if (!res.has_more) break;
    }
    stateSet('pull_cursor', since);
    stateSet('pull_cursors', JSON.stringify(cursors));
    stateSet('initialized', 1);
    stateSet('last_pull_at', Date.now());
    bumpState('pull_total', applied);
    log(`[sync] pulled ${applied} members`);
    return { applied, cursor: since };
  }

  /* ---------------------------------------------------------------- 对外 */

  function maskToken(token) {
    if (!token) return '';
    if (token.length <= 10) return '*'.repeat(token.length);
    return `${token.slice(0, 6)}…${token.slice(-4)}`;
  }

  function status() {
    return {
      configured: Boolean(cfg.url && cfg.token),
      enabled: Boolean(cfg.enabled),
      url: cfg.url,
      proxy: cfg.proxy,
      token_masked: maskToken(cfg.token),
      has_token: Boolean(cfg.token),
      pending: pendingCount(),
      push_total: Number(stateGet('push_total') || 0),
      pull_total: Number(stateGet('pull_total') || 0),
      last_push_at: Number(stateGet('last_push_at') || 0) || null,
      last_pull_at: Number(stateGet('last_pull_at') || 0) || null,
      last_error: stateGet('last_error') || '',
      pull_cursor: Number(stateGet('pull_cursor') || 0),
      initialized: stateGet('initialized') === '1',
      via: hasCurl ? 'curl' : 'fetch',
    };
  }

  function saveConfig(patch = {}) {
    if (typeof patch.url === 'string') cfg.url = patch.url.trim().replace(/\/+$/, '');
    if (typeof patch.proxy === 'string') cfg.proxy = patch.proxy.trim();
    if (typeof patch.enabled === 'boolean') cfg.enabled = patch.enabled;
    // 前端把令牌打码回传时不要把它当成新令牌写进去
    if (typeof patch.token === 'string' && patch.token && !patch.token.includes('…') && !patch.token.includes('*')) {
      cfg.token = patch.token.trim();
    }
    if (patch.clear_token) cfg.token = '';
    writeFileSync(cfgPath, JSON.stringify(cfg, null, 2), { mode: 0o600 });
    return status();
  }

  async function test() {
    const started = Date.now();
    const data = await request('GET', '/v1/health');
    return { ok: true, latency_ms: Date.now() - started, server_time: data.server_time, service: data.service };
  }

  async function run(direction = 'both') {
    if (running) throw new Error('上一次同步还没结束');
    running = true;
    try {
      const out = { pull: null, push: null };
      if (direction === 'both' || direction === 'pull') out.pull = await pull();
      if (direction === 'both' || direction === 'push') out.push = await push();
      stateSet('last_run_at', Date.now());
      return out;
    } catch (err) {
      stateSet('last_error', String(err?.message || err));
      throw err;
    } finally {
      running = false;
    }
  }

  /** 真正执行一次自动推送；失败按指数退避重试，直到待推队列清空或被手动暂停。 */
  function autoPush() {
    if (!cfg.enabled || !cfg.url || !cfg.token) return;
    if (!pendingCount()) return;
    run('push')
      .then((out) => {
        retryDelay = 2000;
        log(`[sync] auto push ${out.push?.written || 0} rows`);
      })
      .catch((err) => {
        log(`[sync] auto push failed: ${err.message}`);
        if (cfg.enabled && cfg.url && cfg.token && pendingCount()) {
          clearTimeout(retryTimer);
          retryTimer = setTimeout(autoPush, retryDelay);
          retryDelay = Math.min(retryDelay * 2, 60_000);
        }
      });
  }

  /** 保存会员后自动推：防抖合并连续操作，失败只记状态不打断界面。 */
  function schedulePush(delay = PUSH_DEBOUNCE_MS) {
    if (!cfg.enabled || !cfg.url || !cfg.token) return;
    clearTimeout(timer);
    timer = setTimeout(autoPush, delay);
  }

  // 兜底：重启前遗留、远程长时间抖动或上次被「正在同步」挡掉的行，每 30 秒补推一次。
  const sweeper = setInterval(() => {
    if (cfg.enabled && cfg.url && cfg.token && !running && pendingCount()) {
      schedulePush(0);
    }
  }, 30_000);
  if (typeof sweeper.unref === 'function') sweeper.unref();

  /** 把所有活着的会员重新排一遍队。上线新的下行表（比如 licenses）之后用它
   *  补一次，否则老会员要等到下次被编辑才会有那行。 */
  function resendAll() {
    const members = db.prepare('SELECT * FROM members WHERE deleted = 0 ORDER BY id').all();
    let rows = 0;
    for (const member of members) rows += enqueue(member);
    return { members: members.length, rows };
  }

  return {
    status,
    saveConfig,
    test,
    run,
    pull,
    push,
    enqueue,
    enqueueDelete,
    resendAll,
    schedulePush,
    pendingCount,
    toAppDate,
    fromAppDate,
  };
}
