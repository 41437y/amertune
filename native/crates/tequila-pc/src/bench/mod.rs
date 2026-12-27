//! The benchmark, amertune's own (its classic version's `gameinput/bench.rs`; sequence, save, results and figures are the same, so that the two
//! versions can be compared): the same pad moves played from the same save, and the frames they cost.
//!
//! `LARP_BENCH=play` waits for the pipelines of earlier runs to be loaded, then presses A at the
//! title screen and on the card over the view of the city that follows the load, waits for the
//! street to settle, plays the sequence on pad slot 0 in place of the player's pad while the frames
//! are measured ([`measure`]), writes and shows the result, and ends the title. Nothing of the
//! player's reaches the title or the layer meanwhile ([`locks_input`]), and a
//! notice says so until the countdown; only the window's closing is left.
//! `LARP_BENCH=record` lets the player load the save, then holds the pad back until F3 is
//! pressed, so that the moves start where the save does; it writes down what comes next.
//! `LARP_BENCH_SEQUENCE` is the sequence's file ([`DEFAULT`] when there is none to play),
//! `LARP_BENCH_RESULTS` the folder the results go to, `LARP_BENCH_LABEL` a word kept with them.
//!
//! A sequence is a line per change: `<ms> <buttons> <left trigger> <right trigger> <left x>
//! <left y> <right x> <right y>`; `#` starts a comment.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub(crate) mod measure;
use measure::Figures;
use std::sync::{Mutex, PoisonError};

use tequila_input::pad::{A, PadState};
use tequila_overlay::overlay::{self, Band, Panel, Row, Span, Tone};

/// How long a sequence is.
const LENGTH: Duration = Duration::from_secs(60);
/// The world must have been drawn this long before it starts. The view of the city lasts eight to
/// ten seconds (logged on 24 December 2026), then the player is in the street. Nothing the title says
/// tells the two apart: it is in play in both, and the camera is the player's only once moved.
const SETTLE: Duration = Duration::from_secs(20);
/// Before a recording is offered, likewise.
const OFFER: Duration = Duration::from_secs(12);
/// A is still pressed this long into the world, for the card; not later, in the street.
const CARD: Duration = Duration::from_secs(7);
/// The key that starts it, F3: neither the title nor the layer has a use for it.
const START: u8 = 0x72;
/// Between the start asked for and the sequence. It begins with a [`nudge`] of the camera, the
/// same when recording and playing: untouched since the load, the camera is not the player's yet.
const COUNTDOWN: Duration = Duration::from_secs(3);
/// Draws a frame that a loading screen (a few tens) never has.
const WORLD_DRAWS: u64 = 500;
/// No pipeline must have been left to make for this long, before the save is loaded and again
/// before the sequence starts, however long that takes.
const LOADED: Duration = Duration::from_secs(5);
/// The title's window must have been in front this long before the sequence starts; asked for
/// this often and this many times, at the start and again in the street.
const FRONT: Duration = Duration::from_secs(3);
const ASK_EVERY: Duration = Duration::from_secs(1);
const ASKS: u32 = 5;
/// A press this often at the title screen, this long.
const PRESS_EVERY: Duration = Duration::from_secs(3);
const PRESS: Duration = Duration::from_millis(150);
/// The result stays this long before the title ends.
const RESULT: Duration = Duration::from_secs(10);

/// Twenty seconds still, a slow turn of the camera, then a walk straight ahead.
const DEFAULT: &str = "\
0 0 0 0 0 0 0 0
20000 0 0 0 0 0 0.5 0
32000 0 0 0 0 0 0 0
34000 0 0 0 0 0.6 0 0
58000 0 0 0 0 0 0 0
";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Play,
    Record,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase {
    /// The title screen and the load.
    Loading,
    /// The world is drawn, since then: the view of the city with its card, then the street.
    Settling(Instant),
    Countdown(Instant),
    Running(Instant),
    /// The result shows, since then.
    Shown(Instant),
    Over,
}

type Step = (u64, PadState);

fn parse(text: &str) -> Result<Vec<Step>, usize> {
    let mut steps: Vec<Step> = Vec::new();
    for (i, line) in text.trim_start_matches('\u{FEFF}').lines().enumerate() {
        let line = line.split('#').next().unwrap_or_default();
        let words: Vec<&str> = line.split_whitespace().collect();
        if words.is_empty() {
            continue;
        }
        let step = || -> Option<Step> {
            let [ms, buttons, axes @ ..] = &words[..] else { return None };
            let axes: Vec<f32> = axes.iter().map(|w| w.parse().ok()).collect::<Option<_>>()?;
            let &[left_trigger, right_trigger, left_x, left_y, right_x, right_y] = &axes[..] else { return None };
            if axes.iter().any(|v| !(-1.0..=1.0).contains(v)) {
                return None;
            }
            let buttons = buttons.parse().ok()?;
            let pad = PadState { buttons, left_trigger, right_trigger, left_x, left_y, right_x, right_y };
            Some((ms.parse().ok()?, pad))
        };
        let step = step().filter(|s| steps.last().is_none_or(|last| last.0 <= s.0)).ok_or(i + 1)?;
        steps.push(step);
    }
    if steps.is_empty() { Err(0) } else { Ok(steps) }
}

