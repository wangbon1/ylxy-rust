$ErrorActionPreference = 'Stop'

function Invoke-Checked([string]$Label, [scriptblock]$Cmd) {
  $global:LASTEXITCODE = 0
  & $Cmd
  if ($LASTEXITCODE -ne 0) {
    throw "$Label failed with exit code $LASTEXITCODE"
  }
}

$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

Invoke-Checked "version parity check" { & (Join-Path $PSScriptRoot 'version.ps1') -Check }

# Dynamically resolve MinGW bin directory (no hardcoded username)
$mingwCandidates = @()
if ($env:MINGW_BIN) { $mingwCandidates += $env:MINGW_BIN }
if ($env:TOOLS_DIR) { $mingwCandidates += (Join-Path $env:TOOLS_DIR 'mingw64\bin') }
if ($env:USERPROFILE) { $mingwCandidates += (Join-Path $env:USERPROFILE 'tools\mingw64\bin') }

$mingwBin = $mingwCandidates | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $mingwBin) {
  throw "MinGW bin directory not found. Set MINGW_BIN or TOOLS_DIR. Checked: $($mingwCandidates -join ', ')"
}

$gcc = Join-Path $mingwBin 'gcc.exe'
$ar = Join-Path $mingwBin 'ar.exe'
if (-not (Test-Path $gcc)) { throw "Required tool not found: $gcc" }
if (-not (Test-Path $ar)) { throw "Required tool not found: $ar" }

$env:CC_x86_64_pc_windows_gnu = $gcc
$env:AR_x86_64_pc_windows_gnu = $ar
$env:PATH = "$env:USERPROFILE\.cargo\bin;$mingwBin;$env:PATH"

# Stop running app and delete any previous binary so stale artifacts cannot masquerade as success
Stop-Process -Name 'ylxy-app' -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 300

$exePath = Join-Path $root 'target\release\ylxy-app.exe'
if (Test-Path $exePath) {
  Remove-Item -Force $exePath
}

Write-Host "[1/3] Building Vue 3 frontend..."
Invoke-Checked "frontend build" { pnpm --dir apps/web build }

Write-Host "[2/3] Running Rust tests..."
Invoke-Checked "cargo test" { cargo test -p ylxy-core }

Write-Host "[3/3] Building Windows Release ylxy-app.exe (with custom-protocol + DPAPI)..."
Invoke-Checked "cargo build release" { cargo build -p ylxy-app --release --features custom-protocol }

if (-not (Test-Path $exePath)) {
  throw "Expected build output not found: $exePath"
}

$exe = Get-Item $exePath
$hash = (Get-FileHash -Algorithm SHA256 $exe.FullName).Hash
Write-Host ("DONE: {0}" -f $exe.FullName)
Write-Host ("  Version: ProductVersion={0}, FileVersion={1}" -f $exe.VersionInfo.ProductVersion, $exe.VersionInfo.FileVersion)
Write-Host ("  Size:    {0} bytes ({1:N2} MiB)" -f $exe.Length, ($exe.Length / 1MB))
Write-Host ("  Updated: {0:yyyy-MM-dd HH:mm:ss zzz}" -f $exe.LastWriteTime)
Write-Host ("  SHA-256: {0}" -f $hash)
