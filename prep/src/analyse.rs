//! Works out a track's waveform and beatgrid. The grid is a suggestion for the user to check.
use crate::{
    decode::{Audio, RATE},
    follow,
    grid::{Grid, Tempo},
    track::Genre,
};
use std::f64::consts::TAU;

/// Columns a second in the detailed waveform.
pub const DETAIL: f64 = 300.;
/// Columns in the overview of a whole track.
pub const OVERVIEW: usize = 1200;

/// How loud the low, middle and high sounds are over time.
#[derive(Clone, Default)]
pub struct Wave {
    pub detail: Vec<[u8; 3]>,
    pub overview: Vec<[u8; 3]>,
    /// Loudness in 900 steps, 0 to 100, as the Player draws it.
    pub peaks: Vec<u8>,
}

pub struct Analysis {
    pub wave: Wave,
    pub grid: Option<Grid>,
}

/// Both channels as one, from -1 to 1.
pub fn mono(audio: &Audio) -> Vec<f32> {
    audio.frames.iter().map(|[l, r]| (f32::from(*l) + f32::from(*r)) / 65536.).collect()
}

pub fn analyse(audio: &Audio, genre: Genre) -> Analysis {
    let mono = mono(audio);
    Analysis { wave: wave(&mono), grid: detect(&mono, genre) }
}

/// The beatgrid alone, in the way that suits the genre.
pub fn detect(mono: &[f32], genre: Genre) -> Option<Grid> {
    match genre {
        Genre::Edm => mixed(mono),
        Genre::Pop => steady(mono, FASTEST),
        // Rap is counted slowly. The hi-hats make it sound twice as fast.
        Genre::HipHop => steady(mono, 130.),
        Genre::Rock => live(mono),
    }
}

/// A second-order filter, after the Audio EQ Cookbook.
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    x: [f32; 2],
    y: [f32; 2],
}

impl Biquad {
    fn new(hz: f32, q: f32, high: bool) -> Self {
        let w = std::f32::consts::TAU * hz / RATE as f32;
        let (sin, cos) = w.sin_cos();
        let alpha = sin / (2. * q);
        let a0 = 1. + alpha;
        let edge = if high { 1. + cos } else { 1. - cos };
        let middle = if high { -edge } else { edge };
        Self {
            b: [edge / 2. / a0, middle / a0, edge / 2. / a0],
            a: [-2. * cos / a0, (1. - alpha) / a0],
            x: [0.; 2],
            y: [0.; 2],
        }
    }

    fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.b[1] * self.x[0] + self.b[2] * self.x[1]
            - self.a[0] * self.y[0]
            - self.a[1] * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}

/// Only what lies between two pitches.
pub fn band(samples: &[f32], from: Option<f32>, to: Option<f32>) -> Vec<f32> {
    // Two in a row make a Butterworth filter of the fourth order.
    let pair = |hz: f32, high: bool| [0.541, 1.307].map(|q| Biquad::new(hz, q, high));
    let mut filters: Vec<Biquad> = from
        .map(|hz| pair(hz, true))
        .into_iter()
        .chain(to.map(|hz| pair(hz, false)))
        .flatten()
        .collect();
    samples.iter().map(|x| filters.iter_mut().fold(*x, |x, f| f.run(x))).collect()
}

fn wave(mono: &[f32]) -> Wave {
    let bands = [(None, Some(150.)), (Some(150.), Some(2500.)), (Some(2500.), None)]
        .map(|(from, to)| band(mono, from, to));
    let columns = |count: usize, soft: bool| -> Vec<[u8; 3]> {
        let width = mono.len() as f64 / count as f64;
        let levels: [Vec<f32>; 3] = std::array::from_fn(|k| {
            (0..count)
                .map(|i| {
                    let from = (i as f64 * width) as usize;
                    let part = &bands[k][from..(((i + 1) as f64 * width) as usize).min(mono.len())];
                    let peak = part.iter().fold(0f32, |m, v| m.max(v.abs()));
                    let mean =
                        (part.iter().map(|v| v * v).sum::<f32>() / part.len().max(1) as f32).sqrt();
                    if soft { mean * 1.6 } else { peak }
                })
                .collect()
        });
        // Drawn over each other, so each band has to be shorter than the one behind it to show.
        let top = levels.iter().flatten().fold(0.01f32, |m, v| m.max(*v));
        let column = |i: usize| {
            let level = |k: usize| levels[k][i] / top;
            let back = level(0).max(level(1)).max(level(2));
            let middle = (level(1) * 0.8).max(level(2) * 0.8).min(back * 0.85);
            let front = (level(2) * 0.75).min(middle * 0.8);
            [back, middle, front].map(|v| (v.min(1.) * 255.).round() as u8)
        };
        (0..count).map(column).collect()
    };
    let detail = ((mono.len() as f64 / f64::from(RATE) * DETAIL).ceil() as usize).max(1);
    Wave { detail: columns(detail, false), overview: columns(OVERVIEW, true), peaks: peaks(mono) }
}

