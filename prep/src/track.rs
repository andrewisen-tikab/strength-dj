//! A track in the collection, with the parts the user has marked on it.
use crate::{
    grid::{BARS_PER_PHRASE, Bars, Grid, entry},
    parts::{Found, VERSION},
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Intro,
    Rest,
    Build,
    Section,
    Outro,
}

impl Part {
    /// What every drop has of its own.
    pub const ALL: [Self; 3] = [Self::Rest, Self::Build, Self::Section];
    /// What a track has once.
    pub const ENDS: [Self; 2] = [Self::Intro, Self::Outro];

    pub fn is_end(self) -> bool {
        Self::ENDS.contains(&self)
    }

    /// Whether its start and its end can be moved. The others follow from something else.
    pub fn moves(self) -> (bool, bool) {
        match self {
            Self::Intro => (false, true),
            Self::Rest | Self::Section => (true, true),
            Self::Build | Self::Outro => (true, false),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Intro => "Intro",
            Self::Outro => "Outro",
            Self::Rest => "Rest loop",
            Self::Build => "Build-up",
            Self::Section => "Drop section",
        }
    }
}

/// The kind of music, which decides how a track's parts are found. See `parts::suggest`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Genre {
    #[default]
    Edm,
    Pop,
    Rock,
    HipHop,
}

impl Genre {
    pub const ALL: [Self; 4] = [Self::Edm, Self::Pop, Self::Rock, Self::HipHop];

    pub fn name(self) -> &'static str {
        match self {
            Self::Edm => "EDM",
            Self::Pop => "Pop",
            Self::Rock => "Rock",
            Self::HipHop => "HipHop",
        }
    }

    /// The genre a file is sorted under or else tagged with. The rest is EDM.
    pub fn of(path: &Path, tag: Option<&str>) -> Self {
        let folders = path.ancestors().skip(1).filter_map(|p| p.file_name()?.to_str());
        folders.chain(tag).find_map(Self::from_name).unwrap_or_default()
    }

    fn from_name(tag: &str) -> Option<Self> {
        let plain: String =
            tag.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        match plain.as_str() {
            "edm" => Some(Self::Edm),
            "pop" => Some(Self::Pop),
            "rock" => Some(Self::Rock),
            "hiphop" | "rap" | "hiphoprap" | "raphiphop" => Some(Self::HipHop),
            _ => None,
        }
    }
}

/// One drop and what leads to it. Any part can still be missing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Drop {
    pub rest: Option<Bars>,
    /// The bar the build-up starts at. It always ends where the drop section starts.
    pub build: Option<i32>,
    pub section: Option<Bars>,
}

impl Drop {
    pub fn range(&self, part: Part) -> Option<Bars> {
        match part {
            Part::Rest => self.rest,
            Part::Build => Some((self.build?, self.section?.0)).filter(|(a, z)| a < z),
            Part::Section => self.section,
            Part::Intro | Part::Outro => None,
        }
    }

    pub fn is_complete(&self) -> bool {
        Part::ALL.iter().all(|p| self.range(*p).is_some())
    }

    fn is_empty(&self) -> bool {
        self.rest.is_none() && self.build.is_none() && self.section.is_none()
    }

    fn order(&self) -> i32 {
        self.section.map(|s| s.0).or(self.build).or(self.rest.map(|r| r.1)).unwrap_or(i32::MAX)
    }
}

/// The parts around the song itself, which are for mixing. A track can be without either.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ends {
    /// The bar where the intro ends and the first verse starts.
    pub intro: Option<i32>,
    /// The bar where the outro starts, after the last drop.
    pub outro: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: u32,
    /// The user's own file, which stays where it is.
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    /// Seconds.
    pub duration: f64,
    pub grid: Grid,
    /// In the order they come in the track.
    pub drops: Vec<Drop>,
    /// The cover's main colour, such as "#2b4a5e".
    pub color: String,
    /// The user has looked at the suggested beatgrid, or changed it.
    #[serde(default)]
    pub grid_checked: bool,
    #[serde(default)]
    pub parts: Parts,
    /// Nothing until they have been looked for.
    #[serde(default)]
    pub ends: Option<Ends>,
    /// Tracks from before there were genres are all EDM.
    #[serde(default)]
    pub genre: Genre,
    /// Which `parts::VERSION` has looked for its parts.
    #[serde(default)]
    pub looked: u32,
    /// The file when it was last listened to, to notice that it was replaced.
    #[serde(default)]
    pub seen: Option<Seen>,
}