/// The sequence of a file, [`DEFAULT`] when there is none; why not, when it cannot be played.
fn read(path: Option<&Path>) -> Result<Vec<Step>, String> {
    let text = path.filter(|p| p.exists()).map_or(Ok(DEFAULT.to_owned()), std::fs::read_to_string);
    text.map_err(|e| e.to_string()).and_then(|t| parse(&t).map_err(|line| format!("line {line}")))
}

fn written(steps: &[Step]) -> String {
    let mut out = String::from("# ms buttons left_trigger right_trigger left_x left_y right_x right_y\n");
    for (ms, p) in steps {
        let _ = writeln!(
            out,
            "{ms} {} {} {} {} {} {} {}",
            p.buttons, p.left_trigger, p.right_trigger, p.left_x, p.left_y, p.right_x, p.right_y
        );
    }
    out
}

/// The pad `ms` into the sequence: the last change at or before it.
fn pad_at(steps: &[Step], ms: u64) -> PadState {
    steps[..steps.partition_point(|s| s.0 <= ms)].last().map_or_else(PadState::default, |s| s.1)
}

struct Bench {
    mode: Mode,
    phase: Phase,
    started: Instant,
    steps: Vec<Step>,
    sequence: Option<PathBuf>,
    results: PathBuf,
    label: String,
    /// Whether the last second's frames had the draws of a world, and when that second began, with
    /// the draws and frames counted then.
    world: bool,
    second: (Instant, (u64, u64)),
    /// In play, on foot, the world: for the log.
    state: (bool, bool, bool),
    /// Since when no pipeline is left to make.
    loaded: Option<Instant>,
    ready: bool,
    /// Since when the title's window is in front, and the asks left for it.
    front: Option<Instant>,
    asks: u32,
    last_ask: Instant,
    /// The street has settled: asked for anew.
    waiting: bool,
    /// The recording is offered, and its key was pressed since.
    offered: bool,
    asked: bool,
    /// The notice over the load, and whether it asks for a click.
    banner: Option<bool>,
    /// What the notice shows of the countdown.
    shown: u64,
    /// Whether the player was in play when the sequence started.
    playing: bool,
    /// The player was out of play (a pause, a cutscene, a death) at a moment of the sequence.
    broken: bool,
}

impl Bench {
    /// Counts the draws a frame, second by second.
    fn count(&mut self, (draws, frames): (u64, u64), now: Instant) {
        let (since, (draws0, frames0)) = self.second;
        if now.saturating_duration_since(since) >= Duration::from_secs(1) {
            self.world = draws.saturating_sub(draws0) / frames.saturating_sub(frames0).max(1) >= WORLD_DRAWS;
            self.second = (now, (draws, frames));
        }
    }