fn peaks(mono: &[f32]) -> Vec<u8> {
    const COUNT: usize = 900;
    let width = mono.len() as f64 / COUNT as f64;
    let levels: Vec<f32> = (0..COUNT)
        .map(|i| {
            let part = &mono[(i as f64 * width) as usize..((i + 1) as f64 * width) as usize];
            (part.iter().map(|v| v * v).sum::<f32>() / part.len().max(1) as f32).sqrt()
        })
        .collect();
    let top = levels.iter().fold(1e-6f32, |m, v| m.max(*v));
    levels.iter().map(|v| (v / top * 100.).round() as u8).collect()
}

/// Frames a second when looking for the tempo.
const FRAMES: f64 = 200.;
/// Less than an octave wide, so that a tempo is never confused with its half or double.
const SLOWEST: f64 = 86.;
const FASTEST: f64 = 171.;
const STEP: f64 = 0.1;
/// Seconds listened to at a time.
const WINDOW: f64 = 10.;
/// A stretch shorter than this is a fill or a break, not another tempo.
const SHORTEST: f64 = 9.;

/// A hit is heard a little before its peak, by the 8 ms it is measured over.
const EARLY: f64 = 0.003;

fn mixed(mono: &[f32]) -> Option<Grid> {
    let seconds = mono.len() as f64 / f64::from(RATE);
    if seconds < 15. {
        return None;
    }
    let stretches = stretches(&onsets(mono), seconds)?;
    let hits = Hits::new(mono);
    let loud = Loudness::new(mono);
    let fitted: Vec<Tempo> = stretches
        .iter()
        .enumerate()
        .map(|(i, s)| {
            // Stay clear of the edges, where two songs can play at once.
            let from = if i == 0 { s.from } else { s.from + 3. };
            let to = if i + 1 == stretches.len() { s.to } else { s.to - 3. };
            let bpm = hits.tempo(from, to, s.bpm);
            let beat = from + hits.phase(from, to, bpm).0 + EARLY;
            let at = loud.downbeat(beat, to, 60. / bpm);
            Tempo { bar: 0, at, bpm }
        })
        .collect();

    let mut grid = Grid::steady(fitted[0].bpm, fitted[0].at);
    for (i, next) in fitted.iter().enumerate().skip(1) {
        let around = stretches[i].from;
        let before = *grid.tempos().last()?;
        let bar = next.bar_sec();
        let (from, to) = (around - 9., around + 9.);
        let first = next.at - ((next.at - from) / bar).floor() * bar;
        // The bar line that leaves the most hits on a beat, the old ones before it and the new after.
        let score = |at: f64| {
            let bars = (at - before.at) / before.bar_sec();
            let cut = (bars - bars.round()).abs();
            hits.fits(from, at, before) + hits.fits(at, to, *next)
                - 2. * cut
                - 0.35 * (at - around).abs()
        };
        let at = (0..=((to - from) / bar) as i32)
            .map(|k| first + f64::from(k) * bar)
            .filter(|at| *at > before.at + 1.)
            .max_by(|a, b| score(*a).total_cmp(&score(*b)))?;
        grid = grid.with_change(at, next.bpm);
    }
    Some(grid)
}

/// The tempo that most of the track runs at, and where it does.
fn main_stretch(onsets: &[f32], seconds: f64) -> Option<Stretch> {
    if seconds < 15. {
        return None;
    }
    let all = stretches(onsets, seconds)?;
    all.into_iter().max_by(|a, b| (a.to - a.from).total_cmp(&(b.to - b.from)))
}

