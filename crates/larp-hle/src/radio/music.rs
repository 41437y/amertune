//! The station's music: the songs of the player's own folder ("Ma musique" or "My music", beside the
//! launcher),
//! in a random order, while the title has our station heard.
//!
//! All of it is on one thread of ours: the title's audio update only says how loud the station is
//! to be ([`heard`]), a few loads and one store. Windows decodes the files (Media Foundation) and
//! plays them (WASAPI, on the default output). Its libraries are asked for only once there is a
//! song: a Windows without them just has a silent station. The folder is listed once, at the start.

use std::collections::VecDeque;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows::Win32::Media::Audio::{
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioClient,
    IAudioRenderClient, IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX, eConsole, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::core::{HRESULT, PCWSTR};

use super::mf::{
    IMFByteStream, IMFMediaType, IMFSourceReader, MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_NUM_CHANNELS,
    MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MFAudioFormat_PCM, MFMediaType_Audio,
};

/// The folders looked in, the first made for a player in French, the second for the others.
const FOLDERS: [&str; 2] = ["Ma musique", "My music"];
const KINDS: [&str; 5] = ["mp3", "m4a", "flac", "wav", "aac"];
/// Songs taken at most.
const MOST: usize = 5000;

const RATE: u32 = 48_000;
type Frame = [i16; 2];

/// How loud songs play, of 1: they are made far louder than the title's stations.
const LEVEL: f32 = 0.24;
/// Time from silence to the full level.
const RAMP: f32 = 0.15;
/// Frames decoded ahead.
const AHEAD: usize = RATE as usize;
/// The title's updates this old mean it is not running them (a loading screen).
const STALE_MS: u64 = 400;

/// How loud the title has our station on the left and on the right (two `f32`, 0: not heard), and
/// when it said so.
static GAIN: AtomicU64 = AtomicU64::new(0);
static SAID: AtomicU64 = AtomicU64::new(0);

pub(super) fn now_ms() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

/// From the title's audio update: how loud our station is to be now, on each side.
pub(super) fn heard(gain: [f32; 2]) {
    let [l, r] = gain.map(|g| u64::from(if g.is_finite() { g.clamp(0.0, 1.0) } else { 0.0 }.to_bits()));
    GAIN.store(l | r << 32, Ordering::Relaxed);
    SAID.store(now_ms(), Ordering::Release);
}

fn wanted_gain(paused: impl FnOnce() -> bool) -> [f32; 2] {
    let said = SAID.load(Ordering::Acquire);
    let both = GAIN.load(Ordering::Relaxed);
    let gain = [both as u32, (both >> 32) as u32].map(f32::from_bits);
    if !is_heard(gain) || now_ms().saturating_sub(said) > STALE_MS || paused() { [0.0; 2] } else { gain }
}

fn is_heard(gain: [f32; 2]) -> bool {
    gain.iter().any(|&g| g > 0.0)
}

/// Where the player's folder is: beside the launcher (the exe is in its `bin`), or beside the exe.
pub(crate) fn beside(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    let root = if dir.file_name().is_some_and(|n| n.eq_ignore_ascii_case("bin")) { dir.parent()? } else { dir };
    Some(root.to_owned())
}

fn is_song(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| KINDS.iter().any(|k| e.eq_ignore_ascii_case(k)))
}

/// The songs of a folder and of the folders in it (one level: an album each).
fn songs(folder: &Path) -> Vec<PathBuf> {
    fn list(folder: &Path, inner: bool, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            if found.len() >= MOST {
                return;
            }
            let path = entry.path();
            match entry.file_type() {
                Ok(t) if t.is_dir() && inner => list(&path, false, found),
                Ok(t) if t.is_file() && is_song(&path) => found.push(path),
                _ => {}
            }
        }
    }
    let mut found = Vec::new();
    list(folder, true, &mut found);
    found.sort_unstable();
    found
}

/// Every song once in a random order, then again in another.
struct Order {
    left: Vec<usize>,
    last: Option<usize>,
    random: u64,
}

impl Order {
    fn new(seed: u64) -> Order {
        Order { left: Vec::new(), last: None, random: seed | 1 }
    }

    fn below(&mut self, n: usize) -> usize {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        (self.random % n as u64) as usize
    }

