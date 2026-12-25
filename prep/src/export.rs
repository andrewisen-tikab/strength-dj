//! Writes the folder the user uploads: the Player, `library.json`, covers and copies of the MP3s.
use crate::{
    grid::{Bars, Tempo},
    store::{Playlist, Store, write_whole},
    track::{Genre, Part, Track},
};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

/// Marks a folder as ours, so that exporting never clears out someone else's.
const MARK: &str = ".strength-dj-export";

#[derive(Serialize)]
struct Library<'a> {
    version: u32,
    tracks: Vec<Entry<'a>>,
    playlists: Vec<Playlist>,
}
#[derive(Serialize)]
struct Entry<'a> {
    id: u32,
    title: &'a str,
    artist: &'a str,
    genre: Genre,
    grid: &'a [Tempo],
    duration: f64,
    drops: Vec<Parts>,
    #[serde(skip_serializing_if = "Option::is_none")]
    intro: Option<Bars>,
    #[serde(skip_serializing_if = "Option::is_none")]
    outro: Option<Bars>,
    cover: String,
    thumb: String,
    color: &'a str,
    peaks: Vec<u8>,
    audio: Audio,
}
#[derive(Serialize)]
struct Parts {
    rest: Bars,
    build: Bars,
    section: Bars,
}
#[derive(Serialize)]
struct Audio {
    kind: &'static str,
    src: String,
}

/// The built Player: inside the app once it is bundled, or in the repository while developing.
pub fn find_player() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let bundled = exe.parent()?.join("../Resources/player");
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../player/dist");
    [bundled, repository].into_iter().find(|p| p.join("index.html").is_file())
}

/// A name for a track's files that works in a web address.
fn slug(track: &Track) -> String {
    let plain = |c: char| match c {
        'å' | 'ä' | 'á' | 'à' | 'â' | 'ã' => 'a',
        'ö' | 'ø' | 'ó' | 'ò' | 'ô' | 'õ' => 'o',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'ü' | 'ú' | 'ù' | 'û' => 'u',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ç' => 'c',
        'ñ' => 'n',
        c => c,
    };
    let text = format!("{} {}", track.artist, track.title).to_lowercase();
    let text: String =
        text.chars().map(plain).map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let words: Vec<&str> = text.split('-').filter(|w| !w.is_empty()).collect();
    if words.is_empty() { "track".into() } else { words.join("-") }
}

/// Checks a folder before anything is written, and says what is wrong with it.
pub fn check_folder(to: &Path, tracks: &[Track]) -> Result<()> {
    ensure!(to.is_absolute(), "Choose a folder to export to");
    // Tracks taken back from an export play from its folder, and exporting there clears out old files.
    if let Ok(real) = to.canonicalize() {
        let inside = |t: &Track| t.path.canonicalize().is_ok_and(|p| p.starts_with(&real));
        ensure!(
            !tracks.iter().any(inside),
            "Some of your songs are kept in that folder. Choose another one, so that they are not replaced"
        );
    }
    if !to.exists() || to.join(MARK).exists() {
        return Ok(());
    }
    ensure!(to.is_dir(), "That is a file, not a folder");
    let others = fs::read_dir(to)?.flatten().any(|f| f.file_name() != ".DS_Store");
    ensure!(!others, "That folder already has other files in it. Choose an empty or new one");
    Ok(())
}

