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

/// Low, middle and high sounds, each drawn over the last.
const TONES: [u32; 3] = [0x4f4f4f, 0xa3a3a3, 0xfafafa];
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

/// A stretch of the track to draw, and what to draw on it.
pub struct Scene {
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
            self.paint_lines(
                w,
                |window, x, wide, alpha| {
                    quad(window, area(snap(x), 0., snap(x) + wide, h), white().opacity(alpha));
                },
                window,
            );
            if let Some(levels) = &self.levels {
                let per_px = (self.to - self.from) * DETAIL / f64::from(w);
                let level = (per_px.log2().floor().max(0.) as usize).min(levels.0.len() - 1);
                let columns = &levels.0[level];
                let each = f64::from(1 << level) / DETAIL;
                let first = (self.from / each).floor().max(0.) as usize;
                let last = ((self.to / each).ceil().max(0.) as usize).min(columns.len());
                for (k, tone) in TONES.iter().enumerate() {
                    let color: Hsla = rgb(*tone).into();
                    for (i, column) in columns.iter().enumerate().take(last).skip(first) {
                        let tall = f32::from(column[k]) / 255. * h * 0.94;
                        if tall < 0.5 && k > 0 {
                            continue;
                        }
                        let (x0, x1) =
                            (snap(x_of(i as f64 * each)), snap(x_of((i + 1) as f64 * each)));
                        let tall = tall.max(1.);
                        quad(window, area(x0, (h - tall) / 2., x1, tall), color);
                    }
                }
            }
        });
    }

    fn paint_lines(&self, w: f32, line: impl Fn(&mut Window, f32, f32, f32), window: &mut Window) {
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
                if phrase { 0.85 } else { 0.6 }
            } else if phrase {
                0.3
            } else {
                0.16
            };
            line(window, x_of(at), 1., alpha);
            if strong && bar_px > 40. {
                for beat in 1..BEATS_PER_BAR {
                    let at =
                        self.grid.at(f64::from(bar) + f64::from(beat) / f64::from(BEATS_PER_BAR));
                    line(window, x_of(at), 1., 0.24);
                }
            }
        }
    }
}

/// A whole track as a picture, which is much cheaper to show than to paint.
pub fn picture(overview: &[[u8; 3]], height: u32) -> Arc<RenderImage> {
    let mut picture = RgbaImage::new(OVERVIEW as u32, height);
    let middle = (f64::from(height) - 1.) / 2.;
    for (x, column) in overview.iter().enumerate().take(OVERVIEW) {
        for (k, tone) in TONES.iter().enumerate() {
            let half = (f64::from(column[k]) / 255. * middle).max(if k == 0 { 0.5 } else { -1. });
            for y in 0..height {
                if (f64::from(y) - middle).abs() <= half {
                    // Blue first, which is the order the window wants.
                    let [_, r, g, b] = tone.to_be_bytes();
                    picture.put_pixel(x as u32, y, Rgba([b, g, r, 255]));
                }
            }
        }
    }
    Arc::new(RenderImage::new(vec![Frame::new(picture)]))
}
