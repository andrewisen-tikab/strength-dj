//! Plays two tracks at once, with loops and jumps that land on the exact sample.
use crate::{
    decode::{Audio, RATE},
    grid::{BEATS_PER_BAR, Grid},
};
use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::{
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

/// From and to, in seconds.
pub type Span = (f64, f64);

/// Leaves the loop after a while and carries on somewhere else, on an exact sample.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Jump {
    /// Seconds of music left before it.
    left: f64,
    to: f64,
}

/// Where some sound that is fading out is, and how much of the fade is left, in seconds.
#[derive(Clone, Copy, Debug)]
struct Tail {
    pos: f64,
    left: f64,
    whole: f64,
}

struct Deck {
    audio: Option<Arc<Audio>>,
    grid: Option<Grid>,
    /// Seconds into the track of the next sample to play.
    pos: f64,
    playing: bool,
    loops: [Option<Span>; 2],
    jump: Option<Jump>,
    /// How fast it goes through the track, where 1 is its own tempo.
    speed: f64,
    /// How far the sound is ahead of `pos`, in seconds. At another tempo the sound still plays at its
    /// own pitch, so it drifts, and now and then skips or repeats a little to catch up.
    lag: f64,
    /// What played before a jump, fading out so that it does not click.
    tail: Option<Tail>,
    gain: f32,
    /// Where the volume is going, and how much it changes a second.
    fade: (f32, f32),
    stop_when_silent: bool,
    beat: i64,
}

/// How loud each deck is with the crossfader somewhere from 0 to 1. Both are full in the middle, and
/// going to one side only turns the other down.
fn sides(cross: f32) -> [f32; 2] {
    [2. * (1. - cross), 2. * cross].map(|v| v.clamp(0., 1.))
}

/// How much of the way the crossfader's volumes change in a second, so that moving it never clicks.
const SMOOTH: f32 = 30.;
/// How fast the limiter lets go again, in volume a second.
const RECOVER: f32 = 1.5;

/// Seconds the sound before and after a jump overlap.
const SEAM: f64 = 0.006;
/// How far the sound may drift from the beat at another tempo, in seconds.
const DRIFT: f64 = 0.015;
/// Seconds the sound overlaps when it catches up.
const MELD: f64 = 0.01;
/// Samples between looking at how a synced deck is keeping up.
const LOOK: usize = 256;
/// A synced deck that is further off than this jumps into place, in seconds.
const FAR: f64 = 0.02;

impl Default for Deck {
    fn default() -> Self {
        Self {
            audio: None,
            grid: None,
            pos: 0.,
            playing: false,
            loops: [None; 2],
            jump: None,
            speed: 1.,
            lag: 0.,
            tail: None,
            gain: 0.,
            fade: (0., 0.),
            stop_when_silent: false,
            beat: 0,
        }
    }
}

impl Deck {
    fn sample(audio: &Audio, pos: f64) -> [f32; 2] {
        let at = pos * f64::from(RATE);
        let i = at.floor();
        let t = (at - i) as f32;
        let frame = |k: i64| -> [f32; 2] {
            let frame = usize::try_from(i as i64 + k).ok().and_then(|i| audio.frames.get(i));
            frame.map_or([0.; 2], |f| f.map(|v| f32::from(v) / 32768.))
        };
        let (a, b, c, d) = (frame(-1), frame(0), frame(1), frame(2));
        // A smooth curve through four samples, for outputs that don't run at 44.1 kHz.
        std::array::from_fn(|k| {
            let c1 = 0.5 * (c[k] - a[k]);
            let c2 = a[k] - 2.5 * b[k] + 2. * c[k] - 0.5 * d[k];
            let c3 = 0.5 * (d[k] - a[k]) + 1.5 * (b[k] - c[k]);
            ((c3 * t + c2) * t + c1) * t + b[k]
        })
    }

