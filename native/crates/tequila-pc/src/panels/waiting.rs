//! What the player sees while something takes minutes before the game's own window is there (docs/PC_RENDER.md, "Pipelines before play"): what is being
//! done, how far it is, how long that takes, and a button to go on without waiting.
//!
//! It is a small window of its own, painted like a panel and with a thread of its own, so that it answers while the rest works. It stays until the
//! game's window is in front. If it went before that, Windows would hand the foreground to another program, and the game would begin behind that one.
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::Ordering::{Acquire, Release};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8};
use std::sync::mpsc::channel;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION, GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, ScreenToClient,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_RETURN, VK_SPACE};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use larp_core::i18n;
use tequila_overlay::overlay::launch::{self, Launch, Press};

use super::page::Page;
use super::paint::{Canvas, paint};

/// What the player wants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Wish {
    Wait,
    /// To play now.
    GoOn,
    /// Not to play at all: the window was closed.
    End,
}

/// What stands in the window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Now {
    /// How far it is: all of it is one.
    part: f32,
    left: Option<Duration>,
    /// It is over, and the game is starting.
    begins: bool,
    /// The player wants to play now, and what the game cannot do without is still to be done.
    hastens: bool,
}

static WINDOW: AtomicIsize = AtomicIsize::new(0);
static WISH: AtomicU8 = AtomicU8::new(Wish::Wait as u8);
/// What stands there, and since when it says how long it takes.
static NOW: Mutex<(Now, Option<Instant>)> = Mutex::new((Now { part: 0.0, left: None, begins: false, hastens: false }, None));
static OVER: AtomicU8 = AtomicU8::new(Press::None as u8);
static DOWN: AtomicU8 = AtomicU8::new(Press::None as u8);
/// It is to be painted anew, and has been told so.
static STALE: AtomicBool = AtomicBool::new(false);
/// When set by the launcher, progress is written into this directory instead of opening a Win32 window.
const EMBED_ENV: &str = "TEQUILA_NATIVE_EMBED_DIR";
static EMBED: AtomicBool = AtomicBool::new(false);
static LAST_ACTION_CHECK: Mutex<Option<Instant>> = Mutex::new(None);
static LAST_STATE_WRITE: Mutex<Option<Instant>> = Mutex::new(None);

/// Messages of ours: something in it is new; it is not needed any more.
const NEW: u32 = WM_APP + 1;
const GOES: u32 = WM_APP + 2;
/// Windows': the pointer went.
const WM_MOUSELEAVE: u32 = 0x02A3;

fn now() -> MutexGuard<'static, (Now, Option<Instant>)> {
    NOW.lock().unwrap_or_else(PoisonError::into_inner)
}

// ---- What others say to it ---------------------------------------------------------------------------------------------------------------

