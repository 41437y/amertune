//! One measurement of the engine's own frames for the benchmark ([`super`]), as amertune's classic version takes it (`larp-gpu/bench.rs`), with the
//! same figures by the same formulas: every frame's time between two of its presents, the card's busy share and its memory. Generated frames are
//! not counted. With none under way a frame reads one flag.

use std::sync::Mutex;
use std::time::Instant;
use std::sync::atomic::{AtomicBool, Ordering};

static ON: AtomicBool = AtomicBool::new(false);
static TAKEN: Mutex<Taken> = Mutex::new(Taken::new(0, 0));

struct Taken {
    frames_us: Vec<u32>,
    /// How many of them had each number of frames shown for one of the title's
    /// (1 without frame generation; the last place: that many or more).
    shown: [u32; 8],
    /// The card's busy share of each second, in percent.
    busy: Vec<f64>,
    /// The most of the card's memory in use at a second's end, and its budget then.
    card_mb: u64,
    budget_mb: u64,
    /// Pipelines the driver compiled: at the start those so far, then those since.
    compiled: u64,
    /// The long waits for a pipeline, likewise.
    waits: u64,
    /// The card's clock in MHz and its temperature in degrees, each second they could be read.
    sensors: Vec<(f64, f64)>,
    /// A frame was given to the window since it began: the next one's time is known.
    goes: bool,
}

impl Taken {
    const fn new(compiled: u64, waits: u64) -> Self {
        Taken { frames_us: Vec::new(), shown: [0; 8], busy: Vec::new(), card_mb: 0, budget_mb: 0, compiled, waits, sensors: Vec::new(), goes: false }
    }
}

fn taken() -> std::sync::MutexGuard<'static, Taken> {
    TAKEN.lock().unwrap_or_else(|e| e.into_inner())
}

/// What a measurement gave.
#[derive(Debug, Clone, PartialEq)]
pub struct Figures {
    pub frames: usize,
    /// The title's frames a second, over the whole measurement.
    pub fps: f64,
    /// The rate the mean of the slowest hundredth of the frames makes.
    pub low1_fps: f64,
    pub worst_ms: f64,
    /// The card's mean busy share in percent, if it was counted.
    pub busy: Option<f64>,
    pub card_mb: u64,
    pub budget_mb: u64,
    /// The frames shown for each of the title's, as most of them had it: 1 without frame generation.
    pub shown_each: u32,
    /// The pipelines compiled meanwhile, which cost frames another run would not lose again.
    pub compiled: u64,
    /// The times the title stood still for a pipeline not ready yet, compiled now or earlier.
    pub waits: u64,
    /// The card's mean clock in MHz and its highest temperature in degrees: a hot card slows down.
    pub clock_mhz: Option<f64>,
    pub hottest: Option<f64>,
    /// How much a shown frame's time differs from the one before, on average: under
    /// 1 ms over the whole run, F12's counter says "Smooth".
    pub jitter_ms: f64,
}

/// Starts a measurement; one under way starts anew.
pub fn start() {
    let mut t = taken();
    *t = Taken { frames_us: Vec::with_capacity(8192), ..Taken::new(compiled(), crate::render::long_waits()) };
    ON.store(true, Ordering::Release);
}

/// Ends it: its figures, none with under a hundred frames.
pub fn stop() -> Option<Figures> {
    ON.store(false, Ordering::Release);
    let mut t = std::mem::replace(&mut *taken(), Taken::new(0, 0));
    t.compiled = compiled().saturating_sub(t.compiled);
    t.waits = crate::render::long_waits().saturating_sub(t.waits);
    figures(&t)
}

fn compiled() -> u64 {
    crate::render::pipelines_compiled()
}

/// Whether no pipeline is being made or waited for.
/// (Not the driver's own threads: they work on for as long as somebody plays, and a run would never begin.)
pub fn pipelines_settled() -> bool {
    crate::render::pipelines_waiting() == 0
}

/// The number most frames had: frame generation stands aside for a moment now and then, which
/// must not pass for the whole measurement.
fn most_shown(shown: &[u32; 8]) -> u32 {
    (1..8).rev().max_by_key(|&n| shown[n as usize]).unwrap_or(1)
}

fn figures(t: &Taken) -> Option<Figures> {
    let shown_each = most_shown(&t.shown);
    let [low, _, worst] = frame_lows(t.frames_us.iter().map(|&us| us as f32 / 1000.0))?;
    let seconds = t.frames_us.iter().map(|&us| f64::from(us)).sum::<f64>() / 1e6;
    Some(Figures {
        frames: t.frames_us.len(),
        fps: t.frames_us.len() as f64 / seconds,
        low1_fps: 1000.0 / f64::from(low),
        worst_ms: f64::from(worst),
        busy: (!t.busy.is_empty()).then(|| t.busy.iter().sum::<f64>() / t.busy.len() as f64),
        card_mb: t.card_mb,
        budget_mb: t.budget_mb,
        shown_each,
        compiled: t.compiled,
        waits: t.waits,
        clock_mhz: (!t.sensors.is_empty()).then(|| t.sensors.iter().map(|s| s.0).sum::<f64>() / t.sensors.len() as f64),
        hottest: t.sensors.iter().map(|s| s.1).reduce(f64::max),
        jitter_ms: t.frames_us.windows(2).map(|w| f64::from(w[0].abs_diff(w[1]))).sum::<f64>()
            / (t.frames_us.len() - 1) as f64
            / 1000.0
            / f64::from(shown_each),
    })
}

