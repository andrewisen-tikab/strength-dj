//! The playlists beside the list of tracks, as in rekordbox: made with +, filled by dragging.
use super::{
    collection::{Carried, Filter},
    decks::icon,
    *,
};
use crate::track::Genre;
use gpui_kit::{
    component::{
        button::{Button, ButtonVariant, ButtonVariants as _},
        dialog::DialogButtonProps,
        input::Input,
        menu::{ContextMenuExt as _, PopupMenuItem},
        *,
    },
    prelude::FluentBuilder as _,
};

const UNTITLED: &str = "Untitled playlist";

impl Prep {
    pub(super) fn new_playlist(
        &mut self,
        tracks: Vec<u32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = self.saved.new_playlist(UNTITLED, tracks);
        self.save_soon(cx);
        self.name_playlist(id, window, cx);
    }

    /// Turns a playlist's name into a text box.
    fn name_playlist(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        // Another one may still be getting its name in the same text box.
        self.named(cx);
        let Some(list) = self.saved.playlist(id) else { return };
        // A new one is named by typing, with nothing to delete first.
        let name = if list.name == UNTITLED { String::new() } else { list.name.clone() };
        self.naming = Some(id);
        self.name.update(cx, |input, cx| {
            input.set_value(name, window, cx);
        });
        let input = self.name.clone();
        // The menu gives the focus back when it closes, so this comes after.
        window.defer(cx, move |window, cx| {
            window.defer(cx, move |window, cx| input.update(cx, |i, cx| i.focus(window, cx)));
        });
        cx.notify();
    }

    pub(super) fn named(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.naming.take() else { return };
        let name = self.name.read(cx).value().trim().to_owned();
        if let Some(list) = self.saved.playlist_mut(id).filter(|_| !name.is_empty()) {
            list.name = name;
        }
        self.save_soon(cx);
        cx.notify();
    }

    pub(super) fn add_to_playlist(
        &mut self,
        list: u32,
        track: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(list) = self.saved.playlist_mut(list) else { return };
        if !list.add(track) {
            let text = format!("That track is already in {}", list.name);
            window.push_notification(Notification::info(text), cx);
            return;
        }
        self.save_soon(cx);
        self.sync_rows(cx);
    }

    /// Takes a track out of the playlist that is shown. It stays in the collection.
    pub(super) fn take_out(&mut self, track: u32, cx: &mut Context<Self>) {
        let Filter::Playlist(id) = self.filter else { return };
        if let Some(list) = self.saved.playlist_mut(id) {
            list.tracks.retain(|t| *t != track);
        }
        self.save_soon(cx);
        self.sync_rows(cx);
    }

    pub(super) fn move_in_playlist(&mut self, track: u32, at: u32, cx: &mut Context<Self>) {
        let Filter::Playlist(id) = self.filter else { return };
        if let Some(list) = self.saved.playlist_mut(id) {
            list.place(track, at);
        }
        self.save_soon(cx);
        self.sync_rows(cx);
    }

