//! Questions that open over the window, and the choosing of files.
use super::*;
use crate::export::{check_folder, export, find_player};
use crate::track::Seen;
use gpui_kit::{
    component::{
        button::{Button, ButtonVariant, ButtonVariants as _},
        dialog::{DialogButtonProps, DialogFooter},
        input::Input,
        *,
    },
    prelude::FluentBuilder as _,
};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

impl Prep {
    pub(super) fn choose_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: true,
            multiple: true,
            prompt: Some("Add".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = chosen.await {
                let _ = this.update_in(cx, |this, window, cx| this.import(paths, window, cx));
            }
        })
        .detach();
    }

    /// A file that has moved since it was added can be pointed out again.
    pub(super) fn missing_file(
        &mut self,
        id: u32,
        error: &anyhow::Error,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(title) = self.track(id).map(|t| t.title.clone()) else { return };
        let app = cx.weak_entity();
        let note = Notification::error(format!("{error:#}"))
            .title(format!("{title} could not be opened"))
            .autohide(false)
            .action(move |_, _, _| {
                let app = app.clone();
                Button::new("locate").label("Find the file…").small().on_click(
                    move |_, window, cx| {
                        let _ = app.update(cx, |app, cx| app.locate(id, window, cx));
                    },
                )
            });
        window.push_notification(note, cx);
    }

    fn locate(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Use this file".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else { return };
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(path) = paths.into_iter().next() else { return };
                if let Some(track) = this.track_mut(id) {
                    track.path = path;
                    // It is listened to, unless it is known to be the same file.
                    track.seen = track.seen.or(Some(Seen::default()));
                    this.save_soon(cx);
                    this.load(this.active, id, window, cx);
                    this.check_files(false, window, cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn ask_remove(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(title) = self.track(id).map(|t| t.title.clone()) else { return };
        let app = cx.weak_entity();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let app = app.clone();
            dialog
                .confirm()
                .title(format!("Remove {title}?"))
                .description("Its beatgrid and marked parts are deleted, which cannot be undone. Your music file is not touched.")
                .button_props(DialogButtonProps::default().ok_text("Remove").ok_variant(ButtonVariant::Danger))
                .on_ok(move |_, window, cx| {
                    let _ = app.update(cx, |app, cx| app.remove(id, window, cx));
                    true
                })
        });
    }

    pub(super) fn edit_details(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Some((title, artist)) = self.track(id).map(|t| (t.title.clone(), t.artist.clone()))
        else {
            return;
        };
        let title = cx.new(|cx| InputState::new(window, cx).default_value(title));
        let artist = cx.new(|cx| InputState::new(window, cx).default_value(artist));
        let first = title.clone();
        let app = cx.entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let field = |name: &'static str, input: &Entity<InputState>| {
                v_flex()
                    .gap_1p5()
                    .child(div().text_sm().font_medium().child(name))
                    .child(Input::new(input))
            };
            let thumb = app.read(cx).store.thumb(id);
            let version = app.read(cx).covers;
            let choose = app.clone();
            let (saving, inputs) = (app.clone(), [title.clone(), artist.clone()]);
            let save = Rc::new(move |cx: &mut App| {
                let [title, artist] =
                    inputs.each_ref().map(|i| i.read(cx).value().trim().to_owned());
                saving.update(cx, |app, cx| {
                    if let Some(track) = app.track_mut(id) {
                        // The Player needs both, so an empty box keeps what was there.
                        if !title.is_empty() {
                            track.title = title;
                        }
                        if !artist.is_empty() {
                            track.artist = artist;
                        }
                    }
                    app.save_soon(cx);
                    app.sync_rows(cx);
                });
            });
            let enter = save.clone();
            dialog
                .w(px(500.))
                .title("Edit details")
                .child(
                    h_flex()
                        .gap_4()
                        .items_start()
                        .child(
                            v_flex()
                                .gap_2()
                                .child(
                                    img(thumb)
                                        .id(("cover", version))
                                        .size(px(116.))
                                        .rounded(px(6.)),
                                )
                                .child(
                                    Button::new("choose-cover")
                                        .label("Choose cover…")
                                        .small()
                                        .outline()
                                        .on_click(move |_, window, cx| {
                                            choose.update(cx, |app, cx| {
                                                app.choose_cover(id, window, cx)
                                            });
                                        }),
                                ),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .gap_4()
                                .child(field("Title", &title))
                                .child(field("Artist", &artist)),
                        ),
                )
                .on_ok(move |_, _, cx| {
                    enter(cx);
                    true
                })
                .footer(
                    DialogFooter::new()
                        .child(
                            Button::new("no")
                                .label("Cancel")
                                .outline()
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(Button::new("save").label("Save").primary().on_click(
                            move |_, window, cx| {
                                save(cx);
                                window.close_dialog(cx);
                            },
                        )),
                )
        });
        // The dialog takes the focus when it opens, so this comes after.
        window.defer(cx, move |window, cx| {
            window
                .defer(cx, move |window, cx| first.update(cx, |input, cx| input.focus(window, cx)));
        });
    }

    fn choose_cover(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Use as cover".into()),
        });
        let store = self.store.clone();
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else { return };
            let work = cx.background_spawn(async move {
                let picture = std::fs::read(paths.first()?).ok()?;
                image::load_from_memory(&picture).ok()?;
                store.save_cover(id, Some(&picture), "").ok()
            });
            let color = work.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(color) = color else {
                    window.push_notification(
                        Notification::error("That is not a JPEG or PNG picture"),
                        cx,
                    );
                    return;
                };
                if let Some(track) = this.track_mut(id) {
                    track.color = color;
                }
                this.covers += 1;
                cx.remove_asset::<ImgResourceLoader>(&Resource::Path(this.store.thumb(id).into()));
                this.save_soon(cx);
                this.sync_rows(cx);
                window.refresh();
            });
        })
        .detach();
    }

    pub(super) fn ask_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.exporting.is_some() || window.has_active_dialog(cx) {
            return;
        }
        let app = cx.entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let state = app.read(cx);
            let (muted, line) = (cx.theme().muted_foreground, cx.theme().border);
            let ready = state.saved.tracks.iter().filter(|t| t.status().is_ready()).count();
            let left: Vec<_> = state
                .saved
                .tracks
                .iter()
                .filter(|t| !t.status().is_ready())
                .map(|t| (t.id, t.title.clone(), t.status().text(), state.store.thumb(t.id)))
                .collect();
            let to = state.saved.export_to.clone();
            let problem = check_folder(&to, &state.saved.tracks).err().map(|e| e.to_string());
            let player = find_player();
            let problem = problem.or(player.is_none().then(|| "The Player is missing. Build it with bun run build in the player folder".to_owned()));
            let can = ready > 0 && problem.is_none();
            let (choose, go) = (app.clone(), app.clone());
            dialog
                .w(px(580.))
                .title(if ready == 0 { "Nothing is ready to export yet".to_owned() } else { format!("Export {}", plural(ready, "track")) })
                .child(
                    v_flex()
                        .gap_5()
                        .child(div().text_sm().text_color(muted).child("Makes one folder with the Player, the track data and copies of your music. Upload it with your FTP program."))
                        .child(
                            v_flex()
                                .gap_2()
                                .child(div().text_sm().font_medium().child("Save to"))
                                .child(
                                    h_flex()
                                        .gap_2()
                                        .child(div().flex_1().min_w_0().h(px(32.)).px_3().rounded(cx.theme().radius).border_1().border_color(line).text_sm().line_height(px(30.)).truncate().child(short_path(&to)))
                                        .child(Button::new("choose").icon(IconName::Folder).label("Choose").outline().on_click(move |_, window, cx| {
                                            choose.update(cx, |app, cx| app.choose_export(window, cx));
                                        })),
                                )
                                .child(match &problem {
                                    Some(text) => div().text_xs().text_color(cx.theme().danger).child(text.clone()),
                                    None if to.exists() => div().text_xs().text_color(muted).child("Replaces the last export in this folder."),
                                    None => div().text_xs().text_color(muted).child("The folder will be made for you."),
                                }),
                        )
                        .when(!left.is_empty(), |e| {
                            e.child(
                                v_flex()
                                    .child(div().pb_2().text_sm().font_medium().child(format!("{} left out", plural(left.len(), "track"))))
                                    .child(v_flex().id("left-out").max_h(px(220.)).overflow_y_scroll().children(left.into_iter().map(|(id, title, status, thumb)| {
                                        let app = app.clone();
                                        h_flex()
                                            .h(px(42.))
                                            .flex_none()
                                            .gap_3()
                                            .border_t_1()
                                            .border_color(line)
                                            .text_sm()
                                            .child(img(thumb).size(px(26.)).rounded(px(3.)).flex_none())
                                            .child(div().flex_1().min_w_0().truncate().font_medium().child(title))
                                            .child(div().flex_none().text_color(muted).child(status))
                                            .child(Button::new(("finish", id as usize)).label("Finish").outline().xsmall().on_click(move |_, window, cx| {
                                                window.close_dialog(cx);
                                                app.update(cx, |app, cx| {
                                                    app.load(app.active, id, window, cx);
                                                    app.set_mode(Mode::Parts, cx);
                                                });
                                            }))
                                    }))),
                            )
                        }),
                )
                .footer(
                    DialogFooter::new()
                        .child(Button::new("no").label("Cancel").outline().on_click(|_, window, cx| window.close_dialog(cx)))
                        .child(Button::new("yes").label("Export").primary().disabled(!can).on_click(move |_, window, cx| {
                            window.close_dialog(cx);
                            go.update(cx, |app, cx| app.check_files(true, window, cx));
                        })),
                )
        });
    }

    fn choose_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Export here".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else { return };
            let _ = this.update(cx, |this, cx| {
                if let Some(folder) = paths.into_iter().next() {
                    this.saved.export_to = folder;
                    this.save_soon(cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Exports what is ready, without the tracks in `skip`.
    pub(super) fn export_now(&mut self, skip: &[u32], window: &mut Window, cx: &mut Context<Self>) {
        self.exporting = None;
        let Some(player) = find_player() else { return };
        let (store, to) = (self.store.clone(), self.saved.export_to.clone());
        let mut tracks = self.saved.tracks.clone();
        tracks.retain(|t| !skip.contains(&t.id));
        let playlists = self.saved.playlists.clone();
        let done = Arc::new(AtomicUsize::new(0));
        let total = tracks.iter().filter(|t| t.status().is_ready()).count();
        self.exporting = Some((done.clone(), total));
        let folder = to.clone();
        let work = cx.background_spawn(async move {
            export(&store, &tracks, &playlists, &player, &to, |n| done.store(n, Ordering::Relaxed))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = work.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.exporting = None;
                let note = match result {
                    Ok(count) => {
                        Notification::success(format!("Exported {}", plural(count, "track")))
                            .autohide(false)
                            .action(move |_, _, _| {
                                let folder = folder.clone();
                                Button::new("reveal")
                                    .label("Show in Finder")
                                    .small()
                                    .on_click(move |_, _, cx| cx.reveal_path(&folder))
                            })
                    }
                    Err(error) => Notification::error(format!("{error:#}"))
                        .title("The export stopped")
                        .autohide(false),
                };
                window.push_notification(note, cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

/// "~/Music/export" instead of the whole path.
fn short_path(path: &Path) -> String {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    match home.and_then(|h| path.strip_prefix(h).ok().map(Path::to_owned)) {
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}
