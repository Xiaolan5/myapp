<#
  三标 APK 一键构建脚本
  用法：
    .\build-apk.ps1               # 构建 debug APK（可直接安装测试）
    .\build-apk.ps1 -Release      # 构建 release APK（当前用 debug 签名）
    .\build-apk.ps1 -Publish      # 构建后把 APK 复制到项目根目录，带时间戳
#>
param(
    [switch]$Release,
    [switch]$Publish
)

$ErrorActionPreference = 'Stop'

$root    = $PSScriptRoot
$flutter = Join-Path $root 'app\flutter_android'
$android = Join-Path $flutter 'android'
$tools   = 'C:\Users\Administrator\Desktop\逆向文件\app\tools'
$jdk     = Join-Path $tools 'jdk-17.0.21.1+2'
$sdk     = 'C:\Users\Administrator\AppData\Local\Temp\sb\app\tools\android-sdk'
$gh      = Join-Path $tools '.gradle'   # 唯一物理 Gradle 缓存（4.26 GB）
# 以下路径均已收编为指向 $gh 的 junction，任何一方写哪个路径都落在同一份数据上：
#   %TEMP%\gradlehome、逆向文件\app\.gradle、逆向文件\app\.gradle-fresh、myapp\app\tools\.gradle
# 旧目录已改名保留为 *.bak-20261212，确认无误后可整体删除（回收约 7.9 GB）。

foreach ($p in @($android, (Join-Path $jdk 'bin\java.exe'), $sdk, $gh)) {
    if (-not (Test-Path $p)) { throw "缺少路径: $p" }
}

$env:JAVA_HOME        = $jdk
$env:ANDROID_HOME     = $sdk
$env:ANDROID_SDK_ROOT = $sdk
$env:GRADLE_USER_HOME = $gh
$env:PUB_CACHE        = 'C:\Users\Administrator\AppData\Local\Temp\sb\app\tools\.pub-cache'
$env:Path             = "$jdk\bin;" + $env:Path

# 缓存权限自愈：
# 历史问题——javac 读取 $gh\caches\<ver>\transforms 里的 jar、或 :app:validateSigningDebug
# 读签名锁文件时抛 java.nio.file.AccessDeniedException：这些目录被不同账户/沙箱身份轮换写入，
# 而 ACL 里只有沙箱组 ACE，受限令牌认不到。补上可继承的 Authenticated Users / Users Modify 即可。
function Repair-CachePermissions {
    param([string[]]$Paths)
    foreach ($p in $Paths) {
        if (-not (Test-Path -LiteralPath $p)) { continue }
        & icacls $p /grant:r '*S-1-5-11:(OI)(CI)M' '*S-1-5-32-545:(OI)(CI)M' *> $null
        if ($LASTEXITCODE -ne 0) { Write-Warning "权限修复失败: $p" }
    }
}

Repair-CachePermissions -Paths @($gh, $flutter, 'C:\Users\Administrator\Desktop\逆向文件\app\.android')

# 代理可用性检查（Gradle 通过 $gh\gradle.properties 里的 systemProp.* 走代理）
$proxy = Get-Content (Join-Path $gh 'gradle.properties') -ErrorAction SilentlyContinue |
         Where-Object { $_ -match 'https\.proxyPort' }
if ($proxy) {
    $port = ($proxy -split '=')[1].Trim()
    $ok = Test-NetConnection -ComputerName 127.0.0.1 -Port $port -InformationLevel Quiet -WarningAction SilentlyContinue
    if (-not $ok) { Write-Warning "本地代理 127.0.0.1:$port 未监听，依赖下载可能失败（已有缓存时通常仍可构建）。" }
}

$task = if ($Release) { 'assembleRelease' } else { 'assembleDebug' }
Write-Host "构建 $task ..." -ForegroundColor Cyan

Push-Location $android
try {
    & .\gradlew.bat $task --console=plain
    $code = $LASTEXITCODE
} finally {
    Pop-Location
}

if ($code -ne 0) { throw "构建失败，退出码 $code" }

$variant = if ($Release) { 'release' } else { 'debug' }
$apk = Join-Path $flutter "build\app\outputs\flutter-apk\app-$variant.apk"
if (-not (Test-Path $apk)) { throw "未找到产物: $apk" }

$f = Get-Item $apk
$hash = (Get-FileHash $apk -Algorithm SHA256).Hash
Write-Host ""
Write-Host "APK      : $($f.FullName)"
Write-Host "大小     : $([math]::Round($f.Length/1MB,1)) MB"
Write-Host "构建时间 : $($f.LastWriteTime)"
Write-Host "SHA256   : $hash"

if ($Publish) {
    $stamp = Get-Date -Format 'yyyyMMdd-HHmm'
    $dest  = Join-Path $root "sanbiao-$variant-$stamp.apk"
    Copy-Item $apk $dest -Force
    Write-Host "已复制到 : $dest" -ForegroundColor Green
}
