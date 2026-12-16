<p align="center">
  <img src="assets/xscreen.png" alt="xscreen icon" width="84" height="84" />
</p>

<h1 align="center">xscreen</h1>

<p align="center">
  <strong>Capture, annotate, and share without leaving your workflow.</strong>
</p>

<p align="center">
  Native screenshot studio for Windows 10 &amp; 11 · Rust · Setup Installer &amp; Portable x64 EXE
</p>

<p align="center">
  <a href="https://github.com/TheRaven815/xscreen/releases/latest">
    <img src="https://img.shields.io/github/v/release/TheRaven815/xscreen?style=flat-square&color=0e70c0" alt="Latest release" />
  </a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%2F%2011%20(x64)-24262b?style=flat-square" alt="Windows 10 and 11 x64" />
  <img src="https://img.shields.io/badge/built%20with-Rust-24262b?style=flat-square&logo=rust&logoColor=white" alt="Built with Rust" />
  <img src="https://img.shields.io/badge/UI-English%20%C2%B7%20T%C3%BCrk%C3%A7e-24262b?style=flat-square" alt="English and Turkish UI" />
  <img src="https://img.shields.io/badge/telemetry-none-238636?style=flat-square" alt="Zero telemetry" />
</p>

<p align="center">
  <a href="https://github.com/TheRaven815/xscreen/releases/latest"><strong>Download Latest Release</strong></a>
  &nbsp;·&nbsp; <a href="#highlights">Highlights</a>
  &nbsp;·&nbsp; <a href="#screenshots">Screenshots</a>
  &nbsp;·&nbsp; <a href="#quick-start">Quick Start</a>
  &nbsp;·&nbsp; <a href="#keyboard-shortcuts">Shortcuts</a>
  &nbsp;·&nbsp; <a href="#build-from-source">Build from Source</a>
</p>

<br />

<p align="center">
  <img src="assets/screenshots/editor-dark.png" alt="xscreen Image Editor in Dark mode with annotations, mosaic blur, step numbers, arrow, and selected shape handles" width="960" />
  <br />
  <sub><em>Non-destructive Image Editor — live object selection, rotation handle, mosaic redaction, step markers, highlighter, and contextual property bar.</em></sub>
</p>

---

## Highlights

- **Instant Multi-Monitor Capture** — Freezes all connected displays with per-monitor DPI v2 and HDR awareness. Drag to select, hold `Alt` to snap to window bounds, refine with edge/corner handles, and enable the optional zoomed pixel magnifier with HEX color readout.
- **Annotate in Place or in the Studio Editor** — Draw directly on the floating capture overlay (powered by crisp SDF vector icons) or press `Ctrl+E` to continue in **Editor** with every shape still selectable and editable.
- **11 Non-Destructive Tools + Crop** — Select (`V`), Arrow (`A`), Line (`L`), Rectangle (`R`), Ellipse (`E`), Triangle, Pen (`P`), Highlighter (`H`, independent color), Text (`T`, in-place re-editing), Step Numbers (`N`, custom start `1–999`), and Blur (`B`: Soft, Mosaic, Heavy, Redact). Includes Word-style **shape rotation** with live degree badges, **`Shift` snapping** (`15°` rotation, `0°/45°/90°` lines/arrows/strokes, `1:1` squares/circles), and rule-of-thirds **Crop (`C`)** that preserves editable annotations.
- **Album & Zoomable Lightbox** — Browse saved captures in a virtualized adaptive grid with live filename search, hover quick actions (`Edit`, `Copy`, `Open`, `Delete`), and a full-resolution zoomable **Lightbox** (`←` / `→` navigation and instant `Ctrl+C` copy).
- **Live Shortcut Recorder, Themes & Bilingual UI** — Bind any global capture shortcut (`Win`/`Ctrl`/`Alt`/`Shift` + key) directly in Settings, switch seamlessly between **Dark** and **Light** themes, and toggle **English / Türkçe** across the Studio, capture overlay, and system tray menu.
- **Installer or Portable, Lightweight & Private** — Available as a Windows Setup installer (per-user by default with Start Menu & Installed Apps integration, or optional all-users install) and as a single statically linked portable `x64` executable, with single-instance window activation, Windows EcoQoS and automatic idle memory trimming in the tray, zero telemetry, and SHA-256 verified in-app updates.

## Screenshots

