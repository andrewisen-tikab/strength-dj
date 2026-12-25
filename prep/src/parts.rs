//! Suggests a track's drops from how loud each bar is. The user listens and corrects them.
//!
//! At a drop the bass comes back, after some bars without much of it. The build-up starts where the
//! sound changes the most before that, and the rest loop is what plays right before the build-up.
use crate::{
    analyse::{Loudness, mono},
    decode::Audio,
    grid::{BARS_PER_PHRASE, Bars, Grid},
    track::Drop,
};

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

pub fn suggest(audio: &Audio, grid: &Grid) -> Vec<Drop> {
    let loud = Loudness::new(&mono(audio));
    let count = (grid.bar_of(audio.seconds()) + 1e-6).floor().max(0.) as i32;
    let mut bars: Vec<Bar> =
        (0..count).map(|b| loud.between(grid.bar(b), grid.bar(b + 1))).collect();
    for band in 0..3 {
        let mut all: Vec<f64> = bars.iter().map(|b| b[band]).collect();
        all.sort_by(f64::total_cmp);
        let top = all.get(all.len() * 95 / 100).copied().unwrap_or(0.).max(1e-4);
        bars.iter_mut().for_each(|b| b[band] /= top);
    }
    let changes: Vec<usize> = grid.tempos()[1..].iter().map(|t| t.bar.max(0) as usize).collect();
    from_bars(&bars, &changes)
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
        let Some(build) = build_up(bars, drop, free, changes, before.is_some()) else { continue };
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

/// The bars where the bass comes back.
fn find(bars: &[Bar]) -> Vec<usize> {
    let mut found: Vec<(usize, f64)> = Vec::new();
    // The first bars are for mixing in, and a rest loop and build-up need room before a drop.
    for at in APART..(bars.len() + 1).saturating_sub(AROUND) {
        let (before, after) = (&bars[at - AROUND..at], &bars[at..at + AROUND]);
        let bass = mean(after, 0);
        let rises = bass > 0.6
            && mean(before, 0) < 0.62 * bass
            && mean(&before[AROUND - 4..], 0) < 0.6 * bass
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
    let (before, after) = (&bars[at.saturating_sub(4)..at], &bars[at..(at + 4).min(bars.len())]);
    if before.is_empty() || after.is_empty() {
        return 0.;
    }
    (0..3).map(|k| ((mean(after, k) + 0.1) / (mean(before, k) + 0.1)).ln().abs()).sum()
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
) -> Option<usize> {
    BUILDS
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