    /// One poll; the pad the title gets.
    fn step(&mut self, host: Option<PadState>, in_play: bool, settled_pipelines: bool, counts: (u64, u64), now: Instant) -> Option<PadState> {
        self.count(counts, now);
        if !settled_pipelines {
            self.loaded = None;
        } else if self.loaded.is_none() {
            self.loaded = Some(now);
        }
        let ready = self.loaded.is_some_and(|t| now.saturating_duration_since(t) >= LOADED);
        if self.ready != ready && !matches!(self.phase, Phase::Running(_) | Phase::Shown(_) | Phase::Over) {
            self.ready = ready;
            tracing::info!(ready, "benchmark: the pipelines");
        }
        let there = in_play && self.world;
        match self.phase {
            Phase::Loading | Phase::Settling(_) => {
                let settled = match self.phase {
                    _ if !there => {
                        if std::mem::take(&mut self.offered) {
                            overlay::hide();
                        }
                        self.phase = Phase::Loading;
                        Duration::ZERO
                    }
                    Phase::Settling(since) => now.saturating_duration_since(since),
                    _ => {
                        self.phase = Phase::Settling(now);
                        Duration::ZERO
                    }
                };
                if self.mode == Mode::Record {
                    return self.offer(host, there, if ready { settled } else { settled.min(CARD) }, now);
                }
                if self.banner != Some(self.waiting) {
                    self.banner = Some(self.waiting);
                    overlay::show(banner(self.waiting));
                }
                // (Those the world's load asked for too.)
                if settled >= SETTLE && ready {
                    if self.front.is_some_and(|t| now.saturating_duration_since(t) >= FRONT) {
                        self.waiting = false;
                        self.banner = None;
                        overlay::hide();
                        self.phase = Phase::Countdown(now);
                    } else if self.front.is_none() && !self.waiting {
                        self.waiting = true;
                        self.asks = ASKS;
                    }
                }
                let since = now.saturating_duration_since(self.started).as_millis() % PRESS_EVERY.as_millis();
                let press = ready && settled < CARD && since < PRESS.as_millis();
                Some(PadState { buttons: if press { A } else { 0 }, ..PadState::default() })
            }
            Phase::Countdown(since) => {
                let at = now.saturating_duration_since(since);
                if at >= COUNTDOWN && (self.mode == Mode::Record || self.front.is_some()) {
                    self.begin(in_play, now);
                    return Some(PadState::default());
                }
                let left = COUNTDOWN.saturating_sub(at).as_millis().div_ceil(1000) as u64;
                if self.mode == Mode::Record && self.shown != left {
                    self.shown = left;
                    overlay::show(notice(&format!("{} {left}", say("Enregistrement dans", "Recording in"))));
                }
                Some(nudge(at))
            }
            Phase::Running(since) => {
                if self.mode == Mode::Play && self.front.is_none() && !self.broken {
                    tracing::warn!("benchmark: another window came in front, the run is to be done again");
                    self.broken = true;
                }
                self.broken |= self.playing && !in_play;
                let at = now.saturating_duration_since(since);
                let pad = match self.mode {
                    Mode::Play => Some(pad_at(&self.steps, at.as_millis() as u64)),
                    Mode::Record => {
                        let pad = host.unwrap_or_default();
                        if self.steps.last().is_none_or(|s| s.1 != pad) {
                            self.steps.push((at.as_millis() as u64, pad));
                        }
                        host
                    }
                };
                if at >= LENGTH {
                    self.finish();
                    self.phase = Phase::Shown(now);
                }
                pad
            }
            Phase::Shown(since) => {
                if now.saturating_duration_since(since) >= RESULT {
                    self.phase = Phase::Over;
                    overlay::hide();
                    if self.mode == Mode::Play {
                        crate::system::ending::end("the benchmark is over");
                    }
                }
                if self.mode == Mode::Record { host } else { Some(PadState::default()) }
            }
            Phase::Over if self.mode == Mode::Play => Some(PadState::default()),
            Phase::Over => host,
        }
    }

    fn look_in_front(&mut self, front: bool, now: Instant) {
        if front {
            self.front.get_or_insert(now);
            return;
        }
        self.front = None;
        let before = matches!(self.phase, Phase::Loading | Phase::Settling(_));
        if self.mode == Mode::Play
            && before
            && self.asks > 0
            && now.saturating_duration_since(self.last_ask) >= ASK_EVERY
            && measure::to_front()
        {
            self.asks -= 1;
            self.last_ask = now;
        }
    }

    /// The world is there: the pad is held back until F3 is pressed, but for A while the card may
    /// want it.
    fn offer(&mut self, host: Option<PadState>, there: bool, settled: Duration, now: Instant) -> Option<PadState> {
        if !there {
            return host;
        }
        if settled >= OFFER && !self.offered {
            self.offered = true;
            self.asked = false;
            overlay::show(notice(say("Appuie sur F3 pour enregistrer", "Press F3 to record")));
        }
        if self.offered && self.asked {
            self.phase = Phase::Countdown(now);
        }
        let a = if settled < CARD { host.unwrap_or_default().buttons & A } else { 0 };
        Some(PadState { buttons: a, ..PadState::default() })
    }

    fn begin(&mut self, in_play: bool, now: Instant) {
        tracing::info!(mode = ?self.mode, label = self.label, in_play, "benchmark: the sequence starts");
        self.playing = in_play;
        if self.mode == Mode::Record {
            self.steps.clear();
            overlay::hide();
            crate::panels::toast::show("Benchmark", say("Enregistrement : 60 secondes", "Recording: 60 seconds"), [255, 92, 88]);
        }
        measure::start();
        self.broken = false;
        self.phase = Phase::Running(now);
    }

    fn finish(&mut self) {
        let figures = measure::stop();
        let mut saved = true;
        if self.mode == Mode::Record {
            saved = self.sequence.as_deref().is_some_and(|p| write(p, &written(&self.steps)));
            // (A pad never touched: nothing worth playing again.)
            saved &= self.steps.iter().any(|s| s.1.pressed());
        }
        let Some(f) = figures else {
            tracing::warn!("benchmark: too few frames, no result");
            return;
        };
        tracing::info!(label = self.label, broken = self.broken, "benchmark: {f:?}");
        if self.mode == Mode::Play {
            let when = stamp();
            let name = format!("{}{}{when}.txt", self.label, if self.label.is_empty() { "" } else { "-" });
            write(&self.results.join(name), &text(&f, &self.label, self.broken));
            append(&self.results.join("resultats.csv"), &csv(&f, &when, &self.label, self.broken));
        }
        overlay::show(panel(&f, self.mode, saved, self.broken));
    }
}

