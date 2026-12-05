//! Self-test only: a small sampling profiler for the UI thread. When a frame runs long, a helper
//! thread pauses the UI thread every millisecond or so and notes its call stack; the report at
//! the end names the functions those slow stretches were spent in.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Where the UI thread is in its frame.
pub const BEFORE_UI: u8 = 1;
pub const IN_UI: u8 = 2;
pub const AFTER_UI: u8 = 3;
const NAMES: [&str; 4] = ["", "eframe, before App::ui", "inside App::ui", "eframe, after App::ui (painting)"];

/// A stretch shorter than this is an ordinary frame and isn't sampled.
const SLOW: Duration = Duration::from_millis(25);
const DEPTH: usize = 48;
const MAX_SAMPLES: usize = 40_000;

static PHASE: AtomicU8 = AtomicU8::new(0);
/// Off for the soak, so its CPU figures are the app's alone.
static ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
static SINCE: AtomicU64 = AtomicU64::new(0);
static BASE: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
static SAMPLES: Mutex<Vec<(u8, Vec<u64>)>> = Mutex::new(Vec::new());

fn now_us() -> u64 {
    BASE.get_or_init(Instant::now).elapsed().as_micros() as u64
}

/// Stops sampling (the helper thread then wakes only rarely).
pub fn stop() {
    ON.store(false, Ordering::Relaxed);
}

/// The UI thread notes where it is.
pub fn phase(p: u8) {
    SINCE.store(now_us(), Ordering::Relaxed);
    PHASE.store(p, Ordering::Relaxed);
}

/// Starts sampling the calling thread (the UI thread). Self-test only.
#[cfg(all(windows, target_arch = "x86_64"))]
pub fn start() {
    use windows::Win32::System::Threading::{GetCurrentThreadId, OpenThread, THREAD_GET_CONTEXT, THREAD_QUERY_INFORMATION, THREAD_SUSPEND_RESUME};
    let _ = now_us();
    let Ok(h) = (unsafe { OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION, false, GetCurrentThreadId()) }) else { return };
    let h = h.0 as isize;
    std::thread::Builder::new()
        .name("selftest sampler".into())
        .spawn(move || {
            let thread = windows::Win32::Foundation::HANDLE(h as *mut _);
            let waits = waits();
            // A stretch found waiting for events is idle until the UI thread moves on.
            let mut idle_since = u64::MAX;
            let mut hung = u64::MAX;
            loop {
                std::thread::sleep(Duration::from_millis(1));
                if !ON.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(500));
                    continue;
                }
                let p = PHASE.load(Ordering::Relaxed);
                let since = SINCE.load(Ordering::Relaxed);
                if p == 0 || since == idle_since || now_us().saturating_sub(since) < SLOW.as_micros() as u64 {
                    continue;
                }
                // Nothing here may allocate while the UI thread is paused: it could hold the heap lock.
                let mut stack = [0u64; DEPTH];
                let n = unsafe { walk(thread, &mut stack) };
                if n == 0 || PHASE.load(Ordering::Relaxed) != p {
                    continue;
                }
                if waits.iter().any(|&w| (w..w + 64).contains(&stack[0])) {
                    idle_since = since;
                    continue;
                }
                // Stuck for good: write down where, since the test will never reach its log.
                if now_us().saturating_sub(since) > 15_000_000 && hung != since {
                    hung = since;
                    if let Some(dir) = std::env::var_os("ONGAKU_SELFTEST") {
                        let _ = std::fs::write(std::path::Path::new(&dir).join("hang.txt"), describe(Some(&stack[..n])));
                    }
                }
                let Ok(mut s) = SAMPLES.lock() else { return };
                if s.len() >= MAX_SAMPLES {
                    return;
                }
                s.push((p, stack[..n].to_vec()));
            }
        })
        .ok();
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
pub fn start() {}

/// Where the system calls that wait for window messages start (each is a short stub).
#[cfg(all(windows, target_arch = "x86_64"))]
fn waits() -> Vec<u64> {
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows::core::{s, w};
    let Ok(m) = (unsafe { GetModuleHandleW(w!("win32u.dll")) }) else { return Vec::new() };
    [s!("NtUserGetMessage"), s!("NtUserMsgWaitForMultipleObjectsEx"), s!("NtUserWaitMessage")]
        .into_iter()
        .filter_map(|f| unsafe { GetProcAddress(m, f) }.map(|a| a as usize as u64))
        .collect()
}

/// Pauses `thread`, unwinds its stack into `out`, and lets it go again. Returns the depth.
#[cfg(all(windows, target_arch = "x86_64"))]
unsafe fn walk(thread: windows::Win32::Foundation::HANDLE, out: &mut [u64; DEPTH]) -> usize {
    use windows::Win32::System::Diagnostics::Debug::{CONTEXT, CONTEXT_FULL_AMD64, GetThreadContext, RtlLookupFunctionEntry, RtlVirtualUnwind, UNW_FLAG_NHANDLER};
    use windows::Win32::System::Threading::{ResumeThread, SuspendThread};
    unsafe {
        if SuspendThread(thread) == u32::MAX {
            return 0;
        }
        let mut ctx = CONTEXT { ContextFlags: CONTEXT_FULL_AMD64, ..Default::default() };
        let mut n = 0;
        if GetThreadContext(thread, &mut ctx).is_ok() {
            while n < DEPTH && ctx.Rip != 0 {
                out[n] = ctx.Rip;
                n += 1;
                let mut base = 0u64;
                let f = RtlLookupFunctionEntry(ctx.Rip, &mut base, None);
                if f.is_null() {
                    // A leaf function: the return address is on top of the stack.
                    if ctx.Rsp == 0 {
                        break;
                    }
                    ctx.Rip = *(ctx.Rsp as *const u64);
                    ctx.Rsp += 8;
                } else {
                    let (mut data, mut frame) = (std::ptr::null_mut(), 0u64);
                    RtlVirtualUnwind(UNW_FLAG_NHANDLER, base, ctx.Rip, f, &mut ctx, &mut data, &mut frame, None);
                }
            }
        }
        ResumeThread(thread);
        n
    }
}

