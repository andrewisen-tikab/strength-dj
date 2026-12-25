//! Opens the real app without sound, on songs made up here, and drives it through GPUI Kit's driver.
#![allow(dead_code)]
use serde_json::Value;
use std::{
    f64::consts::TAU,
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    time::{Duration, Instant},
};

const RATE: usize = 44_100;
pub const APP: &str = env!("CARGO_BIN_EXE_strength-dj");

/// How a stretch of an invented song sounds: how many bars, and how loud the kick, the chord and the
/// hiss are.
type Stretch = (usize, f64, f64, f64);

/// Two drops, at bars 40 and 80, each after eight bars without bass.
const SONG: [Stretch; 8] = [
    (16, 0.45, 0.06, 0.02),
    (16, 0., 0.16, 0.03),
    (8, 0., 0.24, 0.12),
    (16, 0.6, 0.2, 0.09),
    (16, 0., 0.16, 0.03),
    (8, 0., 0.24, 0.12),
    (16, 0.6, 0.2, 0.09),
    (16, 0.45, 0.06, 0.02),
];

/// Writes a song as a WAV file.
pub fn write_song(path: &Path, bpm: f64) {
    let beat = 60. / bpm;
    let bars = SONG.iter().map(|s| s.0).sum::<usize>();
    let mut seed = 1u32;
    let mut sound = Vec::new();
    let ends: Vec<(usize, Stretch)> = SONG
        .iter()
        .scan(0, |end, s| {
            *end += s.0;
            Some((*end, *s))
        })
        .collect();
    for i in 0..(bars as f64 * 4. * beat * RATE as f64) as usize {
        let t = i as f64 / RATE as f64;
        let bar = (t / beat / 4.) as usize;
        let (_, (_, kick, chord, hiss)) = ends.iter().find(|(end, _)| bar < *end).unwrap();
        let since = t % beat;
        // The pitch of a kick falls quickly.
        let thump = (TAU * (50. * since + 3. * (1. - (-since * 40.).exp()))).sin();
        let root = [220., 174.6, 261.6, 196.][bar % 4];
        let notes: f64 = [1., 1.25, 1.5].iter().map(|n| (TAU * root * n * t).sin()).sum();
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let noise = f64::from(seed) / f64::from(u32::MAX) * 2. - 1.;
        let hat = (-(t % (beat / 2.)) * 30.).exp();
        let level = kick * thump * (-since * 9.).exp() + chord * notes / 2. + hiss * noise * hat;
        sound.extend(((level * 30_000.).clamp(-32_000., 32_000.) as i16).to_le_bytes());
    }
    let mut file = Vec::with_capacity(sound.len() + 44);
    file.extend(b"RIFF");
    file.extend((sound.len() as u32 + 36).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16u32.to_le_bytes());
    file.extend([1u16, 1].map(u16::to_le_bytes).concat());
    file.extend([RATE as u32, RATE as u32 * 2].map(u32::to_le_bytes).concat());
    file.extend([2u16, 16].map(u16::to_le_bytes).concat());
    file.extend(b"data");
    file.extend((sound.len() as u32).to_le_bytes());
    file.extend(sound);
    fs::write(path, file).unwrap();
}

pub struct App {
    child: Child,
    to: ChildStdin,
    from: BufReader<ChildStdout>,
    pictures: Option<PathBuf>,
    taken: usize,
    /// What was done lately, to say when the app closes by itself.
    pub story: String,
}

impl App {
    pub fn open(home: &Path) -> Self {
        let mut child = Command::new(APP)
            .env("STRENGTH_DJ_HOME", home)
            .env("STRENGTH_DJ_SILENT", "1")
            .env("GPUI_KIT_DRIVER", "stdin")
            .env("GPUI_KIT_DRIVER_SIZE", "1480x940")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let (to, from) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
        let pictures = std::env::var_os("PICTURES").map(PathBuf::from);
        Self { child, to, from: BufReader::new(from), pictures, taken: 0, story: String::new() }
    }

    /// Sends a command to the driver and returns its answer, which may say that it failed.
    pub fn ask(&mut self, command: &str) -> Value {
        writeln!(self.to, "{command}").unwrap();
        loop {
            let mut line = String::new();
            assert!(
                self.from.read_line(&mut line).unwrap() > 0,
                "the app closed at: {command}\n{}",
                self.story
            );
            // The app may print things of its own.
            if let Ok(answer) = serde_json::from_str::<Value>(&line)
                && answer["ok"].is_boolean()
            {
                return answer;
            }
        }
    }

    pub fn tell(&mut self, command: &str) {
        let answer = self.ask(command);
        assert_eq!(answer["ok"], true, "{command}: {}", answer["error"]);
    }

    pub fn all(&mut self, selector: &str) -> Vec<Value> {
        let answer = self.ask(&format!("find {selector}"));
        answer["elements"].as_array().cloned().unwrap_or_default()
    }

    /// What something is called, once it is there.
    pub fn label(&mut self, selector: &str) -> String {
        self.wait_for(selector, |found| found.first()?["label"].as_str().map(Into::into))
    }

    pub fn wait_for<T>(&mut self, selector: &str, look: impl Fn(&[Value]) -> Option<T>) -> T {
        let start = Instant::now();
        loop {
            let found = self.all(selector);
            if let Some(answer) = look(&found) {
                return answer;
            }
            assert!(start.elapsed() < Duration::from_secs(15), "waited for {selector}: {found:?}");
            self.tell("wait 100");
        }
    }

    pub fn click(&mut self, selector: &str) {
        self.wait_for(selector, |found| (!found.is_empty()).then_some(()));
        self.tell(&format!("click {selector}"));
    }

    pub fn rows(&mut self) -> Vec<String> {
        let rows = self.all("role:row");
        rows.iter().filter_map(|r| r["label"].as_str().map(Into::into)).collect()
    }

    pub fn picture(&mut self, name: &str) {
        let Some(folder) = self.pictures.clone() else { return };
        self.taken += 1;
        let path = folder.join(format!("{:02}-{name}.png", self.taken));
        self.tell(&format!("screenshot {}", path.display()));
    }

    pub fn quit(mut self) {
        self.tell("quit");
        let status = self.child.wait().unwrap();
        assert!(status.success(), "the app ended with {status}\n{}", self.story);
    }
}

/// A failed test must not leave the app open.
impl Drop for App {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}
