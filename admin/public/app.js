/* 三标捞多D · 后台管理前端 */

const $ = (sel, root = document) => root.querySelector(sel);
const $$ = (sel, root = document) => [...root.querySelectorAll(sel)];

const state = {
  admin: null,
  members: [],
  stats: null,
  view: 'all',
  q: '',
  editing: null,
  pendingDelete: null,
};

/* ───────────────────────────── 工具 ───────────────────────────── */

const todayIso = () => new Date().toLocaleDateString('sv-SE');

function addDays(iso, days) {
  const d = new Date(`${iso}T00:00:00`);
  d.setDate(d.getDate() + Number(days));
  return d.toLocaleDateString('sv-SE');
}

function daysLeft(endIso) {
  if (!endIso) return null;
  const end = new Date(`${endIso}T23:59:59`).getTime();
  if (Number.isNaN(end)) return null;
  return Math.ceil((end - Date.now()) / 86400000);
}

const fmtTime = (ms) => new Date(ms).toLocaleString('zh-CN', { hour12: false });

function shortDate(iso) {
  if (!iso) return '—';
  const [y, m, d] = iso.split('-');
  return `${y}/${m}/${d}`;
}

function toast(message, bad = false) {
  const el = $('#toast');
  el.textContent = message;
  el.classList.toggle('bad', bad);
  el.hidden = false;
  clearTimeout(toast._t);
  toast._t = setTimeout(() => (el.hidden = true), 2200);
}

async function api(path, options = {}) {
  const res = await fetch(path, {
    credentials: 'same-origin',
    headers: { 'Content-Type': 'application/json' },
    ...options,
  });
  let data = {};
  try {
    data = await res.json();
  } catch {
    /* 空响应 */
  }
  if (res.status === 401 && path !== '/api/login') {
    showLogin('登录已过期，请重新登录');
    throw new Error(data.error || '请先登录');
  }
  if (!res.ok || data.ok === false) throw new Error(data.error || `请求失败（${res.status}）`);
  return data;
}

/* ───────────────────────────── 登录 ───────────────────────────── */

function showLogin(message = '') {
  $('#app-view').hidden = true;
  $('#login-view').hidden = false;
  $('#login-error').hidden = !message;
  $('#login-error').textContent = message;
  $('#login-pass').value = '';
  setTimeout(() => $('#login-pass').focus(), 50);
}

function showApp(admin) {
  state.admin = admin;
  $('#login-view').hidden = true;
  $('#app-view').hidden = false;
  const label = admin.display_name || admin.username;
  $('#me-name').textContent = label;
  $('#me-avatar').textContent = label.slice(0, 1).toUpperCase();
  switchView('all');
  loadMembers();
  refreshSyncBadge();
}

$('#login-form').addEventListener('submit', async (event) => {
  event.preventDefault();
  const btn = $('#login-submit');
  btn.disabled = true;
  btn.textContent = '登录中…';
  try {
    const data = await api('/api/login', {
      method: 'POST',
      body: JSON.stringify({
        username: $('#login-user').value.trim(),
        password: $('#login-pass').value,
      }),
    });
    $('#login-error').hidden = true;
    showApp(data.admin);
    toast(`欢迎回来，${data.admin.display_name || data.admin.username}`);
  } catch (err) {
    $('#login-error').hidden = false;
    $('#login-error').textContent = err.message;
  } finally {
    btn.disabled = false;
    btn.textContent = '登录';
  }
});

$('#logout-btn').addEventListener('click', async () => {
  await api('/api/logout', { method: 'POST' }).catch(() => {});
  state.members = [];
  state.stats = null;
  showLogin();
});

/* ───────────────────────────── 视图切换 ───────────────────────────── */

const VIEW_META = {
  all: { title: '全部会员', sub: '管理员与员工账号、有效期与状态', role: '' },
  admin: { title: '管理员', sub: '拥有用户管理、月度总结等全部权限', role: 'admin' },
  employee: { title: '员工', sub: '只能使用落单、兑奖等销售流程', role: 'employee' },
  settings: { title: '账号设置', sub: '修改后台登录密码' },
  sync: { title: '云同步', sub: '把会员改动推到 Cloudflare D1，也把云端的改动拉下来' },
  audit: { title: '操作记录', sub: '最近的登录与会员变更' },
};

