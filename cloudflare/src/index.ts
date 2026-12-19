/**
 * 三标捞多D 云同步后端（Cloudflare Worker + D1）
 *
 * 设计原则：本地 SQLite 是权威数据源，云端只做汇聚与分发。
 * 同步模型：按行 last-write-wins（updated_at 毫秒时间戳），软删除（deleted=1）。
 *
 * 认证：除 `/v1/auth/login` 外，所有 `/v1/*` 需要 `Authorization: Bearer <SYNC_TOKEN>`。
 *       SYNC_TOKEN 用 `wrangler secret put SYNC_TOKEN` 设置，不落在代码里。
 *       登录本身直接查 D1 校验账号密码，不需要令牌；校验通过时把令牌随
 *       响应下发给 App，新设备不用再手工放 sync.json。
 *
 * 接口：
 *   GET  /                      概览页（各表行数）
 *   GET  /v1/health             健康检查
 *   POST /v1/auth/login         登录校验（账号/密码必须与后台同步的 accounts 一致；
 *                               同一 IP+账号连续失败 10 次锁定 15 分钟）
 *   POST /v1/auth/change-password  修改当前账号密码（需 Bearer，旧密码相符才改）
 *   POST /v1/push               推送变更
 *   GET  /v1/pull?since=<ms>    拉取增量
 *   POST /v1/devices/register   登记设备
 *
 * 登录不再由 App 本地明文比对，而是统一到这里查 D1。后台管理系统里的账号
 * 经 sync.mjs 同步进 accounts 表，后台改密码/停用/删号，App 下次登录立即生效。
 */

type Env = { DB: any; SYNC_TOKEN?: string };

type TableMeta = { pk: string[]; cols: string[] };

/** 与 schema.sql / 本地 SQLite 保持一致；cols 不含三个同步列 */
const TABLES: Record<string, TableMeta> = {
  accounts: { pk: ['username'], cols: ['username', 'password', 'store', 'role', 'position'] },
  manage_users: {
    pk: ['account'],
    cols: ['account', 'name', 'commission', 'license_start', 'license_end', 'active', 'position'],
  },
  user_limits: { pk: ['account', 'digits'], cols: ['account', 'digits', 'limit_value'] },
  // 后台下发的登录许可，App 端只读。登录时 App 优先看它，没有行再退回
  // manage_users 的期限（员工的档案行里也存了一份，供用户管理页显示）。
  licenses: { pk: ['account'], cols: ['account', 'license_start', 'license_end', 'active'] },
  orders: {
    pk: ['id'],
    cols: ['id', 'date', 'seller', 'customer', 'total', 'commission', 'redeemed', 'voided', 'qr_token', 'ticket_no', 'voided_at', 'redeemed_at', 'remark'],
  },
  tickets: { pk: ['order_id', 'kind', 'number'], cols: ['order_id', 'kind', 'number', 'quantity'] },
  sellers: { pk: ['name'], cols: ['name', 'store', 'commission_rate', 'active'] },
  stores: { pk: ['name'], cols: ['name', 'manager', 'license_end', 'monthly_sales'] },
  draws: {
    pk: ['id'],
    cols: ['id', 'draw_date', 'limit_two', 'limit_four', 'lock_at', 'first', 'second', 'third', 'locked'],
  },
  settings: { pk: ['key'], cols: ['key', 'value'] },
};

const SYNC_COLS = ['updated_at', 'deleted', 'device_id'];
const PULL_LIMIT = 2000;
const CHUNK = 40;

// 登录失败限流：同一 IP + 账号连续失败 10 次锁定 15 分钟，成功登录后清零。
const LOGIN_MAX_FAILS = 10;
const LOGIN_LOCK_MS = 15 * 60 * 1000;
const LOGIN_GUARD_KEEP_MS = 7 * 24 * 60 * 60 * 1000;

const cors = {
  'Access-Control-Allow-Origin': '*',
  'Access-Control-Allow-Methods': 'GET,POST,OPTIONS',
  'Access-Control-Allow-Headers': 'Authorization,Content-Type',
};

function json(data: unknown, status = 200): Response {
  return new Response(JSON.stringify(data, null, 2), {
    status,
    headers: { 'Content-Type': 'application/json; charset=utf-8', ...cors },
  });
}

