//! Pause and mute while the player is in another program (on by default; `LARP_PAUSE_AWAY=0`
//! or F10 turns it off). Half a second after another window came in front, the title's own pause button is
//! pressed on its pad, if it is in play, and this program's sound is muted as the volume mixer
//! does it. Back in front, the sound returns at once; the title stays in its pause menu, which
//! the player closes.
//!
//! Windows keeps a program's mute from one run to the next: a file beside the saves says this
//! one is ours while it lasts, so a run that ends muted is given its sound back by the next.
//! A mute the player set is never lifted.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Media::Audio::{
    DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::core::Interface;

const LOOK: Duration = Duration::from_millis(200);
/// Another window in front this long: not one that only flashes by.
const GONE: Duration = Duration::from_millis(500);
/// The button is held this long, and pressed again this long after if the title still plays.
const PRESS: Duration = Duration::from_millis(150);
const AGAIN: Duration = Duration::from_secs(2);
/// Presses at most, each time the player leaves: some scenes cannot be paused.
const PRESSES: u32 = 3;
/// Between two looks for sounds the title began since.
const SOUNDS: Duration = Duration::from_secs(2);

static AWAY: AtomicBool = AtomicBool::new(false);
static ON: OnceLock<bool> = OnceLock::new();

/// On unless the player said otherwise.
fn wanted(said: Option<&str>) -> bool {
    said.map(str::trim).is_none_or(|v| v.is_empty() || v == "1")
}

fn on() -> bool {
    *ON.get_or_init(|| wanted(std::env::var("LARP_PAUSE_AWAY").ok().as_deref()) && !crate::scene::bench::runs() && !crate::bench::locks_input())
}

/// Whether the player has left, from what is in front.
#[derive(Default)]
struct Watch {
    behind: Option<Instant>,
}

impl Watch {
    fn look(&mut self, front: bool, now: Instant) -> bool {
        if front {
            self.behind = None;
            return false;
        }
        now.saturating_duration_since(*self.behind.get_or_insert(now)) >= GONE
    }
}

#[derive(Default)]
struct Presses {
    count: u32,
    last: Option<Instant>,
}

impl Presses {
    /// Whether the pause button is down now.
    fn step(&mut self, away: bool, in_play: bool, now: Instant) -> bool {
        if !away {
            *self = Presses::default();
            return false;
        }
        let since = self.last.map(|l| now.saturating_duration_since(l));
        if since.is_some_and(|s| s < PRESS) {
            return true;
        }
        if !in_play || self.count >= PRESSES || since.is_some_and(|s| s < AGAIN) {
            return false;
        }
        self.count += 1;
        self.last = Some(now);
        true
    }
}

/// Whether the title is to get its pause button now (asked as its pads are read, once a frame).
fn pressing() -> bool {
    static PRESSED: Mutex<Presses> = Mutex::new(Presses { count: 0, last: None });
    let mut pressed = PRESSED.lock().unwrap_or_else(|e| e.into_inner());
    pressed.step(AWAY.load(Relaxed), tequila_input::in_play(), Instant::now())
}

/// The game's window is the one in front.
fn in_front() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut process = 0;
    // SAFETY: plain questions about the window in front.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
    process == std::process::id()
}

/// The mute of each of this program's sounds, on every device that plays.
fn sounds() -> windows::core::Result<Vec<ISimpleAudioVolume>> {
    let mut out = Vec::new();
    // SAFETY: COM is up on this thread ([`start`]); each interface is held while used.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let devices = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for d in 0..devices.GetCount()? {
            // One device that refuses leaves the others.
            let Ok(sessions) = devices.Item(d).and_then(|d| d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)).and_then(|m| m.GetSessionEnumerator())
            else {
                continue;
            };
            for s in 0..sessions.GetCount().unwrap_or(0) {
                let Ok(control) = sessions.GetSession(s).and_then(|c| c.cast::<IAudioSessionControl2>()) else { continue };
                if control.GetProcessId().is_ok_and(|p| p == std::process::id())
                    && let Ok(volume) = control.cast::<ISimpleAudioVolume>()
                {
                    out.push(volume);
                }
            }
        }
    }
    Ok(out)
}

fn is_muted(sound: &ISimpleAudioVolume) -> bool {
    // SAFETY: a live interface.
    unsafe { sound.GetMute() }.is_ok_and(|m| m.as_bool())
}

fn set_muted(sound: &ISimpleAudioVolume, muted: bool) -> bool {
    // SAFETY: a live interface; no event context.
    unsafe { sound.SetMute(muted, std::ptr::null()) }.is_ok()
}

/// What this run muted, and the file that says so.
struct Mute {
    file: PathBuf,
    ours: Vec<ISimpleAudioVolume>,
    /// The run before ended muted: its sound is to come back once there is one.
    left: bool,
}

impl Mute {
    fn new(file: PathBuf) -> Mute {
        Mute { left: file.exists(), file, ours: Vec::new() }
    }

    /// Mutes what is not muted yet. The file comes first: with none, no mute.
    fn mute(&mut self) {
        let Ok(all) = sounds() else { return };
        for sound in all.into_iter().filter(|s| !is_muted(s)) {
            if std::fs::write(&self.file, "amertune muted its own sound while its window was behind another\n").is_err() {
                return;
            }
            if set_muted(&sound, true) {
                self.ours.push(sound);
            }
        }
    }

    fn unmute(&mut self) {
        if self.ours.is_empty() {
            return;
        }
        // One whose device is gone has nothing left to give back.
        for sound in self.ours.drain(..) {
            set_muted(&sound, false);
        }
        if !self.left {
            let _ = std::fs::remove_file(&self.file);
        }
    }

