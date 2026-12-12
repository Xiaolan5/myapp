<#
  Flutter Android build guard for this project.

  Why this script exists
  ----------------------
  The project lives under a non-ASCII path:
      C:\Users\Administrator\Desktop\逆向文件\app\flutter_android
  Gradle reads android/local.properties with ISO-8859-1, so any Chinese
  segment in `flutter.sdk` becomes mojibake (逆向文件 -> éåæä»¶). The
  flutter-plugin-loader `includeBuild` then points at a directory that
  does not exist, so task :app:compileFlutterBuildDebug never runs and
  the failure surfaces as "Flutter cannot write .dart_tool, access denied".

  `flutter build` / `flutter pub get` rewrite local.properties using the
  SDK path it was launched from. Launching the Chinese-path SDK re-breaks
  the file. So this script:
    1. forces JAVA/ANDROID/GRADLE/PUB paths onto ASCII-only locations
    2. re-pins local.properties to C:/sdks/flutter + C:/sdks/android-sdk
    3. best-effort repairs ACLs on the Gradle cache (sandbox/account churn
       causes java.nio.file.AccessDeniedException on transforms jars)
    4. drops stale compressed_assets (AGP refuses to overwrite an entry
       already present in the generated assets jar)
    5. runs gradlew and reports the APK

  Usage
  -----
    powershell -ExecutionPolicy Bypass -File .\build-android.ps1
    powershell -ExecutionPolicy Bypass -File .\build-android.ps1 -Release
    powershell -ExecutionPolicy Bypass -File .\build-android.ps1 -Clean
#>
param(
    [switch]$Release,
    [switch]$Clean,
    [switch]$PubGet,
    [string]$ProjectDir = 'C:\Users\Administrator\Desktop\逆向文件\app\flutter_android'
)

$ErrorActionPreference = 'Stop'

# ---- fixed, ASCII-only locations -------------------------------------------
$project      = $ProjectDir
$android      = Join-Path $project 'android'
$tools        = 'C:\Users\Administrator\Desktop\逆向文件\app\tools'
$jdk          = Join-Path $tools 'jdk-17.0.21.1+2'
$gradleHome   = Join-Path $tools '.gradle'
# Prefer a .pub-cache sitting next to the project (sandbox copies carry their
# own), otherwise fall back to the main one.
$pubCache     = Join-Path (Split-Path $project -Parent) '.pub-cache'
if (-not (Test-Path -LiteralPath $pubCache)) {
    $pubCache = 'C:\Users\Administrator\Desktop\逆向文件\app\.pub-cache'
}
$flutterAscii = 'C:\sdks\flutter'          # ASCII entry point for the SDK
$androidSdk   = 'C:\sdks\android-sdk'

foreach ($p in @($android, $jdk, $gradleHome, $pubCache, $flutterAscii, $androidSdk)) {
    if (-not (Test-Path -LiteralPath $p)) { throw "Missing required path: $p" }
}

$env:JAVA_HOME        = $jdk
$env:ANDROID_HOME     = $androidSdk
$env:ANDROID_SDK_ROOT = $androidSdk
$env:GRADLE_USER_HOME = $gradleHome
$env:PUB_CACHE        = $pubCache
$env:Path             = "$jdk\bin;" + $env:Path

# Keep Flutter/Dart from needing to write %USERPROFILE%\.android\analytics.settings
# at every startup. This is the write that reports "Unable to initialize metrics,
# ensure C:\Users\Administrator\.android is writable ... (拒绝访问。)".
$env:FLUTTER_SUPPRESS_ANALYTICS = 'true'
$env:DART_SUPPRESS_ANALYTICS    = 'true'