/** 定长比较，避免 token 逐字节泄露长度信息 */
function sameToken(a: string, b: string): boolean {
  if (a.length !== b.length) return false;
  let diff = 0;
  for (let i = 0; i < a.length; i += 1) diff |= a.charCodeAt(i) ^ b.charCodeAt(i);
  return diff === 0;
}

/* ───────────────────────── 密码哈希（PBKDF2-HMAC-SHA256） ─────────────────────────
 * 与 App（app/src/password.rs）和后台（admin/server.mjs）同一套格式：
 *   p2$<iterations>$<salt_hex>$<hash_hex>
 * 旧数据里的明文密码仍可校验，登录成功后就地升级为哈希。
 */
const PASSWORD_ITERATIONS = 10000;
const passwordEncoder = new TextEncoder();

function bytesToHex(bytes: Uint8Array): string {
  let out = '';
  for (const byte of bytes) out += byte.toString(16).padStart(2, '0');
  return out;
}

function hexToBytes(hex: string): Uint8Array | null {
  if (hex.length % 2 !== 0) return null;
  const out = new Uint8Array(hex.length / 2);
  for (let i = 0; i < out.length; i += 1) {
    const part = hex.slice(i * 2, i * 2 + 2);
    if (!/^[0-9a-fA-F]{2}$/.test(part)) return null;
    out[i] = parseInt(part, 16);
  }
  return out;
}

async function pbkdf2Hex(
  password: string,
  salt: Uint8Array,
  iterations: number,
  length: number,
): Promise<string> {
  const key = await crypto.subtle.importKey(
    'raw',
    passwordEncoder.encode(password),
    'PBKDF2',
    false,
    ['deriveBits'],
  );
  const bits = await crypto.subtle.deriveBits(
    { name: 'PBKDF2', salt, iterations, hash: 'SHA-256' },
    key,
    length * 8,
  );
  return bytesToHex(new Uint8Array(bits));
}

function isHashedPassword(stored: string): boolean {
  return stored.startsWith('p2$');
}

async function hashPassword(password: string): Promise<string> {
  const salt = new Uint8Array(16);
  crypto.getRandomValues(salt);
  const hash = await pbkdf2Hex(password, salt, PASSWORD_ITERATIONS, 32);
  return `p2$${PASSWORD_ITERATIONS}$${bytesToHex(salt)}$${hash}`;
}

async function verifyPassword(password: string, stored: string): Promise<boolean> {
  if (isHashedPassword(stored)) {
    const parts = stored.slice(3).split('$');
    if (parts.length !== 3) return false;
    const iterations = Number(parts[0]);
    if (!Number.isInteger(iterations) || iterations <= 0 || iterations > 2_000_000) return false;
    const salt = hexToBytes(parts[1]);
    const expected = parts[2].toLowerCase();
    if (!salt || !expected || expected.length % 2 !== 0) return false;
    const actual = await pbkdf2Hex(password, salt, iterations, expected.length / 2);
    return sameToken(actual, expected);
  }
  return stored.length > 0 && stored === password;
}

function authorized(req: Request, env: Env): boolean {
  const expected = env.SYNC_TOKEN;
  if (!expected) return false; // 未配置 secret 时全部拒绝，避免裸奔
  const header = req.headers.get('Authorization') || '';
  const match = header.match(/^Bearer\s+(.+)$/i);
  if (!match) return false;
  return sameToken(match[1].trim(), expected);
}

function upsertSql(table: string, meta: TableMeta): string {
  const cols = [...meta.cols, ...SYNC_COLS];
  const placeholders = cols.map((_, i) => `?${i + 1}`).join(', ');
  const updates = cols
    .filter((c) => !meta.pk.includes(c))
    .map((c) => `${c} = excluded.${c}`)
    .join(', ');
  return (
    `INSERT INTO ${table} (${cols.join(', ')}) VALUES (${placeholders}) ` +
    `ON CONFLICT(${meta.pk.join(', ')}) DO UPDATE SET ${updates} ` +
    `WHERE excluded.updated_at > ${table}.updated_at`
  );
}

