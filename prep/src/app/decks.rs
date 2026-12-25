//! The players: transport, title, overview, tools and the detailed waveform.
use super::*;
use crate::{
    grid::BEATS_PER_BAR,
    track::clock,
    wave::{INK, Lines, Scene, Shape, part_color},
};
use gpui_kit::{
    black,
    component::{
        button::{Button, ButtonVariants as _},
        input::NumberInput,
        separator::Separator,
        tab::{Tab, TabBar},
        *,
    },
    prelude::FluentBuilder as _,
    white,
};

pub const GREEN: u32 = 0x35c25a;
const CUE: u32 = 0xffa52b;

pub fn icon(name: &str) -> Icon {
    Icon::empty().path(format!("icons/{name}.svg"))
}

pub fn ink() -> Hsla {
    rgb(INK).into()
}

pub fn color(part: Part) -> Hsla {
    rgb(part_color(part)).into()
}

fn badge(text: &'static str) -> Div {
    div()
        .size(px(20.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .bg(white())
        .text_color(ink())
        .text_xs()
        .font_semibold()
        .child(text)
}

/// Where the cue button goes.
fn cue_mark() -> Div {
    div()
        .absolute()
        .ml(px(-6.))
        .w(px(12.))
        .text_center()
        .text_size(px(12.))
        .line_height(px(11.))
        .text_color(rgb(CUE))
        .child("▲")
}

/// How close to an edge the pointer has to be to take hold of it.
const REACH: f32 = 7.;

impl Prep {
    /// The round buttons and switches beside the waveforms.
    pub(super) fn transport(
        &self,
        deck: usize,
        small: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let d = &self.decks[deck];
        let off = d.track.is_none();
        let playing = d.view.playing || d.play_when_ready;
        let round = |id: &'static str, tint: Hsla| {
            div()
                .id((id, deck))
                .size(px(52.))
                .flex_none()
                .rounded_full()
                .border_2()
                .border_color(tint)
                .flex()
                .items_center()
                .justify_center()
                .when(off, |e| e.opacity(0.4))
                .when(!off, |e| {
                    e.cursor_pointer()
                        .hover(|e| e.bg(tint.opacity(0.14)))
                        .active(|e| e.bg(tint.opacity(0.3)))
                })
        };
        let cue = round("cue", rgb(CUE).into())
            .text_size(px(13.))
            .font_bold()
            .child("CUE")
            .role(Role::Button)
            .aria_label("Cue: back to the rest loop")
            .tooltip(move |w, cx| {
                let tip = tooltip::Tooltip::new("Back to the rest loop");
                if deck == 0 { tip.action(&ToRest, None) } else { tip.action(&ToRestB, None) }
                    .build(w, cx)
            })
            .on_click(cx.listener(move |s, _, _, cx| s.go_to_rest(deck, cx)))
            .test_support();
        let go: Hsla = rgb(GREEN).into();
        let play = round("play", go)
            .when(playing, |e| e.bg(go.opacity(0.2)))
            .child(icon(if playing { "pause" } else { "play" }).size(px(19.)).text_color(go))
            .role(Role::Button)
            .aria_label(if playing { "Pause" } else { "Play" })
            .tooltip(move |w, cx| {
                let tip = tooltip::Tooltip::new("Play or pause");
                if deck == 0 {
                    tip.action(&TogglePlay, None)
                } else {
                    tip.action(&TogglePlayB, None)
                }
                .build(w, cx)
            })
            .on_click(cx.listener(move |s, _, w, cx| s.toggle_play(deck, w, cx)))
            .test_support();
        let column = v_flex().w(px(78.)).flex_none().items_center().gap_3().py_3();
        if small {
            return column.child(cue).child(play);
        }
        column
            .h_full()
            .child(
                v_flex()
                    .items_center()
                    .child(
                        h_flex()
                            .child(
                                Button::new("bar-back")
                                    .icon(IconName::ChevronLeft)
                                    .ghost()
                                    .small()
                                    .disabled(off)
                                    .tooltip_with_action("Back one phrase", &PhraseBack, None)
                                    .on_click(cx.listener(|s, _, _, cx| s.step(0, -4, cx))),
                            )
                            .child(
                                Button::new("bar-on")
                                    .icon(IconName::ChevronRight)
                                    .ghost()
                                    .small()
                                    .disabled(off)
                                    .tooltip_with_action("On one phrase", &PhraseForward, None)
                                    .on_click(cx.listener(|s, _, _, cx| s.step(0, 4, cx))),
                            ),
                    )
                    .child(div().text_xs().text_color(cx.theme().muted_foreground).child("4 bars")),
            )
            .child(
                Button::new("loop")
                    .icon(icon("repeat"))
                    .map(|b| if self.looping { b.primary() } else { b.secondary() })
                    .tooltip_with_action(
                        if self.looping { "Loops are on" } else { "Loops are off" },
                        &ToggleLoop,
                        None,
                    )
                    .on_click(cx.listener(|s, _, _, cx| s.toggle_loop(cx))),
            )
            .child(
                Button::new("metronome")
                    .icon(icon("metronome"))
                    .map(|b| if self.metronome { b.primary() } else { b.secondary() })
                    .tooltip_with_action("Metronome", &ToggleMetronome, None)
                    .on_click(cx.listener(|s, _, _, cx| s.toggle_metronome(cx))),
            )
            .child(div().flex_1())
            .child(cue)
            .child(play)
    }

    /// The crossfader, standing between the two players' buttons.
    pub(super) fn crossfader(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let me = cx.entity();
        let line = |at: f32, wide: f32| {
            div()
                .absolute()
                .top(relative(at))
                .left(relative(0.5))
                .ml(px(-wide / 2.))
                .mt(px(-0.5))
                .w(px(wide))
                .h(px(1.))
                .bg(white().opacity(0.3))
        };
        let fader = div()
            .id("crossfader")
            .role(Role::Slider)
            .aria_label("Crossfader between player A and B")
            .relative()
            .flex_1()
            .w(px(56.))
            .cursor(CursorStyle::ResizeUpDown)
            .on_prepaint(move |b, _, cx| me.update(cx, |s, _| s.fader = b))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, w, cx| {
                    s.drag = Some(Drag::Cross);
                    if e.click_count > 1 {
                        s.move_cross(0.5, cx);
                    } else {
                        s.drag_cross(e.position.y, cx);
                    }
                    w.focus(&s.focus, cx);
                }),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(relative(0.5))
                    .ml(px(-1.))
                    .w(px(2.))
                    .bg(white().opacity(0.22)),
            )
            .children([line(0., 30.), line(0.5, 20.), line(1., 30.)])
            .child(
                div()
                    .absolute()
                    .top(relative(self.cross))
                    .left(relative(0.5))
                    .ml(px(-20.))
                    .mt(px(-4.))
                    .w(px(40.))
                    .h(px(8.))
                    .rounded(px(2.))
                    .bg(rgb(0xc8c8c8))
                    .shadow_md(),
            );
        let end = |deck: usize| {
            Button::new(("cross", deck))
                .label(DECKS[deck])
                .ghost()
                .xsmall()
                .tooltip(format!("Only player {}", DECKS[deck]))
                .on_click(cx.listener(move |s, _, _, cx| s.move_cross(deck as f32, cx)))
        };
        let (a, b) = (end(0), end(1));
        v_flex().flex_1().min_h_0().items_center().gap_2().child(a).child(fader).child(b)
    }

    /// Whether this player follows the other one's tempo and beats, or is the one followed.
    fn sync_buttons(&self, deck: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let off = self.decks[0].track.is_none() || self.decks[1].track.is_none();
        let other = DECKS[1 - deck];
        let button = |id: &'static str, name: &'static str, tip: String, follows: usize| {
            let on = self.synced == Some(follows);
            Button::new((id, deck))
                .xsmall()
                .w(px(88.))
                .map(|b| if on { b.primary() } else { b.secondary() })
                .disabled(off && !on)
                .child(div().text_size(px(11.)).font_bold().child(name))
                .accessibility_label(name)
                .tooltip(tip)
                .on_click(cx.listener(move |s, _, _, cx| s.toggle_sync(follows, cx)))
        };
        v_flex()
            .flex_none()
            .gap_1()
            .child(button(
                "sync",
                "BEAT SYNC",
                format!("Follow player {other}'s tempo and beats"),
                deck,
            ))
            .child(button("master", "MASTER", format!("Player {other} follows this one"), 1 - deck))
    }

    pub(super) fn toggle_loop(&mut self, cx: &mut Context<Self>) {
        self.looping = !self.looping;
        self.sync_deck(0);
        self.sync_deck(1);
        cx.notify();
    }

    pub(super) fn toggle_metronome(&mut self, cx: &mut Context<Self>) {
        self.metronome = !self.metronome;
        self.engine.set_metronome(self.metronome);
        cx.notify();
    }

    pub(super) fn head(&self, deck: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let row = h_flex()
            .h(px(58.))
            .flex_none()
            .px_3()
            .gap_3()
            .when(self.two, |e| e.child(badge(DECKS[deck])));
        let Some(track) = self.on(deck) else {
            return row.child(div().text_color(muted).child(if self.saved.tracks.is_empty() {
                "Your songs will play here"
            } else {
                "Drag a track here"
            }));
        };
        let pos = self.pos(deck);
        let bpm = format!("{:.2}", track.grid.tempo_at(pos).bpm * self.decks[deck].view.speed);
        row.child(img(self.store.thumb(track.id)).size(px(42.)).rounded(px(4.)).flex_none())
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().text_base().font_semibold().child(track.title.clone()))
                    .child(
                        div().truncate().text_sm().text_color(muted).child(track.artist.clone()),
                    ),
            )
            .children(self.countdown(deck))
            .child(
                h_flex()
                    .flex_none()
                    .gap_1()
                    .text_base()
                    .child(
                        div()
                            .id(("time", deck))
                            .role(Role::Label)
                            .aria_label(clock(pos, true))
                            .font_medium()
                            .child(clock(pos, true))
                            .test_support(),
                    )
                    .child(
                        div()
                            .text_color(muted)
                            .child(format!("/ {}", clock(track.duration, false))),
                    ),
            )
            .child(
                div()
                    .id(("tempo", deck))
                    .role(Role::Label)
                    .aria_label(format!("{bpm} BPM"))
                    .flex_none()
                    .min_w(px(92.))
                    .text_right()
                    .text_size(px(26.))
                    .font_bold()
                    .child(bpm)
                    .test_support(),
            )
            .when(self.two, |e| e.child(self.sync_buttons(deck, cx)))
    }

    /// What is coming, while a set has been started.
    fn countdown(&self, deck: usize) -> Option<impl IntoElement + use<>> {
        let left = self.drop_in(deck)?;
        let (part, text) = if left > 0. {
            (Part::Build, format!("Drop in {:.1} s", left))
        } else {
            (Part::Section, "Drop".to_owned())
        };
        Some(
            div()
                .flex_none()
                .px_2()
                .py_0p5()
                .rounded(px(4.))
                .bg(color(part))
                .text_color(ink())
                .font_semibold()
                .text_sm()
                .child(text),
        )
    }

    /// The parts of every drop, with the one being worked on brighter.
    fn scene_parts(&self, deck: usize) -> Vec<(Part, f64, f64, f32)> {
        let Some(track) = self.on(deck) else { return Vec::new() };
        let chosen = self.decks[deck].drop;
        let mut parts = Vec::new();
        for (i, drop) in track.drops.iter().enumerate() {
            for part in Part::ALL {
                let Some(bars) = drop.range(part) else { continue };
                // A rest loop that is shared with the chosen drop is only shown there.
                if i != chosen && self.drop_on(deck).is_some_and(|d| d.range(part) == Some(bars)) {
                    continue;
                }
                parts.push((
                    part,
                    track.grid.bar(bars.0),
                    track.grid.bar(bars.1),
                    if i == chosen { 1. } else { 0.4 },
                ));
            }
        }
        for part in Part::ENDS {
            if let Some((from, to)) = track.range(chosen, part) {
                parts.push((part, track.grid.bar(from), track.grid.bar(to), 1.));
            }
        }
        parts
    }

    pub(super) fn overview(&self, deck: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let me = cx.entity();
        let base = div()
            .id(("overview", deck))
            .relative()
            .h(px(66.))
            .w_full()
            .flex_none()
            .overflow_hidden()
            .bg(black())
            .on_prepaint(move |b, _, cx| me.update(cx, |s, _| s.decks[deck].bounds[0] = b));
        let Some(track) = self.on(deck) else { return base };
        let share = |sec: f64| relative((sec / track.duration) as f32);
        let pos = self.pos(deck);
        let half = self.span_of(deck) / 2.;
        // The parts of the drop come last, to be on top where the intro overlaps them.
        let labels = Part::ENDS.into_iter().chain(Part::ALL).filter_map(|part| {
            let bars = self.range_on(deck, part)?;
            // Short parts sit close together, so the drop's label is short too.
            let name = if part == Part::Section { "Drop" } else { part.name() };
            Some(
                div()
                    .absolute()
                    .top_0()
                    .left(share(track.grid.bar(bars.0)))
                    .px_1()
                    .rounded_r(px(2.))
                    .bg(color(part))
                    .text_color(ink())
                    .text_size(px(10.))
                    .line_height(px(14.))
                    .font_semibold()
                    .child(name),
            )
        });
        let strips = self.scene_parts(deck).into_iter().map(|(part, from, to, strong)| {
            div()
                .absolute()
                .bottom_0()
                .h(px(3.))
                .left(share(from))
                .w(share(to - from))
                .bg(color(part).opacity(if strong < 1. { 0.45 } else { 1. }))
        });
        let changes = track.grid.tempos().iter().skip(1).map(|t| {
            div()
                .absolute()
                .top(px(15.))
                .bottom(px(4.))
                .left(share(t.at))
                .w(px(1.))
                .bg(white().opacity(0.5))
        });
        let shows_window = self.mode != Mode::LeadIn || self.two;
        base.cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                    s.active = deck;
                    s.drag = Some(Drag::Overview { deck });
                    s.seek_overview(deck, e.position.x, cx);
                    w.focus(&s.focus, cx);
                }),
            )
            .children(self.decks[deck].overview.clone().map(|picture| {
                img(ImageSource::Render(picture))
                    .absolute()
                    .top(px(15.))
                    .h(px(46.))
                    .w_full()
                    .object_fit(ObjectFit::Fill)
            }))
            .children(changes)
            .children(strips)
            .children(
                self.drop_on(deck)
                    .and_then(|d| d.rest)
                    .map(|r| cue_mark().bottom(px(1.)).left(share(track.grid.bar(r.0)))),
            )
            .children(labels)
            .when(shows_window, |e| {
                e.child(
                    div()
                        .absolute()
                        .top(px(15.))
                        .bottom(px(4.))
                        .left(share(pos - half))
                        .w(share(half * 2.))
                        .border_1()
                        .border_color(white().opacity(0.8))
                        .rounded(px(2.))
                        .bg(white().opacity(0.07)),
                )
            })
            .child(
                div()
                    .absolute()
                    .top(px(13.))
                    .bottom_0()
                    .left(share(pos))
                    .ml(px(-1.))
                    .w(px(2.))
                    .bg(rgb(crate::wave::PLAYHEAD)),
            )
    }

    /// The detailed waveform, with the playhead always in the middle.
    pub(super) fn detail(&self, deck: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let me = cx.entity();
        let base = div()
            .id(("detail", deck))
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .bg(black())
            .on_prepaint(move |b, _, cx| me.update(cx, |s, _| s.decks[deck].bounds[1] = b));
        let Some(track) = self.on(deck) else { return base };
        let span = self.span_of(deck);
        let pos = self.pos(deck);
        let (from, to) = (pos - span / 2., pos + span / 2.);
        let share = |sec: f64| ((sec - from) / span) as f32;
        let on_grid = self.mode == Mode::Grid || self.two;
        // Two waveforms meet at their middles, so that it shows when their beats do.
        let shape = match (self.two, deck) {
            (false, _) => Shape::Whole,
            (_, 0) => Shape::Up,
            _ => Shape::Down,
        };
        let scene = Scene {
            shape,
            levels: self.decks[deck].levels.clone(),
            grid: track.grid.clone(),
            duration: track.duration,
            from,
            to,
            parts: self.scene_parts(deck),
            lines: if on_grid { Lines::Beats } else { Lines::Bars },
        };
        let editing = self.mode == Mode::Parts && !self.two;
        let labels: Vec<_> = Part::ENDS
            .into_iter()
            .chain(Part::ALL)
            .filter_map(|part| {
                let bars = self.range_on(deck, part)?;
                let (a, z) = (share(track.grid.bar(bars.0)), share(track.grid.bar(bars.1)));
                (z > 0. && a < 1.).then(|| self.part_marks(deck, part, a, z, editing, cx))
            })
            .collect();
        let me = cx.entity();
        base.cursor(self.cursor(deck))
            .child(
                canvas(|_, _, _| (), move |b, (), window, _| scene.paint(b, window))
                    .absolute()
                    .size_full(),
            )
            .children(self.bar_numbers(track, from, to, share, self.two && deck == 0))
            .children(labels)
            .when(on_grid, |e| e.children(self.tempo_flags(deck, track, share, cx)))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(relative(0.5))
                    .ml(px(-1.))
                    .w(px(2.))
                    .bg(rgb(crate::wave::PLAYHEAD)),
            )
            .child(
                div()
                    .absolute()
                    .map(|e| if deck == 0 { e.top(px(26.)) } else { e.bottom(px(26.)) })
                    .right(relative(0.5))
                    .mr(px(7.))
                    .px_1()
                    .rounded(px(2.))
                    .bg(black().opacity(0.6))
                    .text_color(rgb(0x3b9dff))
                    .text_sm()
                    .font_bold()
                    .child(bar_and_beat(&track.grid, pos)),
            )
            .children(self.hint.filter(|(d, _)| *d == deck).map(|(_, bar)| {
                let at = track.grid.bar(bar);
                div()
                    .absolute()
                    .top(relative(0.5))
                    .left(relative(share(at).clamp(0.02, 0.86)))
                    .ml_2()
                    .px_2()
                    .py_1()
                    .rounded(px(5.))
                    .bg(cx.theme().popover)
                    .border_1()
                    .border_color(cx.theme().border)
                    .text_sm()
                    .font_medium()
                    .child(format!("Bar {}, {}", bar + 1, clock(at, true)))
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseDownEvent, w, cx| s.press_wave(deck, e, w, cx)),
            )
            .on_mouse_move(move |_: &MouseMoveEvent, _, cx| me.update(cx, |_, cx| cx.notify()))
            .on_scroll(cx.listener(move |s, e: &ScrollEvent, w, cx| s.scroll_wave(deck, e, w, cx)))
    }

    fn part_marks(
        &self,
        deck: usize,
        part: Part,
        a: f32,
        z: f32,
        editing: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let tint = color(part);
        let chosen = editing && part == self.part;
        let (starts, ends) = part.moves();
        let handle = |at: f32| {
            div()
                .absolute()
                .bottom(px(2.))
                .left(relative(at))
                .ml(px(-6.))
                .w(px(12.))
                .h(px(30.))
                .rounded(px(3.))
                .bg(tint)
                .flex()
                .items_center()
                .justify_center()
                .child(div().w(px(2.)).h(px(12.)).rounded_full().bg(ink().opacity(0.7)))
        };
        div()
            .absolute()
            .inset_0()
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(relative(a))
                    .ml(px(-1.))
                    .w(px(2.))
                    .bg(tint),
            )
            .when(ends, |e| {
                e.child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(relative(z))
                        .ml(px(-1.))
                        .w(px(2.))
                        .bg(tint),
                )
            })
            .child(
                // The name stays in view while any of the part is.
                div()
                    .absolute()
                    .top_0()
                    .left(relative(a.max(0.)))
                    .max_w(relative((z.min(1.) - a.max(0.)).max(0.)))
                    .overflow_hidden()
                    .px_2()
                    .rounded_br(px(4.))
                    .bg(tint)
                    .text_color(ink())
                    .text_sm()
                    .line_height(px(21.))
                    .font_semibold()
                    .whitespace_nowrap()
                    .when(editing, |e| {
                        e.cursor_grab().on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                                cx.stop_propagation();
                                s.hold(deck, part, false, e.position.x, w, cx);
                            }),
                        )
                    })
                    .child(part.name()),
            )
            .when(chosen && starts, |e| e.child(handle(a)))
            .when(chosen && ends, |e| e.child(handle(z)))
    }

    fn bar_numbers(
        &self,
        track: &Track,
        from: f64,
        to: f64,
        share: impl Fn(f64) -> f32,
        upper: bool,
    ) -> Vec<Div> {
        let first = track.grid.bar_of(from.max(0.)).floor() as i32;
        let last = track.grid.bar_of(to.min(track.duration)).ceil() as i32;
        let every =
            [1, 4, 8, 16, 32, 64].into_iter().find(|n| (last - first) / n <= 14).unwrap_or(128);
        (first..=last)
            .filter(|b| b % every == 0)
            .map(|b| (b, share(track.grid.bar(b))))
            .filter(|(_, x)| (0. ..0.98).contains(x))
            .map(|(b, x)| {
                div()
                    .absolute()
                    // The waveform of the upper of two players stands on the bottom.
                    .map(|e| if upper { e.top(px(3.)) } else { e.bottom(px(3.)) })
                    .left(relative(x))
                    .ml(px(9.))
                    .text_xs()
                    .text_color(white().opacity(0.6))
                    .child(format!("{}", b + 1))
            })
            .collect()
    }

    /// Where the tempo changes. Each can be dragged.
    fn tempo_flags(
        &self,
        deck: usize,
        track: &Track,
        share: impl Fn(f64) -> f32,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let tempos = track.grid.tempos();
        let flags = tempos.iter().enumerate().skip(1).map(|(i, t)| (i, t.bpm, share(t.at)));
        flags
            .filter(|(_, _, x)| (-0.1..1.).contains(x))
            .map(|(index, bpm, x)| {
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(relative(x))
                    .ml(px(-1.))
                    .border_l_2()
                    .border_color(white())
                    .child(
                        div()
                            .px_2()
                            .rounded_br(px(4.))
                            .bg(white())
                            .text_color(ink())
                            .text_sm()
                            .line_height(px(21.))
                            .font_semibold()
                            .whitespace_nowrap()
                            .when(!self.two, |e| {
                                e.cursor_grab().on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |s, _: &MouseDownEvent, w, cx| {
                                        cx.stop_propagation();
                                        w.focus(&s.focus, cx);
                                        s.active = deck;
                                        if let Some(before) = s.on(deck).map(Before::of) {
                                            s.drag = Some(Drag::Change { deck, index, before });
                                        }
                                    }),
                                )
                            })
                            .child(format!("{} BPM", bpm_text(bpm))),
                    )
            })
            .collect()
    }

    /// The edge of a part under the pointer: which part, and whether it is its end.
    fn edge_at(&self, deck: usize, x: Pixels) -> Option<(Part, bool)> {
        if self.mode != Mode::Parts || self.two {
            return None;
        }
        let track = self.on(deck)?;
        let b = self.decks[deck].bounds[1];
        let near = |bar: i32| {
            let share = (track.grid.bar(bar) - self.pos(deck)) / self.span_of(deck) + 0.5;
            (b.size.width * share as f32 - (x - b.origin.x)).abs()
        };
        let edges = Part::ALL
            .into_iter()
            .chain(Part::ENDS)
            .filter_map(|part| Some((part, self.range_on(deck, part)?)))
            .flat_map(|(part, (a, z))| {
                // A build-up ends where the drop starts, so that line belongs to the drop.
                let (starts, ends) = part.moves();
                let edges = [(starts, false, a), (ends, true, z)];
                edges.into_iter().filter(|e| e.0).map(move |(_, end, bar)| ((part, end), bar))
            });
        edges
            .map(|(edge, bar)| (edge, near(bar)))
            .filter(|(_, d)| *d < px(REACH))
            .min_by(|(a, x), (b, y)| {
                let other = |part: Part| part != self.part;
                other(a.0)
                    .cmp(&other(b.0))
                    .then(x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal))
            })
            .map(|(edge, _)| edge)
    }

    fn cursor(&self, deck: usize) -> CursorStyle {
        match &self.drag {
            Some(Drag::Move { .. } | Drag::End { .. }) => CursorStyle::ResizeLeftRight,
            Some(_) => CursorStyle::ClosedHand,
            None if self.pointer.is_some_and(|x| self.edge_at(deck, x).is_some()) => {
                CursorStyle::ResizeLeftRight
            }
            None => CursorStyle::OpenHand,
        }
    }

    fn hold(
        &mut self,
        deck: usize,
        part: Part,
        end: bool,
        x: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        self.active = deck;
        self.part = part;
        let Some(track) = self.on(deck) else { return };
        let before = Before::of(track);
        let start = self.range_on(deck, part).map_or(0, |r| r.0);
        let grip = track.grid.nearest_bar(self.time_at(deck, x)) - start;
        // The intro always starts with the track, so only its end can be moved.
        self.drag = Some(if end || part == Part::Intro {
            Drag::End { deck, part, before }
        } else {
            Drag::Move { deck, part, grip, before }
        });
        cx.notify();
    }

    fn press_wave(
        &mut self,
        deck: usize,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let x = event.position.x;
        if let Some((part, end)) = self.edge_at(deck, x) {
            self.hold(deck, part, end, x, window, cx);
            return;
        }
        window.focus(&self.focus, cx);
        self.active = deck;
        self.engine.cancel_jump(deck);
        self.drag = Some(Drag::Scrub { deck, x: x.into(), pos: self.pos(deck) });
        cx.notify();
    }

    /// Sideways moves through the music. Up and down zooms, as does pinching with the command key.
    fn scroll_wave(
        &mut self,
        deck: usize,
        event: &ScrollEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let by = event.delta.pixel_delta(px(20.));
        let (dx, dy) = (f32::from(by.x), f32::from(by.y));
        if dx.abs() > dy.abs() {
            let width = f32::from(self.decks[deck].bounds[1].size.width).max(1.);
            let to = self.pos(deck) - f64::from(dx / width) * self.span_of(deck);
            self.active = deck;
            self.seek(deck, to, cx);
        } else {
            self.scrolled += dy;
            if self.scrolled.abs() > 40. {
                self.zoom_by(if self.scrolled > 0. { -1 } else { 1 }, cx);
                self.scrolled = 0.;
            }
        }
    }

    // Tools

    pub(super) fn tools(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let modes = [Mode::Grid, Mode::Parts, Mode::LeadIn];
        let row = h_flex().h(px(48.)).flex_none().px_3().gap_2().child(
            TabBar::new("mode")
                .segmented()
                .small()
                .selected_index(modes.iter().position(|m| *m == self.mode).unwrap_or(0))
                .children(["Grid", "Parts", "Lead-in"].map(|l| Tab::new().label(l)))
                .on_click(cx.listener(move |s, i: &usize, _, cx| s.set_mode(modes[*i], cx))),
        );
        let line = || Separator::vertical().h(px(20.)).mx_1();
        let off = self.decks[self.active].track.is_none();
        let row = match self.mode {
            Mode::Grid => row
                .child(line())
                .child(
                    Button::new("beat-back")
                        .icon(icon("chevrons-left"))
                        .secondary()
                        .small()
                        .disabled(off)
                        .tooltip("Move the grid one beat earlier")
                        .on_click(cx.listener(|s, _, _, cx| s.nudge_beats(-1., cx))),
                )
                .child(
                    Button::new("nudge-back")
                        .icon(IconName::ChevronLeft)
                        .secondary()
                        .small()
                        .disabled(off)
                        .tooltip_with_action("Move the grid 5 ms earlier", &NudgeEarlier, None)
                        .on_click(cx.listener(|s, _, _, cx| s.nudge(-0.005, cx))),
                )
                .child(
                    Button::new("first-beat")
                        .icon(icon("crosshair"))
                        .label("First beat here")
                        .secondary()
                        .small()
                        .disabled(off)
                        .tooltip("Make the playhead the first beat of a bar")
                        .on_click(cx.listener(|s, _, _, cx| s.first_beat_here(cx))),
                )
                .child(
                    Button::new("nudge-on")
                        .icon(IconName::ChevronRight)
                        .secondary()
                        .small()
                        .disabled(off)
                        .tooltip_with_action("Move the grid 5 ms later", &NudgeLater, None)
                        .on_click(cx.listener(|s, _, _, cx| s.nudge(0.005, cx))),
                )
                .child(
                    Button::new("beat-on")
                        .icon(icon("chevrons-right"))
                        .secondary()
                        .small()
                        .disabled(off)
                        .tooltip("Move the grid one beat later")
                        .on_click(cx.listener(|s, _, _, cx| s.nudge_beats(1., cx))),
                )
                .child(line())
                .child(div().text_sm().text_color(cx.theme().muted_foreground).child("BPM"))
                .child(div().w(px(118.)).child(
                    NumberInput::new(&self.bpm).small().disabled(off).accessibility_label("BPM"),
                ))
                .child(
                    Button::new("half")
                        .label("÷2")
                        .secondary()
                        .small()
                        .disabled(off)
                        .tooltip("Half the tempo")
                        .on_click(cx.listener(|s, _, w, cx| s.scale_bpm(0.5, w, cx))),
                )
                .child(
                    Button::new("double")
                        .label("×2")
                        .secondary()
                        .small()
                        .disabled(off)
                        .tooltip("Double the tempo")
                        .on_click(cx.listener(|s, _, w, cx| s.scale_bpm(2., w, cx))),
                )
                .child(line())
                .child(
                    Button::new("change")
                        .icon(IconName::Plus)
                        .label("Tempo change here")
                        .secondary()
                        .small()
                        .disabled(off)
                        .tooltip("For mash-ups: a new tempo from the playhead on")
                        .on_click(cx.listener(|s, _, w, cx| s.change_tempo_here(w, cx))),
                ),
            Mode::Parts => {
                let chips = Part::ALL.into_iter().chain(Part::ENDS).enumerate().map(|(i, part)| {
                    let on = part == self.part;
                    Button::new(("chip", i))
                        .small()
                        .map(|b| if on { b.primary() } else { b.secondary() })
                        .disabled(off)
                        .child(
                            h_flex()
                                .gap_1p5()
                                .child(div().w(px(8.)).h(px(12.)).rounded(px(2.)).bg(color(part)))
                                .child(part.name()),
                        )
                        .accessibility_label(part.name())
                        .on_click(cx.listener(move |s, _, _, cx| s.show_part(part, cx)))
                });
                let part = self.part;
                let bars = self.range_on(self.active, part);
                let phrases = bars.map(|(a, z)| f64::from(z - a) / f64::from(BARS_PER_PHRASE));
                let place = match part {
                    Part::Rest => "Loop from here",
                    Part::Build => "Build-up from here",
                    Part::Section => "Drop here",
                    Part::Intro => "Verse from here",
                    Part::Outro => "Outro from here",
                };
                let action: Box<dyn Action> = match part {
                    Part::Rest => Box::new(Mark1),
                    Part::Build => Box::new(Mark2),
                    Part::Section => Box::new(Mark3),
                    Part::Intro => Box::new(Mark4),
                    Part::Outro => Box::new(Mark5),
                };
                row.child(line())
                    .children(chips)
                    .child(line())
                    .child(
                        Button::new("mark")
                            .icon(icon("map-pin"))
                            .label(place)
                            .secondary()
                            .small()
                            .disabled(off)
                            .tooltip_with_action("Snaps to the nearest bar", action.as_ref(), None)
                            .on_click(cx.listener(move |s, _, _, cx| s.mark(part, cx))),
                    )
                    .children(phrases.map(|n| {
                        h_flex()
                            .gap_1()
                            .child(
                                Button::new("shorter")
                                    .icon(IconName::Minus)
                                    .ghost()
                                    .small()
                                    .tooltip("One phrase shorter")
                                    .on_click(cx.listener(|s, _, _, cx| s.change_length(-1, cx))),
                            )
                            .child(
                                div().min_w(px(64.)).text_center().text_sm().child(phrases_text(n)),
                            )
                            .child(
                                Button::new("longer")
                                    .icon(IconName::Plus)
                                    .ghost()
                                    .small()
                                    .tooltip("One phrase longer")
                                    .on_click(cx.listener(|s, _, _, cx| s.change_length(1, cx))),
                            )
                    }))
            }
            Mode::LeadIn => {
                let can = self.plan(self.active, 0.).is_some();
                let running = self.decks[self.active].lead.is_some();
                row.child(line())
                    .child(if running {
                        Button::new("cancel")
                            .icon(icon("undo-2"))
                            .label("Cancel")
                            .primary()
                            .small()
                            .tooltip("Back to the rest loop at the next bar")
                            .on_click(cx.listener(|s, _, _, cx| s.cancel_set(s.active, cx)))
                    } else {
                        Button::new("from-start")
                            .icon(IconName::Play)
                            .label("Play from start set")
                            .primary()
                            .small()
                            .disabled(!can)
                            .tooltip_with_action("Hear what the phone will play", &StartSet, None)
                            .on_click(cx.listener(|s, _, w, cx| s.preview_set(w, cx)))
                    })
                    .child(
                        Button::new("to-build")
                            .label("Skip to build-up")
                            .secondary()
                            .small()
                            .disabled(!can)
                            .on_click(
                                cx.listener(|s, _, w, cx| s.skip_to(s.active, Part::Build, w, cx)),
                            ),
                    )
                    .child(
                        Button::new("to-drop")
                            .label("Skip to drop")
                            .secondary()
                            .small()
                            .disabled(!can)
                            .on_click(
                                cx.listener(|s, _, w, cx| {
                                    s.skip_to(s.active, Part::Section, w, cx)
                                }),
                            ),
                    )
            }
        };
        let row = row.child(div().flex_1());
        if self.mode == Mode::LeadIn { row } else { row.child(self.zoom_buttons(cx)) }
    }

    pub(super) fn preview_set(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let deck = self.active;
        self.start_set(deck, Some(self.press_at(deck, cx)), window, cx);
    }

    fn zoom_buttons(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let span = self.span();
        h_flex()
            .flex_none()
            .gap_1()
            .child(
                Button::new("zoom-out")
                    .icon(icon("zoom-out"))
                    .ghost()
                    .small()
                    .disabled(span >= SPANS[SPANS.len() - 1])
                    .tooltip_with_action("Zoom out", &ZoomOut, None)
                    .on_click(cx.listener(|s, _, _, cx| s.zoom_by(1, cx))),
            )
            .child(
                Button::new("zoom-in")
                    .icon(icon("zoom-in"))
                    .ghost()
                    .small()
                    .disabled(span <= SPANS[0])
                    .tooltip_with_action("Zoom in", &ZoomIn, None)
                    .on_click(cx.listener(|s, _, _, cx| s.zoom_by(-1, cx))),
            )
    }

    /// Chooses a part, and goes to it if it is out of view.
    pub(super) fn show_part(&mut self, part: Part, cx: &mut Context<Self>) {
        self.part = part;
        let deck = self.active;
        let start = self.on(deck).zip(self.range_on(deck, part)).map(|(t, r)| t.grid.bar(r.0));
        if let Some(start) = start.filter(|_| !self.decks[deck].view.playing) {
            self.seek(deck, start, cx);
        }
        cx.notify();
    }

    // The lead-in, laid out the way it is heard

    pub(super) fn lead_strip(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let deck = self.active;
        let base = div().relative().flex_1().min_h_0().w_full().overflow_hidden().bg(black());
        let lead = self.decks[deck].lead.or_else(|| self.plan(deck, self.press_at(deck, cx)));
        let (Some(track), Some(lead), Some(drop)) = (self.on(deck), lead, self.drop_on(deck))
        else {
            return base
                .flex()
                .items_center()
                .justify_center()
                .text_color(cx.theme().muted_foreground)
                .child(if self.on(deck).is_some() {
                    "Mark a rest loop, build-up and drop section to hear the lead-in"
                } else {
                    "Load a track to hear its lead-in"
                });
        };
        let (Some(rest), Some(section)) = (drop.rest, drop.section) else { return base };
        let bar = |b: i32| track.grid.bar(b);
        let build = lead.drop - lead.enter;
        let after = (bar(section.1) - bar(section.0)).min(build.max(8.));
        let total = lead.plan.join + build + after;
        // The rest loop may start over, even more than once, before the build-up comes.
        let (start, end) = (bar(rest.0), bar(rest.1));
        let first = lead.plan.join.min((end - lead.press).max(0.));
        let mut pieces = vec![(Part::Rest, lead.press, first)];
        let mut left = lead.plan.join - first;
        while left > 0.01 {
            pieces.push((Part::Rest, start, left.min(end - start)));
            left -= end - start;
        }
        pieces.push((Part::Build, lead.enter, build));
        pieces.push((Part::Section, lead.drop, after));

        let elapsed = self.decks[deck].lead.map(|_| {
            let left = self.drop_in(deck).unwrap_or(0.);
            if left > 0. {
                lead.plan.drop - left
            } else {
                lead.plan.drop + (self.pos(deck) - lead.drop).clamp(0., after)
            }
        });
        let mut at = 0.;
        let mut named = None;
        let pieces = pieces.into_iter().map(|(part, from, length)| {
            let left = at;
            at += length;
            let again = named == Some(part);
            named = Some(part);
            let scene = Scene {
                shape: Shape::Whole,
                levels: self.decks[deck].levels.clone(),
                grid: track.grid.clone(),
                duration: track.duration,
                from,
                to: from + length,
                parts: vec![(part, from, from + length, 1.)],
                lines: Lines::Bars,
            };
            let what = match part {
                Part::Rest => "Start set".to_owned(),
                Part::Build => format!("Build-up, {}", clock(left, false)),
                _ => format!("Drop, {}", clock(left, false)),
            };
            v_flex()
                .absolute()
                .top_0()
                .bottom_0()
                .left(relative((left / total) as f32))
                .w(relative((length / total) as f32))
                .when(left > 0. && !again, |e| e.border_l_1().border_color(black()))
                .child(
                    div()
                        .h(px(23.))
                        .flex_none()
                        .px_2()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .bg(color(part))
                        .text_color(ink())
                        .text_sm()
                        .line_height(px(23.))
                        .font_semibold()
                        .child(if again { "" } else { part.name() }),
                )
                .child(
                    div().flex_1().min_h_0().child(
                        canvas(|_, _, _| (), move |b, (), window, _| scene.paint(b, window))
                            .size_full(),
                    ),
                )
                .child(
                    div()
                        .h(px(26.))
                        .flex_none()
                        .px_2()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_sm()
                        .line_height(px(26.))
                        .font_medium()
                        .child(if again { String::new() } else { what }),
                )
        });
        let pieces: Vec<_> = pieces.collect();
        base.children(pieces).children(elapsed.map(|t| {
            div()
                .absolute()
                .top_0()
                .bottom(px(26.))
                .left(relative((t / total) as f32))
                .ml(px(-1.))
                .w(px(2.))
                .bg(rgb(crate::wave::PLAYHEAD))
        }))
    }

    /// Lets a track from the list, or files from the Finder, be dropped on a player.
    pub(super) fn takes_tracks(
        &self,
        deck: usize,
        player: Div,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let group = SharedString::from(format!("player-{deck}"));
        let text = if self.two {
            format!("Load to player {}", DECKS[deck])
        } else {
            "Load this track".to_owned()
        };
        player
            .id(("player", deck))
            .group(group.clone())
            .relative()
            .on_drop(cx.listener(move |s, track: &Carried, w, cx| {
                s.load(deck, track.id, w, cx);
                w.focus(&s.focus, cx);
            }))
            .on_drop(cx.listener(move |s, files: &ExternalPaths, w, cx| {
                s.drop_files(deck, files.paths(), w, cx);
                w.focus(&s.focus, cx);
            }))
            .child(
                h_flex()
                    .absolute()
                    .inset_0()
                    .invisible()
                    // GPUI only looks for drags over elements that take part in hovering, as groups do.
                    .group("load-here")
                    .group_drag_over::<Carried>(group.clone(), |e| e.visible())
                    .group_drag_over::<ExternalPaths>(group, |e| e.visible())
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .border_2()
                    .border_color(rgb(0x3b82f6))
                    .bg(rgb(0x0b1530).opacity(0.86))
                    .child(icon("download").size(px(22.)))
                    .child(div().text_lg().font_semibold().child(text)),
            )
    }

    // Two players

    pub(super) fn deck_tools(
        &self,
        deck: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let can = self.plan(deck, 0.).is_some();
        let running = self.decks[deck].lead.is_some();
        let track = self.on(deck);
        let jump = |id: &'static str, name: IconName, tip: &'static str, bars: i32| {
            Button::new((id, deck))
                .icon(name)
                .secondary()
                .small()
                .disabled(track.is_none())
                .tooltip(tip)
                .on_click(cx.listener(move |s, _, _, cx| s.step(deck, bars, cx)))
        };
        h_flex()
            .h(px(42.))
            .flex_none()
            .px_3()
            .gap_2()
            .child(jump("phrase-back", IconName::ChevronLeft, "Back 4 bars", -4))
            .child(jump("phrase-on", IconName::ChevronRight, "On 4 bars", 4))
            .child(
                Button::new(("rest", deck))
                    .icon(icon("repeat"))
                    .label("Rest loop")
                    .small()
                    .secondary()
                    .disabled(track.is_none())
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.go_to_rest(deck, cx);
                        s.play(deck, w, cx);
                    })),
            )
            .child(if running {
                Button::new(("cancel", deck))
                    .label("Cancel")
                    .small()
                    .primary()
                    .on_click(cx.listener(move |s, _, _, cx| s.cancel_set(deck, cx)))
            } else {
                Button::new(("start", deck))
                    .label("Start set")
                    .small()
                    .secondary()
                    .disabled(!can)
                    .on_click(cx.listener(move |s, _, w, cx| s.start_set(deck, None, w, cx)))
            })
            .child(
                Button::new(("start-rest", deck))
                    .label("Start rest")
                    .small()
                    .secondary()
                    .disabled(!can)
                    .on_click(cx.listener(move |s, _, _, cx| s.start_rest(deck, cx))),
            )
            .child(div().flex_1())
            .when(deck == 0, |e| e.child(self.zoom_buttons(cx)))
    }
}

/// Counted from one, as in "5.1 Bars" for the first beat of the fifth bar.
fn bar_and_beat(grid: &crate::grid::Grid, pos: f64) -> String {
    let beats = (grid.bar_of(pos) * f64::from(BEATS_PER_BAR) + 1e-6).floor().max(0.) as i32;
    format!("{}.{} Bars", beats / BEATS_PER_BAR + 1, beats % BEATS_PER_BAR + 1)
}

pub fn phrases_text(n: f64) -> String {
    let number = if n.fract() == 0. {
        format!("{n:.0}")
    } else {
        format!("{n:.2}").trim_end_matches('0').to_owned()
    };
    format!("{number} phrase{}", if n == 1. { "" } else { "s" })
}
