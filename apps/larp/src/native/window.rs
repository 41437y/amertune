//! The window shown while a start of the native version makes what it needs ([`super::making`], [`super::prepare`]): what step it is at, how far, about how
//! long it still takes, and two buttons: go on without it (the work stops, what it made is kept, and the next start goes on from there) or quit
//! (nothing starts).
//!
//! The work is done in a process of its own (`tequila native-...`), which prints how far it is ([`step_line`]). That is shown as a bar, and said on
//! this process' own output each time another hundredth is done, for the launcher and for a console:
//!
//! ```text
//! PROGRESS 1234/5678 Converting the game's shaders (step 1 of 2), 21 %
//! ```
//!
//! A first start has two such windows, one after the other, and counts their steps through ([`show`]'s `among`): the player sees one preparation.
//!
//! Everything else it prints goes there as it is, and so into the launcher's log. What it looks like is `larp-gpu`'s `overlay/launch.rs`, as of the
//! window the game's own program shows after it. From Darner's `preload_ui.rs` (GPL-3.0-or-later).

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::{Duration, Instant};

use larp_gpu::overlay::words::{follow_windows, french, say, thousands};

/// A text in English and in French.
pub(super) type Text = [&'static str; 2];

fn said(of: Text) -> &'static str {
    say(of[0], of[1])
}

/// What the window says of the work it shows.
pub(super) struct Look {
    pub(super) title: Text,
    pub(super) about: Text,
    /// The button that stops the work and goes on without it, and the line that explains it.
    pub(super) play: Text,
    pub(super) play_about: Text,
}

/// How the work ended.
pub(super) enum Outcome {
    /// It ran to its end (or could not be started).
    Finished(std::io::Result<ExitStatus>),
    /// Stopped by the player, who goes on without; what was made is kept.
    PlayNow,
    /// The window was closed or "Quit" pressed: nothing is started.
    Quit,
}

/// The steps there are: the word in a [`step_line`], and what the window calls it.
pub(super) const PROGRAMS: &str = "programs";
pub(super) const PIPELINES: &str = "pipelines";
const LABELS: [(&str, &str, &str); 2] =
    [(PROGRAMS, "Converting the game's shaders", "Conversion des shaders du jeu"), (PIPELINES, "Building pipelines", "Création des pipelines")];
const STEP: &str = "step ";
/// The work's last line, and the one that says why it stopped.
pub(super) const STEPS_DONE: &str = "steps done";
pub(super) const FAILED: &str = "failed: ";
/// When set by the launcher, progress is written here instead of opening a separate Win32 window.
pub(super) const EMBED_ENV: &str = "TEQUILA_NATIVE_EMBED_DIR";

pub(super) fn clear_embed() {
    if let Some(dir) = std::env::var_os(EMBED_ENV).filter(|v| !v.is_empty()).map(std::path::PathBuf::from) {
        embed::clear(&dir);
    }
}

/// A text as JSON has it, quotes and all.
pub(super) fn json(text: &str) -> String {
    embed::json_esc(text)
}

/// A count of pipelines standing still this long gets a note.
const STILL_AFTER: Duration = Duration::from_secs(60);
/// The time left follows the pace of the last this long to twice this long: what was there already goes by at once at the start, and big
/// pipelines come in runs.
const PACE_OVER: Duration = Duration::from_secs(60);
/// No time left is said before the pace has been taken over this long, nor before one part in so many is done.
const PACE_AFTER: f64 = 20.0;
const PACE_SHARE: u64 = 20;

#[derive(Clone)]
struct Progress {
    /// So many steps of the same preparation were shown before this window's, and so many come after them.
    among: (usize, usize),
    /// 0 before the first line, then from 1, and of how many: of all.
    step: usize,
    steps: usize,
    label: &'static str,
    done: u64,
    total: u64,
    /// The pipelines made and to be made, where that is not what the bar goes by.
    pipelines: Option<(u64, u64)>,
    /// The counts the pace is taken from, for the time left: when, and how much was done. The first is one to two [`PACE_OVER`] old, once the step
    /// has run that long.
    pace: [Option<(Instant, u64)>; 2],
    /// When the step began, and when its count last changed.
    since: Option<Instant>,
    changed: Option<Instant>,
    /// The work's last line was seen.
    finished: bool,
    /// The hundredth said last.
    said: Option<(usize, u64)>,
}

