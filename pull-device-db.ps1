# Pull the app's SQLite database off a USB-connected Android phone.
# Usage: powershell -ExecutionPolicy Bypass -File .\pull-device-db.ps1
# Requires: USB debugging enabled, debug build installed (run-as works on debuggable apps).
param(
  [string]$Adb     = 'C:\Users\Administrator\Desktop\逆向文件\app\tools\android-sdk\platform-tools\adb.exe',
  [string]$Package = 'com.example.sanbiao_lite',
  [string]$DbName  = 'sanbiao_lite.db',
  [string]$OutDir  = 'C:\Users\Administrator\Desktop\myapp\dbdump'
)

if (-not (Test-Path -LiteralPath $Adb)) {
  Write-Output ("[FAIL] adb not found: " + $Adb)
  exit 1
}

Write-Output '--- devices ---'
$lines = & $Adb devices 2>&1
$lines | ForEach-Object { Write-Output ("  " + $_) }
$serial = ($lines | Where-Object { $_ -match '^\S+\s+device$' } | ForEach-Object { ($_ -split '\s+')[0] } | Select-Object -First 1)

if (-not $serial) {
  Write-Output ''
  Write-Output '[FAIL] no device attached. Checklist:'
  Write-Output '  1) USB cable is a data cable, not charge-only'
  Write-Output '  2) phone: Settings > Developer options > USB debugging = ON'
  Write-Output '  3) phone shows "Allow USB debugging?" -> tap Allow'
  Write-Output '  4) USB mode: File transfer (MTP), not "charging only"'
  Write-Output '  then rerun this script.'
  exit 2
}
Write-Output ("device: " + $serial)

Write-Output '--- app databases ---'
$list = & $Adb -s $serial shell run-as $Package ls -l databases 2>&1
$list | ForEach-Object { Write-Output ("  " + $_) }
if ($list -match 'unknown|not debuggable|Permission denied|No such') {
  Write-Output '[FAIL] cannot access app private dir. The installed build must be debuggable.'
  exit 3
}

Write-Output '--- force-stop app (flush WAL) ---'
& $Adb -s $serial shell am force-stop $Package | Out-Null
Start-Sleep -Milliseconds 800

if (-not (Test-Path -LiteralPath $OutDir)) { New-Item -ItemType Directory -Force -Path $OutDir | Out-Null }

foreach ($f in @($DbName, ($DbName + '-wal'), ($DbName + '-shm'))) {
  $dst = Join-Path $OutDir $f
  # cmd /c keeps the redirect byte-exact; PowerShell redirection would corrupt binary
  $cmd = '"{0}" -s {1} exec-out run-as {2} cat databases/{3} > "{4}"' -f $Adb, $serial, $Package, $f, $dst
  cmd /c $cmd 2>$null | Out-Null
  if ((Test-Path -LiteralPath $dst) -and (Get-Item -LiteralPath $dst).Length -gt 0) {
    $i = Get-Item -LiteralPath $dst
    Write-Output ("  OK   {0,-24} {1,10:N0} bytes" -f $f, $i.Length)
  } else {
    if (Test-Path -LiteralPath $dst) { Remove-Item -LiteralPath $dst -Force }
    Write-Output ("  skip {0,-24} (not present)" -f $f)
  }
}

Write-Output '--- verify header ---'
$main = Join-Path $OutDir $DbName
if (Test-Path -LiteralPath $main) {
  $fs = [System.IO.File]::OpenRead($main)
  $buf = New-Object byte[] 16
  $null = $fs.Read($buf, 0, 16)
  $fs.Close()
  $magic = [System.Text.Encoding]::ASCII.GetString($buf)
  $ok = $magic -eq 'SQLite format 3' + [char]0
  Write-Output ("  magic: {0}  -> {1}" -f ($magic -replace "`0",'.'), $(if ($ok) { 'VALID SQLite file' } else { 'NOT a SQLite file' }))
  Write-Output ("  open with: DB Browser for SQLite -> Open Database -> " + $main)
  Write-Output ''
  Write-Output '  Note: keep the -wal file next to the .db so the newest rows are visible.'
} else {
  Write-Output '  [FAIL] main db file was not produced'
  exit 4
}
