//! Draws waveforms. The detailed one is painted straight onto the window every frame, and the small
//! ones are made into pictures once.
use crate::{
    analyse::{DETAIL, OVERVIEW},
    grid::{BEATS_PER_BAR, Grid},
    track::Part,
};
use gpui_kit::*;
use image::{Frame, Rgba, RgbaImage};
use std::sync::Arc;

/// Low, middle and high sounds, in the colours that DJs know from rekordbox.
const LOW: u32 = 0x0a5ae6;
const MIDDLE: u32 = 0xf7a92f;
const HIGH: u32 = 0xfff4e0;
/// The middle sounds where the low ones are behind them.
const BOTH: u32 = 0xb4680c;
/// How tall the middle and high sounds are beside the low ones, or they would hide them.
const TALL: [f32; 3] = [1., 0.78, 0.25];
/// How much of a whole track's picture each of them can take.
const STACK: [f32; 3] = [0.56, 0.28, 0.16];
/// The marks at the ends of a bar line.
const DOWNBEAT: u32 = 0xf02020;
pub const PLAYHEAD: u32 = 0xef4444;
pub const INK: u32 = 0x0a0a0a;

pub fn part_color(part: Part) -> Rgba8 {
    match part {
        Part::Rest => 0x93c5fd,
        Part::Build => 0xfbbf24,
        Part::Section => 0xf97316,
        Part::Intro | Part::Outro => 0xa8a29e,
    }
}
type Rgba8 = u32;

/// A waveform at every zoom level, so that zooming out never skips a peak.
pub struct Levels(Vec<Vec<[u8; 3]>>);