# ---- 1. repair ACLs on every location the toolchain must write -----------
# %USERPROFILE%\.android is the one that actually breaks the build: it holds
# analytics.settings, adbkey and debug.keystore, and its ACL granted the
# sandbox identities (CodexSandboxUsers) only (RX). Without write access
# Flutter cannot create analytics.settings and AGP's :app:validateSigningDebug
# cannot create debug.keystore.lock -> AccessDeniedException.
function Repair-Acl {
    param(
        [string[]]$Paths,
        [switch]$Recurse
    )
    foreach ($p in $Paths) {
        if (-not (Test-Path -LiteralPath $p)) { continue }
        # additive /grant: never use /grant:r here, it silently drops the
        # inherited Authenticated Users ACE and locks other accounts out.
        $icaclsArgs = @($p, '/grant', '*S-1-5-11:(OI)(CI)M', 'CodexSandboxUsers:(OI)(CI)M', '/Q')
        if ($Recurse) { $icaclsArgs = @($p, '/grant', '*S-1-5-11:(OI)(CI)M', 'CodexSandboxUsers:(OI)(CI)M', '/T', '/Q') }
        & icacls @icaclsArgs *> $null
        if ($LASTEXITCODE -ne 0) { Write-Warning "ACL repair skipped (needs WRITE_DAC / admin): $p" }
    }
}
Repair-Acl -Paths @($gradleHome, $project)
Repair-Acl -Paths @("$env:USERPROFILE\.android") -Recurse

# ---- 2. optional dependency resolution, always via the ASCII SDK ----------
if ($PubGet -or -not (Test-Path (Join-Path $project '.dart_tool\package_config.json'))) {
    Write-Host "flutter pub get (ASCII SDK) ..." -ForegroundColor Cyan
    & (Join-Path $flutterAscii 'bin\flutter.bat') pub get --directory $project
    if ($LASTEXITCODE -ne 0) { throw "flutter pub get failed ($LASTEXITCODE)" }
}

# ---- 3. pin local.properties back to ASCII paths --------------------------
# Must run AFTER pub get, because Flutter rewrites this file.
$lp = Join-Path $android 'local.properties'
$keep = @()
if (Test-Path $lp) {
    $keep = @(Get-Content $lp | Where-Object { $_ -notmatch '^(flutter\.sdk|sdk\.dir)=' })
}
$pinned = @(
    "flutter.sdk=$($flutterAscii -replace '\\','/')",
    "sdk.dir=$($androidSdk -replace '\\','/')"
) + $keep
Set-Content -Path $lp -Value $pinned -Encoding ascii

$sdkVal = ($pinned | Where-Object { $_ -like 'flutter.sdk=*' }) -replace '^flutter\.sdk=',''
$includeBuild = Join-Path ($sdkVal -replace '/','\') 'packages\flutter_tools\gradle'
if (-not (Test-Path (Join-Path $includeBuild 'build.gradle.kts'))) {
    throw "flutter.sdk still unresolved -> includeBuild target missing: $includeBuild"
}
Write-Host "flutter.sdk  -> $sdkVal" -ForegroundColor DarkGray

# ---- 4. drop stale asset-compression output ------------------------------
$stale = Join-Path $project 'build\app\intermediates\compressed_assets'
if (Test-Path $stale) { Remove-Item $stale -Recurse -Force -ErrorAction SilentlyContinue }

# ---- 5. build -------------------------------------------------------------
$variantTask = if ($Release) { 'assembleRelease' } else { 'assembleDebug' }

$gradleArgs = @()
if ($Clean) { $gradleArgs += 'clean' }
$gradleArgs += $variantTask
$gradleArgs += '--console=plain'

Write-Host "gradlew $($gradleArgs -join ' ') ..." -ForegroundColor Cyan
Push-Location $android
try {
    & .\gradlew.bat $gradleArgs
    $code = $LASTEXITCODE
} finally {
    Pop-Location
}
if ($code -ne 0) { throw "Build failed, exit code $code" }

$variant = if ($Release) { 'release' } else { 'debug' }
$apk = Join-Path $project "build\app\outputs\flutter-apk\app-$variant.apk"
if (-not (Test-Path $apk)) { throw "APK not found: $apk" }

$f = Get-Item $apk
Write-Host ""
Write-Host "APK    : $($f.FullName)"
Write-Host "Size   : $([math]::Round($f.Length/1MB,1)) MB"
Write-Host "Built  : $($f.LastWriteTime)"
Write-Host "SHA256 : $((Get-FileHash $apk -Algorithm SHA256).Hash)"
