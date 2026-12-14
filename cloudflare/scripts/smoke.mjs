/**
 * 云同步后端冒烟测试（换域名/换网络后先跑这个）
 *
 * 用法：
 *   BASE=http://127.0.0.1:8787 TOKEN=<sync_token> node scripts/smoke.mjs
 *   BASE=https://你的域名 TOKEN=<sync_token> node scripts/smoke.mjs
 *
 * 会写入一条 __smoke__ 订单并推 deleted=1 清理，不会留下业务数据。
 */

const BASE = (process.env.BASE || 'http://127.0.0.1:8787').replace(/\/+$/, '');
const TOKEN = process.env.TOKEN || '';
const DEVICE = 'smoke-device';

let failures = 0;
const ok = (name, cond, detail = '') => {
  console.log(`${cond ? 'PASS' : 'FAIL'}  ${name}${detail ? '  ' + detail : ''}`);
  if (!cond) failures += 1;
};

const call = async (path, init = {}) => {
  const res = await fetch(`${BASE}${path}`, {
    ...init,
    headers: { ...(init.headers || {}), ...(TOKEN ? { Authorization: `Bearer ${TOKEN}` } : {}) },
  });
  const text = await res.text();
  let body = null;
  try {
    body = JSON.parse(text);
  } catch {
    body = text;
  }
  return { status: res.status, body };
};

const auth = { 'Content-Type': 'application/json' };

const run = async () => {
  console.log(`base = ${BASE}\n`);

  const health = await call('/v1/health');
  ok('health 可达', health.status === 200 && health.body?.ok === true, `status=${health.status}`);

  const noAuth = await fetch(`${BASE}/v1/pull?since=0`);
  ok('无 token 被拒', noAuth.status === 401, `status=${noAuth.status}`);

  if (!TOKEN) {
    console.log('\n未提供 TOKEN，跳过写读测试');
    process.exit(failures ? 1 : 0);
  }

  const now = Date.now();
  const orderId = `__smoke__-${now}`;
  const push = await call('/v1/push', {
    method: 'POST',
    headers: auth,
    body: JSON.stringify({
      device_id: DEVICE,
      device_name: 'smoke',
      platform: 'node',
      changes: {
        orders: [
          {
            id: orderId,
            date: '2026-01-01 00:00',
            seller: 'smoke',
            customer: 'smoke',
            total: 1,
            commission: 0,
            redeemed: 0,
            updated_at: now,
          },
        ],
        tickets: [
          { order_id: orderId, kind: 'two', number: '00', quantity: 1, updated_at: now },
        ],
      },
    }),
  });
  ok('push 成功', push.status === 200 && push.body?.written >= 2, `written=${push.body?.written}`);

  const pulled = await call(`/v1/pull?since=${now - 1}`);
  const found = pulled.body?.changes?.orders?.find((o) => o.id === orderId);
  ok('pull 能读回刚写的订单', Boolean(found), found ? `total=${found.total}` : '未找到');
  ok('next_since 前移', (pulled.body?.next_since || 0) >= now, `next_since=${pulled.body?.next_since}`);

  const stale = await call('/v1/push', {
    method: 'POST',
    headers: auth,
    body: JSON.stringify({
      device_id: DEVICE,
      changes: {
        orders: [
          {
            id: orderId,
            date: '2026-01-01 00:00',
            seller: 'smoke',
            customer: 'smoke',
            total: 999,
            commission: 0,
            redeemed: 0,
            updated_at: now - 1000,
          },
        ],
      },
    }),
  });
  const after = await call(`/v1/pull?since=${now - 1}`);
  const kept = after.body?.changes?.orders?.find((o) => o.id === orderId);
  ok('旧 updated_at 不覆盖新值', kept?.total === 1, `total=${kept?.total} (push=${stale.status})`);

  await call('/v1/push', {
    method: 'POST',
    headers: auth,
    body: JSON.stringify({
      device_id: DEVICE,
      changes: {
        orders: [
          { id: orderId, date: '2026-01-01 00:00', seller: 'smoke', customer: 'smoke',
            total: 1, commission: 0, redeemed: 0, updated_at: now + 1000, deleted: 1 },
        ],
        tickets: [{ order_id: orderId, kind: 'two', number: '00', quantity: 1,
                    updated_at: now + 1000, deleted: 1 }],
      },
    }),
  });
  const cleared = await call(`/v1/pull?since=${now}`);
  const ghost = cleared.body?.changes?.orders?.find((o) => o.id === orderId);
  ok('软删除生效并进增量', ghost?.deleted === 1, `deleted=${ghost?.deleted}`);

  console.log(`\n${failures === 0 ? '全部通过' : failures + ' 项失败'}`);
  process.exit(failures ? 1 : 0);
};

run().catch((err) => {
  console.error('执行失败:', err.message);
  process.exit(2);
});
