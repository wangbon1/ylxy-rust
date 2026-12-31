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

# Bundle portable ZIP including WebView2Loader.dll and any non-system MinGW runtime DLLs
$cargoText = Get-Content -Raw -Encoding UTF8 -LiteralPath (Join-Path $root 'Cargo.toml')
if ($cargoText -notmatch '(?ms)^\[workspace\.package\].*?^version\s*=\s*"([^"]+)"') {
  throw "Could not parse workspace version from Cargo.toml"
}
$ver = $Matches[1]

$webview2Dll = Join-Path $root 'target\release\WebView2Loader.dll'
if (-not (Test-Path -LiteralPath $webview2Dll)) {
  throw "Required runtime DLL not found: $webview2Dll"
}

$bundleDir = Join-Path $root "target\release\ylxy-rust-v$ver-windows-x64-portable"
$zipPath = Join-Path $root "ylxy-rust-v$ver-windows-x64-portable.zip"
if (Test-Path -LiteralPath $bundleDir) { Remove-Item -Recurse -Force -LiteralPath $bundleDir }
if (Test-Path -LiteralPath $zipPath) { Remove-Item -Force -LiteralPath $zipPath }
New-Item -ItemType Directory -Force -Path $bundleDir | Out-Null

Copy-Item -LiteralPath $exePath -Destination (Join-Path $bundleDir 'ylxy-app.exe') -Force
Copy-Item -LiteralPath $webview2Dll -Destination (Join-Path $bundleDir 'WebView2Loader.dll') -Force

# Detect and copy any MinGW runtime DLLs imported directly by ylxy-app.exe
$bundledDlls = @('WebView2Loader.dll')
$objdump = Join-Path $mingwBin 'objdump.exe'
if (Test-Path -LiteralPath $objdump) {
  $imports = & $objdump -p $exePath | Select-String 'DLL Name:\s*(.+)$'
  foreach ($line in $imports) {
    $dllName = $line.Matches[0].Groups[1].Value.Trim()
    if (-not $dllName) { continue }
    $srcDll = Join-Path $mingwBin $dllName
    if ((Test-Path -LiteralPath $srcDll) -and ($bundledDlls -notcontains $dllName)) {
      Copy-Item -LiteralPath $srcDll -Destination (Join-Path $bundleDir $dllName) -Force
      $bundledDlls += $dllName
    }
  }
}

$readmeText = @"
智慧榆苑轻享 (ylxy-rust) v$ver - Windows x64 绿色便携版

运行说明：
1. 请将本压缩包完整解压到任意目录后，双击运行 ylxy-app.exe。
2. 切勿只单独复制 ylxy-app.exe（需与同目录的 WebView2Loader.dll 等文件放在一起）。
3. 若系统提示缺少 Microsoft Edge WebView2 Runtime，请安装 Evergreen WebView2 Runtime：
   https://developer.microsoft.com/microsoft-edge/webview2/

包含运行时 DLL：$($bundledDlls -join ', ')
"@
$utf8Bom = [System.Text.UTF8Encoding]::new($true)
[System.IO.File]::WriteAllText((Join-Path $bundleDir 'README-Windows.txt'), $readmeText, $utf8Bom)

Compress-Archive -Path "$bundleDir\*" -DestinationPath $zipPath -CompressionLevel Optimal
$zipItem = Get-Item -LiteralPath $zipPath
$zipHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $zipItem.FullName).Hash
Write-Host ("PORTABLE ZIP: {0}" -f $zipItem.FullName)
Write-Host ("  Contents: ylxy-app.exe, $($bundledDlls -join ', '), README-Windows.txt")
Write-Host ("  Size:     {0} bytes ({1:N2} MiB)" -f $zipItem.Length, ($zipItem.Length / 1MB))
Write-Host ("  SHA-256:  {0}" -f $zipHash)
