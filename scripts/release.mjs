// 一键发布：改版本号 -> 全量单测 -> 打包 APK -> 上传服务器 -> 写 version.json 与
// app_releases -> 更新 README / 工作日志 -> git 提交推送。
//
// 用法：
//   node scripts/release.mjs --bump patch --notes "更新说明"
//   node scripts/release.mjs --bump minor --notes-file notes.txt --skip-tests
//   node scripts/release.mjs --version 0.12.0 --code 100 --notes "..." --no-deploy
//   node scripts/release.mjs --dry-run --bump patch --notes "..."
//
// 服务器凭据：优先读环境变量 SANBIAO_SSH_PASSWORD；没有则调用本机
// `rainyun-cli rcs instance password --id 436555 --json` 取 root 密码，
// 通过临时 SSH_ASKPASS 脚本传给 ssh/scp，用后即删，不写入仓库。
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const SSH_HOST = process.env.SANBIAO_SSH_HOST || 'root@38.244.14.194';
const SSH_INSTANCE_ID = process.env.SANBIAO_INSTANCE_ID || '436555';
const DOWNLOAD_DIR = '/opt/sanbiao-lite/admin/public/download';
const ADMIN_DB = '/opt/sanbiao-lite/admin/data/admin.db';
const PUBLIC_BASE = 'https://admin.sanbiaolaoduo.com/download';

const args = process.argv.slice(2);
function flag(name) {
  return args.includes(name);
}
function opt(name, fallback = '') {
  const i = args.indexOf(name);
  return i >= 0 && args[i + 1] !== undefined ? args[i + 1] : fallback;
}

if (flag('--help') || flag('-h')) {
  console.log(`用法: node scripts/release.mjs [选项]
  --version <x.y.z>     指定新版本号（默认按 --bump 自增）
  --bump patch|minor|major  默认 patch
  --code <N>            指定 versionCode（默认当前 +1）
  --notes <text>        更新说明（换行用 \\n）
  --notes-file <path>   从文件读取更新说明
  --min-version <N>     最低可用 versionCode（低于它的客户端必须强制更新，默认 0）
  --skip-tests          跳过 cargo test --release
  --skip-build          跳过 APK 打包（复用 releases/ 下已有 APK）
  --no-deploy           只改版本号 + 打包 + 更新 README/日志，不上传服务器
  --no-git              不自动 git commit/push
  --dry-run             只打印计划，不改任何文件`);
  process.exit(0);
}

