# Requires Windows PowerShell 5.1+ and prebuilt diagnostic binary.
# Do not run without the owner's consent or against someone else's endpoint.
# This uses only initialize, initialized, tools/list, and optional session close.
$ErrorActionPreference = 'Stop'
if ($env:OS -ne 'Windows_NT') { throw 'Windows required.' }
$root = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot 'cargo-target.ps1')
Push-Location $root
try {
  $probe = Get-CargoReleaseBinary 'probe'
  Write-Host 'Only inspect an owner-approved test bridge. Do not stop a production bridge.'
  if ((Read-Host 'Type CHECK to continue') -ne 'CHECK') { return }
  $endpoint = Read-Host 'Current local or verified test tunnel MCP URL'
  $endpoint | node.exe scripts/diagnose-network.cjs
  if ($LASTEXITCODE -ne 0) { Write-Warning 'Network diagnostic did not pass. HTTP probe may still provide evidence.' }
  $secret = Read-Host 'Bearer token (hidden; do not share it)' -AsSecureString
  $bstr = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($secret)
  try {
    $token = [Runtime.InteropServices.Marshal]::PtrToStringBSTR($bstr)
    $payload = @{endpoint=$endpoint;token=$token} | ConvertTo-Json -Compress
    $payload | & $probe
    $probeExit = $LASTEXITCODE
  } finally {
    [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($bstr)
    Remove-Variable -Name token,payload,secret,endpoint -ErrorAction SilentlyContinue
  }
  if ($probeExit -ne 0) { throw 'Diagnostic did not verify the endpoint. Send only structured event codes to support.' }
} finally { Pop-Location }