/// For a song made to a click, which has one tempo from start to end. Slower than `fastest`.
fn steady(mono: &[f32], fastest: f64) -> Option<Grid> {
    let seconds = mono.len() as f64 / f64::from(RATE);
    let main = main_stretch(&onsets(mono), seconds)?;
    let rough = if main.bpm > fastest { main.bpm / 2. } else { main.bpm };
    let hits = Hits::new(mono);
    let bpm = hits.tempo(main.from, main.to, rough);
    let beat = main.from + hits.phase(main.from, main.to, bpm).0 + EARLY;
    // Counted from the start, where the file is cut right before a bar.
    let beat = beat.rem_euclid(60. / bpm);
    Some(Grid::steady(bpm, Loudness::new(mono).downbeat(beat, seconds, 60. / bpm)))
}

/// For a band without a click, whose tempo drifts all the time.
fn live(mono: &[f32]) -> Option<Grid> {
    let seconds = mono.len() as f64 / f64::from(RATE);
    let onsets = onsets(mono);
    let main = main_stretch(&onsets, seconds)?;
    let mut beats = follow::beats(&onsets, FRAMES, main.bpm);
    // The onsets are smoothed, so the hits themselves say how far off the beats are.
    let hits = Hits::new(mono);
    let near: Vec<(f64, f64)> = beats
        .iter()
        .flat_map(|b| hits.within(b - 0.04, b + 0.04).iter().map(move |(t, w)| (t - b, *w)))
        .collect();
    let whole: f64 = near.iter().map(|n| n.1).sum();
    let off = near.iter().map(|(t, w)| t * w).sum::<f64>() / whole.max(1e-9);
    beats.iter_mut().for_each(|b| *b += off);
    beats.retain(|b| *b >= 0.);
    let first = Loudness::new(mono).first_of_bar(&beats);
    let bars: Vec<f64> = beats.into_iter().skip(first).step_by(4).collect();
    follow::grid(&bars)
}

/// How sharply the sound grows at each moment, over four ranges of pitch.
fn onsets(mono: &[f32]) -> Vec<f32> {
    let hop = f64::from(RATE) / FRAMES;
    let count = (mono.len() as f64 / hop) as usize;
    let mut sum = vec![0f32; count];
    let ranges = [(None, 120.), (Some(120.), 500.), (Some(500.), 2000.), (Some(2000.), 8000.)];
    for (from, to) in ranges {
        let part = band(mono, from, Some(to));
        let level: Vec<f32> = (0..count)
            .map(|i| {
                let part = &part[(i as f64 * hop) as usize..((i + 1) as f64 * hop) as usize];
                ((part.iter().map(|v| v * v).sum::<f32>() / part.len() as f32).sqrt() + 0.003).ln()
            })
            .collect();
        for i in 2..count {
            sum[i] += (level[i] - level[i - 2]).max(0.);
        }
    }
    const SMOOTH: [f32; 5] = [0.25, 0.75, 1., 0.75, 0.25];
    (0..count)
        .map(|i| {
            SMOOTH
                .iter()
                .enumerate()
                .filter_map(|(k, w)| Some(w * sum.get((i + k).checked_sub(2)?)?))
                .sum()
        })
        .collect()
}

#[derive(Clone, Copy, Debug)]
struct Stretch {
    from: f64,
    to: f64,
    bpm: f64,
}

