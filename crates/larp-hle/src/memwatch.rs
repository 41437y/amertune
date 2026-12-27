//! The PC's memory, followed while the title runs: a line in the log about every 30 s (every
//! 10 s while little is free) and the state in every crash report, and a notice at the top of
//! the picture when the PC is nearly out of RAM while the player's other open programs hold
//! 1 GB or more of it: closing them is all the player can do about it. Windows, its services
//! and what the card keeps in RAM do not count ([`open_programs`]).
//!
//! Only totals: no program is named, here or in a report. One thread of its own looks every
//! 2 s, with two calls of the system that read counters; the programs are added up only
//! while the notice may be due. `LARP_RAM_WARNING=0` (F10) keeps
//! the notice away; the log's lines stay.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use larp_gpu::overlay::{self, Band, Panel, Row, Span, Tone};

const MIB: u64 = 1 << 20;
const GIB: u64 = 1 << 30;

/// Between two looks.
const LOOK: Duration = Duration::from_secs(2);
/// Between two lines of the log, and while less than [`LITTLE`] is free.
const LINE: Duration = Duration::from_secs(30);
const LINE_LOW: Duration = Duration::from_secs(10);
const LITTLE: u64 = 3 * GIB / 2;

/// The notice comes with less than this free...
const LOW: u64 = GIB;
/// ...while the other open programs hold this much...
const APPS: u64 = GIB;
/// ...for this long, all of it in play...
const LOW_FOR: Duration = Duration::from_secs(10);
/// ...this long after the world came up: what a load takes for a while is not the PC's state.
const SETTLE: Duration = Duration::from_secs(30);
/// Shown this long, and not again before [`AGAIN`].
const SHOWN: Duration = Duration::from_secs(8);
const AGAIN: Duration = Duration::from_secs(600);

/// The memory at one look, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Memory {
    /// The PC's RAM, and what of it is free.
    total: u64,
    free: u64,
    /// What can still be committed (RAM and page file).
    commit_left: u64,
    /// What of the RAM this process holds.
    ours: u64,
}

impl Memory {
    /// What everything but the game holds: Windows, the card's share and the programs.
    fn others(&self) -> u64 {
        self.total.saturating_sub(self.free).saturating_sub(self.ours)
    }

    fn now() -> Option<Memory> {
        use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        let mut p = PROCESS_MEMORY_COUNTERS { cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
        // SAFETY: two sized structures, and our own process.
        let read = unsafe { GlobalMemoryStatusEx(&mut m) != 0 && K32GetProcessMemoryInfo(GetCurrentProcess(), &mut p, p.cb) != 0 };
        read.then_some(Memory {
            total: m.ullTotalPhys,
            free: m.ullAvailPhys,
            commit_left: m.ullAvailPageFile,
            ours: p.WorkingSetSize as u64,
        })
    }

    fn line(&self) -> String {
        format!(
            "free RAM {} of {} MB, commit left {} MB, this game {} MB, everything else {} MB",
            self.free / MIB,
            self.total / MIB,
            self.commit_left / MIB,
            self.ours / MIB,
            self.others() / MIB
        )
    }
}

/// The RAM of the programs the player can close, in bytes: those of this Windows session
/// whose file is neither Windows' nor beside ours, each for the RAM it alone holds. One that
/// cannot be asked (a service, another user's) is left out. `None`: not read.
fn open_programs() -> Option<u64> {
    let ours = std::env::current_exe().ok()?;
    let ours = ours.parent()?.to_string_lossy().to_lowercase();
    let windows = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_owned()).to_lowercase();
    let mine = std::process::id();
    let all = processes()?;
    let session = all.iter().find(|p| p.id == mine)?.session;
    Some(all.iter().filter(|p| p.session == session && p.id != mine && path_of(p.id).is_some_and(|f| closable(&f, &windows, &ours))).map(|p| p.held).sum())
}

/// Whether a program at `path` is one of the player's own.
fn closable(path: &str, windows: &str, ours: &str) -> bool {
    let path = path.to_lowercase();
    let under = |dir: &str| path.strip_prefix(dir.trim_end_matches('\\')).is_some_and(|rest| rest.starts_with('\\'));
    !under(windows) && !under(ours)
}

struct Process {
    id: u32,
    session: u32,
    /// The RAM it alone holds.
    held: u64,
}

