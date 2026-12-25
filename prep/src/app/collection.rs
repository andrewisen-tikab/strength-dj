//! The list of tracks, with a small waveform for each.
use super::{
    decks::{GREEN, color, icon},
    *,
};
use crate::track::{Genre, Status, clock};
use gpui_kit::{
    component::{
        button::{Button, ButtonVariants as _},
        input::Input,
        menu::{PopupMenu, PopupMenuItem},
        table::{Column, ColumnSort, DataTable, TableDelegate},
        *,
    },
    prelude::FluentBuilder as _,
    white,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    All,
    Ready,
    Unfinished,
    Playlist(u32),
}

impl Filter {
    pub fn takes(self, track: &Track) -> bool {
        match self {
            // A playlist knows its own tracks.
            Self::All | Self::Playlist(_) => true,
            Self::Ready => track.status().is_ready(),
            Self::Unfinished => !track.status().is_ready(),
        }
    }
}

/// What the list shows of a track.
pub struct Row {
    pub id: u32,
    title: SharedString,
    artist: SharedString,
    genre: Genre,
    bpm: SharedString,
    tempo: f64,
    duration: f64,
    drops: usize,
    status: Status,
    checked: bool,
    thumb: PathBuf,
    preview: Option<Arc<RenderImage>>,
    /// Parts as shares of the whole track.
    parts: Vec<(Part, f32, f32)>,
    /// The players it is loaded on.
    loaded: Vec<&'static str>,
}

impl Row {
    pub fn new(
        t: &Track,
        preview: Option<Arc<RenderImage>>,
        thumb: PathBuf,
        loaded: &[Option<u32>],
    ) -> Self {
        let share = |bar: i32| (t.grid.bar(bar) / t.duration) as f32;
        let parts = t
            .drops
            .iter()
            .flat_map(|d| Part::ALL.into_iter().filter_map(|p| Some((p, d.range(p)?))))
            .chain(Part::ENDS.into_iter().filter_map(|p| Some((p, t.range(0, p)?))));
        Self {
            id: t.id,
            title: t.title.clone().into(),
            artist: t.artist.clone().into(),
            genre: t.genre,
            bpm: t.grid.text().into(),
            tempo: t.grid.tempos()[0].bpm,
            duration: t.duration,
            drops: t.drops.iter().filter(|d| d.is_complete()).count(),
            status: t.status(),
            checked: t.grid_checked,
            thumb,
            preview,
            parts: parts.map(|(p, (a, z))| (p, share(a), share(z) - share(a))).collect(),
            loaded: DECKS
                .into_iter()
                .zip(loaded)
                .filter(|(_, l)| **l == Some(t.id))
                .map(|(name, _)| name)
                .collect(),
        }
    }
}

/// A track being dragged from the list to a player.
#[derive(Clone)]
pub struct Carried {
    pub id: u32,
    title: SharedString,
    thumb: PathBuf,
    /// Where in the row it was taken hold of, so that it is drawn next to the pointer.
    held: Point<Pixels>,
}

impl Render for Carried {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().pl(self.held.x + px(12.)).pt(self.held.y + px(8.)).child(
            h_flex()
                .gap_2()
                .p_1p5()
                .pr_3()
                .max_w(px(320.))
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().popover)
                .text_color(cx.theme().foreground)
                .shadow_lg()
                .text_sm()
                .font_medium()
                .child(img(self.thumb.clone()).size(px(26.)).rounded(px(3.)).flex_none())
                .child(div().truncate().child(self.title.clone())),
        )
    }
}

pub struct Rows {
    app: WeakEntity<Prep>,
    pub rows: Vec<Row>,
    columns: Vec<Column>,
    sort: Option<(usize, bool)>,
    two: bool,
    /// The rows are a playlist, in the user's own order.
    listed: bool,
    /// That playlist has no tracks yet.
    empty: bool,
}

impl Rows {
    pub fn new(app: WeakEntity<Prep>) -> Self {
        let columns = vec![
            Column::new("preview", "Preview").width(px(230.)).min_width(px(120.)),
            Column::new("title", "Track").width(px(340.)).min_width(px(160.)).sortable(),
            Column::new("artist", "Artist").width(px(180.)).min_width(px(80.)).sortable(),
            Column::new("genre", "Genre").width(px(84.)).sortable(),
            Column::new("bpm", "BPM").width(px(86.)).text_right().sortable(),
            Column::new("time", "Time").width(px(76.)).text_right().sortable(),
            Column::new("drops", "Drops").width(px(82.)).text_right().sortable(),
            Column::new("status", "Status").width(px(290.)).min_width(px(120.)).sortable(),
        ];
        Self { app, rows: Vec::new(), columns, sort: None, two: false, listed: false, empty: false }
    }