impl Progress {
    const NEW: Progress = Progress {
        among: (0, 0),
        step: 0,
        steps: 0,
        label: "",
        done: 0,
        total: 0,
        pipelines: None,
        pace: [None; 2],
        since: None,
        changed: None,
        finished: false,
        said: None,
    };

    fn percent(&self) -> u64 {
        if self.finished { 100 } else { (self.done.min(self.total) * 100).checked_div(self.total).unwrap_or(0) }
    }
}

static LOOK: Mutex<Option<&'static Look>> = Mutex::new(None);
static PROGRESS: Mutex<Progress> = Mutex::new(Progress::NEW);
/// Why the work shown last stopped, as it said itself.
static WHY: Mutex<Option<String>> = Mutex::new(None);
/// The work's process ended by itself.
static ENDED: AtomicBool = AtomicBool::new(false);
/// 0: nothing chosen; 1: go on without; 2: quit.
static CHOICE: AtomicU8 = AtomicU8::new(0);
/// The button under the pointer, by the same numbers.
static HOVER: AtomicU8 = AtomicU8::new(0);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn why() -> Option<String> {
    lock(&WHY).clone()
}

/// The line that says how far the work is: step `step` of `steps`, called `label` (one of [`LABELS`]), `done` of `total` by what it costs, and the
/// pipelines made of those there are, where it makes some.
pub(super) fn step_line(step: usize, steps: usize, label: &str, (done, total): (u64, u64), pipelines: Option<(u64, u64)>) -> String {
    let counted = pipelines.map_or(String::new(), |(made, of)| format!(" {made} {of}"));
    format!("{STEP}{step} {steps} {label} {done} {total}{counted}")
}

fn read_step(text: &str, p: &mut Progress) -> Option<()> {
    let words: Vec<&str> = text.split(' ').collect();
    let (&[step, steps, label, done, total], rest) = words.split_first_chunk::<5>()?;
    let label = LABELS.into_iter().find(|l| l.0 == label)?.1;
    let (step, steps, done, total): (usize, usize, _, _) = (step.parse().ok()?, steps.parse().ok()?, done.parse().ok()?, total.parse().ok()?);
    let (step, steps) = (step + p.among.0, steps + p.among.0 + p.among.1);
    p.pipelines = match rest {
        [made, of] => Some((made.parse().ok()?, of.parse().ok()?)),
        _ => None,
    };
    let now = Instant::now();
    if p.step != step {
        p.pace = [None; 2];
        (p.since, p.changed) = (Some(now), Some(now));
    }
    if done > 0 {
        match p.pace {
            [None, _] => p.pace = [Some((now, done)); 2],
            [_, Some((when, _))] if now.duration_since(when) >= PACE_OVER => p.pace = [p.pace[1], Some((now, done))],
            _ => {}
        }
    }
    if (p.done, p.total) != (done, total) {
        p.changed = Some(now);
    }
    (p.step, p.steps, p.label, p.done, p.total) = (step, steps, label, done, total);
    Some(())
}

/// Takes in a line the work printed. What is to be said of it here: a line of progress only each hundredth, any other as it is.
fn note(line: &str, p: &mut Progress) -> Option<String> {
    let line = line.trim_end();
    if let Some(step) = line.strip_prefix(STEP)
        && read_step(step, p).is_some()
    {
        let now = (p.step, p.percent());
        if p.total == 0 || p.said == Some(now) {
            return None;
        }
        p.said = Some(now);
        return Some(format!("PROGRESS {}/{} {} (step {} of {}), {} %", p.done.min(p.total), p.total, p.label, p.step, p.steps, now.1));
    }
    if let Some(why) = line.strip_prefix(FAILED) {
        *lock(&WHY) = Some(why.to_owned());
    }
    if line == STEPS_DONE {
        p.finished = true;
        return None;
    }
    Some(line.to_owned())
}

/// `n` with a comma every three digits.
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(thousands());
        }
        out.push(c);
    }
    out
}

