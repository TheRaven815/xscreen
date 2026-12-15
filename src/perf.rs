//! Opt-in, local diagnostics. No file names, coordinates or image data.
use eframe::egui;
use std::{
    io::Write,
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::FILETIME,
        System::{Performance::*, ProcessStatus::*, Threading::*},
    },
    core::w,
};

pub struct Capture {
    requested: Instant,
    studio: bool,
    pub start: Instant,
    pub acquired: Instant,
    pub converted: Instant,
    pub received: Instant,
    pub queued: Instant,
    upload: Option<Arc<std::sync::OnceLock<Instant>>>,
    before_upload: Option<Instant>,
    pub uploaded: Option<Instant>,
    idle: Option<Duration>,
    warm: bool,
}

impl Capture {
    /// Glow consumes all queued textures before the first paint callback.
    /// This measures CPU submission (including tessellation), not GPU completion.
    pub fn mark_upload(&mut self, painter: &egui::Painter, rect: egui::Rect) {
        let Some(upload) = self.upload.clone() else {
            return;
        };
        if upload.get().is_some() {
            return;
        }
        self.before_upload = Some(Instant::now());
        painter.add(egui::PaintCallback {
            rect,
            callback: Arc::new(eframe::egui_glow::CallbackFn::new(move |_, _| {
                let _ = upload.set(Instant::now());
            })),
        });
    }
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

#[derive(Default)]
struct Samples {
    values: Vec<f64>,
}

impl Samples {
    fn summary(&mut self) -> serde_json::Value {
        self.values.sort_unstable_by(f64::total_cmp);
        let n = self.values.len();
        let p = |pct: usize| {
            self.values
                .get((n * pct).div_ceil(100).saturating_sub(1))
                .copied()
        };
        serde_json::json!({"n": n, "p95_ms": p(95usize), "p99_ms": p(99),
            "over_33ms": self.values.iter().filter(|&&v| v > 33.0).count()})
    }
}

#[derive(Default)]
struct Run {
    frame: Samples,
    response: Samples,
    previous: Option<Instant>,
    last_input: Option<Instant>,
    capture: Option<serde_json::Value>,
    toolbar_ms: Option<f64>,
    peak_jobs: usize,
    atlas_ms: f64,
    texture_bytes: usize,
}

#[derive(Default)]
pub struct Session {
    run: Option<Run>,
    sampler: Option<Sampler>,
    last_closed: Option<Instant>,
    event: Option<Instant>,
    toolbar: Option<Instant>,
}

fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var_os("XSCREEN_PERF").as_deref() == Some(std::ffi::OsStr::new("1"))
    })
}

impl Session {
    pub fn active(&mut self, active: bool, jobs: usize) {
        if !enabled() {
            return;
        }
        if !active {
            self.finish();
            return;
        }
        let run = self.run.get_or_insert_default();
        self.sampler.get_or_insert_with(Sampler::start);
        run.peak_jobs = run.peak_jobs.max(jobs);
    }

    pub fn capture(&mut self, requested: Instant, studio: bool) -> Capture {
        let idle = self
            .last_closed
            .filter(|_| !studio)
            .map(|t| requested.saturating_duration_since(t));
        self.active(true, 1);
        if let Some(run) = &mut self.run {
            run.toolbar_ms = None;
        }
        Capture {
            requested,
            studio,
            idle,
            warm: crate::capture::has_cached_contexts(),
            start: requested,
            acquired: requested,
            converted: requested,
            received: requested,
            queued: requested,
            upload: enabled().then(Default::default),
            before_upload: None,
            uploaded: None,
        }
    }

    pub fn end_capture(&mut self) {
        self.finish();
    }