function switchView(view) {
  state.view = view;
  const meta = VIEW_META[view] || VIEW_META.all;
  $('#page-title').textContent = meta.title;
  $('#page-sub').textContent = meta.sub;

  $$('.nav-item').forEach((el) => el.classList.toggle('active', el.dataset.view === view));

  const isMembers = ['all', 'admin', 'employee'].includes(view);
  $('#view-members').hidden = !isMembers;
  $('#view-settings').hidden = view !== 'settings';
  $('#view-sync').hidden = view !== 'sync';
  $('#view-audit').hidden = view !== 'audit';
  $('#new-member-btn').hidden = !isMembers;

  if (isMembers) {
    $$('#role-seg button').forEach((b) => b.classList.toggle('on', (b.dataset.role || '') === (meta.role || '')));
    if (state.admin) loadMembers();
  }
  if (view === 'sync') loadSync();
  if (view === 'audit') loadAudit();
  closeRail();
}

$$('.nav-item').forEach((el) => el.addEventListener('click', () => switchView(el.dataset.view)));

$$('#role-seg button').forEach((btn) =>
  btn.addEventListener('click', () => {
    const role = btn.dataset.role || '';
    switchView(role === 'admin' ? 'admin' : role === 'employee' ? 'employee' : 'all');
  }),
);

/* ───────────────────────────── 会员列表 ───────────────────────────── */

let searchTimer = null;
$('#search-input').addEventListener('input', (event) => {
  state.q = event.target.value.trim();
  clearTimeout(searchTimer);
  searchTimer = setTimeout(loadMembers, 220);
});

async function loadMembers() {
  const role = VIEW_META[state.view]?.role || '';
  const params = new URLSearchParams();
  if (state.q) params.set('q', state.q);
  if (role) params.set('role', role);
  try {
    const data = await api(`/api/members?${params}`);
    state.members = data.members;
    state.stats = data.stats;
    renderMembers();
    renderStats();
  } catch (err) {
    toast(err.message, true);
  }
}

function renderStats() {
  const s = state.stats;
  if (!s) return;
  $('#stat-total').textContent = s.total;
  $('#stat-total-sub').textContent = `${s.admins} 管理员 · ${s.employees} 员工`;
  $('#stat-admins').textContent = s.admins;
  $('#stat-active').textContent = s.active;
  $('#stat-active-sub').textContent = s.total ? `占比 ${Math.round((s.active / s.total) * 100)}%` : '—';
  $('#stat-expiring').textContent = s.expiring;
  $('#stat-expiring-sub').textContent = s.expired ? `另有 ${s.expired} 个已过期` : '含已过期 0 个';

  $('#count-all').textContent = s.total;
  $('#count-admin').textContent = s.admins;
  $('#count-employee').textContent = s.employees;
}

