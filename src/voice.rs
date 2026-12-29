//! Dictation: what is said to the microphone becomes text, on this PC. The model (Parakeet v3, 25 languages, French and
//! English among them) and its engine (sherpa-onnx) are downloaded once, when the user asks. The engine runs for a few
//! seconds after each dictation and ends: it holds no memory the rest of the time.

use crate::command::quiet_command;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

/// What the model hears, in samples a second.
const RATE: usize = 16_000;
/// A dictation ends by itself, and is written, after this many seconds: the engine takes 2 GB for two minutes, 4 for five.
const LONGEST: usize = 120;

/// An archive: its name, where it is, its bytes and their SHA-256.
struct Archive {
    name: &'static str,
    url: &'static str,
    size: u64,
    sha256: &'static str,
}

const ENGINE: Archive = Archive {
    name: "engine",
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts.tar.bz2",
    size: 27600878,
    sha256: "1499cb2ef70798fec2cd9061ef7d632b4cd437bb6505d253d19f8fa4156bba24",
};
const MODEL: Archive = Archive {
    name: "model",
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2",
    size: 488140948,
    sha256: "45894326b0394a80b928be7f80dad937e94275acd0ebbd8de356c95f4d539f9d",
};

/// The dictation of a message box.
pub enum Voice {
    /// The download was not agreed to yet.
    Ask,
    Getting(Getting),
    /// Downloaded: the next click listens.
    Ready,
    Talking(Talking),
    Failed(String),
}

impl Voice {
    /// A click on the microphone: listens, or asks for the download first.
    pub fn start() -> Self {
        let dir = folder();
        if installed(&dir) { Self::Talking(Talking::start(dir)) } else { Self::Ask }
    }

    /// Goes on by itself: the words once they are written.
    pub fn step(&mut self) -> Option<String> {
        let next = match self {
            Self::Getting(g) => match g.done.try_recv() {
                Err(TryRecvError::Empty) => return None,
                Ok(Ok(())) => Self::Ready,
                Ok(Err(why)) => Self::Failed(why),
                Err(TryRecvError::Disconnected) => Self::Failed("The download stopped".into()),
            },
            Self::Talking(t) => match t.text.try_recv() {
                Err(TryRecvError::Empty) => return None,
                Ok(Ok(text)) => return Some(text),
                Ok(Err(why)) => Self::Failed(why),
                Err(TryRecvError::Disconnected) => Self::Failed("The dictation stopped".into()),
            },
            _ => return None,
        };
        *self = next;
        None
    }

    pub fn talking(&self) -> bool {
        matches!(self, Self::Talking(_))
    }

    /// Something of it changes by itself.
    pub fn moves(&self) -> bool {
        matches!(self, Self::Talking(_) | Self::Getting(_))
    }
}

/// Where the engine and the model are: `%LOCALAPPDATA%\Pier\voice`, as they are the same for every account's roaming folder.
pub fn folder() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Pier").join("voice")
}

fn installed(dir: &Path) -> bool {
    dir.join("engine/sherpa-onnx-offline.exe").is_file() && dir.join("model/tokens.txt").is_file()
}

/// What is downloaded, in bytes.
pub const SIZE: u64 = ENGINE.size + MODEL.size;

/// The download, given up when dropped. What it has so far is kept for the next try.
pub struct Getting {
    dir: PathBuf,
    stop: Arc<AtomicBool>,
    done: Receiver<Result<(), String>>,
}

impl Getting {
    pub fn start() -> Self {
        Self::of(folder(), [ENGINE, MODEL])
    }