impl Levels {
    pub fn new(detail: Vec<[u8; 3]>) -> Self {
        let mut levels = vec![detail];
        while levels.len() < 9 {
            let last = &levels[levels.len() - 1];
            let next = last
                .chunks(2)
                .map(|c| {
                    let b = c.get(1).unwrap_or(&c[0]);
                    std::array::from_fn(|k| c[0][k].max(b[k]))
                })
                .collect();
            levels.push(next);
        }
        Self(levels)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Lines {
    None,
    Bars,
    Beats,
}

/// Which way the waveform goes from its middle.
#[derive(Clone, Copy, PartialEq)]
pub enum Shape {
    Whole,
    /// Only one half, so that the waveforms of two players can meet.
    Up,
    Down,
}

/// A stretch of the track to draw, and what to draw on it.
pub struct Scene {
    pub shape: Shape,
    pub levels: Option<Arc<Levels>>,
    pub grid: Grid,
    pub duration: f64,
    /// Seconds at the left and right edge.
    pub from: f64,
    pub to: f64,
    /// Coloured stretches, with how strong they are.
    pub parts: Vec<(Part, f64, f64, f32)>,
    pub lines: Lines,
}

fn quad(window: &mut Window, b: Bounds<Pixels>, color: Hsla) {
    window.paint_quad(fill(b, color));
}

impl Scene {
    pub fn paint(&self, b: Bounds<Pixels>, window: &mut Window) {
        let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
        if w < 2. || h < 2. || self.to <= self.from {
            return;
        }
        let scale = window.scale_factor();
        // Whole pixels, or neighbouring columns would show a seam between them.
        let snap = |x: f32| (x * scale).round() / scale;
        let x_of = |sec: f64| ((sec - self.from) / (self.to - self.from)) as f32 * w;
        let area = |x0: f32, y: f32, x1: f32, h: f32| {
            Bounds::new(point(b.origin.x + px(x0), b.origin.y + px(y)), size(px(x1 - x0), px(h)))
        };
        window.with_content_mask(Some(ContentMask { bounds: b }), |window| {
            for (part, from, to, strength) in &self.parts {
                let (x0, x1) = (x_of(*from).clamp(0., w), x_of(*to).clamp(0., w));
                if x1 > x0 {
                    let color = Hsla::from(rgb(part_color(*part))).opacity(0.17 * strength);
                    quad(window, area(snap(x0), 0., snap(x1), h), color);
                }
            }
            let lines = |window: &mut Window| {
                self.paint_lines(
                    w,
                    |window, x, alpha, mark| {
                        let x = snap(x);
                        quad(window, area(x, 0., x + 1., h), white().opacity(alpha));
                        let Some(mark) = mark else { return };
                        if self.shape != Shape::Down {
                            quad(window, area(x - 2., 0., x + 3., 4.), mark);
                        }
                        if self.shape != Shape::Up {
                            quad(window, area(x - 2., h - 4., x + 3., 4.), mark);
                        }
                    },
                    window,
                );
            };
            // The grid has to be seen on top of the sound to be put right.
            let on_top = self.lines == Lines::Beats;
            if !on_top {
                lines(window);
            }
            if let Some(levels) = &self.levels {
                let per_px = (self.to - self.from) * DETAIL / f64::from(w);
                let level = (per_px.log2().floor().max(0.) as usize).min(levels.0.len() - 1);
                let columns = &levels.0[level];
                let each = f64::from(1 << level) / DETAIL;
                let first = (self.from / each).floor().max(0.) as usize;
                let last = ((self.to / each).ceil().max(0.) as usize).min(columns.len());
                let [low, middle, high, both] =
                    [LOW, MIDDLE, HIGH, BOTH].map(|c| Hsla::from(rgb(c)));
                for (i, column) in columns.iter().enumerate().take(last).skip(first) {
                    let (x0, x1) = (snap(x_of(i as f64 * each)), snap(x_of((i + 1) as f64 * each)));
                    let bar = |window: &mut Window, tall: f32, color: Hsla| {
                        let y = match self.shape {
                            Shape::Whole => (h - tall) / 2.,
                            Shape::Up => h - tall,
                            Shape::Down => 0.,
                        };
                        quad(window, area(x0, y, x1, tall), color);
                    };
                    let [l, m, t] =
                        std::array::from_fn(|k| f32::from(column[k]) / 255. * TALL[k] * h * 0.94);
                    // From the tallest to the shortest, so that nothing is hidden.
                    if m > l {
                        bar(window, m, middle);
                    }
                    if l > m || m < 1. {
                        bar(window, l.max(1.), low);
                    }
                    bar(window, l.min(m), both);
                    if t >= 0.5 {
                        bar(window, t, high);
                    }
                }
            }
            if on_top {
                lines(window);
            }
        });
    }

    fn paint_lines(
        &self,
        w: f32,
        line: impl Fn(&mut Window, f32, f32, Option<Hsla>),
        window: &mut Window,
    ) {
        if self.lines == Lines::None {
            return;
        }
        let x_of = |sec: f64| ((sec - self.from) / (self.to - self.from)) as f32 * w;
        let tempo = self.grid.tempo_at((self.from + self.to) / 2.);
        let bar_px = (tempo.bar_sec() / (self.to - self.from)) as f32 * w;
        let first = self.grid.bar_of(self.from.max(0.)).floor().max(0.) as i32;
        let last = self.grid.bar_of(self.to.min(self.duration)).ceil() as i32;
        for bar in first..=last {
            let phrase = bar % 4 == 0;
            if bar_px < 14. && !phrase || bar_px < 3. && bar % 16 != 0 {
                continue;
            }
            let at = self.grid.bar(bar);
            let strong = self.lines == Lines::Beats;
            let alpha = if strong {
                if phrase { 0.95 } else { 0.7 }
            } else if phrase {
                0.3
            } else {
                0.16
            };
            line(window, x_of(at), alpha, strong.then(|| rgb(DOWNBEAT).into()));
            if strong && bar_px > 40. {
                for beat in 1..BEATS_PER_BAR {
                    let at =
                        self.grid.at(f64::from(bar) + f64::from(beat) / f64::from(BEATS_PER_BAR));
                    line(window, x_of(at), 0.28, Some(white().opacity(0.45)));
                }
            }
        }
    }
}

/// A whole track as a picture, which is much cheaper to show than to paint. The sounds are stacked
/// from the bottom, with the low ones first.
pub fn picture(overview: &[[u8; 3]], height: u32) -> Arc<RenderImage> {
    let mut picture = RgbaImage::new(OVERVIEW as u32, height);
    for (x, column) in overview.iter().enumerate().take(OVERVIEW) {
        let mut from = 0.;
        for ((loud, share), tone) in column.iter().zip(STACK).zip([LOW, MIDDLE, HIGH]) {
            let least = if from == 0. { 1. } else { 0. };
            let to = from + (f32::from(*loud) / 255. * share * height as f32).max(least);
            for y in from.round() as u32..(to.round() as u32).min(height) {
                // Blue first, which is the order the window wants.
                let [_, r, g, b] = tone.to_be_bytes();
                picture.put_pixel(x as u32, height - 1 - y, Rgba([b, g, r, 255]));
            }
            from = to;
        }
    }
    Arc::new(RenderImage::new(vec![Frame::new(picture)]))
}
