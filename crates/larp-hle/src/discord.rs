//! Discord status (Rich Presence): "Amertune", the game's name, the mission in progress and the
//! story's completion, and the time played, sent to the Discord client running on this computer.
//!
//! Nothing leaves the computer from here: Discord's own client takes the status over its local
//! pipe (`\\.\pipe\discord-ipc-N`) and shows it. Without Discord, nothing happens.
//!
//! The mission and the completion are read from the newest save's header, strictly read-only:
//! the title writes them there in clear (the `ASAV` header: the save's title, UTF-16, at 0x28, an
//! "(Autosave) " or "(Auto) " prefix taken off; the completion, an `f32` percentage, at 0x158). Method after
//! michaelpopi1's GTA-VI-Rich-Presence v1.1.1 (github.com/michaelpopi1/GTA-VI-Rich-Presence,
//! GPL-3.0), `read_latest_save_info`.
//!
//! `LARP_DISCORD`: `1` turns it on (off by default). `LARP_DISCORD_APP_ID`: the Discord
//! application whose name and icon the status shows (amertune's own, set by the launcher).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::runtime::Title;

/// How often the save is looked at and the status refreshed (when it changed).
const EVERY: Duration = Duration::from_secs(15);
/// The game's name in the status.
const GAME: &str = "Grand Theft Auto VI";

/// What the newest save says.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SaveInfo {
    pub mission: Option<String>,
    pub completion: Option<f32>,
}

/// Starts the status thread for `title`, when `LARP_DISCORD` asks for it.
pub fn start(title: &Title) {
    static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let on = std::env::var("LARP_DISCORD").is_ok_and(|v| matches!(v.trim(), "1" | "on" | "true"));
    if !on {
        return;
    }
    let Some(app_id) = std::env::var("LARP_DISCORD_APP_ID").ok().map(|v| v.trim().to_owned()).filter(|v| {
        !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit())
    }) else {
        tracing::warn!("discord: LARP_DISCORD_APP_ID missing or not a number; no status");
        return;
    };
    if STARTED.swap(true, std::sync::atomic::Ordering::AcqRel) {
        return;
    }
    let saves = if title.storage.as_os_str().is_empty() { None } else { Some(title.saves()) };
    let started = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let _ = std::thread::Builder::new().name("discord".into()).spawn(move || run(&app_id, saves, started));
    tracing::info!("discord: status on");
}

fn run(app_id: &str, saves: Option<PathBuf>, started: u64) {
    let mut pipe: Option<std::fs::File> = None;
    let mut sent: Option<String> = None;
    loop {
        let info = saves.as_deref().and_then(newest_save).and_then(|p| read_save(&p));
        let activity = activity_json(info.as_ref(), started);
        if pipe.is_none() {
            pipe = connect(app_id);
            sent = None;
        }
        if let Some(p) = pipe.as_mut()
            && sent.as_deref() != Some(activity.as_str())
        {
            let nonce = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
            let msg = format!(
                r#"{{"cmd":"SET_ACTIVITY","args":{{"pid":{},"activity":{}}},"nonce":"{nonce}"}}"#,
                std::process::id(),
                activity
            );
            if send(p, 1, &msg).and_then(|()| receive(p)).is_ok() {
                sent = Some(activity);
            } else {
                pipe = None;
            }
        }
        std::thread::sleep(EVERY);
    }
}