    /// The next of the songs, those of `out` left out.
    fn next(&mut self, count: usize, out: &[usize]) -> Option<usize> {
        for _ in 0..2 {
            while let Some(next) = self.left.pop() {
                if !out.contains(&next) {
                    self.last = Some(next);
                    return Some(next);
                }
            }
            self.left = (0..count).filter(|i| !out.contains(i)).collect();
            for i in (1..self.left.len()).rev() {
                let j = self.below(i + 1);
                self.left.swap(i, j);
            }
            // Not the same song twice in a row.
            if self.left.len() > 1 && self.left.last().copied() == self.last {
                let end = self.left.len() - 1;
                self.left.swap(0, end);
            }
        }
        None
    }
}

/// Media Foundation, from the system's libraries.
struct Decoder {
    create_file: unsafe extern "system" fn(i32, i32, i32, PCWSTR, *mut *mut c_void) -> HRESULT,
    create_type: unsafe extern "system" fn(*mut *mut c_void) -> HRESULT,
    create_reader: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT,
}

/// `MF_SOURCE_READER_FIRST_AUDIO_STREAM` and `MF_SOURCE_READER_ALL_STREAMS`.
const AUDIO: u32 = 0xffff_fffd;
const ALL: u32 = 0xffff_fffe;
/// `MF_SOURCE_READERF_ERROR`, `_ENDOFSTREAM` and `_CURRENTMEDIATYPECHANGED`.
const FAILED: u32 = 1;
const ENDED: u32 = 2;
const CHANGED: u32 = 0x20;

impl Decoder {
    fn load() -> Option<Decoder> {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
        let find = |library: &str, name: &std::ffi::CStr| {
            let wide: Vec<u16> = library.encode_utf16().chain([0]).collect();
            // SAFETY: a system library, kept loaded for the whole run.
            unsafe {
                let module = LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
                if module.is_null() { None } else { GetProcAddress(module, name.as_ptr().cast()) }
            }
        };
        // SAFETY: the documented signatures of these functions.
        unsafe {
            let startup: unsafe extern "system" fn(u32, u32) -> HRESULT = std::mem::transmute(find("mfplat.dll", c"MFStartup")?);
            let decoder = Decoder {
                create_file: std::mem::transmute::<unsafe extern "system" fn() -> isize, _>(find("mfplat.dll", c"MFCreateFile")?),
                create_type: std::mem::transmute::<unsafe extern "system" fn() -> isize, _>(find("mfplat.dll", c"MFCreateMediaType")?),
                create_reader: std::mem::transmute::<unsafe extern "system" fn() -> isize, _>(
                    find("mfreadwrite.dll", c"MFCreateSourceReaderFromByteStream")?,
                ),
            };
            // MF_VERSION, MFSTARTUP_LITE.
            startup(0x0002_0070, 1).is_ok().then_some(decoder)
        }
    }

    fn open(&self, path: &Path) -> windows::core::Result<Song> {
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let null = std::ptr::null_mut();
        // SAFETY: each call gets live objects and places for its results, which are owned here.
        unsafe {
            let mut raw = null;
            // Read only, must exist.
            (self.create_file)(1, 0, 0, PCWSTR(wide.as_ptr()), &mut raw).ok()?;
            let bytes = IMFByteStream::from_raw(raw);
            raw = null;
            (self.create_reader)(bytes.as_raw(), null, &mut raw).ok()?;
            let reader = IMFSourceReader::from_raw(raw);
            raw = null;
            (self.create_type)(&mut raw).ok()?;
            let kind = IMFMediaType::from_raw(raw);
            kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            kind.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
            kind.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
            kind.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE)?;
            kind.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
            reader.SetStreamSelection(ALL, false)?;
            reader.SetStreamSelection(AUDIO, true)?;
            reader.SetCurrentMediaType(AUDIO, &kind)?;
            let song = Song { reader };
            song.check()?;
            Ok(song)
        }
    }
}

struct Song {
    reader: IMFSourceReader,
}