/// One of the engine's frames was given to the window, with `shown` pictures shown for it (1: no frame generation).
pub(crate) fn frame(shown: u32) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    if ON.load(Ordering::Acquire) {
        let now = Instant::now();
        let last = LAST.lock().unwrap_or_else(|e| e.into_inner()).replace(now);
        let mut t = taken();
        // (The first one began before the measurement did.)
        if let Some(last) = last.filter(|_| std::mem::replace(&mut t.goes, true)) {
            t.frames_us.push(now.saturating_duration_since(last).as_micros() as u32);
            t.shown[shown.clamp(1, 7) as usize] += 1;
        }
    }
}

/// A second of the measurement is over.
pub(super) fn second() {
    if !ON.load(Ordering::Acquire) {
        return;
    }
    let (busy, memory) = (crate::render::card_busy(), crate::render::card_memory_used());
    let sensors = crate::render::card_luid().and_then(sensors);
    let mut t = taken();
    t.busy.extend(busy.map(f64::from));
    t.sensors.extend(sensors);
    if let Some([used, given]) = memory {
        t.card_mb = t.card_mb.max(used >> 20);
        t.budget_mb = given >> 20;
    }
}

/// The card's clock in MHz and temperature in degrees, as Task Manager reads them: whatever the
/// card's maker, none where its driver does not say.
fn sensors(luid: windows::Win32::Foundation::LUID) -> Option<(f64, f64)> {
    use std::ffi::c_void;
    use windows::Win32::Foundation::LUID;

    #[repr(C)]
    struct Open {
        luid: LUID,
        adapter: u32,
    }
    #[repr(C)]
    struct Query {
        adapter: u32,
        kind: u32,
        data: *mut c_void,
        size: u32,
    }
    /// `D3DKMT_NODE_PERFDATA`, of engine 0 (3D).
    #[repr(C)]
    #[derive(Default)]
    struct Node {
        engine: u32,
        card: u32,
        hertz: u64,
        most: [u64; 2],
        volts: [u32; 3],
        latency: u64,
    }
    /// `D3DKMT_ADAPTER_PERFDATA`.
    #[repr(C)]
    #[derive(Default)]
    struct Adapter {
        card: u32,
        memory: [u64; 3],
        bandwidth: [u64; 2],
        fan: u32,
        power: u32,
        /// In tenths of a degree.
        temperature: u32,
        state: u8,
    }
    const NODE: u32 = 61;
    const ADAPTER: u32 = 62;
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn D3DKMTOpenAdapterFromLuid(open: *mut Open) -> i32;
        fn D3DKMTQueryAdapterInfo(query: *const Query) -> i32;
        fn D3DKMTCloseAdapter(adapter: *const u32) -> i32;
    }

    let mut open = Open { luid, adapter: 0 };
    let (mut node, mut card) = (Node::default(), Adapter::default());
    // SAFETY: each query is given a writable record of the size it states; the adapter is closed.
    let read = unsafe {
        if D3DKMTOpenAdapterFromLuid(&raw mut open) != 0 {
            return None;
        }
        let ask = |kind, data, size: usize| {
            D3DKMTQueryAdapterInfo(&Query { adapter: open.adapter, kind, data, size: size as u32 }) == 0
        };
        let read = ask(NODE, (&raw mut node).cast(), size_of::<Node>())
            && ask(ADAPTER, (&raw mut card).cast(), size_of::<Adapter>());
        D3DKMTCloseAdapter(&raw const open.adapter);
        read
    };
    (read && node.hertz != 0 && card.temperature != 0)
        .then(|| (node.hertz as f64 / 1e6, f64::from(card.temperature) / 10.0))
}

/// The draws and the frames so far: many draws a frame tell the world from a loading screen.
pub fn draws_and_frames() -> (u64, u64) {
    let counted = crate::render::figures::counted();
    (counted.draws, counted.frames)
}

/// Whether the window in front is one of ours: behind another, the title's frames are not shown
/// the same way, and its figures say nothing.
pub fn in_front() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut pid = 0u32;
    // SAFETY: plain queries of the foreground window.
    unsafe {
        let window = GetForegroundWindow();
        !window.is_invalid() && GetWindowThreadProcessId(window, Some(&mut pid)) != 0 && pid == std::process::id()
    }
}

