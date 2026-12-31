param([Parameter(Mandatory=$true)][string]$ElectronDirectory)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'cargo-target.ps1')
$root = Split-Path -Parent $PSScriptRoot
$electron = Join-Path $ElectronDirectory 'electron.exe'
if ((Get-FileHash -LiteralPath $electron).Hash -ne '6C5E608D5AD6AABC47D95D1FF1769187F511C8D25A3C825EA8C06F47A2063391') { throw 'Electron 45.8.2 checksum mismatch.' }
$tauri = Get-CargoReleaseBinary 'roblox-muse-bridge'
$profile = Join-Path $env:TEMP ('shell-profile-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $profile | Out-Null
$env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $profile 'tauri'
$env:RMB_MEASURE_PROFILE = Join-Path $profile 'electron'
New-Item -ItemType Directory -Path $env:RMB_MEASURE_PROFILE | Out-Null

function Measure-Shell([string]$name, [string]$executable, [string]$arguments, [string]$run) {
  $clock = [Diagnostics.Stopwatch]::StartNew()
  $options = @{FilePath=$executable; PassThru=$true; WorkingDirectory=$root}
  if ($arguments) { $options.ArgumentList = $arguments }
  $app = Start-Process @options
  try {
    do {
      Start-Sleep -Milliseconds 20
      $app.Refresh()
      if ($app.HasExited -or $clock.Elapsed.TotalSeconds -gt 15) { throw 'Window startup failed.' }
    } while (!$app.MainWindowHandle -or $app.MainWindowTitle -ne 'Roblox Muse Bridge')
    $startup = $clock.ElapsedMilliseconds
    Start-Sleep -Seconds 3
    $ids = @($app.Id)
    for ($i=0; $i -lt $ids.Count -and $i -lt 40; $i++) {
      $ids += @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($ids[$i])" -Property ProcessId | ForEach-Object {$_.ProcessId})
    }
    $first = Get-Process -Id $ids
    $cpu = ($first | Measure-Object CPU -Sum).Sum
    Start-Sleep -Seconds 10
    $last = Get-Process -Id $ids
    [pscustomobject]@{
      Shell=$name; Run=$run; WindowMs=$startup; Count=$last.Count
      WorkingSetBytes=($last | Measure-Object WorkingSet64 -Sum).Sum
      PrivateBytes=($last | Measure-Object PrivateMemorySize64 -Sum).Sum
      CpuSeconds=($last | Measure-Object CPU -Sum).Sum-$cpu
      WebViewCount=@($last | Where-Object ProcessName -eq 'msedgewebview2').Count
      ExecutableBytes=(Get-Item -LiteralPath $executable).Length
    }
  } finally {
    if (!$app.HasExited) {
      if (!$app.CloseMainWindow() -or !$app.WaitForExit(10000)) { throw 'Close the test window before continuing.' }
    }
  }
}
Push-Location $root
try {
  foreach ($run in 'fresh-profile','warm') {
    Measure-Shell 'Tauri' $tauri '' $run
    Measure-Shell 'Electron' $electron ('"' + (Join-Path $PSScriptRoot 'measure-shell.cjs') + '"') $run
  }
} finally { Pop-Location }