/// What tells one file from another without reading it: its size, and when it was changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    size: u64,
    changed: u64,
}

impl Seen {
    pub fn at(path: &std::path::Path) -> Option<Self> {
        let file = std::fs::metadata(path).ok()?;
        let since = file.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
        Some(Self { size: file.len(), changed: since.as_millis() as u64 })
    }
}

/// Where a track's parts come from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Parts {
    /// Nobody has looked for parts yet.
    #[default]
    New,
    /// Found in the audio, and not yet checked by the user.
    Suggested,
    /// Placed or checked by the user.
    Checked,
}

/// Whether a track can go to the Player, and what is missing if not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Ready,
    Unmarked,
    /// All there, but the user has not listened to them.
    Suggested,
    Unfinished(String),
}

impl Status {
    pub fn is_ready(&self) -> bool {
        *self == Self::Ready
    }

    pub fn text(&self) -> String {
        match self {
            Self::Ready => "Ready".into(),
            Self::Unmarked => "No parts marked".into(),
            Self::Suggested => "Check the parts".into(),
            Self::Unfinished(what) => what.clone(),
        }
    }
}

impl Track {
    pub fn last_bar(&self) -> i32 {
        let mut last = (self.grid.bar_of(self.duration) + 1e-6).floor() as i32;
        // A tempo change can come after the end, and then its bar is not in the track.
        while last > 0 && self.grid.bar(last) > self.duration + 0.005 {
            last -= 1;
        }
        last
    }

    /// Whether another file is where the track's file was, or only its tags have changed.
    pub fn is_replaced(&self) -> bool {
        self.seen.is_some() && Seen::at(&self.path).is_some_and(|now| Some(now) != self.seen)
    }

    /// Takes over another recording. The marks stay, but have to be checked before it is exported.
    pub fn replaced(&mut self, duration: f64) {
        self.duration = duration;
        self.grid_checked = false;
        self.parts = if self.drops.is_empty() { Parts::New } else { Parts::Suggested };
    }

    /// Where a part is, for one of the drops or for the whole track.
    pub fn range(&self, drop: usize, part: Part) -> Option<Bars> {
        match part {
            Part::Intro => Some((0, self.ends?.intro?)),
            Part::Outro => Some((self.ends?.outro?, self.last_bar())).filter(|(a, z)| a < z),
            _ => self.drops.get(drop)?.range(part),
        }
    }

    /// Where the Player starts the track, and how long it takes to fade in, in seconds.
    pub fn entry(&self) -> Option<(f64, f64)> {
        let rest = self.drops.first()?.rest?;
        Some(entry(&self.grid, self.ends.and_then(|e| e.intro), rest.0))
    }

    pub fn status(&self) -> Status {
        if self.drops.iter().all(Drop::is_empty) {
            return Status::Unmarked;
        }
        let last = self.last_bar();
        for (i, drop) in self.drops.iter().enumerate() {
            let missing: Vec<String> = Part::ALL
                .iter()
                .filter(|p| drop.range(**p).is_none())
                .map(|p| p.name().to_lowercase())
                .collect();
            let list = match missing.as_slice() {
                [] => None,
                [one] => Some(format!("a {one}")),
                [first, second] => Some(format!("a {first} and {second}")),
                _ => Some("its parts".into()),
            };
            let who = |text: String| {
                if self.drops.len() > 1 {
                    format!("Drop {} needs {text}", i + 1)
                } else {
                    format!("Needs {text}")
                }
            };
            if let Some(list) = list {
                return Status::Unfinished(who(list));
            }
            if Part::ALL.iter().filter_map(|p| drop.range(*p)).any(|r| r.1 > last) {
                return Status::Unfinished(who("to fit in the track".into()));
            }
        }
        if self.drops.windows(2).any(|w| w[0].order() == w[1].order()) {
            return Status::Unfinished("Two drops start together".into());
        }
        if self.drops.windows(2).any(|w| w[0].order() > w[1].order()) {
            return Status::Unfinished("Drops are out of order".into());
        }
        if self.parts == Parts::Suggested { Status::Suggested } else { Status::Ready }
    }

