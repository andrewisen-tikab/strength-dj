//! Beatgrids and the lead-in. The Player does the same sums in `player/src/lead-in.ts`, and both are
//! checked against `shared/lead-in.json`.
use serde::{Deserialize, Serialize};

pub const BARS_PER_PHRASE: i32 = 4;
pub const BEATS_PER_BAR: i32 = 4;

/// From this bar on, which starts `at` seconds into the audio, the track runs at `bpm`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tempo {
    pub bar: i32,
    pub at: f64,
    pub bpm: f64,
}

impl Tempo {
    pub fn bar_sec(&self) -> f64 {
        f64::from(BEATS_PER_BAR) * 60. / self.bpm
    }
}

/// Where a part starts and ends, in bars.
pub type Bars = (i32, i32);

/// The beats and bars of a track. There is always at least one tempo, and the first is at bar 0.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Grid(Vec<Tempo>);

/// Rounding can put a moment on a line a hair before or after it.
const HAIR: f64 = 1e-6;
/// The least time between two tempo changes, in seconds.
const GAP: f64 = 0.1;

impl Grid {
    pub fn steady(bpm: f64, first_beat: f64) -> Self {
        let bar = Tempo { bar: 0, at: 0., bpm }.bar_sec();
        let at = if first_beat < 0. { first_beat.rem_euclid(bar) } else { first_beat };
        Self(vec![Tempo { bar: 0, at, bpm }]).settled()
    }

    pub fn from_tempos(tempos: Vec<Tempo>) -> Option<Self> {
        let in_order = tempos.windows(2).all(|w| w[0].bar < w[1].bar && w[0].at < w[1].at);
        let starts = tempos.first().is_some_and(|t| t.bar == 0 && t.at >= 0.);
        let sane = tempos.iter().all(|t| (40. ..=250.).contains(&t.bpm) && t.at.is_finite());
        (starts && in_order && sane).then_some(Self(tempos))
    }

    pub fn tempos(&self) -> &[Tempo] {
        &self.0
    }

    fn index_at_bar(&self, bar: f64) -> usize {
        self.0.iter().rposition(|t| f64::from(t.bar) <= bar).unwrap_or(0)
    }

    pub fn index_at(&self, sec: f64) -> usize {
        self.0.iter().rposition(|t| t.at <= sec + HAIR).unwrap_or(0)
    }

    pub fn tempo_at(&self, sec: f64) -> Tempo {
        self.0[self.index_at(sec)]
    }

    /// Where a bar starts, in seconds. Fractions of a bar work too.
    pub fn at(&self, bar: f64) -> f64 {
        let t = self.0[self.index_at_bar(bar)];
        t.at + (bar - f64::from(t.bar)) * t.bar_sec()
    }

    pub fn bar(&self, bar: i32) -> f64 {
        self.at(f64::from(bar))
    }

    /// The bar at a moment, counting the part of it that has passed.
    pub fn bar_of(&self, sec: f64) -> f64 {
        let i = self.0.iter().rposition(|t| t.at <= sec).unwrap_or(0);
        let t = self.0[i];
        let bar = f64::from(t.bar) + (sec - t.at) / t.bar_sec();
        // A tempo change can come a little later than the bars before it add up to.
        self.0.get(i + 1).map_or(bar, |next| bar.min(f64::from(next.bar)))
    }

    pub fn nearest_bar(&self, sec: f64) -> i32 {
        self.bar_of(sec).round() as i32
    }

    pub fn lasts(&self, (from, to): Bars) -> f64 {
        self.bar(to) - self.bar(from)
    }

    /// The first bar line at or after a moment.
    pub fn next_bar(&self, sec: f64) -> f64 {
        self.at(line_from(self.bar_of(sec), 1, 0)).max(sec)
    }

    /// The slowest and fastest tempo, such as "128" or "93–128".
    pub fn text(&self) -> String {
        let bpm = || self.0.iter().map(|t| t.bpm);
        let (low, high) = (bpm().fold(f64::MAX, f64::min), bpm().fold(0., f64::max));
        if (high - low) < 0.5 { bpm_text(self.0[0].bpm) } else { format!("{low:.0}–{high:.0}") }
    }

