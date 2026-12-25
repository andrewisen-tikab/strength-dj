//! The panel on the right: the marked parts, the tempos, or how long the lead-in takes.
use super::{
    decks::{color, icon, ink, phrases_text},
    *,
};
use crate::track::clock;
use gpui_kit::{
    component::{
        button::{Button, ButtonVariants as _},
        slider::Slider,
        *,
    },
    prelude::FluentBuilder as _,
    white,
};

impl Prep {
    pub(super) fn panel(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let body = match self.mode {
            _ if self.on(self.active).is_none() => div().into_any_element(),
            Mode::Grid => self.tempos(cx).into_any_element(),
            Mode::Parts => self.parts(self.active, true, cx).into_any_element(),
            Mode::LeadIn => self.lead_in(cx).into_any_element(),
        };
        div()
            .id("panel")
            .w(px(296.))
            .flex_none()
            .h_full()
            .p_3()
            .overflow_y_scroll()
            .border_l_1()
            .border_color(cx.theme().border)
            .child(body)
    }

    fn drop_tabs(
        &self,
        deck: usize,
        edit: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let drops = self.on(deck).map_or(&[][..], |t| &t.drops);
        let count = drops.len().max(1);
        let chosen = self.decks[deck].drop;
        h_flex()
            .gap_1()
            .flex_wrap()
            .children((0..count).map(|i| {
                Button::new(("drop", deck * 100 + i))
                    .label(format!("Drop {}", i + 1))
                    .small()
                    .map(|b| if i == chosen { b.primary() } else { b.secondary() })
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.active = deck;
                        s.choose_drop(deck, i, cx);
                    }))
            }))
            .when(edit, |e| {
                e.child(
                    Button::new("add-drop")
                        .icon(IconName::Plus)
                        .ghost()
                        .small()
                        .tooltip_with_action("Add a drop", &AddDrop, None)
                        .on_click(cx.listener(|s, _, _, cx| s.add_drop(cx))),
                )
                .child(div().flex_1())
                .when(count > 1, |e| {
                    e.child(
                        Button::new("remove-drop")
                            .icon(icon("trash"))
                            .ghost()
                            .small()
                            .tooltip(format!("Remove drop {}", chosen + 1))
                            .on_click(cx.listener(|s, _, _, cx| s.remove_drop(cx))),
                    )
                })
            })
    }

    pub(super) fn parts(
        &self,
        deck: usize,
        edit: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        // An intro and outro are only for editing. In the two players' panel there is no room.
        let ends = if edit { &Part::ENDS[..] } else { &[] };
        let mut rows: Vec<_> = Part::ALL
            .iter()
            .chain(ends)
            .copied()
            .enumerate()
            .map(|(i, part)| {
                let range = self.range_on(deck, part);
                let on = edit && part == self.part;
                let group = SharedString::from(format!("part-{deck}-{i}"));
                h_flex()
                    .id(("part", deck * 10 + i))
                    .group(group.clone())
                    .relative()
                    .h(px(if edit { 48. } else { 34. }))
                    .px_3()
                    .gap_3()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(if on { cx.theme().ring } else { cx.theme().transparent })
                    .bg(if on { cx.theme().accent } else { cx.theme().secondary.opacity(0.55) })
                    .hover(|e| e.bg(cx.theme().accent))
                    .cursor_pointer()
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.active = deck;
                        s.engine.cancel_jump(deck);
                        s.show_part(part, cx);
                        w.focus(&s.focus, cx);
                    }))
                    .child(
                        div()
                            .w(px(7.))
                            .h(px(if edit { 26. } else { 18. }))
                            .rounded(px(2.))
                            .bg(color(part).opacity(if range.is_some() { 1. } else { 0.35 })),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_sm().font_semibold().child(part.name()))
                            .when(edit || range.is_none(), |e| {
                                e.child(div().text_xs().text_color(muted).child(match range {
                                    Some((a, z)) => format!("Bars {}–{z}", a + 1),
                                    None => "Not marked".to_owned(),
                                }))
                            }),
                    )
                    .children(range.zip(self.on(deck)).map(|((a, z), track)| {
                        v_flex()
                            .items_end()
                            .child(
                                div()
                                    .text_sm()
                                    .font_semibold()
                                    .child(clock(track.grid.bar(a), false)),
                            )
                            .when(edit, |e| {
                                e.child(div().text_xs().text_color(muted).child(phrases_text(
                                    f64::from(z - a) / f64::from(BARS_PER_PHRASE),
                                )))
                            })
                    }))
                    .when(edit && range.is_some(), |e| {
                        e.child(
                            div()
                                .absolute()
                                .right_1()
                                .top_0()
                                .bottom_0()
                                .flex()
                                .items_center()
                                .invisible()
                                .group_hover(group, |e| e.visible())
                                .child(
                                    Button::new(("clear", i))
                                        .icon(IconName::Close)
                                        .ghost()
                                        .xsmall()
                                        .tooltip(format!(
                                            "Clear the {}",
                                            part.name().to_lowercase()
                                        ))
                                        .on_click(cx.listener(move |s, _, _, cx| {
                                            cx.stop_propagation();
                                            s.edit_part("clear", part, cx, |t, drop| {
                                                t.clear_part(drop, part)
                                            });
                                        })),
                                ),
                        )
                    })
            })
            .collect();
        let whole = rows.split_off(Part::ALL.len());
        let suggested = edit && self.on(deck).is_some_and(|t| t.parts == Parts::Suggested);
        let help = if self.part.is_end() {
            "The phone fades a track in over the end of its intro, so that the verse starts right after. Press 4 where the verse starts, and 5 where the outro does."
        } else if self.drop_on(deck).is_some_and(|d| d.is_complete()) {
            "Drag an edge to move or resize a part. Edges snap to bars, and the build-up always ends at the drop."
        } else {
            "Play to where a part starts, then press 1 for the rest loop, 2 for the build-up or 3 for the drop."
        };
        v_flex()
            .gap_1p5()
            .when(edit || self.on(deck).is_some_and(|t| t.drops.len() > 1), |e| {
                e.child(div().pb_1().child(self.drop_tabs(deck, edit, cx)))
            })
            .children(rows)
            .when(edit, |e| {
                let title = div().pt_2().text_xs().text_color(muted).child("For the whole track");
                e.child(title).children(whole)
            })
            .when(suggested, |e| {
                e.child(
                    v_flex()
                        .mt_2()
                        .gap_2()
                        .p_3()
                        .rounded(cx.theme().radius)
                        .border_1()
                        .border_color(cx.theme().border)
                        .child(div().text_sm().child("These parts were suggested from the audio. Listen to each drop's lead-in, and move what is off. The track is exported once you say they're right."))
                        .child(Button::new("parts-right").icon(IconName::Check).label("They're right").small().secondary().on_click(cx.listener(|s, _, _, cx| s.parts_are_right(cx)))),
                )
            })
            .when(edit, |e| e.child(div().pt_2().text_sm().text_color(muted).child(help)))
    }

    fn tempos(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let deck = self.active;
        let Some(track) = self.on(deck) else { return v_flex() };
        let now = self.tempo_index();
        let tempos = track.grid.tempos().to_vec();
        let several = tempos.len() > 1;
        let rows = tempos.iter().enumerate().map(|(i, t)| {
            let at = t.at;
            h_flex()
                .id(("tempo", i))
                .h(px(48.))
                .px_3()
                .gap_3()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(if several && i == now {
                    cx.theme().ring
                } else {
                    cx.theme().transparent
                })
                .bg(if several && i == now {
                    cx.theme().accent
                } else {
                    cx.theme().secondary.opacity(0.55)
                })
                .hover(|e| e.bg(cx.theme().accent))
                .cursor_pointer()
                .on_click(cx.listener(move |s, _, w, cx| {
                    s.seek(s.active, at, cx);
                    s.show_bpm(true, w, cx);
                    w.focus(&s.focus, cx);
                }))
                .child(
                    v_flex()
                        .flex_1()
                        .child(
                            div()
                                .text_sm()
                                .font_semibold()
                                .child(format!("{} BPM", bpm_text(t.bpm))),
                        )
                        .child(div().text_xs().text_color(muted).child(format!(
                            "From bar {}, {}",
                            t.bar + 1,
                            clock(t.at, true)
                        ))),
                )
                .when(i > 0, |e| {
                    e.child(
                        Button::new(("remove-tempo", i))
                            .icon(IconName::Close)
                            .ghost()
                            .xsmall()
                            .tooltip("Remove this tempo change")
                            .on_click(cx.listener(move |s, _, w, cx| {
                                cx.stop_propagation();
                                s.remove_tempo(i, w, cx);
                            })),
                    )
                })
        });
        let rows: Vec<_> = rows.collect();
        let checked = track.grid_checked;
        v_flex()
            .gap_1p5()
            .children(rows)
            .when(!checked, |e| {
                e.child(
                    v_flex()
                        .mt_2()
                        .gap_2()
                        .p_3()
                        .rounded(cx.theme().radius)
                        .border_1()
                        .border_color(cx.theme().border)
                        .child(div().text_sm().child("This beatgrid was suggested from the audio. Turn on the metronome and listen if the clicks land on the beat."))
                        .child(Button::new("right").icon(IconName::Check).label("It's right").small().secondary().on_click(cx.listener(|s, _, _, cx| s.grid_is_right(cx)))),
                )
            })
            .child(div().pt_2().text_sm().text_color(muted).child(if several {
                "Changes apply to the tempo under the playhead. Drag a white flag to move a change."
            } else {
                "Put the playhead on the first kick of a bar and press First beat here. The tall lines should sit on the kicks."
            }))
    }

    fn lead_in(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let deck = self.active;
        let lead = self.plan(deck, self.press_at(deck, cx));
        let Some(lead) = lead else {
            return v_flex()
                .gap_2()
                .child(
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child("A drop needs all three parts before its lead-in can play."),
                )
                .child(
                    Button::new("go-mark")
                        .label("Mark parts")
                        .small()
                        .secondary()
                        .on_click(cx.listener(|s, _, _, cx| s.set_mode(Mode::Parts, cx))),
                );
        };
        let left = self.drop_in(deck);
        let several = self.on(deck).is_some_and(|t| t.drops.len() > 1);
        let row = |name: &'static str, value: String| {
            h_flex()
                .justify_between()
                .text_sm()
                .child(div().text_color(muted).child(name))
                .child(div().font_medium().child(value))
        };
        let longest = self.saved.longest;
        v_flex()
            .gap_3()
            .when(several, |e| e.child(self.drop_tabs(deck, false, cx)))
            .child(
                h_flex()
                    .gap_3()
                    .items_end()
                    .child(
                        div()
                            .text_size(px(60.))
                            .line_height(px(60.))
                            .font_bold()
                            .when(left.is_some_and(|l| l == 0.), |e| e.text_color(color(Part::Section)))
                            .child(format!("{:.1}", left.unwrap_or(lead.plan.drop))),
                    )
                    .child(div().pb_1().text_sm().font_medium().child("seconds to\nthe drop")),
            )
            .child(
                v_flex()
                    .gap_1()
                    .child(row("Wait in the rest loop", format!("{:.1} s", lead.plan.join)))
                    .child(row("Build-up", format!("{:.1} s", lead.plan.drop - lead.plan.join)))
                    .when(lead.plan.skip > 0, |e| e.child(row("Left out of the build-up", plural(lead.plan.skip as usize, "bar")))),
            )
            .child(
                v_flex()
                    .gap_2()
                    .child(div().text_sm().font_medium().child("Where you press in the rest loop"))
                    .child(Slider::new(&self.press).accessibility_label("Where you press in the rest loop")),
            )
            .child(
                h_flex()
                    .justify_between()
                    .child(div().text_sm().font_medium().child("Longest build-up"))
                    .child(
                        h_flex()
                            .gap_1()
                            .child(Button::new("less").icon(IconName::Minus).ghost().small().disabled(longest <= 10.).tooltip("5 seconds less").on_click(cx.listener(|s, _, _, cx| s.set_longest(-5., cx))))
                            .child(div().min_w(px(40.)).text_center().text_sm().child(format!("{longest:.0} s")))
                            .child(Button::new("more").icon(IconName::Plus).ghost().small().disabled(longest >= 90.).tooltip("5 seconds more").on_click(cx.listener(|s, _, _, cx| s.set_longest(5., cx)))),
                    ),
            )
            .child(div().text_sm().text_color(muted).child("Worked out the same way as on the phone, where the longest build-up is a setting of its own."))
    }

    fn set_longest(&mut self, by: f64, cx: &mut Context<Self>) {
        self.saved.longest = (self.saved.longest + by).clamp(10., 90.);
        self.save_soon(cx);
        cx.notify();
    }

    /// The letter at each end of the crossfader, which moves it all the way there.
    fn cross_end(&self, deck: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        Button::new(("cross", deck))
            .label(DECKS[deck])
            .ghost()
            .xsmall()
            .tooltip(format!("Only player {}", DECKS[deck]))
            .on_click(cx.listener(move |s, _, w, cx| s.move_cross(deck as f32, w, cx)))
    }

    /// Both players' parts, with the button that goes from one to the other between them.
    pub(super) fn two_panel(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let to = self.other_deck();
        let ready = self.decks[to].track.is_some() && self.decks[1 - to].track.is_some();
        let mut half = |deck: usize| {
            v_flex()
                .flex_1()
                .min_h_0()
                .gap_2()
                .when(deck == 1, |e| e.justify_end())
                .child(
                    div()
                        .text_sm()
                        .font_medium()
                        .text_color(muted)
                        .child(format!("Player {}", DECKS[deck])),
                )
                .child(if self.on(deck).is_some() {
                    self.parts(deck, false, cx).into_any_element()
                } else {
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child("Pick a track below and load it here.")
                        .into_any_element()
                })
        };
        let (a, b) = (half(0), half(1));
        let gains =
            [0, 1].map(|d| if self.decks[d].view.playing { self.decks[d].view.level } else { 0. });
        v_flex()
            .w(px(296.))
            .flex_none()
            .h_full()
            .p_3()
            .gap_3()
            .border_l_1()
            .border_color(cx.theme().border)
            .child(a)
            .child(
                v_flex()
                    .gap_2()
                    .child(Button::new("switch").icon(icon("arrow-left-right")).label(format!("Switch to {}", DECKS[to])).primary().small().w_full().disabled(!ready).on_click(cx.listener(move |s, _, w, cx| s.switch_to(to, w, cx))))
                    .child(
                        h_flex()
                            .gap_2()
                            .child(self.cross_end(0, cx))
                            .child(
                                div()
                                    .relative()
                                    .flex_1()
                                    .child(
                                        // The slider's own track fills up from the left, as if A were nothing.
                                        h_flex().absolute().inset_0().justify_center().child(
                                            div().absolute().left_0().right_0().h(px(4.)).rounded_full().bg(white().opacity(0.22)),
                                        ).child(div().w(px(2.)).h(px(12.)).rounded_full().bg(white().opacity(0.4))),
                                    )
                                    .child(
                                        Slider::new(&self.cross)
                                            .bg(gpui_kit::transparent_black())
                                            .text_color(white())
                                            .accessibility_label("Crossfader between player A and B"),
                                    ),
                            )
                            .child(self.cross_end(1, cx)),
                    )
                    .child(h_flex().gap_2().children([0, 1].map(|d| {
                        h_flex()
                            .flex_1()
                            .child(div().flex_1().h(px(4.)).rounded_full().bg(cx.theme().secondary).child(div().h_full().rounded_full().bg(white()).w(relative(gains[d]))))
                    })))
                    .child(div().text_xs().text_color(muted).child("Switch fades the other track in over its intro, as on the phone. Nothing is saved for the pair.")),
            )
            .child(b)
            .text_color(if self.two { cx.theme().foreground } else { ink() })
    }
}