    pub fn visible(&mut self, t: Capture, monitors: usize, bytes: usize, windows: usize) {
        let visible = Instant::now();
        let uploaded = t.uploaded.unwrap_or(visible);
        let capture_ms = ms(t.converted - t.requested);
        let first_ms = ms(visible - t.requested);
        if capture_ms > 100.0 || first_ms > 150.0 {
            tracing::error!(
                capture_ms,
                first_ms,
                studio = t.studio,
                "capture latency target missed"
            );
        }
        if let Some(run) = &mut self.run {
            let submitted = t.upload.as_ref().and_then(|v| v.get()).copied();
            run.capture = Some(
                serde_json::json!({"from_studio": t.studio, "warm_dxgi": t.warm,
                "prior_idle_ms": t.idle.map(ms), "monitors": monitors, "windows": windows,
                "wait_ms": ms(t.start - t.requested), "acquire_ms": ms(t.acquired - t.start),
                "convert_ms": ms(t.converted - t.acquired), "queue_ms": ms(t.received - t.converted),
                "texture_queue_ms": ms(t.queued - t.received),
                "upload_submit_ms": t.before_upload.zip(submitted).map(|(a,b)| ms(b-a)),
                "paint_and_swap_ms": submitted.map(|at| ms(uploaded-at)),
                "upload_and_paint_ms": ms(uploaded - t.received), "show_ms": ms(visible - uploaded),
                "capture_ms": capture_ms, "first_visible_ms": first_ms,
                "capture_ok": capture_ms <= 100.0, "visible_ok": first_ms <= 150.0}),
            );
            run.texture_bytes += bytes;
        }
    }

    pub fn input(&mut self, ctx: &egui::Context) {
        if self.run.is_none() || self.event.is_some() {
            return;
        }
        let moving = ctx.input(|i| {
            i.events.iter().any(|e| match e {
                egui::Event::PointerMoved(_) => i.pointer.any_down(),
                egui::Event::MouseWheel { .. } | egui::Event::Zoom(_) => true,
                _ => false,
            })
        });
        if moving {
            self.event = Some(Instant::now());
        }
    }

    pub fn toolbar(&mut self) {
        if self.run.as_ref().is_some_and(|r| r.toolbar_ms.is_none()) && self.toolbar.is_none() {
            self.toolbar = Some(Instant::now());
        }
    }

    // eframe's immediate glow viewport has submitted and swapped by return.
    pub fn painted(&mut self, ctx: &egui::Context) {
        let Some(run) = &mut self.run else { return };
        let now = Instant::now();
        if let Some(start) = self.toolbar.take() {
            run.toolbar_ms = Some(ms(now - start));
        }
        if let Some(event) = self.event.take() {
            if let (Some(last), Some(prev)) = (run.last_input, run.previous)
                && event.saturating_duration_since(last) < Duration::from_millis(250)
            {
                run.frame.values.push(ms(now - prev));
            }
            run.response.values.push(ms(now - event));
            run.previous = Some(now);
            run.last_input = Some(event);
        }
        let (atlas, bytes) = ctx
            .data_mut(|d| d.remove_temp::<(f64, usize)>(egui::Id::new("perf_upload")))
            .unwrap_or_default();
        run.atlas_ms += atlas;
        run.texture_bytes += bytes;
        if run.response.values.len() >= 32768 {
            self.finish();
        }
    }

    fn finish(&mut self) {
        let Some(mut run) = self.run.take() else {
            return;
        };
        self.last_closed = Some(Instant::now());
        let Some(sampler) = self.sampler.take() else {
            return;
        };
        let peak = sampler.peak.lock().unwrap();
        let end = memory();
        let line = serde_json::json!({"unix_s": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs(),
            "capture": run.capture, "interaction": run.frame.summary(), "input_to_swap": run.response.summary(),
            "toolbar_ms": run.toolbar_ms, "atlas_ms": run.atlas_ms, "tracked_upload_bytes": run.texture_bytes,
            "peak_jobs": run.peak_jobs, "cpu_peak_pct": peak.cpu, "gpu_engine_peak_pct": peak.gpu,
            "working_set_peak_bytes": peak.memory.max(end), "working_set_end_bytes": end});
        drop(peak);
        drop(sampler);
        if let Some(dir) = std::env::var_os("APPDATA") {
            let path = std::path::PathBuf::from(dir).join("xscreen/perf.jsonl");
            crate::cap_log_file(&path, 1024 * 1024, 512 * 1024);
            if let Ok(mut out) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
            {
                let _ = writeln!(out, "{line}");
            }
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.finish();
    }
}

pub fn upload(ctx: &egui::Context, bytes: usize, atlas: Duration) {
    if enabled() {
        ctx.data_mut(|d| {
            let value = d.get_temp_mut_or_default::<(f64, usize)>(egui::Id::new("perf_upload"));
            value.0 += ms(atlas);
            value.1 += bytes;
        });
    }
}

fn process_memory() -> PROCESS_MEMORY_COUNTERS {
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    unsafe {
        let _ = GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut counters,
            size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        );
    }
    counters
}

