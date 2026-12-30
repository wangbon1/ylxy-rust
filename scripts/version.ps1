param(
  [switch]$Check,
  [string]$Set
)

$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$utf8NoBom = [System.Text.UTF8Encoding]::new($false)

$cargoTomlPath = Join-Path $root 'Cargo.toml'
$tauriConfPath = Join-Path $root 'src-tauri\tauri.conf.json'
$rootPkgPath = Join-Path $root 'package.json'
$webPkgPath = Join-Path $root 'apps\web\package.json'
$androidPropsPath = Join-Path $root 'src-tauri\gen\android\app\tauri.properties'

function Compute-VersionCode([string]$Version) {
  if ($Version -notmatch '^(\d+)\.(\d+)\.(\d+)$') {
    throw "Invalid SemVer version '$Version'. Expected format: MAJOR.MINOR.PATCH (e.g. 0.2.0)"
  }
  $major = [int64]$Matches[1]
  $minor = [int64]$Matches[2]
  $patch = [int64]$Matches[3]
  if ($minor -ge 1000 -or $patch -ge 1000) {
    throw "MINOR and PATCH must be < 1000 for versionCode formula (got $Version)"
  }
  return ($major * 1000000) + ($minor * 1000) + $patch
}

function Read-AllVersions {
  $cargoText = [System.IO.File]::ReadAllText($cargoTomlPath, $utf8NoBom)
  if ($cargoText -notmatch '(?ms)^\[workspace\.package\].*?^version\s*=\s*"([^"]+)"') {
    throw "Could not find [workspace.package] version in $cargoTomlPath"
  }
  $cargoVer = $Matches[1]

  $tauriVer = (Get-Content -Raw -Encoding UTF8 -LiteralPath $tauriConfPath | ConvertFrom-Json).version
  $rootPkgVer = (Get-Content -Raw -Encoding UTF8 -LiteralPath $rootPkgPath | ConvertFrom-Json).version
  $webPkgVer = (Get-Content -Raw -Encoding UTF8 -LiteralPath $webPkgPath | ConvertFrom-Json).version

  $propsText = [System.IO.File]::ReadAllText($androidPropsPath, $utf8NoBom)
  if ($propsText -notmatch '(?m)^tauri\.android\.versionName=(.+?)\r?$') {
    throw "Could not find tauri.android.versionName in $androidPropsPath"
  }
  $androidVer = $Matches[1].Trim()
  if ($propsText -notmatch '(?m)^tauri\.android\.versionCode=(\d+)\r?$') {
    throw "Could not find tauri.android.versionCode in $androidPropsPath"
  }
  $androidCode = [int64]$Matches[1]

  return [ordered]@{
    'Cargo.toml' = $cargoVer
    'src-tauri/tauri.conf.json' = $tauriVer
    'package.json' = $rootPkgVer
    'apps/web/package.json' = $webPkgVer
    'tauri.properties (versionName)' = $androidVer
    'tauri.properties (versionCode)' = $androidCode
  }
}

function Invoke-VersionCheck {
  $info = Read-AllVersions
  $expected = $info['Cargo.toml']
  $mismatches = @()

  foreach ($key in @('src-tauri/tauri.conf.json', 'package.json', 'apps/web/package.json', 'tauri.properties (versionName)')) {
    if ($info[$key] -ne $expected) {
      $mismatches += "$key = '$($info[$key])' (expected '$expected')"
    }
  }

  $expectedCode = $null
  try {
    $expectedCode = Compute-VersionCode $expected
    if ($info['tauri.properties (versionCode)'] -ne $expectedCode) {
      $mismatches += "tauri.properties (versionCode) = $($info['tauri.properties (versionCode)']) (expected $expectedCode)"
    }
  } catch {
    $mismatches += $_.Exception.Message
  }

  Write-Host "Version status:"
  foreach ($entry in $info.GetEnumerator()) {
    Write-Host ("  {0,-32} {1}" -f $entry.Key, $entry.Value)
  }

  if ($mismatches.Count -gt 0) {
    Write-Error ("Version parity check FAILED:`n  - " + ($mismatches -join "`n  - ")) -ErrorAction Continue
    exit 1
  }

  Write-Host "OK: all 5 version files match $expected (versionCode=$expectedCode)"
  exit 0
}

function Update-JsonVersion([string]$Path, [string]$NewVersion) {
  $text = [System.IO.File]::ReadAllText($Path, $utf8NoBom)
  $regex = [regex]'(?m)(^\s*"version"\s*:\s*")([^"]+)(")'
  $match = $regex.Match($text)
  if (-not $match.Success) {
    throw "Could not find `"version`" field in $Path"
  }
  $updated = $regex.Replace($text, { param($m) "$($m.Groups[1].Value)$NewVersion$($m.Groups[3].Value)" }, 1)
  [System.IO.File]::WriteAllText($Path, $updated, $utf8NoBom)
}

if ($Set) {
  $newVersion = $Set.Trim()
  $newCode = Compute-VersionCode $newVersion

  # 1. Cargo.toml ([workspace.package] version)
  $cargoText = [System.IO.File]::ReadAllText($cargoTomlPath, $utf8NoBom)
  $cargoRegex = [regex]'(?ms)(^\[workspace\.package\].*?^version\s*=\s*")([^"]+)(")'
  if (-not $cargoRegex.IsMatch($cargoText)) {
    throw "Could not update [workspace.package] version in $cargoTomlPath"
  }
  $cargoUpdated = $cargoRegex.Replace($cargoText, { param($m) "$($m.Groups[1].Value)$newVersion$($m.Groups[3].Value)" }, 1)
  [System.IO.File]::WriteAllText($cargoTomlPath, $cargoUpdated, $utf8NoBom)

  # 2-4. JSON files
  Update-JsonVersion $tauriConfPath $newVersion
  Update-JsonVersion $rootPkgPath $newVersion
  Update-JsonVersion $webPkgPath $newVersion

  # 5. Android tauri.properties
  $propsText = [System.IO.File]::ReadAllText($androidPropsPath, $utf8NoBom)
  $propsText = [regex]::Replace($propsText, '(?m)^tauri\.android\.versionName=.*?\r?$', "tauri.android.versionName=$newVersion")
  $propsText = [regex]::Replace($propsText, '(?m)^tauri\.android\.versionCode=.*?\r?$', "tauri.android.versionCode=$newCode")
  [System.IO.File]::WriteAllText($androidPropsPath, $propsText, $utf8NoBom)

  Write-Host "Updated all 5 version files to $newVersion (versionCode=$newCode)."
  Invoke-VersionCheck
} else {
  Invoke-VersionCheck
}
