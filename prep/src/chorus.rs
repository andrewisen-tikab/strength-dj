//! Finds the choruses of a song with verses: music that comes back, is among the loudest there is,
//! and starts with a change.
use crate::{
    analyse::{band, running_power},
    decode::RATE,
    grid::Grid,
};
use std::f64::consts::TAU;

/// How many bars have to come back.
const LENGTH: usize = 8;
/// Two choruses are at least this far apart, in bars.
const APART: usize = 16;
/// Nothing earlier is taken for a chorus, in bars, since a rest loop has to fit before it.
const FIRST: usize = 12;
/// Where the ranges of pitch that are compared meet, in Hz.
const EDGES: [f32; 5] = [120., 300., 600., 1200., 2500.];
const PITCHES: usize = 12;

/// How each bar of a song sounds.
struct Bars {
    /// How strong the twelve notes are on each beat, as one direction of length 1.
    chords: Vec<Vec<f64>>,
    /// How loud each range of pitch is, compared with the rest of the song.
    sound: Vec<Vec<f64>>,
    /// How loud it is, where 0 is a loud bar of this song.
    loud: Vec<f64>,
}

/// The bars where the choruses start, or nothing if no music comes back.
pub fn find(mono: &[f32], grid: &Grid, count: usize) -> Vec<usize> {
    if count < FIRST + 2 * LENGTH {
        return Vec::new();
    }
    choose(&Bars::new(mono, grid, count))
}

impl Bars {
    fn new(mono: &[f32], grid: &Grid, count: usize) -> Self {
        let line = |bar: usize| grid.bar(bar as i32);
        let notes = notes(mono);
        let chords = (0..count).map(|bar| {
            let beats = (0..4).flat_map(|beat| {
                let at = |beat: usize| grid.at(bar as f64 + beat as f64 / 4.) * NOTES;
                let from = (at(beat) as usize).min(notes.len().saturating_sub(1));
                let to = (at(beat + 1) as usize).clamp(from + 1, notes.len().max(from + 1));
                let part = notes.get(from..to).unwrap_or_default();
                let sum = (0..PITCHES).map(|p| part.iter().map(|n| n[p]).sum()).collect();
                unit(sum)
            });
            unit(beats.collect())
        });
        let mut edges: Vec<Option<f32>> = EDGES.iter().copied().map(Some).collect();
        edges.insert(0, None);
        edges.push(None);
        let level = |power: &[f64], bar: usize| {
            let at = |sec: f64| ((sec * f64::from(RATE)) as usize).min(power.len() - 1);
            let (from, to) = (at(line(bar)), at(line(bar + 1)));
            ((power[to] - power[from]) / (to - from).max(1) as f64 + 1e-9).ln()
        };
        let ranges: Vec<Vec<f64>> = edges
            .windows(2)
            .map(|e| {
                let power = running_power(&band(mono, e[0], e[1]));
                let all: Vec<f64> = (0..count).map(|bar| level(&power, bar)).collect();
                let mean = mean(&all);
                let spread = all.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / count as f64;
                all.iter().map(|v| (v - mean) / (spread.sqrt() + 0.3)).collect()
            })
            .collect();
        let power = running_power(mono);
        let mut loud: Vec<f64> = (0..count).map(|bar| level(&power, bar) / 2.).collect();
        let mut sorted = loud.clone();
        sorted.sort_by(f64::total_cmp);
        loud.iter_mut().for_each(|l| *l -= sorted[count * 9 / 10]);
        Self {
            chords: chords.collect(),
            sound: (0..count).map(|bar| ranges.iter().map(|r| r[bar]).collect()).collect(),
            loud,
        }
    }

    /// How alike two bars are, from 0 to 1.
    fn alike(&self, a: usize, b: usize) -> f64 {
        let chords: f64 = self.chords[a].iter().zip(&self.chords[b]).map(|(a, b)| a * b).sum();
        let apart = self.sound[a].iter().zip(&self.sound[b]).map(|(a, b)| (a - b).powi(2));
        let apart = apart.sum::<f64>() / self.sound[a].len().max(1) as f64;
        0.6 * chords + 0.4 * (-apart / 1.5).exp()
    }