/// Follows the tempo through the track, second by second. Staying is free, drifting is cheap, and
/// jumping to another tempo has to be worth it.
fn stretches(onsets: &[f32], seconds: f64) -> Option<Vec<Stretch>> {
    let count = ((FASTEST - SLOWEST) / STEP) as usize;
    let bpm = |i: usize| SLOWEST + i as f64 * STEP;
    let steps = seconds as usize;
    let mut evidence: Vec<Vec<f32>> = Vec::with_capacity(steps);
    let half = (WINDOW / 2. * FRAMES) as usize;
    let longest = (12. * 60. / SLOWEST * FRAMES) as usize + 2;
    for second in 0..steps {
        let middle = (second as f64 * FRAMES) as usize;
        let part = &onsets[middle.saturating_sub(half)..(middle + half).min(onsets.len())];
        let mean = part.iter().sum::<f32>() / part.len().max(1) as f32;
        let part: Vec<f32> = part.iter().map(|v| v - mean).collect();
        let repeats: Vec<f32> = (0..longest.min(part.len()))
            .map(|lag| {
                let n = part.len() - lag;
                part[lag..].iter().zip(&part[..n]).map(|(a, b)| a * b).sum::<f32>() / n as f32
            })
            .collect();
        let whole = repeats.first().copied().unwrap_or(0.) + 1e-9;
        let row = (0..count).map(|i| {
            let beat = 60. / bpm(i) * FRAMES;
            let score: f32 = [1., 2., 3., 4., 8., 12.]
                .iter()
                .map(|k| {
                    let lag = k * beat;
                    let at = lag as usize;
                    let mix = (lag - at as f64) as f32;
                    match (repeats.get(at), repeats.get(at + 1)) {
                        (Some(a), Some(b)) => a + (b - a) * mix,
                        _ => 0.,
                    }
                })
                .sum();
            (score / 6. / whole).clamp(0., 1.)
        });
        evidence.push(row.collect());
    }
    let top = evidence.iter().flatten().fold(1e-9f32, |m, v| m.max(*v));

    let mut best = vec![0f32; count];
    let mut came_from: Vec<Vec<u16>> = Vec::with_capacity(steps);
    for row in &evidence {
        let leader = (0..count).max_by(|a, b| best[*a].total_cmp(&best[*b]))?;
        let mut next = Vec::with_capacity(count);
        let mut from = Vec::with_capacity(count);
        for i in 0..count {
            let mut choice = (best[i], i);
            for (j, price) in [(i.wrapping_sub(1), 0.05), (i + 1, 0.05), (leader, 0.9)] {
                if let Some(b) = best.get(j).filter(|b| **b - price > choice.0) {
                    choice = (b - price, j);
                }
            }
            next.push(choice.0 + row[i] / top);
            from.push(choice.1 as u16);
        }
        best = next;
        came_from.push(from);
    }
    let mut at = (0..count).max_by(|a, b| best[*a].total_cmp(&best[*b]))?;
    let mut path = vec![0.; steps];
    for second in (0..steps).rev() {
        path[second] = bpm(at);
        at = usize::from(came_from[second][at]);
    }

    let mut all: Vec<Stretch> = Vec::new();
    for (second, bpm) in path.iter().enumerate() {
        let (from, to) = (second as f64, second as f64 + 1.);
        match all.last_mut() {
            Some(s) if (s.bpm - bpm).abs() < 1.2 => s.to = to,
            _ => all.push(Stretch { from, to, bpm: *bpm }),
        }
    }
    // The middle of a stretch says more about its tempo than where it began.
    for s in &mut all {
        s.bpm = path[((s.from + s.to) / 2.) as usize];
    }
    let fit = |s: Stretch, bpm: f64| -> f32 {
        let i = (((bpm - SLOWEST) / STEP).round() as usize).min(count - 1);
        evidence[s.from as usize..s.to as usize].iter().map(|row| row[i]).sum()
    };
    // Counting three beats as two, or four as three, is the same tempo heard another way. Two songs
    // can really be that far apart, though, so the other tempo has to fit here too.
    let same = |s: Stretch, known: f64, threes: f32| {
        let near = |r: f64| (s.bpm * r / known - 1.).abs() < 0.012;
        let share = fit(s, known) / fit(s, s.bpm);
        (near(1.) || near(0.75) || near(4. / 3.)) && share > 0.7
            || (near(1.5) || near(2. / 3.)) && share > threes
    };
    for i in 1..all.len() {
        if same(all[i], all[i - 1].bpm, 0.45) {
            all[i].bpm = all[i - 1].bpm;
        }
    }
    let lasts = |s: &Stretch| s.to - s.from;
    let main = *all.iter().max_by(|a, b| lasts(a).total_cmp(&lasts(b)))?;
    let typical = fit(main, main.bpm) / lasts(&main) as f32;
    let mut merged: Vec<Stretch> = Vec::new();
    for mut s in all {
        if same(s, main.bpm, 0.7) {
            s.bpm = main.bpm;
        }
        // An ending that fades out has hardly any beat to go by.
        let short = if s.to > seconds - 2. { 15. } else { SHORTEST };
        let unclear = lasts(&s) < 20. && fit(s, s.bpm) / (lasts(&s) as f32) < 0.65 * typical;
        match merged.last_mut() {
            Some(last) if (last.bpm - s.bpm).abs() < 1.2 => last.to = s.to,
            Some(last) if lasts(&s) < short || unclear => last.to = s.to,
            Some(last) if lasts(last) < SHORTEST => *last = Stretch { from: last.from, ..s },
            _ => merged.push(s),
        }
    }
    if let Some(last) = merged.last_mut() {
        last.to = seconds;
    }
    Some(merged)
}

