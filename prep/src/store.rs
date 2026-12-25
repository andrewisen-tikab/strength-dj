//! Everything the app keeps between runs, in `~/Library/Application Support/Strength DJ`.
use crate::{
    analyse::{Analysis, OVERVIEW, Wave, analyse, mono, wave},
    decode::{decode, name_from_file, read_tags},
    grid::{Bars, Grid, Tempo},
    parts,
    track::{Drop, Ends, Genre, Parts, Seen, Track},
};
use anyhow::{Context, Result, ensure};
use image::{DynamicImage, ImageFormat, imageops::FilterType};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    ffi::OsString,
    fs,
    io::{Cursor, Write as _},
    path::{Path, PathBuf},
};

/// Tracks the user has put together, in their order. A track can be in any number of them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Playlist {
    pub id: u32,
    pub name: String,
    /// Their ids, each once.
    pub tracks: Vec<u32>,
}

impl Playlist {
    /// Puts a track last, and says whether it was not there already.
    pub fn add(&mut self, id: u32) -> bool {
        let new = !self.tracks.contains(&id);
        if new {
            self.tracks.push(id);
        }
        new
    }

    /// Moves a track to where another one is.
    pub fn place(&mut self, id: u32, at: u32) {
        let find = |id: u32| self.tracks.iter().position(|t| *t == id);
        if let (Some(from), Some(to)) = (find(id), find(at)) {
            let id = self.tracks.remove(from);
            self.tracks.insert(to, id);
        }
    }
}

const VERSION: u32 = 2;

#[derive(Serialize, Deserialize)]
pub struct Collection {
    version: u32,
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub playlists: Vec<Playlist>,
    /// The shortest lead-in, in seconds, as in the Player. It used to limit the build-up instead.
    #[serde(alias = "longest")]
    pub least: f64,
    pub export_to: PathBuf,
}

impl Default for Collection {
    fn default() -> Self {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        Self {
            version: VERSION,
            tracks: Vec::new(),
            playlists: Vec::new(),
            least: 30.,
            export_to: home.join("Music/Strength DJ export"),
        }
    }
}

impl Collection {
    pub fn playlist(&self, id: u32) -> Option<&Playlist> {
        self.playlists.iter().find(|p| p.id == id)
    }

    pub fn playlist_mut(&mut self, id: u32) -> Option<&mut Playlist> {
        self.playlists.iter_mut().find(|p| p.id == id)
    }

    pub fn new_playlist(&mut self, name: &str, tracks: Vec<u32>) -> u32 {
        let id = self.playlists.iter().map(|p| p.id + 1).max().unwrap_or(0);
        self.playlists.push(Playlist { id, name: name.to_owned(), tracks });
        id
    }

    /// Finds files again that have moved to another folder near the old one, such as after sorting
    /// them, and says how many. A file has to have kept its name, and be the only one with it.
    pub fn find_moved(&mut self) -> usize {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let mut names: HashMap<PathBuf, HashMap<OsString, Vec<PathBuf>>> = HashMap::new();
        let known: Vec<PathBuf> = self.tracks.iter().map(|t| t.path.clone()).collect();
        let mut found: Vec<(usize, PathBuf)> = Vec::new();
        for (i, track) in self.tracks.iter().enumerate().filter(|(_, t)| !t.path.exists()) {
            let Some(near) = track.path.ancestors().skip(1).find(|p| p.is_dir()) else { continue };
            // Never searches a whole disk or home folder.
            if home.starts_with(near) || near.components().count() < 4 {
                continue;
            }
            let files = names.entry(near.to_owned()).or_insert_with(|| files_in(near));
            let same = track.path.file_name().and_then(|n| files.get(n));
            if let Some([only]) = same.map(Vec::as_slice)
                && !known.contains(only)
            {
                found.push((i, only.clone()));
            }
        }
        // Different songs can have the same file name, and then nothing says whose file this is.
        let all = found.clone();
        found.retain(|(_, path)| all.iter().filter(|(_, p)| p == path).count() == 1);
        for (i, path) in &found {
            self.tracks[*i].path.clone_from(path);
        }
        found.len()
    }

