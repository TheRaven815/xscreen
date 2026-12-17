param([string]$Screenshot, [switch]$Performance, [switch]$DragBenchmark, [string]$Executable)
$ErrorActionPreference = 'Stop'
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class XscreenSmoke {
    public delegate bool Callback(IntPtr hwnd, IntPtr data);
    public delegate bool MonitorCallback(IntPtr monitor, IntPtr dc, ref Rect rect, IntPtr data);
    [DllImport("user32.dll")] public static extern bool EnumDisplayMonitors(IntPtr dc, IntPtr clip, MonitorCallback callback, IntPtr data);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern IntPtr GetWindowDpiAwarenessContext(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool AreDpiAwarenessContextsEqual(IntPtr first, IntPtr second);
    [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr context);
    public static Rect[] Monitors() {
        var result = new System.Collections.Generic.List<Rect>();
        EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, (IntPtr monitor, IntPtr dc, ref Rect rect, IntPtr data) => { result.Add(rect); return true; }, IntPtr.Zero);
        return result.ToArray();
    }
    [DllImport("user32.dll")] public static extern bool EnumWindows(Callback callback, IntPtr data);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr hwnd, StringBuilder text, int count);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr hwnd, StringBuilder text, int count);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hwnd, uint message, UIntPtr wparam, IntPtr lparam);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32.dll")] public static extern bool GetCursorPos(out Point pt);
    [DllImport("user32.dll")] public static extern bool ScreenToClient(IntPtr hwnd, ref Point pt);
    public struct Point { public int X, Y; }
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd, IntPtr dc, uint flags);
    public static void Pointer(IntPtr hwnd, uint message, int x, int y, bool down) {
        if (!PostMessage(hwnd, message, new UIntPtr(down ? 1u : 0u), new IntPtr((y << 16) | x)))
            throw new Exception("Could not send benchmark input.");
    }
    public static void Drag(IntPtr hwnd, int durationMs) {
        var scale = GetDpiForWindow(hwnd) / 96.0;
        int cx = (int)(450*scale), cy = (int)(350*scale);
        var clock = System.Diagnostics.Stopwatch.StartNew();
        Pointer(hwnd, 0x200, cx, cy, false);
        System.Threading.Thread.Sleep(50);
        Pointer(hwnd, 0x201, cx, cy, true);
        try {
            clock.Restart();
            while (clock.ElapsedMilliseconds < durationMs) {
                var t = clock.Elapsed.TotalSeconds;
                Pointer(hwnd, 0x200, cx + (int)(180*scale*Math.Sin(3*t)), cy + (int)(110*scale*Math.Sin(6*t)), true);
                System.Threading.Thread.Sleep(4);
            }
        } finally { Pointer(hwnd, 0x202, cx, cy, false); }
    }
    public struct Rect { public int Left, Top, Right, Bottom; }
}
'@
[void][XscreenSmoke]::SetProcessDpiAwarenessContext([IntPtr]::new(-4))
function Get-AppWindows($ProcessId) {
    $windows = [System.Collections.Generic.List[object]]::new()
    [XscreenSmoke]::EnumWindows({
        param($hwnd, $data)
        [uint32]$owner = 0
        [void][XscreenSmoke]::GetWindowThreadProcessId($hwnd, [ref]$owner)
        if ($owner -eq $ProcessId) {
            $title = [System.Text.StringBuilder]::new(256)
            [void][XscreenSmoke]::GetWindowText($hwnd, $title, 256)
            $class = [System.Text.StringBuilder]::new(256)
            [void][XscreenSmoke]::GetClassName($hwnd, $class, 256)
            $windows.Add([pscustomobject]@{ Handle=$hwnd; Title=$title.ToString(); Class=$class.ToString(); Visible=[XscreenSmoke]::IsWindowVisible($hwnd) })
        }
        return $true
    }, [IntPtr]::Zero) | Out-Null
    return $windows
}
$priorAppData = $env:APPDATA
$priorPerf = $env:XSCREEN_PERF
$scratch = $null
$app = $null
if ([System.Threading.Mutex]::TryOpenExisting('Local\xscreen.single_instance',[ref]$null)) { throw 'Close XScreen before the native test.' }
try {
    # Even a plain smoke run can persist settings or clear a recovery file on exit.
    $scratch = Join-Path ([IO.Path]::GetTempPath()) "xscreen-smoke-$([guid]::NewGuid())"
    New-Item -ItemType Directory -Path "$scratch\xscreen", "$scratch\captures" | Out-Null
    $env:APPDATA = $scratch
    @{ hotkey_key=123; hotkey_modifiers=6; save_dir="$scratch\captures"; greeted=$true; lang='en' } | ConvertTo-Json | Set-Content "$scratch\xscreen\config.json"
    if ($DragBenchmark) {
        Add-Type -AssemblyName System.Drawing
        $image = [System.Drawing.Bitmap]::new(3840,2160)
        $graphics = [System.Drawing.Graphics]::FromImage($image)
        try {
            $graphics.Clear([System.Drawing.Color]::White)
            $image.Save("$scratch\captures\drag.png", [System.Drawing.Imaging.ImageFormat]::Png)
        } finally { $graphics.Dispose(); $image.Dispose() }
    }
    if ($Performance -or $DragBenchmark) {
        $env:XSCREEN_PERF = '1'
        $exe = "$PSScriptRoot\..\target\release\xscreen.exe"
    } else {
        $exe = "$PSScriptRoot\..\target\debug\xscreen.exe"
    }
    if ($Executable) { $exe = $Executable }
    $startup = [Diagnostics.Stopwatch]::StartNew()
    $app = Start-Process (Resolve-Path $exe) -PassThru
    if ($Performance) {
        do {
            $ready = Get-AppWindows $app.Id | Where-Object Class -eq 'xscreen.tray' | Select-Object -First 1
            if ($ready) { break }
            Start-Sleep -Milliseconds 10
        } while (!$app.HasExited -and $startup.ElapsedMilliseconds -lt 5000)
        if (!$ready) { throw 'Tray owner did not appear during startup.' }
        $trayStartupMs = $startup.Elapsed.TotalMilliseconds
        Start-Sleep -Milliseconds ([Math]::Max(0, 3000 - [int]$startup.ElapsedMilliseconds))
    } else {
        Start-Sleep -Seconds 3
    }
    if ($app.HasExited) { throw "App exited during startup ($($app.ExitCode))." }
    $windows = Get-AppWindows $app.Id
    foreach ($window in @($windows | Where-Object { $_.Visible -and $_.Title -like 'XScreen*' })) {
        $bounds = [XscreenSmoke+Rect]::new()
        [void][XscreenSmoke]::GetWindowRect($window.Handle, [ref]$bounds)
        if ($bounds.Left -gt -10000) { throw 'Visible application window at startup.' }
    }
    $tray = $windows | Where-Object Class -eq 'xscreen.tray' | Select-Object -First 1
    if (!$tray) { throw 'Tray owner not found.' }
    if ($DragBenchmark) {
        if (!(Test-Path "$scratch\xscreen\config.json") -or (Test-Path "$scratch\xscreen\config.json.bak")) { throw 'Invalid benchmark config.' }
        [void][XscreenSmoke]::PostMessage($tray.Handle, 0x111, [UIntPtr]::new(15), [IntPtr]::Zero)
        Start-Sleep -Seconds 2
        $studio = Get-AppWindows $app.Id | Where-Object { $_.Visible -and $_.Title -like '*Album' } | Select-Object -First 1
        if (!$studio) { throw 'Missing benchmark album.' }
        $hwnd = $studio.Handle
        $scale = [XscreenSmoke]::GetDpiForWindow($hwnd) / 96.0
        function Click-Point([int]$x, [int]$y) {
            [XscreenSmoke]::Pointer($hwnd, 0x200, $x, $y, $false)
            Start-Sleep -Milliseconds 100
            [XscreenSmoke]::Pointer($hwnd, 0x201, $x, $y, $true)
            Start-Sleep -Milliseconds 100
            [XscreenSmoke]::Pointer($hwnd, 0x202, $x, $y, $false)
        }
        Click-Point (115 * $scale) (120 * $scale)
        Start-Sleep -Seconds 1
        $client = [XscreenSmoke+Rect]::new()
        [void][XscreenSmoke]::GetClientRect($hwnd, [ref]$client)
        Click-Point ($client.Right - 204 * $scale) (22 * $scale)
        Start-Sleep -Seconds 2
        if (!(Get-AppWindows $app.Id | Where-Object { $_.Visible -and $_.Title -like '*Editor' })) { throw 'Missing benchmark editor.' }
        [void][XscreenSmoke]::PostMessage($hwnd, 0x100, [UIntPtr]::new(0x48), [IntPtr]::new(0x230001))
        [void][XscreenSmoke]::PostMessage($hwnd, 0x101, [UIntPtr]::new(0x48), [IntPtr]::new(0xc0230001))
        Start-Sleep -Milliseconds 200
        foreach ($round in 1..3) {
            [XscreenSmoke]::Drag($hwnd, 30000)
            Start-Sleep -Milliseconds 400
            # Closing the test window flushes the session; reopening retains the document.
            [void][XscreenSmoke]::PostMessage($hwnd, 0x10, [UIntPtr]::Zero, [IntPtr]::Zero)
            Start-Sleep -Milliseconds 600
            $row = Get-Content "$scratch\xscreen\perf.jsonl" -Tail 1 | ConvertFrom-Json
            if ($row.interaction.n -lt 100 -or $row.tracked_upload_bytes -lt 1MB) { throw "Missing drawing samples: $round" }
            $row | ConvertTo-Json -Compress
            if ($round -lt 3) {
                [void][XscreenSmoke]::PostMessage($tray.Handle, 0x111, [UIntPtr]::new(16), [IntPtr]::Zero)
                Start-Sleep -Seconds 1
                $hwnd = (Get-AppWindows $app.Id | Where-Object { $_.Visible -and $_.Title -like '*Editor' } | Select-Object -First 1).Handle
                if (!$hwnd) { throw 'Unable to reopen benchmark editor.' }
            }
        }
        return
    }
    if ($Performance) {
        foreach ($mode in @('tray', '5s', '95s', 'studio')) {
            if ($mode -eq '5s') { Start-Sleep -Seconds 5 }
            if ($mode -eq '95s') { Start-Sleep -Seconds 95 }
            if ($mode -eq 'studio') {
                [void][XscreenSmoke]::PostMessage($tray.Handle, 0x111, [UIntPtr]::new(16), [IntPtr]::Zero)
                Start-Sleep -Seconds 1
                if (!(Get-AppWindows $app.Id | Where-Object { $_.Visible -and $_.Title -clike 'XScreen*' -and $_.Title -ne 'XScreen' })) { throw 'Studio did not open.' }
            }
            [void][XscreenSmoke]::PostMessage($tray.Handle, 0x312, [UIntPtr]::new(1), [IntPtr]::Zero)
            Start-Sleep -Milliseconds 1200
            $overlays = @(Get-AppWindows $app.Id | Where-Object { $_.Title -clike 'XScreen*Capture' -and $_.Visible })
            if ($overlays.Count -ne [XscreenSmoke]::Monitors().Count) { throw "Missing overlay: $mode" }
            if ($mode -eq 'studio') {
                $point = [XscreenSmoke+Point]::new()
                $rect = [XscreenSmoke+Rect]::new()
                [void][XscreenSmoke]::GetCursorPos([ref]$point)
                $target = $overlays | Where-Object {
                    [void][XscreenSmoke]::GetWindowRect($_.Handle, [ref]$rect)
                    $point.X -ge $rect.Left -and $point.X -lt $rect.Right -and $point.Y -ge $rect.Top -and $point.Y -lt $rect.Bottom
                } | Select-Object -First 1
                if (!$target) { throw 'No overlay under pointer.' }
                [void][XscreenSmoke]::ScreenToClient($target.Handle, [ref]$point)
                [XscreenSmoke]::Pointer($target.Handle, 0x200, $point.X, $point.Y, $false)
                [XscreenSmoke]::Pointer($target.Handle, 0x201, $point.X, $point.Y, $true)
                try {
                    Start-Sleep -Milliseconds 500
                    $app.Refresh()
                    $cpu = $app.TotalProcessorTime
                    Start-Sleep -Seconds 10
                    $app.Refresh()
                    $heldCpu = ($app.TotalProcessorTime - $cpu).TotalMilliseconds
                    Write-Output "10-second pointer hold: $heldCpu ms process CPU time"
                } finally { [XscreenSmoke]::Pointer($target.Handle, 0x202, $point.X, $point.Y, $false) }
            }
            [void][XscreenSmoke]::PostMessage($tray.Handle, 0x312, [UIntPtr]::new(1), [IntPtr]::Zero)
            Start-Sleep -Milliseconds 400
            $row = Get-Content "$env:APPDATA\xscreen\perf.jsonl" -Tail 1 | ConvertFrom-Json
            if (!$row.capture -or $row.capture.from_studio -ne ($mode -eq 'studio')) { throw "Missing capture summary: $mode" }
            $app.Refresh()
            [pscustomobject]@{ Mode=$mode; TrayStartupMs=$trayStartupMs; CaptureMs=$row.capture.capture_ms; FirstVisibleMs=$row.capture.first_visible_ms; WaitMs=$row.capture.wait_ms; IdleMs=$row.capture.prior_idle_ms; Warm=$row.capture.warm_dxgi; WorkingSetMiB=[math]::Round($app.WorkingSet64/1MB,1) } | ConvertTo-Json -Compress
        }
        [void][XscreenSmoke]::PostMessage($tray.Handle, 0x111, [UIntPtr]::new(12), [IntPtr]::Zero)
        if (!$app.WaitForExit(5000)) { throw 'Application did not exit cleanly.' }
        return
    }
    # WM_HOTKEY: post the OS notification to the app's hidden window.
    [void][XscreenSmoke]::PostMessage($tray.Handle, 0x312, [UIntPtr]::new(1), [IntPtr]::Zero)
    Start-Sleep -Seconds 3
    $overlay = Get-AppWindows $app.Id | Where-Object { $_.Title -clike 'XScreen*Capture' -and $_.Visible }
    if (!$overlay) { throw 'Capture window did not open.' }
    $monitors = [XscreenSmoke]::Monitors()
    if (@($overlay).Count -ne $monitors.Count) { throw 'Overlay count differs from monitor count.' }
    foreach ($window in @($overlay)) {
        $rect = [XscreenSmoke+Rect]::new()
        [void][XscreenSmoke]::GetWindowRect($window.Handle, [ref]$rect)
        if (!@($monitors | Where-Object { $_.Left -eq $rect.Left -and $_.Top -eq $rect.Top -and $_.Right -eq $rect.Right -and $_.Bottom -eq $rect.Bottom }).Count) {
            throw "Overlay physical bounds differ from monitor: $($rect.Left),$($rect.Top),$($rect.Right),$($rect.Bottom)"
        }
        $context = [XscreenSmoke]::GetWindowDpiAwarenessContext($window.Handle)
        if (![XscreenSmoke]::AreDpiAwarenessContextsEqual($context, [IntPtr]::new(-4))) { throw 'Overlay is not per-monitor DPI v2.' }
        Write-Output "Monitor overlay: $($rect.Left),$($rect.Top) $($rect.Right-$rect.Left)x$($rect.Bottom-$rect.Top), DPI $([XscreenSmoke]::GetDpiForWindow($window.Handle))"
    }
    if ($Screenshot) {
        Add-Type -AssemblyName System.Drawing
        $rect = [XscreenSmoke+Rect]::new()
        [void][XscreenSmoke]::GetWindowRect(@($overlay)[0].Handle, [ref]$rect)
        $bitmap = [System.Drawing.Bitmap]::new($rect.Right-$rect.Left, $rect.Bottom-$rect.Top)
        $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
        try { $graphics.CopyFromScreen($rect.Left, $rect.Top, 0, 0, $bitmap.Size) }
        finally { $graphics.Dispose() }
        try { $bitmap.Save($Screenshot) } finally { $bitmap.Dispose() }
    }
    [void][XscreenSmoke]::PostMessage($tray.Handle, 0x312, [UIntPtr]::new(1), [IntPtr]::Zero)
    Start-Sleep -Seconds 1
    if (@(Get-AppWindows $app.Id | Where-Object { $_.Title -like 'XScreen*Capture' -and $_.Visible }).Count) {
        throw 'Second shortcut did not close the overlay.'
    }
    # Tray double-click event.
    [void][XscreenSmoke]::PostMessage($tray.Handle, 0x8001, [UIntPtr]::Zero, [IntPtr]::new(0x203))
    Start-Sleep -Seconds 2
    if (!@(Get-AppWindows $app.Id | Where-Object { $_.Title -clike 'XScreen*Capture' -and $_.Visible }).Count) {
        throw 'Tray double-click did not open the capture view.'
    }
    [void][XscreenSmoke]::PostMessage($tray.Handle, 0x7e, [UIntPtr]::Zero, [IntPtr]::Zero)
    Start-Sleep -Seconds 1
    if (@(Get-AppWindows $app.Id | Where-Object { $_.Title -like 'XScreen*Capture' -and $_.Visible }).Count) {
        throw 'Display change did not cancel capture.'
    }
    [void][XscreenSmoke]::PostMessage($tray.Handle, 0x111, [UIntPtr]::new(11), [IntPtr]::Zero)
    Start-Sleep -Seconds 1
    if (!@(Get-AppWindows $app.Id | Where-Object { $_.Title -like '*Settings' -and $_.Visible }).Count) {
        throw 'Settings window did not open.'
    }
    [void][XscreenSmoke]::PostMessage($tray.Handle, 0x111, [UIntPtr]::new(12), [IntPtr]::Zero)
    if (!$app.WaitForExit(5000)) { throw 'Application did not exit cleanly.' }
    Write-Output 'PASS: startup, per-monitor overlays, physical bounds, DPI v2, cancellation, tray double-click, display change, settings, clean exit.'
} finally {
    if ($app -and !$app.HasExited) { Stop-Process -Id $app.Id; $app.WaitForExit() }
    $env:APPDATA = $priorAppData
    $env:XSCREEN_PERF = $priorPerf
    if ($scratch) { Remove-Item -LiteralPath $scratch -Recurse -Force }
}
