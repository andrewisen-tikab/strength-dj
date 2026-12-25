//! Everything the app keeps between runs, in `~/Library/Application Support/Strength DJ`.
use crate::{
    analyse::{Analysis, OVERVIEW, Wave, analyse},
    decode::{decode, name_from_file, read_tags},
    grid::{Bars, Grid, Tempo},
    parts,
    track::{Drop, Ends, Parts, Track},
};
use anyhow::{Context, Result, ensure};
use image::{DynamicImage, ImageFormat, imageops::FilterType};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Cursor,
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize)]
pub struct Collection {
    version: u32,
    pub tracks: Vec<Track>,
    /// The longest build-up to play, in seconds, as in the Player.
    pub longest: f64,
    pub export_to: PathBuf,
}

impl Default for Collection {
    fn default() -> Self {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        Self {
            version: 1,
            tracks: Vec::new(),
            longest: 30.,
            export_to: home.join("Music/Strength DJ export"),
        }
    }
}

#[derive(Clone)]
pub struct Store {
    pub dir: PathBuf,
}

/// Writes next to the file first, so that a crash never leaves half of one.
pub fn write_whole(path: &Path, bytes: &[u8]) -> Result<()> {
    let part = path.with_extension("part");
    fs::write(&part, bytes)?;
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
        let saved: Collection = serde_json::from_slice(&text)
            .with_context(|| format!("{} could not be read", self.file().display()))?;
        ensure!(saved.version == 1, "The collection was saved by a newer version of the app");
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

    fn save_wave(&self, id: u32, wave: &Wave) -> Result<()> {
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
        let Analysis { wave, grid } = analyse(&audio);
        let (title, artist) = name_from_file(path);
        let title = tags.title.unwrap_or(title);
        let artist = tags.artist.unwrap_or(artist);
        self.save_wave(id, &wave)?;
        let color = self.save_cover(id, tags.cover.as_deref(), &title)?;
        let grid = grid.unwrap_or_else(|| Grid::steady(tags.bpm.unwrap_or(128.), 0.));
        let found = parts::suggest(&audio, &grid);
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
        };
        track.suggest(found);
        Ok(track)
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
}
#[derive(Deserialize)]
pub struct PlayerTrack {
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