fn memory() -> usize {
    process_memory().WorkingSetSize
}

#[cfg(test)]
pub fn peak_working_set() -> usize {
    process_memory().PeakWorkingSetSize
}

fn cpu_time() -> Option<u64> {
    let [mut created, mut ended, mut kernel, mut user] = [FILETIME::default(); 4];
    unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut ended,
            &mut kernel,
            &mut user,
        )
        .ok()?;
    }
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    Some(ticks(kernel) + ticks(user))
}

#[derive(Default)]
struct Peak {
    memory: usize,
    cpu: Option<f64>,
    gpu: Option<f64>,
}
struct Sampler {
    peak: Arc<Mutex<Peak>>,
    _stop: mpsc::Sender<()>,
}

impl Sampler {
    fn start() -> Self {
        let (_stop, rx) = mpsc::channel();
        let peak = Arc::new(Mutex::new(Peak {
            memory: memory(),
            ..Default::default()
        }));
        let out = peak.clone();
        std::thread::spawn(move || {
            let cores = std::thread::available_parallelism().map_or(1, usize::from) as f64;
            let mut prev = (Instant::now(), cpu_time());
            let gpu = Gpu::open();
            while let Err(mpsc::RecvTimeoutError::Timeout) =
                rx.recv_timeout(Duration::from_millis(500))
            {
                let next = (Instant::now(), cpu_time());
                let cpu = prev.1.zip(next.1).map(|(a, b)| {
                    (b - a) as f64 / 100_000.0 / (next.0 - prev.0).as_secs_f64() / cores
                });
                prev = next;
                let usage = gpu.as_ref().and_then(Gpu::sample);
                let mut peak = out.lock().unwrap();
                peak.memory = peak.memory.max(memory());
                if cpu > peak.cpu {
                    peak.cpu = cpu;
                }
                if usage > peak.gpu {
                    peak.gpu = usage;
                }
            }
        });
        Self { peak, _stop }
    }
}

struct Gpu {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
}
impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}
impl Gpu {
    fn open() -> Option<Self> {
        unsafe {
            let mut query = PDH_HQUERY::default();
            if PdhOpenQueryW(None, 0, &mut query) != 0 {
                return None;
            }
            let mut gpu = Self {
                query,
                counter: PDH_HCOUNTER::default(),
            };
            if PdhAddEnglishCounterW(
                query,
                w!("\\GPU Engine(*)\\Utilization Percentage"),
                0,
                &mut gpu.counter,
            ) != 0
            {
                return None;
            }
            PdhCollectQueryData(query);
            Some(gpu)
        }
    }
    fn sample(&self) -> Option<f64> {
        let prefix = format!("pid_{}_", std::process::id());
        let (mut bytes, mut count) = (0, 0);
        unsafe {
            if PdhCollectQueryData(self.query) != 0
                || PdhGetFormattedCounterArrayW(
                    self.counter,
                    PDH_FMT_DOUBLE,
                    &mut bytes,
                    &mut count,
                    None,
                ) != PDH_MORE_DATA
            {
                return None;
            }
            let mut buf = vec![
                PDH_FMT_COUNTERVALUE_ITEM_W::default();
                (bytes as usize).div_ceil(size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>())
            ];
            if PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_DOUBLE,
                &mut bytes,
                &mut count,
                Some(buf.as_mut_ptr()),
            ) != 0
            {
                return None;
            }
            buf.iter()
                .take(count as usize)
                .filter(|v| {
                    v.FmtValue.CStatus <= 1
                        && !v.szName.is_null()
                        && v.szName.to_string().is_ok_and(|n| n.starts_with(&prefix))
                })
                .map(|v| v.FmtValue.Anonymous.doubleValue)
                .reduce(f64::max)
        }
    }
}
