# build-rust-apk.ps1
# Build the Rust (egui/eframe) rewrite of 三标捞多D as an Android APK.
#
#   powershell -ExecutionPolicy Bypass -File .\build-rust-apk.ps1
#   powershell -ExecutionPolicy Bypass -File .\build-rust-apk.ps1 -Release
#
# Pipeline: cargo build (aarch64-linux-android) -> jniLibs -> gradlew assembleDebug

param(
    [switch]$Release,
    [string]$Api = '24'
)

$ErrorActionPreference = 'Stop'

# ---- fixed, ASCII-only locations -------------------------------------------
$cargoDir  = 'C:\Users\Administrator\Desktop\逆向文件\app'
$androidApp = Join-Path $cargoDir 'android_rust'
$jdk       = Join-Path $cargoDir 'tools\jdk-17.0.21.1+2'
$ndk       = 'C:\sdks\android-sdk\ndk\28.2.13676358'
$ndkBin    = Join-Path $ndk 'toolchains\llvm\prebuilt\windows-x86_64\bin'
$gradleHome = Join-Path $cargoDir 'tools\.gradle'
$androidSdk = 'C:\sdks\android-sdk'
$jniDir    = Join-Path $androidApp 'app\src\main\jniLibs\arm64-v8a'

if ($Release) {
    $ksProps = Join-Path $androidApp 'keystore.properties'
    if (-not (Test-Path $ksProps)) {
        throw "缺少 $ksProps，无法用正式签名打包 release；备份见 archive/keystore-backup-20261219/README.txt"
    }
}

# ---- 1. cross-compile the Rust cdylib for arm64 ---------------------------
# The project lives under a Chinese path; ld.lld cannot open object files whose
# paths contain non-ASCII bytes, so all artifacts go to an ASCII target dir.
$env:CARGO_TARGET_DIR                          = 'C:\rustbuild\sanbiao'
$env:CC_aarch64_linux_android                  = "$ndkBin\aarch64-linux-android$Api-clang.cmd"
$env:AR_aarch64_linux_android                  = "$ndkBin\llvm-ar.exe"
$env:RANLIB_aarch64_linux_android              = "$ndkBin\llvm-ranlib.exe"
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = "$ndkBin\aarch64-linux-android$Api-clang.cmd"
New-Item -ItemType Directory 'C:\rustbuild' -Force | Out-Null

$profileArgs = if ($Release) { @('--release') } else { @() }
$cargoArgs = @('build', '--lib', '--target', 'aarch64-linux-android') + $profileArgs + @('--offline')

Write-Host "cargo $($cargoArgs -join ' ') ..." -ForegroundColor Cyan
Push-Location $cargoDir
try {
    & cargo @cargoArgs
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed (exit $LASTEXITCODE)" }
} finally {
    Pop-Location
}

$profileDir = if ($Release) { 'release' } else { 'debug' }
$so = Join-Path $env:CARGO_TARGET_DIR "aarch64-linux-android\$profileDir\libsanbiao_lite.so"
if (-not (Test-Path $so)) { throw "cdylib not found: $so" }

New-Item -ItemType Directory $jniDir -Force | Out-Null
Copy-Item $so (Join-Path $jniDir 'libsanbiao_lite.so') -Force
Write-Host ("cdylib : {0:N1} MB -> jniLibs\arm64-v8a" -f ((Get-Item $so).Length / 1MB)) -ForegroundColor Green

# ---- 2. package with Gradle ----------------------------------------------
$env:JAVA_HOME        = $jdk
$env:ANDROID_HOME     = $androidSdk
$env:ANDROID_SDK_ROOT = $androidSdk
$env:GRADLE_USER_HOME = $gradleHome
$env:Path             = "$jdk\bin;" + $env:Path

$gradleTask = if ($Release) { 'assembleRelease' } else { 'assembleDebug' }
Write-Host "gradlew $gradleTask ..." -ForegroundColor Cyan
Push-Location $androidApp
try {
    & .\gradlew.bat $gradleTask --console=plain
    if ($LASTEXITCODE -ne 0) { throw "gradle failed (exit $LASTEXITCODE)" }
} finally {
    Pop-Location
}

# ---- 3. report ------------------------------------------------------------
$apkName = if ($Release) { 'app-release.apk' } else { 'app-debug.apk' }
$apkDir = if ($Release) { 'release' } else { 'debug' }
$apk = Join-Path $androidApp "app\build\outputs\apk\$apkDir\$apkName"
if (-not (Test-Path $apk)) {
    $apk = (Get-ChildItem (Join-Path $androidApp 'app\build\outputs\apk') -Recurse -Filter '*.apk' |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1).FullName
}
if ($apk) {
    $i = Get-Item $apk
    Write-Host "`nAPK    : $($i.FullName)" -ForegroundColor Green
    Write-Host ("size   : {0:N1} MB" -f ($i.Length / 1MB))
    Write-Host "built  : $($i.LastWriteTime)"
    Write-Host "sha256 : $((Get-FileHash $apk -Algorithm SHA256).Hash)"
} else {
    throw 'APK not produced'
}