    /// How much the sound changes at a bar line, and how much louder it gets.
    fn change(&self, at: usize) -> (f64, f64) {
        if at < 4 || at + 4 > self.loud.len() {
            return (0., 0.);
        }
        let ranges = self.sound[at].len();
        let level = |from: usize, k: usize| self.sound[from..from + 4].iter().map(|s| s[k]).sum();
        let sound = |k: usize| -> f64 {
            let (before, after): (f64, f64) = (level(at - 4, k), level(at, k));
            (after - before).abs() / 4.
        };
        let louder = mean(&self.loud[at..at + 4]) - mean(&self.loud[at - 4..at]);
        ((0..ranges).map(sound).sum::<f64>() / ranges.max(1) as f64, louder)
    }

    /// How much like a chorus some bars are, leaving out whether they come back.
    fn lift(&self, at: usize) -> f64 {
        let (sound, louder) = self.change(at);
        // A quiet verse after a quieter intro changes more than any chorus, so change has a limit.
        2. * mean(&self.loud[at..at + LENGTH]).max(-1.) + sound.min(0.35) + louder.clamp(-0.2, 0.2)
    }
}

fn choose(bars: &Bars) -> Vec<usize> {
    let count = bars.loud.len() + 1 - LENGTH;
    let same = |a: usize, b: usize| {
        (0..LENGTH).map(|i| bars.alike(a + i, b + i)).sum::<f64>() / LENGTH as f64
    };
    let table: Vec<Vec<f64>> =
        (0..count).map(|a| (0..count).map(|b| same(a, b)).collect()).collect();
    // Most songs keep to a few chords, so what matters is being more alike than usual.
    let mut usual: Vec<f64> = table.iter().flatten().copied().collect();
    usual.sort_by(f64::total_cmp);
    let usual = usual[usual.len() / 2];
    let more = |a: usize, b: usize| (table[a][b] - usual) / (1. - usual).max(1e-6);
    let lift: Vec<f64> = (0..count).map(|at| bars.lift(at)).collect();

    let mut best: Option<(f64, Vec<usize>)> = None;
    for at in FIRST..count.saturating_sub(4) {
        // Where the same music plays again, the closest matches first.
        let mut again: Vec<(usize, f64)> =
            (FIRST..count).map(|b| (b, more(at, b))).filter(|m| m.1 > 0.4).collect();
        again.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut all = vec![(at, 1.)];
        for (b, like) in again {
            if all.len() < 6 && all.iter().all(|(a, _)| a.abs_diff(b) >= APART) {
                all.push((b, like));
            }
        }
        let others = &all[1..];
        if others.is_empty() {
            continue;
        }
        let close: Vec<f64> = others.iter().take(2).map(|o| o.1).collect();
        let lifts: Vec<f64> = others.iter().map(|o| lift[o.0]).collect();
        let score =
            mean(&close) + 0.5 * lift[at] + 0.5 * mean(&lifts) + 0.06 * all.len().min(4) as f64;
        if best.as_ref().is_none_or(|b| score > b.0) {
            best = Some((score, all.into_iter().map(|a| a.0).collect()));
        }
    }
    let Some((_, mut all)) = best else { return Vec::new() };
    all.sort_unstable();
    settle(bars, all)
}

/// The same music is as alike a bar early or late, so all of them move to where the most happens.
fn settle(bars: &Bars, all: Vec<usize>) -> Vec<usize> {
    let moved = |by: isize| -> Vec<usize> {
        all.iter()
            .filter_map(|at| at.checked_add_signed(by))
            .filter(|at| *at >= 4 && at + 4 <= bars.loud.len())
            .collect()
    };
    let happens = |by: isize| {
        let each: Vec<f64> = moved(by)
            .into_iter()
            .map(|at| {
                let (sound, louder) = bars.change(at);
                let step = (bars.loud[at] - bars.loud[at - 1]).clamp(-0.5, 0.5);
                sound + louder + step
            })
            .collect();
        mean(&each) - 0.05 * by.unsigned_abs() as f64
    };
    let by = (-2..=2).max_by(|a, b| happens(*a).total_cmp(&happens(*b))).unwrap_or(0);
    moved(by)
}

fn mean(all: &[f64]) -> f64 {
    all.iter().sum::<f64>() / all.len().max(1) as f64
}