    /// The next sample. Also says when a beat starts, and whether it is the first of its bar.
    fn next(&mut self, step: f64) -> ([f32; 2], Option<bool>) {
        let Some(audio) = self.audio.as_ref().filter(|_| self.playing) else {
            return ([0.; 2], None);
        };
        let mut out = Self::sample(audio, self.pos + self.lag);
        if let Some(Tail { pos, left, whole }) = self.tail {
            let old = Self::sample(audio, pos);
            let share = (left / whole) as f32;
            for k in 0..2 {
                out[k] = out[k] * (1. - share) + old[k] * share;
            }
            self.tail = (left > step).then_some(Tail { pos: pos + step, left: left - step, whole });
        }
        let (to, speed) = self.fade;
        let most = speed * step as f32;
        self.gain += (to - self.gain).clamp(-most, most);
        let out = out.map(|v| v * self.gain);

        let mut beat = None;
        if let Some(grid) = &self.grid {
            let beats = grid.bar_of(self.pos) * f64::from(BEATS_PER_BAR) + 1e-6;
            let now = beats.floor() as i64;
            if now != self.beat {
                // Starting in the middle of a beat is not the start of that beat.
                let late = self.beat == i64::MIN && beats - beats.floor() > 0.1;
                self.beat = now;
                beat = (!late).then_some(now % i64::from(BEATS_PER_BAR) == 0);
            }
        }

        let was = self.pos;
        let sound = was + self.lag + step;
        let moved = step * self.speed;
        self.pos += moved;
        self.lag += step - moved;
        let mut jumped = false;
        if let Some(jump) = &mut self.jump {
            jump.left -= moved;
            if jump.left <= 0. {
                self.pos = jump.to - jump.left;
                self.jump = None;
                jumped = true;
            }
        }
        if !jumped {
            for (from, to) in self.loops.into_iter().flatten() {
                if was >= from && was < to && self.pos >= to {
                    self.pos -= to - from;
                    jumped = true;
                    break;
                }
            }
        }
        if jumped {
            self.tail = Some(Tail { pos: sound, left: SEAM, whole: SEAM });
            self.beat = i64::MIN;
        } else if self.tail.is_none()
            && (self.lag.abs() > DRIFT || self.speed == 1. && self.lag != 0.)
        {
            let lag = if self.speed == 1. { 0. } else { Self::alike(audio, self.pos, self.lag) };
            self.tail = Some(Tail { pos: self.pos + self.lag, left: MELD, whole: MELD });
            self.lag = lag;
        }
        if self.pos >= audio.seconds() || (self.stop_when_silent && self.gain == 0.) {
            self.playing = false;
            self.jump = None;
        }
        (out, beat)
    }

    /// Where the sound is most like it is now, on the other side of the beat it has drifted from.
    fn alike(audio: &Audio, pos: f64, lag: f64) -> f64 {
        let index = |sec: f64| (sec * f64::from(RATE)).round() as i64;
        let at = |i: i64| {
            let frame = usize::try_from(i).ok().and_then(|i| audio.frames.get(i));
            frame.map_or(0, |f| i64::from(f[0]) + i64::from(f[1]))
        };
        let (now, length) = (index(pos + lag), index(MELD));
        let (far, near) = (index(-DRIFT * lag.signum()), index(0.2 * DRIFT * lag.signum()));
        let beat = index(pos);
        (far.min(near)..=far.max(near))
            .step_by(2)
            .min_by_key(|by| {
                let apart = |i: i64| (at(now + i) - at(beat + by + i)).abs();
                (0..length).step_by(4).map(apart).sum::<i64>()
            })
            .map_or(0., |by| by as f64 / f64::from(RATE))
    }

    /// Beats a second, and how many beats into the track it is.
    fn beats(&self) -> Option<(f64, f64)> {
        let grid = self.grid.as_ref().filter(|_| self.audio.is_some())?;
        let rate = grid.tempo_at(self.pos).bpm / 60.;
        Some((rate, grid.bar_of(self.pos) * f64::from(BEATS_PER_BAR)))
    }

