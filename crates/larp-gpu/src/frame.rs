//! Frame pacing: the title sets a frame interval and waits for each frame
//! to begin. Ours is a clock started by the first interval set, ticking
//! once per interval; the token is the frame number. Each event kind
//! (origin, vblank, flip) happens once per tick, so two waits for the same
//! kind never end on the same tick: the title polls the origin
//! with "token on time-out" (starting its next frame at once) and is paced
//! by a blocking wait for the flip before each present.
//!
//! shortcut: event offsets are ignored (every event is at the tick); tie
//! the clock to presentation if a title paces by them.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::object::{HRESULT, S_FALSE, S_OK, This};

/// What a wait returns when its time is up first.
const TIMEOUT: HRESULT = S_FALSE;
/// The frame-origin event: the one that starts frames and makes tokens.
const ORIGIN: u32 = 0;
/// Make the frame's token even if the wait times out (the title starts the
/// frame early).
const TOKEN_ON_TIMEOUT: u32 = 2;
const SIXTIETH: Duration = Duration::from_micros(16_667);
/// Final spin-wait margin before a frame-wait deadline (`1.5 ms`), absorbing
/// Windows `sleep()` timer overshoot (~0.5–1.5 ms) for smooth 30/40/60 FPS cap
/// frame pacing without burning CPU when `wait == 0`.
const SPIN_MARGIN: Duration = Duration::from_micros(1500);

/// Splits a wait duration into `(coarse_sleep, should_spin)`: returns
/// `(ZERO, false)` for zero waits (zero overhead when GPU-bound/uncapped),
/// otherwise sleeps up to [`SPIN_MARGIN`] before the deadline and spins the tail.
fn sleep_spin_split(wait: Duration) -> (Duration, bool) {
    if wait.is_zero() {
        (Duration::ZERO, false)
    } else if wait > SPIN_MARGIN {
        (wait - SPIN_MARGIN, true)
    } else {
        (Duration::ZERO, true)
    }
}

fn wait_precise(wait: Duration) {
    let (sleep_for, spin) = sleep_spin_split(wait);
    if !spin {
        return;
    }
    let deadline = Instant::now() + wait;
    // A reused high-resolution timer of this thread's own, with a shorter
    // spin ([`TIMER_MARGIN`]); the usual sleep if it fails or is off.
    #[cfg(windows)]
    let timed = waitable::enabled() && (wait <= TIMER_MARGIN || waitable::sleep_until(deadline - TIMER_MARGIN));
    #[cfg(not(windows))]
    let timed = false;
    if !timed {
        let sleep_for = sleep_spin_split(deadline.saturating_duration_since(Instant::now())).0;
        if !sleep_for.is_zero() {
            std::thread::sleep(sleep_for);
        }
    }
    while Instant::now() < deadline {
        std::hint::spin_loop();
    }
}

/// Final spin when the wait uses a reused Windows high-resolution timer.
#[cfg(windows)]
const TIMER_MARGIN: Duration = Duration::from_micros(600);

/// Relative due time in negative 100 ns units and a finite timeout in ms.
/// Never a zero (absolute) due time or INFINITE.
#[cfg(any(windows, test))]
fn timer_request(coarse: Duration) -> Option<(i64, u32)> {
    let ticks = i64::try_from(coarse.as_nanos().div_ceil(100)).ok()?;
    let timeout = u32::try_from(coarse.as_millis()).ok()?.checked_add(2)?;
    (ticks != 0 && timeout != u32::MAX).then_some((-ticks, timeout))
}

/// `LARP_FRAME_WAITABLE_TIMER` (on unless `0`, `off`, `false` or `no`):
/// frame waits sleep on a high-resolution waitable timer of the calling
/// thread, reused from one wait to the next, then spin 0.6 ms instead of
/// 1.5 ms. From VODKA 0.9 (e0e6444).
#[cfg(windows)]
mod waitable {
    use super::{Instant, TIMER_MARGIN, timer_request};
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
    use windows_sys::Win32::System::Threading::{
        CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, SYNCHRONIZATION_SYNCHRONIZE,
        SetWaitableTimer, TIMER_MODIFY_STATE, WaitForSingleObject,
    };

    // One per thread: a shared timer could reset another thread's pending wait.
    thread_local! {
        static TIMER: Option<OwnedHandle> = open();
    }

