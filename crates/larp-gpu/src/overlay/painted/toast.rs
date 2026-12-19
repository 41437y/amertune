//! Achievement notices (`larp_hle::achievements`), painted as the F12 counter is and shown at
//! the middle of the output's bottom for [`HOLD`] each, one after the other: a dot of the tier's
//! colour, the heading ("Achievement Unlocked · 40G") and the achievement's name under it.
//! Ported for amertune from larp-more-better v0.7.0's offline achievements (GPL-3.0-or-later),
//! drawn with this overlay's own canvas instead of its in-game UI crate.

use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

use super::canvas::{Align, Canvas};
use super::paint::{O_LABEL, O_WHITE};
use super::small::scale;

/// How long each notice shows.
const HOLD: Duration = Duration::from_millis(4500);
/// Notices waiting at most; the oldest goes past this.
const QUEUE_CAP: usize = 16;

struct Notice {
    heading: String,
    title: String,
    colour: [u8; 3],
}

struct Queue {
    waiting: Mutex<VecDeque<Notice>>,
    wake: Condvar,
}

fn queue() -> &'static Queue {
    static Q: OnceLock<Queue> = OnceLock::new();
    Q.get_or_init(|| {
        let _ = std::thread::Builder::new()
            .name("larp-achievement-toast".into())
            .spawn(show_loop);
        Queue { waiting: Mutex::new(VecDeque::new()), wake: Condvar::new() }
    })
}

/// Queues a notice: `heading` over `title`, its dot in `colour`.
pub(crate) fn push(heading: &str, title: &str, colour: [u8; 3]) {
    let q = queue();
    let mut waiting = q.waiting.lock().unwrap_or_else(|e| e.into_inner());
    if waiting.len() >= QUEUE_CAP {
        waiting.pop_front();
    }
    waiting.push_back(Notice { heading: heading.to_owned(), title: title.to_owned(), colour });
    q.wake.notify_one();
}

fn show_loop() {
    let q = queue();
    loop {
        let next = {
            let mut waiting = q.waiting.lock().unwrap_or_else(|e| e.into_inner());
            while waiting.is_empty() {
                waiting = q.wake.wait(waiting).unwrap_or_else(|e| e.into_inner());
            }
            waiting.pop_front()
        };
        let Some(n) = next else { continue };
        let (_, height) = super::output();
        let mut canvas = paint(&n, height);
        super::shade(&mut canvas.px, canvas.w, |_| 0.9 * super::super::panels::opacity());
        let strip = std::sync::Arc::new((canvas.w, canvas.h, super::straight(&canvas.px)));
        super::super::show_painted_at_bottom(super::shows(strip));
        std::thread::sleep(HOLD);
        super::super::hide_bottom();
    }
}

/// The notice: the dot and the heading on the first line, the name larger on the second.
fn paint(n: &Notice, height: u32) -> Canvas {
    let k = scale(height) * super::super::panels::scale();
    let pad = 16.0;
    let dot_r = 6.0;
    let head_size = 16.0;
    let title_size = 22.0;
    let h = ((pad * 2.0 + head_size + 8.0 + title_size + 6.0) * k).ceil() as u32;
    let mut c = Canvas::new((1600.0 * k).ceil() as u32, h);
    c.k = k;
    let head_mid = pad + head_size * 0.5;
    c.disc((pad + dot_r) * k, head_mid * k, dot_r * k, n.colour);
    let x0 = pad + 2.0 * dot_r + 10.0;
    let w1 = c.text(x0 * k, (head_mid - head_size * 0.62) * k, head_size * k, 400, O_LABEL, 1.0, Align::Left, &n.heading) / k;
    let title_top = pad + head_size + 8.0;
    let w2 = c.text(x0 * k, title_top * k, title_size * k, 700, O_WHITE, 1.0, Align::Left, &n.title) / k;
    // Cut to what it took: the same room at both ends.
    let w = (((x0 + w1.max(w2) + pad) * k).ceil() as u32).min(c.w);
    let mut out = Canvas::new(w, h);
    out.k = k;
    for row in 0..h {
        let from = (row * c.w * 4) as usize;
        let to = (row * w * 4) as usize;
        out.px[to..to + (w * 4) as usize].copy_from_slice(&c.px[from..from + (w * 4) as usize]);
    }
    out
}