    /// Moves a little without being heard to, and stays in a loop it is in.
    fn shift(&mut self, by: f64) {
        self.tail = Some(Tail { pos: self.pos + self.lag, left: SEAM, whole: SEAM });
        let inside = self.loops.into_iter().flatten().find(|(a, z)| (*a..*z).contains(&self.pos));
        self.pos = match inside.filter(|_| self.jump.is_none()) {
            Some((a, z)) => a + (self.pos + by - a).rem_euclid(z - a),
            None => (self.pos + by).max(0.),
        };
        if let Some(jump) = &mut self.jump {
            jump.left -= by;
        }
    }

    /// Goes at the other deck's tempo, and with its beats when both are playing.
    fn follow(&mut self, other: &Self) {
        let Some(((rate, beat), (other_rate, other_beat))) = self.beats().zip(other.beats()) else {
            self.speed = 1.;
            return;
        };
        let mut speed = other_rate * other.speed / rate;
        // Twice or half the tempo has the same beat, and is closer to how the track should sound.
        let mut times = 1.;
        while speed > std::f64::consts::SQRT_2 {
            (speed, times) = (speed / 2., times / 2.);
        }
        while speed < std::f64::consts::FRAC_1_SQRT_2 {
            (speed, times) = (speed * 2., times * 2.);
        }
        if self.playing && other.playing {
            let off = other_beat * times - beat;
            let late = (off - off.round()) / rate;
            if late.abs() > FAR {
                self.shift(late);
            } else {
                speed *= 1. + (late * 4.).clamp(-0.04, 0.04);
            }
        }
        self.speed = speed;
    }
}

struct Click {
    /// Seconds since it started.
    at: f64,
    accent: bool,
}

struct Mixer {
    decks: [Deck; 2],
    /// The volumes that the crossfader asks for, and what they are right now.
    sides: [f32; 2],
    levels: [f32; 2],
    /// How much is taken off so that two loud tracks together do not distort.
    limit: f32,
    metronome: bool,
    /// The deck that goes at the other one's tempo.
    synced: Option<usize>,
    click: Option<Click>,
    /// Where each deck was at the start of the last piece of sound, and when that is heard.
    heard: Option<([f64; 2], Instant)>,
    silent: bool,
    fault: Option<String>,
}

impl Default for Mixer {
    fn default() -> Self {
        Self {
            decks: Default::default(),
            sides: sides(0.5),
            levels: sides(0.5),
            limit: 0.,
            metronome: false,
            synced: None,
            click: None,
            heard: None,
            silent: false,
            fault: None,
        }
    }
}

impl Mixer {
    fn keep_up(&mut self) {
        let [a, b] = &mut self.decks;
        match self.synced {
            Some(0) => a.follow(b),
            Some(_) => b.follow(a),
            None => {}
        }
    }

    fn render(&mut self, out: &mut [f32], channels: usize, rate: f64) {
        let step = 1. / rate;
        for (i, frame) in out.chunks_mut(channels).enumerate() {
            if i % LOOK == 0 {
                self.keep_up();
            }
            let mut sum = [0f32; 2];
            for (i, deck) in self.decks.iter_mut().enumerate() {
                let (sound, beat) = deck.next(step);
                let level = &mut self.levels[i];
                *level +=
                    (self.sides[i] - *level).clamp(-SMOOTH * step as f32, SMOOTH * step as f32);
                sum[0] += sound[0] * *level;
                sum[1] += sound[1] * *level;
                if let Some(accent) = beat.filter(|_| self.metronome) {
                    self.click = Some(Click { at: 0., accent });
                }
            }
            if let Some(click) = &mut self.click {
                let hz = if click.accent { 1760. } else { 1175. };
                let wave = (std::f64::consts::TAU * hz * click.at).sin() * (-click.at * 90.).exp();
                sum = sum.map(|v| v * 0.8 + wave as f32 * 0.5);
                click.at += step;
                if click.at > 0.06 {
                    self.click = None;
                }
            }
            let over = 1. - 1. / sum[0].abs().max(sum[1].abs()).max(1.);
            self.limit = over.max(self.limit - RECOVER * step as f32);
            sum = sum.map(|v| v * (1. - self.limit));
            if self.silent {
                sum = [0.; 2];
            }
            for (k, v) in frame.iter_mut().enumerate() {
                *v = match (channels, k) {
                    (1, _) => (sum[0] + sum[1]) / 2.,
                    (_, 0 | 1) => sum[k],
                    _ => 0.,
                }
                .clamp(-1., 1.);
            }
        }
    }
}