    pub fn set(&mut self, rows: Vec<Row>, two: bool, listed: bool, empty: bool) {
        self.rows = rows;
        (self.two, self.listed, self.empty) = (two, listed, empty);
        self.order();
    }

    /// Shares the width between the columns that can do with more or less of it.
    pub fn fit(&mut self, width: Pixels) {
        let shares = [(0, 0.2), (1, 0.34), (2, 0.2), (7, 0.26)];
        let numbers = [3, 4, 5, 6].iter().fold(px(0.), |sum, i| sum + self.columns[*i].width);
        for (i, share) in shares {
            self.columns[i].width = ((width - numbers) * share).max(px(120.));
        }
    }

    fn order(&mut self) {
        let Some((column, up)) = self.sort else {
            // Newest first would hide what was just added below the fold; ids follow the order added.
            if !self.listed {
                self.rows.sort_by_key(|r| r.id);
            }
            return;
        };
        let lower = |s: &SharedString| s.to_lowercase();
        self.rows.sort_by(|a, b| {
            let order = match column {
                1 => lower(&a.title).cmp(&lower(&b.title)),
                2 => lower(&a.artist).cmp(&lower(&b.artist)),
                3 => a.genre.cmp(&b.genre),
                4 => a.tempo.total_cmp(&b.tempo),
                5 => a.duration.total_cmp(&b.duration),
                6 => a.drops.cmp(&b.drops),
                _ => (!a.status.is_ready(), a.status.text())
                    .cmp(&(!b.status.is_ready(), b.status.text())),
            };
            if up { order } else { order.reverse() }
        });
    }
}

impl TableDelegate for Rows {
    fn columns_count(&self, _: &App) -> usize {
        self.columns.len()
    }

    fn rows_count(&self, _: &App) -> usize {
        self.rows.len()
    }

    fn column(&self, ix: usize, _: &App) -> Column {
        self.columns[ix].clone()
    }

    fn perform_sort(
        &mut self,
        ix: usize,
        sort: ColumnSort,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        self.sort = match sort {
            ColumnSort::Ascending => Some((ix, true)),
            ColumnSort::Descending => Some((ix, false)),
            ColumnSort::Default => None,
        };
        self.order();
        cx.notify();
    }

    fn cell_label(&self, row: usize, col: usize, _: &App) -> Option<SharedString> {
        let row = self.rows.get(row)?;
        Some(match col {
            1 => row.title.clone(),
            2 => row.artist.clone(),
            3 => row.genre.name().into(),
            4 => row.bpm.clone(),
            5 => clock(row.duration, false).into(),
            6 => row.drops.to_string().into(),
            7 => row.status.text().into(),
            _ => return None,
        })
    }

