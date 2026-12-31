function Get-CargoReleaseBinary([string]$Name) {
  $json = & cargo.exe metadata --locked --no-deps --format-version 1
  if ($LASTEXITCODE -ne 0) { throw 'Cargo metadata failed.' }
  $target = ($json | ConvertFrom-Json).target_directory
  if (!$target -or ![IO.Path]::IsPathRooted($target)) { throw 'Invalid Cargo target directory.' }
  $binary = Join-Path $target "release\$Name.exe"
  if (!(Test-Path -LiteralPath $binary -PathType Leaf)) { throw "Release binary missing: $Name.exe" }
  return $binary
}