    pub(super) fn enabled() -> bool {
        static ENABLED: OnceLock<bool> = OnceLock::new();
        *ENABLED.get_or_init(|| {
            let off = std::env::var("LARP_FRAME_WAITABLE_TIMER")
                .ok()
                .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"));
            tracing::info!(on = !off, spin_us = TIMER_MARGIN.as_micros() as u64, "frame pacing: per-thread waitable timers (LARP_FRAME_WAITABLE_TIMER)");
            !off
        })
    }

    fn open() -> Option<OwnedHandle> {
        // SAFETY: unnamed, auto-reset timer with default security attributes.
        let raw = unsafe {
            CreateWaitableTimerExW(
                std::ptr::null(),
                std::ptr::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_MODIFY_STATE | SYNCHRONIZATION_SYNCHRONIZE,
            )
        };
        if raw.is_null() {
            return None;
        }
        // SAFETY: a fresh handle with a single owner, closed at TLS teardown.
        Some(unsafe { OwnedHandle::from_raw_handle(raw) })
    }

    /// Waits asked of the timer, for the failure report.
    static WAITS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    /// Sleeps until about `wake`; false if the timer is unavailable or failed.
    pub(super) fn sleep_until(wake: Instant) -> bool {
        WAITS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let ok = TIMER
            .try_with(|timer| {
                let Some(timer) = timer else { return false };
                let coarse = wake.saturating_duration_since(Instant::now());
                if coarse.is_zero() {
                    return true;
                }
                let Some((due, timeout)) = timer_request(coarse) else { return false };
                let handle = timer.as_raw_handle();
                // SAFETY: the timer stays live and private to this thread; the
                // kernel copies `due` at once. No callback or period.
                unsafe {
                    SetWaitableTimer(handle, &due, 0, None, std::ptr::null(), 0) != 0
                        && WaitForSingleObject(handle, timeout) == WAIT_OBJECT_0
                }
            })
            .unwrap_or(false);
        if !ok {
            // Said at the 1st, 10th, 100th... failure, with the waits so far.
            static FAILS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let fails = FAILS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            if [1, 10, 100, 1_000, 10_000, 100_000, 1_000_000].contains(&fails) {
                tracing::warn!(fails, waits = WAITS.load(std::sync::atomic::Ordering::Relaxed), "frame pacing: waitable timer unavailable or failed, using the usual wait");
            }
        }
        ok
    }
}

struct Clock {
    start: Instant,
    interval: Duration,
    /// The tick number at `start` (ticks go on across interval changes).
    first: u64,
}

static CLOCK: Mutex<Option<Clock>> = Mutex::new(None);
static FRAME: AtomicU64 = AtomicU64::new(0);

fn clock() -> std::sync::MutexGuard<'static, Option<Clock>> {
    CLOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Device method: a frame every `length` microseconds. The period is how
/// many intervals a frame may take to reach the display (pipeline depth),
/// not part of the rate.
pub(crate) extern "system" fn set_interval(
    _: This,
    _output: This,
    length: u32,
    _period: u32,
    _flags: u32,
) -> HRESULT {
    let interval = match length {
        0 => SIXTIETH,
        us => Duration::from_micros(u64::from(us)),
    };
    tracing::info!(?interval, "frame interval: asked by the title");
    // A new interval starts from now, after the last tick handed out.
    let first = LAST
        .iter()
        .map(|t| t.load(Ordering::Relaxed))
        .max()
        .unwrap_or(0);
    *clock() = Some(Clock {
        start: Instant::now(),
        interval,
        first,
    });
    S_OK
}

/// Device method: events are scheduled at every tick.
pub(crate) extern "system" fn schedule(
    _: This,
    _kind: u32,
    _offset: u32,
    _list: *const u8,
    _flags: u32,
) -> HRESULT {
    S_OK
}

/// Frames begun so far (frame waits that ended).
pub fn current() -> u64 {
    FRAME.load(Ordering::Relaxed)
}

/// Per event kind (origin, vblank, flip and later kinds): the last tick a
/// wait for it ended on.
static LAST: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

fn last(kind: u32) -> &'static AtomicU64 {
    &LAST[(kind as usize).min(LAST.len() - 1)]
}