/// Exports the tracks that are ready, and the playlists with any of them. `progress` is told how many are done.
pub fn export(
    store: &Store,
    tracks: &[Track],
    playlists: &[Playlist],
    player: &Path,
    to: &Path,
    progress: impl Fn(usize),
) -> Result<usize> {
    check_folder(to, tracks)?;
    for sub in ["audio", "covers/s"] {
        fs::create_dir_all(to.join(sub))?;
    }
    fs::write(to.join(MARK), "")?;

    let mut names = HashSet::new();
    let mut entries = Vec::new();
    for (done, track) in tracks.iter().filter(|t| t.status().is_ready()).enumerate() {
        progress(done);
        let base = slug(track);
        let name = (1..)
            .map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") })
            .find(|n| names.insert(n.clone()))
            .context("No name left")?;
        let ext =
            track.path.extension().map_or("mp3".into(), |e| e.to_string_lossy().to_lowercase());
        let src = format!("audio/{name}.{ext}");
        let cover = format!("covers/{name}.jpg");
        let thumb = format!("covers/s/{name}.jpg");
        copy(&track.path, &to.join(&src))
            .with_context(|| format!("Could not copy {}", track.path.display()))?;
        copy(&store.cover(track.id), &to.join(&cover))?;
        copy(&store.thumb(track.id), &to.join(&thumb))?;
        let wave =
            store.wave(track.id).with_context(|| format!("{} has no waveform", track.title))?;
        let drops = track.drops.iter().filter_map(|d| {
            let part = |p| d.range(p);
            Some(Parts {
                rest: part(Part::Rest)?,
                build: part(Part::Build)?,
                section: part(Part::Section)?,
            })
        });
        entries.push(Entry {
            id: track.id,
            title: &track.title,
            artist: &track.artist,
            genre: track.genre,
            grid: track.grid.tempos(),
            duration: track.duration,
            drops: drops.collect(),
            intro: track.range(0, Part::Intro),
            outro: track.range(0, Part::Outro),
            cover: format!("./{cover}"),
            thumb: format!("./{thumb}"),
            color: &track.color,
            peaks: wave.peaks,
            audio: Audio { kind: "file", src: format!("./{src}") },
        });
    }
    let count = entries.len();
    ensure!(count > 0, "No track is ready to export yet");

    // The page itself goes last, so that it never points at tracks that are not there yet.
    copy_player(player, to)?;
    let exported: HashSet<u32> = entries.iter().map(|e| e.id).collect();
    let mut playlists = playlists.to_vec();
    playlists.iter_mut().for_each(|p| p.tracks.retain(|t| exported.contains(t)));
    playlists.retain(|p| !p.tracks.is_empty());
    let library = serde_json::to_vec(&Library { version: 2, tracks: entries, playlists })?;
    write_whole(&to.join("library.json"), &library)?;
    remove_leftovers(to, &names)?;
    progress(count);
    Ok(count)
}

/// Skips a file that is already there, so that exporting again is quick.
fn copy(from: &Path, to: &Path) -> Result<()> {
    let (source, old) = (fs::metadata(from)?, fs::metadata(to).ok());
    let same = old.is_some_and(|old| {
        old.len() == source.len()
            && matches!((old.modified(), source.modified()), (Ok(a), Ok(b)) if a >= b)
    });
    if !same {
        // Writes the bytes rather than cloning the file, so that its date is when it was copied.
        fs::write(to, fs::read(from)?)?;
    }
    Ok(())
}

/// Copies the page and its scripts, but not the tracks it may have been built with.
fn copy_player(from: &Path, to: &Path) -> Result<()> {
    let assets = to.join("assets");
    if assets.exists() {
        fs::remove_dir_all(&assets)?;
    }
    fs::create_dir_all(&assets)?;
    for file in fs::read_dir(from.join("assets"))? {
        let file = file?;
        copy(&file.path(), &assets.join(file.file_name()))?;
    }
    for file in fs::read_dir(from)?.flatten().filter(|f| f.path().is_file()) {
        if file.file_name() != "library.json" && file.file_name() != ".DS_Store" {
            copy(&file.path(), &to.join(file.file_name()))?;
        }
    }
    Ok(())
}