function renderMembers() {
  const body = $('#member-body');
  body.innerHTML = '';
  $('#member-empty').hidden = state.members.length > 0;

  for (const m of state.members) {
    const left = daysLeft(m.license_end);
    const expired = left !== null && left < 0;
    const dim = !m.active;

    let badge = '<span class="badge">有效期未设置</span>';
    if (left !== null) {
      badge = `<span class="badge">剩 ${left} 天</span>`;
      if (expired) badge = `<span class="badge danger">已过期 ${-left} 天</span>`;
      else if (left === 0) badge = '<span class="badge warn">今天到期</span>';
      else if (left <= 30) badge = `<span class="badge warn">剩 ${left} 天</span>`;
    }

    const range = m.license_start
      ? `${shortDate(m.license_start)} → ${shortDate(m.license_end)}`
      : '未设置有效期';
    const endOnly = m.license_end ? `至 ${shortDate(m.license_end)}` : '未设置';

    const tr = document.createElement('tr');
    if (dim) tr.classList.add('dim');
    tr.innerHTML = `
      <td>
        <div class="person">
          <div class="avatar ${m.role === 'admin' ? 'admin' : ''}">${escapeHtml(m.name.slice(0, 1).toUpperCase())}</div>
          <div class="person-name">
            <b>${escapeHtml(m.name)}</b>
            <small>${escapeHtml(m.account)}</small>
          </div>
        </div>
      </td>
      <td data-label="类型">
        <span class="tag ${m.role}">${m.role === 'admin' ? '管理员' : '员工'}</span>
      </td>
      <td data-label="门店">${escapeHtml(m.store || '—')}</td>
      <td data-label="佣金">${m.commission ? escapeHtml(m.commission) : '—'}</td>
      <td data-label="有效期">
        <div class="lic">
          <b class="lic-range">${range}</b>
          <b class="lic-end">${endOnly}</b>
          ${badge}
        </div>
      </td>
      <td data-label="状态">
        <span class="status ${m.active ? 'on' : 'off'}"><i class="dot"></i>${m.active ? '启用' : '停用'}</span>
      </td>
      <td class="right">
        <div class="row-actions">
          <button class="icon-btn" data-edit="${m.id}" title="编辑">
            <svg viewBox="0 0 24 24"><path d="M4 20h4L19 9l-4-4L4 16v4z"/><path d="M14 6l4 4"/></svg>
          </button>
          <button class="icon-btn danger" data-del="${m.id}" title="删除">
            <svg viewBox="0 0 24 24"><path d="M4 7h16M9 7V5h6v2"/><path d="M6 7l1 13h10l1-13"/></svg>
          </button>
        </div>
      </td>`;
    body.appendChild(tr);
  }

  $$('[data-edit]', body).forEach((btn) =>
    btn.addEventListener('click', () => openMemberModal(state.members.find((m) => m.id === Number(btn.dataset.edit)))),
  );
  $$('[data-del]', body).forEach((btn) =>
    btn.addEventListener('click', () => askDelete(state.members.find((m) => m.id === Number(btn.dataset.del)))),
  );
}

function escapeHtml(text) {
  return String(text ?? '').replace(/[&<>"']/g, (ch) => ({
    '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;',
  }[ch]));
}

/* ───────────────────────────── 新增 / 编辑 ───────────────────────────── */

const memberModal = $('#member-modal');
const form = $('#member-form');

function openMemberModal(member = null) {
  state.editing = member;
  $('#member-modal-title').textContent = member ? '编辑会员' : '新增会员';
  $('#member-save').textContent = member ? '保存修改' : '创建账号';
  $('#member-error').hidden = true;
  $('#password-hint').textContent = member ? '已填入当前密码，可修改；留空则保持不变' : '至少 4 位，创建后告诉对方';

  const role = member?.role || 'employee';
  $$('#role-pick button').forEach((b) => b.classList.toggle('on', b.dataset.role === role));
  $('#role-hint').textContent = role === 'admin'
    ? '管理员可进「用户管理」「月度总结」「中奖号码录入」。'
    : '员工只能使用落单、兑奖等销售流程。';

  $('#f-name').value = member?.name || '';
  $('#f-account').value = member?.account || '';
  $('#f-password').value = member?.password || '';
  $('#f-store').value = member?.store || '中心店';
  $('#f-commission').value = member?.commission || '0.12';
  $('#f-limit-two').value = member?.limit_two ?? 200;
  $('#f-limit-four').value = member?.limit_four ?? 10;
  $('#limit-row').hidden = role === 'admin';
  $('#f-start').value = member?.license_start || todayIso();
  $('#f-end').value = member?.license_end || addDays(todayIso(), 365);
  $('#f-note').value = member?.note || '';
  $('#f-active').checked = member ? !!member.active : true;

  updateDaysPreview();
  memberModal.hidden = false;
  setTimeout(() => $('#f-name').focus(), 60);
}

function closeModal(el) {
  el.hidden = true;
}

$$('[data-close]').forEach((btn) => btn.addEventListener('click', () => {
  closeModal(btn.closest('.modal-mask'));
}));
$$('.modal-mask').forEach((mask) => mask.addEventListener('click', (event) => {
  if (event.target === mask) mask.hidden = true;
}));

$('#new-member-btn').addEventListener('click', () => openMemberModal(null));
$('#empty-new').addEventListener('click', () => openMemberModal(null));

