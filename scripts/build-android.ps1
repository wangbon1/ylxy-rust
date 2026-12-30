param(
  [ValidateSet('dev', 'release')]
  [string]$SigningMode = 'dev'
)

$ErrorActionPreference = 'Stop'

function Invoke-Checked([string]$Label, [scriptblock]$Cmd) {
  $global:LASTEXITCODE = 0
  & $Cmd
  if ($LASTEXITCODE -ne 0) {
    throw "$Label failed with exit code $LASTEXITCODE"
  }
}

function Get-LatestVersionDir([string]$ParentDir, [string]$Label) {
  if (-not (Test-Path $ParentDir)) {
    throw "$Label directory not found: $ParentDir"
  }
  $dirs = Get-ChildItem -Path $ParentDir -Directory -ErrorAction Stop
  if (-not $dirs) {
    throw "No version folders found under $ParentDir"
  }
  $latest = $dirs | Sort-Object -Descending {
    $v = $null
    if ([version]::TryParse($_.Name, [ref]$v)) { $v } else { [version]'0.0.0' }
  }, Name | Select-Object -First 1
  return $latest.FullName
}

function Write-ArtifactInfo([string]$Label, [string]$Path) {
  $item = Get-Item -LiteralPath $Path
  $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $item.FullName).Hash
  Write-Host ("{0}: {1}" -f $Label, $item.FullName)
  Write-Host ("  Size:    {0} bytes ({1:N2} MiB)" -f $item.Length, ($item.Length / 1MB))
  Write-Host ("  Updated: {0:yyyy-MM-dd HH:mm:ss zzz}" -f $item.LastWriteTime)
  Write-Host ("  SHA-256: {0}" -f $hash)
}

$root = Split-Path -Parent $PSScriptRoot

Invoke-Checked "version sync" { & (Join-Path $PSScriptRoot 'version.ps1') -Sync }
Invoke-Checked "version parity check" { & (Join-Path $PSScriptRoot 'version.ps1') -Check -RequireAndroidGenerated }

# Dynamically resolve toolchain directories (no hardcoded username)
$toolsDir = if ($env:TOOLS_DIR) { $env:TOOLS_DIR } else { Join-Path $env:USERPROFILE 'tools' }
$javaHome = if ($env:JAVA_HOME) { $env:JAVA_HOME } else { Join-Path $toolsDir 'jdk-17' }
$sdkDir = if ($env:ANDROID_HOME) {
  $env:ANDROID_HOME
} elseif ($env:ANDROID_SDK_ROOT) {
  $env:ANDROID_SDK_ROOT
} else {
  Join-Path $env:LOCALAPPDATA 'Android\Sdk'
}
$ndkDir = if ($env:NDK_HOME) { $env:NDK_HOME } else { Get-LatestVersionDir (Join-Path $sdkDir 'ndk') 'Android NDK' }
$bt = Get-LatestVersionDir (Join-Path $sdkDir 'build-tools') 'Android build-tools'
$mingwBin = if ($env:MINGW_BIN) { $env:MINGW_BIN } else { Join-Path $toolsDir 'mingw64\bin' }

foreach ($check in @(
  @{ Name = 'JAVA_HOME'; Path = $javaHome },
  @{ Name = 'ANDROID_HOME'; Path = $sdkDir },
  @{ Name = 'NDK_HOME'; Path = $ndkDir },
  @{ Name = 'Android build-tools'; Path = $bt },
  @{ Name = 'MinGW bin'; Path = $mingwBin }
)) {
  if (-not (Test-Path $check.Path)) {
    throw "$($check.Name) not found: $($check.Path)"
  }
}

$keytool = Join-Path $javaHome 'bin\keytool.exe'
$zipalign = Join-Path $bt 'zipalign.exe'
$apksigner = Join-Path $bt 'apksigner.bat'
$clang = Join-Path $ndkDir 'toolchains\llvm\prebuilt\windows-x86_64\bin\aarch64-linux-android24-clang.cmd'
$llvmAr = Join-Path $ndkDir 'toolchains\llvm\prebuilt\windows-x86_64\bin\llvm-ar.exe'

foreach ($tool in @($keytool, $zipalign, $apksigner, $clang, $llvmAr)) {
  if (-not (Test-Path $tool)) {
    throw "Required tool not found: $tool"
  }
}

