//! How far a profile is in the story, as its newest save says at its beginning. (The classic version's `discord.rs` reads it alike.)

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// What the newest save says.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SaveInfo {
    pub(crate) mission: Option<String>,
    pub(crate) completion: Option<f32>,
}

/// The story's completion (percent) in the newest save of a profile's folder; none without one.
pub(super) fn completion_in(user: &Path) -> Option<f32> {
    newest_in(user).and_then(|i| i.completion)
}

/// What the newest save of a profile's folder says; none without one.
pub(crate) fn newest_in(user: &Path) -> Option<SaveInfo> {
    newest_save_in(user).and_then(|p| read_save(&p))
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

fn parse_header(head: &[u8]) -> Option<SaveInfo> {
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
}