    fn render_tr(
        &mut self,
        ix: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> Stateful<Div> {
        let row = div().id(("row", ix));
        let Some(r) = self.rows.get(ix) else { return row };
        let carried = Carried {
            id: r.id,
            title: r.title.clone(),
            thumb: r.thumb.clone(),
            held: point(px(0.), px(0.)),
        };
        let row = row.on_drag(carried, |c, held, _, cx| cx.new(|_| Carried { held, ..c.clone() }));
        if !self.listed || self.sort.is_some() {
            return row;
        }
        // A playlist in its own order can be put in another one by dragging.
        let (app, at) = (self.app.clone(), r.id);
        row.drag_over::<Carried>(|e, _, _, _| e.bg(rgb(0x3b82f6).opacity(0.25))).on_drop(
            move |track: &Carried, _, cx| {
                let _ = app.update(cx, |app, cx| app.move_in_playlist(track.id, at, cx));
            },
        )
    }

    fn render_td(
        &mut self,
        ix: usize,
        col: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let Some(row) = self.rows.get(ix) else { return div().into_any_element() };
        let muted = cx.theme().muted_foreground;
        match col {
            0 => div()
                .relative()
                .w_full()
                .h(px(28.))
                .children(row.preview.clone().map(|p| {
                    img(ImageSource::Render(p))
                        .absolute()
                        .top_0()
                        .h(px(22.))
                        .w_full()
                        .object_fit(ObjectFit::Fill)
                }))
                .children(row.parts.iter().map(|(part, from, wide)| {
                    div()
                        .absolute()
                        .bottom(px(1.))
                        .h(px(2.))
                        .left(relative(*from))
                        .w(relative(*wide))
                        .bg(color(*part))
                }))
                .into_any_element(),
            1 => h_flex()
                .gap_2p5()
                .min_w_0()
                .child(img(row.thumb.clone()).size(px(26.)).rounded(px(3.)).flex_none())
                .child(div().truncate().font_medium().child(row.title.clone()))
                .children(row.loaded.iter().map(|name| {
                    div()
                        .flex_none()
                        .px_1p5()
                        .rounded(px(4.))
                        .bg(white())
                        .text_color(super::decks::ink())
                        .text_xs()
                        .font_semibold()
                        .child(if self.two { *name } else { "Loaded" })
                }))
                .into_any_element(),
            2 => div().truncate().text_color(muted).child(row.artist.clone()).into_any_element(),
            3 => div().text_color(muted).child(row.genre.name()).into_any_element(),
            4 => row.bpm.clone().into_any_element(),
            5 => clock(row.duration, false).into_any_element(),
            6 => div()
                .when(row.drops == 0, |e| e.text_color(muted))
                .child(row.drops.to_string())
                .into_any_element(),
            _ => {
                let (name, tint, text) = match &row.status {
                    Status::Ready => ("circle-check", rgb(GREEN).into(), row.status.text()),
                    Status::Unmarked if !row.checked => {
                        ("circle-dashed", muted, "Check the beatgrid".into())
                    }
                    _ => ("circle-dashed", muted, row.status.text()),
                };
                h_flex()
                    .gap_2()
                    .min_w_0()
                    .child(icon(name).xsmall().text_color(tint))
                    .child(
                        div()
                            .truncate()
                            .when(!row.status.is_ready(), |e| e.text_color(muted))
                            .child(text),
                    )
                    .into_any_element()
            }
        }
    }

    fn context_menu(
        &mut self,
        ix: usize,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> PopupMenu {
        let Some((id, genre)) = self.rows.get(ix).map(|r| (r.id, r.genre)) else { return menu };
        let app = self.app.clone();
        let genres = PopupMenu::build(window, cx, move |menu, _, _| {
            Genre::ALL.into_iter().fold(menu, |menu, to| {
                let app = app.clone();
                menu.item(PopupMenuItem::new(to.name()).checked(to == genre).on_click(
                    move |_, window, cx| {
                        let _ = app.update(cx, |app, cx| app.set_genre(&[id], to, window, cx));
                    },
                ))
            })
        });
        let app = self.app.clone();
        let lists: Vec<(u32, String)> = app.upgrade().map_or(Vec::new(), |app| {
            app.read(cx).saved.playlists.iter().map(|p| (p.id, p.name.clone())).collect()
        });
        let playlists = PopupMenu::build(window, cx, move |menu, _, _| {
            let any = !lists.is_empty();
            let menu = lists.into_iter().fold(menu, |menu, (list, name)| {
                let app = app.clone();
                menu.item(PopupMenuItem::new(name).on_click(move |_, window, cx| {
                    let _ = app.update(cx, |app, cx| app.add_to_playlist(list, id, window, cx));
                }))
            });
            let menu = if any { menu.separator() } else { menu };
            menu.item(PopupMenuItem::new("New playlist").on_click(move |_, window, cx| {
                let _ = app.update(cx, |app, cx| app.new_playlist(vec![id], window, cx));
            }))
        });
        let item = |label: &'static str,
                    act: fn(&mut Prep, u32, &mut Window, &mut Context<Prep>)| {
            let app = self.app.clone();
            PopupMenuItem::new(label).on_click(move |_, window, cx| {
                let _ = app.update(cx, |app, cx| act(app, id, window, cx));
            })
        };
        let menu = if self.two {
            menu.item(item("Load to player A", |s, id, w, cx| s.load(0, id, w, cx)))
                .item(item("Load to player B", |s, id, w, cx| s.load(1, id, w, cx)))
        } else {
            menu.item(item("Load", |s, id, w, cx| s.load(0, id, w, cx)))
        };
        let menu = menu.separator().item(PopupMenuItem::submenu("Add to playlist", playlists));
        let menu = if self.listed {
            menu.item(item("Remove from this playlist", |s, id, _, cx| s.take_out(id, cx)))
        } else {
            menu
        };
        menu.item(PopupMenuItem::submenu("Genre", genres))
            .separator()
            .item(item("Edit details…", |s, id, w, cx| s.edit_details(id, w, cx)))
            .item(item("Detect the beatgrid again", |s, id, w, cx| s.detect_again(id, w, cx)))
            .item(item("Suggest the parts again", |s, id, w, cx| s.suggest_again(id, w, cx)))
            .item(item("Show in Finder", |s, id, _, cx| {
                if let Some(track) = s.track(id) {
                    cx.reveal_path(&track.path);
                }
            }))
            .separator()
            .item(item("Remove from the collection…", |s, id, w, cx| s.ask_remove(id, w, cx)))
    }

    fn render_empty(
        &mut self,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let text = if self.empty {
            "Drag tracks from All tracks onto this playlist, or drop files here"
        } else {
            "No tracks match"
        };
        h_flex().size_full().justify_center().text_color(cx.theme().muted_foreground).child(text)
    }
}

impl Prep {
    pub(super) fn collection(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let all = self.saved.tracks.len();
        let ready = self.saved.tracks.iter().filter(|t| t.status().is_ready()).count();
        let items = [
            (Filter::All, "All tracks", "library", all),
            (Filter::Ready, "Ready", "circle-check", ready),
            (Filter::Unfinished, "Unfinished", "circle-dashed", all - ready),
        ];
        let playlist = match self.filter {
            Filter::Playlist(id) => self.saved.playlist(id).map(|p| p.name.clone()),
            _ => None,
        };
        let add_to =
            playlist.as_ref().map_or("Add to the collection".into(), |p| format!("Add to {p}"));
        let title: SharedString = match playlist {
            Some(name) => name.into(),
            None => items.iter().find(|i| i.0 == self.filter).map_or("", |i| i.1).into(),
        };
        let side = v_flex()
            .w(px(200.))
            .flex_none()
            .p_2()
            .gap_0p5()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().border)
            .children(items.into_iter().enumerate().map(|(i, (filter, name, picture, count))| {
                let on = filter == self.filter;
                h_flex()
                    .id(("filter", i))
                    .role(Role::Button)
                    .aria_label(name)
                    .h(px(32.))
                    .px_2()
                    .gap_2()
                    .rounded(cx.theme().radius)
                    .cursor_pointer()
                    .text_sm()
                    .font_medium()
                    .when(on, |e| e.bg(cx.theme().table_active))
                    .when(!on, |e| e.hover(|e| e.bg(cx.theme().secondary)))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.filter = filter;
                        s.sync_rows(cx);
                    }))
                    .child(icon(picture).small())
                    .child(div().flex_1().child(name))
                    .child(div().text_xs().text_color(muted).child(count.to_string()))
                    .test_support()
            }))
            .child(self.playlists(cx));
        let picked = self.selected(cx);
        let load = |deck: usize| {
            cx.listener(move |s: &mut Self, _: &ClickEvent, window, cx| {
                if let Some(id) = s.selected(cx) {
                    s.load(deck, id, window, cx);
                }
            })
        };
        let bar = h_flex()
            .h(px(46.))
            .flex_none()
            .px_3()
            .gap_2()
            .child(div().text_sm().font_semibold().child(title))
            .child(div().flex_1())
            .when(self.two, |e| {
                e.child(div().text_sm().text_color(muted).child("Load to"))
                    .child(
                        Button::new("load-a")
                            .label("A")
                            .small()
                            .secondary()
                            .disabled(picked.is_none())
                            .tooltip_with_action(
                                "Load the selected track to player A",
                                &LoadSelected,
                                None,
                            )
                            .on_click(load(0)),
                    )
                    .child(
                        Button::new("load-b")
                            .label("B")
                            .small()
                            .secondary()
                            .disabled(picked.is_none())
                            .tooltip_with_action(
                                "Load the selected track to player B",
                                &LoadSelectedB,
                                None,
                            )
                            .on_click(load(1)),
                    )
            })
            .child(
                div().w(px(250.)).child(
                    Input::new(&self.search)
                        .small()
                        .cleanable(true)
                        .prefix(icon("search").small().text_color(muted)),
                ),
            );
        let list = if all == 0 {
            v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_3()
                .child(icon("music").size(px(36.)).text_color(muted))
                .child(div().text_lg().font_semibold().child("Drop your songs here"))
                .child(div().text_sm().text_color(muted).child("Files or whole folders. They stay where they are, and each gets a suggested beatgrid."))
                .child(Button::new("first-import").icon(IconName::Plus).label("Choose files").primary().on_click(cx.listener(|s, _, w, cx| s.choose_files(w, cx))))
                .into_any_element()
        } else {
            div()
                .flex_1()
                .min_h_0()
                .child(DataTable::new(&self.table).bordered(false).stripe(true))
                .into_any_element()
        };
        h_flex()
            .id("collection")
            .group("collection")
            .relative()
            .flex_1()
            .min_h_0()
            .items_stretch()
            .border_t_1()
            .border_color(cx.theme().border)
            .on_drop(cx.listener(|s, paths: &ExternalPaths, w, cx| {
                s.import(paths.paths().to_vec(), w, cx)
            }))
            .child(side)
            .child(v_flex().flex_1().min_w_0().h_full().child(bar).child(list))
            .child(
                v_flex()
                    .absolute()
                    .inset_0()
                    .invisible()
                    // Without a group of its own, it would never notice the drag.
                    .group("add-here")
                    .group_drag_over::<ExternalPaths>("collection", |e| e.visible())
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .border_2()
                    .border_color(rgb(0x3b82f6))
                    .bg(rgb(0x0b1530).opacity(0.94))
                    .child(icon("download").size(px(26.)))
                    .child(div().text_lg().font_semibold().child(add_to))
                    .child(
                        div().text_sm().text_color(muted).child("Your files stay where they are."),
                    ),
            )
    }
}