    fn of(dir: PathBuf, archives: [Archive; 2]) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, done) = channel();
        let (to, end) = (dir.clone(), stop.clone());
        std::thread::spawn(move || {
            let result = get(&to, &archives, &end);
            if let Err(why) = &result
                && !end.load(Relaxed)
            {
                crate::diag::error(crate::diag::Source::Pier, format!("Dictation's download: {why}"));
            }
            let _ = tx.send(result);
        });
        Self { dir, stop, done }
    }

    /// The share downloaded, from 0 to 1; 1 while it is checked and unpacked.
    pub fn share(&self) -> f32 {
        let here = |a: &Archive| match self.dir.join(a.name).is_dir() {
            true => a.size,
            false => self.dir.join(format!("{}.part", a.name)).metadata().map_or(0, |m| m.len()),
        };
        (here(&ENGINE) + here(&MODEL)) as f32 / SIZE as f32
    }
}

impl Drop for Getting {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

fn system(program: &str) -> std::process::Command {
    let whole = std::env::var_os("SystemRoot").map(|r| PathBuf::from(r).join("System32").join(program)).filter(|p| p.is_file());
    quiet_command(whole.unwrap_or_else(|| program.into()))
}

/// Downloads, checks and unpacks the archives into `dir`, each in the folder of its name once whole.
fn get(dir: &Path, archives: &[Archive], stop: &AtomicBool) -> Result<(), String> {
    let disk = |e: std::io::Error| format!("cannot write in {}: {e}", dir.display());
    std::fs::create_dir_all(dir).map_err(disk)?;
    let lock = File::create(dir.join("lock")).map_err(disk)?;
    lock.try_lock().map_err(|_| "It is already on its way, in another conversation or window".to_owned())?;
    let run = |mut cmd: std::process::Command, args: &[&str]| -> Result<String, String> {
        cmd.args(args).current_dir(dir);
        let out = crate::pi::process::until(cmd, "", stop).map_err(|e| e.to_string())?;
        if stop.load(Relaxed) {
            return Err("Stopped".into());
        }
        if out.status.success() { Ok(String::from_utf8_lossy(&out.stdout).into_owned()) } else { Err(crate::command::said(&out)) }
    };
    for a in archives.iter().filter(|a| !dir.join(a.name).is_dir()) {
        let part = format!("{}.part", a.name);
        let length = || dir.join(&part).metadata().map_or(0, |m| m.len());
        if length() > a.size {
            std::fs::remove_file(dir.join(&part)).map_err(disk)?;
        }
        // From where the last try stopped. All of it here already, the server would refuse to send nothing.
        if length() < a.size {
            run(system("curl.exe"), &["-gsSfL", "--proto", "=https,file", "-C", "-", "--retry", "3", "-A", "Pier", "-o", &part, a.url])
                .map_err(|e| format!("The download failed: {e}"))?;
        }
        let hash = run(system("certutil.exe"), &["-hashfile", &part, "SHA256"])?;
        if !hash.lines().any(|l| l.trim().eq_ignore_ascii_case(a.sha256)) {
            let _ = std::fs::remove_file(dir.join(&part));
            return Err("What was downloaded is not the expected file: it was deleted. Try again.".into());
        }
        let new = format!("{}.new", a.name);
        let _ = std::fs::remove_dir_all(dir.join(&new));
        std::fs::create_dir_all(dir.join(&new)).map_err(disk)?;
        run(system("tar.exe"), &["-xf", &part, "-C", &new, "--strip-components=1"]).map_err(|e| format!("cannot unpack it: {e}"))?;
        // The engine's programs are in a folder of their own.
        let bin = dir.join(&new).join("bin");
        let whole = if bin.is_dir() { bin } else { dir.join(&new) };
        std::fs::rename(whole, dir.join(a.name)).map_err(disk)?;
        let _ = std::fs::remove_dir_all(dir.join(&new));
        let _ = std::fs::remove_file(dir.join(&part));
    }
    Ok(())
}

/// The microphone listening, then the engine writing. Dropped, it is given up and nothing is kept.
pub struct Talking {
    pub since: Instant,
    /// Set to stop listening and write.
    end: Arc<AtomicBool>,
    gone: Arc<AtomicBool>,
    /// How loud it is now, from 0 to 1000.
    level: Arc<AtomicU32>,
    text: Receiver<Result<String, String>>,
}

impl Talking {
    fn start(dir: PathBuf) -> Self {
        Self::by(move |end, gone, level| {
            let sound = record(end, gone, level)?;
            end.store(true, Relaxed); // it may have ended by itself
            if gone.load(Relaxed) { Ok(String::new()) } else { write(&dir, &sound, gone) }
        })
    }