/// The local pipe of a running Discord client, after the handshake.
fn connect(app_id: &str) -> Option<std::fs::File> {
    for n in 0..10 {
        let path = format!(r"\\.\pipe\discord-ipc-{n}");
        let Ok(mut p) = std::fs::OpenOptions::new().read(true).write(true).open(&path) else {
            continue;
        };
        let hello = format!(r#"{{"v":1,"client_id":"{app_id}"}}"#);
        if send(&mut p, 0, &hello).and_then(|()| receive(&mut p)).is_ok() {
            tracing::info!("discord: connected");
            return Some(p);
        }
    }
    None
}

/// One frame: opcode, length, JSON.
fn send(p: &mut std::fs::File, op: u32, json: &str) -> std::io::Result<()> {
    let mut frame = Vec::with_capacity(8 + json.len());
    frame.extend(op.to_le_bytes());
    frame.extend((json.len() as u32).to_le_bytes());
    frame.extend(json.as_bytes());
    p.write_all(&frame)
}

/// Reads (and drops) one reply frame; an error on a close (opcode 2).
fn receive(p: &mut std::fs::File) -> std::io::Result<()> {
    let mut head = [0u8; 8];
    p.read_exact(&mut head)?;
    let op = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
    let len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
    let mut body = vec![0u8; len.min(1 << 20)];
    p.read_exact(&mut body)?;
    if op == 2 {
        return Err(std::io::Error::other("discord closed the connection"));
    }
    Ok(())
}

pub(crate) fn activity_json(info: Option<&SaveInfo>, started: u64) -> String {
    let mission = info.and_then(|i| i.mission.as_deref());
    let state = match (mission, info.and_then(|i| i.completion)) {
        (Some(m), Some(c)) => format!("{m} ({c:.1} %)"),
        (Some(m), None) => m.to_owned(),
        (None, _) => larp_core::i18n::text("discord.playing").to_owned(),
    };
    format!(
        r#"{{"details":"{}","state":"{}","timestamps":{{"start":{started}}},"assets":{{"large_image":"amertune","large_text":"amertune"}},"instance":false}}"#,
        escape(GAME),
        escape(&clip(&state, 120))
    )
}

fn clip(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// The story's completion (percent) in the newest save of a profile's folder; none without one.
pub(crate) fn completion_in(user: &Path) -> Option<f32> {
    newest_save_in(user).and_then(|p| read_save(&p)).and_then(|i| i.completion)
}

/// The newest save of the profile in use.
fn newest_save(saves: &Path) -> Option<PathBuf> {
    newest_save_in(&crate::profiles::user_folder(saves))
}

/// The newest `USER/CONTAINER/SARC*/v*/0` at least 0x160 bytes long.
fn newest_save_in(user: &Path) -> Option<PathBuf> {
    let dirs = |p: &Path| -> Vec<PathBuf> {
        std::fs::read_dir(p)
            .map(|r| r.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.is_dir()).collect())
            .unwrap_or_default()
    };
    let starts = |p: &Path, prefix: &str| {
        p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.to_ascii_uppercase().starts_with(prefix))
    };
    let mut best: Option<(SystemTime, PathBuf)> = None;
    for container in dirs(user) {
        for sarc in dirs(&container).into_iter().filter(|p| starts(p, "SARC")) {
            for v in dirs(&sarc).into_iter().filter(|p| starts(p, "V")) {
                let f = v.join("0");
                let Ok(m) = f.metadata() else { continue };
                if m.len() < 0x160 {
                    continue;
                }
                let t = m.modified().unwrap_or(UNIX_EPOCH);
                if best.as_ref().is_none_or(|(b, _)| t > *b) {
                    best = Some((t, f));
                }
            }
        }
    }
    best.map(|(_, f)| f)
}

fn read_save(path: &Path) -> Option<SaveInfo> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut head = vec![0u8; 0x164];
    let n = f.read(&mut head).ok()?;
    parse_header(&head[..n])
}

pub(crate) fn parse_header(head: &[u8]) -> Option<SaveInfo> {
    if head.len() < 0x160 || &head[..4] != b"ASAV" {
        return None;
    }
    let units: Vec<u16> = head[0x28..0x120]
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&u| u != 0)
        .collect();
    let title = String::from_utf16_lossy(&units);
    let title = title.trim();
    // The autosave mark is in the game's language ("(Autosave) ", "(Auto) " in French).
    let mission = title
        .strip_prefix('(')
        .and_then(|t| t.split_once(") "))
        .map_or(title, |(_, rest)| rest)
        .trim();
    let pct = f32::from_le_bytes([head[0x158], head[0x159], head[0x15a], head[0x15b]]);
    Some(SaveInfo {
        mission: (!mission.is_empty()).then(|| mission.to_owned()),
        completion: (0.0..=100.0).contains(&pct).then_some((pct * 100.0).round() / 100.0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(title: &str, pct: f32) -> Vec<u8> {
        let mut h = vec![0u8; 0x164];
        h[..4].copy_from_slice(b"ASAV");
        for (i, u) in title.encode_utf16().enumerate() {
            h[0x28 + 2 * i..0x2a + 2 * i].copy_from_slice(&u.to_le_bytes());
        }
        h[0x158..0x15c].copy_from_slice(&pct.to_le_bytes());
        h
    }

    #[test]
    fn a_save_header_gives_the_mission_and_the_completion() {
        let info = parse_header(&header("(Autosave) Hard Landing", 12.5)).unwrap();
        assert_eq!(info.mission.as_deref(), Some("Hard Landing"));
        assert_eq!(info.completion, Some(12.5));
        let french = parse_header(&header("(Auto) Frais de labo", 6.93)).unwrap();
        assert_eq!(french.mission.as_deref(), Some("Frais de labo"));
        let manual = parse_header(&header("Plomberie", 5.94)).unwrap();
        assert_eq!(manual.mission.as_deref(), Some("Plomberie"));
        assert!(parse_header(b"nope").is_none());
        let mut bad = header("X", 12.5);
        bad[0] = b'B';
        assert!(parse_header(&bad).is_none());
    }

    #[test]
    fn the_status_is_valid_json_text() {
        let info = SaveInfo { mission: Some("A \"quoted\" one".into()), completion: Some(3.25) };
        let a = activity_json(Some(&info), 42);
        assert!(a.contains(r#""state":"A \"quoted\" one (3.2 %)""#) || a.contains(r#"(3.3 %)"#), "{a}");
        assert!(a.contains(r#""start":42"#));
        // In the player's language: the text, not its key.
        let playing = activity_json(None, 1);
        assert!(playing.contains(r#""state":""#) && !playing.contains(r#""state":"""#), "{playing}");
        assert!(!playing.contains("discord.playing"), "{playing}");
    }
}