/// The functions the slow stretches were spent in, by phase: how many samples had each one on
/// the stack, and which ones were running at the top.
#[cfg(all(windows, target_arch = "x86_64"))]
pub fn report() -> String {
    PHASE.store(0, Ordering::Relaxed);
    describe(None)
}

/// The report; `stuck` is a stack the UI thread has been in for a long time, listed in full.
#[cfg(all(windows, target_arch = "x86_64"))]
fn describe(stuck: Option<&[u64]>) -> String {
    use std::collections::{HashMap, HashSet};
    use windows::Win32::System::Diagnostics::Debug::{SYMBOL_INFOW, SYMOPT_DEFERRED_LOADS, SYMOPT_UNDNAME, SymFromAddrW, SymInitializeW, SymSetOptions};
    use windows::Win32::System::Threading::GetCurrentProcess;
    let samples = SAMPLES.lock().map(|s| s.clone()).unwrap_or_default();
    if samples.is_empty() && stuck.is_none() {
        return "sampler: no slow stretches\n".into();
    }
    let process = unsafe { GetCurrentProcess() };
    unsafe {
        SymSetOptions(SYMOPT_UNDNAME | SYMOPT_DEFERRED_LOADS);
        // Look for the .pdb beside the program.
        let dir = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.to_path_buf())).unwrap_or_default();
        let dir: Vec<u16> = dir.as_os_str().to_string_lossy().encode_utf16().chain([0]).collect();
        let _ = SymInitializeW(process, windows::core::PCWSTR(dir.as_ptr()), true);
    }
    let mut names: HashMap<u64, String> = HashMap::new();
    let mut name = |addr: u64| -> String {
        names
            .entry(addr)
            .or_insert_with(|| {
                let mut buf = vec![0u64; (std::mem::size_of::<SYMBOL_INFOW>() + 1024 * 2) / 8 + 1];
                let info = buf.as_mut_ptr() as *mut SYMBOL_INFOW;
                unsafe {
                    (*info).SizeOfStruct = std::mem::size_of::<SYMBOL_INFOW>() as u32;
                    (*info).MaxNameLen = 1024;
                    if SymFromAddrW(process, addr, None, info).is_ok() {
                        let len = ((*info).NameLen as usize).min(1024);
                        let s = std::slice::from_raw_parts((*info).Name.as_ptr(), len);
                        return String::from_utf16_lossy(s);
                    }
                }
                format!("{addr:#x}")
            })
            .clone()
    };
    let mut s = String::from("sampler (UI thread during slow stretches, ~1 sample per ms):\n");
    if let Some(stack) = stuck {
        s += "  stuck in:\n";
        for (i, &a) in stack.iter().enumerate() {
            s += &format!("    {}\n", name(if i == 0 { a } else { a - 1 }));
        }
    }
    for p in [BEFORE_UI, IN_UI, AFTER_UI] {
        let mut total = 0;
        let mut idle = 0;
        let mut inclusive: HashMap<String, u32> = HashMap::new();
        let mut top: HashMap<String, u32> = HashMap::new();
        for (_, stack) in samples.iter().filter(|(q, _)| *q == p) {
            // Return addresses point after the call: look up the byte before.
            let frames: Vec<String> = stack.iter().enumerate().map(|(i, &a)| name(if i == 0 { a } else { a - 1 })).collect();
            let waiting = frames.iter().any(|f| f.contains("GetMessage") || f.contains("MsgWaitForMultipleObjects")) && !frames.iter().any(|f| f.contains("run_ui_and_paint"));
            if waiting {
                idle += 1;
                continue;
            }
            total += 1;
            *top.entry(frames[0].clone()).or_default() += 1;
            let mut seen = HashSet::new();
            for f in frames {
                if seen.insert(f.clone()) {
                    *inclusive.entry(f).or_default() += 1;
                }
            }
        }
        if total == 0 {
            continue;
        }
        s += &format!("  {}: {total} samples ({idle} more waiting for events)\n", NAMES[p as usize]);
        let mut inc: Vec<_> = inclusive.into_iter().collect();
        inc.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        // Rust functions only (system DLLs show as their nearest export, which misleads).
        for (f, n) in inc.iter().filter(|(f, _)| f.contains("::")).take(45) {
            s += &format!("    {:5.1}%  {f}\n", 100.0 * *n as f64 / total as f64);
        }
        let mut leaf: Vec<_> = top.into_iter().collect();
        leaf.sort_by_key(|l| std::cmp::Reverse(l.1));
        s += "    running at the top:\n";
        for (f, n) in leaf.iter().take(15) {
            s += &format!("    {:5.1}%  {f}\n", 100.0 * *n as f64 / total as f64);
        }
    }
    s
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
pub fn report() -> String {
    String::new()
}
