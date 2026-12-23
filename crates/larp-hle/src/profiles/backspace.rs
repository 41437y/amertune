//! Backspace while a profile's name is written (amertune), where the external MFG Unlocker is
//! loaded: it opens its menu on that key, which it asks Windows for by itself, so keeping the
//! key from the title is not enough. A keyboard filter keeps Backspace alone, only while a name
//! is written and our window is in front, and counts its presses for the name; every other key
//! passes untouched, and the filter is gone with the name.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging as wm;

const BACKSPACE: u32 = 0x08;
/// How often the filter's thread sees whether the name is done.
const TICK_MS: u32 = 30;

static RUNNING: AtomicBool = AtomicBool::new(false);
/// Whether presses are ours still; the key's end is, whatever this says.
static WANTED: AtomicBool = AtomicBool::new(false);
static HELD: AtomicBool = AtomicBool::new(false);
static PRESSES: AtomicU32 = AtomicU32::new(0);

/// The presses kept since the last call, a held key's repeats included.
pub(super) fn presses() -> u32 {
    PRESSES.swap(0, Ordering::AcqRel)
}

/// Keeps Backspace for as long as `wanted` says.
pub(super) fn keep(wanted: fn() -> bool) {
    WANTED.store(true, Ordering::Release);
    if RUNNING.swap(true, Ordering::AcqRel) {
        return;
    }
    PRESSES.store(0, Ordering::Release);
    let started = std::thread::Builder::new().name("larp-backspace".into()).spawn(move || {
        filter(wanted);
        RUNNING.store(false, Ordering::Release);
    });
    if started.is_err() {
        RUNNING.store(false, Ordering::Release);
    }
}

fn filter(wanted: fn() -> bool) {
    // SAFETY: a hook of this thread's, called as it takes its messages below and removed here.
    unsafe {
        let hook = wm::SetWindowsHookExW(wm::WH_KEYBOARD_LL, Some(key), std::ptr::null_mut(), 0);
        if hook.is_null() {
            tracing::warn!("save profiles: Backspace also reaches the MFG Unlocker while a name is written");
            return;
        }
        let mut message = std::mem::zeroed::<wm::MSG>();
        loop {
            let on = wanted();
            WANTED.store(on, Ordering::Release);
            // (A key still down would open the menu by its next repeat.)
            if !on && !HELD.load(Ordering::Acquire) {
                break;
            }
            wm::MsgWaitForMultipleObjectsEx(0, std::ptr::null(), TICK_MS, wm::QS_ALLINPUT, 0);
            while wm::PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, wm::PM_REMOVE) != 0 {}
        }
        wm::UnhookWindowsHookEx(hook);
    }
}

unsafe extern "system" fn key(code: i32, what: WPARAM, data: LPARAM) -> LRESULT {
    // SAFETY: for these codes Windows gives a key's description; the call after hands it on.
    unsafe {
        if code == wm::HC_ACTION as i32 && (*(data as *const wm::KBDLLHOOKSTRUCT)).vkCode == BACKSPACE {
            let down = matches!(what as u32, wm::WM_KEYDOWN | wm::WM_SYSKEYDOWN);
            if down && WANTED.load(Ordering::Acquire) && in_front() {
                HELD.store(true, Ordering::Release);
                PRESSES.fetch_add(1, Ordering::AcqRel);
                return 1;
            }
            if HELD.load(Ordering::Acquire) {
                if !down {
                    HELD.store(false, Ordering::Release);
                }
                return 1;
            }
        }
        wm::CallNextHookEx(std::ptr::null_mut(), code, what, data)
    }
}

fn in_front() -> bool {
    #[cfg(test)]
    if cfg!(test) {
        return true;
    }
    let mut process = 0;
    // SAFETY: plain queries; no window gives process 0.
    unsafe {
        wm::GetWindowThreadProcessId(wm::GetForegroundWindow(), &mut process);
        process == GetCurrentProcessId()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, KEYEVENTF_KEYUP, keybd_event};

    /// Presses the real key, which is kept: run by hand (`--ignored`), nothing else typing.
    #[test]
    #[ignore]
    fn the_key_is_ours_alone_until_the_name_is_done() {
        static ON: AtomicBool = AtomicBool::new(true);
        // SAFETY: plain queries and a key press.
        let down = || unsafe { GetAsyncKeyState(8) } as u16 & 0x8001 != 0;
        let press = |flags| unsafe { keybd_event(8, 0x0e, flags, 0) };
        let wait = || std::thread::sleep(Duration::from_millis(120));
        keep(|| ON.load(Ordering::Acquire));
        wait();
        down();
        press(0);
        press(0);
        wait();
        assert!(!down(), "others must not see it");
        ON.store(false, Ordering::Release);
        wait();
        assert!(RUNNING.load(Ordering::Acquire), "still held: still kept");
        press(KEYEVENTF_KEYUP);
        wait();
        assert_eq!((presses(), down()), (2, false));
        assert!(!RUNNING.load(Ordering::Acquire), "gone with the name");
    }
}
