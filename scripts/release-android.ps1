param(
  [string]$KeystorePath = (Join-Path $env:LOCALAPPDATA 'ylxy-rust-release\ylxy-release.jks'),
  [string]$Alias = 'ylxy-release',
  [switch]$SeparateKeyPass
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
  throw "Refusing to use a keystore located inside the repository directory: $fullPath. Move it outside '$rootFull' first."
}

if (-not (Test-Path -LiteralPath $fullPath)) {
  throw "Release keystore not found at '$fullPath'. Run 'scripts\init-release-keystore.ps1' first or pass -KeystorePath."
}

if ([string]::IsNullOrWhiteSpace($Alias)) {
  throw "Alias must not be empty."
}

$storePassSecure = Read-Host -Prompt "Enter keystore password for '$Alias'" -AsSecureString
$keyPassSecure = if ($SeparateKeyPass) {
  Read-Host -Prompt "Enter key password for alias '$Alias'" -AsSecureString
} else {
  $null
}

$storePlain = $null
$keyPlain = $null
try {
  $storePlain = ConvertFrom-SecureStringPlain $storePassSecure
  if ([string]::IsNullOrEmpty($storePlain)) {
    throw "Keystore password must not be empty."
  }
  $keyPlain = if ($SeparateKeyPass) {
    ConvertFrom-SecureStringPlain $keyPassSecure
  } else {
    $storePlain
  }
  if ([string]::IsNullOrEmpty($keyPlain)) {
    throw "Key password must not be empty."
  }

  $env:YLXY_KEYSTORE_PATH = $fullPath
  $env:YLXY_KEY_ALIAS = $Alias
  $env:YLXY_KEYSTORE_PASS = $storePlain
  $env:YLXY_KEY_PASS = $keyPlain

  $buildScript = Join-Path $PSScriptRoot 'build-android.ps1'
  $global:LASTEXITCODE = 0
  & $buildScript -SigningMode release
  if ($LASTEXITCODE -ne 0) {
    throw "build-android.ps1 -SigningMode release failed with exit code $LASTEXITCODE"
  }

  $signedApk = Join-Path $rootFull 'ylxy-rust-arm64-release-signed.apk'
  Write-Host ''
  Write-Host "Release APK ready: $signedApk" -ForegroundColor Green
  Write-Host 'NOTE: When switching from a dev-signed APK to a release-signed APK for the first time, uninstall the existing dev app first (signature mismatch prevents in-place upgrade). Subsequent release builds upgrade in place.' -ForegroundColor Yellow
} finally {
  Remove-Item Env:YLXY_KEYSTORE_PATH, Env:YLXY_KEY_ALIAS, Env:YLXY_KEYSTORE_PASS, Env:YLXY_KEY_PASS -ErrorAction SilentlyContinue
  $storePlain = $null
  $keyPlain = $null
  if ($storePassSecure) { $storePassSecure.Dispose() }
  if ($keyPassSecure) { $keyPassSecure.Dispose() }
}