    fn ask_delete(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.saved.playlist(id).map(|p| p.name.clone()) else { return };
        let app = cx.weak_entity();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let app = app.clone();
            dialog
                .confirm()
                .title(format!("Delete {name}?"))
                .description("Its tracks stay in the collection.")
                .button_props(
                    DialogButtonProps::default()
                        .ok_text("Delete")
                        .ok_variant(ButtonVariant::Danger),
                )
                .on_ok(move |_, _, cx| {
                    let _ = app.update(cx, |app, cx| {
                        app.saved.playlists.retain(|p| p.id != id);
                        if app.filter == Filter::Playlist(id) {
                            app.filter = Filter::All;
                        }
                        app.save_soon(cx);
                        app.sync_rows(cx);
                    });
                    true
                })
        });
    }

    /// Changes the genre, and looks for the parts in the way that suits the new one.
    pub(super) fn set_genre(
        &mut self,
        tracks: &[u32],
        genre: Genre,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for id in tracks {
            self.edit("genre", *id, cx, |t| t.set_genre(genre));
        }
        let new = |t: &&Track| tracks.contains(&t.id) && t.parts == Parts::New;
        let count = self.saved.tracks.iter().filter(new).count();
        if count > 0 {
            let text =
                format!("Finding the parts of {} as {}", plural(count, "track"), genre.name());
            window.push_notification(Notification::info(text), cx);
        }
        self.suggest_missing(window, cx);
    }

    pub(super) fn playlists(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let tint: Hsla = rgb(0x3b82f6).into();
        let items: Vec<_> = self
            .saved
            .playlists
            .iter()
            .map(|list| {
                let id = list.id;
                let row = h_flex()
                    .id(("playlist", id))
                    .h(px(32.))
                    .flex_none()
                    .px_2()
                    .gap_2()
                    .rounded(cx.theme().radius)
                    .text_sm()
                    .font_medium();
                if self.naming == Some(id) {
                    return row
                        .px_0()
                        .child(Input::new(&self.name).small().prefix(icon("list-music").small()))
                        .into_any_element();
                }
                let app = cx.weak_entity();
                let on = self.filter == Filter::Playlist(id);
                row.role(Role::Button)
                    .aria_label(list.name.clone())
                    .cursor_pointer()
                    .border_1()
                    .border_color(transparent_black())
                    .when(on, |e| e.bg(cx.theme().secondary))
                    .hover(|e| e.bg(cx.theme().secondary))
                    .drag_over::<Carried>(move |e, _, _, _| {
                        e.border_color(tint).bg(tint.opacity(0.2))
                    })
                    .on_drop(cx.listener(move |s, track: &Carried, w, cx| {
                        s.add_to_playlist(id, track.id, w, cx);
                    }))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.filter = Filter::Playlist(id);
                        s.sync_rows(cx);
                    }))
                    .child(icon("list-music").small())
                    .child(div().flex_1().min_w_0().truncate().child(list.name.clone()))
                    .child(div().text_xs().text_color(muted).child(list.tracks.len().to_string()))
                    .test_support()
                    .context_menu(move |menu, window, cx| {
                        let item = |label: &'static str,
                                    act: fn(&mut Prep, u32, &mut Window, &mut Context<Prep>)| {
                            let app = app.clone();
                            PopupMenuItem::new(label).on_click(move |_, window, cx| {
                                let _ = app.update(cx, |app, cx| act(app, id, window, cx));
                            })
                        };
                        let to = app.clone();
                        menu.item(item("Rename", |s, id, w, cx| s.name_playlist(id, w, cx)))
                            .submenu(
                                "Set the genre of its tracks",
                                window,
                                cx,
                                move |menu, _, _| {
                                    Genre::ALL.into_iter().fold(menu, |menu, genre| {
                                        let app = to.clone();
                                        menu.item(PopupMenuItem::new(genre.name()).on_click(
                                            move |_, window, cx| {
                                                let _ = app.update(cx, |app, cx| {
                                                    let tracks = app.saved.playlist(id);
                                                    let tracks = tracks.map(|p| p.tracks.clone());
                                                    let tracks = tracks.unwrap_or_default();
                                                    app.set_genre(&tracks, genre, window, cx);
                                                });
                                            },
                                        ))
                                    })
                                },
                            )
                            .separator()
                            .item(item("Delete playlist…", |s, id, w, cx| {
                                s.ask_delete(id, w, cx)
                            }))
                    })
                    .into_any_element()
            })
            .collect();
        v_flex()
            .flex_1()
            .min_h_0()
            .child(
                h_flex()
                    .h(px(32.))
                    .mt_2()
                    .flex_none()
                    .pl_2()
                    .justify_between()
                    .text_xs()
                    .font_semibold()
                    .text_color(muted)
                    .child("Playlists")
                    .child(
                        Button::new("new-playlist")
                            .icon(icon("plus"))
                            .ghost()
                            .xsmall()
                            .tooltip("New playlist")
                            .on_click(cx.listener(|s, _, w, cx| s.new_playlist(Vec::new(), w, cx))),
                    ),
            )
            .child(
                v_flex()
                    .id("playlists")
                    .flex_1()
                    .min_h_0()
                    .gap_0p5()
                    .overflow_y_scroll()
                    .children(items),
            )
    }
}