/// The pad `at` into the countdown: the camera a little to one side, and back.
fn nudge(at: Duration) -> PadState {
    let right_x = match at.as_millis() {
        0..200 => 0.4,
        200..400 => -0.4,
        _ => 0.0,
    };
    PadState { right_x, ..PadState::default() }
}

fn notice(text: &str) -> Panel {
    let span = Span { column: 0, text: text.to_owned(), tone: Tone::Heading };
    let columns = larp_core::i18n::display_width(text) as u16;
    Panel { columns, rows: vec![Row { band: Band::Title, spans: vec![span] }] }
}

/// Over the load of a run: what the player sees is not their own game, and does not hear them.
fn banner(click: bool) -> Panel {
    let mut lines = vec![
        (say("BENCHMARK EN COURS, commandes bloquées", "BENCHMARK RUNNING, controls locked"), Tone::Heading),
        (say("Ce n'est pas ta partie.", "This is not your save."), Tone::Text),
        (say("Alt+F4 pour arrêter.", "Alt+F4 to stop."), Tone::Text),
    ];
    if click {
        lines.push((say("Clique sur la fenêtre du jeu", "Click the game's window"), Tone::Later));
    }
    let row = |(i, (text, tone)): (usize, (&str, Tone))| Row {
        band: if i == 0 { Band::Title } else { Band::Plain },
        spans: vec![Span { column: 0, text: text.to_owned(), tone }],
    };
    fit(Panel { columns: 0, rows: lines.into_iter().enumerate().map(row).collect() }, 0)
}

/// As wide as its widest line, `least` columns at least.
fn fit(mut panel: Panel, least: u16) -> Panel {
    let ends = panel.rows.iter().flat_map(|row| &row.spans).map(|s| s.column + larp_core::i18n::display_width(&s.text) as u16);
    panel.columns = ends.max().unwrap_or(0).max(least);
    panel
}

fn say(fr: &'static str, en: &'static str) -> &'static str {
    if larp_core::i18n::language() == "fr" { fr } else { en }
}

fn write(path: &Path, text: &str) -> bool {
    let made = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(path, text));
    if let Err(e) = &made {
        tracing::warn!(path = %path.display(), %e, "benchmark: not written");
    }
    made.is_ok()
}

const CSV_HEAD: &str = "date;essai;images_s;bas_1pct;pire_ms;carte_pct;memoire_mo;images;affichees_par_image;pipelines_compiles;horloge_mhz;temperature_max;irregularite_ms;attentes_shaders;interrompu\n";

fn append(path: &Path, line: &str) {
    use std::io::Write as _;
    let new = !path.exists();
    let done = std::fs::OpenOptions::new().create(true).append(true).open(path).and_then(|mut f| {
        if new {
            f.write_all(CSV_HEAD.as_bytes())?;
        }
        f.write_all(line.as_bytes())
    });
    if let Err(e) = done {
        tracing::warn!(path = %path.display(), %e, "benchmark: the result is not added");
    }
}

fn csv(f: &Figures, when: &str, label: &str, broken: bool) -> String {
    format!(
        "{when};{label};{:.2};{:.2};{:.1};{};{};{};{};{};{};{};{:.2};{};{}\n",
        f.fps,
        f.low1_fps,
        f.worst_ms,
        f.busy.map_or(String::new(), |b| format!("{b:.1}")),
        f.card_mb,
        f.frames,
        f.shown_each,
        f.compiled,
        f.clock_mhz.map_or(String::new(), |c| format!("{c:.0}")),
        f.hottest.map_or(String::new(), |d| format!("{d:.0}")),
        f.jitter_ms,
        f.waits,
        if broken { "oui" } else { "non" }
    )
}

/// The result's lines: a label and its value.
fn lines(f: &Figures) -> Vec<(&'static str, String)> {
    let mut lines = vec![
        (say("Images réelles par seconde", "Real frames per second"), format!("{:.1}", f.fps)),
        (say("1 % le plus lent", "1% low"), format!("{:.1}", f.low1_fps)),
        (say("Pire image", "Worst frame"), format!("{:.0} ms", f.worst_ms)),
        (say("Carte graphique", "Graphics card"), f.busy.map_or("--".to_owned(), |b| format!("{b:.0} %"))),
        (say("Mémoire vidéo", "Video memory"), format!("{:.1} / {:.1} {}", f.card_mb as f64 / 1024.0, f.budget_mb as f64 / 1024.0, say("Go", "GB"))),
    ];
    if let (Some(clock), Some(hottest)) = (f.clock_mhz, f.hottest) {
        lines.push((say("Fréquence, température", "Clock, temperature"), format!("{clock:.0} MHz, {hottest:.0} °C")));
    }
    if f.compiled > 0 {
        lines.push((say("Pipelines compilés pendant", "Pipelines compiled meanwhile"), f.compiled.to_string()));
    }
    if f.waits > 0 {
        lines.push((say("Attentes de shaders", "Waits for shaders"), f.waits.to_string()));
    }
    if f.shown_each > 1 {
        lines.insert(1, (say("Frame gen", "Frame generation"), format!("x{}", f.shown_each)));
    }
    lines
}

