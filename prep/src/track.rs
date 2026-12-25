//! A track in the collection, with the parts the user has marked on it.
use crate::grid::{BARS_PER_PHRASE, Bars, Grid};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Rest,
    Build,
    Section,
}

impl Part {
    pub const ALL: [Self; 3] = [Self::Rest, Self::Build, Self::Section];

    pub fn name(self) -> &'static str {
        match self {
            Self::Rest => "Rest loop",
            Self::Build => "Build-up",
            Self::Section => "Drop section",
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
        (self.grid.bar_of(self.duration) + 1e-6).floor() as i32
    }

    pub fn status(&self) -> Status {
        if self.drops.iter().all(Drop::is_empty) {
            return Status::Unmarked;
        }
        let last = self.last_bar();
        for (i, drop) in self.drops.iter().enumerate() {
            let missing: Vec<&str> = Part::ALL
                .iter()
                .filter(|p| drop.range(**p).is_none())
                .map(|p| match p {
                    Part::Rest => "rest loop",
                    Part::Build => "build-up",
                    Part::Section => "drop section",
                })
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
        if self.parts == Parts::Suggested { Status::Suggested } else { Status::Ready }
    }

    /// Replaces the parts with ones found in the audio.
    pub fn suggest(&mut self, drops: Vec<Drop>) {
        self.parts = if drops.is_empty() { Parts::Checked } else { Parts::Suggested };
        self.drops = drops;
    }

    /// Puts a part of a drop somewhere, kept inside the track. Loops are whole phrases.
    pub fn set_part(&mut self, drop: usize, part: Part, (from, to): Bars) {
        let last = self.last_bar();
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
        let Some(d) = self.drops.get_mut(drop) else { return };
        match part {
            Part::Rest => d.rest = None,
            Part::Build => d.build = None,
            Part::Section => d.section = None,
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

    #[test]
    fn suggested_parts_are_not_ready_until_checked() {
        let mut t = track();
        let drops = t.drops.clone();
        t.suggest(drops);
        assert_eq!(t.status(), Status::Suggested);
        t.parts = Parts::Checked;
        assert_eq!(t.status(), Status::Ready);
        t.suggest(Vec::new());
        assert_eq!(t.status(), Status::Unmarked);
        // Collections saved before parts were suggested have no such field.
        let mut old = serde_json::to_value(track()).unwrap();
        old.as_object_mut().unwrap().remove("parts");
        let old: Track = serde_json::from_value(old).unwrap();
        assert_eq!((old.parts, old.status()), (Parts::New, Status::Ready));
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
        t.set_grid(t.grid.with_change(60., 100.));
        assert!((at(&t) - 90.).abs() < 1.3);
    }

    #[test]
    fn formats_times() {
        assert_eq!(clock(65.29, true), "1:05.2");
        assert_eq!(clock(225.9, false), "3:45");
    }
}
