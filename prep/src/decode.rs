//! Reads audio files with macOS's own decoder. Safari uses the same one, so a moment here is the same
//! moment in the Player. Other decoders can add a different silence at the start of an MP3.
use anyhow::{Context, Result, bail, ensure};
use lofty::{
    file::TaggedFileExt,
    picture::PictureType,
    tag::{Accessor, ItemKey},
};
use std::{
    path::Path,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

pub const RATE: u32 = 44_100;

/// A whole track, decoded.
pub struct Audio {
    pub frames: Vec<[i16; 2]>,
}

impl Audio {
    pub fn seconds(&self) -> f64 {
        self.frames.len() as f64 / f64::from(RATE)
    }
}

pub fn decode(path: &Path) -> Result<Audio> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    ensure!(path.is_file(), "The file is no longer at {}", path.display());
    let name =
        format!("strength-dj-{}-{}.wav", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
    let wav = std::env::temp_dir().join(name);
    let output = Command::new("/usr/bin/afconvert")
        .args(["-f", "WAVE", "-d", &format!("LEI16@{RATE}")])
        .arg(path)
        .arg(&wav)
        .output()
        .context("macOS's audio converter did not start")?;
    let bytes = std::fs::read(&wav);
    let _ = std::fs::remove_file(&wav);
    ensure!(output.status.success(), "macOS could not decode this file");
    read_wav(&bytes?)
}

fn read_wav(bytes: &[u8]) -> Result<Audio> {
    let u32_at = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    let mut channels = 0;
    // Chunks start after the 12-byte RIFF header, each with a 4-letter name and a size.
    let mut at = 12;
    while let (Some(name), Some(size)) = (bytes.get(at..at + 4), u32_at(at + 4)) {
        let body = at + 8;
        if name == b"fmt " {
            channels = usize::from(bytes[body + 2]);
        }
        if name == b"data" && channels > 0 {
            let end = bytes.len().min(body.saturating_add(size as usize));
            let sample = |b: &[u8]| i16::from_le_bytes([b[0], b[1]]);
            let frames = bytes[body..end]
                .chunks_exact(2 * channels)
                .map(|f| [sample(f), sample(&f[if channels > 1 { 2 } else { 0 }..])])
                .collect::<Vec<_>>();
            ensure!(!frames.is_empty(), "This file has no sound in it");
            return Ok(Audio { frames });
        }
        at = body + size as usize + size as usize % 2;
    }
    bail!("The decoded audio could not be read")
}

#[derive(Default)]
pub struct Tags {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub bpm: Option<f64>,
    pub genre: Option<String>,
    pub cover: Option<Vec<u8>>,
}

pub fn read_tags(path: &Path) -> Tags {
    let Ok(file) = lofty::read_from_path(path) else { return Tags::default() };
    let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) else { return Tags::default() };
    let filled = |text: Option<String>| text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
    let pictures = tag.pictures();
    let front = pictures.iter().find(|p| p.pic_type() == PictureType::CoverFront);
    Tags {
        title: filled(tag.title().map(Into::into)),
        artist: filled(tag.artist().map(Into::into)),
        bpm: [ItemKey::Bpm, ItemKey::IntegerBpm]
            .iter()
            .find_map(|k| tag.get_string(k)?.trim().parse::<f64>().ok())
            .filter(|b| (40. ..=250.).contains(b)),
        genre: filled(tag.genre().map(Into::into)),
        cover: front.or(pictures.first()).map(|p| p.data().to_vec()),
    }
}

/// Splits "Artist - Title.mp3", for files without tags.
pub fn name_from_file(path: &Path) -> (String, String) {
    let stem = path.file_stem().map(|s| s.to_string_lossy().trim().to_owned()).unwrap_or_default();
    match stem.split_once(" - ") {
        Some((artist, title)) => (title.trim().to_owned(), artist.trim().to_owned()),
        None => (stem, String::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_mono_and_stereo() {
        let wav = |channels: u8, data: &[i16]| {
            let mut b = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0".to_vec();
            b.extend([channels, 0]);
            b.extend([0; 12]);
            b.extend(b"data");
            b.extend((data.len() as u32 * 2).to_le_bytes());
            data.iter().for_each(|s| b.extend(s.to_le_bytes()));
            b
        };
        assert_eq!(read_wav(&wav(1, &[1, -2])).unwrap().frames, [[1, 1], [-2, -2]]);
        assert_eq!(read_wav(&wav(2, &[1, -2, 3, 4])).unwrap().frames, [[1, -2], [3, 4]]);
        assert!(read_wav(b"nonsense").is_err());
    }

    #[test]
    fn names_a_file_without_tags() {
        let name = |file: &str| name_from_file(Path::new(file));
        assert_eq!(
            name("a/DJ Snake - Propaganda (Remix).mp3"),
            ("Propaganda (Remix)".into(), "DJ Snake".into())
        );
        assert_eq!(name("Untitled.mp3"), ("Untitled".into(), String::new()));
    }
}