    /// Takes a track out of the collection and every playlist.
    pub fn remove(&mut self, id: u32) {
        self.tracks.retain(|t| t.id != id);
        self.playlists.iter_mut().for_each(|p| p.tracks.retain(|t| *t != id));
    }

    /// Takes tracks and playlists back from a Player, and says how many tracks are new. One that is
    /// here already stays as it is, but does join the playlists. `ids` has the new id of each track.
    pub fn take_back(
        &mut self,
        store: &Store,
        found: Vec<Track>,
        playlists: &[Playlist],
        mut ids: HashMap<u32, u32>,
    ) -> usize {
        let before = self.tracks.len();
        for track in found {
            if let Some(own) = self.tracks.iter().find(|t| t.path == track.path) {
                ids.values_mut().filter(|id| **id == track.id).for_each(|id| *id = own.id);
                store.forget(track.id);
            } else {
                self.tracks.push(track);
            }
        }
        self.adopt_playlists(playlists, &ids);
        self.tracks.len() - before
    }

    fn adopt_playlists(&mut self, from: &[Playlist], ids: &HashMap<u32, u32>) {
        for list in from {
            let tracks: Vec<u32> = list.tracks.iter().filter_map(|t| ids.get(t).copied()).collect();
            match self.playlists.iter_mut().find(|p| p.name == list.name) {
                Some(own) => tracks.into_iter().for_each(|t| _ = own.add(t)),
                None => _ = self.new_playlist(&list.name, tracks),
            }
        }
    }
}

/// The files in a folder and the folders in it, by name.
fn files_in(folder: &Path) -> HashMap<OsString, Vec<PathBuf>> {
    let mut all: HashMap<OsString, Vec<PathBuf>> = HashMap::new();
    let mut folders = vec![folder.to_owned()];
    let mut seen = 0;
    while let Some(folder) = folders.pop() {
        for file in fs::read_dir(folder).into_iter().flatten().flatten() {
            seen += 1;
            if seen > 20_000 {
                return all;
            }
            // Links are left out, since they can go round in circles.
            match file.file_type() {
                Ok(kind) if kind.is_dir() => folders.push(file.path()),
                Ok(kind) if kind.is_file() => {
                    all.entry(file.file_name()).or_default().push(file.path());
                }
                _ => {}
            }
        }
    }
    all
}

#[derive(Clone)]
pub struct Store {
    pub dir: PathBuf,
}

/// Writes next to the file first, so that a crash never leaves half of one.
pub fn write_whole(path: &Path, bytes: &[u8]) -> Result<()> {
    let part = path.with_extension("part");
    let mut file = fs::File::create(&part)?;
    file.write_all(bytes)?;
    // Or the new name could survive a power cut without what is in it.
    file.sync_all()?;
    fs::rename(&part, path)?;
    Ok(())
}

impl Store {
    /// `STRENGTH_DJ_HOME` keeps a test away from the real collection.
    pub fn open() -> Result<Self> {
        let dir = match std::env::var_os("STRENGTH_DJ_HOME") {
            Some(dir) => PathBuf::from(dir),
            None => PathBuf::from(std::env::var_os("HOME").context("No home folder")?)
                .join("Library/Application Support/Strength DJ"),
        };
        Self::at(dir)
    }

    /// Call this before changing anything: two apps at once would save over each other's work.
    pub fn claim(&self) -> Result<()> {
        let lock = fs::File::create(self.dir.join("lock"))?;
        ensure!(lock.try_lock().is_ok(), "Strength DJ is already open. Quit it first.");
        // Held until the app ends.
        std::mem::forget(lock);
        Ok(())
    }