function normalizeRow(table: string, meta: TableMeta, raw: any, deviceId: string, now: number) {
  const row: any = {};
  // voided / ticket_no / voided_at / redeemed_at / remark 是后加的列：旧客户端在途的行可能还没带它，缺省当 0 / 空串。
  const OPTIONAL_COLS: Record<string, number | string> = { voided: 0, ticket_no: '', voided_at: '', redeemed_at: '', remark: '' };
  for (const col of meta.cols) {
    if (raw[col] === undefined) {
      if (col in OPTIONAL_COLS) {
        row[col] = OPTIONAL_COLS[col];
        continue;
      }
      throw new Error(`${table}.${col} 缺失`);
    }
    row[col] = raw[col];
  }
  const updatedAt = Number(raw.updated_at ?? now);
  if (!Number.isFinite(updatedAt) || updatedAt <= 0) {
    throw new Error(`${table}.updated_at 非法`);
  }
  row.updated_at = Math.floor(updatedAt);
  row.deleted = raw.deleted ? 1 : 0;
  row.device_id = String(raw.device_id || deviceId || '').slice(0, 64);
  return row;
}

/**
 * 登录校验：App 点登录时把账号/密码发到这里，查 D1 的 accounts 表比对。
 * 只有后台管理系统里存在、未删除、密码相符的账号才能登录——后台改密码或
 * 删号后，App 本地那份旧副本即使还在也不作数。
 *
 * 返回账号画像（不含密码）+ 许可行，App 用它们走与本地一致的期限闸门，
 * 这样「停用/到期」也以后台为准；密码绝不下发。
 * 失败原因统一成一句，避免泄露「账号存在但密码错」这类信息。
 */
function clientIp(req: Request): string {
  const cf = req.headers.get('CF-Connecting-IP');
  if (cf && cf.trim()) return cf.trim().slice(0, 64);
  const xff = req.headers.get('X-Forwarded-For');
  if (xff && xff.trim()) return xff.split(',')[0].trim().slice(0, 64);
  return 'unknown';
}

async function loginGuardGet(
  env: Env,
  key: string,
): Promise<{ fails: number; locked_until: number } | null> {
  try {
    const row = await env.DB.prepare(
      'SELECT fails, locked_until FROM login_guard WHERE guard_key = ?1',
    )
      .bind(key)
      .first();
    return row
      ? { fails: Number(row.fails || 0), locked_until: Number(row.locked_until || 0) }
      : null;
  } catch {
    // 旧库还没建 login_guard 表时不要让登录接口 500，退化为不限流。
    return null;
  }
}

async function noteLoginFail(env: Env, key: string, now: number): Promise<void> {
  try {
    const cur = await loginGuardGet(env, key);
    const active = cur && cur.locked_until <= now;
    const fails = (active ? cur.fails : 0) + 1;
    const lockedUntil = fails >= LOGIN_MAX_FAILS ? now + LOGIN_LOCK_MS : 0;
    await env.DB.prepare(
      `INSERT INTO login_guard (guard_key, fails, locked_until, updated_at)
       VALUES (?1, ?2, ?3, ?4)
       ON CONFLICT(guard_key) DO UPDATE SET
         fails = excluded.fails,
         locked_until = excluded.locked_until,
         updated_at = excluded.updated_at`,
    )
      .bind(key, lockedUntil ? 0 : fails, lockedUntil, now)
      .run();
    // 顺手清理长期不活跃的计数行，表不会无限增长。
    await env.DB.prepare('DELETE FROM login_guard WHERE updated_at < ?1')
      .bind(now - LOGIN_GUARD_KEEP_MS)
      .run();
  } catch {
    /* 限流记录失败不阻断登录校验 */
  }
}

async function clearLoginFails(env: Env, key: string): Promise<void> {
  try {
    await env.DB.prepare('DELETE FROM login_guard WHERE guard_key = ?1').bind(key).run();
  } catch {
    /* ignore */
  }
}