    /// Replaces the parts with ones found in the audio.
    pub fn suggest(&mut self, Found { drops, ends }: Found) {
        self.ends = Some(ends);
        self.parts = if drops.is_empty() { Parts::Checked } else { Parts::Suggested };
        self.drops = drops;
        self.looked = VERSION;
    }

    /// Adds the drops that were missed when the track was looked at before. The ones it has stay as
    /// they are, since the user may have moved them. Says whether there were any.
    pub fn suggest_more(&mut self, Found { drops, ends }: Found) -> bool {
        self.looked = VERSION;
        let free = |new: &Drop| {
            let Some((from, to)) = new.section else { return false };
            self.drops.iter().filter_map(|d| d.section).all(|(a, z)| to <= a || z <= from)
        };
        let more: Vec<Drop> = drops.into_iter().filter(free).collect();
        if more.is_empty() {
            return false;
        }
        self.drops.extend(more);
        self.sort_drops(0);
        // What was taken for the outro may turn out to have a drop in it.
        let last = self.drops.iter().filter_map(|d| d.section).map(|s| s.1).max();
        if let Some(own) = self.ends.as_mut().filter(|e| e.outro < last) {
            own.outro = ends.outro.filter(|o| Some(*o) >= last);
        }
        true
    }

    /// Parts suggested for the old genre mean nothing in the new one, so they go, and can be looked
    /// for again. What the user has checked or placed stays.
    pub fn set_genre(&mut self, genre: Genre) {
        if genre == self.genre {
            return;
        }
        self.genre = genre;
        if self.parts != Parts::Checked || self.drops.is_empty() {
            self.drops.clear();
            self.ends = None;
            self.parts = Parts::New;
        }
    }

    /// Puts a part of a drop somewhere, kept inside the track. Loops are whole phrases.
    pub fn set_part(&mut self, drop: usize, part: Part, (from, to): Bars) {
        let last = self.last_bar();
        if part.is_end() {
            let ends = self.ends.get_or_insert_default();
            if part == Part::Intro {
                ends.intro = Some(to.clamp(1, last.max(1)));
            } else {
                ends.outro = Some(from.clamp(0, (last - 1).max(0)));
            }
            return;
        }
        let Some(d) = self.drops.get_mut(drop) else { return };
        if part == Part::Build {
            let end = d.section.map_or(last, |s| s.0);
            d.build = Some(from.clamp(0, (end - 1).max(0)));
            return;
        }
        let longest = (last / BARS_PER_PHRASE).max(1) * BARS_PER_PHRASE;
        let phrases = (f64::from(to - from) / f64::from(BARS_PER_PHRASE)).round() as i32;
        let length = (phrases.max(1) * BARS_PER_PHRASE).min(longest);
        let from = from.clamp(0, (last - length).max(0));
        let range = Some((from, from + length));
        match part {
            Part::Rest => d.rest = range,
            _ => {
                d.section = range;
                // A build-up that no longer leads there has to be marked again.
                d.build = d.build.filter(|b| *b < from);
            }
        }
    }

    pub fn clear_part(&mut self, drop: usize, part: Part) {
        if part.is_end() {
            let ends = self.ends.get_or_insert_default();
            if part == Part::Intro {
                ends.intro = None
            } else {
                ends.outro = None
            }
            return;
        }
        let Some(d) = self.drops.get_mut(drop) else { return };
        match part {
            Part::Rest => d.rest = None,
            Part::Build => d.build = None,
            _ => d.section = None,
        }
    }

    /// Adds a drop that shares the last one's rest loop, and returns where it ended up.
    pub fn add_drop(&mut self) -> usize {
        let rest = self.drops.last().and_then(|d| d.rest);
        self.drops.push(Drop { rest, ..Drop::default() });
        self.drops.len() - 1
    }

