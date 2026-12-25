//! Suggests a track's parts in the way that suits its genre. The user listens and corrects them.
//!
//! For EDM, that is from how loud each bar is. At a drop the bass comes back, after some bars without much of it. The build-up starts where the
//! sound changes the most before that, and the rest loop is what plays right before the build-up.
//! The intro ends at the biggest change among the first bars, which is where the song itself starts.
//! The outro starts where the music after the last drop gets thinner.
//!
//! Pop, Rock and HipHop have choruses instead. See `chorus`.
use crate::{
    analyse::{Loudness, mono},
    chorus,
    decode::Audio,
    grid::{BARS_PER_PHRASE, Bars, Grid},
    track::{Drop, Ends, Genre},
};

/// Goes up when more can be found, so that tracks nobody has checked yet are looked at again.
pub const VERSION: u32 = 1;

/// How loud the low, middle and high sounds are in a bar, where 1 is a loud bar of this track.
type Bar = [f64; 3];

/// Bars to compare on each side of a drop.
const AROUND: usize = 8;
/// Drops closer together than this are one drop with a false start.
const APART: usize = 16;
/// A build-up is never shorter than this, in bars.
const SHORTEST: usize = 4;
/// The lengths a build-up can have, with the usual ones first in line.
const BUILDS: [(usize, f64); 6] = [(8, 1.), (16, 0.75), (12, 0.6), (4, 0.6), (6, 0.5), (10, 0.5)];

/// The first verse starts at least this long before the build-up, in bars.
const VERSE: usize = 8;
/// How much of a chorus is repeated, in bars.
const CHORUS: usize = 8;
/// An outro is never shorter than this, in bars.
const OUTRO: usize = 8;

#[derive(Debug, Default)]
pub struct Found {
    pub drops: Vec<Drop>,
    pub ends: Ends,
}