/// What a deck is doing right now, as heard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub pos: f64,
    pub playing: bool,
    /// Seconds until a planned jump.
    pub jump_in: Option<f64>,
    /// How loud it is, with the crossfader and any fade.
    pub level: f32,
    /// How fast it goes, where 1 is the track's own tempo.
    pub speed: f64,
}

impl Default for View {
    fn default() -> Self {
        Self { pos: 0., playing: false, jump_in: None, level: 0., speed: 1. }
    }
}

pub struct Engine {
    mixer: Arc<Mutex<Mixer>>,
    stream: Option<cpal::Stream>,
    tried: Option<Instant>,
}

impl Engine {
    /// `STRENGTH_DJ_SILENT` runs everything as usual without making a sound, for tests.
    pub fn new() -> Self {
        let mixer =
            Mixer { silent: std::env::var_os("STRENGTH_DJ_SILENT").is_some(), ..Mixer::default() };
        Self { mixer: Arc::new(Mutex::new(mixer)), stream: None, tried: None }
    }

    fn lock(&self) -> MutexGuard<'_, Mixer> {
        self.mixer.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn deck<T>(&self, deck: usize, change: impl FnOnce(&mut Deck) -> T) -> T {
        change(&mut self.lock().decks[deck])
    }

    fn open(&self) -> Result<cpal::Stream> {
        let device =
            cpal::default_host().default_output_device().context("No sound output found")?;
        let config = device.default_output_config()?.config();
        let (channels, rate) = (usize::from(config.channels), f64::from(config.sample_rate));
        let mixer = self.mixer.clone();
        let faults = self.mixer.clone();
        let stream = device.build_output_stream(
            config,
            move |out: &mut [f32], info: &cpal::OutputCallbackInfo| {
                let time = info.timestamp();
                let wait = time.playback.duration_since(time.callback).min(Duration::from_secs(1));
                let mut mixer = mixer.lock().unwrap_or_else(PoisonError::into_inner);
                mixer.heard = Some((mixer.decks.each_ref().map(|d| d.pos), Instant::now() + wait));
                mixer.render(out, channels, rate);
            },
            move |error| {
                // The output changed, such as to headphones, and the stream has followed it.
                if error.kind() != cpal::ErrorKind::DeviceChanged {
                    faults.lock().unwrap_or_else(PoisonError::into_inner).fault =
                        Some(error.to_string());
                }
            },
            None,
        )?;
        stream.play()?;
        Ok(stream)
    }

    /// Starts the sound output if there is none, or a new one after a fault.
    pub fn wake(&mut self) -> Result<()> {
        let fault = self.lock().fault.take();
        if fault.is_some() {
            self.stream = None;
        }
        if self.stream.is_some() {
            return Ok(());
        }
        self.tried = Some(Instant::now());
        self.stream = Some(self.open()?);
        Ok(())
    }

    /// Reopens the output after a fault, but not more than once a second.
    pub fn keep_awake(&mut self) {
        let broken = self.lock().fault.is_some() || (self.stream.is_none() && self.tried.is_some());
        if broken && self.tried.is_none_or(|t| t.elapsed() > Duration::from_secs(1)) {
            let _ = self.wake();
        }
    }

    pub fn load(&self, deck: usize, audio: Option<Arc<Audio>>, grid: Grid, pos: f64) {
        let fresh = Deck {
            audio,
            grid: Some(grid),
            pos,
            gain: 1.,
            fade: (1., 0.),
            beat: i64::MIN,
            ..Deck::default()
        };
        // Lets go of the old audio after the lock, since freeing it takes a while.
        let old = self.deck(deck, |d| std::mem::replace(d, fresh));
        drop(old);
    }

    pub fn set_grid(&self, deck: usize, grid: Grid) {
        self.deck(deck, |d| d.grid = Some(grid));
    }

    pub fn set_loops(&self, deck: usize, loops: [Option<Span>; 2]) {
        self.deck(deck, |d| d.loops = loops);
    }