<table>
  <tr>
    <td width="50%" align="center">
      <img src="assets/screenshots/album-dark.png" alt="xscreen Album view in Dark mode" />
      <br />
      <strong>Album</strong><br />
      <sub>Adaptive thumbnail grid with live search, file sizes, and hover quick actions.</sub>
    </td>
    <td width="50%" align="center">
      <img src="assets/screenshots/lightbox-dark.png" alt="xscreen Album Lightbox full-resolution preview" />
      <br />
      <strong>Zoomable Lightbox</strong><br />
      <sub>Click any capture for full-resolution preview, arrow navigation, copy, or one-click Edit.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="assets/screenshots/settings-light.png" alt="xscreen Settings in Light mode" />
      <br />
      <strong>Light Mode &amp; Settings</strong><br />
      <sub>Live global shortcut recorder, pixel magnifier, cursor capture, storage, and in-app updates.</sub>
    </td>
    <td width="50%" align="center">
      <img src="assets/screenshots/editor-light-tr.png" alt="xscreen Editor in Light mode and Turkish language" />
      <br />
      <strong>Bilingual UI (English &amp; Türkçe)</strong><br />
      <sub>Instant language and theme sync across Studio, capture toolbar, and tray menu.</sub>
    </td>
  </tr>
</table>

## Download