/// Brings the title's window to the front; false while it has none. Windows refuses it to a program
/// the player did not just act on (one started by another, as each run is): a press of Alt counts
/// as such an act, and is only sent once refused.
pub fn to_front() -> bool {
    let Some(window) = crate::system::window::handle() else { return false };
    // On a thread of its own: the windows' threads answer before the call returns.
    let _ = std::thread::Builder::new().name("pc-bench-front".into()).spawn(move || {
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VK_MENU};
        use windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
        let alt = |flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_MENU, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
        // SAFETY: a window handle (a stale one just fails) and two whole input records.
        unsafe {
            if SetForegroundWindow(window as HWND) == 0 || !in_front() {
                SendInput(2, [alt(0), alt(KEYEVENTF_KEYUP)].as_ptr(), size_of::<INPUT>() as i32);
                SetForegroundWindow(window as HWND);
            }
        }
        tracing::info!(in_front = in_front(), "benchmark: the window asked for the front");
    });
    true
}

/// The means of the slowest hundredth and thousandth, and the slowest (milliseconds); none with under a hundred.
fn frame_lows(times: impl ExactSizeIterator<Item = f32>) -> Option<[f32; 3]> {
    let count = times.len();
    if count < 100 {
        return None;
    }
    let mut samples: Vec<_> = times.collect();
    let one = count.div_ceil(100);
    let tenth = count.div_ceil(1000);
    let descending = |a: &f32, b: &f32| b.total_cmp(a);
    samples.select_nth_unstable_by(one - 1, descending);
    let tail = &mut samples[..one];
    tail.sort_unstable_by(descending);
    Some([tail.iter().sum::<f32>() / one as f32, tail[..tenth].iter().sum::<f32>() / tenth as f32, tail[0]])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_lows_match_the_sorted_tail_across_cutoffs_and_ties() {
        for n in [0usize, 99, 100, 101, 200, 999, 1000, 1001, 3600] {
            let mut times: Vec<_> = (0..n).map(|i| (i * 37 % 53 + 5) as f32).collect();
            let got = frame_lows(times.iter().copied());
            if n < 100 {
                assert_eq!(got, None);
                continue;
            }
            times.sort_by(|a, b| b.total_cmp(a));
            let mean = |k: usize| times[..k].iter().sum::<f32>() / k as f32;
            assert_eq!(got, Some([mean(n.div_ceil(100)), mean(n.div_ceil(1000)), times[0]]));
        }
    }

    #[test]
    fn the_figures_are_of_all_the_frames() {
        let mut frames_us = vec![40_000; 198];
        frames_us.extend([80_000, 120_000]);
        let t = Taken { frames_us, shown: [0, 20, 0, 180, 0, 0, 0, 0], busy: vec![90.0, 100.0], card_mb: 5000, budget_mb: 7000, compiled: 4, waits: 2, sensors: vec![(1800.0, 70.0), (1900.0, 72.5)], goes: true };
        let f = figures(&t).unwrap();
        assert_eq!(f.frames, 200);
        assert!((f.fps - 200.0 / 8.12).abs() < 1e-6);
        assert!((f.low1_fps - 10.0).abs() < 1e-3);
        assert_eq!((f.worst_ms, f.busy, f.shown_each, f.compiled, f.waits), (120.0, Some(95.0), 3, 4, 2));
        // One step of 40 ms, one of 40 more, over 199 steps and three shown frames each.
        assert!((f.jitter_ms - 80.0 / 199.0 / 3.0).abs() < 1e-9);
        assert_eq!((f.clock_mhz, f.hottest), (Some(1850.0), Some(72.5)));
        let few = Taken { frames_us: vec![40_000; 99], ..Taken::new(0, 0) };
        assert_eq!(figures(&few), None);
    }

    #[test]
    fn frame_generation_is_what_most_frames_had() {
        assert_eq!(most_shown(&[0, 1, 0, 1199, 0, 0, 0, 0]), 3, "off as it ended");
        assert_eq!(most_shown(&[0, 1200, 0, 0, 0, 0, 0, 0]), 1);
        assert_eq!(most_shown(&[0, 900, 300, 0, 0, 0, 0, 0]), 1);
        // As many of each: the lower one.
        assert_eq!(most_shown(&[0, 600, 600, 0, 0, 0, 0, 0]), 1);
    }

    /// The records' sizes as the driver kit's `d3dkmthk.h` has them; on a machine with a card,
    /// what it says is plausible.
    #[test]
    fn the_cards_sensors_read_or_are_none() {
        use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
        // SAFETY: plain queries of the first adapter.
        let luid = unsafe {
            CreateDXGIFactory1::<IDXGIFactory1>()
                .and_then(|f| f.EnumAdapters1(0))
                .and_then(|a| a.GetDesc1())
                .map(|d| d.AdapterLuid)
        };
        if let Ok(Some((mhz, degrees))) = luid.map(sensors) {
            println!("{mhz} MHz, {degrees} degrees");
            assert!((50.0..5000.0).contains(&mhz) && (5.0..120.0).contains(&degrees));
        }
    }
}
