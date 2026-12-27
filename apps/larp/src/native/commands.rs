//! amertune native: what a launcher asks for without a game: `native-setup <game>` makes everything a start needs and starts nothing, `native-status
//! <game> --json` says how far that is and writes nothing, `native-clean` takes away what was made. (`CONTRAT-LANCEUR.md` has the launcher's side.)
use std::path::{Path, PathBuf};

use anyhow::{Result, bail, ensure};

use super::{BUILD, NOT_NATIVE, PROGRAM, Places, Ready, Run, card, made_by, making, parts, prepare, runs, window};

/// `native-setup`: something is still to be made, because the player stopped it or it could not be. The same command goes on from there.
const NOT_FINISHED: i32 = 4;
/// The game runs already.
const RUNNING: i32 = 1;

/// Makes the files, the game's program and the pipelines. 0: a start has nothing left to make; else [`NOT_FINISHED`], [`RUNNING`] or [`NOT_NATIVE`],
/// behind a line that says why.
pub(super) fn setup(game: &Path) -> Result<i32> {
    let run = Run { game, series_s: false, stream_budget: None, card_budget: None, arguments: &[] };
    let places = Places::find(game)?;
    if runs(&places.folder.join(PROGRAM)) {
        println!("native         the game is running already");
        return Ok(RUNNING);
    }
    prepare::stop_later(&places.folder);
    let came = places.native(&run).ready(true);
    window::clear_embed();
    Ok(match came {
        Err(why) => {
            println!("engine         native: not used: {why:#}");
            NOT_NATIVE
        }
        Ok(Ready::Over(_)) => {
            println!("native         stopped; the next time goes on from here");
            NOT_FINISHED
        }
        Ok(Ready::Play { job, whole, .. }) if whole && (job.is_done() || !job.has_list()) => {
            println!("native         ready");
            0
        }
        Ok(Ready::Play { .. }) => {
            println!("native         not everything was made; the next time goes on from here");
            NOT_FINISHED
        }
    })
}

/// How far the preparation is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// The next start goes straight into the game.
    Ready,
    /// Begun, or the pipelines are not all there.
    Partial,
    /// Made by another version of ours.
    Stale,
    None,
    /// The native version cannot run here.
    Refused,
}

/// What there is, as [`status`] finds it.
#[derive(Clone, Copy, Debug)]
struct Found {
    /// The game's shaders are there as this version makes them, and whether the ones there will do meanwhile.
    pack: bool,
    pack_will_do: bool,
    /// A pack is there at all, or was begun.
    pack_file: bool,
    begun: bool,
    /// Our parts are this version's, and the game's program is there.
    program: bool,
    done: bool,
    list: bool,
}

impl Found {
    /// The state, the word for why, and whether a start goes into the game without converting shaders first.
    fn state(self) -> (State, &'static str, bool) {
        let playable = self.pack || self.pack_will_do;
        let (state, why) = match self {
            Found { pack: false, pack_file: false, begun: false, .. } => (State::None, "nothing"),
            Found { pack: false, pack_file: true, .. } => (State::Stale, "shaders"),
            Found { pack: false, .. } => (State::Partial, "shaders"),
            Found { program: false, .. } => (State::Stale, "program"),
            // (Those of compute may be made; the rest is known only when the game was played.)
            Found { list: false, .. } => (State::Partial, "no_list"),
            Found { done: false, .. } => (State::Partial, "pipelines"),
            _ => (State::Ready, ""),
        };
        (state, why, playable)
    }
}

/// One line of JSON. (0 even where the native version is refused: the line says it.)
pub(super) fn status(game: &Path) -> Result<i32> {
    let places = Places::find(game)?;
    let running = runs(&places.folder.join(PROGRAM));
    let build = std::fs::read(game).map(|bytes| blake3::hash(&bytes).to_hex());
    let (state, why, playable, text) = match build {
        Err(why) => (State::Refused, "no_game", false, format!("reading {}: {why}", game.display())),
        Ok(build) if build.as_str() != BUILD => (State::Refused, "game_version", false, format!("its BLAKE3 is {build}")),
        Ok(build) => match card::ask(places.cvv) {
            Err(why) => (State::Refused, refusal(&why.to_string()), false, why.to_string()),
            Ok(card) => {
                let (state, why, playable) = found(&places, &build, &card).state();
                (state, why, playable, card)
            }
        },
    };
    let heap = larp_gpu::nvprofile::heap_of(&places.folder.join(PROGRAM)).ok();
    println!("{}", line(state, why, playable, running, heap, &text));
    Ok(0)
}