Open [Releases](https://github.com/TheRaven815/xscreen/releases/latest) and choose either package under **Assets**:

- **Windows Setup (recommended)** — Download **`xscreen-windows-x64-setup.exe`** and run it. Installs for the current user by default (`%LOCALAPPDATA%\Programs\xscreen`, no admin rights needed) with Start Menu, optional Desktop shortcut, optional autostart, and clean uninstallation via Windows Installed Apps. You can also choose **Install for all users** (`Program Files`) during setup.
- **Portable EXE** — Download **`xscreen-windows-x64.exe`** and run it directly from any writable folder without installation.

Once started, xscreen runs quietly in the Windows system tray:
- **Left-click** the tray icon to start a capture immediately.
- **Right-click** the tray icon to take a screenshot, open **xscreen**, open the capture folder, jump to **Settings**, or **Exit**.
- Closing the Studio window keeps xscreen running in the tray with minimal memory usage.

### Verify download integrity

```powershell
Get-FileHash .\xscreen-windows-x64-setup.exe -Algorithm SHA256
Get-FileHash .\xscreen-windows-x64.exe -Algorithm SHA256
```

Compare the output against `SHA256SUMS.txt` attached to the same GitHub Release.

### In-app updates

Open **Settings → Updates** and click **Check for updates**. When a newer stable release is available, you can inspect its release notes, download it with automatic SHA-256 verification, and select **Install and restart** while preserving all settings and captures:

- **Installed via Setup** — Stages the verified Setup installer in `%TEMP%`, upgrades xscreen in place (without a UAC prompt for per-user installs, or with a single UAC prompt for all-users `Program Files` installs), updates Windows Installed Apps metadata, and restarts xscreen automatically.
- **Portable EXE** — Atomically replaces the portable EXE in place. If you manually placed the portable EXE in a read-only folder such as `Program Files`, move it to a writable folder or switch to the Setup installer.

## Quick Start

1. **Capture** — Press `Print Screen` (or your custom shortcut) to freeze all monitors and drag a selection. Hold `Alt` to snap to the window under your pointer.
2. **Annotate** — Mark up directly in the capture overlay, or press `Ctrl+E` to open the selection in **Editor** with all annotations still editable. The original stays in memory by default. Enabling **Save original to Album on edit** writes the unannotated image, including anything hidden by blur or redaction, to disk.
   - **Redact sensitive information** — Right-click Blur in the overlay, or press `B` in the Editor, then choose **Redact**. Drag over the entire sensitive area and check the solid black preview before copying or saving. You can move, resize or undo the mask while editing. Exported images replace the covered pixels with opaque black, even where other annotations overlap. Existing source files and previously saved originals are separate from the exported copy.
3. **Copy or Save** — Press `Enter` to copy, `Ctrl+S` to save a PNG, or `Ctrl+Shift+S` during capture to do both. **Auto-save file when copying** also saves a PNG when you copy a capture.

## Keyboard Shortcuts

### Capture Overlay

| Shortcut | Action |
| --- | --- |
| `Print Screen` | Start capture globally *(customizable via live recorder in Settings)* |
| `Alt` (hold) | Snap selection to window bounds under cursor |
| `Shift` (hold while selecting, moving or resizing a capture) | Temporarily disable edge snapping for pixel-precise positioning |
| `Shift` (hold) | Snap lines/arrows/freehand to `0°/45°/90°`, `1:1` shapes, or `15°` rotation |
| `Enter` | Copy selected region to clipboard *(or edit selected text)* |
| `Ctrl+C` | Copy the selected shape, or copy the capture if no shape is selected |
| `Ctrl+S` | Save selected region as PNG |
| `Ctrl+Shift+S` | Copy the capture and save a PNG |
| `Ctrl+E` | Open selection in Studio **Editor** with editable annotations |
| `Ctrl+Z` / `Ctrl+Y` (`Ctrl+Shift+Z`) | Undo / Redo annotation |
| `F2` / Double-click | Edit selected text annotation |
| `Delete` / `Backspace` | Delete selected annotation |
| `Esc` | Cancel active edit, clear selection, or close overlay |

### Studio Editor & Lightbox

| Shortcut | Where | Action |
| --- | --- | --- |
| `V` | Editor | Select / move / resize / rotate tool |
| `A` / `L` / `R` / `E` | Editor | Arrow / Line / Rectangle / Ellipse |
| `P` / `H` / `T` / `N` / `B` | Editor | Pen / Highlighter / Text / Step Number / Blur, Mosaic & Redact |
| `C` | Editor | Toggle non-destructive Crop (`Enter` applies) |
| `Space + Drag` / Middle-drag | Editor | Pan canvas |
| `Mouse Wheel` | Editor / Lightbox | Zoom around cursor (`5%–800%`), proportional to scroll distance |
| `Ctrl+V` | Editor | Paste image from clipboard |
| `Ctrl+C` | Editor / Lightbox | Copy image to clipboard |
| `Ctrl+S` / `Ctrl+Shift+S` | Editor | Overwrite PNG / Save separate PNG copy |
| `Ctrl+D` | Editor | Duplicate selected shape |
| `Ctrl+Z` / `Ctrl+Y` (`Ctrl+Shift+Z`) | Editor | Undo / Redo |
| `←` / `→` | Lightbox | Previous / Next screenshot in Album |
| `Esc` | Editor / Lightbox | Exit active tool, close preview, or return to Album *(prompts if unsaved)* |

> If Windows or another application already claims `Print Screen`, click the shortcut field in **Settings → Capture & Shortcut** to record any custom key combination.

## Privacy and Storage

- **Zero telemetry & offline by default** — xscreen never uploads screenshots or collects analytics. By default, it contacts GitHub Releases only when you check for or download an update. Enable **Settings → Updates → Check for updates automatically** to check at startup and every six hours. Downloads always require your action.
- **Screenshots** — Saved locally to `Pictures\xscreen` by default (configurable in Settings).
- **Configuration & logs** — Stored locally under `%APPDATA%\xscreen` (`config.json` and a size-capped `error.log`).
- **Clipboard** — Copying places both standard bitmap (`CF_DIBV5`) and optional lossless PNG data on the Windows clipboard.

## Build from Source

Requires Windows with the stable Rust MSVC toolchain, Visual Studio C++ Build Tools, and a Windows SDK.

```powershell
cargo run --locked
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

### Local performance checks

Pull requests run Windows tests and Clippy. A manual **Windows checks** workflow run also compares the shipping size profile (`release`, `s`) with `speed` (`3`) on one runner and archives the report. Neither profile publishes anything during these checks. Use the same machine, power mode, compiler, and background load for cross-version comparisons; hosted runners can vary.

Run from the repository root with PowerShell 7. The default comparison is headless:

```powershell
pwsh -NoProfile -File tests/compare-profiles.ps1
```

Both profiles build before measurement. Each runs three 30-second marker drags over a 4K image with blur. `target/performance/<version>/` stores JSON by revision, source fingerprint, mode and UTC time. Pass `-Baseline <previous-report.json>` to record current minus previous values per profile. The script checks CPU, logical processor count, OS and Rust version. Compare median interval p95/p99 (including the 5 ms input delay), CPU frame p95, total frames over 33 ms, first headless Studio frame (initialization through tessellation), peak test-process working set and EXE bytes together. The headless time excludes process launch, GPU presentation and native capture. Leave release settings unchanged unless repeated measurements show a worthwhile improvement.

`-Desktop` additionally runs the interactive checks below for each EXE, keeping the four capture timings and three drag summaries in the report. Tray startup measures process launch until the tray owner window is detected (10 ms polling plus enumeration overhead). Compare matching display, DPI and refresh-rate setups only.

Exit any running instance before testing. These PowerShell checks open real windows on the current Windows desktop. The drag benchmark sends window messages to Studio using a temporary 3840×2160 PNG; keep the test window unobstructed.

```powershell
cargo build --locked --release
pwsh -NoProfile -File tests/native-smoke.ps1 -Performance
pwsh -NoProfile -File tests/native-smoke.ps1 -DragBenchmark
cargo test --locked studio_hide_pixel_probe -- --ignored --nocapture
```

`-Performance` compares the first tray capture, returns after 5 and 95 seconds, and capture from Studio. `-DragBenchmark` prints three 30-second summaries and removes its temporary profile. The pixel probe checks 100 hide/capture cycles with black and white test windows. For a CPU-only comparison without display timing, run `cargo test --locked --release studio_drag_benchmark -- --ignored --nocapture`.

For manual diagnostics, start xscreen with `XSCREEN_PERF=1`. Closing a capture or returning to the tray writes a summary to `%APPDATA%\xscreen\perf.jsonl` (size capped, no image data, coordinates or file names). Long sessions split at 32,768 input samples. Compare the same workload on each display setup.

- `capture_ms` starts at the shortcut notification and includes hiding Studio, capture and conversion. `first_visible_ms` includes the first buffer swap and native window visibility on every monitor. Targets are 100 and 150 ms respectively. These are application timings, not physical display scanout.
- `upload_submit_ms` includes UI preparation and tessellation up to the first Glow callback after texture submission. `tracked_upload_bytes` counts instrumented texture updates. `input_to_swap` starts when egui processes input.
- `interaction` reports intervals between active drag/scroll frames, excluding input gaps of 250 ms or more. Compare p95 with 16.7/8.3/6.9 ms at 60/120/144 Hz, plus p99 and `over_33ms`. `peak_jobs` includes active and pending image work. CPU, busiest process GPU engine and working set are sampled every 500 ms; unavailable counters are `null`.

<details>
<summary><strong>Build release artifacts (portable EXE &amp; Setup installer) &amp; publish a GitHub Release</strong></summary>

### Portable x64 release build (static CRT)

```powershell
$env:CARGO_ENCODED_RUSTFLAGS = @(
    '-C', 'target-feature=+crt-static',
    '-C', 'strip=debuginfo',
    "--remap-path-prefix=$env:USERPROFILE=/build/user",
    "--remap-path-prefix=$($PWD.Path)=/build/xscreen"
) -join [char]31
cargo build --locked --release --target x86_64-pc-windows-msvc
Remove-Item Env:CARGO_ENCODED_RUSTFLAGS
```

Output binary: `target\x86_64-pc-windows-msvc\release\xscreen.exe`. Build on a clean CI runner or remap any additional local Cargo and Rust paths before sharing. Do not publish `.pdb` files or the build directory.

### Windows Setup installer (Inno Setup 6)

With [Inno Setup 6](https://jrsoftware.org/isinfo.php) (`ISCC.exe`) installed:

```powershell
./.github/scripts/build-installer.ps1 `
    -Version 0.3.3 `
    -SourceExe target/x86_64-pc-windows-msvc/release/xscreen.exe
```

Output installer: `dist\release\xscreen-windows-x64-setup.exe`.

Optional [Windows smoke tests](tests/) interact with the desktop and clipboard; review generated screenshots before sharing them.

### Publish a release

Push a stable version tag (`vMAJOR.MINOR.PATCH`) on a commit containing the [release workflow](.github/workflows/release.yml):

```bash
git tag -a v0.3.3 -m "xscreen v0.3.3"
git push origin v0.3.3
```

GitHub Actions stamps the tag version into the binary, runs tests, builds the Inno Setup installer, and publishes a GitHub Release with generated notes, `xscreen-windows-x64.exe`, `xscreen-windows-x64-setup.exe`, and `SHA256SUMS.txt`. Track runs in the [Actions tab](https://github.com/TheRaven815/xscreen/actions/workflows/release.yml).

</details>
