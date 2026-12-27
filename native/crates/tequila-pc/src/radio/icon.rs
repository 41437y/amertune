//! The station's icon: drawn here (two joined notes on an evening sky), in a picture pack of its own.
//!
//! The title reads its interface's pictures from packs (`.ttpf`), as many as it is given: its
//! loader puts each beside the ones before. Right after its own it is given ours, one picture
//! under a key none of its own has ([`KEY`]). Its pictures and files stay as they are.
//!
//! The pack is laid out as the title's smallest, `platform.ttpf`, one picture too. It is written in
//! the cache folder, and [`crate::system`] has the title find it beside its own.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Our picture's key ("amertune"): not one of the title's 10013.
pub(super) const KEY: u64 = u64::from_be_bytes(*b"amertune");
/// A picture of the title, shown as it is should ours not be there: a station's not in the wheel.
pub(super) const STOCK: u64 = 0x4565_e746_0cd7_1e92;
/// The title's pack of the interface's pictures, and the name ours has beside it.
const BESIDE: &str = "ttdb_ui.ttpf";
const NAME: &str = "amertune_radio.ttpf";

const SIZE: usize = 0x1_0000;
const SIDE: usize = 256;
const BLOCKS: usize = SIDE / 4;

/// Our pack on the disk.
static PACK: OnceLock<Vec<u16>> = OnceLock::new();

/// Draws the icon and writes its pack in `folder`.
pub(super) fn prepare(folder: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    std::fs::create_dir_all(folder)?;
    let at: PathBuf = std::path::absolute(folder.join(NAME))?;
    let bytes = pack(&tile())?;
    if std::fs::read(&at).ok().as_deref() != Some(&bytes[..]) {
        std::fs::write(&at, bytes)?;
    }
    let _ = PACK.set(at.as_os_str().encode_wide().collect());
    Ok(())
}

/// The path to give the title's loader after `loaded`, when that is the interface's pack.
pub(super) fn next_after(loaded: &str) -> Option<String> {
    let at = loaded.len().checked_sub(BESIDE.len())?;
    let (folder, name) = (loaded.get(..at)?, loaded.get(at..)?);
    (PACK.get().is_some() && name.eq_ignore_ascii_case(BESIDE)).then(|| format!("{folder}{NAME}"))
}

/// Where the file a title's path names is, when it is our pack.
pub(crate) fn file_of(path: &str) -> Option<&'static [u16]> {
    let pack = PACK.get()?;
    let at = path.len().checked_sub(NAME.len())?;
    path.get(at..).is_some_and(|name| name.eq_ignore_ascii_case(NAME)).then_some(&**pack)
}

