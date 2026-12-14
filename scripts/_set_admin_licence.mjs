// 一次性运维脚本：把 admin 账号改成「启用 + 一年有效期」，并立即下发到云端。
const BASE = 'http://127.0.0.1:8788';
const USERNAME = process.argv[2];
const PASSWORD = process.argv[3];
const START = process.argv[4] || '2026-12-14';
const END = process.argv[5] || '2027-12-14';
const ACTIVE = process.argv[6] !== '0';

const login = await fetch(`${BASE}/api/login`, {
  method: 'POST',
  headers: { 'Content-Type': 'application/json' },
  body: JSON.stringify({ username: USERNAME, password: PASSWORD }),
});
const cookie = (login.headers.getSetCookie?.() || []).map((c) => c.split(';')[0]).join('; ');
if (!login.ok) {
  console.error('登录失败', login.status, await login.text());
  process.exit(1);
}
const auth = { 'Content-Type': 'application/json', Cookie: cookie };

const list = await (await fetch(`${BASE}/api/members`, { headers: auth })).json();
const admin = list.members.find((m) => m.account === 'admin');
if (!admin) {
  console.error('没找到 admin 会员行');
  process.exit(1);
}
console.log('改动前', JSON.stringify({ active: admin.active, start: admin.licenseStart, end: admin.licenseEnd }));

const saved = await fetch(`${BASE}/api/members/${admin.id}`, {
  method: 'PUT',
  headers: auth,
  body: JSON.stringify({
    account: admin.account,
    name: admin.name,
    role: admin.role,
    store: admin.store,
    commission: admin.commission,
    license_start: START,
    license_end: END,
    active: ACTIVE,
    note: admin.note ?? '',
    limit_two: admin.limitTwo,
    limit_four: admin.limitFour,
  }),
});
const body = await saved.json();
if (!saved.ok) {
  console.error('保存失败', saved.status, JSON.stringify(body));
  process.exit(1);
}
console.log('改动后', JSON.stringify({
  active: body.member.active,
  start: body.member.licenseStart,
  end: body.member.licenseEnd,
}));
console.log('同步', JSON.stringify(body.sync));