// Declared here and not asked of the `windows-sys` crate: one feature more there gives new names to
// every function of the crates that use it, and the profile the release builds are optimised with
// (PGO) no longer knows any of them, without a word from the compiler (as in `radio/mf.rs`).
#[link(name = "ntdll", kind = "raw-dylib")]
unsafe extern "system" {
    fn NtQuerySystemInformation(class: i32, out: *mut std::ffi::c_void, bytes: u32, needed: *mut u32) -> i32;
}

/// Every process, as the task manager reads them: one call, nothing opened.
fn processes() -> Option<Vec<Process>> {
    const PROCESSES: i32 = 5; // SystemProcessInformation
    // SYSTEM_PROCESS_INFORMATION, 64-bit: the private working set, the process, its session;
    // then its threads, up to the next entry.
    const HELD: usize = 8;
    const ID: usize = 80;
    const SESSION: usize = 100;
    const HEAD: usize = 104;
    let mut buffer = vec![0u64; 1 << 16];
    for _ in 0..5 {
        let (bytes, mut needed) = (buffer.len() * 8, 0u32);
        // SAFETY: a buffer of the size said.
        let status = unsafe { NtQuerySystemInformation(PROCESSES, buffer.as_mut_ptr().cast(), bytes as u32, &mut needed) };
        if status < 0 {
            // Too small (it says how much), or refused.
            if needed as usize <= bytes {
                return None;
            }
            buffer = vec![0; needed as usize / 8 + (1 << 13)];
            continue;
        }
        // SAFETY: the same bytes, all written or zero.
        let all = unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), bytes) };
        let word = |at: usize| u32::from_le_bytes(all[at..at + 4].try_into().unwrap());
        let (mut out, mut at) = (Vec::new(), 0);
        while at + HEAD <= bytes {
            out.push(Process {
                id: word(at + ID),
                session: word(at + SESSION),
                held: u64::from(word(at + HELD)) | u64::from(word(at + HELD + 4)) << 32,
            });
            match word(at) {
                0 => return Some(out),
                next => at += next as usize,
            }
        }
        return None;
    }
    None
}

/// The file a process runs, if this user may ask.
fn path_of(id: u32) -> Option<String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
    let mut text = [0u16; 1024];
    let mut length = text.len() as u32;
    // SAFETY: a handle opened and closed here, and a buffer of the length said.
    let read = unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
        if process.is_null() {
            return None;
        }
        let read = QueryFullProcessImageNameW(process, 0, text.as_mut_ptr(), &mut length);
        CloseHandle(process);
        read
    };
    (read != 0).then(|| String::from_utf16_lossy(&text[..length as usize]))
}

/// When the notice comes: the times are since the start.
#[derive(Default)]
struct Alert {
    /// In play without a break since.
    playing: Option<Duration>,
    /// Little free, with much held by other programs, since.
    low: Option<Duration>,
    shown: Option<Duration>,
}

impl Alert {
    /// One look: whether to show the notice now. `apps`: what the other programs hold, asked
    /// for only when little is free in play.
    fn look(&mut self, at: Duration, playing: bool, m: &Memory, apps: impl FnOnce() -> Option<u64>) -> bool {
        if !playing {
            self.playing = None;
            self.low = None;
            return false;
        }
        let since = *self.playing.get_or_insert(at);
        if at - since < SETTLE || m.free >= LOW || apps().is_none_or(|held| held < APPS) {
            self.low = None;
            return false;
        }
        at - *self.low.get_or_insert(at) >= LOW_FOR && self.shown.is_none_or(|s| at - s >= AGAIN)
    }

    /// It is on the screen (one that found the place taken comes at a later look).
    fn showed(&mut self, at: Duration) {
        self.shown = Some(at);
    }
}

/// Whether the log's line is due.
fn line_due(since_last: Option<Duration>, m: &Memory) -> bool {
    since_last.is_none_or(|d| d >= if m.free < LITTLE { LINE_LOW } else { LINE })
}

fn wanted(value: Option<&str>) -> bool {
    !matches!(value.map(str::trim), Some("0" | "off" | "false"))
}

fn notice() -> Panel {
    let row = |band, key: &str, tone| Row {
        band,
        spans: vec![Span { column: 0, text: larp_core::i18n::text(key).to_owned(), tone }],
    };
    Panel {
        columns: 0,
        rows: vec![row(Band::Title, "ram.low.title", Tone::Heading), row(Band::Plain, "ram.low.advice", Tone::Text)],
    }
    .fit(0)
}