    pub fn at(dir: PathBuf) -> Result<Self> {
        for sub in ["covers", "thumbs", "waves"] {
            fs::create_dir_all(dir.join(sub))?;
        }
        Ok(Self { dir })
    }

    fn file(&self) -> PathBuf {
        self.dir.join("collection.json")
    }

    /// An unreadable collection is an error, never an empty one that then gets saved over it.
    pub fn load(&self) -> Result<Collection> {
        if !self.file().exists() {
            return Ok(Collection::default());
        }
        let text = fs::read(self.file())?;
        let mut saved: Collection = serde_json::from_slice(&text)
            .with_context(|| format!("{} could not be read", self.file().display()))?;
        ensure!(saved.version <= VERSION, "The collection was saved by a newer version of the app");
        // Everything from before there were playlists and genres is EDM.
        if saved.version == 1 && !saved.tracks.is_empty() {
            let all = saved.tracks.iter().map(|t| t.id).collect();
            saved.new_playlist("EDM", all);
        }
        saved.version = VERSION;
        for t in &saved.tracks {
            ensure!(
                Grid::from_tempos(t.grid.tempos().to_vec()).is_some(),
                "The beatgrid of {} could not be read",
                t.title
            );
        }
        Ok(saved)
    }

    pub fn save(&self, collection: &Collection) -> Result<()> {
        write_whole(&self.file(), &serde_json::to_vec_pretty(collection)?)
    }

    pub fn cover(&self, id: u32) -> PathBuf {
        self.dir.join(format!("covers/{id}.jpg"))
    }

    pub fn thumb(&self, id: u32) -> PathBuf {
        self.dir.join(format!("thumbs/{id}.jpg"))
    }

    fn wave_file(&self, id: u32) -> PathBuf {
        self.dir.join(format!("waves/{id}.bin"))
    }