$$('#role-pick button').forEach((btn) => btn.addEventListener('click', () => {
  $$('#role-pick button').forEach((b) => b.classList.toggle('on', b === btn));
  const isAdmin = btn.dataset.role === 'admin';
  $('#role-hint').textContent = isAdmin
    ? '管理员可进「用户管理」「月度总结」「中奖号码录入」。'
    : '员工只能使用落单、兑奖等销售流程。';
  // 管理员在 App 里没有 user_limits，额度只对员工有意义
  $('#limit-row').hidden = isAdmin;
}));

$$('.quick-row .chip').forEach((chip) => chip.addEventListener('click', () => {
  const start = $('#f-start').value || todayIso();
  $('#f-end').value = addDays(start, Number(chip.dataset.days));
  updateDaysPreview();
}));

['#f-start', '#f-end'].forEach((sel) => $(sel).addEventListener('change', updateDaysPreview));

function updateDaysPreview() {
  const start = $('#f-start').value;
  const end = $('#f-end').value;
  const note = $('#days-preview');
  if (!end) return (note.textContent = '剩余 — 天');
  const left = daysLeft(end);
  note.textContent = left < 0 ? '已过期' : `剩余 ${left} 天`;
  note.style.color = left < 0 ? 'var(--danger)' : left <= 30 ? 'var(--warn)' : 'var(--muted)';
  if (start && end && end < start) note.textContent = '到期早于起始';
}

/** 等待本次保存触发的自动推送完成（最多约 6 秒），返回同步结果给提示用。 */
async function waitCloudSync(timeoutMs = 6000) {
  if (!syncState || !syncState.configured || !syncState.enabled) return { state: 'off' };
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      const data = await api('/api/sync');
      syncState = data.sync;
      updateSyncBadge();
      if (data.sync.pending === 0) {
        return data.sync.last_error
          ? { state: 'error', error: data.sync.last_error }
          : { state: 'ok' };
      }
    } catch {
      /* 网络抖动，继续等 */
    }
    await new Promise((resolve) => setTimeout(resolve, 400));
  }
  return { state: 'pending', error: syncState?.last_error || '' };
}

function syncSuffix(res) {
  if (res.state === 'ok') return ' · 已同步到云端';
  if (res.state === 'pending') return ' · 云端同步中，稍后自动重试';
  if (res.state === 'error') return ` · 云端同步失败：${res.error}`;
  return '';
}

form.addEventListener('submit', async (event) => {
  event.preventDefault();
  const role = $('#role-pick button.on')?.dataset.role || 'employee';
  const payload = {
    account: $('#f-account').value.trim(),
    name: $('#f-name').value.trim(),
    role,
    password: $('#f-password').value,
    store: $('#f-store').value.trim(),
    commission: $('#f-commission').value.trim(),
    license_start: $('#f-start').value,
    license_end: $('#f-end').value,
    note: $('#f-note').value.trim(),
    active: $('#f-active').checked ? 1 : 0,
    limit_two: Number($('#f-limit-two').value || 0),
    limit_four: Number($('#f-limit-four').value || 0),
  };

  const btn = $('#member-save');
  btn.disabled = true;
  try {
    let action = '已保存修改';
    if (state.editing) {
      await api(`/api/members/${state.editing.id}`, { method: 'PUT', body: JSON.stringify(payload) });
    } else {
      await api('/api/members', { method: 'POST', body: JSON.stringify(payload) });
      action = `已创建${role === 'admin' ? '管理员' : '员工'}账号 ${payload.account}`;
    }
    memberModal.hidden = true;
    await loadMembers();
    refreshSyncBadge();
    const synced = await waitCloudSync();
    toast(action + syncSuffix(synced), synced.state === 'error');
  } catch (err) {
    const box = $('#member-error');
    box.hidden = false;
    box.textContent = err.message;
  } finally {
    btn.disabled = false;
  }
});

/* ───────────────────────────── 删除 ───────────────────────────── */

function askDelete(member) {
  if (!member) return;
  state.pendingDelete = member;
  $('#confirm-title').textContent = `删除会员「${member.name}」`;
  $('#confirm-text').textContent =
    `账号 ${member.account} 将无法登录 App，记录会软删除保留。${member.role === 'admin' ? '这是管理员账号，删除前请确认还有别的管理员。' : ''}`;
  $('#confirm-modal').hidden = false;
}