fn found(places: &Places, build: &str, card: &str) -> Found {
    let folder = &places.folder;
    let (made_for, by) = (format!("{build} {}", card::kind(card)), made_by(card::kind(card)));
    let source = making::Source { build: &made_for, by: &by };
    let program = folder.join(PROGRAM);
    let there = program.is_file();
    let job = prepare::Job { program, threads: places.threads, log: None, card: card.to_owned(), cache: places.config.cache_dir.clone() };
    Found {
        pack: making::missing(folder, &source, &making::STEPS).is_empty(),
        pack_will_do: making::will_do(folder, &source, &making::STEPS),
        pack_file: making::STEPS.iter().any(|step| folder.join(step.file).is_file()),
        begun: folder.join(making::WORK).is_dir(),
        program: there && parts::are_there(folder, parts::PARTS),
        done: job.is_done(),
        list: job.has_list(),
    }
}

/// The word for why the card was refused, from what [`card::ask`] says.
fn refusal(why: &str) -> &'static str {
    match why.split_once(" lacks ") {
        // (Behind a semicolon comes advice, or the next card: the first one counts.)
        Some((_, lacks)) if lacks.split(';').next().unwrap_or_default().trim() == card::IN_PLACE => "resizable_bar",
        Some(_) => "card",
        None => "no_answer",
    }
}

fn line(state: State, why: &str, playable: bool, running: bool, heap: Option<Option<u32>>, text: &str) -> String {
    let state = match state {
        State::Ready => "ready",
        State::Partial => "partial",
        State::Stale => "stale",
        State::None => "none",
        State::Refused => "refused",
    };
    // (512 is what the driver gives a program nobody has set anything for; nothing: there is no driver of NVIDIA's.)
    let heap = heap.map_or("null".to_owned(), |mib| mib.unwrap_or(512).to_string());
    format!(
        r#"{{"v":1,"state":"{state}","reason":"{why}","playable":{playable},"running":{running},"carries_list":{},"shader_heap_mb":{heap},"detail":{}}}"#,
        parts::GIVEN.is_some(),
        window::json(text)
    )
}

/// What a start makes in its folder. Nothing else in there is touched: the parts we ship, D3D12.
const MADE: [&str; 5] = [PROGRAM, prepare::DONE, "render.pack", "render.pack.missing.txt", making::LIST];

/// Takes away what was made on this PC, and says how many bytes that were.
pub(super) fn clean() -> Result<i32> {
    let folder = super::beside()?.join("native");
    if runs(&folder.join(PROGRAM)) {
        println!("native         the game is running: nothing was deleted");
        return Ok(RUNNING);
    }
    prepare::stop_later(&folder);
    ensure!(!prepare::goes_on(&folder), "pipelines are still being made in the background");
    let cache = larp_core::Config::load()?.cache_dir;
    println!("native         {} bytes freed", clean_in(&folder, &cache)?);
    Ok(0)
}

fn clean_in(folder: &Path, cache: &Path) -> Result<u64> {
    ensure!(folder.is_absolute() && cache.is_absolute(), "these folders are not whole paths: {} and {}", folder.display(), cache.display());
    let mut all: Vec<PathBuf> = MADE.iter().flat_map(|name| [folder.join(name), folder.join(format!("{name}.from"))]).collect();
    let part = |name: &str| name.ends_with(".part") && MADE.iter().any(|made| name.strip_prefix(made).is_some_and(|rest| rest.starts_with('.')));
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    all.extend(entries.filter(|e| e.file_name().to_str().is_some_and(part)).map(|e| e.path()));
    all.extend([folder.join(making::WORK), cache.join("pipelines").join("pc")]);
    let mut freed = 0;
    for path in all {
        // (A link is not followed: what it leads to is not ours.)
        let Ok(about) = std::fs::symlink_metadata(&path) else { continue };
        let bytes = if about.is_dir() { making::size(&path) } else { about.len() };
        let gone = if about.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
        if let Err(why) = gone {
            bail!("deleting {}: {why} ({freed} bytes freed before)", path.display());
        }
        freed += bytes;
    }
    Ok(freed)
}