    pub fn remove_drop(&mut self, drop: usize) {
        if drop < self.drops.len() {
            self.drops.remove(drop);
        }
    }

    /// Sorts the drops, and returns where the one at `keep` went.
    pub fn sort_drops(&mut self, keep: usize) -> usize {
        let mut order: Vec<usize> = (0..self.drops.len()).collect();
        order.sort_by_key(|i| self.drops[*i].order());
        self.drops = order.iter().map(|i| self.drops[*i]).collect();
        order.iter().position(|i| *i == keep).unwrap_or(0)
    }

    /// Changes the beatgrid and keeps every mark on the same music.
    pub fn set_grid(&mut self, grid: Grid) {
        let old = std::mem::replace(&mut self.grid, grid);
        self.grid_checked = true;
        let moved = |bar: i32| self.grid.nearest_bar(old.bar(bar)).max(0);
        let before = self.drops.clone();
        let marks: Vec<[Option<Bars>; 2]> = before
            .iter()
            .map(|d| [d.rest, d.section].map(|r| r.map(|(a, z)| (moved(a), moved(z)))))
            .collect();
        let ends = self.ends.map(|e| [e.intro, e.outro].map(|bar| bar.map(moved)));
        let builds: Vec<Option<i32>> = before.iter().map(|d| d.build.map(moved)).collect();
        for (i, ([rest, section], build)) in marks.into_iter().zip(builds).enumerate() {
            self.drops[i].build = None;
            if let Some(range) = rest {
                self.set_part(i, Part::Rest, range);
            }
            if let Some(range) = section {
                self.set_part(i, Part::Section, range);
            }
            if let Some(bar) = build {
                self.set_part(i, Part::Build, (bar, bar));
            }
        }
        for (part, bar) in Part::ENDS.into_iter().zip(ends.into_iter().flatten()) {
            if let Some(bar) = bar {
                self.set_part(0, part, (bar, bar));
            }
        }
        // Drops that were close can come in another order now. One that isn't done stays the last.
        if self.drops.iter().all(Drop::is_complete) {
            self.sort_drops(0);
        }
    }
}