const dryRun = flag('--dry-run');
const skipTests = flag('--skip-tests');
const skipBuild = flag('--skip-build');
const noDeploy = flag('--no-deploy');
const noGit = flag('--no-git');

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), 'utf8');
}
function write(rel, content) {
  fs.writeFileSync(path.join(ROOT, rel), content, 'utf8');
}
function fail(msg) {
  console.error(`\n[release] 失败：${msg}`);
  process.exit(1);
}
function step(msg) {
  console.log(`\n== ${msg} ==`);
}
function run(cmd, cmdArgs, opts = {}) {
  const r = spawnSync(cmd, cmdArgs, {
    cwd: ROOT,
    stdio: 'inherit',
    shell: process.platform === 'win32',
    ...opts,
  });
  if (r.status !== 0) fail(`命令失败：${cmd} ${cmdArgs.join(' ')} (exit ${r.status})`);
}
function shQuote(s) {
  return `'${String(s).replace(/'/g, `'\\''`)}'`;
}

/** GMT+8 时间：YYYY-MM-DD HH:mm / YYYY-MM-DD / YYYYMMDD */
function gmt8(offsetDays = 0) {
  const d = new Date(Date.now() + 8 * 3600 * 1000 + offsetDays * 86400 * 1000);
  const p = (n) => String(n).padStart(2, '0');
  return {
    date: `${d.getUTCFullYear()}-${p(d.getUTCMonth() + 1)}-${p(d.getUTCDate())}`,
    stamp: `${d.getUTCFullYear()}${p(d.getUTCMonth() + 1)}${p(d.getUTCDate())}`,
    minute: `${d.getUTCFullYear()}-${p(d.getUTCMonth() + 1)}-${p(d.getUTCDate())} ${p(d.getUTCHours())}:${p(d.getUTCMinutes())}`,
  };
}

/* ------------------------------ 1. 读取当前版本 ------------------------------ */
step('读取当前版本');
const cargo = read('app/Cargo.toml');
const gradle = read('app/android_rust/app/build.gradle.kts');
const libRs = read('app/src/lib.rs');
const oldVersion = /^version = "([^"]+)"/m.exec(cargo)?.[1];
const oldCode = Number(/versionCode = (\d+)/.exec(gradle)?.[1]);
const oldNameGradle = /versionName = "([^"]+)"/.exec(gradle)?.[1];
const oldCodeLib = Number(/const APP_VERSION_CODE: u32 = (\d+);/.exec(libRs)?.[1]);
if (!oldVersion || !oldCode || !oldCodeLib) fail('无法解析当前版本号');
if (oldVersion !== oldNameGradle || oldCode !== oldCodeLib) {
  fail(`版本号不一致：Cargo=${oldVersion} gradle=${oldNameGradle}/${oldCode} lib.rs=${oldCodeLib}`);
}
console.log(`当前版本：v${oldVersion}（versionCode ${oldCode}）`);

/* ------------------------------ 2. 计算新版本号 ------------------------------ */
let newVersion = opt('--version');
if (!newVersion) {
  const bump = opt('--bump', 'patch');
  const [maj, min, pat] = oldVersion.split('.').map(Number);
  if ([maj, min, pat].some((n) => !Number.isFinite(n))) fail(`无法解析版本号 ${oldVersion}`);
  if (bump === 'major') newVersion = `${maj + 1}.0.0`;
  else if (bump === 'minor') newVersion = `${maj}.${min + 1}.0`;
  else if (bump === 'patch') newVersion = `${maj}.${min}.${pat + 1}`;
  else fail(`未知 --bump 值：${bump}`);
}
if (!/^\d+\.\d+\.\d+$/.test(newVersion)) fail(`版本号格式应为 x.y.z：${newVersion}`);
const newCode = Number(opt('--code', String(oldCode + 1)));
if (!Number.isInteger(newCode) || newCode <= oldCode) fail(`versionCode 必须大于 ${oldCode}`);
if (newVersion === oldVersion) fail('新版本号与当前相同');

const minCodeRaw = opt('--min-version', '');
const minCode = minCodeRaw === '' ? 0 : Number(minCodeRaw);
if (!Number.isInteger(minCode) || minCode < 0 || minCode > newCode) {
  fail(`--min-version 必须是 0~${newCode} 的整数`);
}

let notes = opt('--notes');
const notesFile = opt('--notes-file');
if (notesFile) notes = fs.readFileSync(path.resolve(ROOT, notesFile), 'utf8').trim();
else notes = notes.replace(/\\n/g, '\n');
if (!notes) fail('缺少更新说明：请用 --notes "..." 或 --notes-file notes.txt');
const notesOneLine = notes.replace(/\s*\n\s*/g, '；').replace(/\|/g, '｜').trim();
const notesShort = notes.split('\n')[0].trim().slice(0, 60);

console.log(`新版本：v${newVersion}（versionCode ${newCode}）`);
console.log(`最低可用版本：${minCode === 0 ? '不强制（minVersionCode=0）' : `versionCode ${minCode}（低于它的客户端必须更新）`}`);
console.log(`更新说明：${notesOneLine}`);

if (dryRun) {
  console.log('\n[dry-run] 将执行：');
  console.log(`  1. 更新 app/Cargo.toml、app/android_rust/app/build.gradle.kts、app/src/lib.rs 到 ${newVersion} / ${newCode}`);
  console.log(`  2. ${skipTests ? '跳过' : 'cargo test --release'}`);
  console.log(`  3. ${skipBuild ? '跳过' : 'build-rust-apk.ps1 -Release'} -> releases/sanbiao-lite-${newVersion}-arm64.apk`);
  console.log(`  4. ${noDeploy ? '跳过上传' : `上传 APK 到 ${SSH_HOST}:${DOWNLOAD_DIR}，写 version.json（minVersionCode=${minCode}）与 app_releases，清理旧 APK 只留最近 3 个，并拉取最新数据库备份到本地 backups/`}`);
  console.log(`  5. 在 README 版本表插入 | ${newVersion} | ${newCode} | ... |，追加工作日志`);
  console.log(`  6. ${noGit ? '跳过 git' : 'git add/commit/push'}`);
  process.exit(0);
}

/* ------------------------------ 3. 改版本号 ------------------------------ */
step('更新版本号');
write('app/Cargo.toml', cargo.replace(`version = "${oldVersion}"`, `version = "${newVersion}"`));
write(
  'app/android_rust/app/build.gradle.kts',
  gradle.replace(`versionCode = ${oldCode}`, `versionCode = ${newCode}`).replace(`versionName = "${oldVersion}"`, `versionName = "${newVersion}"`),
);
write('app/src/lib.rs', libRs.replace(`const APP_VERSION_CODE: u32 = ${oldCode};`, `const APP_VERSION_CODE: u32 = ${newCode};`));
console.log('已更新 3 处版本号');

/* ------------------------------ 4. 全量单测 ------------------------------ */
if (!skipTests) {
  step('全量单测（cargo test --release）');
  run('cargo', ['test', '--release'], { cwd: path.join(ROOT, 'app') });
} else {
  console.log('\n[跳过] 单测');
}

/* ------------------------------ 5. 打包 APK ------------------------------ */
const apkName = `sanbiao-lite-${newVersion}-arm64.apk`;
const releaseApk = path.join(ROOT, 'releases', apkName);
if (!skipBuild) {
  step('打包 Release APK');
  run('powershell', ['-ExecutionPolicy', 'Bypass', '-File', 'build-rust-apk.ps1', '-Release']);
  const built = path.join(ROOT, 'app/android_rust/app/build/outputs/apk/release/app-release.apk');
  if (!fs.existsSync(built)) fail(`未找到打包产物：${built}`);
  fs.mkdirSync(path.dirname(releaseApk), { recursive: true });
  fs.copyFileSync(built, releaseApk);
} else {
  console.log('\n[跳过] APK 打包');
  if (!fs.existsSync(releaseApk)) fail(`--skip-build 需要已有 ${releaseApk}`);
}
const apkBytes = fs.readFileSync(releaseApk);
const apkSize = apkBytes.length;
const apkSha = crypto.createHash('sha256').update(apkBytes).digest('hex');
console.log(`APK：${path.relative(ROOT, releaseApk)}  ${apkSize} 字节`);
console.log(`sha256：${apkSha}`);

/* ------------------------------ 6. 上传与发布 ------------------------------ */
function getSshPassword() {
  if (process.env.SANBIAO_SSH_PASSWORD) return process.env.SANBIAO_SSH_PASSWORD;
  const r = spawnSync('bash', ['-lc', `rainyun-cli rcs instance password --id ${SSH_INSTANCE_ID} --json`], {
    encoding: 'utf8',
  });
  if (r.status !== 0) fail(`获取服务器密码失败：${(r.stderr || r.stdout || '').trim().slice(0, 200)}`);
  let data;
  try {
    data = JSON.parse(r.stdout);
  } catch {
    fail('rainyun-cli 输出不是合法 JSON');
  }
  const find = (o) => {
    if (Array.isArray(o)) {
      for (const x of o) {
        const v = find(x);
        if (v) return v;
      }
    } else if (o && typeof o === 'object') {
      for (const [k, v] of Object.entries(o)) {
        if (['password', 'passwd', 'pwd'].includes(k.toLowerCase()) && typeof v === 'string' && v) return v;
        const inner = find(v);
        if (inner) return inner;
      }
    }
    return null;
  };
  const pwd = find(data);
  if (!pwd) fail('rainyun-cli 输出里没有密码字段');
  return pwd;
}

let askpassFile = null;
let sshEnv = process.env;
if (!noDeploy) {
  step('上传 APK 与发布清单');
  const pwd = getSshPassword();
  askpassFile = path.join(os.tmpdir(), `sanbiao-askpass-${process.pid}.sh`);
  fs.writeFileSync(askpassFile, `#!/bin/sh\nprintf '%s\\n' ${shQuote(pwd)}\n`, 'utf8');
  sshEnv = {
    ...process.env,
    SSH_ASKPASS: askpassFile.replace(/\\/g, '/'),
    SSH_ASKPASS_REQUIRE: 'force',
    DISPLAY: ':0',
  };
}
const SSH_OPTS = [
  '-o', 'StrictHostKeyChecking=no',
  '-o', 'UserKnownHostsFile=/dev/null',
  '-o', 'PreferredAuthentications=password',
  '-o', 'PubkeyAuthentication=no',
  '-o', 'ConnectTimeout=20',
];
function ssh(remoteCmd) {
  const r = spawnSync('ssh', [...SSH_OPTS, SSH_HOST, remoteCmd], {
    env: sshEnv,
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  if (r.status !== 0) fail(`ssh 失败：${(r.stderr || r.stdout || '').replace(/^Warning:.*$/gm, '').trim().slice(0, 400)}`);
  return (r.stdout || '').replace(/^Warning:.*$/gm, '').trim();
}
function scp(localPath, remotePath) {
  const r = spawnSync('scp', [...SSH_OPTS, localPath, `${SSH_HOST}:${remotePath}`], {
    env: sshEnv,
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  if (r.status !== 0) fail(`scp 失败：${(r.stderr || r.stdout || '').replace(/^Warning:.*$/gm, '').trim().slice(0, 400)}`);
}
function scpDownload(remotePath, localPath) {
  const r = spawnSync('scp', [...SSH_OPTS, `${SSH_HOST}:${remotePath}`, localPath], {
    env: sshEnv,
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  if (r.status !== 0) fail(`scp 下载失败：${(r.stderr || r.stdout || '').replace(/^Warning:.*$/gm, '').trim().slice(0, 400)}`);
}

const now = gmt8();
const apkUrl = `${PUBLIC_BASE}/${apkName}`;
let deployOk = false;
try {
  if (!noDeploy) {
    const remoteApk = `${DOWNLOAD_DIR}/${apkName}`;
    scp(releaseApk, remoteApk);
    const remoteSha = ssh(`sha256sum ${shQuote(remoteApk)}`).split(/\s+/)[0];
    if (remoteSha !== apkSha) fail(`服务器 APK 校验不一致：remote=${remoteSha} local=${apkSha}`);
    console.log(`已上传 APK 并校验 sha256：${remoteApk}`);

    const manifest = {
      versionCode: newCode,
      versionName: newVersion,
      apkUrl,
      sha256: apkSha,
      notes,
      minVersionCode: minCode,
      publishedAt: now.minute,
    };
    const tmpDir = os.tmpdir();
    const manifestFile = path.join(tmpDir, `sanbiao-version-${process.pid}.json`);
    const insertFile = path.join(tmpDir, `sanbiao-insert-release-${process.pid}.mjs`);
    fs.writeFileSync(manifestFile, JSON.stringify(manifest, null, 2) + '\n', 'utf8');
    fs.writeFileSync(
      insertFile,
      `import { DatabaseSync } from 'node:sqlite';
const db = new DatabaseSync(${JSON.stringify(ADMIN_DB)});
const exists = db.prepare('SELECT id FROM app_releases WHERE version_code = ?').get(${newCode});
if (exists) {
  console.log('already exists id=' + exists.id);
} else {
  const info = db.prepare(\`INSERT INTO app_releases(version_code, version_name, apk_file, apk_size, sha256, notes, min_version_code, published_at, published_by) VALUES (?,?,?,?,?,?,?,?,?)\`).run(
    ${newCode}, ${JSON.stringify(newVersion)}, ${JSON.stringify(apkName)}, ${apkSize},
    ${JSON.stringify(apkSha)}, ${JSON.stringify(notes)}, ${minCode}, ${JSON.stringify(now.minute)}, 'superadmin');
  console.log('inserted id=' + info.lastInsertRowid);
}
`,
      'utf8',
    );
    scp(manifestFile, '/tmp/sanbiao_version.json');
    scp(insertFile, '/tmp/sanbiao_insert_release.mjs');
    fs.rmSync(manifestFile, { force: true });
    fs.rmSync(insertFile, { force: true });

    const backupDir = `/opt/sanbiao-lite/admin/backup-${now.stamp}`;
    const out = ssh(
      `set -e; mkdir -p ${backupDir}; ` +
        `if [ -f ${DOWNLOAD_DIR}/version.json ]; then cp ${DOWNLOAD_DIR}/version.json ${backupDir}/version-${oldVersion}.json; fi; ` +
        `cp /tmp/sanbiao_version.json ${DOWNLOAD_DIR}/version.json; ` +
        `node --no-warnings /tmp/sanbiao_insert_release.mjs; ` +
        `rm -f /tmp/sanbiao_version.json /tmp/sanbiao_insert_release.mjs; ` +
        `echo RELEASE_DONE`,
    );
    if (!out.includes('RELEASE_DONE')) fail(`远程写入未确认完成：${out.slice(0, 200)}`);
    console.log(`已写入 version.json（旧清单备份到 ${backupDir}/version-${oldVersion}.json）与 app_releases`);

    // 下载目录只保留最近 3 个 APK（按修改时间倒序，本次刚上传的排第一）。
    const pruneOut = ssh(
      `set -e; cd ${DOWNLOAD_DIR}; ` +
        `ls -1t sanbiao-lite-*-arm64.apk 2>/dev/null | tail -n +4 | xargs -r rm -f --; ` +
        `find /opt/sanbiao-lite/admin -maxdepth 1 -type d -name 'backup-*' -mtime +30 -exec rm -rf {} + 2>/dev/null || true; ` +
        `ls -1t sanbiao-lite-*-arm64.apk`,
    );
    console.log(`下载目录保留的 APK：\n${pruneOut.split('\n').map((x) => `  ${x}`).join('\n')}`);

    // 顺带把服务器最新数据库备份拉一份到本地 backups/（异地副本，不入库）。
    const remoteBackup = ssh(`ls -1t /opt/sanbiao-lite/backups/admin-*.db 2>/dev/null | head -1 || true`);
    if (remoteBackup) {
      fs.mkdirSync(path.join(ROOT, 'backups'), { recursive: true });
      const localBackup = path.join(ROOT, 'backups', path.basename(remoteBackup));
      scpDownload(remoteBackup, localBackup);
      console.log(`已拉取服务器数据库备份到本地：backups/${path.basename(remoteBackup)}`);
    } else {
      console.warn('[warn] 服务器 /opt/sanbiao-lite/backups 下暂无备份，跳过拉取（检查 sanbiao-backup.timer）');
    }
  }

  /* ---------------------------- 7. 更新 README / 日志 ---------------------------- */
  step('更新 README 版本表与工作日志');
  const readme = read('README.md');
  const oldRowPrefix = `| ${oldVersion} | ${oldCode} |`;
  const rowIdx = readme.indexOf(oldRowPrefix);
  if (rowIdx >= 0) {
    const lineStart = readme.lastIndexOf('\n', rowIdx) + 1;
    const newRow = `| ${newVersion} | ${newCode} | ${notesOneLine} |\n`;
    write('README.md', readme.slice(0, lineStart) + newRow + readme.slice(lineStart));
    console.log('README 版本表已插入新行');
  } else {
    console.warn(`[warn] README 中未找到旧版本行 "${oldRowPrefix}"，请手动补充`);
  }

  const logFile = `.workbuddy/memory/${now.date}.md`;
  fs.mkdirSync(path.join(ROOT, '.workbuddy/memory'), { recursive: true });
  const logEntry =
    `\n## ${newVersion} 发布（versionCode ${newCode}）\n` +
    `- 发布脚本 \`scripts/release.mjs\`：${skipTests ? '跳过单测' : '单测通过'}，APK \`${apkName}\`（${apkSize} 字节，sha256 \`${apkSha}\`）。\n` +
    `- 更新说明：${notesOneLine}\n` +
    (noDeploy ? '- 未上传服务器（--no-deploy）。\n' : `- 已上传至服务器并写入 version.json 与 app_releases（publishedAt ${now.minute}）。\n`);
  fs.appendFileSync(path.join(ROOT, logFile), logEntry, 'utf8');
  console.log(`已追加 ${logFile}`);

  /* ---------------------------- 8. 公网验证 ---------------------------- */
  if (!noDeploy) {
    step('公网验证');
    const manifestRes = await fetch(`${PUBLIC_BASE}/version.json?t=${Date.now()}`);
    if (!manifestRes.ok) fail(`公网 version.json 返回 ${manifestRes.status}`);
    const live = await manifestRes.json();
    if (live.versionCode !== newCode || live.versionName !== newVersion || live.sha256 !== apkSha) {
      fail(`公网清单与本次发布不一致：${JSON.stringify(live).slice(0, 300)}`);
    }
    const head = await fetch(apkUrl, { method: 'HEAD' });
    if (!head.ok) fail(`公网 APK HEAD 返回 ${head.status}`);
    console.log(`公网清单一致：${newVersion} / ${newCode}，APK HEAD ${head.status}，大小 ${head.headers.get('content-length') ?? '未知'}`);
    deployOk = true;
  }

  /* ---------------------------- 9. git 提交 ---------------------------- */
  if (!noGit) {
    step('git 提交并推送');
    run('git', ['add', '-A']);
    const status = spawnSync('git', ['status', '--porcelain'], { cwd: ROOT, encoding: 'utf8' });
    if ((status.stdout || '').trim()) {
      // 提交信息经临时文件传给 git，避免 Windows shell 下中文/空格/引号被拆参数。
      const msgFile = path.join(os.tmpdir(), `sanbiao-commit-${process.pid}.txt`);
      fs.writeFileSync(msgFile, `${newVersion} ${notesShort}\n`, 'utf8');
      let commitStatus = 1;
      try {
        const commit = spawnSync('git', ['commit', '-q', '-F', msgFile], {
          cwd: ROOT,
          stdio: 'inherit',
        });
        commitStatus = commit.status ?? 1;
      } finally {
        fs.rmSync(msgFile, { force: true });
      }
      if (commitStatus !== 0) fail(`git commit 失败（exit ${commitStatus}）`);
      const push = spawnSync('git', ['push', 'origin', 'HEAD'], { cwd: ROOT, stdio: 'inherit' });
      if (push.status !== 0) console.warn('[warn] git push 失败，请稍后手动推送');
    } else {
      console.log('没有需要提交的改动');
    }
  }

  console.log(`\n[release] 完成：v${newVersion}（versionCode ${newCode}）${deployOk ? ' 已上线' : noDeploy ? ' 仅本地' : ''}`);
} finally {
  if (askpassFile) fs.rmSync(askpassFile, { force: true });
}
