// 本地后台联调脚本：验证会员密码哈希（创建/编辑留空/改密/启动迁移）与接口不回传密码。
// 用临时副本目录跑，不碰 admin/data 生产数据。
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { DatabaseSync } from 'node:sqlite';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const TMP = path.join(ROOT, 'checks', 'admin-local-test');
const PORT = 8799;
const BASE = `http://127.0.0.1:${PORT}`;

let passed = 0;
let failed = 0;
function check(name, cond, extra = '') {
  if (cond) {
    passed += 1;
    console.log(`  ok  ${name}`);
  } else {
    failed += 1;
    console.log(`FAIL  ${name} ${extra}`);
  }
}

function prepare() {
  fs.rmSync(TMP, { recursive: true, force: true });
  fs.mkdirSync(TMP, { recursive: true });
  for (const f of ['server.mjs', 'sync.mjs', 'schema.sql']) {
    fs.copyFileSync(path.join(ROOT, 'admin', f), path.join(TMP, f));
  }
  fs.mkdirSync(path.join(TMP, 'public'), { recursive: true });
  for (const f of ['app.js', 'index.html', 'style.css']) {
    fs.copyFileSync(path.join(ROOT, 'admin', 'public', f), path.join(TMP, 'public', f));
  }
}

function startServer() {
  return new Promise((resolve, reject) => {
    const child = spawn(process.execPath, ['server.mjs', '--port', String(PORT)], {
      cwd: TMP,
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    let out = '';
    const timer = setTimeout(() => reject(new Error(`server start timeout:\n${out}`)), 15000);
    child.stdout.on('data', (d) => {
      out += d.toString();
      if (out.includes('本机访问')) {
        clearTimeout(timer);
        resolve(child);
      }
    });
    child.stderr.on('data', (d) => {
      out += d.toString();
    });
    child.on('exit', (code) => {
      clearTimeout(timer);
      reject(new Error(`server exited ${code}:\n${out}`));
    });
  });
}

function stopServer(child) {
  return new Promise((resolve) => {
    child.once('exit', () => resolve());
    child.kill();
  });
}

function verifyP2(plain, stored) {
  const m = /^p2\$(\d+)\$([0-9a-f]{32})\$([0-9a-f]{64})$/.exec(String(stored || ''));
  if (!m) return false;
  const digest = crypto.pbkdf2Sync(plain, Buffer.from(m[2], 'hex'), Number(m[1]), 32, 'sha256');
  return digest.toString('hex') === m[3];
}

async function main() {
  prepare();
  let child = await startServer();
  try {
    // 1. 登录后台
    let res = await fetch(`${BASE}/api/login`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ username: 'admin', password: '123456' }),
    });
    const login = await res.json();
    const cookie = (res.headers.get('set-cookie') || '').split(';')[0];
    check('后台管理员登录', res.status === 200 && login.ok === true && cookie.length > 8 && cookie.includes('='), JSON.stringify(login));

    const headers = { 'Content-Type': 'application/json', Cookie: cookie };

    // 2. 会员列表不回传密码，只给 has_password
    res = await fetch(`${BASE}/api/members`, { headers });
    const list = await res.json();
    check('会员列表返回 4 个种子会员', res.status === 200 && list.members?.length === 4, JSON.stringify(list).slice(0, 200));
    check('会员列表不回传 password 字段', (list.members || []).every((m) => !('password' in m)));
    check('会员列表带 has_password=true', (list.members || []).every((m) => m.has_password === true));

    // 3. 新建会员：密码落库即哈希
    res = await fetch(`${BASE}/api/members`, {
      method: 'POST',
      headers,
      body: JSON.stringify({
        account: 'testemp',
        name: '测试员工',
        role: 'employee',
        store: '中心店',
        password: 'abc123',
        commission: '0.12',
        license_start: '2026-01-01',
        license_end: '2027-01-01',
        active: 1,
        limit_two: 200,
        limit_four: 10,
      }),
    });
    const created = await res.json();
    check('新建会员成功', res.status === 200 && created.ok === true, JSON.stringify(created).slice(0, 200));
    check('新建返回不含密码', !JSON.stringify(created).includes('abc123') && !('password' in (created.member || {})));
    const id = created.member?.id;

    const dbFile = path.join(TMP, 'data', 'admin.db');
    let db = new DatabaseSync(dbFile);
    let row = db.prepare('SELECT password FROM members WHERE id = ?').get(id);
    check('新会员密码以 p2$ 哈希落库且可校验', verifyP2('abc123', row?.password), String(row?.password).slice(0, 20));
    const hashBefore = row?.password;

    // 4. 编辑会员、密码留空：哈希保持不变
    res = await fetch(`${BASE}/api/members/${id}`, {
      method: 'PUT',
      headers,
      body: JSON.stringify({ name: '测试员工改', password: '' }),
    });
    const updated = await res.json();
    check('编辑会员（密码留空）成功', res.status === 200 && updated.ok === true && updated.member?.name === '测试员工改', JSON.stringify(updated).slice(0, 200));
    row = db.prepare('SELECT password FROM members WHERE id = ?').get(id);
    check('密码留空时哈希保持不变', row?.password === hashBefore);

    // 5. 编辑会员、填新密码：哈希更新且可校验
    res = await fetch(`${BASE}/api/members/${id}`, {
      method: 'PUT',
      headers,
      body: JSON.stringify({ password: 'xyz789' }),
    });
    const updated2 = await res.json();
    check('编辑会员（填新密码）成功', res.status === 200 && updated2.ok === true, JSON.stringify(updated2).slice(0, 200));
    row = db.prepare('SELECT password FROM members WHERE id = ?').get(id);
    check('新密码以新哈希落库且可校验', row?.password !== hashBefore && verifyP2('xyz789', row?.password));

    // 6. 种子会员 admin 的密码也是哈希
    row = db.prepare("SELECT password FROM members WHERE account = 'admin'").get();
    check('种子会员密码已哈希', verifyP2('123456', row?.password));

    // 7. 旧库明文迁移：直接塞一条明文，重启后应升级为哈希
    db.close();
    db = new DatabaseSync(dbFile);
    const t = Date.now();
    db.prepare(
      `INSERT INTO members(account, name, role, store, password, commission, license_start, license_end, active, note, limit_two, limit_four, created_at, updated_at)
       VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)`,
    ).run('legacy2', '旧明文', 'employee', '中心店', 'plain99', '0.1', '2026-01-01', '2027-01-01', 1, '', 200, 10, t, t);
    db.close();

    await stopServer(child);
    child = await startServer();
    db = new DatabaseSync(dbFile);
    row = db.prepare("SELECT password FROM members WHERE account = 'legacy2'").get();
    check('启动时把旧明文密码迁移为哈希', verifyP2('plain99', row?.password), String(row?.password).slice(0, 20));
    const queued = db.prepare("SELECT COUNT(*) AS n FROM sync_outbox WHERE tbl = 'accounts' AND pk = 'legacy2'").get();
    check('迁移后的会员已入同步队列', Number(queued?.n || 0) >= 1, JSON.stringify(queued));
    db.close();
  } finally {
    if (child && child.exitCode === null) await stopServer(child);
  }

  console.log(`\n${passed} passed, ${failed} failed`);
  process.exit(failed === 0 ? 0 : 1);
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