$('#confirm-ok').addEventListener('click', async () => {
  const member = state.pendingDelete;
  if (!member) return;
  try {
    await api(`/api/members/${member.id}`, { method: 'DELETE' });
    $('#confirm-modal').hidden = true;
    state.pendingDelete = null;
    await loadMembers();
    refreshSyncBadge();
    const synced = await waitCloudSync();
    toast(`已删除 ${member.name}` + syncSuffix(synced), synced.state === 'error');
  } catch (err) {
    toast(err.message, true);
  }
});

/* ───────────────────────────── 账号设置 ───────────────────────────── */

$('#password-form').addEventListener('submit', async (event) => {
  event.preventDefault();
  const oldPw = $('#pw-old').value;
  const next = $('#pw-new').value;
  const again = $('#pw-new2').value;
  const box = $('#pw-error');
  box.hidden = true;

  if (next !== again) {
    box.hidden = false;
    box.textContent = '两次输入的新密码不一致';
    return;
  }
  try {
    await api('/api/password', {
      method: 'POST',
      body: JSON.stringify({ old_password: oldPw, new_password: next }),
    });
    event.target.reset();
    toast('后台密码已更新');
  } catch (err) {
    box.hidden = false;
    box.textContent = err.message;
  }
});

/* ───────────────────────────── 云同步 ───────────────────────────── */

let syncState = null;

async function loadSync() {
  try {
    const data = await api('/api/sync');
    syncState = data.sync;
    renderSync();
  } catch (err) {
    toast(err.message, true);
  }
}

/** 会员增删改之后只刷新侧栏角标，避免整页重绘。 */
async function refreshSyncBadge() {
  try {
    const data = await api('/api/sync');
    syncState = data.sync;
    updateSyncBadge();
  } catch {
    /* 没登录或网络抖动，忽略 */
  }
}

function updateSyncBadge() {
  const badge = $('#sync-badge');
  const pending = syncState?.pending || 0;
  badge.hidden = !pending;
  badge.textContent = pending;
}

function renderSync() {
  const s = syncState;
  if (!s) return;

  $('#s-url').value = s.url || '';
  $('#s-token').value = s.token_masked || '';
  $('#s-proxy').value = s.proxy || '';
  $('#s-enabled').checked = Boolean(s.enabled);
  $('#sync-via').textContent = s.via === 'curl' ? '经 curl 出网' : '经 fetch 出网';

  const pill = $('#sync-pill');
  pill.className = 'pill';
  if (!s.configured) {
    pill.textContent = '未配置';
    pill.classList.add('warn');
  } else if (s.last_error) {
    pill.textContent = '有错误';
    pill.classList.add('danger');
  } else if (s.enabled) {
    pill.textContent = '已连接';
    pill.classList.add('ok');
  } else {
    pill.textContent = '已暂停';
    pill.classList.add('warn');
  }

  const facts = [
    ['Worker 地址', s.url || '—'],
    ['自动推送', s.enabled ? '开启' : '关闭'],
    ['待推队列', `${s.pending} 行`],
    ['最近推送', s.last_push_at ? `${fmtTime(s.last_push_at)} · 累计 ${s.push_total} 行` : '还没推过'],
    ['最近拉取', s.last_pull_at ? `${fmtTime(s.last_pull_at)} · 累计 ${s.pull_total} 个会员` : '还没拉过'],
    ['拉取游标', s.initialized ? `截至 ${fmtTime(s.pull_cursor)}` : '未初始化（首次会全量导入）'],
    ['上次错误', s.last_error || '无'],
  ];
  $('#sync-facts').innerHTML = facts
    .map(([key, value]) => `<li><span>${key}</span><span>${escapeHtml(value)}</span></li>`)
    .join('');

  updateSyncBadge();
}

$('#sync-form').addEventListener('submit', async (event) => {
  event.preventDefault();
  const box = $('#sync-error');
  box.hidden = true;
  const payload = {
    url: $('#s-url').value.trim(),
    proxy: $('#s-proxy').value.trim(),
    enabled: $('#s-enabled').checked,
  };
  const token = $('#s-token').value.trim();
  // 打码值原样回传时不动令牌，只有真改了才写入
  if (token && !token.includes('…') && !token.includes('*')) payload.token = token;

  try {
    const data = await api('/api/sync/config', { method: 'POST', body: JSON.stringify(payload) });
    syncState = data.sync;
    renderSync();
    toast('云同步配置已保存');
  } catch (err) {
    box.hidden = false;
    box.textContent = err.message;
  }
});