fn unit(mut all: Vec<f64>) -> Vec<f64> {
    let length = all.iter().map(|v| v * v).sum::<f64>().sqrt() + 1e-9;
    all.iter_mut().for_each(|v| *v /= length);
    all
}

/// Moments a second in `notes`.
const NOTES: f64 = 10.;
const WINDOW: usize = 4096;

/// How strong each of the twelve notes is over time, whatever octave it is in.
fn notes(mono: &[f32]) -> Vec<[f64; PITCHES]> {
    const LESS: usize = 4;
    let rate = f64::from(RATE) / LESS as f64;
    let low = band(mono, None, Some(2500.));
    let low: Vec<f64> = low.chunks(LESS).map(|c| f64::from(c[0])).collect();
    let pitch = |i: usize| {
        let hz = i as f64 * rate / WINDOW as f64;
        let note = (12. * (hz / 440.).log2()).round() as i32;
        (80. ..2000.).contains(&hz).then(|| note.rem_euclid(PITCHES as i32) as usize)
    };
    let pitches: Vec<Option<usize>> =
        (0..WINDOW / 2).map(|i| if i == 0 { None } else { pitch(i) }).collect();
    let round: Vec<f64> =
        (0..WINDOW).map(|i| 0.5 - 0.5 * (TAU * i as f64 / WINDOW as f64).cos()).collect();
    let count = (low.len() as f64 / rate * NOTES) as usize;
    (0..count)
        .map(|n| {
            let from = (n as f64 / NOTES * rate) as usize;
            let mut re: Vec<f64> =
                (0..WINDOW).map(|i| low.get(from + i).unwrap_or(&0.) * round[i]).collect();
            let mut im = vec![0.; WINDOW];
            transform(&mut re, &mut im);
            let mut sum = [0.; PITCHES];
            for (i, pitch) in pitches.iter().enumerate() {
                if let Some(pitch) = pitch {
                    sum[*pitch] += re[i] * re[i] + im[i] * im[i];
                }
            }
            sum.map(f64::sqrt)
        })
        .collect()
}

/// A Fourier transform in place, for lengths that are a power of two.
fn transform(re: &mut [f64], im: &mut [f64]) {
    let count = re.len();
    let bits = count.trailing_zeros();
    for i in 0..count {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut size = 2;
    while size <= count {
        let half = size / 2;
        for k in 0..half {
            let (sin, cos) = (-TAU * k as f64 / size as f64).sin_cos();
            for a in (k..count).step_by(size) {
                let b = a + half;
                let (x, y) = (re[b] * cos - im[b] * sin, re[b] * sin + im[b] * cos);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                (re[a], im[a]) = (re[a] + x, im[a] + y);
            }
        }
        size *= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bars from `(how many, first chord, loudness)`. Every bar has another chord than the last.
    fn song(parts: &[(usize, usize, f64)]) -> Bars {
        let mut bars = Bars { chords: Vec::new(), sound: Vec::new(), loud: Vec::new() };
        for (count, chord, loud) in parts {
            for i in 0..*count {
                let mut notes = vec![0.; PITCHES];
                notes[(chord + i % 4 * 5) % PITCHES] = 1.;
                bars.chords.push(notes);
                bars.sound.push(vec![loud * 2.; 6]);
                bars.loud.push(*loud);
            }
        }
        bars
    }

    #[test]
    fn finds_the_loud_part_that_comes_back() {
        let (verse, chorus) = ((16, 0, -0.4), (8, 3, 0.));
        let bars = song(&[(8, 1, -0.9), verse, chorus, verse, chorus, (8, 6, -0.6), chorus]);
        assert_eq!(choose(&bars), [24, 48, 64]);
    }

    #[test]
    fn hears_which_note_is_played() {
        let tone = |hz: f64| -> Vec<f32> {
            let at = |i: u32| (TAU * hz * f64::from(i) / f64::from(RATE)).sin() as f32 * 0.5;
            (0..RATE * 2).map(at).collect()
        };
        for (hz, note) in [(440., 0), (880., 0), (261.63, 3)] {
            let heard = notes(&tone(hz))[5];
            let top = (0..PITCHES).max_by(|a, b| heard[*a].total_cmp(&heard[*b]));
            assert_eq!(top, Some(note), "{hz}");
        }
    }
}