    /// As `start`, what is heard and written being up to `work` (the previews give their own).
    pub fn by(work: impl FnOnce(&AtomicBool, &AtomicBool, &AtomicU32) -> Result<String, String> + Send + 'static) -> Self {
        let (end, gone, level) = <(Arc<AtomicBool>, Arc<AtomicBool>, Arc<AtomicU32>)>::default();
        let (tx, text) = channel();
        let (e, g, l) = (end.clone(), gone.clone(), level.clone());
        std::thread::spawn(move || {
            let _ = tx.send(work(&e, &g, &l));
        });
        Self { since: Instant::now(), end, gone, level, text }
    }

    pub fn finish(&self) {
        self.end.store(true, Relaxed);
    }

    pub fn listening(&self) -> bool {
        !self.end.load(Relaxed)
    }

    pub fn level(&self) -> f32 {
        self.level.load(Relaxed) as f32 / 1000.0
    }
}

impl Drop for Talking {
    fn drop(&mut self) {
        self.gone.store(true, Relaxed);
        self.end.store(true, Relaxed);
    }
}

/// What the microphone hears until `end`, as the model takes it: one channel, 16 bits.
#[cfg(windows)]
fn record(end: &AtomicBool, gone: &AtomicBool, level: &AtomicU32) -> Result<Vec<i16>, String> {
    use windows_sys::Win32::Media::Audio::*;
    const PART: usize = RATE / 10;
    let header = size_of::<WAVEHDR>() as u32;
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: 1,
        nSamplesPerSec: RATE as u32,
        nAvgBytesPerSec: RATE as u32 * 2,
        nBlockAlign: 2,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    let mut sound: Vec<i16> = Vec::new();
    let mut parts = vec![[0i16; PART]; 8];
    // SAFETY: Windows writes in `parts` through `headers` from `waveInAddBuffer` to `waveInReset`: neither moves nor goes
    // before `waveInClose`, and a part is read only once Windows says it is done with it.
    unsafe {
        let mut mic = std::ptr::null_mut();
        // The microphone chosen in Windows, which turns its sound into this format.
        match waveInOpen(&mut mic, WAVE_MAPPER, &format, 0, 0, CALLBACK_NULL) {
            0 => {}
            2 | 6 => return Err("No microphone found".into()),
            4 => return Err("Another program is using the microphone".into()),
            n => return Err(format!("Windows does not give the microphone (error {n}). See Privacy, Microphone in Windows' settings.")),
        }
        let mut headers: Vec<WAVEHDR> = parts
            .iter_mut()
            .map(|p| WAVEHDR { lpData: p.as_mut_ptr().cast(), dwBufferLength: (PART * 2) as u32, ..Default::default() })
            .collect();
        for h in &mut headers {
            waveInPrepareHeader(mic, h, header);
            waveInAddBuffer(mic, h, header);
        }
        waveInStart(mic);
        let mut next = 0;
        loop {
            let last = end.load(Relaxed) || gone.load(Relaxed) || sound.len() >= RATE * LONGEST;
            if last {
                waveInReset(mic); // gives back every part, the one being filled as it is
            }
            for _ in 0..headers.len() {
                let h = &raw mut headers[next];
                if (&raw const (*h).dwFlags).read_unaligned() & WHDR_DONE == 0 {
                    break;
                }
                let heard = (&raw const (*h).dwBytesRecorded).read_unaligned() as usize / 2;
                let part = std::slice::from_raw_parts((&raw const (*h).lpData).read_unaligned().cast::<i16>(), heard.min(PART));
                let peak = part.iter().map(|s| u32::from(s.unsigned_abs())).max().unwrap_or(0);
                level.store(peak * 1000 / 32768, Relaxed);
                sound.extend_from_slice(part);
                if !last {
                    waveInAddBuffer(mic, h, header);
                }
                next = (next + 1) % headers.len();
            }
            if last {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        for h in &mut headers {
            waveInUnprepareHeader(mic, h, header);
        }
        waveInClose(mic);
    }
    Ok(sound)
}

#[cfg(not(windows))]
fn record(_: &AtomicBool, _: &AtomicBool, _: &AtomicU32) -> Result<Vec<i16>, String> {
    Err("Dictation needs Windows".into())
}

/// A WAV file of `sound`.
fn wav(sound: &[i16]) -> Vec<u8> {
    let (size, rate) = (sound.len() as u32 * 2, RATE as u32);
    let mut out = Vec::with_capacity(44 + sound.len() * 2);
    out.extend(b"RIFF");
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend([1u16, 1].iter().flat_map(|n| n.to_le_bytes())); // PCM, one channel
    out.extend([rate, rate * 2].iter().flat_map(|n| n.to_le_bytes()));
    out.extend([2u16, 16].iter().flat_map(|n| n.to_le_bytes()));
    out.extend(b"data");
    out.extend(size.to_le_bytes());
    out.extend(sound.iter().flat_map(|s| s.to_le_bytes()));
    out
}

/// The words of `sound`, by the engine in `dir`. The sound is in a file for the time it takes, then deleted.
fn write(dir: &Path, sound: &[i16], gone: &AtomicBool) -> Result<String, String> {
    if sound.iter().all(|s| s.unsigned_abs() < 50) {
        return Err("The microphone gave only silence. Check it in Windows' settings: Sound, then Privacy, Microphone.".into());
    }
    if sound.len() < RATE / 3 {
        return Err("Too short: click, speak, then click again".into());
    }
    // What a Pier that was cut short left: a voice is not kept.
    for left in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let old = left.metadata().and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok()).is_some_and(|a| a.as_secs() > 600);
        if old && left.file_name().to_string_lossy().starts_with("said-") {
            let _ = std::fs::remove_file(left.path());
        }
    }
    static NTH: AtomicU32 = AtomicU32::new(0);
    // By their short names, from their folder: the engine does not read an accent in a path (a user's name).
    let file = format!("said-{}-{}.wav", std::process::id(), NTH.fetch_add(1, Relaxed));
    std::fs::write(dir.join(&file), wav(sound)).map_err(|e| format!("cannot write in {}: {e}", dir.display()))?;
    let mut cmd = quiet_command(dir.join("engine/sherpa-onnx-offline.exe"));
    cmd.current_dir(dir).args([
        "--encoder=model/encoder.int8.onnx",
        "--decoder=model/decoder.int8.onnx",
        "--joiner=model/joiner.int8.onnx",
        "--tokens=model/tokens.txt",
        "--model-type=nemo_transducer",
        "--num-threads=4", // more is slower
        &file,
    ]);
    let out = crate::pi::process::until(cmd, "", gone);
    let _ = std::fs::remove_file(dir.join(&file));
    let out = out.map_err(|e| format!("cannot start the dictation's engine: {e}"))?;
    if gone.load(Relaxed) {
        return Ok(String::new());
    }
    match words(&String::from_utf8_lossy(&out.stdout)) {
        Some(text) if text.is_empty() => Err("No words heard".into()),
        Some(text) => Ok(text),
        None if out.status.code() == Some(0xC000_0135_u32 as i32) => {
            Err("The dictation's engine needs Microsoft's Visual C++ Redistributable (x64), which is not on this PC".into())
        }
        None => {
            crate::diag::error(crate::diag::Source::Pier, format!("Dictation: {}", crate::command::said(&out)));
            Err("The dictation's engine failed: Diagnostics, in Settings, says why".into())
        }
    }
}

/// The text in what the engine printed.
fn words(printed: &str) -> Option<String> {
    let line = printed.lines().find(|l| l.starts_with('{'))?;
    Some(serde_json::from_str::<serde_json::Value>(line).ok()?["text"].as_str()?.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_is_a_wav_and_the_answer_is_read() {
        let file = wav(&[1, -2]);
        assert_eq!(
            (file.len(), &file[..4], &file[40..44], &file[44..]),
            (48, &b"RIFF"[..], &4u32.to_le_bytes()[..], &[1, 0, 254, 255][..])
        );
        assert_eq!(u32::from_le_bytes(file[24..28].try_into().unwrap()), 16_000);
        assert_eq!(words("Started\n{\"lang\": \"\", \"text\": \" Ça marche. \"}\n").as_deref(), Some("Ça marche."));
        assert_eq!(words("error"), None);
        let nowhere = Path::new("nowhere");
        assert!(write(nowhere, &[0; 20_000], &AtomicBool::new(false)).unwrap_err().contains("silence"));
        assert!(write(nowhere, &[900; 100], &AtomicBool::new(false)).unwrap_err().contains("short"));
    }

    #[test]
    fn the_words_come_once_and_a_dictation_given_up_is_told_to_stop() {
        let mut voice = Voice::Talking(Talking::by(|end, _, _| {
            while !end.load(Relaxed) {
                std::thread::sleep(Duration::from_millis(1));
            }
            Ok("Bonjour".into())
        }));
        assert!(voice.step().is_none() && voice.talking());
        let Voice::Talking(t) = &voice else { unreachable!() };
        t.finish();
        let start = Instant::now();
        let mut said = None;
        while said.is_none() && start.elapsed().as_secs() < 10 {
            said = voice.step();
        }
        assert_eq!(said.as_deref(), Some("Bonjour"));

        let (tx, rx) = channel();
        drop(Talking::by(move |_, gone, _| {
            while !gone.load(Relaxed) {
                std::thread::sleep(Duration::from_millis(1));
            }
            tx.send(()).unwrap();
            Ok(String::new())
        }));
        assert!(rx.recv_timeout(Duration::from_secs(10)).is_ok());
    }

    /// The whole of it, but the microphone: `PIER_VOICE` is a folder with the two archives, `engine.tar.bz2` and `model.tar.bz2`.
    #[test]
    #[ignore = "unpacks 700 MB: PIER_VOICE=<folder> cargo test --lib voice_is_installed -- --ignored --nocapture"]
    fn voice_is_installed_and_writes_french() {
        let from = std::env::var("PIER_VOICE").unwrap().replace('\\', "/");
        let dir = std::env::temp_dir().join(format!("pier-voice-é-{}", std::process::id()));
        let of = |a: Archive| Archive { url: Box::leak(format!("file:///{from}/{}.tar.bz2", a.name).into_boxed_str()), ..a };
        let mut voice = Voice::Getting(Getting::of(dir.clone(), [of(ENGINE), of(MODEL)]));
        while voice.moves() {
            voice.step();
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(matches!(voice, Voice::Ready) && installed(&dir), "{}", if let Voice::Failed(e) = voice { e } else { String::new() });
        // Its French sample, at the rate the microphone gives.
        let file = std::fs::read(dir.join("model/test_wavs/fr.wav")).unwrap();
        let rate = u32::from_le_bytes(file[24..28].try_into().unwrap()) as usize;
        let at: Vec<i16> = file[44..].as_chunks().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
        let sound: Vec<i16> = (0..at.len() * RATE / rate).map(|i| at[i * rate / RATE]).collect();
        let start = Instant::now();
        let text = write(&dir, &sound, &AtomicBool::new(false)).unwrap();
        println!("{text} ({:?})", start.elapsed());
        assert!(text.contains("votre pays"));
        assert!(
            !std::fs::read_dir(&dir).unwrap().flatten().any(|f| f.file_name().to_string_lossy().starts_with("said-")),
            "the sound is not kept"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