/// Takes away the files of tracks that were in the last export and are not in this one.
fn remove_leftovers(to: &Path, names: &HashSet<String>) -> Result<()> {
    for sub in ["audio", "covers", "covers/s"] {
        for file in fs::read_dir(to.join(sub))?.flatten().filter(|f| f.path().is_file()) {
            let stem = file.path().file_stem().map(|s| s.to_string_lossy().into_owned());
            if stem.is_none_or(|s| !names.contains(&s)) {
                fs::remove_file(file.path())?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{analyse::OVERVIEW, track::tests::track};

    fn setup() -> (tempfile::TempDir, Store, PathBuf, Vec<Track>) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("home")).unwrap();
        let player = dir.path().join("player");
        fs::create_dir_all(player.join("assets")).unwrap();
        fs::write(player.join("index.html"), "page").unwrap();
        fs::write(player.join("library.json"), "someone else's").unwrap();
        fs::write(player.join("assets/a.js"), "code").unwrap();
        let mp3 = dir.path().join("song.MP3");
        fs::write(&mp3, "sound").unwrap();
        let tracks = (0..3)
            .map(|id| Track { id, path: mp3.clone(), artist: "Åsa".into(), ..track() })
            .collect::<Vec<_>>();
        for t in &tracks {
            store.save_cover(t.id, None, &t.title).unwrap();
            let mut wave = 900u32.to_le_bytes().to_vec();
            wave.resize(4 + 900 + OVERVIEW * 3 + 3, 5);
            fs::write(store.dir.join(format!("waves/{}.bin", t.id)), wave).unwrap();
        }
        (dir, store, player, tracks)
    }

    #[test]
    fn writes_ready_tracks_and_clears_out_old_ones() {
        let (dir, store, player, mut tracks) = setup();
        let to = dir.path().join("out");
        let list = |id, tracks| Playlist { id, name: "Legs".into(), tracks };
        let lists = [list(0, vec![2, 0]), list(1, vec![2])];
        assert_eq!(export(&store, &tracks, &lists, &player, &to, |_| ()).unwrap(), 3);
        for file in ["index.html", "assets/a.js", "audio/asa-song.mp3", "covers/s/asa-song-3.jpg"] {
            assert!(to.join(file).exists(), "{file}");
        }
        tracks[2].drops.clear();
        assert_eq!(export(&store, &tracks, &lists, &player, &to, |_| ()).unwrap(), 2);
        assert!(!to.join("audio/asa-song-3.mp3").exists());
        let library: serde_json::Value =
            serde_json::from_slice(&fs::read(to.join("library.json")).unwrap()).unwrap();
        assert_eq!(library["version"], 2);
        let left = serde_json::json!([{ "id": 0, "name": "Legs", "tracks": [0] }]);
        assert_eq!(library["playlists"], left);
        assert_eq!(library["tracks"][0]["genre"], "edm");
        assert_eq!(library["tracks"][1]["intro"], serde_json::json!([0, 8]));
        assert_eq!(library["tracks"][1]["outro"], serde_json::json!([80, 128]));
        assert_eq!(library["tracks"][1]["drops"][0]["build"], serde_json::json!([40, 48]));
    }

    /// The Player refuses what does not fit its schema, so "Ready" has to mean that it does.
    #[test]
    #[ignore = "needs Bun, and `bun install` in player/"]
    fn the_player_takes_whatever_is_ready() {
        let (dir, store, player, mut tracks) = setup();
        let mp3 = tracks.remove(0).path;
        tracks.clear();
        crate::track::tests::ready_after_edits(400, |t| {
            tracks.push(Track { id: tracks.len() as u32, path: mp3.clone(), ..t.clone() });
        });
        for t in &tracks {
            for sub in ["covers/0.jpg", "thumbs/0.jpg", "waves/0.bin"] {
                let own = sub.replace('0', &t.id.to_string());
                let _ = fs::hard_link(store.dir.join(sub), store.dir.join(own));
            }
        }
        let to = dir.path().join("out");
        assert_eq!(export(&store, &tracks, &[], &player, &to, |_| ()).unwrap(), tracks.len());
        let check = std::process::Command::new("bun")
            .arg("scripts/check-library.ts")
            .arg(to.join("library.json"))
            .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../player"))
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&check.stderr);
        assert!(check.status.success(), "{}", &said[..said.len().min(2000)]);
        assert!(tracks.len() > 500, "only {}", tracks.len());
    }

    #[test]
    fn never_exports_over_the_songs_of_the_collection() {
        let (dir, store, player, mut tracks) = setup();
        let to = dir.path().join("out");
        export(&store, &tracks, &[], &player, &to, |_| ()).unwrap();
        // Taken back from the export, it plays from there. It is not ready, so it would be left out.
        tracks[2].path = to.join("audio/asa-song-3.mp3");
        tracks[2].drops.clear();
        // The same folder by another name.
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&to, &link).unwrap();
        for to in [&to, &link] {
            assert!(export(&store, &tracks, &[], &player, to, |_| ()).is_err());
            assert!(tracks[2].path.exists());
        }
        let other = dir.path().join("other");
        assert_eq!(export(&store, &tracks, &[], &player, &other, |_| ()).unwrap(), 2);
        assert!(tracks[2].path.exists());
    }

    #[test]
    fn leaves_other_folders_alone() {
        let (dir, store, player, tracks) = setup();
        let to = dir.path().join("photos");
        let lists = [];
        fs::create_dir(&to).unwrap();
        fs::write(to.join("me.jpg"), "photo").unwrap();
        assert!(export(&store, &tracks, &lists, &player, &to, |_| ()).is_err());
        assert_eq!(fs::read_dir(&to).unwrap().count(), 1);
    }
}