/// "3:45", or "3:45.2" with tenths.
pub fn clock(seconds: f64, tenths: bool) -> String {
    let seconds = seconds.max(0.);
    if tenths {
        let all = (seconds * 10.).floor() as u64;
        format!("{}:{:02}.{}", all / 600, all / 10 % 60, all % 10)
    } else {
        let all = seconds.floor() as u64;
        format!("{}:{:02}", all / 60, all % 60)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn track() -> Track {
        Track {
            id: 0,
            path: "song.mp3".into(),
            title: "Song".into(),
            artist: "Someone".into(),
            duration: 240.,
            grid: Grid::steady(128., 0.),
            drops: vec![Drop { rest: Some((8, 24)), build: Some(40), section: Some((48, 64)) }],
            color: "#2b4a5e".into(),
            grid_checked: false,
            parts: Parts::Checked,
            ends: Some(Ends { intro: Some(8), outro: Some(80) }),
            genre: Genre::Edm,
            looked: 0,
            seen: None,
        }
    }

    #[test]
    fn says_what_is_missing() {
        let mut t = track();
        assert_eq!(t.status(), Status::Ready);
        t.clear_part(0, Part::Build);
        assert_eq!(t.status().text(), "Needs a build-up");
        t.clear_part(0, Part::Section);
        assert_eq!(t.status().text(), "Needs a build-up and drop section");
        t = track();
        t.add_drop();
        assert_eq!(t.status().text(), "Drop 2 needs a build-up and drop section");
        t.drops.clear();
        assert_eq!(t.status(), Status::Unmarked);
    }

    /// Tracks as they are after all kinds of edits, whenever they say that they are ready.
    pub fn ready_after_edits(count: usize, mut each: impl FnMut(&Track)) {
        let mut last = 1u64;
        let mut random = |below: i32| {
            last = last.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963);
            (last >> 33) as i32 % below
        };
        for _ in 0..count {
            let mut t = track();
            t.duration += f64::from(random(200)) / 100.;
            // Starts with two drops that are done, the last of them somewhere near the end.
            let second = t.last_bar() - 8 - random(40);
            let section = Some((second, second + 4 + 4 * random(2)));
            t.drops.push(Drop { rest: Some((8, 24)), build: Some(second - 4), section });
            t.sort_drops(0);
            for _ in 0..12 {
                let drop = random(t.drops.len() as i32 + 1) as usize;
                let last = t.last_bar();
                // Often near the end, where a slower tempo pushes the drops together.
                let from = if random(2) == 0 { random(140) - 5 } else { last - random(24) };
                let bpm = f64::from(60 + random(130));
                let tempo = random(t.grid.tempos().len() as i32) as usize;
                match random(11) {
                    0 => t.set_grid(t.grid.with_bpm(tempo, bpm, 0.)),
                    1 => t.set_grid(Grid::steady(bpm, 0.)),
                    2 if t.drops.len() < 4 => _ = t.add_drop(),
                    3 | 4 => {
                        let end = if random(2) == 0 { t.duration - 3. } else { 0. };
                        let at = (end + f64::from(random(300)) / 100.).min(t.duration);
                        t.set_grid(t.grid.with_change(at, bpm));
                    }
                    5 | 6 => {
                        let last = t.grid.tempos().len() - 1;
                        t.set_grid(t.grid.shifted_from(last, f64::from(random(300)) / 100.));
                    }
                    7 => t.set_grid(t.grid.without(tempo)),
                    8 => t.set_part(0, Part::ENDS[random(2) as usize], (from, from)),
                    kind => {
                        let kind =
                            if kind == 9 { Part::Rest } else { Part::ALL[random(3) as usize] };
                        t.set_part(drop, kind, (from, from + 4 + random(20)));
                        t.sort_drops(0);
                    }
                }
                // No edit may leave them so, since nothing in the app puts them right by itself.
                assert_ne!(t.status().text(), "Drops are out of order", "{t:?}");
                if t.status() == Status::Ready {
                    each(&t);
                }
            }
        }
    }

    /// The most important of what the Player asks. `export.rs` has a test with the Player itself.
    #[test]
    fn whatever_is_edited_a_ready_track_fits_the_player() {
        let mut ready = 0;
        ready_after_edits(4000, |t| {
            ready += 1;
            let ends = |bar: i32| t.grid.bar(bar) <= t.duration + 0.01;
            for d in &t.drops {
                assert!(ends(d.rest.unwrap().1) && ends(d.section.unwrap().1), "{t:?}");
            }
            for part in Part::ENDS {
                assert!(t.range(0, part).is_none_or(|(_, z)| ends(z)), "{t:?}");
            }
            assert!(t.drops.is_sorted_by(|a, b| a.section < b.section), "{t:?}");
        });
        assert!(ready > 5000, "only {ready}");
    }

    #[test]
    fn suggested_parts_are_not_ready_until_checked() {
        let mut t = track();
        let drops = t.drops.clone();
        t.suggest(Found { drops, ends: Ends::default() });
        assert_eq!(t.status(), Status::Suggested);
        t.parts = Parts::Checked;
        assert_eq!(t.status(), Status::Ready);
        t.suggest(Found::default());
        assert_eq!(t.status(), Status::Unmarked);
        // Collections saved before parts were suggested have no such field.
        let mut old = serde_json::to_value(track()).unwrap();
        old.as_object_mut().unwrap().remove("parts");
        let old: Track = serde_json::from_value(old).unwrap();
        assert_eq!((old.parts, old.status()), (Parts::New, Status::Ready));
    }

    #[test]
    fn missed_drops_are_added_beside_the_ones_there_are() {
        let mut t = track();
        t.duration = 400.;
        t.drops[0].build = Some(39);
        let own = t.drops[0];
        let ends = t.ends.unwrap();
        let drop = |from: i32| Drop {
            rest: Some((from - 16, from - 8)),
            build: Some(from - 8),
            section: Some((from, from + 16)),
        };
        // The same drop found again, a little off, is not a new one.
        let found = |drops: &[Drop]| Found {
            drops: drops.to_vec(),
            ends: Ends { outro: Some(112), ..ends },
        };
        assert!(!t.suggest_more(found(&[drop(50)])));
        assert_eq!((t.drops.as_slice(), t.ends), ([own].as_slice(), Some(ends)));
        assert!(t.suggest_more(found(&[drop(50), drop(88)])));
        assert_eq!(t.drops, [own, drop(88)]);
        assert_eq!(t.ends, Some(Ends { outro: Some(112), ..ends }));
    }

    #[test]
    fn a_new_genre_only_clears_suggestions() {
        let mut t = track();
        t.set_genre(Genre::Rock);
        assert_eq!((t.drops.len(), t.status()), (1, Status::Ready));
        t.parts = Parts::Suggested;
        t.set_genre(Genre::Pop);
        assert_eq!((t.drops.len(), t.parts, t.ends), (0, Parts::New, None));
    }

    #[test]
    fn reads_genres() {
        let of = |path: &str, tag| Genre::of(Path::new(path), tag);
        assert_eq!(of("/music/a.mp3", Some("Hip-Hop/Rap")), Genre::HipHop);
        assert_eq!(of("/music/a.mp3", Some("Big Room")), Genre::Edm);
        // The user's own folders say more than a tag, and the closest one the most.
        assert_eq!(of("/music/Pop/Rock/Live/a.mp3", Some("EDM")), Genre::Rock);
        assert_eq!(of("/music/pop.mp3", None), Genre::Edm);
        assert_eq!(serde_json::to_string(&Genre::HipHop).unwrap(), "\"hiphop\"");
        let mut old = serde_json::to_value(track()).unwrap();
        old.as_object_mut().unwrap().remove("genre");
        assert_eq!(serde_json::from_value::<Track>(old).unwrap().genre, Genre::Edm);
    }

    #[test]
    fn parts_stay_inside_the_track_and_loops_are_whole_phrases() {
        let mut t = track();
        assert_eq!(t.last_bar(), 128);
        t.set_part(0, Part::Rest, (-3, 7));
        assert_eq!(t.drops[0].rest, Some((0, 12)));
        t.set_part(0, Part::Section, (126, 142));
        assert_eq!(t.drops[0].section, Some((112, 128)));
        t.set_part(0, Part::Build, (200, 0));
        assert_eq!(t.drops[0].build, Some(111));
        t.set_part(0, Part::Section, (32, 48));
        assert_eq!(t.drops[0].build, None);
    }

    #[test]
    fn the_intro_and_outro_belong_to_the_whole_track() {
        let mut t = track();
        assert_eq!(t.range(5, Part::Intro), Some((0, 8)));
        assert_eq!(t.range(0, Part::Outro), Some((80, 128)));
        t.set_part(0, Part::Intro, (0, 300));
        t.set_part(0, Part::Outro, (-4, 0));
        assert_eq!(t.ends, Some(Ends { intro: Some(128), outro: Some(0) }));
        t.clear_part(0, Part::Intro);
        assert_eq!(t.range(0, Part::Intro), None);
        assert_eq!(t.status(), Status::Ready);
    }

    #[test]
    fn drops_are_kept_in_order() {
        let mut t = track();
        let new = t.add_drop();
        t.set_part(new, Part::Section, (16, 32));
        assert_eq!(t.sort_drops(new), 0);
        assert_eq!(t.drops[1].section, Some((48, 64)));
    }

    #[test]
    fn marks_stay_on_the_music_when_the_grid_changes() {
        let mut t = track();
        let at = |t: &Track| t.grid.bar(t.drops[0].section.unwrap().0);
        assert_eq!(at(&t), 90.);
        t.set_grid(Grid::steady(64., 0.));
        assert_eq!(at(&t), 90.);
        assert_eq!(t.drops[0].section, Some((24, 32)));
        assert_eq!(t.drops[0].build, Some(20));
        assert_eq!(t.ends, Some(Ends { intro: Some(4), outro: Some(40) }));
        t.set_grid(t.grid.with_change(60., 100.));
        assert!((at(&t) - 90.).abs() < 1.3);
    }

    #[test]
    fn formats_times() {
        assert_eq!(clock(65.29, true), "1:05.2");
        assert_eq!(clock(225.9, false), "3:45");
    }
}