async function authLogin(req: Request, env: Env): Promise<Response> {
  let body: any;
  try {
    body = await req.json();
  } catch {
    return json({ ok: false, error: '请求体不是合法 JSON' }, 400);
  }
  const username = String(body?.username || '').trim().slice(0, 64);
  const password = String(body?.password ?? '');
  if (!username || !password) {
    return json({ ok: false, error: '请输入账号和密码' }, 400);
  }

  const now = Date.now();
  const guardKey = `${clientIp(req)}|${username.toLowerCase()}`;
  const guard = await loginGuardGet(env, guardKey);
  if (guard && guard.locked_until > now) {
    const retryAfter = Math.ceil((guard.locked_until - now) / 1000);
    return json(
      {
        ok: false,
        error: `失败次数过多，请 ${retryAfter} 秒后再试`,
        retry_after: retryAfter,
      },
      429,
    );
  }

  const row = await env.DB.prepare(
    `SELECT username, password, store, role, position FROM accounts
     WHERE lower(username) = lower(?1) AND deleted = 0
     ORDER BY CASE WHEN username = ?1 THEN 0 ELSE 1 END LIMIT 1`,
  )
    .bind(username)
    .first();
  const storedPassword = String(row?.password ?? '');
  if (!row || !(await verifyPassword(password, storedPassword))) {
    await noteLoginFail(env, guardKey, now);
    return json({ ok: false, error: '账号或密码不正确，或账号不存在' }, 401);
  }
  await clearLoginFails(env, guardKey);
  // 旧版明文密码：登录成功后就地升级为带盐哈希，之后 D1 不再保存明文。
  if (!isHashedPassword(storedPassword)) {
    try {
      const upgraded = await hashPassword(password);
      await env.DB.prepare(
        `UPDATE accounts SET password = ?1, updated_at = ?2
         WHERE username = ?3 AND deleted = 0 AND password = ?4`,
      )
        .bind(upgraded, Date.now(), username, storedPassword)
        .run();
    } catch {
      /* 升级失败不影响本次登录，下次登录再试 */
    }
  }

  // 许可行：管理员没有 manage_users 档案，只靠 licenses；员工两边都有。
  // 与 App 端 license_decision 同源：优先 licenses，缺行再退回 manage_users。
  let license = await env.DB.prepare(
    `SELECT license_start, license_end, active FROM licenses
     WHERE account = ?1 AND deleted = 0 LIMIT 1`,
  )
    .bind(username)
    .first();
  if (!license) {
    license = await env.DB.prepare(
      `SELECT license_start, license_end, active FROM manage_users
       WHERE account = ?1 AND deleted = 0 LIMIT 1`,
    )
      .bind(username)
      .first();
  }

  return json({
    ok: true,
    account: {
      username: String(row.username),
      store: String(row.store ?? ''),
      role: String(row.role ?? 'employee'),
      position: Number(row.position ?? 0),
    },
    license: license
      ? {
          license_start: String(license.license_start ?? ''),
          license_end: String(license.license_end ?? ''),
          active: Number(license.active ?? 0) !== 0,
        }
      : null,
    server_time: Date.now(),
    // 登录是唯一不需要 Bearer 的接口；校验通过后才把同步令牌交给 App。
    // 这样新装设备不用预先放 sync.json，登录成功即自动具备同步能力。
    sync_token: env.SYNC_TOKEN ?? '',
  });
}

/**
 * 修改密码：App 端「导航栏 → 修改密码」调用。必须带 Bearer 令牌，并提供
 * 当前账号与旧密码；只有旧密码与 D1 accounts 表相符才改成新密码。
 *
 * 密码的权威在 D1（登录就是明文比对这张表）。改完把 updated_at 设成当前
 * 时间，确保这次改动是最新版本，不会被后台较早的一次下发覆盖回去。
 * 新密码长度限制 4~64，避免空密码或超长串。
 */