    pub fn wave(&self, id: u32) -> Option<Wave> {
        let bytes = fs::read(self.wave_file(id)).ok()?;
        let peaks = usize::try_from(u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?)).ok()?;
        let (peaks, rest) = bytes.get(4..)?.split_at_checked(peaks)?;
        let (overview, detail) = rest.split_at_checked(OVERVIEW * 3)?;
        let columns = |b: &[u8]| b.as_chunks::<3>().0.to_vec();
        Some(Wave { detail: columns(detail), overview: columns(overview), peaks: peaks.to_vec() })
    }

    pub fn save_wave(&self, id: u32, wave: &Wave) -> Result<()> {
        let mut bytes = (wave.peaks.len() as u32).to_le_bytes().to_vec();
        bytes.extend(&wave.peaks);
        bytes.extend(wave.overview.iter().chain(&wave.detail).flatten());
        write_whole(&self.wave_file(id), &bytes)
    }

    /// Reads, analyses and stores one of the user's files. Slow, so not for the main thread.
    pub fn import(&self, id: u32, path: &Path) -> Result<Track> {
        // A path has to mean the same whatever folder the app is started from.
        let path = &path
            .canonicalize()
            .with_context(|| format!("There is no file at {}", path.display()))?;
        let audio = decode(path)?;
        let tags = read_tags(path);
        let genre = Genre::of(path, tags.genre.as_deref());
        let Analysis { wave, grid } = analyse(&audio, genre);
        let (title, artist) = name_from_file(path);
        let title = tags.title.unwrap_or(title);
        let artist = tags.artist.unwrap_or(artist);
        self.save_wave(id, &wave)?;
        let color = self.save_cover(id, tags.cover.as_deref(), &title)?;
        let grid = grid.unwrap_or_else(|| Grid::steady(tags.bpm.unwrap_or(128.), 0.));
        let found = parts::suggest(genre, &audio, &grid);
        let mut track = Track {
            id,
            path: path.to_owned(),
            artist: if artist.is_empty() { "Unknown artist".into() } else { artist },
            title,
            duration: audio.seconds(),
            grid,
            drops: Vec::new(),
            color,
            grid_checked: false,
            parts: Parts::New,
            ends: None,
            genre,
            looked: 0,
            seen: Seen::at(path),
        };
        track.suggest(found);
        Ok(track)
    }

    /// Listens again to a file that changed. Gives its length and waveform if it sounds different,
    /// which it doesn't when only its tags were edited. Slow, so not for the main thread.
    pub fn listen_again(&self, track: &Track) -> Result<Option<(f64, Wave)>> {
        let audio = decode(&track.path)?;
        let wave = wave(&mono(&audio));
        let same = (audio.seconds() - track.duration).abs() < 1e-3;
        if same && self.wave(track.id).is_some_and(|old| old == wave) {
            return Ok(None);
        }
        // Nothing is saved here: the waveform has to change together with the track.
        Ok(Some((audio.seconds(), wave)))
    }

    /// Stores a picture in the sizes the Player needs, and returns its main colour.
    pub fn save_cover(&self, id: u32, picture: Option<&[u8]>, seed: &str) -> Result<String> {
        let picture = picture
            .and_then(|b| image::load_from_memory(b).ok())
            .unwrap_or_else(|| plain_cover(seed));
        let save = |path: PathBuf, size: u32| -> Result<()> {
            let small = picture.width().max(picture.height()) <= size;
            let picture = if small {
                picture.clone()
            } else {
                picture.resize(size, size, FilterType::Triangle)
            };
            let mut jpeg = Cursor::new(Vec::new());
            DynamicImage::ImageRgb8(picture.to_rgb8()).write_to(&mut jpeg, ImageFormat::Jpeg)?;
            write_whole(&path, jpeg.get_ref())
        };
        save(self.cover(id), 1400)?;
        save(self.thumb(id), 192)?;
        let [r, g, b] =
            picture.resize_exact(1, 1, FilterType::Triangle).to_rgb8().get_pixel(0, 0).0;
        Ok(format!("#{r:02x}{g:02x}{b:02x}"))
    }

    pub fn forget(&self, id: u32) {
        for path in [self.cover(id), self.thumb(id), self.wave_file(id)] {
            let _ = fs::remove_file(path);
        }
    }
}

/// For files without artwork: a record in a colour that depends on the title.
fn plain_cover(seed: &str) -> DynamicImage {
    const SIZE: u32 = 600;
    const COLORS: [[u8; 3]; 6] =
        [[43, 74, 94], [122, 62, 44], [52, 92, 76], [96, 64, 104], [120, 96, 40], [70, 74, 86]];
    let sum = seed.bytes().fold(7usize, |a, b| a.wrapping_mul(31).wrapping_add(usize::from(b)));
    let base = COLORS[sum % COLORS.len()];
    DynamicImage::ImageRgb8(image::RgbImage::from_fn(SIZE, SIZE, |x, y| {
        let from_middle = |v: u32| f64::from(v) - f64::from(SIZE) / 2.;
        let r = from_middle(x).hypot(from_middle(y)) / f64::from(SIZE);
        let light = match r {
            r if r < 0.03 => 0.5,
            r if r < 0.13 => 1.9,
            r if r < 0.38 => 0.55 + 0.05 * ((r * 160.).sin()),
            _ => 1.,
        };
        image::Rgb(base.map(|c| (f64::from(c) * light).min(255.) as u8))
    }))
}

/// The Player's `library.json`, as far as the app needs to read it back.
#[derive(Deserialize)]
pub struct PlayerLibrary {
    pub tracks: Vec<PlayerTrack>,
    #[serde(default)]
    pub playlists: Vec<Playlist>,
}
#[derive(Deserialize)]
pub struct PlayerTrack {
    pub id: u32,
    #[serde(default)]
    genre: Genre,
    pub title: String,
    pub artist: String,
    grid: Vec<Tempo>,
    drops: Vec<PlayerDrop>,
    intro: Option<Bars>,
    outro: Option<Bars>,
    cover: String,
    audio: PlayerAudio,
}
#[derive(Deserialize)]
struct PlayerAudio {
    src: String,
}
#[derive(Deserialize)]
struct PlayerDrop {
    rest: Bars,
    build: Bars,
    section: Bars,
}