/// The least free RAM seen (bytes; `u64::MAX` before the first look).
static LEAST: AtomicU64 = AtomicU64::new(u64::MAX);

/// For a crash report: the memory at this moment, and the least free so far.
fn report() -> String {
    let now = Memory::now().map_or_else(|| "not read".to_owned(), |m| m.line());
    match LEAST.load(Relaxed) {
        u64::MAX => format!("  memory: {now}\n"),
        least => format!("  memory: {now}; least free RAM since the start {} MB\n", least / MIB),
    }
}

/// Starts it, before the title runs.
pub fn start() {
    larp_loader::note_in_reports(report);
    // Never over the benchmark, whose save is not the player's.
    let warns = wanted(std::env::var("LARP_RAM_WARNING").ok().as_deref()) && !larp_gpu::bench::locks_input();
    let run = move || {
        let began = Instant::now();
        let (mut alert, mut said, mut up) = (Alert::default(), None::<Duration>, None::<Duration>);
        loop {
            let at = began.elapsed();
            if let Some(m) = Memory::now() {
                LEAST.fetch_min(m.free, Relaxed);
                if line_due(said.map(|s| at - s), &m) {
                    said = Some(at);
                    tracing::info!("memory of the PC: {}", m.line());
                }
                let playing = crate::vehicle::in_play_known() && !crate::settings::menu_open();
                let mut held = 0;
                let apps = || open_programs().inspect(|&h| held = h);
                if warns && alert.look(at, playing, &m, apps) && overlay::show_notice(notice()) {
                    alert.showed(at);
                    up = Some(at);
                    tracing::info!("memory of the PC: little RAM is free and the other open programs hold {} MB, the player is told", held / MIB);
                }
            }
            if up.is_some_and(|s| at - s >= SHOWN) {
                up = None;
                overlay::hide_notice();
            }
            std::thread::sleep(LOOK);
        }
    };
    if let Err(e) = std::thread::Builder::new().name("larp-memory".into()).spawn(run) {
        tracing::warn!(error = %e, "memory of the PC: not followed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mem(total: u64, free_mib: u64, ours: u64) -> Memory {
        Memory { total: total * GIB, free: free_mib * MIB, commit_left: 20 * GIB, ours: ours * GIB }
    }

    const fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    /// The first look of a run of looks, 2 s apart from `from` to `to`, that shows the notice.
    fn first(alert: &mut Alert, from: u64, to: u64, playing: bool, m: &Memory) -> Option<u64> {
        (from..=to).step_by(2).find(|&t| alert.look(s(t), playing, m, || Some(GIB)))
    }

    #[test]
    fn it_comes_after_ten_seconds_of_little_ram_in_play() {
        let (mut a, low, fine) = (Alert::default(), mem(16, 800, 6), mem(16, 3000, 6));
        assert_eq!(first(&mut a, 0, 40, true, &fine), None);
        assert_eq!(first(&mut a, 42, 100, true, &low), Some(52));
        // Free again for one look: the ten seconds begin anew.
        let mut a = Alert::default();
        first(&mut a, 0, 40, true, &fine);
        assert_eq!(first(&mut a, 42, 50, true, &low), None);
        assert!(!a.look(s(52), true, &fine, || Some(GIB)));
        assert_eq!(first(&mut a, 54, 100, true, &low), Some(64));
    }

    #[test]
    fn never_out_of_play_nor_just_after_a_load() {
        let (mut a, low) = (Alert::default(), mem(16, 300, 6));
        assert_eq!(first(&mut a, 0, 600, false, &low), None);
        // The world is up at 602: 30 s, then the 10.
        assert_eq!(first(&mut a, 602, 700, true, &low), Some(642));
        let mut a = Alert::default();
        assert_eq!(first(&mut a, 0, 38, true, &low), None);
        assert!(!a.look(s(40), false, &low, || Some(GIB)), "a pause or a load");
        assert_eq!(first(&mut a, 42, 200, true, &low), Some(82));
    }

    #[test]
    fn at_most_once_in_ten_minutes_and_only_once_really_shown() {
        let (mut a, low) = (Alert::default(), mem(16, 500, 6));
        assert_eq!(first(&mut a, 0, 100, true, &low), Some(40));
        // Its place was taken: asked again at the next look.
        assert!(a.look(s(42), true, &low, || Some(GIB)));
        a.showed(s(42));
        assert_eq!(first(&mut a, 44, 2000, true, &low), Some(642));
    }

    #[test]
    fn only_when_open_programs_hold_a_gigabyte() {
        let look = |m: &Memory, apps: Option<u64>| {
            let mut a = Alert::default();
            (0..=600).step_by(2).find(|&t| a.look(s(t), true, m, || apps))
        };
        // The game alone, as it was on 2026-12-25: Windows and the card hold the rest.
        let low = mem(16, 700, 6);
        assert_eq!(look(&low, Some(0)), None);
        assert_eq!(look(&low, Some(GIB - 1)), None);
        assert_eq!(look(&low, Some(GIB)), Some(40));
        assert_eq!(look(&low, None), None, "not read");
        // 1 GiB free is not little, whatever they hold.
        assert_eq!(look(&mem(16, 1024, 6), Some(9 * GIB)), None);
        // Counters read at two moments never go below zero.
        assert_eq!(mem(8, 4000, 8).others(), 0);
    }

    #[test]
    fn the_programs_are_added_up_only_when_little_is_free_in_play() {
        let mut a = Alert::default();
        for t in (0..200).step_by(2) {
            assert!(!a.look(s(t), true, &mem(16, 3000, 6), || panic!("asked for")));
        }
        assert!(!a.look(s(200), false, &mem(16, 300, 6), || panic!("asked for")));
    }

    #[test]
    fn windows_and_the_game_are_not_programs_to_close() {
        let ok = |p: &str| closable(p, r"c:\windows", r"g:\games\amertune\bin");
        assert!(ok(r"C:\Program Files\Browser\browser.exe") && ok(r"C:\WindowsApps\chat.exe"));
        assert!(!ok(r"C:\Windows\explorer.exe") && !ok(r"C:\WINDOWS\System32\svchost.exe"));
        assert!(!ok(r"G:\Games\amertune\bin\larp.exe"));
    }

    #[test]
    fn a_programs_ram_is_read() {
        let me = |all: Vec<Process>| all.into_iter().find(|p| p.id == std::process::id()).expect("this process").held;
        let before = me(processes().expect("the processes"));
        let block = std::hint::black_box(vec![1u8; 64 << 20]);
        let after = me(processes().expect("the processes"));
        assert!(after >= before + (48 << 20), "{before} then {after}");
        drop(block);
        let ours = std::env::current_exe().unwrap().to_string_lossy().to_lowercase();
        assert_eq!(path_of(std::process::id()).map(|p| p.to_lowercase()), Some(ours));
        let began = Instant::now();
        let held = open_programs().expect("read");
        println!("open programs: {} MB, read in {:?}", held / MIB, began.elapsed());
        assert!(held < Memory::now().unwrap().total);
    }

    #[test]
    fn the_log_says_more_often_when_little_is_free() {
        let (fine, low) = (mem(16, 4000, 6), mem(16, 1400, 6));
        assert!(line_due(None, &fine));
        assert!(!line_due(Some(s(28)), &fine) && line_due(Some(s(30)), &fine));
        assert!(!line_due(Some(s(8)), &low) && line_due(Some(s(10)), &low));
    }

    #[test]
    fn the_option_is_on_unless_turned_off() {
        assert!(wanted(None) && wanted(Some("1")) && wanted(Some("")));
        assert!(!wanted(Some("0")) && !wanted(Some(" off ")));
    }

    #[test]
    fn the_memory_is_read_and_said_without_a_name() {
        let m = Memory::now().expect("the system's counters");
        assert!(m.total > m.free && m.ours > 0 && m.commit_left > 0);
        let text = report();
        assert!(text.starts_with("  memory: free RAM ") && text.ends_with('\n'), "{text}");
        assert!(!text.contains(".exe") && !text.contains('\\'), "{text}");
    }

    #[test]
    fn a_look_costs_nothing_to_speak_of() {
        let began = Instant::now();
        for _ in 0..1000 {
            std::hint::black_box(Memory::now());
        }
        let each = began.elapsed() / 1000;
        println!("one look: {each:?}");
        assert!(each < Duration::from_millis(1), "{each:?}");
    }

    #[test]
    fn the_notice_has_its_two_lines() {
        let p = notice();
        assert_eq!(p.rows.len(), 2);
        assert!(p.rows.iter().all(|r| !r.spans[0].text.is_empty() && !r.spans[0].text.starts_with("ram.")));
    }
}