async function changePassword(req: Request, env: Env): Promise<Response> {
  let body: any;
  try {
    body = await req.json();
  } catch {
    return json({ ok: false, error: '请求体不是合法 JSON' }, 400);
  }
  const username = String(body?.username || '').trim().slice(0, 64);
  const oldPassword = String(body?.old_password ?? '');
  const newPassword = String(body?.new_password ?? '');
  if (!username) return json({ ok: false, error: '缺少账号' }, 400);
  if (newPassword.length < 4 || newPassword.length > 64) {
    return json({ ok: false, error: '新密码长度需在 4 到 64 位之间' }, 400);
  }

  const row = await env.DB.prepare(
    `SELECT username, password FROM accounts
     WHERE lower(username) = lower(?1) AND deleted = 0
     ORDER BY CASE WHEN username = ?1 THEN 0 ELSE 1 END LIMIT 1`,
  )
    .bind(username)
    .first();
  if (!row) {
    return json({ ok: false, error: '账号不存在或已停用' }, 404);
  }
  const canonicalUsername = String(row.username ?? username);
  if (!(await verifyPassword(oldPassword, String(row.password ?? '')))) {
    return json({ ok: false, error: '旧密码不正确' }, 401);
  }
  if (newPassword === oldPassword) {
    return json({ ok: false, error: '新密码不能与旧密码相同' }, 400);
  }

  const now = Date.now();
  const newHash = await hashPassword(newPassword);
  await env.DB.prepare(
    `UPDATE accounts SET password = ?1, updated_at = ?2
     WHERE username = ?3 AND deleted = 0`,
  )
    .bind(newHash, now, canonicalUsername)
    .run();

  // 把新哈希带回给 App：本地 accounts 行直接存同一份哈希，
  // 不会因为本地还留着旧密码而被同步 diff 推回云端覆盖。
  return json({ ok: true, server_time: now, password_hash: newHash });
}

async function push(req: Request, env: Env): Promise<Response> {
  let body: any;
  try {
    body = await req.json();
  } catch {
    return json({ ok: false, error: '请求体不是合法 JSON' }, 400);
  }
  const deviceId = String(body?.device_id || '').slice(0, 64);
  const changes = body?.changes;
  if (!changes || typeof changes !== 'object') {
    return json({ ok: false, error: '缺少 changes 对象' }, 400);
  }

  const now = Date.now();
  // 每条语句都要带上「属于哪张表的第几行」，被拒时客户端才能只留下那几行。
  const statements: { stmt: any; table: string; index: number }[] = [];
  const applied: Record<string, number> = {};
  const rejected: Record<string, string> = {};
  const rejectedRows: { table: string; index: number; error: string }[] = [];

  for (const [table, rows] of Object.entries<any>(changes)) {
    const meta = TABLES[table];
    if (!meta) {
      rejected[table] = '未知表';
      continue;
    }
    if (!Array.isArray(rows)) {
      rejected[table] = '不是数组';
      continue;
    }
    const sql = upsertSql(table, meta);
    let count = 0;
    for (let index = 0; index < rows.length; index += 1) {
      const raw = rows[index];
      try {
        const row = normalizeRow(table, meta, raw, deviceId, now);
        // 旧版 App（≤0.11.29）改密后会把明文密码随 push 推上来；这里统一规范成哈希，
        // 避免 D1 里已经升级的 p2$ 哈希被旧设备覆盖回明文。
        if (table === 'accounts' && !row.deleted) {
          const pwd = String(row.password ?? '');
          if (pwd && !isHashedPassword(pwd)) {
            row.password = await hashPassword(pwd);
          }
        }
        const values = [...meta.cols, ...SYNC_COLS].map((c) => row[c]);
        statements.push({ stmt: env.DB.prepare(sql).bind(...values), table, index });
        count += 1;
      } catch (err: any) {
        const message = String(err?.message || err);
        rejected[`${table}[${index}]`] = message;
        rejectedRows.push({ table, index, error: message });
      }
    }
    applied[table] = count;
  }

  let written = 0;
  for (let i = 0; i < statements.length; i += CHUNK) {
    const batch = statements.slice(i, i + CHUNK);
    try {
      await env.DB.batch(batch.map((item) => item.stmt));
      written += batch.length;
    } catch {
      // 整批失败时逐条重试：定位坏行的同时尽量把好行写进去。
      for (const item of batch) {
        try {
          await item.stmt.run();
          written += 1;
        } catch (inner: any) {
          const message = String(inner?.message || inner);
          rejected[`${item.table}[${item.index}]`] = message;
          rejectedRows.push({ table: item.table, index: item.index, error: message });
        }
      }
    }
  }

  if (deviceId) {
    await env.DB.prepare(
      `INSERT INTO devices (id, name, platform, last_seen, created_at) VALUES (?1, ?2, ?3, ?4, ?4)
       ON CONFLICT(id) DO UPDATE SET last_seen = excluded.last_seen,
        name = CASE WHEN excluded.name <> '' THEN excluded.name ELSE devices.name END,
        platform = CASE WHEN excluded.platform <> '' THEN excluded.platform ELSE devices.platform END`,
    )
      .bind(
        deviceId,
        String(body?.device_name || '').slice(0, 64),
        String(body?.platform || '').slice(0, 32),
        now,
      )
      .run();
  }

  // 墓碑（软删除行）只用来告诉其他设备「这一行没了」，留太久只会让增量越来越大。
  await pruneTombstones(env, now);

  return json({
    ok: true,
    server_time: now,
    written,
    applied,
    rejected,
    rejected_rows: rejectedRows,
  });
}

