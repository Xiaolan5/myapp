// 一键回归：Rust 单测 + 后台联调 + Worker 本地联调。
// 用法：node scripts/regression.mjs [--skip-worker]
import path from 'node:path';
import { spawn, spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const skipWorker = process.argv.includes('--skip-worker');
let failed = 0;

function run(label, cmd, args, opts = {}) {
  console.log(`\n=== ${label} ===`);
  const r = spawnSync(cmd, args, { stdio: 'inherit', cwd: ROOT, shell: process.platform === 'win32', ...opts });
  if (r.status !== 0) {
    failed += 1;
    console.log(`[FAIL] ${label} (exit ${r.status})`);
  } else {
    console.log(`[OK] ${label}`);
  }
  return r.status === 0;
}

function waitForServer(url, timeoutMs = 30000) {
  const started = Date.now();
  return new Promise((resolve, reject) => {
    const tick = async () => {
      try {
        const res = await fetch(url);
        if (res.ok) return resolve();
      } catch {
        /* not ready */
      }
      if (Date.now() - started > timeoutMs) return reject(new Error(`timeout waiting for ${url}`));
      setTimeout(tick, 400);
    };
    tick();
  });
}

async function workerTest() {
  console.log('\n=== Worker 本地联调（wrangler dev :8787）===');
  const child = spawn(process.platform === 'win32' ? 'wrangler.cmd' : 'wrangler', ['dev', '--port', '8787', '--ip', '127.0.0.1'], {
    cwd: path.join(ROOT, 'cloudflare'),
    shell: process.platform === 'win32',
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  let log = '';
  child.stdout.on('data', (d) => { log += d.toString(); });
  child.stderr.on('data', (d) => { log += d.toString(); });
  try {
    await waitForServer('http://127.0.0.1:8787/v1/health');
    const r = spawnSync(process.execPath, ['scripts/test_worker_local.mjs'], { stdio: 'inherit', cwd: ROOT });
    if (r.status !== 0) {
      failed += 1;
      console.log(`[FAIL] Worker 本地联调 (exit ${r.status})`);
    } else {
      console.log('[OK] Worker 本地联调');
    }
  } catch (err) {
    failed += 1;
    console.log(`[FAIL] Worker 本地联调: ${err.message}\n${log.slice(-800)}`);
  } finally {
    if (process.platform === 'win32') {
      spawnSync('taskkill', ['/pid', String(child.pid), '/T', '/F'], { stdio: 'ignore' });
    } else {
      child.kill();
    }
  }
}

run('Rust 全量单测', 'cargo', ['test', '--release'], { cwd: path.join(ROOT, 'app') });
run('后台本地联调（会员密码哈希）', process.execPath, ['scripts/test_admin_local.mjs']);
if (!skipWorker) await workerTest();

console.log(failed === 0 ? '\n全部回归通过' : `\n回归失败 ${failed} 项`);
process.exit(failed === 0 ? 0 : 1);
