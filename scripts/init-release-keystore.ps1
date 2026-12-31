param(
  [string]$KeystorePath = (Join-Path $env:LOCALAPPDATA 'ylxy-rust-release\ylxy-release.jks'),
  [string]$Alias = 'ylxy-release',
  [int]$ValidityDays = 10000,
  [string]$Dname = 'CN=YLXY Rust Release, OU=OpenSource, O=Personal, L=Yulin, ST=Shaanxi, C=CN'
)

$ErrorActionPreference = 'Stop'

function ConvertFrom-SecureStringPlain([System.Security.SecureString]$SecureValue) {
  $bstr = [System.Runtime.InteropServices.Marshal]::SecureStringToBSTR($SecureValue)
  try {
    return [System.Runtime.InteropServices.Marshal]::PtrToStringBSTR($bstr)
  } finally {
    if ($bstr -ne [IntPtr]::Zero) {
      [System.Runtime.InteropServices.Marshal]::ZeroFreeBSTR($bstr)
    }
  }
}

$rootFull = [System.IO.Path]::GetFullPath((Split-Path -Parent $PSScriptRoot))
$repoPrefix = $rootFull.TrimEnd('\', '/') + [System.IO.Path]::DirectorySeparatorChar
$fullPath = [System.IO.Path]::GetFullPath(
  $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($KeystorePath)
)

if ($fullPath.StartsWith($repoPrefix, [System.StringComparison]::OrdinalIgnoreCase) -or
    $fullPath.Equals($rootFull, [System.StringComparison]::OrdinalIgnoreCase)) {
  throw "Refusing to create release keystore inside repository directory: $fullPath. Choose a location outside '$rootFull' (default: '$env:LOCALAPPDATA\ylxy-rust-release\ylxy-release.jks')."
}

if (Test-Path -LiteralPath $fullPath) {
  throw "Release keystore already exists at '$fullPath'. Refusing to overwrite an existing signing key."
}

if ([string]::IsNullOrWhiteSpace($Alias)) {
  throw "Alias must not be empty."
}

if ($ValidityDays -lt 365) {
  throw "ValidityDays should be at least 365 (got $ValidityDays)."
}

# Dynamically locate keytool.exe (matching scripts/build-android.ps1 conventions)
$toolsDir = if ($env:TOOLS_DIR) { $env:TOOLS_DIR } else { Join-Path $env:USERPROFILE 'tools' }
$keytoolCandidates = @()
if ($env:JAVA_HOME) { $keytoolCandidates += (Join-Path $env:JAVA_HOME 'bin\keytool.exe') }
$keytoolCandidates += (Join-Path $toolsDir 'jdk-17\bin\keytool.exe')
$keytoolCandidates += (Join-Path $env:USERPROFILE 'tools\jdk-17\bin\keytool.exe')

$keytool = $keytoolCandidates | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
if (-not $keytool) {
  $cmd = Get-Command keytool -ErrorAction SilentlyContinue
  if ($cmd) { $keytool = $cmd.Source }
}
if (-not $keytool) {
  throw "keytool.exe not found. Set JAVA_HOME or install JDK 17. Checked: $($keytoolCandidates -join ', ')"
}

$passSecure1 = Read-Host -Prompt 'Enter new release keystore password (min 12 chars)' -AsSecureString
$passSecure2 = Read-Host -Prompt 'Confirm release keystore password' -AsSecureString

$plain1 = $null
$plain2 = $null
try {
  $plain1 = ConvertFrom-SecureStringPlain $passSecure1
  $plain2 = ConvertFrom-SecureStringPlain $passSecure2

  if ([string]::IsNullOrEmpty($plain1) -or $plain1.Length -lt 12) {
    throw "Password must be at least 12 characters long."
  }
  if ($plain1 -cne $plain2) {
    throw "Passwords do not match."
  }

  $parentDir = Split-Path -Parent $fullPath
  if (-not (Test-Path -LiteralPath $parentDir)) {
    New-Item -ItemType Directory -Force -Path $parentDir | Out-Null
  }

  $env:YLXY_INIT_PASS = $plain1
  $global:LASTEXITCODE = 0
  & $keytool -genkeypair `
    -storetype PKCS12 `
    -keystore $fullPath `
    -alias $Alias `
    -keyalg RSA `
    -keysize 4096 `
    -validity $ValidityDays `
    -storepass:env YLXY_INIT_PASS `
    -keypass:env YLXY_INIT_PASS `
    -dname $Dname
  if ($LASTEXITCODE -ne 0) {
    throw "keytool -genkeypair failed with exit code $LASTEXITCODE"
  }

  Write-Host ''
  Write-Host "Release keystore created: $fullPath" -ForegroundColor Green
  Write-Host 'Public certificate metadata:'
  $global:LASTEXITCODE = 0
  $listOut = & $keytool -list -v -keystore $fullPath -alias $Alias -storepass:env YLXY_INIT_PASS
  if ($LASTEXITCODE -ne 0) {
    throw "keytool -list failed with exit code $LASTEXITCODE"
  }
  $listOut | Where-Object {
    $_ -match '^\s*(Alias name:|Creation date:|Entry type:|Owner:|Issuer:|Valid from:|SHA256:)'
  } | ForEach-Object { Write-Host "  $_" }

  Write-Host ''
  Write-Host 'IMPORTANT: Back up this .jks file AND its password to a password manager / offline media right away.' -ForegroundColor Yellow
  Write-Host 'Never commit this file or its password to Git.' -ForegroundColor Yellow
} finally {
  Remove-Item Env:YLXY_INIT_PASS -ErrorAction SilentlyContinue
  $plain1 = $null
  $plain2 = $null
  if ($passSecure1) { $passSecure1.Dispose() }
  if ($passSecure2) { $passSecure2.Dispose() }
}