/// Every sudden rise in loudness, to the millisecond.
struct Hits(Vec<(f64, f64)>);

impl Hits {
    fn new(mono: &[f32]) -> Self {
        let width = (f64::from(RATE) * 0.008) as usize;
        let hop = RATE as usize / 1000;
        let power = running_power(mono);
        let loud = |a: usize| (power[a + width] - power[a]) / width as f64;
        let hits = (width..mono.len().saturating_sub(width))
            .step_by(hop)
            .filter_map(|i| {
                let (before, after) = (loud(i - width), loud(i));
                let rise = ((after + 1e-5) / (before + 1e-5)).ln() - 0.5;
                (rise > 0.).then(|| (i as f64 / f64::from(RATE), rise * after.sqrt()))
            })
            .collect();
        Self(hits)
    }

    fn within(&self, from: f64, to: f64) -> &[(f64, f64)] {
        let at = |t: f64| self.0.partition_point(|h| h.0 < t);
        &self.0[at(from)..at(to).max(at(from))]
    }

    /// How well a tempo fits, counting every beat the same however loud it is. In seconds: a
    /// stretch that fits perfectly scores its own length.
    fn fits(&self, from: f64, to: f64, tempo: Tempo) -> f64 {
        const NEAR: f64 = 0.02;
        let beat = 60. / tempo.bpm;
        let around: f64 = self.within(from - 9., to + 9.).iter().map(|h| h.1).sum();
        let typical = around / (to - from + 18.) * beat;
        let first = ((from - tempo.at) / beat).ceil() as i32;
        let last = ((to - tempo.at) / beat).floor() as i32;
        (first..last)
            .map(|i| {
                let at = tempo.at + f64::from(i) * beat;
                let sum = |a: f64, z: f64| self.within(a, z).iter().map(|h| h.1).sum::<f64>();
                let whole = sum(at - beat / 2., at + beat / 2.);
                let on = sum(at - NEAR, at + NEAR) / (whole + 0.2 * typical + 1e-12);
                (on - 2. * NEAR / beat) * beat
            })
            .sum()
    }

    /// The exact tempo near a rough one: where the hits line up best over the whole stretch.
    fn tempo(&self, from: f64, to: f64, rough: f64) -> f64 {
        let hits = self.within(from, to);
        let score = |bpm: f64| -> f64 {
            [1., 2., 4.]
                .iter()
                .map(|k| {
                    let (re, im) = hits.iter().fold((0., 0.), |(re, im), (t, w)| {
                        let (sin, cos) = (TAU * (t - from) * bpm * k / 60.).sin_cos();
                        (re + w * cos, im + w * sin)
                    });
                    f64::hypot(re, im)
                })
                .sum()
        };
        let best = |from: f64, step: f64, count: i32| {
            (0..=count)
                .map(|i| from + f64::from(i) * step)
                .map(|bpm| (bpm, score(bpm)))
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .map_or(rough, |b| b.0)
        };
        let close = best(rough - 0.8, 0.02, 80);
        let exact = best(close - 0.02, 0.002, 20);
        // Nearly all of this music is made at a whole tempo, so prefer that when it fits as well.
        let whole = exact.round();
        let (_, sharp) = self.phase(from, to, exact);
        let fits = (exact - whole).abs() < 0.035_f64.max(2.5 / (to - from))
            || ((exact - whole).abs() < 0.3 && self.phase(from, to, whole).1 > 0.85 * sharp);
        if fits { whole } else { (exact * 100.).round() / 100. }
    }

