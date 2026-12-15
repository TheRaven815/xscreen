param(
    [Parameter(Mandatory)]
    [string]$Version,
    [Parameter(Mandatory)]
    [string]$SourceExe,
    [string]$OutputDir = 'dist/release',
    [string]$OutputBase = 'xscreen-windows-x64-setup'
)

$ErrorActionPreference = 'Stop'

if ($Version -cnotmatch '^(?:0|[1-9][0-9]{0,4})\.(?:0|[1-9][0-9]{0,4})\.(?:0|[1-9][0-9]{0,4})$') {
    throw "Expected semantic version MAJOR.MINOR.PATCH, got '$Version'."
}

$root = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$iss = Join-Path $root 'installer/xscreen.iss'
$resolvedSource = (Resolve-Path -LiteralPath $SourceExe).Path
$resolvedOutput = if ([IO.Path]::IsPathRooted($OutputDir)) {
    $OutputDir
} else {
    Join-Path $root $OutputDir
}
New-Item -ItemType Directory -Path $resolvedOutput -Force | Out-Null

$iscc = $null
$cmd = Get-Command iscc -ErrorAction SilentlyContinue
if ($cmd) {
    $iscc = $cmd.Source
} else {
    foreach ($candidate in @(
        'C:\Program Files (x86)\Inno Setup 6\ISCC.exe',
        'C:\Program Files\Inno Setup 6\ISCC.exe'
    )) {
        if (Test-Path -LiteralPath $candidate) {
            $iscc = $candidate
            break
        }
    }
}

if (-not $iscc) {
    throw 'Inno Setup 6 (ISCC.exe) was not found. Install Inno Setup 6 or add ISCC.exe to PATH.'
}

& $iscc `
    "/DAppVersion=$Version" `
    "/DSourceExe=$resolvedSource" `
    "/DOutputDirPath=$resolvedOutput" `
    "/DOutputBase=$OutputBase" `
    $iss

if ($LASTEXITCODE -ne 0) {
    exit $LASTEXITCODE
}

$setupPath = Join-Path $resolvedOutput "$OutputBase.exe"
if (-not (Test-Path -LiteralPath $setupPath)) {
    throw "Expected installer output was not created: $setupPath"
}

$setupInfo = (Get-Item -LiteralPath $setupPath).VersionInfo
$productVersion = if ($null -ne $setupInfo.ProductVersion) {
    $setupInfo.ProductVersion.Trim()
} else {
    ''
}
if ($productVersion -cne $Version) {
    throw "Installer ProductVersion '$productVersion' does not match expected version '$Version'."
}

$setupPath
