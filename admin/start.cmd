@echo off
chcp 65001 >nul
cd /d "%~dp0.."
echo 启动 三标捞多D 后台管理 ...
node --no-warnings admin\server.mjs %*
pause