/// "about 32 min left" from the step's recent pace, once there is enough of it to go by.
fn time_left(p: &Progress, now: Instant) -> Option<String> {
    let (when, was) = p.pace[0]?;
    let secs = now.duration_since(when).as_secs_f64();
    if secs < PACE_AFTER || p.done <= was || p.total <= p.done || p.done.saturating_mul(PACE_SHARE) < p.total {
        return None;
    }
    let left = secs * (p.total - p.done) as f64 / (p.done - was) as f64;
    let of = if p.step < p.steps { say(" in this step", " pour cette étape") } else { "" };
    Some(match (left < 90.0, french()) {
        (true, false) => format!("about a minute left{of}"),
        (true, true) => format!("environ une minute{of}"),
        (false, false) => format!("about {:.0} min left{of}", left / 60.0),
        (false, true) => format!("environ {:.0} min{of}", left / 60.0),
    })
}

/// "7:05" or "1:02:09".
fn clock(secs: u64) -> String {
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// The lines of the window: the step with the time in it, the count under the bar, and what it is doing.
fn lines(p: &Progress, now: Instant) -> (String, String, String) {
    if p.finished {
        return (say("Done", "Terminé").into(), "100 %".into(), String::new());
    }
    if p.step == 0 {
        return (say("Getting started", "Démarrage").into(), say("Reading what is already made", "Lecture de ce qui est déjà fait").into(), String::new());
    }
    let label = LABELS.iter().find(|l| l.1 == p.label).map_or(p.label, |l| say(l.1, l.2));
    let mut step = if french() { format!("Étape {} sur {} : {label}", p.step, p.steps) } else { format!("Step {} of {}: {label}", p.step, p.steps) };
    if let Some(began) = p.since {
        step.push_str(&format!("  ({} {})", clock(now.duration_since(began).as_secs()), say("in this step", "sur cette étape")));
    }
    if p.total == 0 {
        return (step, say("Counting", "Comptage").into(), String::new());
    }
    let mut count = match p.pipelines {
        Some((made, of)) => format!("{} {} {} pipelines  ({} %)", grouped(made), say("of", "sur"), grouped(of), p.percent()),
        None => format!("{} %", p.percent()),
    };
    if let Some(left) = time_left(p, now) {
        count.push_str("  ");
        count.push_str(&left);
    }
    let still = p.changed.map(|c| now.duration_since(c)).filter(|quiet| *quiet >= STILL_AFTER);
    let doing = match (p.pipelines, still) {
        (None, _) if p.among.1 > 0 && p.step + p.among.1 == p.steps => {
            say("Next: building pipelines. You can leave those for later and play.", "Ensuite : les pipelines. Vous pourrez les laisser pour plus tard et jouer.").into()
        }
        (None, _) => String::new(),
        (_, None) => say("Making pipelines. A slow one can take seconds.", "Certains pipelines demandent plusieurs secondes.").into(),
        (_, Some(quiet)) if french() => format!("Toujours en cours : rien de nouveau depuis {} s, les gros pipelines sont longs.", quiet.as_secs()),
        (_, Some(quiet)) => format!("Still working: no new count for {} s. Large pipelines take a while.", quiet.as_secs()),
    };
    (step, count, doing)
}

fn read_lines(from: impl Read, mut each: impl FnMut(&str)) {
    let (mut from, mut bytes) = (BufReader::new(from), Vec::new());
    while from.read_until(b'\n', &mut bytes).is_ok_and(|n| n > 0) {
        each(String::from_utf8_lossy(&bytes).trim_end_matches(['\n', '\r']));
        bytes.clear();
    }
}

/// Runs the process and shows how far it is until it ends or the player chooses. Without a window (none could be made) it runs to its end. `among`: so
/// many steps of the same preparation came before, and so many come after.
pub(super) fn show(mut command: Command, look: &'static Look, among: (usize, usize)) -> Outcome {
    use std::os::windows::process::CommandExt;
    // The player's other programs go first.
    const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x4000;
    // (The launcher reads the lines of `state.json`, "Step 1 of 2" among them, and has its own words for the player: those stay English.)
    if std::env::var_os(EMBED_ENV).is_none_or(|v| v.is_empty()) {
        follow_windows();
    }
    *lock(&LOOK) = Some(look);
    *lock(&WHY) = None;
    *lock(&PROGRESS) = Progress { among, ..Progress::NEW };
    ENDED.store(false, Ordering::Relaxed);
    CHOICE.store(0, Ordering::Relaxed);
    HOVER.store(0, Ordering::Relaxed);
    // (The file of `LARP_LOG_FILE` is this process' own.)
    command.env_remove("LARP_LOG_FILE").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    command.creation_flags(super::CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(e) => return Outcome::Finished(Err(e)),
    };
    // Whoever ends this process (the launcher's Stop) ends the work with it.
    let bound = super::follow::Bound::new(&child);
    if let Err(why) = &bound {
        println!("native         the work goes on if this process is ended: {why}");
    }
    // `writeln!`, not `println!`: a console that is gone must not end the start.
    let out = child.stdout.take().map(|out| {
        std::thread::spawn(move || {
            read_lines(out, |line| {
                let says = note(line, &mut lock(&PROGRESS));
                if let Some(says) = says {
                    let _ = writeln!(std::io::stdout(), "{says}");
                }
            });
            ENDED.store(true, Ordering::Relaxed);
        })
    });
    let err = child.stderr.take().map(|err| {
        std::thread::spawn(move || {
            read_lines(err, |line| {
                let _ = writeln!(std::io::stderr(), "{line}");
            });
        })
    });
    let embed_dir = std::env::var_os(EMBED_ENV).filter(|v| !v.is_empty()).map(std::path::PathBuf::from);
    if let Some(dir) = &embed_dir {
        embed::show(dir);
    } else {
        shown::show();
    }
    // Stopping the process closes its output and sets ENDED too: the state at the decision counts.
    let (choice, ended) = (CHOICE.load(Ordering::Relaxed), ENDED.load(Ordering::Relaxed));
    let resolved = resolve(choice, ended);
    if !ended {
        // It makes pipelines in a process of its own: all of them go.
        match &bound {
            Ok(bound) => bound.end(),
            Err(_) => _ = child.kill(),
        }
    }
    let status = child.wait();
    for reader in [out, err].into_iter().flatten() {
        let _ = reader.join();
    }
    if let Some(dir) = &embed_dir {
        match resolved {
            Resolved::Quit => embed::clear(dir),
            Resolved::PlayNow | Resolved::Finished if among.1 == 0 => embed::write_starting(dir, look),
            Resolved::PlayNow | Resolved::Finished => {}
        }
    }
    match resolved {
        Resolved::PlayNow => Outcome::PlayNow,
        Resolved::Quit => Outcome::Quit,
        Resolved::Finished => Outcome::Finished(status),
    }
}

/// What comes of a `choice` made when the work had `ended` or not. "Play now" after the end is not a stop: everything was made.
fn resolve(choice: u8, ended: bool) -> Resolved {
    match choice {
        1 if !ended => Resolved::PlayNow,
        2 => Resolved::Quit,
        _ => Resolved::Finished,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Resolved {
    Finished,
    PlayNow,
    Quit,
}

/// The window itself: a layered one without a frame, held by any place where there is nothing to press.
mod shown {
    use super::{CHOICE, ENDED, HOVER, Look, Progress, lines, lock, said, say, time_left};
    use larp_gpu::overlay::launch::{self, Launch, Press};
    use std::sync::Mutex;
    use std::sync::atomic::Ordering;
    use std::time::Instant;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    /// What stood in it last: the same is not painted again.
    static LAST: Mutex<Option<Says>> = Mutex::new(None);

    fn scale() -> f32 {
        // SAFETY: a plain query.
        unsafe { GetDpiForSystem() }.max(96) as f32 / 96.0
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    /// All that changes in it.
    #[derive(Clone, PartialEq)]
    pub(super) struct Says {
        step: String,
        count: String,
        left: String,
        note: String,
        part: Option<f32>,
        over: u8,
    }

    impl Says {
        pub(super) fn of(p: &Progress, over: u8, now: Instant) -> Says {
            let (step, count, note) = lines(p, now);
            let left = if p.finished { None } else { time_left(p, now) }.unwrap_or_default();
            // (The launcher has the two in one line.)
            let count = count.strip_suffix(&*left).unwrap_or(&count).trim_end().to_owned();
            let part = if p.finished { Some(1.0) } else { (p.total > 0).then(|| p.done.min(p.total) as f32 / p.total as f32) };
            Says { step, count, left, note, part, over }
        }

        pub(super) fn window<'a>(&'a self, look: &Look) -> Launch<'a> {
            Launch {
                title: said(look.title),
                step: &self.step,
                part: self.part,
                count: &self.count,
                left: &self.left,
                note: &self.note,
                about: said(look.about),
                play: Some([said(look.play), said(look.play_about)]),
                quit: Some(say("Quit", "Quitter")),
                over: [Press::None, Press::Play, Press::Quit, Press::Close][usize::from(self.over.min(3))],
            }
        }
    }

    fn at(x: i32, y: i32) -> Press {
        let Some(look) = *lock(&super::LOOK) else { return Press::None };
        let says = Says::of(&lock(&super::PROGRESS), 0, Instant::now());
        launch::press(&says.window(look), scale(), [x as f32, y as f32])
    }

    /// Paints it anew where anything in it is another.
    fn show_now(hwnd: HWND) {
        let Some(look) = *lock(&super::LOOK) else { return };
        let says = Says::of(&lock(&super::PROGRESS), HOVER.load(Ordering::Relaxed), Instant::now());
        if lock(&LAST).as_ref() == Some(&says) {
            return;
        }
        let ([w, h], texels) = launch::paint(&says.window(look), scale());
        // SAFETY: a memory DC with a bitmap of that size, whose rows are filled while it lives; all is given back here.
        unsafe {
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER { biSize: 40, biWidth: w as i32, biHeight: -(h as i32), biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            if !bitmap.is_null() && !bits.is_null() {
                std::ptr::copy_nonoverlapping(texels.as_ptr(), bits.cast::<u32>(), texels.len());
                let old = SelectObject(dc, bitmap);
                let size = SIZE { cx: w as i32, cy: h as i32 };
                let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
                let none = std::ptr::null_mut();
                if UpdateLayeredWindow(hwnd, none, std::ptr::null(), &size, dc, &POINT { x: 0, y: 0 }, 0, &blend, ULW_ALPHA) != 0 {
                    *lock(&LAST) = Some(says);
                }
                SelectObject(dc, old);
                DeleteObject(bitmap);
            }
            DeleteDC(dc);
        }
    }

    unsafe extern "system" fn proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        let point = || ((lparam & 0xFFFF) as i16 as i32, (lparam >> 16 & 0xFFFF) as i16 as i32);
        // SAFETY: Windows calls this on the thread that made the window, with that window.
        unsafe {
            match message {
                WM_TIMER => {
                    if ENDED.load(Ordering::Relaxed) {
                        DestroyWindow(hwnd);
                    } else {
                        // (The pointer may have gone: nobody says so.)
                        let mut p = POINT { x: 0, y: 0 };
                        if GetCursorPos(&mut p) != 0 && WindowFromPoint(p) != hwnd {
                            HOVER.store(0, Ordering::Relaxed);
                        }
                        show_now(hwnd);
                    }
                    return 0;
                }
                // Held like by its title everywhere but where one can press it.
                WM_NCHITTEST => {
                    let (x, y) = point();
                    let mut r: RECT = std::mem::zeroed();
                    GetWindowRect(hwnd, &mut r);
                    let over = at(x - r.left, y - r.top);
                    if HOVER.swap(over as u8, Ordering::Relaxed) != over as u8 {
                        show_now(hwnd);
                    }
                    return if over == Press::None { HTCAPTION } else { HTCLIENT } as LRESULT;
                }
                // (No key does it: the window comes to the front when it opens, and an Enter meant for another one would leave everything unmade.)
                WM_LBUTTONUP => {
                    let (x, y) = point();
                    let choice = match at(x, y) {
                        Press::None => return 0,
                        Press::Play => 1,
                        Press::Quit | Press::Close => 2,
                    };
                    CHOICE.store(choice, Ordering::Relaxed);
                    DestroyWindow(hwnd);
                    return 0;
                }
                WM_CLOSE => {
                    CHOICE.store(2, Ordering::Relaxed);
                    DestroyWindow(hwnd);
                    return 0;
                }
                WM_DESTROY => {
                    KillTimer(hwnd, 1);
                    PostQuitMessage(0);
                    return 0;
                }
                _ => {}
            }
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
    }

    /// Shows the window and returns once it is gone: the work ended, or a choice was made. Without a window it waits for the work's end.
    pub(super) fn show() {
        *lock(&LAST) = None;
        // SAFETY: a window of our own class on this thread, with its message loop.
        let made = unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let class = wide("amertune-preparing");
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(proc),
                hInstance: instance,
                hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
                lpszClassName: class.as_ptr(),
                ..std::mem::zeroed()
            };
            RegisterClassExW(&wc);
            let [w, h] = launch::size(scale()).map(|n| n as i32);
            let (x, y) = ((GetSystemMetrics(SM_CXSCREEN) - w) / 2, (GetSystemMetrics(SM_CYSCREEN) - h) / 2);
            let (none, title) = (std::ptr::null_mut(), wide("amertune native"));
            let (more, style) = (WS_EX_LAYERED | WS_EX_APPWINDOW, WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX);
            let hwnd = CreateWindowExW(more, class.as_ptr(), title.as_ptr(), style, x.max(0), y.max(0), w, h, none, none, instance, std::ptr::null());
            if hwnd.is_null() {
                println!("native         the window could not be made ({}): it goes on without", std::io::Error::last_os_error());
            } else {
                show_now(hwnd);
                SetTimer(hwnd, 1, 250, None);
                ShowWindow(hwnd, SW_SHOW);
                SetForegroundWindow(hwnd);
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            !hwnd.is_null()
        };
        while !made && !ENDED.load(Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }
}

mod embed {
    use std::path::Path;
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};

    use super::{CHOICE, ENDED, LOOK, Look, PROGRESS, Progress, lines, lock, said, say};

    pub(super) fn json_esc(s: &str) -> String {
        let mut out = String::with_capacity(s.len() + 2);
        out.push('"');
        for c in s.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if (c as u32) < 0x20 => out.push(' '),
                c => out.push(c),
            }
        }
        out.push('"');
        out
    }

    fn write_file(dir: &Path, payload: &str) {
        let _ = std::fs::create_dir_all(dir);
        let tmp = dir.join("state.tmp");
        let dst = dir.join("state.json");
        if std::fs::write(&tmp, payload).is_ok() && std::fs::rename(&tmp, &dst).is_err() {
            let _ = std::fs::write(&dst, payload);
            let _ = std::fs::remove_file(&tmp);
        }
    }

    fn write_state(dir: &Path, look: &Look, p: &Progress, now: Instant) {
        let (step_line, count_line, doing_line) = lines(p, now);
        let indeterminate = !p.finished && (p.step == 0 || p.total == 0);
        let percent = if indeterminate { 0 } else { p.percent().min(100) };
        let can_play_now = !p.finished;
        let payload = format!(
            "{{\"phase\":\"prepare\",\"title\":{},\"about\":{},\"stepLine\":{},\"countLine\":{},\"doingLine\":{},\"percent\":{},\"indeterminate\":{},\"canPlayNow\":{},\"playLabel\":{},\"playAbout\":{},\"begins\":false,\"hastens\":false}}",
            json_esc(said(look.title)),
            json_esc(said(look.about)),
            json_esc(&step_line),
            json_esc(&count_line),
            json_esc(&doing_line),
            percent,
            indeterminate,
            can_play_now,
            json_esc(said(look.play)),
            json_esc(said(look.play_about)),
        );
        write_file(dir, &payload);
    }

    pub(super) fn write_starting(dir: &Path, look: &Look) {
        let payload = format!(
            "{{\"phase\":\"prepare\",\"title\":{},\"about\":{},\"stepLine\":{},\"countLine\":{},\"doingLine\":\"\", \"percent\":100,\"indeterminate\":false,\"canPlayNow\":false,\"playLabel\":{},\"playAbout\":{},\"begins\":true,\"hastens\":false}}",
            json_esc(said(look.title)),
            json_esc(said(look.about)),
            json_esc(say("The game is starting\u{2026}", "Le jeu démarre\u{2026}")),
            json_esc("100 %"),
            json_esc(said(look.play)),
            json_esc(said(look.play_about)),
        );
        write_file(dir, &payload);
    }

    pub(super) fn clear(dir: &Path) {
        let _ = std::fs::remove_file(dir.join("state.json"));
        let _ = std::fs::remove_file(dir.join("state.tmp"));
        let _ = std::fs::remove_file(dir.join("action.txt"));
    }

    pub(super) fn show(dir: &Path) {
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::remove_file(dir.join("action.txt"));
        let Some(look) = *lock(&LOOK) else { return };
        loop {
            let p = lock(&PROGRESS).clone();
            write_state(dir, look, &p, Instant::now());
            if let Ok(action) = std::fs::read_to_string(dir.join("action.txt")) {
                let _ = std::fs::remove_file(dir.join("action.txt"));
                match action.trim() {
                    "play" => {
                        CHOICE.store(1, Ordering::Relaxed);
                        break;
                    }
                    "quit" => {
                        CHOICE.store(2, Ordering::Relaxed);
                        break;
                    }
                    _ => {}
                }
            }
            if ENDED.load(Ordering::Relaxed) || CHOICE.load(Ordering::Relaxed) != 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(given: &[&str]) -> Progress {
        let mut p = Progress::NEW;
        given.iter().for_each(|line| _ = note(line, &mut p));
        p
    }

    #[test]
    fn the_work_says_its_steps() {
        let now = Instant::now();
        assert_eq!(lines(&Progress::NEW, now).0, "Getting started");
        let p = after(&[&step_line(2, 2, PROGRAMS, (30, 120), None)]);
        assert_eq!((p.step, p.done, p.total), (2, 30, 120));
        let (step, count, doing) = lines(&p, now);
        assert!(step.starts_with("Step 2 of 2: Converting the game's shaders"), "{step}");
        assert_eq!((&*count, &*doing), ("25 %", ""));
        // The bar goes by the work, the count by the pipelines.
        let p = after(&[&step_line(1, 1, PIPELINES, (500, 1000), Some((7000, 99000)))]);
        assert_eq!(lines(&p, now).1, "7,000 of 99,000 pipelines  (50 %)");
        assert_eq!(after(&["step 1 1 nosuchstep 1 2", "step 1", "step 1 1 pipelines x 2"]).step, 0);
        assert_eq!(lines(&after(&[&step_line(1, 1, PIPELINES, (0, 0), None)]), now).1, "Counting");
        let p = after(&[&step_line(1, 1, PIPELINES, (1, 1), None), "steps done\r"]);
        assert_eq!(lines(&p, now), ("Done".into(), "100 %".into(), String::new()));
    }

    #[test]
    fn the_launcher_hears_each_hundredth_once_and_everything_else() {
        let mut p = Progress::NEW;
        let mut says = |line: &str| note(line, &mut p);
        assert_eq!(says(&step_line(1, 1, PROGRAMS, (0, 0), None)), None);
        assert_eq!(says(&step_line(1, 1, PROGRAMS, (210, 1000), None)).unwrap(), "PROGRESS 210/1000 Converting the game's shaders (step 1 of 1), 21 %");
        assert_eq!(says(&step_line(1, 1, PROGRAMS, (211, 1000), None)), None);
        assert!(says(&step_line(1, 1, PROGRAMS, (220, 1000), None)).unwrap().ends_with(" 22 %"));
        assert_eq!(says("made by hand\r").as_deref(), Some("made by hand"));
        assert_eq!(says(STEPS_DONE), None);
    }

    #[test]
    fn two_windows_count_as_one_preparation() {
        let now = Instant::now();
        let mut first = Progress { among: (0, 1), ..Progress::NEW };
        assert_eq!(note(&step_line(1, 1, PROGRAMS, (210, 1000), None), &mut first).unwrap(), "PROGRESS 210/1000 Converting the game's shaders (step 1 of 2), 21 %");
        let ago = now.checked_sub(Duration::from_secs(100)).map(|when| (when, 0));
        let (step, count, doing) = lines(&Progress { pace: [ago, None], ..first }, now);
        assert!(step.starts_with("Step 1 of 2: ") && count == "21 %  about 6 min left in this step" && doing.starts_with("Next: "), "{step} | {count} | {doing}");
        let mut second = Progress { among: (1, 0), ..Progress::NEW };
        assert!(note(&step_line(1, 1, PIPELINES, (1, 100), Some((5, 500))), &mut second).unwrap().ends_with("Building pipelines (step 2 of 2), 1 %"));
        assert!(lines(&second, now).2.starts_with("Making pipelines"));
    }

    #[test]
    fn the_window_says_how_long() {
        let now = Instant::now();
        let from = |secs, was| [now.checked_sub(Duration::from_secs(secs)).map(|when| (when, was)), None];
        let p = Progress { step: 1, steps: 1, done: 21000, total: 84000, pace: from(100, 17500), ..Progress::NEW };
        assert_eq!(lines(&p, now).1, "25 %  about 30 min left");
        // Too early to say; the slow ones at the start say nothing about the rest; and nothing new since the pace began.
        for (done, pace) in [(9000, from(2, 1)), (1056, from(100, 1)), (21000, from(90, 21000))] {
            assert_eq!(time_left(&Progress { done, pace, ..p.clone() }, now), None);
        }
        let ago = |s: u64| now.checked_sub(Duration::from_secs(s));
        let p = Progress { pipelines: Some((1, 9)), since: ago(125), changed: ago(30), pace: [None; 2], ..p };
        assert!(lines(&p, now).0.ends_with("(2:05 in this step)"));
        assert!(lines(&p, now).2.starts_with("Making pipelines"));
        assert!(lines(&Progress { changed: ago(90), ..p }, now).2.starts_with("Still working: no new count for 90 s."));
        assert_eq!([clock(5), clock(725), clock(3729)], ["0:05", "12:05", "1:02:09"]);
        assert_eq!([grouped(999), grouped(83559), grouped(1000000)], ["999", "83,559", "1,000,000"]);
    }

    #[test]
    fn a_choice_and_the_end_make_the_outcome() {
        assert_eq!([resolve(0, true), resolve(0, false)], [Resolved::Finished; 2]);
        assert_eq!([resolve(1, false), resolve(1, true)], [Resolved::PlayNow, Resolved::Finished]);
        assert_eq!([resolve(2, false), resolve(2, true)], [Resolved::Quit; 2]);
    }

    #[test]
    fn embed_writes_state_and_handles_actions() {
        let dir = std::env::temp_dir().join(format!("tequila-win-embed-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = after(&[&step_line(1, 2, PIPELINES, (50, 100), Some((40000, 80000)))]);
        embed::write_starting(&dir, &super::super::PREPARING);
        let starting = std::fs::read_to_string(dir.join("state.json")).unwrap();
        assert!(starting.contains("\"begins\":true") && starting.contains("\"percent\":100"), "{starting}");
        embed::clear(&dir);
        assert!(!dir.join("state.json").exists());
        assert_eq!(p.percent(), 50);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Paints every state; with `TEQUILA_TEST_PICTURE`, a folder, as pictures to look at.
    #[test]
    fn every_state_is_painted() {
        use larp_gpu::overlay::launch;
        // (The pictures in the language of LARP_LANGUAGE; run alone, for the other tests read English.)
        if std::env::var_os("TEQUILA_TEST_PICTURE").is_some() {
            follow_windows();
        }
        let now = Instant::now();
        let half = after(&[&step_line(1, 1, PIPELINES, (500, 1000), Some((41000, 83559)))]);
        let pace = [now.checked_sub(Duration::from_secs(100)).map(|when| (when, 0)), None];
        let first = Progress { among: (0, 1), step: 1, steps: 2, label: LABELS[0].1, done: 300, total: 1000, pace, ..Progress::NEW };
        for (n, p) in [Progress::NEW, half, after(&[STEPS_DONE]), first].into_iter().enumerate() {
            let look = [&super::super::MAKING_FIRST, &super::super::PREPARING, &super::super::MAKING, &super::super::UPDATING][n];
            let says = shown::Says::of(&p, u8::from(n == 1), now);
            let ([w, h], texels) = launch::paint(&says.window(look), 1.5);
            assert_eq!((w * h) as usize, texels.len());
            assert!(texels[0] >> 24 == 0 && texels[(h / 2 * w + w / 2) as usize] >> 24 == 255, "round corners, and nothing seen through the rest");
            // What stands above the buttons is what one presses there.
            let on = |x: f32| launch::press(&says.window(look), 1.5, [x * 1.5, (launch::SIZE[1] - 42.0) * 1.5]);
            assert_eq!((on(launch::SIZE[0] - 60.0), on(40.0)), (launch::Press::Play, launch::Press::None));
            if let Some(to) = std::env::var_os("TEQUILA_TEST_PICTURE") {
                let rgb: Vec<u8> = texels.iter().flat_map(|t| [(t >> 16) as u8, (t >> 8) as u8, *t as u8]).collect();
                std::fs::write(std::path::Path::new(&to).join(format!("depart-{n}.ppm")), [format!("P6 {w} {h} 255\n").as_bytes(), &rgb].concat()).unwrap();
            }
        }
    }
}
