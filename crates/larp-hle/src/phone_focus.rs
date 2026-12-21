//! A phone call in the first-person view keeps the world in focus (the settings'
//! `phone_focus`). With the phone at the face, the title pulls its depth of field's focus to
//! about 0.12 m (0.3 to 0.5 m on speaker) and blurs the whole world. A watcher over the seven
//! copies of that focus distance in the title image's data puts those call bands at 20 m, so
//! the world stays sharp; ordinary play, a ringing phone (about 0.7 m), reading a text
//! (0.25 m) and the photo mode (0.20 to 20 m) are left alone. Build 1.0.2.1 only.
//!
//! From Villain-FPS v1.2.16 (Villain-GH/Villain-FPS, GPL-3.0-or-later, `src/phone_focus.rs`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
const COPIES: [usize; 7] = [0x919_9b00, 0x919_9c00, 0x91a_b950, 0x91a_ba50, 0xa02_cfb4, 0xa94_d8e4, 0xa94_d994];
const NEAR: f32 = 0.19;
const SPEAKER: std::ops::Range<f32> = 0.3..0.5;
const FAR: f32 = 20.0;
/// Between two looks: every 500 ms out of a call, and every 4 ms during one (the title
/// writes the focus again each frame; Villain-FPS looks every 1 ms throughout). A call is
/// over once no copy held a call's focus for [`CALL_ENDS`].
const IDLE_EVERY: Duration = Duration::from_millis(500);
const CALL_EVERY: Duration = Duration::from_millis(4);
const CALL_ENDS: Duration = Duration::from_secs(2);

static ENABLED: AtomicBool = AtomicBool::new(false);
static STARTED: AtomicBool = AtomicBool::new(false);

/// The option's value (`crate::settings`).
pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

fn made(now: f32) -> Option<f32> {
    ((now > 0.0 && now < NEAR) || SPEAKER.contains(&now)).then_some(FAR)
}

/// Starts the watcher once over the title image mapped at `base`, if it is build 1.0.2.1
/// (`hash`, the image's).
pub fn start(hash: &str, base: usize) {
    if hash != BUILD || base == 0 || STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let copies = COPIES.map(|at| base + at);
    let watch = move || {
        let mut last_call: Option<std::time::Instant> = None;
        loop {
            if ENABLED.load(Ordering::Relaxed) {
                for at in copies {
                    // SAFETY: a float in the title image's writable data, mapped for the run.
                    let now = unsafe { (at as *const f32).read_volatile() };
                    if let Some(far) = made(now) {
                        // SAFETY: as above.
                        unsafe { (at as *mut f32).write_volatile(far) };
                        last_call = Some(std::time::Instant::now());
                    }
                }
            } else {
                last_call = None;
            }
            let in_call = last_call.is_some_and(|t| t.elapsed() < CALL_ENDS);
            std::thread::sleep(if in_call { CALL_EVERY } else { IDLE_EVERY });
        }
    };
    if let Err(e) = std::thread::Builder::new().name("larp-phone-focus".into()).spawn(watch) {
        STARTED.store(false, Ordering::Release);
        tracing::warn!(%e, "phone focus: no watcher");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_calls_close_focus_is_made_far() {
        assert_eq!(made(0.12), Some(FAR));
        assert_eq!(made(0.1175), Some(FAR));
        assert_eq!(made(0.319), Some(FAR));
        assert_eq!(made(0.389), Some(FAR));
        for now in [0.25, 0.73, 0.84, 0.20, 0.5, 20.0, 1000.0, 0.0, -1.0, f32::NAN] {
            assert_eq!(made(now), None, "{now}");
        }
    }
}
