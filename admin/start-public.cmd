@echo off
chcp 65001 >nul
setlocal
cd /d "%~dp0.."

if not exist "cloudflare\bin\cloudflared.exe" (
  echo [错误] 找不到 cloudflare\bin\cloudflared.exe
  echo 先下载：curl -L -o cloudflare\bin\cloudflared.exe ^
    https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-windows-amd64.exe
  pause
  exit /b 1
)

echo ================================================
echo  三标后台 · 公网模式（免费临时隧道）
echo ================================================
echo.
echo 注意：这是 trycloudflare 临时隧道
echo   - 地址每次启动都会变
echo   - Cloudflare 对同一 IP 有创建频率限制，可能报 429
echo   - 长期使用请改用固定域名（见 admin\README.md「公网访问」）
echo.
echo 按任意键继续 ...
pause >nul

echo.
echo [1/2] 启动后台服务（:8788，允许局域网访问）...
start "三标后台 :8788" cmd /k node --no-warnings admin\server.mjs --host 0.0.0.0 --port 8788
timeout /t 2 >nul

echo [2/2] 建立公网隧道，地址见下面输出的 trycloudflare.com 那一行 ...
echo.
cd cloudflare\bin
cloudflared.exe tunnel --url http://127.0.0.1:8788 --protocol http2 --no-autoupdate

echo.
echo 隧道已退出。按任意键关闭窗口。
pause >nul
