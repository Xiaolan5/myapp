@echo off
chcp 65001 >nul
setlocal
cd /d "%~dp0.."

rem 用已注册的固定域名隧道（不走临时隧道，地址不变、不限流）。
rem 首次使用前需先执行一次：admin\setup-tunnel.cmd 你的域名

if not exist "cloudflare\bin\cloudflared.exe" (
  echo [错误] 找不到 cloudflare\bin\cloudflared.exe
  pause & exit /b 1
)
if not exist "cloudflare\bin\sanbiao-admin.json" (
  echo [提示] 还没创建固定隧道，请先运行：
  echo        admin\setup-tunnel.cmd 你的域名.com
  pause & exit /b 1
)

echo 启动后台服务...
start "三标后台 :8788" cmd /k node --no-warnings admin\server.mjs --host 0.0.0.0 --port 8788
timeout /t 2 >nul

echo 启动固定隧道 sanbiao-admin ...
cd cloudflare\bin
cloudflared.exe --config config.yml tunnel run sanbiao-admin
pause