/// 半年以前的墓碑可以清掉；离线超过半年的设备重新上线会把它们当成新行。
const TOMBSTONE_TTL_MS = 180 * 24 * 60 * 60 * 1000;

async function pruneTombstones(env: Env, now: number): Promise<void> {
  const cutoff = now - TOMBSTONE_TTL_MS;
  for (const table of Object.keys(TABLES)) {
    try {
      await env.DB.prepare(
        `DELETE FROM ${table} WHERE deleted = 1 AND updated_at < ?1`,
      )
        .bind(cutoff)
        .run();
    } catch {
      // 清理失败不影响推送结果。
    }
  }
}

async function pull(url: URL, env: Env): Promise<Response> {
  const since = Math.max(0, Number(url.searchParams.get('since') || '0') || 0);
  const requested = Number(url.searchParams.get('limit') || PULL_LIMIT) || PULL_LIMIT;
  const limit = Math.min(Math.max(Math.floor(requested), 1), PULL_LIMIT);
  // 复合游标：同一毫秒 updated_at 的行可能超过一页（一次 push 批量写入
  // 的所有行共用一个 now），只靠 updated_at > since 会跳过同时间戳的剩余行。
  // 客户端把每张表上一页最后一行的 (updated_at, pk...) 传回来，服务端用
  // 行值比较 (updated_at, pk...) > (?, ?...) 精确续读，不重不漏。
  let clientCursors: Record<string, { ts?: number; pk?: any[] }> = {};
  const cursorParam = url.searchParams.get('cursor');
  if (cursorParam) {
    try {
      const parsed = JSON.parse(cursorParam);
      if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) clientCursors = parsed;
    } catch {
      /* 游标损坏就按 since 重来，合并是幂等的 */
    }
  }
  const changes: Record<string, any[]> = {};
  const counts: Record<string, number> = {};
  const cursors: Record<string, { ts: number; pk: any[] }> = {};
  let hasMore = false;
  let maxAll = since;
  let minOfMax = Number.MAX_SAFE_INTEGER;

  for (const [table, meta] of Object.entries(TABLES)) {
    const orderBy = `updated_at ASC, ${meta.pk.map((p) => `${p} ASC`).join(', ')}`;
    const cursor = clientCursors[table];
    const cursorTs = Number(cursor?.ts);
    const cursorPk = Array.isArray(cursor?.pk) && cursor!.pk.length === meta.pk.length
      ? cursor!.pk
      : null;
    let results: any[];
    if (cursorPk && Number.isFinite(cursorTs) && cursorTs >= since && cursorTs > 0) {
      const tuple = `(${['updated_at', ...meta.pk].join(', ')}) > (${['?1', ...meta.pk.map((_, i) => `?${i + 2}`)].join(', ')})`;
      const stmt = env.DB.prepare(
        `SELECT * FROM ${table} WHERE ${tuple} ORDER BY ${orderBy} LIMIT ?${meta.pk.length + 2}`,
      ).bind(cursorTs, ...cursorPk, limit);
      results = (await stmt.all()).results || [];
    } else {
      results = (
        await env.DB.prepare(
          `SELECT * FROM ${table} WHERE updated_at > ?1 ORDER BY ${orderBy} LIMIT ?2`,
        )
          .bind(since, limit)
          .all()
      ).results || [];
    }
    const rows = results;
    changes[table] = rows.map((r: any) => ({ ...r, deleted: r.deleted ? 1 : 0 }));
    counts[table] = rows.length;
    if (rows.length === 0) continue;
    if (rows.length >= limit) hasMore = true;
    const last = rows[rows.length - 1];
    const lastTs = Number(last.updated_at);
    const lastPk = meta.pk.map((p) => last[p]);
    cursors[table] = { ts: lastTs, pk: lastPk };
    if (lastTs > maxAll) maxAll = lastTs;
    if (lastTs < minOfMax) minOfMax = lastTs;
  }
  const nextSince = hasMore && minOfMax !== Number.MAX_SAFE_INTEGER ? minOfMax : maxAll;

  return json({
    ok: true,
    server_time: Date.now(),
    since,
    next_since: nextSince,
    has_more: hasMore,
    counts,
    changes,
    cursors,
  });
}