    /// Where in the beat the hits fall, in seconds, and how clearly they do.
    fn phase(&self, from: f64, to: f64, bpm: f64) -> (f64, f64) {
        let beat = 60. / bpm;
        let count = (beat * 1000.) as usize;
        let mut bins = vec![0.; count];
        for (t, w) in self.within(from, to) {
            let part = ((t - from) / beat).rem_euclid(1.);
            bins[((part * count as f64) as usize).min(count - 1)] += w;
        }
        let around = |i: usize| -> f64 {
            (0..7).map(|k| bins[(i + count + k - 3) % count]).sum::<f64>() / 7.
        };
        let mean = bins.iter().sum::<f64>() / count as f64 + 1e-12;
        let (at, top) = (0..count)
            .map(|i| (i, around(i)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap_or_default();
        (at as f64 / count as f64 * beat, top / mean)
    }
}

pub fn running_power(samples: &[f32]) -> Vec<f64> {
    let mut sum = 0.;
    let mut all = Vec::with_capacity(samples.len() + 1);
    all.push(0.);
    all.extend(samples.iter().map(|v| {
        sum += f64::from(v * v);
        sum
    }));
    all
}

pub struct Loudness {
    low: Vec<f64>,
    middle: Vec<f64>,
    high: Vec<f64>,
    all: Vec<f64>,
}

impl Loudness {
    pub fn new(mono: &[f32]) -> Self {
        let power = |from, to| running_power(&band(mono, from, to));
        Self {
            low: power(None, Some(120.)),
            middle: power(Some(150.), Some(2500.)),
            high: power(Some(2500.), None),
            all: running_power(mono),
        }
    }

    fn level(power: &[f64], from: f64, to: f64) -> f64 {
        let at = |t: f64| ((t.max(0.) * f64::from(RATE)) as usize).min(power.len() - 1);
        let (a, z) = (at(from), at(to));
        ((power[z] - power[a]) / (z - a).max(1) as f64).max(0.).sqrt()
    }

    /// The low, middle and high sounds in a stretch.
    pub fn between(&self, from: f64, to: f64) -> [f64; 3] {
        [&self.low, &self.middle, &self.high].map(|p| Self::level(p, from, to))
    }

    /// Where the bars start. Checks half beats too, since loud claps or basslines between the beats
    /// can look like the beat itself.
    fn downbeat(&self, beat: f64, to: f64, beat_sec: f64) -> f64 {
        let (changes, opens) = (self.changes(beat, to, beat_sec), self.opens(beat, to, beat_sec));
        let share = |all: [f64; 8]| all.map(|v| v / all.iter().fold(1e-12, |m: f64, v| m.max(*v)));
        let (changes, opens) = (share(changes), share(opens));
        let bar = 4. * beat_sec;
        // Files are nearly always cut right before a bar, which settles it when little else does.
        let cut = |i: usize| {
            let line = (beat + i as f64 * beat_sec / 2. + 0.01).rem_euclid(bar);
            if beat < bar && line < 0.11 { 0.3 } else { 0. }
        };
        let total = |i: usize| changes[i] + 0.5 * opens[i] + cut(i);
        let best = (0..8).max_by(|a, b| total(*a).total_cmp(&total(*b))).unwrap_or(0);
        beat + best as f64 * beat_sec / 2.
    }

    /// Which of the first four beats starts a bar, when the beats are not evenly apart.
    fn first_of_bar(&self, beats: &[f64]) -> usize {
        let change: Vec<f64> = (0..beats.len())
            .map(|i| {
                let Some((from, to)) = i.checked_sub(4).zip(beats.get(i + 4)) else { return 0. };
                [&self.low, &self.middle, &self.high]
                    .iter()
                    .map(|p| {
                        let level = |a: f64, z: f64| (Self::level(p, a, z).powi(2) + 1e-5).ln();
                        (level(beats[i], *to) - level(beats[from], beats[i])).abs()
                    })
                    .sum()
            })
            .collect();
        let mut sums = [0.; 4];
        for (i, change_here) in change.iter().enumerate() {
            let around = &change[i.saturating_sub(3)..(i + 4).min(change.len())];
            if around.iter().all(|c| c <= change_here) {
                sums[i % 4] += change_here;
            }
        }
        (0..4).max_by(|a, b| sums[*a].total_cmp(&sums[*b])).unwrap_or(0)
    }

    /// Instruments come and go at the start of a bar. For each half beat of the bar, how much the
    /// sound changes there, counting only the moments where it changes the most.
    fn changes(&self, beat: f64, to: f64, beat_sec: f64) -> [f64; 8] {
        let half = beat_sec / 2.;
        let first = ((4. * beat_sec - beat) / half).ceil().max(0.) as usize;
        let last = ((to - 4. * beat_sec - beat) / half).max(0.) as usize;
        let changes: Vec<f64> = (first..last)
            .map(|i| beat + i as f64 * half + 0.01)
            .map(|t| {
                let bar = 4. * beat_sec - 0.02;
                [&self.low, &self.middle, &self.high]
                    .iter()
                    .map(|p| {
                        let (before, after) = (t - 0.02 - bar, t);
                        let level =
                            |from: f64| (Self::level(p, from, from + bar).powi(2) + 1e-5).ln();
                        (level(after) - level(before)).abs()
                    })
                    .sum()
            })
            .collect();
        let mut sums = [0.; 8];
        for (i, change) in changes.iter().enumerate() {
            let around = &changes[i.saturating_sub(6)..(i + 7).min(changes.len())];
            if around.iter().all(|c| c <= change) {
                sums[(first + i) % 8] += change;
            }
        }
        sums
    }

    /// Big hits that open a louder bar land on its first beat.
    fn opens(&self, beat: f64, to: f64, beat_sec: f64) -> [f64; 8] {
        let bar = 4. * beat_sec;
        std::array::from_fn(|k| {
            let first = beat + k as f64 * beat_sec / 2.;
            let score = |power: &[f64]| {
                let level = |from: f64, to: f64| Self::level(power, from, to);
                let sum: f64 = (1..((to - first) / bar) as i32)
                    .map(|i| first + f64::from(i) * bar)
                    .map(|t| {
                        let louder = level(t, t + bar) - level(t - bar, t);
                        let hit = level(t - 0.005, t + 0.035) - level(t - 0.04, t - 0.01);
                        (louder.max(0.) * hit.max(0.)).powi(2)
                    })
                    .sum();
                sum.sqrt() / level(first, to).powi(2).max(1e-9)
            };
            score(&self.low) + score(&self.all)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kicks on every beat with a louder first one, a hat between them, and a quiet second half.
    fn beats(out: &mut Vec<f32>, bpm: f64, bars: usize) {
        let rate = f64::from(RATE);
        let start = out.len() as f64 / rate;
        let beat = 60. / bpm;
        let end = start + bars as f64 * 4. * beat;
        out.resize((end * rate).round() as usize, 0.);
        for i in 0..bars * 8 {
            let from = ((start + i as f64 * beat / 2.) * rate).round() as usize;
            let (hz, gain) = if i % 2 == 0 { (60., 0.8) } else { (5000., 0.15) };
            let gain = if (i / 8) % 8 >= 4 { gain * 0.4 } else { gain };
            for (k, v) in out[from..].iter_mut().take(6000).enumerate() {
                let t = k as f64 / rate;
                *v += (gain * (TAU * hz * t).cos() * (-t * 25.).exp()) as f32;
            }
        }
    }

    #[test]
    fn finds_a_steady_tempo_and_its_first_beat() {
        for bpm in [93., 128., 160.] {
            let mut audio = vec![0.; (0.3 * f64::from(RATE)) as usize];
            beats(&mut audio, bpm, 32);
            let grid = mixed(&audio).unwrap();
            assert_eq!(grid.tempos().len(), 1, "{grid:?}");
            assert_eq!(grid.tempos()[0].bpm, bpm);
            assert_eq!(steady(&audio, FASTEST).unwrap(), grid);
            let slow = steady(&audio, 130.).unwrap().tempos()[0].bpm;
            assert_eq!(slow, if bpm > 130. { bpm / 2. } else { bpm });
            let bar = grid.bar_of(0.3);
            assert!((bar - bar.round()).abs() < 0.01, "{bpm}: bar {bar}");
        }
    }

    #[test]
    fn finds_where_the_tempo_changes() {
        let mut audio = Vec::new();
        beats(&mut audio, 128., 24);
        beats(&mut audio, 96., 16);
        beats(&mut audio, 128., 24);
        let grid = mixed(&audio).unwrap();
        let tempos = grid.tempos();
        assert_eq!(tempos.iter().map(|t| t.bpm).collect::<Vec<_>>(), [128., 96., 128.]);
        assert_eq!(tempos[1].bar, 24);
        assert!((tempos[1].at - 45.).abs() < 0.01, "{tempos:?}");
        assert!((tempos[2].at - 85.).abs() < 0.01, "{tempos:?}");
    }

    #[test]
    fn says_nothing_about_silence_or_short_sounds() {
        for genre in Genre::ALL {
            assert!(detect(&vec![0.; RATE as usize * 5], genre).is_none());
        }
    }
}