    /// Makes a deck follow the other one's tempo and beats, or neither. The other goes at its own.
    pub fn sync(&self, deck: Option<usize>) {
        let mut mixer = self.lock();
        mixer.synced = deck;
        for (i, d) in mixer.decks.iter_mut().enumerate() {
            if deck != Some(i) {
                d.speed = 1.;
            }
        }
        mixer.keep_up();
    }

    pub fn set_metronome(&self, on: bool) {
        self.lock().metronome = on;
    }

    pub fn play(&mut self, deck: usize) -> Result<()> {
        self.wake()?;
        self.deck(deck, |d| {
            d.playing = d.audio.is_some();
            d.gain = 1.;
            d.fade = (1., 0.);
            d.stop_when_silent = false;
            d.beat = i64::MIN;
        });
        Ok(())
    }

    pub fn pause(&self, deck: usize) {
        self.deck(deck, |d| d.playing = false);
    }

    pub fn seek(&self, deck: usize, pos: f64) {
        self.deck(deck, |d| {
            d.jump = None;
            if d.playing {
                d.tail = Some(Tail { pos: d.pos + d.lag, left: SEAM, whole: SEAM });
            }
            d.lag = 0.;
            d.pos = pos.max(0.);
            d.beat = i64::MIN;
        });
        self.lock().heard = None;
    }

    /// Plans a jump from exactly where the deck is. `plan` gets that position and answers with the
    /// seconds left before the jump, and where it goes.
    pub fn jump(&self, deck: usize, plan: impl FnOnce(f64) -> (f64, f64)) {
        self.deck(deck, |d| {
            let (left, to) = plan(d.pos);
            d.jump = Some(Jump { left, to });
        });
    }

    pub fn cancel_jump(&self, deck: usize) {
        self.deck(deck, |d| d.jump = None);
    }

    /// Moves the crossfader, from 0 for only the first deck to 1 for only the second.
    pub fn set_cross(&self, cross: f32) {
        self.lock().sides = sides(cross);
    }

    /// Puts the crossfader in the middle for a fade, with a deck staying as loud as it was heard.
    pub fn center_cross(&self) {
        let mut mixer = self.lock();
        let levels = mixer.levels;
        for (deck, level) in mixer.decks.iter_mut().zip(levels) {
            deck.gain *= level;
        }
        (mixer.sides, mixer.levels) = (sides(0.5), sides(0.5));
    }

    /// Changes the volume over some seconds, and can stop the deck when it gets to nothing.
    pub fn fade(&self, deck: usize, from: Option<f32>, to: f32, seconds: f32, stop: bool) {
        self.deck(deck, |d| {
            d.gain = from.unwrap_or(d.gain);
            d.fade = (to, 1. / seconds);
            d.stop_when_silent = stop;
        });
    }