    /// Moves every line by some seconds.
    pub fn shifted(&self, by: f64) -> Self {
        let mut tempos = self.0.clone();
        for t in &mut tempos {
            t.at += by;
        }
        Self(tempos).settled()
    }

    /// Moves the lines from one tempo change on, up to the next, without touching the others.
    pub fn shifted_from(&self, index: usize, by: f64) -> Self {
        let mut tempos = self.0.clone();
        if index == 0 {
            tempos[0].at += by;
        } else {
            let before = tempos[index - 1];
            let last = tempos.get(index + 1).map_or(f64::MAX, |t| t.at);
            tempos[index].at = (tempos[index].at + by).min(last - GAP).max(before.at + GAP);
        }
        Self(tempos).settled()
    }

    /// Changes one tempo, turning around a moment that stays where it is in the music.
    pub fn with_bpm(&self, index: usize, bpm: f64, keep: f64) -> Self {
        let mut tempos = self.0.clone();
        let old = tempos[index];
        if index == 0 && tempos.len() == 1 {
            // Keep the nearest bar line to that moment, so that only the lines around it spread out.
            let line = self.at(self.bar_of(keep).round());
            return Self::steady(bpm, line);
        }
        tempos[index].bpm = bpm;
        if index == 0 {
            // Lines up with the tempo change that follows, which is known to start a bar.
            let next = tempos[1].at;
            tempos[0].at = next.rem_euclid(Tempo { bpm, ..old }.bar_sec());
        }
        Self(tempos).settled()
    }

    /// Starts a new tempo at a moment, which becomes the first beat of a bar.
    pub fn with_change(&self, at: f64, bpm: f64) -> Self {
        let mut tempos = self.0.clone();
        tempos.retain(|t| t.bar == 0 || (t.at - at).abs() > 0.5);
        if at - tempos[0].at < 0.5 {
            tempos[0] = Tempo { bar: 0, at: at.max(0.), bpm };
        } else {
            tempos.push(Tempo { bar: 0, at, bpm });
            tempos.sort_by(|a, b| a.at.total_cmp(&b.at));
        }
        Self(tempos).settled()
    }

    pub fn without(&self, index: usize) -> Self {
        let mut tempos = self.0.clone();
        if index > 0 && index < tempos.len() {
            tempos.remove(index);
        }
        Self(tempos).settled()
    }

    /// Numbers the bars again after the times or tempos have changed. Every edit ends here, so this is
    /// what keeps a grid one that `from_tempos` takes back.
    fn settled(mut self) -> Self {
        loop {
            let first = self.0[0];
            // Bar 0 starts at the first whole bar in the audio.
            // A few milliseconds before the audio starts still counts as its start.
            let bars = ((first.at + 0.005) / first.bar_sec()).floor();
            let at = (first.at - bars * first.bar_sec()).max(0.);
            self.0[0] = Tempo { bar: 0, at, ..first };
            match self.0.get(1) {
                Some(next) if next.at - at < GAP - HAIR => {
                    if next.at >= GAP {
                        // No whole bar fits before the change, so it starts with a short one.
                        self.0[0].at = 0.;
                        break;
                    }
                    // Nothing is left of the first tempo.
                    self.0.remove(0);
                }
                _ => break,
            }
        }
        self.0.dedup_by(|t, before| t.at - before.at < GAP - HAIR);
        for i in 1..self.0.len() {
            let before = self.0[i - 1];
            // Where songs are cut together, the last bar can come out a little short or long.
            let bars = ((self.0[i].at - before.at) / before.bar_sec()).round().max(1.);
            self.0[i].bar = before.bar + bars as i32;
        }
        self
    }
}