/// How the parts of a genre's tracks are found.
#[derive(Clone, Copy)]
enum Algorithm {
    /// Drops where the bass comes back.
    Drops,
    /// Choruses, and the lengths of what leads to them, with the usual ones first in line.
    Choruses(&'static [(usize, f64)]),
}

fn algorithm(genre: Genre) -> Algorithm {
    match genre {
        Genre::Edm => Algorithm::Drops,
        Genre::Pop => Algorithm::Choruses(&[(8, 1.), (4, 0.8)]),
        // Rock goes from riff to chorus in a few bars, and rap has a short hook-up at most.
        Genre::Rock => Algorithm::Choruses(&[(8, 1.), (4, 1.)]),
        Genre::HipHop => Algorithm::Choruses(&[(4, 1.), (8, 0.9)]),
    }
}

/// Finds the parts of a track in the way that suits its genre.
pub fn suggest(genre: Genre, audio: &Audio, grid: &Grid) -> Found {
    let mono = mono(audio);
    let (bars, changes) = measure(&mono, audio.seconds(), grid);
    let (mut drops, changes) = match algorithm(genre) {
        Algorithm::Drops => (from_bars(&bars, &changes), changes),
        // A band's tempo changes all the time, so here that does not get in the way of a loop.
        Algorithm::Choruses(builds) => {
            let choruses = chorus::find(&mono, grid, bars.len());
            (from_choruses(&bars, &choruses, builds), Vec::new())
        }
    };
    let ends = ends_of(&bars, &drops, false);
    leave_intro(&bars, &changes, &mut drops, ends.intro);
    Found { drops, ends }
}

/// How loud every bar is, as a line of tenths for the low, middle and high sounds, to see what the
/// parts were found from.
pub fn picture(audio: &Audio, grid: &Grid) -> [String; 3] {
    let bars = measure(&mono(audio), audio.seconds(), grid).0;
    [0, 1, 2].map(|band| {
        let tenth = |bar: &Bar| char::from_digit((bar[band] * 9.).min(9.) as u32, 10);
        let line: Vec<char> = bars.iter().filter_map(tenth).collect();
        line.chunks(8).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join(" ")
    })
}

/// Finds the intro and outro of a track whose drops are already placed.
pub fn ends(audio: &Audio, grid: &Grid, drops: &[Drop]) -> Ends {
    ends_of(&measure(&mono(audio), audio.seconds(), grid).0, drops, true)
}

/// How loud every bar is, and the bars where the tempo changes.
fn measure(mono: &[f32], seconds: f64, grid: &Grid) -> (Vec<Bar>, Vec<usize>) {
    let loud = Loudness::new(mono);
    let count = (grid.bar_of(seconds) + 1e-6).floor().max(0.) as i32;
    let mut bars: Vec<Bar> =
        (0..count).map(|b| loud.between(grid.bar(b), grid.bar(b + 1))).collect();
    for band in 0..3 {
        let mut all: Vec<f64> = bars.iter().map(|b| b[band]).collect();
        all.sort_by(f64::total_cmp);
        let top = all.get(all.len() * 95 / 100).copied().unwrap_or(0.).max(1e-4);
        bars.iter_mut().for_each(|b| b[band] /= top);
    }
    let changes = grid.tempos()[1..].iter().map(|t| t.bar.max(0) as usize).collect();
    (bars, changes)
}

/// If the drops are `placed`, their first rest loop is where it should be, so not in the intro.
fn ends_of(bars: &[Bar], drops: &[Drop], placed: bool) -> Ends {
    let first = drops.iter().find_map(|d| Some((d.build?, d.section?.0)));
    let rest = drops.first().and_then(|d| d.rest).filter(|r| placed && r.0 >= 4);
    let last = drops.iter().rev().find_map(|d| d.section);
    let bar = |b: i32| usize::try_from(b).unwrap_or(0).min(bars.len());
    Ends {
        intro: first
            .and_then(|(build, drop)| intro(bars, bar(build), bar(drop), rest.map(|r| bar(r.0)))),
        outro: last.and_then(|(from, to)| outro(bars, bar(from), bar(to))),
    }
}

/// Where the first verse starts. Intros are nearly always 8, 16 or 32 bars.
fn intro(bars: &[Bar], build: usize, drop: usize, rest: Option<usize>) -> Option<i32> {
    let last = rest.unwrap_or(build.saturating_sub(2)).min(32);
    let (at, score) = (4..=last)
        .map(|at| {
            let likely = match at {
                16 | 32 => 1.,
                _ if rest == Some(at) => 1.,
                _ if at % 8 == 0 => 0.75,
                // The bars may be counted from somewhere else, but whole phrases lead to the drop.
                _ if drop.abs_diff(at).is_multiple_of(8) => 0.6,
                _ => 0.5,
            };
            (at, likely * (0.3 + turn(bars, at)))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))?;
    let enough = if rest == Some(at) { 0.45 } else { 0.6 };
    (score >= enough && at + VERSE <= build).then_some(at as i32)
}

/// Where the music after the last drop section gets thinner for good.
fn outro(bars: &[Bar], from: usize, to: usize) -> Option<i32> {
    // The last bars fade out or are cut short, which says nothing about the others.
    let end = bars.len().saturating_sub(2);
    let (at, score) = (to..(bars.len() + 1).saturating_sub(OUTRO))
        .step_by(BARS_PER_PHRASE as usize)
        .map(|at| {
            let (before, after) = (&bars[from..at], &bars[at..end]);
            let less = |k| mean(before, k) - mean(after, k);
            let likely = if (at - from).is_multiple_of(8) { 1. } else { 0.7 };
            let (n, m) = (before.len() as f64, after.len() as f64);
            // Splits off the longest stretches that differ the most.
            (at, likely * (less(0) + 1.5 * (less(1) + less(2))) * (n * m / (n + m)).sqrt())
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))?;
    (score > 0.5).then_some(at as i32)
}

/// Moves a rest loop that starts during the intro to after it, if that leaves enough of it.
fn leave_intro(bars: &[Bar], changes: &[usize], drops: &mut [Drop], intro: Option<i32>) {
    let Some((intro, first)) = intro.zip(drops.first().copied()) else { return };
    let (Some(old), Some(build)) = (first.rest, first.build) else { return };
    if old.0 >= intro {
        return;
    }
    let new = rest_loop(bars, build as usize, intro as usize, changes).filter(|r| r.1 - r.0 >= 8);
    for drop in drops.iter_mut().filter(|d| new.is_some() && d.rest == Some(old)) {
        drop.rest = new;
    }
}

fn mean(bars: &[Bar], band: usize) -> f64 {
    bars.iter().map(|b| b[band]).sum::<f64>() / bars.len().max(1) as f64
}

fn from_bars(bars: &[Bar], changes: &[usize]) -> Vec<Drop> {
    let mut drops: Vec<Drop> = Vec::new();
    // Where the last drop section ends. Nothing before it is free for the next drop.
    let mut free = 0;
    let found = find(bars);
    for (i, &drop) in found.iter().enumerate() {
        let next = found.get(i + 1).copied().unwrap_or(bars.len());
        let before = drops.last().and_then(|d| d.rest);
        let Some(build) = build_up(bars, drop, free, changes, before.is_some(), &BUILDS) else {
            continue;
        };
        // With no room for its own, a drop shares the rest loop of the one before it.
        let Some(rest) = rest_loop(bars, build, free, changes).or(before) else { continue };
        let section = section(bars, drop, next, changes);
        free = section;
        drops.push(Drop {
            rest: Some(rest),
            build: Some(build as i32),
            section: Some((drop as i32, section as i32)),
        });
    }
    drops
}

/// The lift is where a chorus starts. What leads to it is the build-up, and the verse the rest loop.
fn from_choruses(bars: &[Bar], choruses: &[usize], builds: &[(usize, f64)]) -> Vec<Drop> {
    let mut drops: Vec<Drop> = Vec::new();
    let mut free = 0;
    for &at in choruses {
        let end = at + CHORUS;
        let before = drops.last().and_then(|d| d.rest);
        let build = build_up(bars, at, free, &[], before.is_some(), builds);
        let Some(build) = build.filter(|_| end <= bars.len()) else { continue };
        let Some(rest) = rest_loop(bars, build, free, &[]).or(before) else { continue };
        free = end;
        drops.push(Drop {
            rest: Some(rest),
            build: Some(build as i32),
            section: Some((at as i32, end as i32)),
        });
    }
    drops
}

/// The bars where the bass comes back.
fn find(bars: &[Bar]) -> Vec<usize> {
    let mut found: Vec<(usize, f64)> = Vec::new();
    // The first bars are for mixing in, and a rest loop and build-up need room before a drop.
    for at in APART..(bars.len() + 1).saturating_sub(AROUND) {
        let (before, after) = (&bars[at - AROUND..at], &bars[at..at + AROUND]);
        let bass = mean(after, 0);
        let quiet = mean(before, 0);
        let last = mean(&before[AROUND - 4..], 0);
        // The bass has been away for a while,
        let away = quiet < 0.62 * bass && last < 0.6 * bass;
        // or for only a phrase between two halves of the song,
        let short_break = quiet < 0.78 * bass && last < 0.45 * bass;
        // or it plays right up to a bar of silence and then comes in harder.
        let stop = quiet < 0.8 * bass && bars[at - 1][0] < 0.2 * bass && bars[at - 2][0] > 0.4;
        let rises = bass > 0.6
            && (away || short_break || stop)
            && bars[at - 1][0] < 0.6 * bass
            && bars[at][0] > 0.7 * bass;
        // A beat for mixing in or out has bass too, but little else.
        let full = mean(after, 1) + mean(after, 2) > 1.05;
        if !(rises && full) {
            continue;
        }
        let score = bass - mean(before, 0) + 0.5 * mean(after, 1);
        match found.last_mut() {
            Some(last) if at - last.0 < APART => {
                if score > last.1 {
                    *last = (at, score);
                }
            }
            _ => found.push((at, score)),
        }
    }
    found.into_iter().map(|f| f.0).collect()
}

/// How much the sound changes at a bar line, over the bars around it.
fn change(bars: &[Bar], at: usize) -> f64 {
    changes_at(bars, at).iter().map(|c| c.abs()).sum()
}

/// The same for the start of a song after its intro. Drums that come in are still the intro, but when
/// they stop, or when the rest of the sound changes, it is over.
fn turn(bars: &[Bar], at: usize) -> f64 {
    let [low, mid, high] = changes_at(bars, at);
    let bass = if low > 0. { 0.25 * low } else { -low };
    bass + mid.abs() + high.abs()
}

fn changes_at(bars: &[Bar], at: usize) -> [f64; 3] {
    let (before, after) = (&bars[at.saturating_sub(4)..at], &bars[at..(at + 4).min(bars.len())]);
    if before.is_empty() || after.is_empty() {
        return [0.; 3];
    }
    [0, 1, 2].map(|k| ((mean(after, k) + 0.1) / (mean(before, k) + 0.1)).ln())
}

/// Where the bars that could be looped before a build-up begin.
fn loop_from(build: usize, free: usize, changes: &[usize]) -> usize {
    changes.iter().copied().filter(|c| *c < build).max().unwrap_or(0).max(free)
}

/// Where the build-up starts. It has to leave room for a rest loop, unless there is one to `share`.
fn build_up(
    bars: &[Bar],
    drop: usize,
    free: usize,
    changes: &[usize],
    share: bool,
    builds: &[(usize, f64)],
) -> Option<usize> {
    builds
        .iter()
        .filter_map(|(length, likely)| Some((drop.checked_sub(*length)?, *likely)))
        .filter(|(at, _)| *at >= free)
        .filter_map(|(at, likely)| match at - loop_from(at, free, changes) {
            8.. => Some((at, likely)),
            4.. => Some((at, likely * 0.6)),
            _ => share.then_some((at, likely * 0.4)),
        })
        .max_by(|a, b| {
            let score = |(at, likely): (usize, f64)| likely * (0.5 + change(bars, at));
            score(*a).total_cmp(&score(*b))
        })
        .map(|(at, _)| at)
}

/// Whole phrases that end where the build-up starts, at one tempo.
fn rest_loop(bars: &[Bar], build: usize, free: usize, changes: &[usize]) -> Option<Bars> {
    let from = loop_from(build, free, changes);
    let steady = |length: usize| {
        let (start, end) = (&bars[build - length..build - length + 4], &bars[build - 4..build]);
        (0..3).map(|k| (mean(start, k) - mean(end, k)).abs()).fold(0., f64::max) < 0.45
    };
    let fits = |length: &usize| build >= from + length;
    let lengths = [16, 8, 4];
    lengths
        .iter()
        .find(|l| fits(l) && steady(**l))
        .or_else(|| lengths.iter().rev().find(|l| fits(l)))
        .map(|l| ((build - l) as i32, build as i32))
}

/// Where the drop section ends: after as many phrases as the bass stays, up to four.
fn section(bars: &[Bar], drop: usize, next: usize, changes: &[usize]) -> usize {
    let phrase = BARS_PER_PHRASE as usize;
    let last = changes.iter().copied().find(|c| *c > drop).unwrap_or(bars.len()).min(bars.len());
    let last = last.min(next.saturating_sub(SHORTEST).max(drop + phrase));
    let bass = mean(&bars[drop..drop + AROUND], 0);
    let mut end = drop + phrase;
    while end + phrase <= last
        && end < drop + 4 * phrase
        && mean(&bars[end..end + phrase], 0) > 0.6 * bass
        && mean(&bars[end..end + phrase], 1) > 0.4
    {
        end += phrase;
    }
    // Three phrases do not loop well, since the music is written in twos.
    if end == drop + 3 * phrase { end - phrase } else { end }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bars from `(how many, low, middle, high)`.
    fn song(parts: &[(usize, f64, f64, f64)]) -> Vec<Bar> {
        parts.iter().flat_map(|(n, l, m, h)| vec![[*l, *m, *h]; *n]).collect()
    }

    #[test]
    fn finds_both_drops_of_a_song() {
        let bars = song(&[
            (8, 0.2, 0.4, 0.4),
            (16, 0.3, 0.6, 0.6),
            (8, 0., 0.8, 0.9),
            (16, 1., 0.9, 0.9),
            (16, 0.3, 0.6, 0.6),
            (8, 0., 0.8, 0.9),
            (16, 1., 0.9, 0.9),
            (8, 1., 0.3, 0.3),
        ]);
        let drops = from_bars(&bars, &[]);
        let drop = |rest, build, section| Drop {
            rest: Some(rest),
            build: Some(build),
            section: Some(section),
        };
        assert_eq!(drops, [drop((8, 24), 24, (32, 48)), drop((48, 64), 64, (72, 88))]);
    }

    #[test]
    fn finds_a_drop_after_a_short_break_or_a_stop() {
        let start = [(16, 0.2, 0.6, 0.6), (8, 0., 0.8, 0.9), (16, 1., 0.8, 0.8)];
        let sections = |rest: &[(usize, f64, f64, f64)]| {
            let drops = from_bars(&song(&[start.as_slice(), rest].concat()), &[]);
            drops.into_iter().filter_map(|d| d.section).map(|s| s.0).collect::<Vec<_>>()
        };
        assert_eq!(sections(&[(4, 0.3, 0.7, 0.7), (16, 1., 0.8, 0.8)]), [24, 44]);
        assert_eq!(
            sections(&[(3, 0.7, 0.9, 0.9), (1, 0., 0.9, 0.9), (16, 1., 0.8, 0.8)]),
            [24, 44]
        );
        // A bar without bass in the middle of a drop is only a fill.
        assert_eq!(sections(&[(3, 1., 0.8, 0.8), (1, 0., 0.8, 0.8), (16, 1., 0.8, 0.8)]), [24]);
    }

    #[test]
    fn leads_every_chorus_in_from_its_verse() {
        let (verse, chorus) = ((16, 0.5, 0.5, 0.4), (8, 0.9, 0.9, 0.9));
        let bars = song(&[(4, 0.1, 0.3, 0.3), verse, chorus, verse, chorus, chorus]);
        let drops = from_choruses(&bars, &[20, 44, 52, 60], &[(8, 1.), (4, 0.8)]);
        // One right after another has no room for a build-up, and the last would end after the song.
        assert_eq!(drops.len(), 2);
        for (drop, at) in drops.iter().zip([20, 44]) {
            assert_eq!(drop.section, Some((at, at + 8)));
            let (rest, build) = (drop.rest.unwrap(), drop.build.unwrap());
            assert!(rest.1 <= build && [4, 8].contains(&(at - build)), "{drop:?}");
        }
    }

    #[test]
    fn finds_the_intro_and_outro_of_a_dj_edit() {
        let bars = song(&[
            (8, 0.3, 0.4, 0.4),
            (8, 1., 0.5, 0.5),
            (24, 0.2, 0.6, 0.5),
            (8, 0., 0.8, 0.9),
            (16, 1., 0.9, 0.9),
            (16, 1., 0.4, 0.4),
            (2, 0.1, 0., 0.),
        ]);
        let mut drops = from_bars(&bars, &[]);
        let ends = ends_of(&bars, &drops, false);
        assert_eq!(ends, Ends { intro: Some(16), outro: Some(64) });
        // A rest loop is moved out of the intro.
        drops[0].rest = Some((12, 28));
        drops[0].build = Some(28);
        leave_intro(&bars, &[], &mut drops, ends.intro);
        assert_eq!(drops[0].rest, Some((20, 28)));
        // One that the user placed is right, so the intro has to end before it.
        drops[0].rest = Some((8, 24));
        assert_eq!(ends_of(&bars, &drops, true).intro, Some(8));
    }

    #[test]
    fn does_not_make_up_an_intro_or_outro() {
        // The rest loop is all there is before the build-up, and the song stops after its drop.
        let bars = song(&[(16, 0.3, 0.6, 0.6), (8, 0., 0.8, 0.9), (16, 1., 0.9, 0.9)]);
        let drops = from_bars(&bars, &[]);
        assert_eq!(ends_of(&bars, &drops, false), Ends::default());
        assert_eq!(ends_of(&[], &[], true), Ends::default());
    }

    #[test]
    fn a_beat_for_mixing_is_not_a_drop() {
        let bars = song(&[(16, 0.1, 0.3, 0.3), (16, 1., 0.35, 0.3), (32, 0.4, 0.7, 0.7)]);
        assert!(from_bars(&bars, &[]).is_empty());
        assert!(from_bars(&[], &[]).is_empty());
    }

    #[test]
    fn loops_never_cross_a_tempo_change() {
        let bars = song(&[(28, 0.3, 0.6, 0.6), (8, 0., 0.8, 0.9), (24, 1., 0.9, 0.9)]);
        let drops = from_bars(&bars, &[20, 48]);
        assert_eq!(drops[0].rest, Some((20, 28)));
        assert_eq!(drops[0].section, Some((36, 44)));
    }
}
