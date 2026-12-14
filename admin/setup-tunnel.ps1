# setup-tunnel.ps1 — 一次性配置固定域名的 Cloudflare 隧道
#
#   powershell -ExecutionPolicy Bypass -File .\admin\setup-tunnel.ps1 -Domain example.com
#
# 前置条件（缺一不可）：
#   1. 有一个域名，且已把它接入 Cloudflare（NS 指向 Cloudflare 分配的两台服务器）
#   2. 域名在「你的」Cloudflare 账号下 —— 登录时选对应账号
#
# 做完之后：admin\start-public-named.cmd 启动，地址固定为 admin.你的域名

param(
    [Parameter(Mandatory = $true)]
    [string]$Domain
)

$ErrorActionPreference = 'Stop'

$bin = Join-Path (Split-Path -Parent $PSScriptRoot) 'cloudflare\bin'
$cf = Join-Path $bin 'cloudflared.exe'
if (-not (Test-Path $cf)) { throw "找不到 $cf，请先下载 cloudflared" }

# 允许传 example.com 或 admin.example.com
$host1 = if ($Domain -match '^admin\.') { $Domain } else { "admin.$Domain" }
$tunnel = 'sanbiao-admin'

Write-Host "隧道名 : $tunnel" -ForegroundColor Cyan
Write-Host "访问地址: https://$host1" -ForegroundColor Cyan
Write-Host ""

Write-Host "[1/4] 授权登录 Cloudflare（浏览器里选域名所在的账号）..." -ForegroundColor Yellow
& $cf tunnel login
if ($LASTEXITCODE -ne 0) { throw "登录失败或被取消" }

Write-Host "[2/4] 创建隧道 $tunnel ..." -ForegroundColor Yellow
& $cf tunnel create $tunnel
if ($LASTEXITCODE -ne 0) {
    Write-Host "  创建返回非 0，如果是「已存在」可忽略，继续下一步" -ForegroundColor DarkYellow
}

Write-Host "[3/4] 把 $host1 指向这条隧道 ..." -ForegroundColor Yellow
& $cf tunnel route dns $tunnel $host1
if ($LASTEXITCODE -ne 0) { throw "DNS 绑定失败。确认 $Domain 已接入当前账号，且 NS 已生效。" }

Write-Host "[4/4] 生成 config.yml ..." -ForegroundColor Yellow
$credFile = Get-ChildItem "$env:USERPROFILE\.cloudflared\*.json" -ErrorAction SilentlyContinue |
    Where-Object { $_.BaseName -match '^[0-9a-f-]{36}$' } |
    Sort-Object LastWriteTime -Descending |
    Select-Object -First 1
if (-not $credFile) { throw "没找到隧道凭据（~\.cloudflared\<UUID>.json）" }

$lines = @(
    "tunnel: $tunnel"
    "credentials-file: $($credFile.FullName)"
    "ingress:"
    "  - hostname: $host1"
    "    service: http://127.0.0.1:8788"
    "  - service: http_status:404"
)
$cfg = Join-Path $bin 'config.yml'
Set-Content -Path $cfg -Value $lines -Encoding ascii

Write-Host ""
Write-Host "配置完成：$cfg" -ForegroundColor Green
Write-Host "启动：admin\start-public-named.cmd" -ForegroundColor Green
Write-Host "地址：https://$host1" -ForegroundColor Green
Write-Host ""
Write-Host "提示：后台密码已不是默认值，登录用你改过的密码；忘记可删 admin\data\admin.db 重建（会丢会员数据，慎用）。" -ForegroundColor Gray