/// "128" or "116.79".
pub fn bpm_text(bpm: f64) -> String {
    let text = format!("{bpm:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// The first line at or after a bar, when lines are `every` bars apart and one falls on `origin`.
fn line_from(bar: f64, every: i32, origin: i32) -> f64 {
    let (every, origin) = (f64::from(every), f64::from(origin));
    origin + ((bar - origin) / every - HAIR).ceil() * every
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    /// Seconds until the build-up starts.
    pub join: f64,
    /// Seconds until the drop.
    pub drop: f64,
    /// Bars of the build-up left out, when all of it would make the lead-in longer than needed.
    pub skip: i32,
}

/// Too close to a phrase line to schedule a join on it.
const TOO_SOON: f64 = 0.15;

/// Rests on in whole phrases until the lead-in lasts at least `least` seconds, and then goes into the
/// build-up. `position` is in seconds in the track. Phrases count from the start of the rest loop,
/// which starts over at its end if `looping`. A build-up that is longer than needed is entered
/// partway, though never too late.
pub fn plan_lead_in(
    grid: &Grid,
    rest: Bars,
    build: Bars,
    position: f64,
    least: f64,
    looping: bool,
) -> Plan {
    let mut line = line_from(grid.bar_of(position), BARS_PER_PHRASE, rest.0) as i32;
    let mut join = (grid.bar(line) - position).max(0.);
    if join < TOO_SOON {
        if looping && line >= rest.1 {
            line = rest.0;
        }
        join += grid.lasts((line, line + BARS_PER_PHRASE));
        line += BARS_PER_PHRASE;
    }
    let enough = |join: f64, from: i32| join + grid.lasts((from, build.1)) >= least - HAIR;
    let mut from = build.0;
    if enough(join, from) {
        // Whole phrases before the drop, so that the build-up still starts on a phrase line.
        let mut later = line_from(f64::from(build.0), BARS_PER_PHRASE, build.1) as i32;
        while later < build.1 && enough(join, later) {
            from = later;
            later += BARS_PER_PHRASE;
        }
    }
    while !enough(join, from) {
        if line >= rest.1 {
            line = rest.0;
        }
        join += grid.lasts((line, line + BARS_PER_PHRASE));
        line += BARS_PER_PHRASE;
    }
    Plan { join, drop: join + grid.lasts((from, build.1)), skip: from - build.0 }
}

/// Seconds to fade from one track to the next.
pub const CROSSFADE: f64 = 4.;

/// Where a track starts, and how many seconds it fades in for. It comes in over the last bars of the
/// intro, so that the first verse begins just as the track before it is gone. Without an intro ahead
/// of the rest loop, it starts in the rest loop.
pub fn entry(grid: &Grid, intro: Option<i32>, rest: i32) -> (f64, f64) {
    let Some(verse) = intro.filter(|bar| *bar <= rest) else { return (grid.bar(rest), CROSSFADE) };
    let mut from = verse;
    while from > 0 && grid.lasts((from, verse)) < CROSSFADE - HAIR {
        from -= 1;
    }
    (grid.bar(from), grid.lasts((from, verse)).max(CROSSFADE))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Deserialize)]
    struct Shared {
        tracks: HashMap<String, Vec<Tempo>>,
        bars: Vec<BarCase>,
        plans: Vec<PlanCase>,
        entries: Vec<EntryCase>,
    }
    #[derive(Deserialize)]
    struct EntryCase {
        name: String,
        track: String,
        intro: Option<i32>,
        rest: i32,
        at: f64,
        fade: f64,
    }
    #[derive(Deserialize)]
    struct BarCase {
        track: String,
        bar: i32,
        at: f64,
    }
    #[derive(Deserialize)]
    struct PlanCase {
        name: String,
        track: String,
        rest: Bars,
        build: Bars,
        position: f64,
        least: f64,
        looping: bool,
        join: f64,
        drop: f64,
        skip: i32,
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    /// What loading a collection asks of a grid.
    fn loads(grid: &Grid) -> bool {
        Grid::from_tempos(grid.tempos().to_vec()).is_some()
    }

    #[test]
    fn keeps_a_change_in_the_first_bar_when_the_tempo_before_it_is_halved() {
        // At half the tempo, no whole bar fits before the change.
        let grid = Grid::steady(128., 0.).with_change(1.875, 128.).with_bpm(0, 64., 0.);
        assert!(loads(&grid), "{grid:?}");
        let tempos = grid.tempos();
        assert_eq!(tempos.len(), 2);
        assert!(close(tempos[0].at, 0.) && close(tempos[0].bpm, 64.));
        assert!(close(tempos[1].at, 1.875) && tempos[1].bar == 1);
    }

    #[test]
    fn any_edits_give_a_grid_that_loads_again() {
        let mut seed = 1u32;
        let mut random = |below: f64| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            f64::from(seed) / f64::from(u32::MAX) * below
        };
        for _ in 0..20_000 {
            let mut grid = Grid::steady(40. + random(210.), random(5.));
            for _ in 0..12 {
                let before = grid.clone();
                let index = random(grid.tempos().len() as f64 - 1e-3) as usize;
                // Short songs, so that the changes get in each other's way.
                let (at, bpm) = (random(12.), 40. + random(210.));
                let edit = random(5.) as usize;
                grid = match edit {
                    0 => grid.with_bpm(index, bpm, at),
                    1 | 2 => grid.with_change(at, bpm),
                    3 => grid.shifted_from(index, random(8.) - 4.),
                    _ if random(1.) < 0.3 => grid.without(index),
                    _ => grid.shifted(random(8.) - 4.),
                };
                assert!(
                    loads(&grid),
                    "edit {edit} of {index} at {at} to {bpm}: {before:?} {grid:?}"
                );
            }
        }
    }

    #[test]
    fn matches_the_player() {
        let shared: Shared =
            serde_json::from_str(include_str!("../../shared/lead-in.json")).unwrap();
        let grid = |name: &str| Grid::from_tempos(shared.tracks[name].clone()).unwrap();
        for case in &shared.bars {
            let grid = grid(&case.track);
            assert!(close(grid.bar(case.bar), case.at), "{} bar {}", case.track, case.bar);
            assert!(close(grid.bar_of(case.at), f64::from(case.bar)));
        }
        for c in &shared.plans {
            let plan =
                plan_lead_in(&grid(&c.track), c.rest, c.build, c.position, c.least, c.looping);
            assert!(close(plan.join, c.join), "{}: {plan:?}", c.name);
            assert!(close(plan.drop, c.drop), "{}: {plan:?}", c.name);
            assert_eq!(plan.skip, c.skip, "{}", c.name);
        }
        for c in &shared.entries {
            let (at, fade) = entry(&grid(&c.track), c.intro, c.rest);
            assert!(close(at, c.at) && close(fade, c.fade), "{}: {at} {fade}", c.name);
        }
    }

    #[test]
    fn a_change_starts_a_bar_and_renumbers_the_rest() {
        let grid = Grid::steady(120., 0.5).with_change(32.5, 96.).with_change(72.5, 160.);
        let bars: Vec<_> = grid.tempos().iter().map(|t| (t.bar, t.at, t.bpm)).collect();
        assert_eq!(bars, [(0, 0.5, 120.), (16, 32.5, 96.), (32, 72.5, 160.)]);
        assert_eq!(grid.text(), "96–160");
        assert_eq!(grid.without(1).tempos()[1].bar, 36);
        assert_eq!(grid.without(0), grid);
    }

    #[test]
    fn nudging_one_tempo_leaves_the_others() {
        let grid = Grid::steady(120., 0.5).with_change(32.5, 96.).with_change(72.5, 160.);
        let moved = grid.shifted_from(1, 0.01);
        assert!(close(moved.tempos()[1].at, 32.51));
        assert_eq!(moved.tempos()[0], grid.tempos()[0]);
        assert_eq!(moved.tempos()[2], grid.tempos()[2]);
    }

    #[test]
    fn moving_the_grid_past_the_start_adds_a_bar() {
        let grid = Grid::steady(120., 0.1);
        assert!(close(grid.shifted(-0.2).tempos()[0].at, 1.9));
        assert!(close(grid.shifted(1.95).tempos()[0].at, 0.05));
    }

    #[test]
    fn a_new_tempo_keeps_the_line_nearest_the_playhead() {
        let grid = Grid::steady(120., 0.5);
        let at = 60.6;
        let line = grid.at(grid.bar_of(at).round());
        let faster = grid.with_bpm(0, 121.3, at);
        let bar = faster.bar_of(line);
        assert!((bar - bar.round()).abs() < 1e-6);
    }
}
