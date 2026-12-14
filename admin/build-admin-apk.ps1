# build-admin-apk.ps1
# 把后台管理（admin/）打成安卓 APK —— WebView 外壳，不是把 Node 服务塞进手机。
#
#   powershell -ExecutionPolicy Bypass -File .\admin\build-admin-apk.ps1
#   powershell -ExecutionPolicy Bypass -File .\admin\build-admin-apk.ps1 -Debug
#
# 依赖：app/tools 下的 JDK 17 + app/tools/.gradle 里已缓存的 Gradle/AGP。
# 首次构建约 45 秒，之后增量 10 秒内。

param(
    [switch]$Debug
)

$ErrorActionPreference = 'Stop'

$root       = 'C:\Users\Administrator\Desktop\逆向文件'
$proj       = Join-Path $root 'admin\android'
$jdk        = Join-Path $root 'app\tools\jdk-17.0.21.1+2'
$androidSdk = 'C:\sdks\android-sdk'
$gradleHome = Join-Path $root 'app\tools\.gradle'

$env:JAVA_HOME        = $jdk
$env:ANDROID_HOME     = $androidSdk
$env:ANDROID_SDK_ROOT = $androidSdk
$env:GRADLE_USER_HOME = $gradleHome

$task = if ($Debug) { 'assembleDebug' } else { 'assembleRelease' }
$variant = if ($Debug) { 'debug' } else { 'release' }

Write-Host "gradlew $task --offline ..." -ForegroundColor Cyan
Push-Location $proj
try {
    & .\gradlew.bat $task --offline --console=plain
    if ($LASTEXITCODE -ne 0) { throw "Gradle 构建失败（退出码 $LASTEXITCODE）" }
} finally {
    Pop-Location
}

$apkName = if ($Debug) { 'app-debug.apk' } else { 'app-release.apk' }
$src = Join-Path $proj "app\build\outputs\apk\$variant\$apkName"
if (-not (Test-Path $src)) { throw "没找到产物：$src" }

$version = (Select-String -Path (Join-Path $proj 'app\build.gradle.kts') -Pattern 'versionName\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
$suffix  = if ($Debug) { '-debug' } else { '' }
$out = Join-Path $root "sanbiao-admin-$version$suffix.apk"
Copy-Item $src $out -Force

$size = [math]::Round((Get-Item $out).Length / 1KB)
Write-Host ""
Write-Host "OK  $out  ($size KB)" -ForegroundColor Green
Write-Host "安装：adb install -r `"$out`"" -ForegroundColor Gray
