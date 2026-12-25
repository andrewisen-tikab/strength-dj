//! Follows the beat of a band, which is never quite steady.
use crate::grid::Grid;

/// How much the time between beats may differ from the usual. Higher is stricter.
const STRICT: f64 = 300.;
/// The grid may be this far from a beat before it gets a new tempo, in seconds.
const NEAR: f64 = 0.02;

/// The moments of the beats, from how sharply the sound grows `rate` times a second.
pub fn beats(onsets: &[f32], rate: f64, bpm: f64) -> Vec<f64> {
    let period = 60. / bpm * rate;
    let around = rate as usize / 2;
    let sums: Vec<f64> = std::iter::once(0.)
        .chain(onsets.iter().scan(0., |sum, v| {
            *sum += f64::from(*v);
            Some(*sum)
        }))
        .collect();
    let mut sharp: Vec<f64> = onsets
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let (from, to) = (i.saturating_sub(around), (i + around).min(onsets.len()));
            (f64::from(*v) - (sums[to] - sums[from]) / (to - from).max(1) as f64).max(0.)
        })
        .collect();
    let power = sharp.iter().map(|v| v * v).sum::<f64>() / sharp.len().max(1) as f64;
    sharp.iter_mut().for_each(|v| *v /= power.sqrt() + 1e-9);

    // The best way to get to each moment, from a beat about one period before it.
    let steps: Vec<(usize, f64)> = ((period * 0.7) as usize..=(period * 1.4) as usize)
        .map(|lag| (lag, -STRICT * (lag as f64 / period).ln().powi(2)))
        .collect();
    let mut score = vec![0f64; sharp.len()];
    let mut came_from: Vec<Option<usize>> = vec![None; sharp.len()];
    for i in 0..sharp.len() {
        let before = steps
            .iter()
            .filter_map(|(lag, price)| Some((i.checked_sub(*lag)?, price)))
            .map(|(j, price)| (j, score[j] + price))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .filter(|b| b.1 > 0.);
        score[i] = sharp[i] + before.map_or(0., |b| b.1);
        came_from[i] = before.map(|b| b.0);
    }
    let end = sharp.len().saturating_sub(2 * period as usize);
    let mut at = (end..sharp.len()).max_by(|a, b| score[*a].total_cmp(&score[*b]));
    let mut found = Vec::new();
    while let Some(i) = at {
        found.push(i as f64 / rate);
        at = came_from[i];
    }
    found.reverse();
    found
}

/// A beatgrid through every bar line, with a new tempo only where the last one no longer fits.
pub fn grid(bars: &[f64]) -> Option<Grid> {
    const PHRASE: usize = 4;
    let last = bars.len().checked_sub(1).filter(|l| *l >= PHRASE)?;
    let fits = |from: usize, to: usize| {
        let bar = (bars[to] - bars[from]) / (to - from) as f64;
        (from..to).all(|i| (bars[from] + (i - from) as f64 * bar - bars[i]).abs() < NEAR)
    };
    let mut grid: Option<Grid> = None;
    let mut from = 0;
    while from < last {
        let mut to = (from + PHRASE).min(last);
        while to + PHRASE <= last && fits(from, to + PHRASE) {
            to += PHRASE;
        }
        // A few bars at the very end have too little to go by.
        if last - to < PHRASE {
            to = last;
        }
        let bpm = 240. * (to - from) as f64 / (bars[to] - bars[from]);
        grid = Some(match grid {
            Some(grid) => grid.with_change(bars[from], bpm),
            None => Grid::steady(bpm, bars[from]),
        });
        from = to;
    }
    grid
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_a_band_that_speeds_up() {
        let rate = 200_f64;
        let mut real = vec![0.5];
        while real[real.len() - 1] < 120. {
            let at = real[real.len() - 1];
            real.push(at + 60. / (116. + at / 20.));
        }
        let mut onsets = vec![0f32; 121 * 200];
        for (i, at) in real.iter().enumerate() {
            onsets[(at * rate).round() as usize] = if i % 2 == 0 { 1. } else { 0.6 };
        }
        let found = beats(&onsets, rate, 119.);
        for at in &real[2..real.len() - 2] {
            let off = found.iter().map(|f| (f - at).abs()).fold(1., f64::min);
            assert!(off < 0.02, "{at}: {off}");
        }
        let bars: Vec<f64> = real.iter().copied().step_by(4).collect();
        let grid = grid(&bars).unwrap();
        assert!((2..15).contains(&grid.tempos().len()), "{grid:?}");
        for at in &bars[..bars.len() - 4] {
            let bar = grid.bar_of(*at);
            assert!((bar - bar.round()).abs() < 0.015, "{at}: bar {bar}");
        }
    }
}
