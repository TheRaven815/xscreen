# The default path runs only the headless Rust test, never the application.
param([string]$Baseline, [switch]$Desktop, [int]$Jobs = 3)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if ($Jobs -lt 1) { throw 'Jobs must be positive.' }
$meta = cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json
if ($LASTEXITCODE) { throw 'Cannot read Cargo metadata.' }
$package = $meta.packages | Where-Object name -eq 'xscreen'
$revision = git rev-parse --short=12 HEAD
if ($LASTEXITCODE) { throw 'Cannot identify the revision.' }
$dirty = [bool](git status --porcelain)
$source = Get-ChildItem src -Recurse -File -Filter '*.rs' | Sort-Object FullName
$hashes = (@($source.FullName) + @('Cargo.toml','Cargo.lock','build.rs')) | Get-FileHash
$digest = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData(
    [Text.Encoding]::UTF8.GetBytes(($hashes.Hash -join '')))).Substring(0,12)
$hardware = [ordered]@{
    cpu = (Get-ItemPropertyValue 'HKLM:\HARDWARE\DESCRIPTION\System\CentralProcessor\0' -Name ProcessorNameString).Trim()
    threads = [Environment]::ProcessorCount
    os = [Environment]::OSVersion.VersionString
    rust = (rustc -V)
}
$mode = if ($Desktop) { 'desktop' } else { 'headless' }
if ($Baseline) {
    $old = Get-Content -Raw -LiteralPath $Baseline | ConvertFrom-Json
    if ($old.mode -ne $mode -or $old.schema -ne 1 -or
        ($old.hardware | ConvertTo-Json -Compress) -ne ($hardware | ConvertTo-Json -Compress)) {
        throw 'Baseline workload, CPU, OS or toolchain differs.'
    }
}
$profiles = @('release', 'speed')
$test = 'app::tests::studio_drag_benchmark'
foreach ($profile in $profiles) {
    cargo build --quiet --locked --jobs $Jobs --profile $profile
    if ($LASTEXITCODE) { throw "Build failed: $profile" }
    cargo test --quiet --locked --jobs $Jobs --profile $profile --no-run
    if ($LASTEXITCODE) { throw "Test build failed: $profile" }
}
function Median($values) { ($values | Sort-Object)[1] }
$reports = foreach ($profile in $profiles) {
    $exe = Join-Path $meta.target_directory "$profile/xscreen.exe"
    $lines = cargo test --quiet --locked --profile $profile $test -- --exact --ignored --nocapture
    if ($LASTEXITCODE) { throw "Benchmark failed: $profile" }
    $rows = @($lines | Where-Object { $_ -match 'XSCREEN_BENCH ' } | ForEach-Object {
        ($_ -replace '^.*XSCREEN_BENCH ', '') | ConvertFrom-Json
    })
    if ($rows.Count -ne 3 -or $rows[2].peak_working_set_bytes -le 0) { throw "Incomplete samples: $profile" }
    $summary = [ordered]@{
        p95_ms = Median $rows.p95_ms
        p99_ms = Median $rows.p99_ms
        cpu_frame_p95_ms = Median $rows.cpu_frame_p95_ms
        over_33ms = ($rows.over_33ms | Measure-Object -Sum).Sum
        studio_first_frame_ms = $rows[0].studio_first_frame_ms
        peak_working_set_bytes = $rows[2].peak_working_set_bytes
        exe_bytes = (Get-Item -LiteralPath $exe).Length
    }
    $desktopRows = @()
    if ($Desktop) {
        foreach ($scenario in 'Performance','DragBenchmark') {
            $output = & (Join-Path $PSHOME 'pwsh.exe') -NoProfile -File "$PSScriptRoot/native-smoke.ps1" -Executable $exe "-$scenario"
            if ($LASTEXITCODE) { throw "Desktop scenario failed: $scenario" }
            $desktopRows += @($output | Where-Object { $_ -match '^\{' } | ForEach-Object { $_ | ConvertFrom-Json })
        }
        if ($desktopRows.Count -ne 7) { throw 'Missing capture or drag summaries.' }
        $summary.tray_startup_ms = $desktopRows[0].TrayStartupMs
        foreach ($row in $desktopRows[0..3]) {
            $summary["$($row.Mode)_capture_ms"] = $row.CaptureMs
            $summary["$($row.Mode)_first_visible_ms"] = $row.FirstVisibleMs
        }
        $drag = $desktopRows[4..6].interaction
        $summary.desktop_p95_ms = Median $drag.p95_ms
        $summary.desktop_p99_ms = Median $drag.p99_ms
        $summary.desktop_over_33ms = ($drag.over_33ms | Measure-Object -Sum).Sum
    }
    $delta = [ordered]@{}
    if ($Baseline) {
        $prior = $old.profiles | Where-Object profile -eq $profile
        foreach ($key in $summary.Keys) { $delta[$key] = $summary[$key] - $prior.summary.$key }
    }
    [pscustomobject]@{ profile=$profile; summary=$summary; rounds=$rows; desktop=$desktopRows; delta_from_baseline=$delta }
}
$stamp = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ')
$dir = Join-Path $meta.target_directory "performance/$($package.version)"
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$file = Join-Path $dir "$revision-$digest-$mode-$stamp.json"
[ordered]@{
    schema=1; mode=$mode; version=$package.version; revision=$revision; dirty=$dirty; source=$digest
    timestamp=$stamp; hardware=$hardware; baseline=([IO.Path]::GetFileName($Baseline)); profiles=$reports
} | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath $file -Encoding utf8NoBOM
Write-Output $file
$reports | ForEach-Object { Write-Output $_.profile; $_.summary | ConvertTo-Json -Compress }
