param([switch]$LaunchUi)
$ErrorActionPreference = 'Stop'
if ($env:OS -ne 'Windows_NT') { throw 'Windows required, not WSL.' }
$root = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot 'cargo-target.ps1')
Push-Location $root
function Run([string]$exe, [string[]]$arguments) {
  & $exe @arguments
  if ($LASTEXITCODE -ne 0) { throw ('Command failed: ' + $exe) }
}
try {
  Write-Host 'Running local synthetic MCP and disposable owned-process-tree fixture checks (stop/crash), plus development build. No Roblox/tunnel launch.'
  Write-Host ('Windows build ' + [Environment]::OSVersion.Version.Build + '; x64 OS ' + [Environment]::Is64BitOperatingSystem)
  Run rustc.exe @('--version')
  Run cargo.exe @('--version')
  Run node.exe @('--version')
  Run npm.cmd @('--version')
  Run npm.cmd @('ci','--ignore-scripts','--no-audit','--no-fund')
  Run npm.cmd @('run','build')
  Run npm.cmd @('test')
  Run cargo.exe @('fmt','--all','--','--check')
  Run cargo.exe @('clippy','--locked','-p','bridge-core','--all-targets','--','-D','warnings')
  Run cargo.exe @('test','--locked','-p','bridge-core')
  Run cargo.exe @('build','--locked','--release','-p','bridge-core','--bin','probe')
  Run cargo.exe @('build','--locked','--release','-p','roblox-muse-bridge')
  $exe = Get-CargoReleaseBinary 'roblox-muse-bridge'
  $hash = Get-FileHash -Algorithm SHA256 -LiteralPath $exe
  Write-Host ('Unsigned development shell SHA256: ' + $hash.Hash)
  Write-Host 'PASS: Windows build and local fixture checks. Manual GUI and live Studio validation are separate checks.'
  if ($LaunchUi) { Start-Process -FilePath $exe }
} finally { Pop-Location }
