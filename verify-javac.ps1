# Verify that javac can actually read the Gradle transform cache.
# Usage:  powershell -ExecutionPolicy Bypass -File .\verify-javac.ps1
# Key point: --rerun-tasks forces javac to really execute; otherwise UP-TO-DATE
# produces a fake PASS (this happened before).
param(
  [string]$Project    = 'C:\Users\Administrator\Desktop\myapp\app\flutter_android\android',
  [string]$Tools      = 'C:\Users\Administrator\Desktop\逆向文件\app\tools',
  [string]$Sdk        = 'C:\Users\Administrator\AppData\Local\Temp\sb\app\tools\android-sdk',
  [string]$GradleHome = 'C:\Users\Administrator\AppData\Local\Temp\g\gradlehome',
  [string]$Log        = 'C:\Users\Administrator\Desktop\myapp\verify-javac.log'
)
$ErrorActionPreference = 'Continue'
$fail = 0

function Check($name, $ok, $msg) {
  $tag = if ($ok) { 'PASS' } else { 'FAIL' }
  Write-Output ("[{0}] {1,-30} {2}" -f $tag, $name, $msg)
}

Write-Output '=== 1. config and identity ==='
$cfg = 'C:\Users\Administrator\.codex\config.toml'
if (Test-Path -LiteralPath $cfg) {
  $m = Select-String -LiteralPath $cfg -Pattern '^\s*sandbox\s*=\s*"([^"]+)"' | Select-Object -First 1
  if ($m) {
    $mode = $m.Matches[0].Groups[1].Value
    Check 'config.toml sandbox' ($mode -ne 'elevated') ("= " + $mode)
    if ($mode -eq 'elevated') {
      Write-Output '  -> still elevated: not changed, or Codex was not fully restarted'
      $fail++
    }
  } else {
    Write-Output '[WARN] no sandbox key in config.toml'
  }
} else {
  Write-Output '[WARN] config.toml not found'
}

$slog = 'C:\Users\Administrator\.codex\.sandbox\sandbox.' + (Get-Date -Format 'yyyy-MM-dd') + '.log'
if (Test-Path -LiteralPath $slog) {
  $txt = Get-Content -LiteralPath $slog -Raw
  $sel = [regex]::Matches($txt, 'Windows sandbox selection:\s*(\w+)')
  $last = if ($sel.Count -gt 0) { $sel[$sel.Count - 1].Groups[1].Value } else { 'unknown' }
  Check 'last sandbox selection' ($last -ne 'elevated') ("= " + $last)
  if ($last -eq 'elevated') {
    Write-Output '  -> elevated still in effect: restart Codex completely (tray -> Quit), then rerun'
    $fail++
  }
  $idx = if ($sel.Count -gt 0) { $sel[$sel.Count - 1].Index } else { 0 }
  $tail = $txt.Substring($idx)
  $errs = ([regex]::Matches($tail, 'os error 32')).Count
  Check 'os error 32 since restart' ($errs -eq 0) ("= " + $errs)
  $hist = ([regex]::Matches($txt, 'os error 32')).Count
  Write-Output ("  log: {0}  (whole-file history total {1})" -f $slog, $hist)
} else {
  Write-Output ("[WARN] today sandbox log missing: " + $slog)
}

Write-Output ''
Write-Output '=== 2. force real javac run (--rerun-tasks) ==='
$env:JAVA_HOME = Join-Path $Tools 'jdk-17.0.21.1+2'
$env:ANDROID_HOME = $Sdk
$env:ANDROID_SDK_ROOT = $Sdk
$env:GRADLE_USER_HOME = $GradleHome
$env:ANDROID_USER_HOME = 'C:\Users\Administrator\AppData\Local\Temp\androiduser'
$env:PUB_CACHE = Join-Path $Tools '.pub-cache'
$env:Path = "$($env:JAVA_HOME)\bin;" + $env:Path
Write-Output ("  GRADLE_USER_HOME = " + $env:GRADLE_USER_HOME)
Write-Output ("  ANDROID_HOME     = " + $env:ANDROID_HOME)

Push-Location $Project
& .\gradlew.bat :app:compileDebugJavaWithJavac --rerun-tasks --offline --console=plain *> $Log
$rc = $LASTEXITCODE
Pop-Location

$out = Get-Content -LiteralPath $Log -Raw -Encoding Unicode
if (-not $out) { $out = Get-Content -LiteralPath $Log -Raw }
$succ = $out -match 'BUILD SUCCESSFUL'
$deny = ([regex]::Matches($out, 'AccessDeniedException|Access is denied')).Count
Check 'gradlew exit code' ($rc -eq 0) ("= " + $rc)
Check 'BUILD SUCCESSFUL' $succ '(FAILURE printed when it failed)'
Check 'AccessDenied count' ($deny -eq 0) ("= " + $deny)
if (-not $succ -or $rc -ne 0) { $fail++ }
if ($deny -ne 0) {
  $fail++
  $hit = [regex]::Matches($out, 'AccessDeniedException: [^\r\n]+') | Select-Object -First 1
  if ($hit) { Write-Output ("  first failing file: " + $hit.Value) }
}
$task = [regex]::Matches($out, '> Task :app:compileDebugJavaWithJavac\b([^\r\n]*)') | Select-Object -Last 1
$suffix = if ($task) { $task.Groups[1].Value } else { '' }
$executed = [bool]$task -and ($suffix -notmatch 'UP-TO-DATE|FROM-CACHE|NO-SOURCE|SKIPPED')
Check 'javac really executed' $executed ("task line: > Task :app:compileDebugJavaWithJavac" + $suffix)
if (-not $executed) {
  Write-Output '  -> UP-TO-DATE means the cache read was never tested; clean intermediates and rerun'
  $fail++
}

Write-Output ''
Write-Output '=== 3. artifact and signature ==='
$apk = Join-Path (Split-Path $Project -Parent) 'build\app\outputs\flutter-apk\app-debug.apk'
if (Test-Path -LiteralPath $apk) {
  $i = Get-Item -LiteralPath $apk
  Write-Output ("  app-debug.apk  {0:N0} bytes  {1}" -f $i.Length, $i.LastWriteTime)
  $as = Join-Path $Sdk 'build-tools\36.0.0\apksigner.bat'
  if (Test-Path -LiteralPath $as) {
    $sig = & $as verify --print-certs $apk 2>&1 | Select-String 'SHA-256 digest' | Select-Object -First 1
    if ($sig) { Write-Output ("  cert: " + ($sig.ToString() -replace '.*digest: ', '')) }
  }
} else {
  Write-Output ("  [WARN] APK not found: " + $apk)
}

Write-Output ''
if ($fail -eq 0) {
  Write-Output '>>> VERDICT: PASS  (javac really ran under the current identity)'
} else {
  Write-Output (">>> VERDICT: FAIL  (" + $fail + " check(s) failed)")
}