/// Bytes as zlib has them that are not made smaller: there is nothing here that packs, and the picture is small.
fn stored(bytes: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let blocks = bytes.chunks(0xffff);
    let last = blocks.len() - 1;
    for (n, block) in blocks.enumerate() {
        let length = block.len() as u16;
        out.push(u8::from(n == last));
        out.extend(length.to_le_bytes());
        out.extend((!length).to_le_bytes());
        out.extend(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in bytes {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    out.extend((b << 16 | a).to_be_bytes());
    out
}

/// A pack of the one picture.
fn pack(tile: &[u8]) -> std::io::Result<Vec<u8>> {
    /// Places in the file count by this.
    const UNIT: usize = 256;
    /// The list of the pack's pictures, as the title reads it, and where it is in the file.
    const LIST: usize = 0x1000;
    const LIST_AT: usize = UNIT;
    const PICTURE_AT: usize = LIST_AT + LIST;
    /// A part that is compressed (zlib).
    const ZLIB: u32 = 0x2000_0000;
    /// 256 x 256, BC7, as the title describes its stations' icons.
    const KIND: u64 = 0x0120_0310_103f_c0ff;

    let packed = stored(tile);
    let padding = packed.len().next_multiple_of(UNIT) - packed.len();
    let end = PICTURE_AT + packed.len() + padding;
    let whole = LIST + tile.len();
    // A part's place in the file, and where it starts once read, in 4 KiB.
    let part = |at: usize, kind: u32, start: usize| {
        let pages = (start / 0x1000) as u32;
        [(at / UNIT) as u32 | kind | (pages & 3) << 30, pages >> 2]
    };
    let mut parts = [part(LIST_AT, 0, 0), part(PICTURE_AT, ZLIB, LIST), part(end, ZLIB, whole)];
    parts[1][1] |= (padding as u32) << 20;
    parts[2][1] |= (padding as u32) << 20;

    let mut out = Vec::with_capacity(end);
    out.extend(b"RDS5");
    out.extend(3u32.to_le_bytes());
    out.extend((whole as u64 | 0x1600_0000 << 32).to_le_bytes());
    parts.iter().flatten().for_each(|w| out.extend(w.to_le_bytes()));
    out.resize(LIST_AT, 0);
    out.extend(b"ETPF");
    out.extend(0x27au32.to_le_bytes());
    out.extend(1u32.to_le_bytes());
    out.extend(0x10u32.to_le_bytes());
    out.extend(KIND.to_le_bytes());
    out.extend(1u64.to_le_bytes());
    out.extend(KEY.to_le_bytes());
    out.resize(PICTURE_AT, 0);
    out.extend(packed);
    out.resize(end, 0);
    Ok(out)
}

type Colour = [f32; 3];

fn mix(a: Colour, b: Colour, t: f32) -> Colour {
    let t = t.clamp(0.0, 1.0);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// Whether the notes cover a point.
fn note(x: f32, y: f32) -> bool {
    let head = |cx: f32, cy: f32| {
        let (dx, dy) = (x - cx, y - cy);
        // Leaning up to the right.
        let (u, v) = (dx * 0.94 - dy * 0.34, dx * 0.34 + dy * 0.94);
        (u / 27.0).powi(2) + (v / 19.0).powi(2) <= 1.0
    };
    // The beam's upper edge, over the stems.
    let top = 82.0 - (x - 98.0) * 0.2;
    let stem = |right: f32, foot: f32| x > right - 11.0 && x <= right && y >= top && y <= foot;
    let beam = x > 98.0 && x <= 193.0 && y >= top && y <= top + 27.0;
    head(84.0, 182.0) || head(168.0, 165.0) || stem(109.0, 180.0) || stem(193.0, 163.0) || beam
}

fn colour(x: f32, y: f32) -> Colour {
    if note(x, y) {
        return [255.0, 250.0, 242.0];
    }
    let (dusk, pink, sun) = ([58.0, 24.0, 110.0], [226.0, 58.0, 128.0], [255.0, 156.0, 74.0]);
    let t = (y + 0.25 * x) / (SIDE as f32 * 1.25);
    let sky = if t < 0.55 { mix(dusk, pink, t / 0.55) } else { mix(pink, sun, (t - 0.55) / 0.45) };
    // The notes' shadow.
    if note(x - 5.0, y - 6.0) { mix(sky, [30.0, 10.0, 60.0], 0.45) } else { sky }
}

/// A point of the picture, each the mean of nine.
fn pixel(x: usize, y: usize) -> [u8; 3] {
    let mut sum = [0.0; 3];
    for k in 0..9 {
        let c = colour(x as f32 + ((k % 3) as f32 + 0.5) / 3.0, y as f32 + ((k / 3) as f32 + 0.5) / 3.0);
        for i in 0..3 {
            sum[i] += c[i] / 9.0;
        }
    }
    sum.map(|v| v.round().clamp(0.0, 255.0) as u8)
}

fn distance(a: [u8; 3], b: [u8; 3]) -> u32 {
    (0..3).map(|i| u32::from(a[i].abs_diff(b[i])).pow(2)).sum()
}

/// The weights of BC7's 4-bit indices.
const WEIGHTS: [u32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];

fn between(a: [u8; 3], b: [u8; 3], w: u32) -> [u8; 3] {
    std::array::from_fn(|i| ((u32::from(a[i]) * (64 - w) + u32::from(b[i]) * w + 32) >> 6) as u8)
}

/// Sixteen opaque points as a BC7 block of mode 6: two ends, a 4-bit place between them for each.
fn block(points: &[[u8; 3]; 16]) -> [u8; 16] {
    let (mut a, mut b, mut far) = (points[0], points[0], 0);
    for (i, &p) in points.iter().enumerate() {
        for &q in &points[i + 1..] {
            if distance(p, q) > far {
                (a, b, far) = (p, q, distance(p, q));
            }
        }
    }
    // The ends have 7 bits and one shared with the alpha: 1, for an alpha of 255.
    let end = |c: [u8; 3]| c.map(|v| v | 1);
    let mut ends = [end(a), end(b)];
    let nearest = |p: [u8; 3]| (0..16).min_by_key(|&i| distance(p, between(ends[0], ends[1], WEIGHTS[i]))).unwrap_or(0) as u128;
    let mut places = points.map(nearest);
    // The first point's place has one bit less.
    if places[0] >= 8 {
        ends.swap(0, 1);
        places = places.map(|i| 15 - i);
    }
    let (mut bits, mut at) = (1u128 << 6, 7);
    let mut put = |v: u128, n: u32| {
        bits |= v << at;
        at += n;
    };
    for i in 0..3 {
        put(u128::from(ends[0][i] >> 1), 7);
        put(u128::from(ends[1][i] >> 1), 7);
    }
    put(0x3fff, 14); // both alphas
    put(3, 2);
    put(places[0], 3);
    for &p in &places[1..] {
        put(p, 4);
    }
    bits.to_le_bytes()
}

/// Where the block at (x, y) is in the console's 4 KiB tiles, of 16 x 16 blocks of 16 bytes.
fn place(x: usize, y: usize) -> usize {
    let bit = |v: usize, from: usize, to: usize| (v >> from & 1) << to;
    let within = bit(y, 0, 0) | bit(y, 1, 1) | bit(x, 0, 2) | bit(x, 1, 3) | bit(y, 2, 4) | bit(x, 2, 5) | bit(y, 3, 6) | bit(x, 3, 7);
    ((y / 16) * (BLOCKS / 16) + x / 16) * 4096 + within * 16
}

fn tile() -> Vec<u8> {
    let mut out = vec![0; SIZE];
    for y in 0..BLOCKS {
        for x in 0..BLOCKS {
            let points = std::array::from_fn(|i| pixel(x * 4 + i % 4, y * 4 + i / 4));
            out[place(x, y)..][..16].copy_from_slice(&block(&points));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(block: &[u8]) -> [[u8; 3]; 16] {
        let n = u128::from_le_bytes(block.try_into().unwrap());
        assert_eq!(n & 0x7f, 0x40, "mode 6");
        let mut at = 7;
        let mut get = |bits: u32| {
            let v = (n >> at & ((1 << bits) - 1)) as u32;
            at += bits;
            v
        };
        let c: Vec<[u32; 2]> = (0..4).map(|_| [get(7), get(7)]).collect();
        let p = [get(1), get(1)];
        let end = |k: usize| std::array::from_fn(|i| (c[i][k] << 1 | p[k]) as u8);
        assert_eq!([c[3][0] << 1 | p[0], c[3][1] << 1 | p[1]], [255, 255], "opaque");
        let (a, b) = (end(0), end(1));
        std::array::from_fn(|i| between(a, b, WEIGHTS[get(if i == 0 { 3 } else { 4 }) as usize]))
    }

    #[test]
    fn the_blocks_have_a_place_each() {
        let mut places: Vec<_> = (0..BLOCKS * BLOCKS).map(|i| place(i % BLOCKS, i / BLOCKS)).collect();
        places.sort_unstable();
        assert!(places.iter().enumerate().all(|(i, &p)| p == i * 16));
    }

    #[test]
    fn the_picture_reads_back() {
        let tile = tile();
        assert_eq!(tile.len(), SIZE);
        let mut worst = 0;
        for y in 0..BLOCKS {
            for x in 0..BLOCKS {
                let got = read(&tile[place(x, y)..][..16]);
                for (i, &g) in got.iter().enumerate() {
                    worst = worst.max(distance(g, pixel(x * 4 + i % 4, y * 4 + i / 4)));
                }
            }
        }
        // (Edges of three colours are the hard ones.)
        assert!(worst < 3 * 60 * 60, "{worst}");
        if let Some(to) = std::env::var_os("RADIO_ICON_OUT") {
            std::fs::write(to, tile).unwrap();
        }
    }

    #[test]
    fn the_pack_reads_back() {
        let tile = tile();
        let pack = pack(&tile).unwrap();
        let word = |at: usize| u32::from_le_bytes(pack[at..at + 4].try_into().unwrap());
        assert_eq!((&pack[..4], word(4), word(8)), (&b"RDS5"[..], 3, 0x1_1000));
        assert_eq!(pack.len() % 256, 0);
        let part = |i: usize| {
            let (a, b) = (word(16 + 8 * i), word(20 + 8 * i));
            ((a & 0x3ff_ffff) as usize * 256, a >> 24 & 0x3c, (b & 0xf_ffff) as usize * 0x4000 + (a >> 30) as usize * 0x1000, (b >> 20) as usize)
        };
        assert_eq!(part(0), (256, 0, 0, 0));
        let (at, kind, start, padding) = part(1);
        assert_eq!((at, kind, start), (0x1100, 0x20, 0x1000));
        let (end, _, whole, _) = part(2);
        assert_eq!((end, whole), (pack.len(), 0x1_1000));
        let mut out = vec![0; SIZE];
        let n = larp_deflate::Decompressor::new().unwrap().zlib(&pack[at..end - padding], &mut out).unwrap();
        assert!(n == SIZE && out == tile);
        assert_eq!((&pack[256..260], word(264)), (&b"ETPF"[..], 1));
        assert_eq!(pack[288..296], KEY.to_le_bytes());
        if let Some(to) = std::env::var_os("RADIO_PACK_OUT") {
            std::fs::write(to, pack).unwrap();
        }
    }

    #[test]
    fn the_title_finds_ours_beside_its_own() {
        let folder = std::env::temp_dir().join(format!("larp-radio-pack-{}", std::process::id()));
        prepare(&folder).unwrap();
        let next = next_after("platform:/data/ttdb/ui/TTDB_ui.ttpf").unwrap();
        assert_eq!(next, "platform:/data/ttdb/ui/amertune_radio.ttpf");
        assert_eq!(next_after("platform:/data/ttdb/ui/platform.ttpf"), None);
        assert_eq!(next_after("x"), None);
        let file = file_of("G:\\data\\ttdb\\ui\\AMERTUNE_radio.ttpf").unwrap();
        assert!(std::fs::metadata(String::from_utf16_lossy(file)).is_ok());
        assert!(file_of("G:\\data\\ttdb\\ui\\ttdb_ui.ttpf").is_none() && file_of("a").is_none());
        let _ = std::fs::remove_dir_all(&folder);
    }
}