    pub fn view(&self, deck: usize) -> View {
        let mixer = self.lock();
        let d = &mixer.decks[deck];
        let level = d.gain * mixer.levels[deck];
        let mut view = View {
            pos: d.pos,
            playing: d.playing,
            jump_in: d.jump.map(|j| j.left),
            level,
            speed: d.speed,
        };
        // What is heard now is a little behind what has been handed to the speakers.
        if let Some((from, at)) = mixer.heard.filter(|_| d.playing) {
            let now = Instant::now();
            let ahead = now.saturating_duration_since(at).as_secs_f64().min(0.2);
            let behind = at.saturating_duration_since(now).as_secs_f64();
            let (ahead, behind) = (ahead * d.speed, behind * d.speed);
            let mut pos = from[deck] + ahead - behind;
            let wrapped = d.loops.into_iter().flatten().find(|(a, z)| {
                d.jump.is_none() && (*a..*z).contains(&d.pos) && (from[deck] >= *a - 1e-9)
            });
            if let Some((a, z)) = wrapped {
                if pos >= z {
                    pos -= z - a;
                } else if pos < a && from[deck] - a < behind {
                    pos = pos.max(a);
                }
            }
            view.pos = pos.max(0.);
            view.jump_in = view.jump_in.map(|left| left + (d.pos - pos).clamp(0., 0.5));
        }
        view
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every sample says where in the track it is, so that seams can be checked exactly.
    fn ramp(seconds: usize) -> Arc<Audio> {
        let frames = (0..seconds * RATE as usize).map(|i| [(i / 441) as i16; 2]).collect();
        Arc::new(Audio { frames })
    }

    fn engine(seconds: usize, pos: f64) -> Engine {
        let engine = Engine { mixer: Arc::default(), stream: None, tried: None };
        engine.load(0, Some(ramp(seconds)), Grid::steady(120., 0.), pos);
        engine.lock().decks[0].playing = true;
        engine
    }

    fn run(engine: &Engine, seconds: f64, rate: f64) -> Vec<f32> {
        let mut out = vec![0.; (seconds * rate).round() as usize * 2];
        engine.lock().render(&mut out, 2, rate);
        out.chunks(2).map(|f| f[0] * 32768. / 100.).collect()
    }

    fn pos(engine: &Engine) -> f64 {
        engine.lock().decks[0].pos
    }

    #[test]
    fn loops_without_drifting() {
        for rate in [44_100., 48_000.] {
            let engine = engine(40, 5.);
            engine.set_loops(0, [Some((4., 8.)), None]);
            run(&engine, 40., rate);
            assert!((pos(&engine) - 5.).abs() < 1e-6, "{}", pos(&engine));
        }
    }

    #[test]
    fn plays_past_a_loop_it_did_not_enter() {
        let engine = engine(40, 9.);
        engine.set_loops(0, [Some((4., 8.)), None]);
        run(&engine, 5., 48_000.);
        assert!((pos(&engine) - 14.).abs() < 1e-6);
    }

    #[test]
    fn a_jump_lands_on_time_even_across_the_loop_end() {
        let engine = engine(40, 7.);
        engine.set_loops(0, [Some((4., 8.)), Some((30., 34.))]);
        engine.jump(0, |pos| (3. + (pos - 7.), 28.));
        let out = run(&engine, 3.5, 48_000.);
        assert!((out[(2.9 * 48_000.) as usize] - 5.9).abs() < 0.02);
        assert!((out[(3.1 * 48_000.) as usize] - 28.1).abs() < 0.02);
        assert!((pos(&engine) - 28.5).abs() < 1e-6);
        run(&engine, 6., 48_000.);
        assert!((pos(&engine) - 30.5).abs() < 1e-6);
    }

    #[test]
    fn stops_at_the_end_and_after_fading_out() {
        let first = engine(2, 1.);
        run(&first, 1.5, 44_100.);
        assert!(!first.view(0).playing);
        let second = engine(9, 1.);
        second.fade(0, None, 0., 2., true);
        run(&second, 1., 44_100.);
        assert!((second.view(0).level - 0.5).abs() < 0.01);
        run(&second, 1.1, 44_100.);
        assert!(!second.view(0).playing);
    }

    #[test]
    fn the_crossfader_turns_down_the_other_deck() {
        let engine = engine(20, 1.);
        engine.load(1, Some(ramp(20)), Grid::steady(120., 0.), 1.);
        engine.lock().decks[1].playing = true;
        let levels = |cross: f32| {
            engine.set_cross(cross);
            run(&engine, 0.1, 44_100.);
            [0, 1].map(|d| engine.view(d).level)
        };
        assert_eq!(levels(0.5), [1., 1.]);
        assert_eq!(levels(0.), [1., 0.]);
        assert_eq!(levels(1.), [0., 1.]);
        assert_eq!(levels(0.75), [0.5, 1.]);
        // A fade starts from what is heard, whatever the crossfader was at.
        engine.center_cross();
        assert_eq!([0, 1].map(|d| engine.view(d).level), [0.5, 1.]);
    }

    #[test]
    fn a_synced_deck_keeps_the_beat_and_its_pitch() {
        // A tone, which would have more or fewer waves a second if it was only played faster.
        let hz = 440.;
        let tone = |i: usize| (i as f64 / f64::from(RATE) * hz * std::f64::consts::TAU).sin();
        let frames = (0..60 * RATE as usize).map(|i| [(tone(i) * 9000.) as i16; 2]).collect();
        let tone = Arc::new(Audio { frames });
        // The last is so fast that the synced one goes at half its beats.
        for bpm in [120., 128., 110., 200.] {
            let engine = engine(60, 3.1);
            engine.load(0, Some(ramp(60)), Grid::steady(bpm, 0.), 3.1);
            engine.load(1, Some(tone.clone()), Grid::steady(120., 0.2), 7.);
            engine.set_cross(1.);
            engine.sync(Some(1));
            engine.lock().decks.iter_mut().for_each(|d| d.playing = true);
            run(&engine, 1., 44_100.);
            let from = engine.lock().decks[1].pos;
            let out = run(&engine, 10., 44_100.);
            let speed = if bpm == 200. { 100. / 120. } else { bpm / 120. };
            let mixer = engine.lock();
            let went = mixer.decks[1].pos - from;
            assert!((went - 10. * speed).abs() < 0.01, "{bpm}: went {went}");
            let [a, b] = mixer.decks.each_ref().map(|d| d.beats().unwrap().1);
            let off = if bpm == 200. { a / 2. - b } else { a - b };
            assert!((off - off.round()).abs() < 0.005, "{bpm}: {a} and {b}");
            assert!(mixer.decks[1].lag.abs() <= DRIFT + 0.001);
            let waves = out.windows(2).filter(|w| w[0] <= 0. && w[1] > 0.).count() as f64;
            assert!((waves / 10. - hz).abs() < 4., "{bpm}: {} waves a second", waves / 10.);
            // It never gets quiet, as it would if the pieces did not fit together.
            let loud = |part: &[f32]| part.iter().fold(0f32, |m, v| m.max(v.abs()));
            let least = out.chunks(441).map(loud).fold(f32::MAX, f32::min);
            assert!(least > 0.9 * loud(&out), "{bpm}: {least} of {}", loud(&out));
        }
    }

    #[test]
    fn a_synced_deck_stays_in_its_loop_and_goes_back_to_its_own_tempo() {
        let engine = engine(60, 1.);
        engine.load(1, Some(ramp(60)), Grid::steady(130., 0.), 9.);
        let bar = 240. / 130.;
        engine.set_loops(1, [Some((4. * bar, 8. * bar)), None]);
        engine.sync(Some(1));
        engine.lock().decks.iter_mut().for_each(|d| d.playing = true);
        for _ in 0..200 {
            run(&engine, 0.2, 48_000.);
            let view = engine.view(1);
            assert!((4. * bar..8. * bar).contains(&view.pos), "{}", view.pos);
            assert!((view.speed - 120. / 130.).abs() < 0.05);
        }
        engine.sync(None);
        run(&engine, 0.1, 48_000.);
        assert_eq!((engine.view(1).speed, engine.lock().decks[1].lag), (1., 0.));
    }

    #[test]
    fn two_loud_tracks_do_not_distort() {
        let engine = Engine { mixer: Arc::default(), stream: None, tried: None };
        for deck in 0..2 {
            let loud = Audio { frames: vec![[30_000, -30_000]; RATE as usize] };
            engine.load(deck, Some(Arc::new(loud)), Grid::steady(120., 0.), 0.);
            engine.lock().decks[deck].playing = true;
        }
        run(&engine, 0.2, 44_100.);
        // Everything is turned down together, and nothing is cut off at the top.
        assert!((engine.lock().limit - (1. - 32_768. / 60_000.)).abs() < 0.001);
        engine.pause(1);
        run(&engine, 0.5, 44_100.);
        assert_eq!(engine.lock().limit, 0.);
    }

    #[test]
    fn clicks_on_every_beat() {
        let engine = engine(20, 0.1);
        engine.set_metronome(true);
        let mut beats = 0;
        for _ in 0..400 {
            run(&engine, 0.01, 44_100.);
            beats += i32::from(engine.lock().click.as_ref().is_some_and(|c| c.at < 0.0101));
        }
        // Half a second apart, with one straight away.
        assert!((8..=9).contains(&beats), "{beats}");
    }
}
