// 本地 Worker 联调脚本：验证密码哈希登录/改密、复合游标分页拉取。
// 用法：先 `wrangler dev --port 8787`，再 `node scripts/test_worker_local.mjs`。
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const BASE = process.env.WORKER_URL || 'http://127.0.0.1:8787';
const devVars = fs.readFileSync(path.join(ROOT, 'cloudflare', '.dev.vars'), 'utf8');
const TOKEN = /^SYNC_TOKEN=(.+)$/m.exec(devVars)?.[1]?.trim();
if (!TOKEN) throw new Error('cloudflare/.dev.vars 缺少 SYNC_TOKEN');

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

function hashPassword(password) {
  const salt = crypto.randomBytes(16);
  const digest = crypto.pbkdf2Sync(password, salt, 10000, 32, 'sha256');
  return `p2$10000$${salt.toString('hex')}$${digest.toString('hex')}`;
}

async function call(method, url, body, auth = true) {
  const headers = { 'Content-Type': 'application/json' };
  if (auth) headers.Authorization = `Bearer ${TOKEN}`;
  const res = await fetch(BASE + url, {
    method,
    headers,
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  let data = null;
  try {
    data = await res.json();
  } catch {
    /* ignore */
  }
  return { status: res.status, data };
}

const NOW = Date.now() + 10_000;
const RUN = String(NOW).slice(-7);
const LEGACY = `legacy_${RUN}`;
const HASHED = `hashed_${RUN}`;

async function pushAccounts() {
  const res = await call('POST', '/v1/push', {
    device_id: 'test-device',
    changes: {
      accounts: [
        { username: LEGACY, password: '123456', store: '总店', role: 'admin', position: 0, updated_at: NOW, deleted: 0, device_id: 'test-device' },
        { username: HASHED, password: hashPassword('secret88'), store: '总店', role: 'employee', position: 1, updated_at: NOW, deleted: 0, device_id: 'test-device' },
      ],
    },
  });
  check('push 两个账号', res.status === 200 && res.data?.ok === true, JSON.stringify(res.data));
}

async function testLoginAndPassword() {
  let res = await call('POST', '/v1/auth/login', { username: LEGACY, password: '123456' }, false);
  check('明文账号首次登录成功', res.status === 200 && res.data?.ok === true, JSON.stringify(res.data));
  check('登录响应不返回密码', !JSON.stringify(res.data ?? {}).includes('123456'));

  res = await call('POST', '/v1/auth/login', { username: HASHED, password: 'secret88' }, false);
  check('哈希账号登录成功', res.status === 200 && res.data?.ok === true, JSON.stringify(res.data));

  res = await call('POST', '/v1/auth/login', { username: HASHED.toUpperCase(), password: 'secret88' }, false);
  check(
    '账号大小写不敏感登录并返回规范账号',
    res.status === 200 && res.data?.ok === true && res.data?.account?.username === HASHED,
    JSON.stringify(res.data),
  );

  res = await call('POST', '/v1/auth/login', { username: HASHED, password: 'wrong' }, false);
  check('哈希账号错误密码被拒 401', res.status === 401 && res.data?.ok === false, JSON.stringify(res.data));

  // 明文账号登录后应就地升级成哈希：用同一个旧明文再登录仍可成功（兼容）
  res = await call('POST', '/v1/auth/login', { username: LEGACY, password: '123456' }, false);
  check('升级后旧明文仍可登录（兼容）', res.status === 200 && res.data?.ok === true, JSON.stringify(res.data));

  // 改密
  res = await call('POST', '/v1/auth/change-password', {
    username: LEGACY,
    old_password: '123456',
    new_password: 'newpass99',
  });
  check('改密成功并返回新哈希', res.status === 200 && res.data?.ok === true && /^p2\$10000\$[0-9a-f]{32}\$[0-9a-f]{64}$/.test(res.data?.password_hash ?? ''), JSON.stringify(res.data));

  res = await call('POST', '/v1/auth/login', { username: LEGACY, password: 'newpass99' }, false);
  check('新密码可登录', res.status === 200 && res.data?.ok === true, JSON.stringify(res.data));
  res = await call('POST', '/v1/auth/login', { username: LEGACY, password: '123456' }, false);
  check('旧密码改后失效', res.status === 401, JSON.stringify(res.data));

  res = await call('POST', '/v1/auth/change-password', {
    username: LEGACY,
    old_password: 'newpass99',
    new_password: 'newpass99',
  });
  check('新旧密码相同被拒 400', res.status === 400, JSON.stringify(res.data));

  res = await call('POST', '/v1/auth/change-password', {
    username: LEGACY.toUpperCase(),
    old_password: 'newpass99',
    new_password: 'newpass88',
  });
  check('改密账号大小写不敏感', res.status === 200 && res.data?.ok === true, JSON.stringify(res.data));
  res = await call('POST', '/v1/auth/login', { username: LEGACY, password: 'newpass88' }, false);
  check('改密后新密码可登录', res.status === 200 && res.data?.ok === true, JSON.stringify(res.data));
}

async function testPushNormalizesPassword() {
  const PLAIN = `plain_${RUN}`;
  // 模拟旧版 App（≤0.11.29）改密后把明文密码随 push 推上来
  let res = await call('POST', '/v1/push', {
    device_id: 'old-app',
    changes: {
      accounts: [
        { username: PLAIN, password: 'oldapp77', store: '总店', role: 'employee', position: 2, updated_at: NOW + 2000, deleted: 0, device_id: 'old-app' },
      ],
    },
  });
  check('旧版 App 推明文密码成功', res.status === 200 && res.data?.ok === true && res.data?.written === 1, JSON.stringify(res.data));

  res = await call('GET', `/v1/pull?since=${NOW + 1999}&limit=200`, undefined, true);
  const pulled = (res.data?.changes?.accounts ?? []).find((r) => r.username === PLAIN);
  check('push 后 D1 存的是哈希而非明文', typeof pulled?.password === 'string' && /^p2\$10000\$[0-9a-f]{32}\$[0-9a-f]{64}$/.test(pulled.password), JSON.stringify(pulled));

  res = await call('POST', '/v1/auth/login', { username: PLAIN, password: 'oldapp77' }, false);
  check('规范化后原密码仍可登录', res.status === 200 && res.data?.ok === true, JSON.stringify(res.data));
  res = await call('POST', '/v1/auth/login', { username: PLAIN, password: 'wrong' }, false);
  check('规范化后错误密码被拒 401', res.status === 401, JSON.stringify(res.data));

  // 已经带哈希的 push 不应被二次哈希
  const already = hashPassword('hashme88');
  res = await call('POST', '/v1/push', {
    device_id: 'new-app',
    changes: {
      accounts: [
        { username: PLAIN, password: already, store: '总店', role: 'employee', position: 2, updated_at: NOW + 3000, deleted: 0, device_id: 'new-app' },
      ],
    },
  });
  res = await call('GET', `/v1/pull?since=${NOW + 2999}&limit=200`, undefined, true);
  const pulled2 = (res.data?.changes?.accounts ?? []).find((r) => r.username === PLAIN);
  check('已哈希密码 push 保持原样', pulled2?.password === already, JSON.stringify(pulled2?.password));
  res = await call('POST', '/v1/auth/login', { username: PLAIN, password: 'hashme88' }, false);
  check('更新后的哈希密码可登录', res.status === 200 && res.data?.ok === true, JSON.stringify(res.data));

  // 墓碑行（已删除账号）密码为空也不应报错
  res = await call('POST', '/v1/push', {
    device_id: 'new-app',
    changes: {
      accounts: [
        { username: PLAIN, password: '', store: '总店', role: 'employee', position: 2, updated_at: NOW + 4000, deleted: 1, device_id: 'new-app' },
      ],
    },
  });
  check('删除账号的墓碑行可正常 push', res.status === 200 && res.data?.ok === true, JSON.stringify(res.data));
}

async function testCursorPagination() {
  // 同一毫秒写入 10 条订单：只靠 updated_at > since 会丢行，必须靠复合游标
  const rows = [];
  for (let i = 1; i <= 10; i += 1) {
    const id = `o-${String(i).padStart(2, '0')}`;
    rows.push({
      id,
      date: '2026-12-19',
      seller: '张三',
      customer: 'C',
      total: 10,
      commission: 1,
      redeemed: 0,
      voided: 0,
      qr_token: '',
      ticket_no: '',
      voided_at: '',
      redeemed_at: '',
      updated_at: NOW + 1000,
      deleted: 0,
      device_id: 'test-device',
    });
  }
  let res = await call('POST', '/v1/push', { device_id: 'test-device', changes: { orders: rows } });
  check('push 10 条同毫秒订单', res.status === 200 && res.data?.ok === true, JSON.stringify(res.data));

  const seen = [];
  let cursor = null;
  let since = NOW - 1;
  let pages = 0;
  for (;;) {
    const qs = new URLSearchParams({ since: String(since), limit: '3' });
    if (cursor) qs.set('cursor', JSON.stringify(cursor));
    res = await call('GET', `/v1/pull?${qs.toString()}`, undefined, true);
    if (res.status !== 200 || !res.data?.ok) {
      check('pull 返回 200', false, JSON.stringify(res.data));
      return;
    }
    pages += 1;
    for (const row of res.data.changes?.orders ?? []) seen.push(row.id);
    cursor = res.data.cursors ?? null;
    since = Number(res.data.next_since ?? since);
    if (!res.data.has_more || pages > 12) break;
  }
  const unique = new Set(seen);
  check('游标分页收集到全部 10 条订单', seen.length === 10 && unique.size === 10, `pages=${pages} seen=${seen.join(',')}`);
  check('游标分页按页返回（多页）', pages >= 4, `pages=${pages}`);
  check('游标分页无重复', unique.size === seen.length, `seen=${seen.join(',')}`);

  // 不带游标、带 limit 时，只返回前 3 条且 has_more=true
  res = await call('GET', `/v1/pull?since=${NOW + 999}&limit=3`, undefined, true);
  check('首次拉取 has_more=true 且带 cursors', res.data?.has_more === true && res.data?.cursors?.orders?.ts === NOW + 1000, JSON.stringify(res.data?.cursors));
  // 损坏的游标不应 500，而是退回 since 重来
  res = await call('GET', `/v1/pull?since=${NOW - 1}&limit=3&cursor=%7Bbad`, undefined, true);
  check('损坏游标被忽略并按 since 重来', res.status === 200 && res.data?.ok === true, JSON.stringify(res.data));
}

async function testLoginRateLimit() {
  const USER = `limit_${RUN}`;
  let res = await call('POST', '/v1/push', {
    device_id: 'test-device',
    changes: {
      accounts: [
        { username: USER, password: 'rightpass1', store: '总店', role: 'employee', position: 3, updated_at: NOW + 5000, deleted: 0, device_id: 'test-device' },
      ],
    },
  });
  check('创建限流测试账号', res.status === 200 && res.data?.ok === true, JSON.stringify(res.data));

  for (let i = 0; i < 9; i += 1) {
    res = await call('POST', '/v1/auth/login', { username: USER, password: 'bad' }, false);
  }
  check('连续 9 次错误返回 401', res.status === 401, `status=${res.status}`);

  res = await call('POST', '/v1/auth/login', { username: USER, password: 'rightpass1' }, false);
  check('9 次失败后正确密码仍可登录（未达阈值）', res.status === 200 && res.data?.ok === true, JSON.stringify(res.data));

  for (let i = 0; i < 9; i += 1) {
    await call('POST', '/v1/auth/login', { username: USER, password: 'bad' }, false);
  }
  res = await call('POST', '/v1/auth/login', { username: USER, password: 'rightpass1' }, false);
  check('成功登录后失败计数清零', res.status === 200 && res.data?.ok === true, JSON.stringify(res.data));

  for (let i = 0; i < 10; i += 1) {
    res = await call('POST', '/v1/auth/login', { username: USER, password: 'bad' }, false);
  }
  check('第 10 次失败本身仍返回 401', res.status === 401, `status=${res.status}`);
  res = await call('POST', '/v1/auth/login', { username: USER, password: 'rightpass1' }, false);
  check('连续 10 次失败后锁定返回 429', res.status === 429 && res.data?.ok === false && Number(res.data?.retry_after) > 0, JSON.stringify(res.data));
  check('锁定提示含剩余秒数', /秒后再试/.test(String(res.data?.error ?? '')), JSON.stringify(res.data));

  res = await call('POST', '/v1/auth/login', { username: HASHED, password: 'secret88' }, false);
  check('其他账号登录不受限流影响', res.status === 200 && res.data?.ok === true, JSON.stringify(res.data));
}

async function main() {
  const health = await call('GET', '/v1/health', undefined, false);
  check('Worker 健康检查', health.status === 200, JSON.stringify(health.data));
  await pushAccounts();
  await testLoginAndPassword();
  await testPushNormalizesPassword();
  await testCursorPagination();
  await testLoginRateLimit();
  console.log(`\n${passed} passed, ${failed} failed`);
  process.exit(failed === 0 ? 0 : 1);
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