$('#sync-test').addEventListener('click', async (event) => {
  const btn = event.currentTarget;
  btn.disabled = true;
  btn.textContent = '测试中…';
  try {
    const data = await api('/api/sync/test', { method: 'POST' });
    toast(`连接正常 · ${data.result.latency_ms} ms`);
  } catch (err) {
    toast(err.message, true);
  } finally {
    btn.disabled = false;
    btn.textContent = '测试连接';
  }
});

$('#sync-run').addEventListener('click', async (event) => {
  const btn = event.currentTarget;
  const box = $('#sync-error');
  box.hidden = true;
  btn.disabled = true;
  btn.textContent = '同步中…';
  try {
    const data = await api('/api/sync/run', { method: 'POST', body: JSON.stringify({ direction: 'both' }) });
    syncState = data.sync;
    renderSync();
    const pulled = data.result.pull?.applied ?? 0;
    const pushed = data.result.push?.written ?? 0;
    toast(`同步完成：拉取 ${pulled} 个会员、推送 ${pushed} 行`);
    await loadMembers();
  } catch (err) {
    box.hidden = false;
    box.textContent = err.message;
    toast(err.message, true);
  } finally {
    btn.disabled = false;
    btn.textContent = '立即同步';
  }
});

$('#sync-resend').addEventListener('click', async (event) => {
  const btn = event.currentTarget;
  const box = $('#sync-error');
  box.hidden = true;
  btn.disabled = true;
  btn.textContent = '下发中…';
  try {
    const data = await api('/api/sync/resend', { method: 'POST', body: '{}' });
    syncState = data.sync;
    renderSync();
    toast(`已重新下发 ${data.queued.members} 个会员（${data.pushed.written ?? 0} 行）`);
  } catch (err) {
    box.hidden = false;
    box.textContent = err.message;
    toast(err.message, true);
  } finally {
    btn.disabled = false;
    btn.textContent = '重新下发';
  }
});

/* ───────────────────────────── 操作记录 ───────────────────────────── */
const ACTION_LABEL = {
  login: '登录后台',
  logout: '退出登录',
  create_member: '新增会员',
  update_member: '修改会员',
  delete_member: '删除会员',
  change_password: '修改后台密码',
  sync_config: '修改云同步配置',
  sync_run: '手动同步',
  sync_resend: '重新下发账号',
};

async function loadAudit() {
  try {
    const data = await api('/api/audit?limit=40');
    const list = $('#audit-list');
    list.innerHTML = '';
    if (!data.entries.length) {
      list.innerHTML = '<li><small>还没有操作记录</small></li>';
      return;
    }
    for (const entry of data.entries) {
      const li = document.createElement('li');
      const time = new Date(entry.at).toLocaleString('zh-CN', { hour12: false });
      li.innerHTML = `
        <time>${time}</time>
        <div><b>${escapeHtml(entry.actor)}</b> ${ACTION_LABEL[entry.action] || escapeHtml(entry.action)}
          ${entry.target && entry.target !== '-' ? `<b>${escapeHtml(entry.target)}</b>` : ''}
          ${entry.detail ? `<br><small>${escapeHtml(entry.detail)}</small>` : ''}
        </div>`;
      list.appendChild(li);
    }
  } catch (err) {
    toast(err.message, true);
  }
}

/* ───────────────────────────── 窄屏抽屉 ───────────────────────────── */

const app = $('#app-view');
$('#menu-btn').addEventListener('click', () => app.classList.add('rail-open'));
$('#rail-scrim').addEventListener('click', closeRail);
function closeRail() {
  app.classList.remove('rail-open');
}

/* ───────────────────────────── 启动 ───────────────────────────── */

(async function boot() {
  try {
    const data = await api('/api/session');
    if (data.logged_in) showApp(data.admin);
    else showLogin();
  } catch {
    showLogin('无法连接后台服务');
  }
})();