    /// Gives back the sound the run before left muted, once the title has one.
    fn repair(&mut self) {
        let Ok(all) = sounds() else { return };
        if all.is_empty() {
            return;
        }
        for sound in &all {
            set_muted(sound, false);
        }
        self.left = false;
        let _ = std::fs::remove_file(&self.file);
        tracing::info!("sound: given back, the run before ended muted behind another window");
    }
}

/// Starts it, before the title runs; `data`: the folder of the saves.
pub(crate) fn start(data: &Path) {
    let file = data.join("sound-muted.txt");
    // A mute left by a run before is lifted even with the option off since.
    if !on() && !file.exists() {
        return;
    }
    if on() {
        tequila_input::pauses_when(pressing);
    }
    let run = move || {
        // SAFETY: this thread's own COM, for its whole life.
        if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
            return;
        }
        let (mut watch, mut mute, mut looked) = (Watch::default(), Mute::new(file), None::<Instant>);
        loop {
            let now = Instant::now();
            let due = looked.is_none_or(|l| now - l >= SOUNDS);
            let away = on() && watch.look(in_front(), now);
            if AWAY.swap(away, Relaxed) != away {
                tracing::info!("the player {}", if away { "is in another program: pause and mute" } else { "is back" });
                if away {
                    mute.mute();
                    looked = Some(now);
                } else {
                    mute.unmute();
                }
            } else if due && (away || mute.left) {
                looked = Some(now);
                if away { mute.mute() } else { mute.repair() }
            }
            if !on() && !mute.left {
                return;
            }
            std::thread::sleep(LOOK);
        }
    };
    if let Err(e) = std::thread::Builder::new().name("pc-away".into()).spawn(run) {
        tracing::warn!(error = %e, "no pause nor mute behind another window");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gone_after_half_a_second_and_back_at_once() {
        let (mut w, t) = (Watch::default(), Instant::now());
        let at = |ms| t + Duration::from_millis(ms);
        assert!(!w.look(true, at(0)) && !w.look(false, at(200)) && !w.look(false, at(600)));
        assert!(!w.look(true, at(650)), "a window that flashed by");
        assert!(!w.look(false, at(800)) && w.look(false, at(1300)) && w.look(false, at(9000)));
        assert!(!w.look(true, at(9200)));
    }

    #[test]
    fn one_press_pauses_and_three_at_most_are_tried() {
        let (mut p, t) = (Presses::default(), Instant::now());
        let at = |ms| t + Duration::from_millis(ms);
        assert!(!p.step(false, true, at(0)));
        assert!(p.step(true, true, at(10)) && p.step(true, true, at(100)));
        // Held its time, even once the title is paused.
        assert!(p.step(true, false, at(150)) && !p.step(true, false, at(170)));
        assert!(!p.step(true, false, at(5000)), "paused: never pressed again, it would resume");
        // Still in play: again, twice.
        let mut p = Presses::default();
        let downs = (0..20_000).step_by(50).map(|ms| p.step(true, true, at(ms))).collect::<Vec<_>>();
        assert_eq!(downs.windows(2).filter(|w| !w[0] && w[1]).count() + usize::from(downs[0]), PRESSES as usize);
        // Back, then gone again: a new count.
        assert!(!p.step(false, true, at(21_000)) && p.step(true, true, at(22_000)));
    }

    #[test]
    fn never_out_of_play() {
        let (mut p, t) = (Presses::default(), Instant::now());
        assert!((0..100).all(|s| !p.step(true, false, t + Duration::from_secs(s))));
    }

    #[test]
    fn on_unless_turned_off() {
        assert!(wanted(None) && wanted(Some("")) && wanted(Some(" 1 ")) && !wanted(Some("0")) && !wanted(Some("off")));
    }

    /// Plays nothing: a silent stream of this test's own, muted and given back.
    #[test]
    #[ignore = "needs a sound device; run alone"]
    fn its_own_sound_is_muted_and_given_back() {
        use windows::Win32::Media::Audio::{AUDCLNT_SHAREMODE_SHARED, IAudioClient, eConsole};
        let file = std::env::temp_dir().join(format!("larp-away-{}", std::process::id()));
        // SAFETY: a stream opened, started and dropped on this thread.
        let _client = unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            let client: IAudioClient = devices.GetDefaultAudioEndpoint(eRender, eConsole).unwrap().Activate(CLSCTX_ALL, None).unwrap();
            let format = client.GetMixFormat().unwrap();
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 10_000_000, 0, format, None).unwrap();
            client.Start().unwrap();
            client
        };
        let muted = || sounds().unwrap().iter().map(is_muted).collect::<Vec<_>>();
        assert_eq!(muted(), [false]);
        let mut m = Mute::new(file.clone());
        m.mute();
        assert_eq!((muted(), file.exists()), (vec![true], true));
        m.unmute();
        assert_eq!((muted(), file.exists()), (vec![false], false));
        // A run that ended muted, and the one after.
        m.mute();
        drop(m);
        let mut next = Mute::new(file.clone());
        assert!(next.left && muted() == [true]);
        next.repair();
        assert_eq!((muted(), file.exists(), next.left), (vec![false], false, false));
        // The player's own mute stays.
        set_muted(&sounds().unwrap()[0], true);
        next.mute();
        next.unmute();
        assert_eq!((muted(), file.exists()), (vec![true], false));
        set_muted(&sounds().unwrap()[0], false);
    }
}
