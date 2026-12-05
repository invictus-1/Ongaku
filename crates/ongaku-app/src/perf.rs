//! What the self-test measures about the app itself: frame costs, memory and CPU.

/// Frame costs, kept while the self-test runs.
#[derive(Default)]
pub struct Perf {
    pub frames: u64,
    /// Time inside `App::ui` (our layout and painting calls).
    pub total: f64,
    pub worst: f64,
    /// Whole-frame CPU as eframe reports it (ours plus tessellation and GL), in ms.
    pub cpu: Vec<f32>,
    /// The slowest frames, and what was on screen.
    pub spikes: Vec<(f32, String)>,
    /// The most memory seen: working set and private bytes.
    pub peak: (u64, u64),
    /// Who asked for frames, counted while `causes_on`.
    pub causes: std::collections::BTreeMap<String, u32>,
    pub causes_on: bool,
    /// The last frame's label and time in `App::ui`, paired with eframe's figure a frame later.
    pub prev: Option<(String, f64)>,
    /// Frames still to label as the self-test's screenshot (the GPU read-back is ours, not the app's).
    pub shot_frames: u32,
    /// When eframe began this frame (its input hook), to split a slow frame's cost.
    pub hook: Option<std::time::Instant>,
    /// Textures that existed last frame, to name the ones a frame uploads.
    pub seen: std::collections::HashSet<egui::TextureId>,
}

impl Perf {
    /// eframe's whole-frame CPU for the frame before this one, which `prev` describes.
    pub fn record(&mut self, cpu_ms: f32, now: (String, f64)) {
        let Some((what, ui_ms)) = self.prev.replace(now) else { return };
        self.cpu.push(cpu_ms);
        if self.spikes.len() < 8 || self.spikes.last().is_some_and(|s| cpu_ms > s.0) {
            self.spikes.push((cpu_ms, format!("{what} ({ui_ms:.1} ms of it in App::ui)")));
            self.spikes.sort_by(|a, b| b.0.total_cmp(&a.0));
            self.spikes.truncate(8);
        }
    }

    pub fn sample_memory(&mut self) {
        let (ws, private) = memory();
        self.peak = (self.peak.0.max(ws), self.peak.1.max(private));
    }

    /// p50 / p95 / p99 / max of whole-frame CPU.
    pub fn summary(&self) -> String {
        let mut v = self.cpu.clone();
        if v.is_empty() {
            return "no frame times\n".into();
        }
        v.sort_by(f32::total_cmp);
        let q = |p: f64| v[((v.len() - 1) as f64 * p) as usize];
        let mut s = format!("frame CPU over {} frames: p50 {:.2} ms, p95 {:.2} ms, p99 {:.2} ms, max {:.2} ms\n", v.len(), q(0.5), q(0.95), q(0.99), q(1.0));
        for (ms, what) in &self.spikes {
            s += &format!("  slow frame {ms:.1} ms: {what}\n");
        }
        if !self.causes.is_empty() {
            s += "repaints asked for while paused:\n";
            for (c, n) in &self.causes {
                s += &format!("  {n} × {c}\n");
            }
        }
        s
    }
}

// ---------- start-up timeline ----------

static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
type Mark = (&'static str, f64, u64, u64);
static MARKS: std::sync::Mutex<Vec<Mark>> = std::sync::Mutex::new(Vec::new());

/// The moment the process started, for `mark`.
pub fn start(t0: std::time::Instant) {
    let _ = T0.set(t0);
}

/// Notes how long after launch `what` happened, and the memory then (a handful of marks).
pub fn mark(what: &'static str) {
    if let (Some(t0), Ok(mut m)) = (T0.get(), MARKS.lock())
        && m.len() < 48
    {
        let (ws, private) = memory();
        m.push((what, t0.elapsed().as_secs_f64() * 1000.0, ws, private));
    }
}

pub fn timeline() -> String {
    let m = MARKS.lock().map(|m| m.clone()).unwrap_or_default();
    let mut s = String::from("start-up:\n");
    let mut last = 0.0;
    for (what, at, ws, private) in m {
        s += &format!("  {at:7.1} ms (+{:6.1})  {:4.0} MB ws {:4.0} MB private  {what}\n", at - last, mb(ws), mb(private));
        last = at;
    }
    s
}

pub fn mb(b: u64) -> f64 {
    b as f64 / (1024.0 * 1024.0)
}

/// The process's working set and private bytes.
#[cfg(windows)]
pub fn memory() -> (u64, u64) {
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
    use windows::Win32::System::Threading::GetCurrentProcess;
    let mut c = PROCESS_MEMORY_COUNTERS_EX { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
    let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut c as *mut _ as *mut PROCESS_MEMORY_COUNTERS, c.cb) };
    if ok.is_ok() { (c.WorkingSetSize as u64, c.PrivateUsage as u64) } else { (0, 0) }
}

#[cfg(not(windows))]
pub fn memory() -> (u64, u64) {
    (0, 0)
}

/// CPU seconds the process has used (all threads, user and kernel).
#[cfg(windows)]
pub fn cpu_seconds() -> f64 {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let (mut a, mut b, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
    if unsafe { GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut k, &mut u) }.is_err() {
        return 0.0;
    }
    let t = |f: FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) as f64 / 1e7;
    t(k) + t(u)
}

#[cfg(not(windows))]
pub fn cpu_seconds() -> f64 {
    0.0
}