#[cfg(test)]
mod tests {
    use super::super::tests::Scratch;
    use super::*;

    const READY: Found = Found { pack: true, pack_will_do: true, pack_file: true, begun: false, program: true, done: true, list: true };

    #[test]
    fn the_state_says_what_the_next_start_has_to_do() {
        let of = |found: Found| found.state();
        assert_eq!(of(READY), (State::Ready, "", true));
        assert_eq!(of(Found { done: false, ..READY }), (State::Partial, "pipelines", true));
        assert_eq!(of(Found { list: false, done: false, ..READY }), (State::Partial, "no_list", true));
        assert_eq!(of(Found { program: false, ..READY }), (State::Stale, "program", true));
        let old = Found { pack: false, ..READY };
        assert_eq!(of(old), (State::Stale, "shaders", true), "of another maker: it still runs");
        assert_eq!(of(Found { pack_will_do: false, ..old }), (State::Stale, "shaders", false));
        let nothing = Found { pack: false, pack_will_do: false, pack_file: false, begun: false, program: false, done: false, list: true };
        assert_eq!(of(nothing), (State::None, "nothing", false));
        assert_eq!(of(Found { begun: true, ..nothing }), (State::Partial, "shaders", false));
    }

    #[test]
    fn a_refusal_has_a_word() {
        assert_eq!(refusal(&format!("A card lacks {}", card::IN_PLACE)), "resizable_bar");
        assert_eq!(refusal(&format!("A card lacks {}; if it is on, x; B card lacks mesh shaders", card::IN_PLACE)), "resizable_bar");
        assert_eq!(refusal(&format!("A card lacks mesh shaders, {}", card::IN_PLACE)), "card");
        assert_eq!(refusal("the graphics card did not say what it can do within 30 s"), "no_answer");
    }

    #[test]
    fn the_line_is_json() {
        let said = line(State::Partial, "pipelines", true, false, Some(None), "a \"card\" \\ x");
        assert!(said.starts_with(r#"{"v":1,"state":"partial","reason":"pipelines","playable":true,"running":false,"carries_list":"#), "{said}");
        assert!(said.ends_with(r#","shader_heap_mb":512,"detail":"a \"card\" \\ x"}"#), "{said}");
        assert!(line(State::Ready, "", true, false, Some(Some(1024)), "").contains(r#""shader_heap_mb":1024,"#));
        assert!(line(State::Ready, "", true, false, None, "").contains(r#""shader_heap_mb":null,"#));
    }

    #[test]
    fn only_what_was_made_is_cleaned() {
        let at = Scratch::new("clean");
        let (folder, cache) = (at.0.join("native"), at.0.join("cache"));
        for dir in [folder.join("making/render.pack-1"), folder.join("D3D12"), cache.join("pipelines/pc")] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let made = [
            PROGRAM, "prepared.txt", "render.pack", "render.pack.from", "render.pack.missing.txt", "render.pack.part", "render.pipelines", "render.pipelines.from",
            "render.pipelines.12.part", "making/render.pack-1/a",
        ];
        let stays = ["amertune_native.dll", "amertune-native-maker.exe", "D3D12/D3D12Core.dll", "render.package", "my.part"];
        made.iter().chain(&stays).for_each(|name| std::fs::write(folder.join(name), b"1234").unwrap());
        std::fs::write(cache.join("pipelines/pc/pipelines.list"), b"1234").unwrap();
        std::fs::write(cache.join("pipelines/created-pipelines.bin"), b"1234").unwrap();
        assert_eq!(clean_in(&folder, &cache).unwrap(), 4 * (made.len() as u64 + 1));
        assert!(made.iter().all(|name| !folder.join(name).exists()) && !folder.join("making").exists() && !cache.join("pipelines/pc").exists());
        assert!(stays.iter().all(|name| folder.join(name).is_file()) && cache.join("pipelines/created-pipelines.bin").is_file());
        assert_eq!(clean_in(&folder, &cache).unwrap(), 0);
        assert!(clean_in(Path::new("native"), &cache).is_err());
    }
}
