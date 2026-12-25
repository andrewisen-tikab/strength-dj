//! The real app, from importing songs to exporting them, with songs that are made up here. It opens a
//! window without taking over the screen, plays without sound, and keeps to a folder of its own.
//!
//! Run it with: cargo test --features driver --test app
//! Set PICTURES to a folder to get a picture of the window at every step.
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
const APP: &str = env!("CARGO_BIN_EXE_strength-dj");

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
fn write_song(path: &Path, bpm: f64) {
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

struct App {
    child: Child,
    to: ChildStdin,
    from: BufReader<ChildStdout>,
    pictures: Option<PathBuf>,
    taken: usize,
}

impl App {
    fn open(home: &Path) -> Self {
        let mut child = Command::new(APP)
            .env("STRENGTH_DJ_HOME", home)
            .env("STRENGTH_DJ_SILENT", "1")
            .env("GPUI_KIT_DRIVER", "stdin")
            .env("GPUI_KIT_DRIVER_SIZE", "1480x940")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let (to, from) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
        let pictures = std::env::var_os("PICTURES").map(PathBuf::from);
        Self { child, to, from: BufReader::new(from), pictures, taken: 0 }
    }

    /// Sends a command to the driver and returns its answer, which may say that it failed.
    fn ask(&mut self, command: &str) -> Value {
        writeln!(self.to, "{command}").unwrap();
        loop {
            let mut line = String::new();
            assert!(self.from.read_line(&mut line).unwrap() > 0, "the app closed at: {command}");
            // The app may print things of its own.
            if let Ok(answer) = serde_json::from_str::<Value>(&line)
                && answer["ok"].is_boolean()
            {
                return answer;
            }
        }
    }

    fn tell(&mut self, command: &str) {
        let answer = self.ask(command);
        assert_eq!(answer["ok"], true, "{command}: {}", answer["error"]);
    }

    fn all(&mut self, selector: &str) -> Vec<Value> {
        let answer = self.ask(&format!("find {selector}"));
        answer["elements"].as_array().cloned().unwrap_or_default()
    }

    /// What something is called, once it is there.
    fn label(&mut self, selector: &str) -> String {
        self.wait_for(selector, |found| found.first()?["label"].as_str().map(Into::into))
    }

    fn wait_for<T>(&mut self, selector: &str, look: impl Fn(&[Value]) -> Option<T>) -> T {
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

    fn click(&mut self, selector: &str) {
        self.wait_for(selector, |found| (!found.is_empty()).then_some(()));
        self.tell(&format!("click {selector}"));
    }

    fn rows(&mut self) -> Vec<String> {
        let rows = self.all("role:row");
        rows.iter().filter_map(|r| r["label"].as_str().map(Into::into)).collect()
    }

    fn picture(&mut self, name: &str) {
        let Some(folder) = self.pictures.clone() else { return };
        self.taken += 1;
        let path = folder.join(format!("{:02}-{name}.png", self.taken));
        self.tell(&format!("screenshot {}", path.display()));
    }

    fn quit(mut self) {
        self.tell("quit");
        assert!(self.child.wait().unwrap().success());
    }
}

/// A failed test must not leave the app open.
impl Drop for App {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn sections(track: &Value) -> Vec<i64> {
    let drops = track["drops"].as_array().unwrap();
    drops.iter().map(|d| d["section"][0].as_i64().unwrap()).collect()
}

#[test]
fn from_songs_to_the_phone() {
    let folder = tempfile::tempdir().unwrap();
    let (home, export) = (folder.path().join("home"), folder.path().join("export"));
    let songs = folder.path().join("songs/EDM");
    fs::create_dir_all(&songs).unwrap();
    let made = [("Iron Hours", 128.), ("Low Ceiling", 122.)];
    std::thread::scope(|s| {
        for (name, bpm) in made {
            let path = songs.join(format!("{name}.wav"));
            s.spawn(move || write_song(&path, bpm));
        }
    });

    // Importing finds the tempo and both drops.
    let add = Command::new(APP).arg("--add").arg(&songs).env("STRENGTH_DJ_HOME", &home).output();
    let add = add.unwrap();
    assert!(add.status.success(), "{}", String::from_utf8_lossy(&add.stderr));
    let file = home.join("collection.json");
    let mut saved = read(&file);
    for (track, (name, bpm)) in saved["tracks"].as_array().unwrap().iter().zip(made) {
        assert_eq!((&track["title"], &track["genre"]), (&name.into(), &"edm".into()));
        let found = track["grid"][0]["bpm"].as_f64().unwrap();
        assert!((found - bpm).abs() < 0.05, "{name}: {found} BPM");
        assert_eq!(sections(track), [40, 80], "{name}");
        assert_eq!(track["parts"], "suggested");
    }
    // The folder is chosen in a system window, which a test cannot use.
    saved["export_to"] = export.to_str().unwrap().into();
    fs::write(&file, saved.to_string()).unwrap();

    let mut app = App::open(&home);
    app.wait_for("role:row", |rows| (rows.len() == 2).then_some(()));

    // Searching forgives a typo, and clearing it brings everything back.
    app.click("role:textinput label:\"Search title or artist\"");
    app.tell("type iorn hous");
    app.tell("wait 200");
    let rows = app.rows();
    assert!(rows.len() == 1 && rows[0].starts_with("Iron Hours"), "{rows:?}");
    app.picture("search");
    app.tell("key cmd-a");
    app.tell("key backspace");
    app.wait_for("role:row", |rows| (rows.len() == 2).then_some(()));

    // Loading, playing and going back to the rest loop.
    app.tell("click label:\"Iron Hours\" count=2");
    assert_eq!(app.label("id:tempo-0"), "128.00 BPM");
    app.tell("key cmd-2");
    let start = app.label("id:time-0");
    app.click("label:Play");
    app.wait_for("label:Pause", |found| (!found.is_empty()).then_some(()));
    let at = app.label("id:time-0");
    app.tell("wait 700");
    assert_ne!(app.label("id:time-0"), at);
    app.picture("parts");
    app.tell("key space");
    assert_ne!(app.label("id:time-0"), start);
    app.click("label:\"Cue: back to the rest loop\"");
    app.wait_for("id:time-0", |t| (t.first()?["label"] == start.as_str()).then_some(()));

    // Starting on a second playlist keeps the name that was typed for the first.
    for name in ["Legs", "Arms"] {
        app.tell("key cmd-n");
        app.tell("wait 200");
        app.tell(&format!("type {name}"));
    }
    app.tell("key enter");
    app.wait_for("role:button label:Legs", |found| (!found.is_empty()).then_some(()));
    app.wait_for("role:button label:Arms", |found| (!found.is_empty()).then_some(()));

    // Two players, with one following the other.
    app.tell("key cmd-4");
    app.tell("click label:\"Low Ceiling\"");
    app.click("id:load-b");
    assert_eq!(app.label("id:tempo-1"), "122.00 BPM");
    app.tell("wait 1500");
    app.tell("key space");
    app.tell("key shift-space");
    app.click("id:sync-1");
    app.wait_for("id:tempo-1", |t| (t.first()?["label"] == "128.00 BPM").then_some(()));
    assert_eq!(app.label("id:tempo-0"), "128.00 BPM");
    app.tell("wait 1500");
    app.picture("two-players");
    app.click("id:sync-1");
    app.wait_for("id:tempo-1", |t| (t.first()?["label"] == "122.00 BPM").then_some(()));
    app.tell("key space");
    app.tell("key shift-space");

    // Only what the user has checked is exported.
    app.tell("click label:\"Iron Hours\" count=2");
    app.tell("key cmd-3");
    app.tell("wait 500");
    app.picture("lead-in");
    app.tell("key cmd-2");
    app.tell("scroll 1330 300 0 -600");
    app.tell("wait 200");
    app.click("label:\"They're right\"");
    app.click("id:export");
    app.tell("wait 400");
    app.picture("export");
    app.click("id:yes");
    let library = export.join("library.json");
    let start = Instant::now();
    while !library.exists() {
        assert!(start.elapsed() < Duration::from_secs(30), "nothing was exported");
        app.tell("wait 200");
    }
    app.tell("wait 600");
    app.quit();

    let library = read(&library);
    let tracks = library["tracks"].as_array().unwrap();
    assert_eq!(tracks.len(), 1);
    assert_eq!((&tracks[0]["title"], sections(&tracks[0])), (&"Iron Hours".into(), vec![40, 80]));
    assert!(export.join("index.html").exists());
    let saved = read(&file);
    assert_eq!(saved["tracks"][0]["parts"], "checked");
    assert_eq!(saved["tracks"][1]["parts"], "suggested");
}