impl Song {
    /// Its frames come as asked for.
    fn check(&self) -> windows::core::Result<()> {
        let kind = self.reader.GetCurrentMediaType(AUDIO)?;
        let (channels, rate, bits) = (
            kind.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)?,
            kind.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?,
            kind.GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE)?,
        );
        if (channels, rate, bits) == (2, RATE, 16) {
            Ok(())
        } else {
            // E_FAIL
            Err(HRESULT(0x8000_4005_u32 as i32).into())
        }
    }

    /// Decodes a little more; false at its end.
    fn read(&mut self, into: &mut VecDeque<Frame>) -> windows::core::Result<bool> {
        let (flags, sample) = self.reader.ReadSample(AUDIO)?;
        if flags & CHANGED != 0 {
            self.check()?;
        }
        if let Some(sample) = sample {
            sample.ConvertToContiguousBuffer()?.read(|bytes| {
                into.extend(bytes.chunks_exact(4).map(|b| [i16::from_le_bytes([b[0], b[1]]), i16::from_le_bytes([b[2], b[3]])]));
            })?;
        }
        Ok(flags & (FAILED | ENDED) == 0)
    }
}

/// The default output, playing.
struct Output {
    client: IAudioClient,
    render: IAudioRenderClient,
    size: u32,
}

impl Output {
    fn open() -> windows::core::Result<Output> {
        let format = WAVEFORMATEX {
            wFormatTag: 1,
            nChannels: 2,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * 4,
            nBlockAlign: 4,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        // SAFETY: COM calls with parameters built here.
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 1_500_000, 0, &format, None)?;
            let size = client.GetBufferSize()?;
            let render = client.GetService()?;
            client.Start()?;
            Ok(Output { client, render, size })
        }
    }

    /// Fills what is free of its buffer from `frames`.
    fn fill(&self, frames: &mut VecDeque<Frame>, volume: &mut Volume) -> windows::core::Result<()> {
        // SAFETY: the buffer is written between `GetBuffer` and `ReleaseBuffer`, for the frames asked.
        unsafe {
            let free = self.size.saturating_sub(self.client.GetCurrentPadding()?) as usize;
            let count = free.min(frames.len());
            if count == 0 {
                return Ok(());
            }
            let out = std::slice::from_raw_parts_mut(self.render.GetBuffer(count as u32)?.cast::<Frame>(), count);
            for (o, f) in out.iter_mut().zip(frames.drain(..count)) {
                *o = volume.apply(f);
            }
            self.render.ReleaseBuffer(count as u32, 0)
        }
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        // SAFETY: a live client.
        let _ = unsafe { self.client.Stop() };
    }
}

/// The level of each side, that moves to the one wanted without a click.
struct Volume {
    now: [f32; 2],
    to: [f32; 2],
}

impl Volume {
    fn apply(&mut self, frame: Frame) -> Frame {
        let step = 1.0 / (RAMP * RATE as f32);
        std::array::from_fn(|i| {
            let now = &mut self.now[i];
            *now += (self.to[i] - *now).clamp(-step, step);
            // (Squared: closer to how loud it is heard.)
            (f32::from(frame[i]) * *now * *now) as i16
        })
    }

    fn silent(&self) -> bool {
        !is_heard(self.now) && !is_heard(self.to)
    }
}

/// `LARP_RADIO_VOLUME`, 0 to 100, else [`LEVEL`].
fn level(value: Option<&str>) -> f32 {
    value.and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| v.is_finite()).map_or(LEVEL, |v| (v / 100.0).clamp(0.0, 1.0))
}

/// The songs of `root`'s music folders; with neither there, makes the one of the player's language.
fn songs_beside(root: &Path, french: bool) -> Vec<PathBuf> {
    if !FOLDERS.iter().any(|f| root.join(f).is_dir()) {
        let _ = std::fs::create_dir(root.join(FOLDERS[usize::from(!french)]));
    }
    let mut found: Vec<_> = FOLDERS.iter().flat_map(|f| songs(&root.join(f))).collect();
    found.truncate(MOST);
    found
}

/// The player's songs (`LARP_RADIO_FOLDER`: of that folder instead).
pub(super) fn found() -> Vec<PathBuf> {
    let songs = match std::env::var_os("LARP_RADIO_FOLDER").filter(|f| !f.is_empty()) {
        Some(folder) => songs(Path::new(&folder)),
        None => std::env::current_exe()
            .ok()
            .and_then(|exe| beside(&exe))
            .map(|root| songs_beside(&root, larp_core::i18n::language() == "fr"))
            .unwrap_or_default(),
    };
    tracing::info!("radio: {} songs in the music folder", songs.len());
    songs
}

/// Plays them whenever the station is heard. `paused`: the title's pause menu is up.
pub(super) fn start(songs: Vec<PathBuf>, paused: fn() -> bool) {
    let _ = std::thread::Builder::new().name("larp-radio-music".into()).spawn(move || play(&songs, paused));
}