/// The next tick after now and after the last one a wait for `kind` ended
/// on (an event happens once per tick: a wait woken a little early must not
/// let the next one end on the same tick), and how long until it.
fn next_tick(kind: u32) -> (u64, Duration, Duration) {
    let mut clock = clock();
    let c = clock.get_or_insert_with(|| Clock {
        start: Instant::now(),
        interval: SIXTIETH,
        first: 0,
    });
    let elapsed = c.start.elapsed().as_nanos();
    let interval = c.interval;
    let interval_ns = interval.as_nanos().max(1);
    let tick =
        (c.first + (elapsed / interval_ns + 1) as u64).max(last(kind).load(Ordering::Relaxed) + 1);
    let at = u128::from(tick - c.first) * interval_ns;
    (
        tick,
        Duration::from_nanos(at.saturating_sub(elapsed) as u64),
        interval,
    )
}
/// Device method: blocks until the next tick (or the time-out); an origin
/// wait then hands out the new frame's token. Other events keep the token
/// the title passes. Ticks are absolute (start plus whole intervals), so
/// lateness never accumulates.
pub(crate) extern "system" fn wait(
    _: This,
    kind: u32,
    timeout_ms: u32,
    _list: *const u8,
    flags: u32,
    token: *mut u64,
) -> HRESULT {
    larp_tracy::title_thread_name("title: waits for frame events");
    let _zones = crate::submitzones::enter(crate::submitzones::Place::FrameWait);
    let origin = kind == ORIGIN;
    let (mut tick, mut wait, interval) = next_tick(kind);
    let limit = Duration::from_millis(u64::from(timeout_ms));
    // A poll: its time is up before the clock's next tick can come.
    let _timed = crate::framewaits::call(if limit < interval {
        crate::framewaits::Call::EventPoll
    } else {
        crate::framewaits::Call::EventWait
    });
    // A blocking wait for an event that has happened since the last wait
    // for it ended (a frame took longer than a tick) ends at once, on the
    // tick that passed: sleeping on to the next one cost 17 ms of every
    // 730 ms frame (one run: "2.0 frame waits sleeping 16.8 ms"). Polls (a
    // time-out shorter than a tick) answer as before.
    if limit >= wait && tick > last(kind).load(Ordering::Relaxed) + 1 {
        tick -= 1;
        wait = Duration::ZERO;
    }
    crate::framewaits::slept(wait.min(limit).as_micros() as u64);
    let hr = if wait > limit {
        wait_precise(limit);
        TIMEOUT
    } else {
        wait_precise(wait);
        last(kind).fetch_max(tick, Ordering::Relaxed);
        S_OK
    };
    // The wait the title blocks for before its present (the flip): on AMD cards one that comes too soon
    // for an even pace is held (`evenpace`).
    if !origin && hr == S_OK && limit >= interval {
        let held = crate::evenpace::before_present(interval, limit.saturating_sub(wait), wait_precise);
        crate::framewaits::slept(held.as_micros() as u64);
    }
    #[cfg(feature = "diagnostics")]
    {
        use crate::copystat::{C, add};
        add(C::PaceWaits, 1);
        add(C::PaceUs, wait.min(limit).as_micros() as u64);
    }
    // A frame begun on a time-out takes no tick: its flip still does.
    if origin && (hr == S_OK || flags & TOKEN_ON_TIMEOUT != 0) {
        // Tokens count frames (consecutive), not ticks.
        let frame = FRAME.fetch_add(1, Ordering::Relaxed) + 1;
        // The title's frame as it begins one: the origin event's new token.
        larp_tracy::frame_mark_named!("title frame (origin event)");
        crate::host::tick();
        crate::cardmem::pressure_tick(frame);
        crate::stall::start();
        crate::reflex::submit_begin();
        if !token.is_null() {
            // SAFETY: checked non-null; the title passes its token.
            unsafe { token.write(frame) };
        }
    }
    #[cfg(feature = "diagnostics")]
    tracing::trace!(
        kind,
        timeout_ms,
        flags,
        hr,
        tick,
        wait_us = wait.as_micros() as u64,
        frame = current(),
        "frame wait: returned"
    );
    hr
}

/// Device method: no statistics are kept, so none are returned.
pub(crate) extern "system" fn statistics(
    _: This,
    _token: u64,
    _kinds: u32,
    count: *mut u32,
    _out: *mut u8,
) -> HRESULT {
    if !count.is_null() {
        // SAFETY: checked non-null.
        unsafe { count.write(0) };
    }
    S_OK
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sleep_spin_split_keeps_zero_overhead_and_caps_spin_tail_at_1500us() {
        assert_eq!(sleep_spin_split(Duration::ZERO), (Duration::ZERO, false));
        assert_eq!(sleep_spin_split(Duration::from_micros(500)), (Duration::ZERO, true));
        assert_eq!(sleep_spin_split(SPIN_MARGIN), (Duration::ZERO, true));
        assert_eq!(
            sleep_spin_split(Duration::from_micros(16_667)),
            (Duration::from_micros(16_667 - 1500), true)
        );
    }
}