fn text(f: &Figures, label: &str, broken: bool) -> String {
    let mut out = format!("Amertune benchmark {label}\n");
    for (name, value) in lines(f) {
        let _ = writeln!(out, "{name} : {value}");
    }
    if broken {
        out.push_str(say("Séquence interrompue : résultat à refaire\n", "Sequence interrupted: run it again\n"));
    }
    out
}

fn panel(f: &Figures, mode: Mode, saved: bool, broken: bool) -> Panel {
    const COLUMNS: u16 = 38;
    let title = match (mode, saved) {
        (Mode::Play, _) => say("Benchmark : résultat", "Benchmark: result"),
        (Mode::Record, true) => say("Séquence enregistrée", "Sequence recorded"),
        (Mode::Record, false) => say("Aucune touche de manette reçue", "No pad input received"),
    };
    let span = |column, text: String, tone| Span { column, text, tone };
    let mut rows = vec![
        Row { band: Band::Title, spans: vec![span(0, title.to_owned(), Tone::Heading)] },
        Row { band: Band::Rule, spans: Vec::new() },
    ];
    for (name, value) in lines(f) {
        let at = COLUMNS.saturating_sub(value.chars().count() as u16);
        rows.push(Row { band: Band::Plain, spans: vec![span(0, name.to_owned(), Tone::Dim), span(at, value, Tone::Value)] });
    }
    if broken {
        let note = say("Séquence interrompue", "Sequence interrupted");
        rows.push(Row { band: Band::Plain, spans: vec![span(0, note.to_owned(), Tone::Later)] });
    }
    fit(Panel { columns: COLUMNS, rows }, COLUMNS)
}