# Ensure minimal binutils shim exists (dlltool + as + runtime DLLs only; do NOT put mingw64\bin on PATH)
$shim = Join-Path $toolsDir 'binutils-shim'
New-Item -ItemType Directory -Force -Path $shim | Out-Null
foreach ($f in @('dlltool.exe', 'as.exe', 'libiconv-2.dll', 'libintl-8.dll', 'libgcc_s_seh-1.dll', 'libwinpthread-1.dll', 'libzstd.dll', 'zlib1.dll')) {
  $src = Join-Path $mingwBin $f
  if (Test-Path $src) {
    Copy-Item -LiteralPath $src -Destination (Join-Path $shim $f) -Force
  }
}

# Keep existing PATH entries except mingw64\bin so host proc-macros use Rust self-contained CRT
$normalizedMingw = $mingwBin.TrimEnd('\').ToLowerInvariant()
$filteredPath = ($env:PATH -split ';') | Where-Object {
  $_ -and ($_.TrimEnd('\').ToLowerInvariant() -ne $normalizedMingw) -and ($_.ToLowerInvariant() -notmatch '\\mingw64\\bin\\?$')
}
$env:PATH = (@(
  "$env:USERPROFILE\.cargo\bin",
  $shim,
  (Join-Path $javaHome 'bin'),
  (Join-Path $sdkDir 'platform-tools'),
  "$env:USERPROFILE\.local\bin"
) + $filteredPath) -join ';'

$env:JAVA_HOME = $javaHome
$env:ANDROID_HOME = $sdkDir
$env:NDK_HOME = $ndkDir
$env:CC_aarch64_linux_android = $clang
$env:AR_aarch64_linux_android = $llvmAr
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = $clang
Remove-Item Env:HTTP_PROXY, Env:HTTPS_PROXY, Env:ALL_PROXY, Env:http_proxy, Env:https_proxy, Env:all_proxy, Env:RUSTFLAGS, Env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS -ErrorAction SilentlyContinue

$targetSo = Join-Path $root 'target\aarch64-linux-android\release\libylxy_app_lib.so'
$jniSo = Join-Path $root 'src-tauri\gen\android\app\src\main\jniLibs\arm64-v8a\libylxy_app_lib.so'
$unsignedApk = Join-Path $root 'src-tauri\gen\android\app\build\outputs\apk\arm64\release\app-arm64-release-unsigned.apk'
$alignedApk = Join-Path $root 'ylxy-rust-arm64-aligned.apk'
$signedApk = if ($SigningMode -eq 'release') {
  Join-Path $root 'ylxy-rust-arm64-release-signed.apk'
} else {
  Join-Path $root 'ylxy-rust-arm64-dev-signed.apk'
}

# Validate release signing inputs early before running long builds
if ($SigningMode -eq 'release') {
  $requiredVars = @('YLXY_KEYSTORE_PATH', 'YLXY_KEYSTORE_PASS', 'YLXY_KEY_ALIAS', 'YLXY_KEY_PASS')
  $missingVars = $requiredVars | Where-Object { [string]::IsNullOrEmpty((Get-Item "Env:$_" -ErrorAction SilentlyContinue).Value) }
  if ($missingVars) {
    throw "Release signing requires environment variable(s): $($missingVars -join ', ')"
  }
  if (-not (Test-Path -LiteralPath $env:YLXY_KEYSTORE_PATH)) {
    throw "Release keystore not found at YLXY_KEYSTORE_PATH: $($env:YLXY_KEYSTORE_PATH)"
  }
}

# Clean stale artifacts before building so old outputs can never masquerade as success
foreach ($stale in @($targetSo, $jniSo, $unsignedApk, $alignedApk, $signedApk)) {
  if (Test-Path -LiteralPath $stale) {
    Remove-Item -Force -LiteralPath $stale
  }
}

Set-Location $root

Write-Host "[1/4] Building Vue 3 frontend..."
Invoke-Checked "frontend build" { pnpm --dir apps/web build }

Write-Host "[2/4] Cross-compiling libylxy_app_lib.so (aarch64-linux-android, release + custom-protocol)..."
Invoke-Checked "cargo build android" {
  cargo build --package ylxy-app --manifest-path "$root\src-tauri\Cargo.toml" --target aarch64-linux-android --features custom-protocol --lib --release
}
if (-not (Test-Path -LiteralPath $targetSo)) {
  throw "Expected native library not found after build: $targetSo"
}
New-Item -ItemType Directory -Force -Path (Split-Path -Parent $jniSo) | Out-Null
Copy-Item -LiteralPath $targetSo -Destination $jniSo -Force

Write-Host "[3/4] Assembling arm64 Release APK via Gradle..."
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$lockPath = Join-Path $root 'Cargo.lock'
$tauriVer = $null
if (Test-Path -LiteralPath $lockPath) {
  $lockText = Get-Content -Raw -LiteralPath $lockPath
  if ($lockText -match '(?ms)\[\[package\]\]\s+name = "tauri"\s+version = "([^"]+)"') {
    $tauriVer = $matches[1]
  }
}
$registrySrc = Join-Path $cargoHome 'registry\src'
$tauriAndroidDir = $null
if (Test-Path -LiteralPath $registrySrc) {
  $pattern = if ($tauriVer) { "tauri-$tauriVer" } else { 'tauri-*' }
  $tauriAndroidDir = Get-ChildItem -Path $registrySrc -Directory -ErrorAction SilentlyContinue |
    ForEach-Object { Get-ChildItem -Path $_.FullName -Directory -Filter $pattern -ErrorAction SilentlyContinue } |
    ForEach-Object { Join-Path $_.FullName 'mobile\android' } |
    Where-Object { Test-Path -LiteralPath $_ } |
    Sort-Object -Descending |
    Select-Object -First 1
}
if (-not $tauriAndroidDir) {
  throw "Could not locate tauri mobile/android under '$registrySrc' (matched version: '$tauriVer'). Run 'cargo fetch' first."
}
$tauriSettingsPath = Join-Path $root 'src-tauri\gen\android\tauri.settings.gradle'
$escapedDir = $tauriAndroidDir.Replace('\', '\\')
$settingsContent = @(
  '// AUTO-GENERATED by scripts/build-android.ps1 - do not commit'
  "include ':tauri-android'"
  "project(':tauri-android').projectDir = new File(`"$escapedDir`")"
) -join "`n"
Set-Content -LiteralPath $tauriSettingsPath -Value "$settingsContent`n" -Encoding UTF8

Push-Location (Join-Path $root 'src-tauri\gen\android')
try {
  Invoke-Checked "gradle assembleArm64Release" {
    .\gradlew.bat :app:assembleArm64Release -x :app:rustBuildArm64Release --no-daemon
  }
} finally {
  Pop-Location
}
if (-not (Test-Path -LiteralPath $unsignedApk)) {
  throw "Expected unsigned APK not found after Gradle build: $unsignedApk"
}

Write-Host "[4/4] Zipaligning & Signing APK (mode: $SigningMode)..."
try {
  $ks = $null
  $alias = $null
  $ksPassArg = $null
  $keyPassArg = $null

  if ($SigningMode -eq 'dev') {
    Add-Type -AssemblyName System.Security
    $devDir = Join-Path $env:LOCALAPPDATA 'ylxy-rust-dev'
    New-Item -ItemType Directory -Force -Path $devDir | Out-Null
    $ks = Join-Path $devDir 'dev-only.keystore'
    $passFile = Join-Path $devDir 'dev-only.pass.dpapi'
    $alias = 'ylxy-dev'

    if ((Test-Path -LiteralPath $ks) -and -not (Test-Path -LiteralPath $passFile)) {
      throw "Dev keystore exists at '$ks' without DPAPI password file '$passFile'. Remove the orphaned keystore to regenerate."
    }

    if (-not (Test-Path -LiteralPath $passFile)) {
      $rand = New-Object byte[] 24
      $rng = [System.Security.Cryptography.RandomNumberGenerator]::Create()
      try { $rng.GetBytes($rand) } finally { $rng.Dispose() }
      $plainPass = [Convert]::ToBase64String($rand)
      $plainBytes = [System.Text.Encoding]::UTF8.GetBytes($plainPass)
      $encBytes = [System.Security.Cryptography.ProtectedData]::Protect(
        $plainBytes,
        $null,
        [System.Security.Cryptography.DataProtectionScope]::CurrentUser
      )
      [System.IO.File]::WriteAllBytes($passFile, $encBytes)
      $env:YLXY_SIGN_PASS = $plainPass
    } else {
      $encBytes = [System.IO.File]::ReadAllBytes($passFile)
      $plainBytes = [System.Security.Cryptography.ProtectedData]::Unprotect(
        $encBytes,
        $null,
        [System.Security.Cryptography.DataProtectionScope]::CurrentUser
      )
      $env:YLXY_SIGN_PASS = [System.Text.Encoding]::UTF8.GetString($plainBytes)
    }

    if (-not (Test-Path -LiteralPath $ks)) {
      Invoke-Checked "keytool genkeypair" {
        & $keytool -genkeypair -keystore $ks -alias $alias -keyalg RSA -keysize 2048 -validity 10000 -storepass:env YLXY_SIGN_PASS -keypass:env YLXY_SIGN_PASS -dname "CN=YLXY Rust Dev,O=Personal,C=CN"
      }
    }

    $ksPassArg = 'env:YLXY_SIGN_PASS'
    $keyPassArg = 'env:YLXY_SIGN_PASS'
  } else {
    $ks = $env:YLXY_KEYSTORE_PATH
    $alias = $env:YLXY_KEY_ALIAS
    $ksPassArg = 'env:YLXY_KEYSTORE_PASS'
    $keyPassArg = 'env:YLXY_KEY_PASS'
  }

  Invoke-Checked "zipalign" {
    & $zipalign -p -f 4 $unsignedApk $alignedApk
  }
  Invoke-Checked "apksigner sign" {
    & $apksigner sign --ks $ks --ks-key-alias $alias --ks-pass $ksPassArg --key-pass $keyPassArg --out $signedApk $alignedApk
  }
  $verifyOut = $null
  Invoke-Checked "apksigner verify" {
    $script:verifyOut = & $apksigner verify --print-certs $signedApk
  }
  $verifyOut | Select-Object -First 2

  $aapt2 = Join-Path $bt 'aapt2.exe'
  if (-not (Test-Path -LiteralPath $aapt2)) {
    throw "Required tool not found: $aapt2"
  }
  $cargoText = Get-Content -Raw -Encoding UTF8 -LiteralPath (Join-Path $root 'Cargo.toml')
  if ($cargoText -notmatch '(?ms)^\[workspace\.package\].*?^version\s*=\s*"(\d+)\.(\d+)\.(\d+)"') {
    throw "Could not parse workspace SemVer version from Cargo.toml"
  }
  $expectedVer = "$($Matches[1]).$($Matches[2]).$($Matches[3])"
  $expectedCode = ([int64]$Matches[1] * 1000000) + ([int64]$Matches[2] * 1000) + [int64]$Matches[3]
  $badging = $null
  Invoke-Checked "aapt2 dump badging" {
    $script:badging = & $aapt2 dump badging $signedApk
  }
  $pkgLine = $badging | Where-Object { $_ -like 'package:*' } | Select-Object -First 1
  if (-not $pkgLine -or $pkgLine -notmatch "versionCode='([^']+)'" ) {
    throw "Could not read versionCode from APK badging: $pkgLine"
  }
  $apkCode = $Matches[1]
  if ($pkgLine -notmatch "versionName='([^']+)'") {
    throw "Could not read versionName from APK badging: $pkgLine"
  }
  $apkVer = $Matches[1]
  Write-Host "APK manifest version: versionName=$apkVer, versionCode=$apkCode"
  if ($apkVer -ne $expectedVer -or [int64]$apkCode -ne $expectedCode) {
    throw "APK version mismatch! Expected versionName=$expectedVer, versionCode=$expectedCode; got versionName=$apkVer, versionCode=$apkCode"
  }
} finally {
  Remove-Item Env:YLXY_SIGN_PASS -ErrorAction SilentlyContinue
  Remove-Item -Force -LiteralPath $alignedApk -ErrorAction SilentlyContinue
}

if (-not (Test-Path -LiteralPath $signedApk)) {
  throw "Expected signed APK not found: $signedApk"
}

Write-ArtifactInfo 'Unsigned APK' $unsignedApk
Write-ArtifactInfo 'Signed APK  ' $signedApk