/// Shows it. Whether it is there: without it all goes on the same, only nobody sees it.
pub(crate) fn open() -> bool {
    *now() = Default::default();
    WISH.store(Wish::Wait as u8, Release);
    if let Some(dir) = embed_dir() {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::remove_file(dir.join("action.txt"));
        EMBED.store(true, Release);
        *LAST_STATE_WRITE.lock().unwrap_or_else(PoisonError::into_inner) = None;
        *LAST_ACTION_CHECK.lock().unwrap_or_else(PoisonError::into_inner) = None;
        write_embed(&dir, &Now::default(), true);
        return true;
    }
    EMBED.store(false, Release);
    let (tell, there) = channel();
    let lives = move || {
        let window = make();
        let _ = tell.send(window.is_some());
        if window.is_some() {
            // SAFETY: messages for this thread's window, with room for one.
            unsafe {
                let mut message: MSG = std::mem::zeroed();
                while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
        }
    };
    std::thread::Builder::new().name("pc-waiting".into()).spawn(lives).is_ok() && there.recv() == Ok(true)
}

/// This part of it is done (all is one), and the rest takes so long.
pub(crate) fn at(part: f32, left: Option<Duration>) {
    /// (Or it would jump to and fro between two numbers.)
    const STAYS: Duration = Duration::from_secs(3);
    let mut n = now();
    let (was, since) = *n;
    let left = if was.left.is_none() || since.is_none_or(|s| s.elapsed() >= STAYS) { left } else { was.left };
    let is = Now { part: part.clamp(0.0, 1.0), left, ..was };
    if is != was {
        *n = (is, if left == was.left { since } else { Some(Instant::now()) });
        drop(n);
        if EMBED.load(Acquire) {
            if let Some(dir) = embed_dir() {
                write_embed(&dir, &is, false);
            }
        } else {
            anew();
        }
    }
}

pub(crate) fn wish() -> Wish {
    if EMBED.load(Acquire) {
        poll_embed_action();
    }
    match WISH.load(Acquire) {
        1 => Wish::GoOn,
        2 => Wish::End,
        _ => Wish::Wait,
    }
}

/// The button was pressed, and it takes a little longer until the game can begin. What [`at`] says is of that from now on.
pub(crate) fn hastens() {
    let mut n = now();
    if !n.0.hastens {
        // (How long all of it takes says nothing any more.)
        let is = Now { hastens: true, left: None, ..n.0 };
        *n = (is, None);
        drop(n);
        if EMBED.load(Acquire) {
            if let Some(dir) = embed_dir() {
                write_embed(&dir, &is, true);
            }
        } else {
            anew();
        }
    }
}

/// There is nothing to wait for any more but the game's own window.
pub(crate) fn begins() {
    let is = {
        let mut n = now();
        n.0.begins = true;
        n.0
    };
    if EMBED.load(Acquire) {
        if let Some(dir) = embed_dir() {
            write_embed(&dir, &is, true);
        }
    } else {
        anew();
    }
}

/// The game's window is in front.
pub(crate) fn over() {
    EMBED.store(false, Release);
    if let Some(dir) = embed_dir() {
        let _ = std::fs::remove_file(dir.join("state.json"));
        let _ = std::fs::remove_file(dir.join("action.txt"));
    }
    post(GOES);
}

fn embed_dir() -> Option<PathBuf> {
    std::env::var_os(EMBED_ENV).filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn poll_embed_action() {
    {
        let mut last = LAST_ACTION_CHECK.lock().unwrap_or_else(PoisonError::into_inner);
        if last.is_some_and(|t| t.elapsed() < Duration::from_millis(80)) {
            return;
        }
        *last = Some(Instant::now());
    }
    let Some(dir) = embed_dir() else { return };
    let path = dir.join("action.txt");
    let Ok(text) = std::fs::read_to_string(&path) else { return };
    let _ = std::fs::remove_file(&path);
    match text.trim() {
        "play" => {
            if !no_button() {
                wants(Wish::GoOn);
            }
        }
        "quit" => wants(Wish::End),
        _ => {}
    }
}

fn json_esc(s: &str) -> String {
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

/// For a launcher, which has its own words for the player: these stay English, whatever the game speaks.
fn write_embed(dir: &Path, is: &Now, force: bool) {
    i18n::in_english(|| write_state(dir, is, force));
}

fn write_state(dir: &Path, is: &Now, force: bool) {
    if !force {
        let mut last = LAST_STATE_WRITE.lock().unwrap_or_else(PoisonError::into_inner);
        if last.is_some_and(|t| t.elapsed() < Duration::from_millis(120)) {
            return;
        }
        *last = Some(Instant::now());
    } else {
        *LAST_STATE_WRITE.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
    }
    let part = if is.begins { 1.0 } else { is.part };
    let percent = (part * 100.0).round().clamp(0.0, 100.0) as u64;
    let says = Says::of(is);
    let doing = if is.hastens { i18n::text("waiting.hastens.why") } else { "" };
    let count_line = if says.left.is_empty() { says.count.clone() } else { format!("{}  {}", says.count, says.left) };
    let can_play_now = !is.begins && !is.hastens;
    let payload = format!(
        "{{\"phase\":\"waiting\",\"title\":{},\"about\":{},\"stepLine\":{},\"countLine\":{},\"doingLine\":{},\"percent\":{},\"indeterminate\":false,\"canPlayNow\":{},\"playLabel\":{},\"playAbout\":{},\"begins\":{},\"hastens\":{}}}",
        json_esc(i18n::text("waiting.title")),
        json_esc(i18n::text("waiting.why")),
        json_esc(says.step),
        json_esc(&count_line),
        json_esc(doing),
        percent,
        can_play_now,
        json_esc(i18n::text("waiting.play")),
        json_esc(i18n::text("waiting.play.why")),
        is.begins,
        is.hastens,
    );
    let tmp = dir.join("state.tmp");
    let dst = dir.join("state.json");
    if std::fs::write(&tmp, &payload).is_ok() {
        if std::fs::rename(&tmp, &dst).is_err() {
            let _ = std::fs::write(&dst, &payload);
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

fn post(message: u32) {
    let window = WINDOW.load(Acquire);
    if window != 0 {
        // SAFETY: a message with nothing in it, for a window of ours. (If that has gone, Windows says no.)
        unsafe { PostMessageW(window as HWND, message, 0, 0) };
    }
}

fn anew() {
    if !STALE.swap(true, Release) {
        post(NEW);
    }
}

// ---- What stands in it -------------------------------------------------------------------------------------------------------------------

/// The height of the text of a panel in a window of its own ([`put`]), on a screen that shows everything as large as it is.
const EM: f32 = 16.0;

/// The lines that change.
struct Says {
    step: &'static str,
    count: String,
    left: String,
}

impl Says {
    fn of(now: &Now) -> Says {
        let step = i18n::text(if now.begins {
            "waiting.begins"
        } else if now.hastens {
            "waiting.hastens"
        } else {
            "waiting.step"
        });
        if now.begins {
            return Says { step, count: "100 %".into(), left: String::new() };
        }
        Says { step, count: format!("{} %", (now.part * 100.0) as u32), left: how_long(now.left) }
    }

    /// The window as it is.
    fn window<'a>(&'a self, now: &Now, over: Press) -> Launch<'a> {
        let play = [i18n::text("waiting.play"), i18n::text("waiting.play.why")];
        Launch {
            title: i18n::text("waiting.title"),
            step: self.step,
            part: Some(if now.begins { 1.0 } else { now.part }),
            count: &self.count,
            left: &self.left,
            note: "",
            about: i18n::text(if now.hastens { "waiting.hastens.why" } else { "waiting.why" }),
            play: (!now.begins && !now.hastens).then_some(play),
            quit: None,
            over,
        }
    }
}

fn how_long(left: Option<Duration>) -> String {
    match left.map(|l| l.as_secs()) {
        None => i18n::text("waiting.left.unknown").into(),
        Some(0..=60) => i18n::text("waiting.left.minute").into(),
        Some(seconds) => i18n::format("waiting.left.minutes", &[&seconds.div_ceil(60)]),
    }
}

/// What of the window a place in it belongs to.
fn pressed(at: POINT, scale: f32) -> Press {
    let now = now().0;
    let says = Says::of(&now);
    launch::press(&says.window(&now, Press::None), scale, [at.x as f32, at.y as f32])
}

// ---- The window --------------------------------------------------------------------------------------------------------------------------

pub(super) fn em(window: HWND) -> f32 {
    EM * scale(window)
}

/// How large that screen shows everything.
fn scale(window: HWND) -> f32 {
    // SAFETY: a plain question.
    unsafe { GetDpiForWindow(window) }.max(96) as f32 / 96.0
}

fn make() -> Option<HWND> {
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (class, name) = (wide("amertune-waiting"), wide("amertune native"));
    // SAFETY: plain creations, with texts that have an end; the window belongs to this thread.
    unsafe {
        let module = GetModuleHandleW(null());
        let of = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(procedure),
            hInstance: module,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        // (It may be there from the last time.)
        RegisterClassExW(&of);
        let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut screen: MONITORINFO = std::mem::zeroed();
        screen.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(monitor, &mut screen);
        let r = screen.rcWork;
        let (more, style) = (WS_EX_LAYERED | WS_EX_APPWINDOW, WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX);
        // (How large everything is shown is the screen's: the window is there first, and then as large as that makes it.)
        let window = CreateWindowExW(more, class.as_ptr(), name.as_ptr(), style, r.left, r.top, 1, 1, null_mut(), null_mut(), module, null());
        if window.is_null() {
            return None;
        }
        let size = launch::size(scale(window)).map(|n| n as i32);
        let at = [(r.left + r.right - size[0]) / 2, (r.top + r.bottom - size[1]) / 2];
        SetWindowPos(window, null_mut(), at[0], at[1], 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        WINDOW.store(window as isize, Release);
        crate::system::iconed(window);
        show(window);
        ShowWindow(window, SW_SHOW);
        SetForegroundWindow(window);
        Some(window)
    }
}

/// Paints it, and makes it as large as that is.
fn show(window: HWND) {
    STALE.store(false, Release);
    let is = now().0;
    let over = [Press::None, Press::Play, Press::Quit, Press::Close][usize::from(OVER.load(Acquire).min(3))];
    let (size, texels) = launch::paint(&Says::of(&is).window(&is, over), scale(window));
    lay(window, size, &texels);
}

/// Paints a page into a layered window of this thread.
pub(super) fn put(window: HWND, page: &Page, em: f32) {
    if let Ok((size, texels)) = paint(page, em) {
        lay(window, size, &texels);
    }
}

/// The picture is what the window is from now on.
fn lay(window: HWND, size: [u32; 2], texels: &[u32]) {
    let Ok(mut canvas) = Canvas::new(size.map(|n| n as usize)) else { return };
    canvas.texels().copy_from_slice(texels);
    let size = SIZE { cx: size[0] as i32, cy: size[1] as i32 };
    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
    // SAFETY: a window of this thread and a picture as large as is said.
    unsafe { UpdateLayeredWindow(window, null_mut(), null(), &size, canvas.dc(), &POINT { x: 0, y: 0 }, 0, &blend, ULW_ALPHA) };
}

/// The pointer is over something else.
fn over_is(window: HWND, spot: Press) {
    if OVER.swap(spot as u8, Release) != spot as u8 {
        show(window);
    }
}

fn no_button() -> bool {
    let n = now().0;
    n.begins || n.hastens
}

fn wants(what: Wish) {
    WISH.store(what as u8, Release);
}

extern "system" fn procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    const STILL_DOWN: isize = 1 << 30;
    let place = |lparam: LPARAM| POINT { x: i32::from(lparam as i16), y: i32::from((lparam >> 16) as i16) };
    let on = |at: POINT| pressed(at, scale(window));
    match message {
        NEW => show(window),
        // SAFETY: this thread's window.
        GOES => _ = unsafe { DestroyWindow(window) },
        WM_DESTROY => {
            WINDOW.store(0, Release);
            // SAFETY: a plain call: this thread is done.
            unsafe { PostQuitMessage(0) };
        }
        WM_CLOSE => {
            wants(Wish::End);
            // (What is begun comes to its end first; nobody has to look at that.)
            // SAFETY: this thread's window.
            unsafe { ShowWindow(window, SW_HIDE) };
        }
        // Everywhere but where one can press it is held like by its title.
        WM_NCHITTEST => {
            let mut at = place(lparam);
            // SAFETY: a plain conversion.
            unsafe { ScreenToClient(window, &mut at) };
            return if on(at) == Press::None { HTCAPTION } else { HTCLIENT } as LRESULT;
        }
        WM_MOUSEMOVE => {
            let mut leaves = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: window, dwHoverTime: 0 };
            // SAFETY: a plain request.
            unsafe { TrackMouseEvent(&mut leaves) };
            over_is(window, on(place(lparam)));
        }
        WM_MOUSELEAVE => over_is(window, Press::None),
        WM_LBUTTONDOWN => DOWN.store(on(place(lparam)) as u8, Release),
        WM_LBUTTONUP => {
            let was = DOWN.swap(Press::None as u8, Release);
            match on(place(lparam)) {
                Press::Play if was == Press::Play as u8 => wants(Wish::GoOn),
                // SAFETY: a message for this thread's window.
                Press::Close if was == Press::Close as u8 => _ = unsafe { PostMessageW(window, WM_CLOSE, 0, 0) },
                _ => {}
            }
        }
        WM_KEYDOWN if lparam & STILL_DOWN == 0 && [VK_RETURN, VK_SPACE].contains(&(wparam as u16)) && !no_button() => wants(Wish::GoOn),
        WM_DPICHANGED if lparam != 0 => {
            // SAFETY: Windows sends the place it proposes along.
            let r = unsafe { *(lparam as *const RECT) };
            // SAFETY: this thread's window.
            unsafe { SetWindowPos(window, null_mut(), r.left, r.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
            show(window);
        }
        // SAFETY: as Windows gave them.
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_how_far_it_is_and_how_long_it_takes() {
        let is = Now { part: 0.439, left: Some(Duration::from_secs(341)), begins: false, hastens: false };
        let text = |now: &Now| {
            let says = Says::of(now);
            let w = says.window(now, Press::None);
            [w.title, w.step, w.count, w.left, w.about, w.play.map_or("", |p| p[0])].join("|")
        };
        i18n::in_english(|| {
            let all = text(&is);
            assert!(["43 %", "about 6 minutes left", "Play now"].iter().all(|part| all.contains(part)), "{all}");
            let long = |s| how_long(Some(Duration::from_secs(s)));
            assert_eq!([long(0), long(60), long(61)], ["about a minute left", "about a minute left", "about 2 minutes left"]);
            // Nothing to press when the game starts, and everything is done.
            let all = text(&Now { begins: true, ..is });
            assert!(all.contains("is starting") && all.contains("100 %") && !all.contains("Play now"), "{all}");
            // Pressed, and something the game cannot do without is missing: how far that is, and no button.
            let all = text(&Now { hastens: true, ..is });
            assert!(all.contains("43 %") && all.contains("cannot start without") && !all.contains("Play now"), "{all}");
            assert!(!all.contains("waiting."), "{all}");
        });
    }

    #[test]
    fn embed_mode_writes_state_reads_actions_and_opens_no_window() {
        let dir = std::env::temp_dir().join(format!("tequila-wait-embed-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        write_embed(&dir, &Now { part: 0.42, left: Some(Duration::from_secs(120)), begins: false, hastens: false }, true);
        let raw = std::fs::read_to_string(dir.join("state.json")).unwrap();
        assert!(raw.contains("Preparing the graphics") && raw.contains("Play now"), "{raw}");
        assert!(raw.contains("\"phase\":\"waiting\"") && raw.contains("\"percent\":42") && raw.contains("\"canPlayNow\":true"), "{raw}");
        write_embed(&dir, &Now { part: 1.0, left: None, begins: true, hastens: false }, true);
        let raw2 = std::fs::read_to_string(dir.join("state.json")).unwrap();
        assert!(raw2.contains("\"begins\":true") && raw2.contains("\"canPlayNow\":false"), "{raw2}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The window itself, as Windows has it: what is pressed on it is heard, and it goes when it is told to. (With `TEQUILA_TEST_PICTURE` it is
    /// written into that file, to be looked at.)
    #[test]
    fn the_window_hears_what_is_pressed_and_goes_when_it_is_told_to() {
        // (The picture in the language of LARP_LANGUAGE; run alone.)
        if std::env::var_os("TEQUILA_TEST_PICTURE").is_some() {
            i18n::initialize(None);
        }
        assert!(open());
        let window = WINDOW.load(Acquire) as HWND;
        assert!(!window.is_null() && wish() == Wish::Wait);
        at(0.43, Some(Duration::from_secs(341)));
        let scale = scale(window);
        let button = (((launch::SIZE[1] - 42.0) * scale) as isize) << 16 | ((launch::SIZE[0] - 60.0) * scale) as isize;
        // SAFETY: messages for a window of this process; they are answered before this goes on.
        let send = |message, wparam, lparam| unsafe { SendMessageW(window, message, wparam, lparam) };
        if let Ok(path) = std::env::var("TEQUILA_TEST_PICTURE") {
            let is = now().0;
            let ([w, h], texels) = launch::paint(&Says::of(&is).window(&is, Press::Play), scale);
            let rgb: Vec<u8> = texels.iter().flat_map(|t| [(t >> 16) as u8, (t >> 8) as u8, *t as u8]).collect();
            std::fs::write(path, [format!("P6 {w} {h} 255\n").as_bytes(), &rgb].concat()).unwrap();
        }
        // Pressed beside the button and let go on it: that is nothing.
        send(WM_LBUTTONDOWN, 0, 0);
        send(WM_LBUTTONUP, 0, button);
        assert_eq!(wish(), Wish::Wait);
        send(WM_LBUTTONDOWN, 0, button);
        send(WM_LBUTTONUP, 0, button);
        assert_eq!(wish(), Wish::GoOn);
        wants(Wish::Wait);
        // A key that was down before the window came is not for it.
        send(WM_KEYDOWN, usize::from(VK_RETURN), 1 << 30);
        assert_eq!(wish(), Wish::Wait);
        send(WM_CLOSE, 0, 0);
        assert_eq!(wish(), Wish::End);
        // SAFETY: plain questions.
        let there = || unsafe { IsWindow(window) } != 0;
        assert!(there());
        begins();
        over();
        let began = Instant::now();
        while there() && began.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!there() && WINDOW.load(Acquire) == 0);
        // (Nobody is there to hear it.)
        at(0.5, None);
        over();
    }
}