pub fn read_player_library(path: &Path) -> Result<PlayerLibrary> {
    let text = fs::read(path)?;
    serde_json::from_slice(&text).context("This is not a Player library with your own tracks")
}

impl Store {
    /// Takes a track back from an exported Player, with the grid and marks it had there.
    pub fn adopt(&self, id: u32, library: &Path, from: &PlayerTrack) -> Result<Track> {
        let dir = library.parent().context("No folder")?;
        let mut track = self.import(id, &dir.join(&from.audio.src))?;
        track.grid = Grid::from_tempos(from.grid.clone()).context("Its beatgrid is not valid")?;
        track.title.clone_from(&from.title);
        track.artist.clone_from(&from.artist);
        track.genre = from.genre;
        track.grid_checked = true;
        track.parts = Parts::Checked;
        track.drops = from
            .drops
            .iter()
            .map(|d| Drop { rest: Some(d.rest), build: Some(d.build.0), section: Some(d.section) })
            .collect();
        // An older Player has neither, and then they are looked for with the drops it does have.
        track.ends = (from.intro.is_some() || from.outro.is_some())
            .then(|| Ends { intro: from.intro.map(|i| i.1), outro: from.outro.map(|o| o.0) });
        if let Ok(picture) = fs::read(dir.join(&from.cover)) {
            track.color = self.save_cover(id, Some(&picture), &from.title)?;
        }
        Ok(track)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taking_the_same_tracks_back_twice_adds_them_once() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().to_owned()).unwrap();
        let mut all = store.load().unwrap();
        let track =
            |id, name: &str| Track { id, path: name.into(), ..crate::track::tests::track() };
        let list = |name: &str, tracks| [Playlist { id: 0, name: name.into(), tracks }];
        let ids = |from: &[(u32, u32)]| from.iter().copied().collect();
        let found = vec![track(5, "x/audio/a.mp3"), track(6, "x/audio/b.mp3")];
        let legs = list("Legs", vec![1, 0]);
        assert_eq!(all.take_back(&store, found, &legs, ids(&[(0, 5), (1, 6)])), 2);
        store.save_cover(7, None, "a").unwrap();
        // One is new, and the other is in another playlist by now.
        let found = vec![track(7, "x/./audio/a.mp3"), track(8, "x/audio/c.mp3")];
        let arms = list("Arms", vec![0, 1]);
        assert_eq!(all.take_back(&store, found, &arms, ids(&[(0, 7), (1, 8)])), 1);
        assert_eq!(all.tracks.iter().map(|t| t.id).collect::<Vec<_>>(), [5, 6, 8]);
        assert_eq!(all.playlists[0].tracks, [6, 5]);
        assert_eq!(all.playlists[1].tracks, [5, 8]);
        assert!(!store.cover(7).exists());
    }

    #[test]
    fn only_one_app_at_a_time_can_change_the_collection() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().to_owned()).unwrap();
        store.claim().unwrap();
        assert!(store.claim().unwrap_err().to_string().contains("already open"));
    }

    #[test]
    fn keeps_a_collection_and_refuses_a_broken_one() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().to_owned()).unwrap();
        let mut all = store.load().unwrap();
        assert!(all.tracks.is_empty());
        all.tracks.push(crate::track::tests::track());
        store.save(&all).unwrap();
        assert_eq!(store.load().unwrap().tracks, all.tracks);
        fs::write(store.file(), "{ broken").unwrap();
        assert!(store.load().is_err());
    }

    #[test]
    fn puts_what_was_there_before_playlists_in_one() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().to_owned()).unwrap();
        let track = |id| Track { id, ..crate::track::tests::track() };
        let old = Collection { version: 1, tracks: vec![track(4), track(7)], ..Default::default() };
        store.save(&old).unwrap();
        let mut now = store.load().unwrap();
        assert_eq!(now.playlists, [Playlist { id: 0, name: "EDM".into(), tracks: vec![4, 7] }]);
        // Only once, so that it can be deleted.
        now.playlists.clear();
        store.save(&now).unwrap();
        assert!(store.load().unwrap().playlists.is_empty());
    }

    #[test]
    fn finds_files_that_moved() {
        let dir = tempfile::tempdir().unwrap();
        let music = dir.path().join("a/b/music");
        for sub in ["EDM/new", "Pop", "Rock"] {
            fs::create_dir_all(music.join(sub)).unwrap();
        }
        for file in ["EDM/new/one.mp3", "Pop/two.mp3", "Rock/two.mp3", "Rock/intro.mp3"] {
            fs::write(music.join(file), "").unwrap();
        }
        let track = |name| Track { path: music.join(name), ..crate::track::tests::track() };
        // Two different songs with the same file name, and only one of them is still here.
        let intros = ["Old/intro.mp3", "Older/intro.mp3"].map(track);
        let mut tracks = ["one.mp3", "two.mp3", "three.mp3", "Pop/two.mp3"].map(track).to_vec();
        tracks.extend(intros);
        let mut all = Collection { tracks, ..Default::default() };
        assert_eq!(all.find_moved(), 1);
        // Two files could be the second one, so the user has to say which.
        let now: Vec<_> = all.tracks.iter().map(|t| t.path.strip_prefix(&music).unwrap()).collect();
        let want = ["EDM/new/one.mp3", "two.mp3", "three.mp3", "Pop/two.mp3"].map(Path::new);
        assert_eq!(now[..4], want);
        assert_eq!(now[4..], ["Old/intro.mp3", "Older/intro.mp3"].map(Path::new));
    }

    #[test]
    fn changes_playlists() {
        let mut all = Collection::default();
        let id = all.new_playlist("Legs", vec![1, 2, 3]);
        let list = all.playlist_mut(id).unwrap();
        assert!(list.add(4) && !list.add(2));
        list.place(1, 3);
        assert_eq!(list.tracks, [2, 3, 1, 4]);
        list.place(4, 2);
        assert_eq!(list.tracks, [4, 2, 3, 1]);
        all.remove(2);
        assert_eq!(all.playlist(id).unwrap().tracks, [4, 3, 1]);
        let from = ["Legs", "Arms"].map(|n| Playlist { id: 9, name: n.into(), tracks: vec![1, 5] });
        all.adopt_playlists(&from, &HashMap::from([(1, 11)]));
        assert_eq!(all.playlist(id).unwrap().tracks, [4, 3, 1, 11]);
        assert_eq!((all.playlists.len(), &all.playlists[1].tracks), (2, &vec![11]));
    }

    #[test]
    fn keeps_a_wave() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().to_owned()).unwrap();
        let wave = Wave {
            detail: vec![[1, 2, 3]; 7],
            overview: vec![[4, 5, 6]; OVERVIEW],
            peaks: vec![9; 900],
        };
        store.save_wave(3, &wave).unwrap();
        let back = store.wave(3).unwrap();
        assert_eq!(
            (back.detail, back.overview, back.peaks),
            (wave.detail, wave.overview, wave.peaks)
        );
        assert!(store.wave(4).is_none());
    }

    #[test]
    fn makes_a_cover_for_a_file_without_one() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().to_owned()).unwrap();
        let color = store.save_cover(1, None, "Song").unwrap();
        assert_eq!(color.len(), 7);
        assert!(store.cover(1).exists() && store.thumb(1).exists());
    }
}
