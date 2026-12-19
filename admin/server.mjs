#!/usr/bin/env node
/**
 * 三标捞多D · 后台管理服务
 *
 * 零依赖：node:http + node:sqlite + node:crypto。
 * 数据落在 admin/data/admin.db，会员字段与 App 的
 * accounts / manage_users 对齐（账号、姓名、角色、门店、佣金、有效期、启停）。
 *
 * 启动：node admin/server.mjs [--port 8788] [--host 127.0.0.1]
 */

import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import crypto from 'node:crypto';
import { mkdirSync, existsSync, readFileSync, writeFileSync, statSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { DatabaseSync } from 'node:sqlite';
import { createSync } from './sync.mjs';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const PUBLIC_DIR = path.join(HERE, 'public');
const DATA_DIR = path.join(HERE, 'data');
const DB_FILE = path.join(DATA_DIR, 'admin.db');
const SECRET_FILE = path.join(DATA_DIR, 'secret.key');

const argv = process.argv.slice(2);
const flag = (name, fallback) => {
  const i = argv.indexOf(`--${name}`);
  return i >= 0 && argv[i + 1] ? argv[i + 1] : fallback;
};
const PORT = Number(flag('port', process.env.ADMIN_PORT || 8788));
const HOST = flag('host', '127.0.0.1');
const SESSION_DAYS = 7;
const DAY_MS = 24 * 60 * 60 * 1000;

/* ------------------------------------------------------------------ 数据库 */

mkdirSync(DATA_DIR, { recursive: true });
const db = new DatabaseSync(DB_FILE);
db.exec(readFileSync(path.join(HERE, 'schema.sql'), 'utf8'));

/** 老库补列：members 的 2/4 位限额是后加的，直接 ALTER 保持兼容。 */
function ensureColumn(table, column, ddl) {
  const columns = db.prepare(`PRAGMA table_info(${table})`).all().map((row) => row.name);
  if (!columns.includes(column)) db.exec(`ALTER TABLE ${table} ADD COLUMN ${ddl}`);
}
ensureColumn('members', 'limit_two', 'limit_two INTEGER NOT NULL DEFAULT 200');
ensureColumn('members', 'limit_four', 'limit_four INTEGER NOT NULL DEFAULT 10');

const sync = createSync(db, DATA_DIR, (line) => console.log(line));

const secretPathOk = existsSync(SECRET_FILE);
let SECRET = secretPathOk ? readFileSync(SECRET_FILE, 'utf8').trim() : '';
if (!SECRET) {
  SECRET = crypto.randomBytes(32).toString('hex');
  // 同步写，避免首次启动时并发请求读到空密钥。
  writeFileSync(SECRET_FILE, SECRET, { mode: 0o600 });
}

/* -------------------------------------------------------------- 密码与会话 */

function hashPassword(plain) {
  const salt = crypto.randomBytes(16).toString('hex');
  const hash = crypto.scryptSync(String(plain), salt, 64).toString('hex');
  return `s2$${salt}$${hash}`;
}

function verifyPassword(plain, stored) {
  const [ver, salt, hash] = String(stored || '').split('$');
  if (ver !== 's2' || !salt || !hash) return false;
  const candidate = crypto.scryptSync(String(plain), salt, 64);
  const expected = Buffer.from(hash, 'hex');
  return candidate.length === expected.length && crypto.timingSafeEqual(candidate, expected);
}

/**
 * 会员（App 登录账号）密码哈希：PBKDF2-HMAC-SHA256，格式
 * `p2$<iterations>$<salt_hex>$<hash_hex>`，与 App（password.rs）和
 * Cloudflare Worker 完全一致。旧版明文密码在启动迁移或下次保存时升级。
 */
const MEMBER_PASSWORD_ITERATIONS = 10000;

function hashMemberPassword(plain) {
  const salt = crypto.randomBytes(16);
  const hash = crypto.pbkdf2Sync(String(plain), salt, MEMBER_PASSWORD_ITERATIONS, 32, 'sha256');
  return `p2$${MEMBER_PASSWORD_ITERATIONS}$${salt.toString('hex')}$${hash.toString('hex')}`;
}

function isHashedMemberPassword(stored) {
  return String(stored || '').startsWith('p2$');
}

function signSession(payload) {
  const body = Buffer.from(JSON.stringify(payload)).toString('base64url');
  const mac = crypto.createHmac('sha256', SECRET).update(body).digest('base64url');
  return `${body}.${mac}`;
}

function readSession(req) {
  const raw = parseCookies(req)['sb_admin'];
  if (!raw) return null;
  const [body, mac] = raw.split('.');
  if (!body || !mac) return null;
  const expect = crypto.createHmac('sha256', SECRET).update(body).digest('base64url');
  if (mac.length !== expect.length) return null;
  if (!crypto.timingSafeEqual(Buffer.from(mac), Buffer.from(expect))) return null;
  try {
    const payload = JSON.parse(Buffer.from(body, 'base64url').toString('utf8'));
    if (!payload?.uid || !payload?.exp || payload.exp < Date.now()) return null;
    if (!payload.pv) return null;
    const row = db.prepare('SELECT password_hash FROM admins WHERE id = ?').get(payload.uid);
    if (!row || row.password_hash.slice(0, 16) !== payload.pv) return null;
    return payload;
  } catch {
    return null;
  }
}

function parseCookies(req) {
  const out = {};
  for (const part of String(req.headers.cookie || '').split(';')) {
    const idx = part.indexOf('=');
    if (idx < 0) continue;
    out[part.slice(0, idx).trim()] = decodeURIComponent(part.slice(idx + 1).trim());
  }
  return out;
}

/* ------------------------------------------------------------------- 工具 */

const now = () => Date.now();
const todayIso = () => new Date().toLocaleDateString('sv-SE'); // 本地时区的 YYYY-MM-DD

function json(res, status, data) {
  const body = JSON.stringify(data);
  res.writeHead(status, {
    'Content-Type': 'application/json; charset=utf-8',
    'Cache-Control': 'no-store',
  });
  res.end(body);
}

function fail(res, status, message) {
  json(res, status, { ok: false, error: message });
}

function readBody(req) {
  return new Promise((resolve, reject) => {
    let size = 0;
    const chunks = [];
    req.on('data', (chunk) => {
      size += chunk.length;
      if (size > 1_000_000) {
        reject(new Error('请求体过大'));
        req.destroy();
        return;
      }
      chunks.push(chunk);
    });
    req.on('end', () => {
      if (!chunks.length) return resolve({});
      try {
        resolve(JSON.parse(Buffer.concat(chunks).toString('utf8')));
      } catch {
        reject(new Error('请求体不是合法 JSON'));
      }
    });
    req.on('error', reject);
  });
}

const ACCOUNT_RE = /^[A-Za-z0-9_.-]{2,32}$/;
const DATE_RE = /^\d{4}-\d{2}-\d{2}$/;

function normalizeMember(raw, existing) {
  const src = raw || {};
  const account = String(src.account ?? existing?.account ?? '').trim();
  const name = String(src.name ?? existing?.name ?? '').trim();
  const role = String(src.role ?? existing?.role ?? 'employee').trim();
  const store = String(src.store ?? existing?.store ?? '中心店').trim() || '中心店';
  const commission = String(src.commission ?? existing?.commission ?? '0.12').trim();
  const licenseStart = String(src.license_start ?? existing?.license_start ?? '').trim();
  const licenseEnd = String(src.license_end ?? existing?.license_end ?? '').trim();
  const active = src.active === undefined ? (existing?.active ?? 1) : src.active ? 1 : 0;
  const note = String(src.note ?? existing?.note ?? '').trim().slice(0, 200);
  const password = src.password === undefined ? '' : String(src.password);
  const limitTwo = src.limit_two === undefined ? Number(existing?.limit_two ?? 200) : Math.trunc(Number(src.limit_two));
  const limitFour = src.limit_four === undefined ? Number(existing?.limit_four ?? 10) : Math.trunc(Number(src.limit_four));

  if (!ACCOUNT_RE.test(account)) throw new Error('账号需 2–32 位，仅限字母、数字、下划线、点、横线');
  if (!name) throw new Error('请填写姓名');
  if (name.length > 32) throw new Error('姓名最多 32 个字符');
  if (role !== 'admin' && role !== 'employee') throw new Error('类型只能是管理员或员工');
  if (!DATE_RE.test(licenseStart) || !DATE_RE.test(licenseEnd)) throw new Error('有效期格式应为 年-月-日');
  if (licenseEnd < licenseStart) throw new Error('到期日期不能早于起始日期');
  if (commission && !/^\d+(\.\d+)?$/.test(commission)) throw new Error('佣金比例应为数字，例如 0.12');
  if (password && password.length < 4) throw new Error('密码至少 4 位');
  if (!Number.isFinite(limitTwo) || limitTwo < 0 || limitTwo > 100000) throw new Error('2 位数限额应是 0–100000 的整数');
  if (!Number.isFinite(limitFour) || limitFour < 0 || limitFour > 100000) throw new Error('4 位数限额应是 0–100000 的整数');
  return {
    account, name, role, store, commission, licenseStart, licenseEnd, active, note, password,
    limitTwo, limitFour,
  };
}

function audit(actor, action, target, detail = '') {
  db.prepare('INSERT INTO audit_log(at, actor, action, target, detail) VALUES (?,?,?,?,?)')
    .run(now(), actor, action, target, detail);
}

function liveMemberByAccount(account) {
  return db.prepare('SELECT * FROM members WHERE account = ? AND deleted = 0').get(account);
}

// 账号唯一性不区分大小写：登录时 App/Worker 按大小写不敏感匹配，若同时存在
// Admin 与 admin 会造成命中歧义。
function liveMemberByAccountCI(account) {
  return db.prepare("SELECT * FROM members WHERE account = ? COLLATE NOCASE AND deleted = 0").get(account);
}

function liveAdminCount(excludeId = -1) {
  return Number(
    db.prepare("SELECT COUNT(*) AS n FROM members WHERE role = 'admin' AND deleted = 0 AND id <> ?")
      .get(excludeId)?.n || 0,
  );
}

function memberRow(row) {
  return {
    id: row.id,
    account: row.account,
    name: row.name,
    role: row.role,
    store: row.store,
    // 密码只保存哈希，不再把存储值回传给前端；界面只显示「已设置」。
    has_password: Boolean(row.password),
    commission: row.commission,
    license_start: row.license_start,
    license_end: row.license_end,
    active: !!row.active,
    note: row.note,
    limit_two: row.limit_two,
    limit_four: row.limit_four,
    created_at: row.created_at,
    updated_at: row.updated_at,
  };
}

function stats() {
  const today = todayIso();
  const soon = new Date(Date.now() + 30 * DAY_MS).toLocaleDateString('sv-SE');
  const one = (sql, ...args) => Number(db.prepare(sql).get(...args)?.n || 0);
  return {
    total: one('SELECT COUNT(*) AS n FROM members WHERE deleted = 0'),
    admins: one("SELECT COUNT(*) AS n FROM members WHERE deleted = 0 AND role = 'admin'"),
    employees: one("SELECT COUNT(*) AS n FROM members WHERE deleted = 0 AND role = 'employee'"),
    active: one('SELECT COUNT(*) AS n FROM members WHERE deleted = 0 AND active = 1'),
    expired: one('SELECT COUNT(*) AS n FROM members WHERE deleted = 0 AND license_end < ?', today),
    expiring: one(
      'SELECT COUNT(*) AS n FROM members WHERE deleted = 0 AND license_end >= ? AND license_end <= ?',
      today,
      soon,
    ),
    today,
  };
}

/* ----------------------------------------------------------------- 第一次跑 */

if (!db.prepare('SELECT COUNT(*) AS n FROM admins').get().n) {
  const t = now();
  db.prepare('INSERT INTO admins(username, password_hash, display_name, created_at) VALUES (?,?,?,?)')
    .run('admin', hashPassword('123456'), '超级管理员', t);
  console.log('[init] 已创建后台登录账号 admin / 123456');
}

if (!db.prepare('SELECT COUNT(*) AS n FROM members').get().n) {
  const t = now();
  const seedPw = hashMemberPassword('123456');
  const seeds = [
    ['admin', '管理员', 'admin', '中心店', seedPw, '0', '2026-02-06', '2027-02-06', 1, 0, 0],
    ['c002', 'YAJAYRA', 'employee', '中心店', seedPw, '0.12', '2026-02-06', '2027-02-06', 0, 200, 10],
    ['c003', '红姐', 'employee', '中心店', seedPw, '0.2', '2026-02-06', '2027-02-06', 1, 200, 10],
    ['c004', 'Yesica', 'employee', '中心店', seedPw, '0.13', '2026-02-06', '2027-02-06', 1, 200, 10],
  ];
  const insert = db.prepare(
    `INSERT INTO members(account, name, role, store, password, commission,
       license_start, license_end, active, limit_two, limit_four, created_at, updated_at)
     VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?)`,
  );
  for (const s of seeds) insert.run(...s, t, t);
  console.log(`[init] 已写入 ${seeds.length} 个初始会员`);
}

// 旧数据迁移：members.password 里的明文密码升级成 p2$ 哈希，并排队推给云端，
// 之后 D1 的 accounts.password 也只剩哈希（Worker 登录同样兼容旧明文并就地升级）。
{
  const plainRows = db
    .prepare("SELECT id, password, updated_at FROM members WHERE password <> '' AND password NOT LIKE 'p2$%'")
    .all();
  for (const row of plainRows) {
    const stamp = Math.max(now(), Number(row.updated_at || 0) + 1);
    db.prepare('UPDATE members SET password = ?, updated_at = ? WHERE id = ?')
      .run(hashMemberPassword(row.password), stamp, row.id);
    const saved = db.prepare('SELECT * FROM members WHERE id = ?').get(row.id);
    sync.enqueue(saved);
  }
  if (plainRows.length) {
    console.log(`[migrate] 已把 ${plainRows.length} 个会员的明文密码升级为哈希`);
    sync.schedulePush(0);
  }
}

/* ------------------------------------------------------------------- 路由 */

async function apiSession(req, res) {
  const session = readSession(req);
  if (!session) return json(res, 200, { ok: true, logged_in: false });
  const admin = db.prepare('SELECT username, display_name, last_login_at FROM admins WHERE id = ?')
    .get(session.uid);
  if (!admin) return json(res, 200, { ok: true, logged_in: false });
  return json(res, 200, {
    ok: true,
    logged_in: true,
    admin: {
      username: admin.username,
      display_name: admin.display_name,
      last_login_at: admin.last_login_at,
    },
  });
}

/* ─────────────── 登录防护：公网暴露（Cloudflare 隧道）后必备 ─────────────── */

// 同一来源连续失败 5 次即锁 60 秒，挡住暴力破解。放在内存里，重启即清零。
const LOGIN_MAX_FAILS = 5;
const LOGIN_LOCK_MS = 60_000;
const loginFails = new Map();

function clientIp(req) {
  const raw = req.headers['cf-connecting-ip']
    || req.headers['x-forwarded-for']
    || req.socket.remoteAddress
    || '';
  return String(raw).split(',')[0].trim();
}

function loginLockSeconds(ip) {
  const e = loginFails.get(ip);
  if (!e || !e.until) return 0;
  const left = e.until - Date.now();
  if (left > 0) return Math.ceil(left / 1000);
  loginFails.delete(ip);
  return 0;
}

function noteLoginFail(ip) {
  if (loginFails.size > 500) {
    const t = Date.now();
    for (const [k, v] of loginFails) if (!v.until || v.until < t) loginFails.delete(k);
  }
  const e = loginFails.get(ip) || { n: 0, until: 0 };
  e.n += 1;
  if (e.n >= LOGIN_MAX_FAILS) {
    e.until = Date.now() + LOGIN_LOCK_MS;
    e.n = 0;
  }
  loginFails.set(ip, e);
}

// 走隧道时 Cloudflare 会带 x-forwarded-proto: https，此时才给 Cookie 加 Secure。
// 局域网用 http 直连时不能加，否则浏览器会直接丢掉这个 Cookie。
function isSecureReq(req) {
  return req.headers['x-forwarded-proto'] === 'https' || !!req.socket.encrypted;
}

function sessionCookie(req, token, maxAgeSec) {
  const secure = isSecureReq(req) ? '; Secure' : '';
  return `sb_admin=${token}; Path=/; HttpOnly; SameSite=Lax; Max-Age=${maxAgeSec}${secure}`;
}

async function apiLogin(req, res) {
  const ip = clientIp(req);
  const lock = loginLockSeconds(ip);
  if (lock > 0) return fail(res, 429, `失败次数过多，请 ${lock} 秒后再试`);

  const body = await readBody(req);
  const username = String(body.username || '').trim();
  const password = String(body.password || '');
  if (!username || !password) return fail(res, 400, '请输入账号和密码');

  const admin = db.prepare(
    `SELECT * FROM admins WHERE lower(username) = lower(?) ORDER BY CASE WHEN username = ? THEN 0 ELSE 1 END LIMIT 1`,
  ).get(username, username);
  if (!admin || !verifyPassword(password, admin.password_hash)) {
    noteLoginFail(ip);
    return fail(res, 401, '账号或密码不正确');
  }
  loginFails.delete(ip);
  const exp = now() + SESSION_DAYS * DAY_MS;
  db.prepare('UPDATE admins SET last_login_at = ? WHERE id = ?').run(now(), admin.id);
  audit(username, 'login', '-', (req.headers['user-agent']?.slice(0, 80) || '') + ` [${ip}]`);
  const token = signSession({
    uid: admin.id,
    u: admin.username,
    exp,
    // 密码指纹：改密码后旧会话自动失效，避免"密码换了但对方仍在线"。
    pv: admin.password_hash.slice(0, 16),
  });
  res.writeHead(200, {
    'Content-Type': 'application/json; charset=utf-8',
    'Set-Cookie': sessionCookie(req, token, SESSION_DAYS * 86400),
  });
  res.end(JSON.stringify({ ok: true, admin: { username: admin.username, display_name: admin.display_name } }));
}

async function apiLogout(req, res) {
  const session = readSession(req);
  if (session) audit(session.u, 'logout', '-');
  res.writeHead(200, {
    'Content-Type': 'application/json; charset=utf-8',
    'Set-Cookie': sessionCookie(req, '', 0),
  });
  res.end(JSON.stringify({ ok: true }));
}

async function apiChangePassword(req, res, session) {
  const body = await readBody(req);
  const oldPassword = String(body.old_password || '');
  const newPassword = String(body.new_password || '');
  if (newPassword.length < 6) return fail(res, 400, '新密码至少 6 位');
  const admin = db.prepare('SELECT * FROM admins WHERE id = ?').get(session.uid);
  if (!admin || !verifyPassword(oldPassword, admin.password_hash)) {
    return fail(res, 401, '原密码不正确');
  }
  db.prepare('UPDATE admins SET password_hash = ? WHERE id = ?').run(hashPassword(newPassword), admin.id);
  audit(session.u, 'change_password', session.u);
  return json(res, 200, { ok: true });
}

function apiStats(res) {
  return json(res, 200, { ok: true, stats: stats() });
}

function apiMembers(req, res, url) {
  const q = String(url.searchParams.get('q') || '').trim();
  const role = String(url.searchParams.get('role') || '').trim();
  const clauses = ['deleted = 0'];
  const args = [];
  if (q) {
    clauses.push('(account LIKE ? OR name LIKE ? OR store LIKE ?)');
    const like = `%${q}%`;
    args.push(like, like, like);
  }
  if (role === 'admin' || role === 'employee') {
    clauses.push('role = ?');
    args.push(role);
  }
  const rows = db
    .prepare(
      `SELECT * FROM members WHERE ${clauses.join(' AND ')}
       ORDER BY CASE role WHEN 'admin' THEN 0 ELSE 1 END, license_end ASC, account ASC`,
    )
    .all(...args);
  return json(res, 200, { ok: true, members: rows.map(memberRow), stats: stats() });
}

async function apiCreateMember(req, res, session) {
  const body = await readBody(req);
  let m;
  try {
    m = normalizeMember(body, null);
  } catch (err) {
    return fail(res, 400, err.message);
  }
  if (!m.password) return fail(res, 400, '请为会员设置登录密码');
  if (liveMemberByAccountCI(m.account)) return fail(res, 409, `账号 ${m.account} 已存在`);

  const t = now();
  db.prepare(
    `INSERT INTO members(account, name, role, store, password, commission,
       license_start, license_end, active, note, limit_two, limit_four, created_at, updated_at)
     VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)`,
  ).run(
    m.account, m.name, m.role, m.store, hashMemberPassword(m.password), m.commission,
    m.licenseStart, m.licenseEnd, m.active, m.note, m.limitTwo, m.limitFour, t, t,
  );
  audit(session.u, 'create_member', m.account, `${m.role} ${m.licenseStart}~${m.licenseEnd}`);
  const created = liveMemberByAccount(m.account);
  sync.enqueue(created);
  sync.schedulePush();
  return json(res, 200, { ok: true, member: memberRow(created), sync: sync.status() });
}

async function apiUpdateMember(req, res, session, id) {
  const existing = db.prepare('SELECT * FROM members WHERE id = ? AND deleted = 0').get(id);
  if (!existing) return fail(res, 404, '会员不存在或已删除');

  const body = await readBody(req);
  let m;
  try {
    m = normalizeMember(body, existing);
  } catch (err) {
    return fail(res, 400, err.message);
  }
  if (existing.role === 'admin' && m.role !== 'admin' && liveAdminCount(existing.id) === 0) {
    return fail(res, 400, '至少保留一名管理员，无法把最后一名管理员改成员工');
  }
  const clash = liveMemberByAccountCI(m.account);
  if (clash && clash.id !== existing.id) return fail(res, 409, `账号 ${m.account} 已被占用`);

  let password = existing.password;
  if (m.password) {
    password = hashMemberPassword(m.password);
  } else if (password && !isHashedMemberPassword(password)) {
    password = hashMemberPassword(password);
  }
  // 保证这一行的时间戳严格递增，否则同一毫秒内的两次修改会被 LWW 吞掉。
  const stamp = Math.max(now(), Number(existing.updated_at) + 1);
  db.prepare(
    `UPDATE members SET account = ?, name = ?, role = ?, store = ?, password = ?,
       commission = ?, license_start = ?, license_end = ?, active = ?, note = ?,
       limit_two = ?, limit_four = ?, updated_at = ?
     WHERE id = ?`,
  ).run(
    m.account, m.name, m.role, m.store, password, m.commission,
    m.licenseStart, m.licenseEnd, m.active, m.note, m.limitTwo, m.limitFour, stamp, existing.id,
  );
  audit(
    session.u,
    'update_member',
    m.account,
    `role ${existing.role}->${m.role}; 有效期 ${existing.license_start}~${existing.license_end} -> ${m.licenseStart}~${m.licenseEnd}; 状态 ${existing.active}->${m.active}`,
  );
  const saved = db.prepare('SELECT * FROM members WHERE id = ?').get(existing.id);
  sync.enqueue(saved, existing);
  sync.schedulePush();
  return json(res, 200, { ok: true, member: memberRow(saved), sync: sync.status() });
}

async function apiDeleteMember(req, res, session, id) {
  const existing = db.prepare('SELECT * FROM members WHERE id = ? AND deleted = 0').get(id);
  if (!existing) return fail(res, 404, '会员不存在或已删除');
  if (existing.role === 'admin' && liveAdminCount(existing.id) === 0) {
    return fail(res, 400, '至少保留一名管理员，无法删除最后一名管理员');
  }
  const stamp = Math.max(now(), Number(existing.updated_at) + 1);
  db.prepare('UPDATE members SET deleted = 1, updated_at = ? WHERE id = ?').run(stamp, existing.id);
  audit(session.u, 'delete_member', existing.account, `${existing.name} ${existing.role}`);
  sync.enqueueDelete({ ...existing, updated_at: stamp });
  sync.schedulePush();
  return json(res, 200, { ok: true, sync: sync.status() });
}

function apiAudit(res, url) {
  const limit = Math.min(Math.max(Number(url.searchParams.get('limit') || 30), 1), 200);
  const rows = db
    .prepare('SELECT at, actor, action, target, detail FROM audit_log ORDER BY at DESC LIMIT ?')
    .all(limit);
  return json(res, 200, { ok: true, entries: rows });
}

/* ------------------------------------------------------------------ 云同步 */

function apiSyncStatus(res) {
  return json(res, 200, { ok: true, sync: sync.status() });
}

async function apiSyncConfig(req, res, session) {
  const body = await readBody(req);
  const saved = sync.saveConfig(body || {});
  audit(session.u, 'sync_config', saved.url || '-', saved.enabled ? '启用' : '停用');
  // 重新启用自动推送时，把之前积压的行立刻补推。
  if (saved.enabled && saved.pending) sync.schedulePush(0);
  return json(res, 200, { ok: true, sync: saved });
}

async function apiSyncTest(req, res) {
  try {
    const result = await sync.test();
    return json(res, 200, { ok: true, result });
  } catch (err) {
    return fail(res, 502, err.message);
  }
}

async function apiSyncRun(req, res, session) {
  const body = await readBody(req).catch(() => ({}));
  const direction = ['both', 'pull', 'push'].includes(body?.direction) ? body.direction : 'both';
  try {
    const result = await sync.run(direction);
    audit(
      session.u,
      'sync_run',
      direction,
      `pull ${result.pull?.applied ?? 0} · push ${result.push?.written ?? 0}`,
    );
    return json(res, 200, { ok: true, result, sync: sync.status() });
  } catch (err) {
    return fail(res, 502, err.message);
  }
}

async function apiSyncResend(req, res, session) {
  try {
    const queued = sync.resendAll();
    const pushed = await sync.push();
    audit(
      session.u,
      'sync_resend',
      '-',
      `${queued.members} 个会员 / ${queued.rows} 行 · 推送 ${pushed.written ?? 0}`,
    );
    return json(res, 200, { ok: true, queued, pushed, sync: sync.status() });
  } catch (err) {
    return fail(res, 502, err.message);
  }
}

/* ------------------------------------------------------------ App 版本发布 */

const DOWNLOAD_DIR = path.join(PUBLIC_DIR, 'download');
const MANIFEST_FILE = path.join(DOWNLOAD_DIR, 'version.json');
const MAX_APK_BYTES = 100 * 1024 * 1024;
const APP_VERSION_RE = /^\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?$/;
const pendingUploads = new Map();

function readRawBody(req, maxBytes) {
  return new Promise((resolve, reject) => {
    let size = 0;
    const chunks = [];
    req.on('data', (chunk) => {
      size += chunk.length;
      if (size > maxBytes) {
        reject(new Error('APK 文件过大（上限 100MB）'));
        req.destroy();
        return;
      }
      chunks.push(chunk);
    });
    req.on('end', () => resolve(Buffer.concat(chunks)));
    req.on('error', reject);
  });
}

function requestOrigin(req) {
  const proto = req.headers['x-forwarded-proto'] === 'https' ? 'https' : 'http';
  const host = req.headers.host || `127.0.0.1:${PORT}`;
  return `${proto}://${host}`;
}

function readManifest() {
  try {
    return JSON.parse(readFileSync(MANIFEST_FILE, 'utf8'));
  } catch {
    return null;
  }
}

function appReleaseRows() {
  return db
    .prepare(
      `SELECT id, version_code, version_name, apk_file, apk_size, sha256, notes,
              min_version_code, published_at, published_by
         FROM app_releases ORDER BY id DESC LIMIT 30`,
    )
    .all()
    .map((r) => ({
      id: r.id,
      versionCode: r.version_code,
      versionName: r.version_name,
      apkFile: r.apk_file,
      apkSize: r.apk_size,
      sha256: r.sha256,
      notes: r.notes,
      minVersionCode: r.min_version_code,
      publishedAt: r.published_at,
      publishedBy: r.published_by,
    }));
}

async function apiAppReleasePrepare(req, res, session) {
  const body = await readBody(req);
  const versionCode = Number(body.versionCode);
  const versionName = String(body.versionName || '').trim();
  const minRaw = body.minVersionCode;
  const minVersionCode = minRaw === '' || minRaw == null ? 0 : Number(minRaw);
  const notes = String(body.notes || '').trim().slice(0, 4000);
  if (!Number.isInteger(versionCode) || versionCode < 1 || versionCode > 2_000_000_000) {
    throw new Error('versionCode 必须是正整数');
  }
  if (!APP_VERSION_RE.test(versionName) || versionName.length > 32) {
    throw new Error('版本名格式应类似 0.11.28');
  }
  if (!Number.isInteger(minVersionCode) || minVersionCode < 0 || minVersionCode > versionCode) {
    throw new Error('最低可用版本必须是 0 到当前 versionCode 之间的整数');
  }
  if (!notes) throw new Error('请填写更新说明');
  const current = readManifest();
  if (current && versionCode <= Number(current.versionCode)) {
    throw new Error(`versionCode 必须大于当前线上版本 ${current.versionCode}`);
  }
  const nowMs = Date.now();
  for (const [key, value] of pendingUploads) {
    if (value.expiresAt < nowMs) pendingUploads.delete(key);
  }
  const token = crypto.randomBytes(16).toString('hex');
  pendingUploads.set(token, {
    meta: { versionCode, versionName, minVersionCode, notes },
    actor: session.u,
    expiresAt: nowMs + 15 * 60 * 1000,
  });
  return json(res, 200, { ok: true, token });
}

async function apiAppReleaseUpload(req, res, url, session) {
  const token = String(url.searchParams.get('token') || '');
  const pending = pendingUploads.get(token);
  if (!pending || pending.expiresAt < Date.now()) {
    pendingUploads.delete(token);
    return fail(res, 400, '上传令牌已失效，请重新提交表单');
  }
  const bytes = await readRawBody(req, MAX_APK_BYTES);
  if (bytes.length < 100 * 1024) return fail(res, 400, 'APK 文件过小，请确认选择的是安装包');
  if (bytes[0] !== 0x50 || bytes[1] !== 0x4b) {
    return fail(res, 400, '文件不是有效的 APK（ZIP）');
  }
  const { versionCode, versionName, minVersionCode, notes } = pending.meta;
  const current = readManifest();
  if (current && versionCode <= Number(current.versionCode)) {
    pendingUploads.delete(token);
    return fail(res, 409, `versionCode 必须大于当前线上版本 ${current.versionCode}`);
  }
  mkdirSync(DOWNLOAD_DIR, { recursive: true });
  const apkFile = `sanbiao-lite-${versionName}-arm64.apk`;
  writeFileSync(path.join(DOWNLOAD_DIR, apkFile), bytes);
  const sha256 = crypto.createHash('sha256').update(bytes).digest('hex');
  const publishedAt = new Date().toLocaleString('sv-SE', { hour12: false }).slice(0, 16);
  const manifest = {
    versionCode,
    versionName,
    apkUrl: `${requestOrigin(req)}/download/${apkFile}`,
    sha256,
    notes,
    minVersionCode,
    publishedAt,
  };
  writeFileSync(MANIFEST_FILE, JSON.stringify(manifest, null, 2) + '\n');
  db.prepare(
    `INSERT INTO app_releases(version_code, version_name, apk_file, apk_size, sha256,
       notes, min_version_code, published_at, published_by)
     VALUES (?,?,?,?,?,?,?,?,?)`,
  ).run(
    versionCode,
    versionName,
    apkFile,
    bytes.length,
    sha256,
    notes,
    minVersionCode,
    publishedAt,
    pending.actor || session.u,
  );
  audit(
    session.u,
    'app_release',
    `v${versionName} (${versionCode})`,
    `${(bytes.length / 1048576).toFixed(1)} MB · sha256 ${sha256.slice(0, 12)}… · 最低版本 ${minVersionCode}`,
  );
  pendingUploads.delete(token);
  return json(res, 200, { ok: true, release: manifest });
}

function apiAppReleases(res) {
  return json(res, 200, { ok: true, current: readManifest(), releases: appReleaseRows() });
}

/* ------------------------------------------------------------- 静态文件 */
const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.ico': 'image/x-icon',
  '.woff2': 'font/woff2',
  '.apk': 'application/vnd.android.package-archive',
};