async function overview(env: Env): Promise<Response> {
  const rows: { table: string; rows: number }[] = [];
  for (const table of Object.keys(TABLES)) {
    const one = await env.DB.prepare(`SELECT COUNT(*) AS n FROM ${table}`).first();
    rows.push({ table, rows: Number(one?.n || 0) });
  }
  const devices = await env.DB.prepare('SELECT COUNT(*) AS n FROM devices').first();
  const body = `<!doctype html><meta charset="utf-8">
<title>三标捞多D 云同步</title>
<style>
 body{font-family:system-ui,-apple-system,"Segoe UI",sans-serif;margin:0;padding:32px;background:#f6f5f0;color:#1f1f1f}
 h1{font-size:20px;margin:0 0 4px} p{color:#777;margin:0 0 20px;font-size:13px}
 table{border-collapse:collapse;background:#fff;border:1px solid #e6e4dc;border-radius:8px;overflow:hidden;min-width:320px}
 th,td{padding:9px 16px;text-align:left;font-size:13px;border-bottom:1px solid #f0eee6}
 th{background:#faf9f4;font-weight:600} tr:last-child td{border-bottom:0}
 code{background:#efeee7;padding:1px 5px;border-radius:4px;font-size:12px}
</style>
<h1>三标捞多D · 云同步后端</h1>
<p>D1: <code>sanbiao-lite</code> · 设备 <code>${Number(devices?.n || 0)}</code> 台 · 服务器时间 ${new Date().toISOString()}</p>
<table><tr><th>表</th><th>行数</th></tr>
${rows.map((r) => `<tr><td>${r.table}</td><td>${r.rows}</td></tr>`).join('')}
</table>`;
  return new Response(body, { headers: { 'Content-Type': 'text/html; charset=utf-8' } });
}

export default {
  async fetch(req: Request, env: Env): Promise<Response> {
    const url = new URL(req.url);

    if (req.method === 'OPTIONS') {
      return new Response(null, { status: 204, headers: cors });
    }
    if (req.method === 'GET' && url.pathname === '/') {
      return overview(env);
    }
    if (req.method === 'GET' && url.pathname === '/v1/health') {
      return json({ ok: true, service: 'sanbiao-lite-sync', server_time: Date.now() });
    }
    if (!url.pathname.startsWith('/v1/')) {
      return json({ ok: false, error: 'not found' }, 404);
    }
    // 登录接口必须放在全局令牌校验之前：新设备还没有令牌，但账号密码
    // 可以直接由 D1 裁决；校验通过后响应里会带回同步令牌。
    if (req.method === 'POST' && url.pathname === '/v1/auth/login') {
      return authLogin(req, env);
    }
    if (!authorized(req, env)) {
      return json({ ok: false, error: '未授权：缺少或错误的 Bearer token' }, 401);
    }
    if (req.method === 'POST' && url.pathname === '/v1/auth/change-password') {
      return changePassword(req, env);
    }
    if (req.method === 'POST' && url.pathname === '/v1/push') {
      return push(req, env);
    }
    if (req.method === 'GET' && url.pathname === '/v1/pull') {
      return pull(url, env);
    }
    if (req.method === 'POST' && url.pathname === '/v1/devices/register') {
      const body: any = await req.json().catch(() => ({}));
      const id = String(body?.id || '').slice(0, 64);
      if (!id) return json({ ok: false, error: '缺少 id' }, 400);
      const now = Date.now();
      await env.DB.prepare(
        `INSERT INTO devices (id, name, platform, last_seen, created_at) VALUES (?1, ?2, ?3, ?4, ?4)
         ON CONFLICT(id) DO UPDATE SET last_seen = excluded.last_seen`,
      )
        .bind(id, String(body?.name || ''), String(body?.platform || ''), now)
        .run();
      return json({ ok: true, server_time: now, device: id });
    }
    return json({ ok: false, error: 'not found' }, 404);
  },
};
