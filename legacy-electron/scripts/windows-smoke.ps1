# Windows PowerShell 5.1. Tests native helper with a disposable process tree.
# Run from source root AFTER npm run start or node scripts/build-helper.js.
$ErrorActionPreference = 'Stop'
$helper = Join-Path $PSScriptRoot '..\native\JobRunner.exe'
if (!(Test-Path $helper)) { throw 'Build JobRunner first.' }
$node = (Get-Command node.exe -ErrorAction Stop).Source
$psi = New-Object System.Diagnostics.ProcessStartInfo
$psi.FileName = (Resolve-Path $helper).Path
$psi.UseShellExecute = $false
$psi.CreateNoWindow = $true
$psi.RedirectStandardInput = $true
$psi.RedirectStandardOutput = $true
$psi.RedirectStandardError = $true
# Child launches a grandchild and emits its ID. No Roblox or port touched.
$fixture = (Resolve-Path (Join-Path $PSScriptRoot 'job-fixture.cjs')).Path
$psi.EnvironmentVariables['RMB_JOB_EXE'] = $node
$psi.EnvironmentVariables['RMB_JOB_CMD'] = '"' + $node + '" "' + $fixture + '"'
$p = [System.Diagnostics.Process]::Start($psi)
$ids = @()
try {
  $read = $p.StandardOutput.ReadLineAsync()
  if (!$read.Wait(10000)) { throw 'Fixture did not start in 10 seconds.' }
  $ids = @($read.Result.Split(',') | ForEach-Object { [int]$_ })
  if ($ids.Count -ne 2) { throw 'Expected root and descendant PID.' }
  foreach ($id in $ids) { if (!(Get-Process -Id $id -ErrorAction SilentlyContinue)) { throw "Fixture PID $id not running." } }
  $p.StandardInput.Close()
  if (!$p.WaitForExit(10000)) { throw 'JobRunner did not exit.' }
  Start-Sleep -Milliseconds 500
  foreach ($id in $ids) { if (Get-Process -Id $id -ErrorAction SilentlyContinue) { throw "Fixture PID $id still running." } }
  Write-Host 'PASS: JobRunner stdin-EOF cleanup of child and grandchild.'
} finally {
  if (!$p.HasExited) { $p.Kill(); $p.WaitForExit() }
  $p.Dispose()
}