fn play(songs: &[PathBuf], paused: fn() -> bool) {
    // SAFETY: COM on this thread of ours.
    if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
        tracing::warn!("radio: no COM, the station stays silent");
        return;
    }
    // Only once the station is chosen.
    while !is_heard(wanted_gain(paused)) {
        std::thread::sleep(Duration::from_millis(100));
    }
    let Some(decoder) = Decoder::load() else {
        tracing::warn!("radio: this Windows has no Media Foundation, the station stays silent");
        return;
    };
    let level = level(std::env::var("LARP_RADIO_VOLUME").ok().as_deref());
    let seed = SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
    let (mut order, mut bad) = (Order::new(seed), Vec::new());
    let (mut song, mut frames) = (None::<(usize, Song)>, VecDeque::new());
    let mut volume = Volume { now: [0.0; 2], to: [0.0; 2] };
    let mut output = None::<Output>;
    let mut retry = Instant::now();
    loop {
        volume.to = wanted_gain(paused);
        if is_heard(volume.to) && output.is_none() && Instant::now() >= retry {
            volume.now = [0.0; 2];
            match Output::open() {
                Ok(o) => {
                    output = Some(o);
                }
                Err(e) => {
                    tracing::warn!(error = %e, "radio: no output to play on, tried again in two seconds");
                    retry = Instant::now() + Duration::from_secs(2);
                }
            }
        }
        if output.is_some() && volume.silent() {
            // The song stays where it is, for when the station is back.
            output = None;
        }
        let Some(out) = &output else {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        // A few steps at a time: the output is served between them.
        for _ in 0..8 {
            if frames.len() >= AHEAD {
                break;
            }
            if song.is_none() {
                let Some(next) = order.next(songs.len(), &bad) else {
                    tracing::warn!("radio: no song of the folder can be played, the station stays silent");
                    return;
                };
                match decoder.open(&songs[next]) {
                    Ok(s) => {
                        super::song::plays(next, &songs[next]);
                        song = Some((next, s));
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "radio: song {} cannot be read, left out", next + 1);
                        bad.push(next);
                        break;
                    }
                }
            }
            let Some((at, s)) = &mut song else { break };
            let before = frames.len();
            match s.read(&mut frames) {
                Ok(true) => {}
                Ok(false) => song = None,
                Err(e) => {
                    tracing::warn!(error = %e, "radio: song {} stops short, left out", *at + 1);
                    bad.push(*at);
                    song = None;
                }
            }
            if frames.len() == before && song.is_none() {
                break;
            }
        }
        volume.to = volume.to.map(|v| v * level.sqrt());
        if let Err(e) = out.fill(&mut frames, &mut volume) {
            // The output went away (headphones unplugged): the next is the new default one.
            tracing::info!(error = %e, "radio: the output changed");
            output = None;
            retry = Instant::now() + Duration::from_millis(500);
            continue;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_song_plays_once_before_any_plays_again() {
        let mut order = Order::new(7);
        let mut last = None;
        for _ in 0..50 {
            let round: Vec<_> = (0..5).map(|_| order.next(5, &[]).unwrap()).collect();
            assert_ne!(Some(round[0]), last, "not the same twice in a row");
            last = round.last().copied();
            let mut sorted = round;
            sorted.sort_unstable();
            assert_eq!(sorted, [0, 1, 2, 3, 4]);
        }
        assert_eq!(Order::new(3).next(1, &[]), Some(0));
        assert_eq!(Order::new(3).next(2, &[0, 1]), None);
        assert_eq!(Order::new(3).next(0, &[]), None);
        let mut one_bad = Order::new(9);
        assert!((0..20).all(|_| one_bad.next(3, &[1]).unwrap() != 1));
    }

    #[test]
    fn the_folder_is_beside_the_launcher() {
        assert_eq!(beside(Path::new("C:/a/bin/larp.exe")), Some(PathBuf::from("C:/a")));
        assert_eq!(beside(Path::new("C:/a/larp.exe")), Some(PathBuf::from("C:/a")));
        assert!(is_song(Path::new("x/A.Song.MP3")) && !is_song(Path::new("cover.jpg")) && !is_song(Path::new("mp3")));
        assert!(songs(Path::new("C:/no/such/folder")).is_empty());
    }

    #[test]
    fn a_folder_is_made_when_there_is_none_and_either_is_read() {
        let root = std::env::temp_dir().join(format!("larp-radio-folders-{}", std::process::id()));
        let (french, english) = (root.join("Ma musique"), root.join("My music"));
        std::fs::create_dir_all(&root).unwrap();
        assert!(songs_beside(&root, false).is_empty());
        assert!(english.is_dir() && !french.exists());
        assert!(songs_beside(&root, true).is_empty());
        assert!(!french.exists(), "one is enough");
        std::fs::create_dir(&french).unwrap();
        std::fs::write(french.join("a.mp3"), b"").unwrap();
        std::fs::write(english.join("b.flac"), b"").unwrap();
        std::fs::write(english.join("read me.txt"), b"").unwrap();
        assert_eq!(songs_beside(&root, true), [french.join("a.mp3"), english.join("b.flac")]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn it_is_silent_unless_heard_now_and_not_paused() {
        heard([0.0; 2]);
        assert_eq!(wanted_gain(|| false), [0.0; 2]);
        heard([0.5, 0.0]);
        assert_eq!(wanted_gain(|| false), [0.5, 0.0], "each side its own");
        assert_eq!(wanted_gain(|| true), [0.0; 2]);
        heard([f32::NAN; 2]);
        assert_eq!(wanted_gain(|| false), [0.0; 2]);
        heard([0.25, 7.0]);
        assert_eq!(wanted_gain(|| false), [0.25, 1.0]);
        SAID.store(1, Ordering::Release);
        std::thread::sleep(Duration::from_millis(STALE_MS + 50));
        assert_eq!(wanted_gain(|| false), [0.0; 2], "the title stopped its updates");
    }

    #[test]
    fn the_level_moves_without_a_jump() {
        let mut v = Volume { now: [0.0; 2], to: [1.0; 2] };
        let mut last = 0;
        for _ in 0..RATE {
            let [l, r] = v.apply([20_000, -20_000]);
            assert!(l - last < 20 && l >= last && r == -l);
            last = l;
        }
        assert_eq!(last, 20_000);
        v.to = [0.5, 1.0];
        (0..RATE).for_each(|_| _ = v.apply([1, 1]));
        assert_eq!(v.apply([20_000, 20_000]), [5000, 20_000]);
        v.to = [0.0; 2];
        (0..RATE).for_each(|_| _ = v.apply([1, 1]));
        assert!(v.silent());
        assert_eq!((level(None), level(Some("70")), level(Some("900")), level(Some("x"))), (LEVEL, 0.7, 1.0, LEVEL));
    }

    /// A mono 44.1 kHz file is read as stereo at 48 kHz, all of it, by Windows' own decoder.
    #[test]
    fn a_file_is_decoded_whole() {
        // SAFETY: COM on the test's thread.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let Some(decoder) = Decoder::load() else { return };
        let dir = std::env::temp_dir().join(format!("larp-radio-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("album")).unwrap();
        let samples: Vec<u8> = (0..44_100).flat_map(|i| (((i as f32 * 0.0627).sin() * 12_000.0) as i16).to_le_bytes()).collect();
        let mut wav = Vec::new();
        wav.extend(b"RIFF");
        wav.extend((36 + samples.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend([1, 0, 1, 0]);
        wav.extend(44_100u32.to_le_bytes());
        wav.extend(88_200u32.to_le_bytes());
        wav.extend([2, 0, 16, 0]);
        wav.extend(b"data");
        wav.extend((samples.len() as u32).to_le_bytes());
        wav.extend(&samples);
        std::fs::write(dir.join("album/\u{e9}t\u{e9} #1 100%.wav"), wav).unwrap();
        std::fs::write(dir.join("broken.mp3"), b"not a song").unwrap();
        std::fs::write(dir.join("cover.jpg"), b"").unwrap();
        let found = songs(&dir);
        assert_eq!(found.len(), 2);
        let mut frames = VecDeque::new();
        let mut song = decoder.open(&found[0]).unwrap();
        while song.read(&mut frames).unwrap() {}
        assert!((47_000..49_500).contains(&frames.len()), "{} frames", frames.len());
        assert!(frames.iter().all(|f| f[0] == f[1]));
        let peak = frames.iter().map(|f| f[0]).max().unwrap();
        assert!((10_000..14_000).contains(&peak), "{peak}");
        let broken = decoder.open(&found[1]).and_then(|mut s| s.read(&mut VecDeque::new()));
        assert!(broken.is_err() || broken.is_ok_and(|more| !more));
        drop(song);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