async function serveStatic(res, pathname) {
  const rel = pathname === '/' ? 'index.html' : pathname.replace(/^\/+/, '');
  const file = path.join(PUBLIC_DIR, rel);
  if (!file.startsWith(PUBLIC_DIR)) return fail(res, 403, 'forbidden');
  let info;
  try {
    info = statSync(file);
  } catch {
    return fail(res, 404, 'not found');
  }
  if (!info.isFile()) return fail(res, 404, 'not found');
  const body = await readFile(file);
  res.writeHead(200, {
    'Content-Type': MIME[path.extname(file).toLowerCase()] || 'application/octet-stream',
    'Cache-Control': 'no-cache',
    'X-Content-Type-Options': 'nosniff',
  });
  res.end(body);
}

/* ------------------------------------------------------------------ server */

const server = http.createServer(async (req, res) => {
  const url = new URL(req.url, `http://${req.headers.host || 'localhost'}`);
  const { pathname } = url;

  try {
    if (!pathname.startsWith('/api/')) {
      if (req.method !== 'GET' && req.method !== 'HEAD') return fail(res, 405, 'method not allowed');
      return serveStatic(res, pathname);
    }

    // 登录相关不需要会话；其余 /api/* 一律要求已登录。
    if (pathname === '/api/session' && req.method === 'GET') return apiSession(req, res);
    if (pathname === '/api/login' && req.method === 'POST') return apiLogin(req, res);
    if (pathname === '/api/logout' && req.method === 'POST') return apiLogout(req, res);

    const session = readSession(req);
    if (!session) return fail(res, 401, '登录已过期，请重新登录');

    if (pathname === '/api/password' && req.method === 'POST') return apiChangePassword(req, res, session);
    if (pathname === '/api/stats' && req.method === 'GET') return apiStats(res);
    if (pathname === '/api/audit' && req.method === 'GET') return apiAudit(res, url);
    if (pathname === '/api/sync' && req.method === 'GET') return apiSyncStatus(res);
    if (pathname === '/api/sync/config' && req.method === 'POST') return apiSyncConfig(req, res, session);
    if (pathname === '/api/sync/test' && req.method === 'POST') return apiSyncTest(req, res);
    if (pathname === '/api/sync/run' && req.method === 'POST') return apiSyncRun(req, res, session);
    if (pathname === '/api/sync/resend' && req.method === 'POST') return apiSyncResend(req, res, session);
    if (pathname === '/api/members' && req.method === 'GET') return apiMembers(req, res, url);
    if (pathname === '/api/members' && req.method === 'POST') return apiCreateMember(req, res, session);
    if (pathname === '/api/app/releases' && req.method === 'GET') return apiAppReleases(res);
    if (pathname === '/api/app/release/prepare' && req.method === 'POST') {
      try {
        return await apiAppReleasePrepare(req, res, session);
      } catch (err) {
        return fail(res, 400, err?.message || '发布参数有误');
      }
    }
    if (pathname === '/api/app/release/upload' && req.method === 'PUT') {
      try {
        return await apiAppReleaseUpload(req, res, url, session);
      } catch (err) {
        return fail(res, 400, err?.message || '上传失败');
      }
    }

    const match = pathname.match(/^\/api\/members\/(\d+)$/);
    if (match) {
      const id = Number(match[1]);
      if (req.method === 'PUT') return apiUpdateMember(req, res, session, id);
      if (req.method === 'DELETE') return apiDeleteMember(req, res, session, id);
    }

    return fail(res, 404, 'not found');
  } catch (err) {
    console.error('[error]', req.method, pathname, err);
    return fail(res, 500, err?.message || '服务器内部错误');
  }
});

server.listen(PORT, HOST, () => {
  const nets = Object.values(os.networkInterfaces())
    .flat()
    .filter((n) => n && n.family === 'IPv4' && !n.internal)
    .map((n) => n.address);
  console.log('');
  console.log('  三标捞多D · 后台管理');
  console.log(`  本机访问   http://127.0.0.1:${PORT}`);
  for (const ip of nets) console.log(`  局域网      http://${ip}:${PORT}`);
  console.log('  登录账号   首次启动为 admin / 123456，之后以 admins 表为准（当前已改名）');
  const s = sync.status();
  if (s.configured) {
    console.log(`  云同步     ${s.enabled ? '已启用' : '已暂停'} · ${s.url} · 待推 ${s.pending} 行`);
  } else {
    console.log('  云同步     未配置（到后台「云同步」页填入地址与令牌）');
  }
  console.log('');
  // 上次没推完的行，启动后补推一次。
  if (s.enabled && s.pending) sync.schedulePush();
});