/// The local date and time, fit for a file's name.
fn stamp() -> String {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    // SAFETY: a plain structure the call fills.
    let t = unsafe {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    format!("{:04}-{:02}-{:02}_{:02}h{:02}m{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

impl Bench {
    /// One frame's input: what the game gets of the player's pad (`host`). `start`: F3 is held.
    fn frame(&mut self, host: PadState, start: bool) -> PadState {
        self.asked |= start;
        if self.phase == Phase::Over && self.mode == Mode::Record {
            return host;
        }
        let known = tequila_input::in_play();
        let in_play = known && !tequila_input::seated();
        let state = (known, in_play, self.world);
        if self.state != state {
            self.state = state;
            tracing::info!("benchmark: in play {}, on foot {}, world {}", state.0, state.1, state.2);
        }
        let now = Instant::now();
        self.look_in_front(measure::in_front(), now);
        let host = (self.mode == Mode::Record).then_some(host);
        self.step(host, in_play, measure::pipelines_settled(), measure::draws_and_frames(), now).unwrap_or_default()
    }

    fn new(mode: Mode, steps: Vec<Step>, now: Instant) -> Bench {
        Bench {
            mode,
            phase: Phase::Loading,
            started: now,
            steps,
            sequence: None,
            results: PathBuf::new(),
            label: String::new(),
            world: false,
            second: (now, (0, 0)),
            state: Default::default(),
            loaded: None,
            ready: false,
            front: None,
            asks: ASKS,
            last_ask: now,
            waiting: false,
            offered: false,
            asked: false,
            banner: None,
            shown: 0,
            playing: false,
            broken: false,
        }
    }
}

/// Whether the player's own input is held back from the title and from the layer, for as long as the
/// process lives: `LARP_BENCH=play` plays a sequence of its own, and what a player does meanwhile
/// would spoil it, or play on in the benchmark's save. The window's closing (Alt+F4) stays.
pub(crate) fn locks_input() -> bool {
    static LOCKED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *LOCKED.get_or_init(|| locks(&std::env::var("LARP_BENCH").unwrap_or_default()))
}

fn locks(mode: &str) -> bool {
    mode.trim() == "play"
}

fn held(key: u8) -> bool {
    // SAFETY: a plain question.
    unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(key.into()) < 0 }
}

static BENCH: Mutex<Option<Bench>> = Mutex::new(None);

/// The benchmark over the player's input when `LARP_BENCH` asks for one. Before the first frame.
pub(crate) fn start() {
    let mode = match std::env::var("LARP_BENCH").unwrap_or_default().trim() {
        "play" => Mode::Play,
        "record" => Mode::Record,
        _ => return,
    };
    let path = |name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let mut bench = Bench::new(mode, Vec::new(), Instant::now());
    bench.sequence = path("LARP_BENCH_SEQUENCE");
    bench.results = path("LARP_BENCH_RESULTS").unwrap_or_else(|| PathBuf::from("benchmark"));
    bench.label = std::env::var("LARP_BENCH_LABEL").unwrap_or_default();
    if mode == Mode::Play {
        match read(bench.sequence.as_deref()) {
            Ok(read) => bench.steps = read,
            // Not left to the player, whose input is held back: said, then the title ends.
            Err(why) => {
                tracing::warn!(why, "benchmark: the sequence cannot be played, the game ends");
                overlay::show(notice(say("Benchmark impossible : séquence illisible", "No benchmark: the sequence cannot be read")));
                bench.phase = Phase::Shown(Instant::now());
            }
        }
    }
    tracing::info!(?mode, steps = bench.steps.len(), "benchmark: waiting for the world");
    *BENCH.lock().unwrap_or_else(PoisonError::into_inner) = Some(bench);
    tequila_input::plays(locks_input(), |pad| {
        let start = !locks_input() && measure::in_front() && held(START);
        BENCH.lock().unwrap_or_else(PoisonError::into_inner).as_mut().map_or(pad, |bench| bench.frame(pad, start))
    });
    let seconds = || {
        loop {
            std::thread::sleep(Duration::from_secs(1));
            measure::second();
        }
    };
    if let Err(e) = std::thread::Builder::new().name("pc-bench".into()).spawn(seconds) {
        tracing::warn!("benchmark: the card is not looked at: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bench(mode: Mode, now: Instant) -> Bench {
        Bench { loaded: now.checked_sub(LOADED), front: now.checked_sub(FRONT), ..Bench::new(mode, parse(DEFAULT).unwrap(), now) }
    }

    #[test]
    fn only_the_benchmarks_own_run_holds_the_player_back() {
        assert!(locks("play") && locks(" play "));
        for free in ["", "record", "1", "0"] {
            assert!(!locks(free));
        }
    }

    #[test]
    fn a_sequence_reads_back_as_written() {
        let steps = parse(DEFAULT).unwrap();
        assert_eq!(parse(&written(&steps)).unwrap(), steps);
        assert_eq!(pad_at(&steps, 19_999), PadState::default());
        assert_eq!(pad_at(&steps, 20_000).right_x, 0.5);
        assert_eq!(pad_at(&steps, 40_000).left_y, 0.6);
        assert_eq!(pad_at(&steps, 59_000), PadState::default());
        // A bad line, a time that goes back and an empty file play nothing.
        assert_eq!(parse("0 0 0 0 0 0 0 0\n5 1 2\n"), Err(2));
        assert_eq!(parse("9 0 0 0 0 0 0 0\n5 0 0 0 0 0 0 0\n"), Err(2));
        assert_eq!(parse("# nothing\n"), Err(0));
    }

    #[test]
    fn a_sequence_that_cannot_be_read_is_not_played() {
        let path = std::env::temp_dir().join(format!("larp-bench-{}.txt", std::process::id()));
        assert_eq!(read(Some(&path)), Ok(parse(DEFAULT).unwrap()), "no file");
        for bad in [&b"0 0 0 0 0 0 0 0\n5 1 2\n"[..], b"# nothing\n", b"\xff\xfe0\x00"] {
            std::fs::write(&path, bad).unwrap();
            assert!(read(Some(&path)).is_err());
        }
        std::fs::remove_file(&path).unwrap();
    }

    /// A world's draws at `s`: 5000 a frame, 20 frames a second.
    fn drawn(s: f64) -> (u64, u64) {
        ((s * 100_000.0) as u64, (s * 20.0) as u64)
    }

    #[test]
    fn it_starts_by_itself_once_the_street_has_settled() {
        let t0 = Instant::now();
        let at = |s: f64| t0 + Duration::from_secs_f64(s);
        let mut b = bench(Mode::Play, t0);
        let step = |b: &mut Bench, s: f64| b.step(None, true, true, drawn(s), at(s)).unwrap();
        assert_eq!(b.step(None, false, true, (0, 0), at(0.0)).unwrap().buttons, A);
        assert_eq!(b.step(None, false, true, (0, 0), at(0.5)).unwrap().buttons, 0);
        // A loading screen, though the title says the player is in play: few draws a frame.
        b.step(None, true, true, (100, 20), at(1.5));
        assert_eq!(b.phase, Phase::Loading);
        // The city: A is pressed for its card.
        assert_eq!(step(&mut b, 3.0).buttons, A);
        assert_eq!(b.phase, Phase::Settling(at(3.0)));
        assert_eq!(step(&mut b, 9.0).buttons, A);
        // The street: not any more, though nothing the title says has changed.
        for s in [12.0, 15.0, 18.0, 21.0] {
            assert_eq!(step(&mut b, s).buttons, 0);
            assert_eq!(b.phase, Phase::Settling(at(3.0)));
        }
        step(&mut b, 23.5);
        assert_eq!(b.phase, Phase::Countdown(at(23.5)));
        // The camera is moved, and back.
        assert_eq!(step(&mut b, 23.6).right_x, 0.4);
        assert_eq!(step(&mut b, 23.8).right_x, -0.4);
        assert_eq!(step(&mut b, 24.0), PadState::default());
        step(&mut b, 27.0);
        assert_eq!(b.phase, Phase::Running(at(27.0)));
        // The player's own pad is not heard while it plays.
        let own = PadState { buttons: A, ..PadState::default() };
        assert_eq!(b.step(Some(own), true, true, (0, 0), at(28.0)), Some(PadState::default()));
        assert_eq!(b.step(Some(own), true, true, (0, 0), at(48.0)).unwrap().right_x, 0.5);
        assert!(!b.broken);
        b.step(None, false, true, (0, 0), at(49.0));
        assert!(b.broken);
    }

    /// A player pressing everything there is.
    const HELD: PadState = PadState { buttons: A | 0xF000, left_trigger: 1.0, right_trigger: 1.0, left_x: 1.0, left_y: 1.0, right_x: 1.0, right_y: 1.0 };

    #[test]
    fn nothing_of_the_players_passes_from_the_start_to_the_end_of_a_run() {
        let t0 = Instant::now();
        let mut b = bench(Mode::Play, t0);
        b.loaded = None;
        for phase in [Phase::Loading, Phase::Settling(t0), Phase::Countdown(t0), Phase::Running(t0), Phase::Shown(t0), Phase::Over] {
            b.phase = phase;
            let p = b.frame(HELD, false);
            assert!(p.buttons & !A == 0 && p.left_y == 0.0 && p.left_trigger == 0.0, "{phase:?}");
        }
        // A recording is the player's.
        let mut b = bench(Mode::Record, t0);
        b.phase = Phase::Over;
        assert_eq!(b.frame(HELD, true), HELD);
        assert!(b.asked);
    }

    #[test]
    fn the_notice_stays_until_the_countdown() {
        let t0 = Instant::now();
        let at = |s: f64| t0 + Duration::from_secs_f64(s);
        let mut b = bench(Mode::Play, t0);
        b.front = None;
        b.step(None, false, true, (0, 0), at(0.0));
        assert_eq!(b.banner, Some(false));
        for s in [2.0, 23.0] {
            b.step(None, true, true, drawn(s), at(s));
        }
        b.step(None, true, true, drawn(23.1), at(23.1));
        assert_eq!(b.banner, Some(true), "the click is asked for");
        b.front = Some(at(23.0));
        b.step(None, true, true, drawn(27.0), at(27.0));
        assert!(matches!(b.phase, Phase::Countdown(_)) && b.banner.is_none());
        b.step(None, true, true, drawn(31.0), at(31.0));
        assert!(matches!(b.phase, Phase::Running(_)) && b.banner.is_none());
        // Every line within the panel, with the click's or not.
        for click in [false, true] {
            let p = banner(click);
            assert_eq!(p.rows.len(), if click { 4 } else { 3 });
            assert!(p.rows.iter().all(|r| larp_core::i18n::display_width(&r.spans[0].text) as u16 <= p.columns));
        }
    }

    #[test]
    fn the_save_is_not_loaded_before_the_pipelines() {
        let t0 = Instant::now();
        let at = |s: f64| t0 + Duration::from_secs_f64(s);
        let mut b = bench(Mode::Play, t0);
        b.loaded = None;
        for s in [0.0, 3.0, 60.0] {
            assert_eq!(b.step(None, false, false, (0, 0), at(s)).unwrap().buttons, 0);
        }
        assert_eq!(b.step(None, false, true, (0, 0), at(63.0)).unwrap().buttons, 0);
        assert_eq!(b.step(None, false, true, (0, 0), at(66.0)).unwrap().buttons, 0);
        assert_eq!(b.step(None, false, true, (0, 0), at(69.0)).unwrap().buttons, A);
        // Still being made in the street: the start waits, however long.
        b.step(None, true, false, drawn(70.0), at(70.0));
        for s in [95.0, 200.0, 900.0] {
            b.step(None, true, false, drawn(s), at(s));
            assert!(matches!(b.phase, Phase::Settling(_)));
        }
        b.step(None, true, true, drawn(901.0), at(901.0));
        assert!(matches!(b.phase, Phase::Settling(_)));
        b.step(None, true, true, drawn(906.5), at(906.5));
        assert!(matches!(b.phase, Phase::Countdown(_)));
    }

    #[test]
    fn another_window_in_front_holds_the_start_and_spoils_a_run() {
        let t0 = Instant::now();
        let at = |s: f64| t0 + Duration::from_secs_f64(s);
        let mut b = bench(Mode::Play, t0);
        let step = |b: &mut Bench, front, s: f64| {
            b.look_in_front(front, at(s));
            b.step(None, true, true, drawn(s), at(s))
        };
        for s in [2.0, 23.0, 60.0] {
            step(&mut b, false, s);
            assert!(matches!(b.phase, Phase::Settling(_)));
        }
        assert!(b.waiting);
        // In front: a few seconds more.
        step(&mut b, true, 61.0);
        assert!(matches!(b.phase, Phase::Settling(_)));
        step(&mut b, true, 64.5);
        assert!(matches!(b.phase, Phase::Countdown(_)) && !b.waiting);
        // Gone again at the end of the countdown: not yet.
        step(&mut b, false, 68.0);
        assert!(matches!(b.phase, Phase::Countdown(_)));
        step(&mut b, true, 69.0);
        assert!(matches!(b.phase, Phase::Running(_)) && !b.broken);
        step(&mut b, false, 80.0);
        step(&mut b, true, 81.0);
        assert!(b.broken);
    }

    #[test]
    fn a_cut_to_the_street_starts_the_wait_anew() {
        let t0 = Instant::now();
        let at = |s: f64| t0 + Duration::from_secs_f64(s);
        let mut b = bench(Mode::Play, t0);
        b.step(None, true, true, drawn(2.0), at(2.0));
        assert_eq!(b.phase, Phase::Settling(at(2.0)));
        let (draws, frames) = drawn(2.0);
        b.step(None, true, true, (draws + 100, frames + 20), at(11.0));
        assert_eq!(b.phase, Phase::Loading);
        b.step(None, true, true, (draws + 100_100, frames + 40), at(12.0));
        assert_eq!(b.phase, Phase::Settling(at(12.0)));
    }

    #[test]
    fn a_recording_starts_once_its_key_is_pressed() {
        let t0 = Instant::now();
        let mut b = bench(Mode::Record, t0);
        let own = PadState { buttons: A, left_y: 1.0, ..PadState::default() };
        let step = |b: &mut Bench, pad, in_play, s: f64| {
            b.step(pad, in_play, true, drawn(s), t0 + Duration::from_secs_f64(s))
        };
        // The menus are the player's; in the world the pad is held back, but for the card's A.
        assert_eq!(step(&mut b, Some(own), false, 0.5), Some(own));
        assert_eq!(step(&mut b, Some(own), true, 2.0), Some(PadState { buttons: A, ..PadState::default() }));
        assert_eq!(step(&mut b, Some(own), true, 10.0), Some(PadState::default()));
        assert!(!b.offered);
        // Too early: a press before it is offered does not count.
        b.asked = true;
        // Nothing touched: it is offered all the same.
        step(&mut b, None, true, 14.5);
        assert!(b.offered && matches!(b.phase, Phase::Settling(_)));
        step(&mut b, None, true, 16.0);
        assert!(matches!(b.phase, Phase::Settling(_)));
        b.asked = true;
        step(&mut b, None, true, 17.0);
        assert!(matches!(b.phase, Phase::Countdown(_)));
        assert_eq!(step(&mut b, None, true, 17.1).unwrap().right_x, 0.4);
        step(&mut b, None, true, 20.5);
        assert!(matches!(b.phase, Phase::Running(_)));
    }

    #[test]
    fn a_recording_keeps_the_changes_and_leaves_the_pad_alone() {
        let t0 = Instant::now();
        let mut b = bench(Mode::Record, t0);
        b.steps.clear();
        b.phase = Phase::Running(t0);
        let walk = PadState { left_y: 1.0, ..PadState::default() };
        for (ms, pad) in [(0, None), (10, None), (20, Some(walk)), (30, Some(walk)), (40, None)] {
            assert_eq!(b.step(pad, true, true, (0, 0), t0 + Duration::from_millis(ms)), pad);
        }
        assert_eq!(b.steps, vec![(0, PadState::default()), (20, walk), (40, PadState::default())]);
    }

    #[test]
    fn a_result_is_a_line_with_a_field_for_each_head() {
        let f = Figures { frames: 1400, fps: 23.4, low1_fps: 18.0, worst_ms: 80.0, busy: None, card_mb: 5400, budget_mb: 7100, shown_each: 3, compiled: 2, waits: 1, clock_mhz: Some(1850.4), hottest: None, jitter_ms: 0.21 };
        assert_eq!(csv(&f, "d", "l", false).split(';').count(), CSV_HEAD.split(';').count());
        assert!(text(&f, "l", true).lines().count() >= 7);
    }
}
