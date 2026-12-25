//! The window: what it remembers, and everything the user can do in it.
mod collection;
mod decks;
mod dialogs;
mod panel;
mod playlists;
#[cfg(all(test, feature = "driver"))]
mod running;

use crate::{
    audio::{Engine, View},
    decode::{Audio, decode},
    grid::{BARS_PER_PHRASE, Bars, CROSSFADE, Grid, Plan, bpm_text, plan_lead_in},
    importing::Importing,
    parts::{self, Found},
    search::search,
    store::{Collection, Store, read_player_library},
    track::{Drop, Ends, Genre, Part, Parts, Seen, Track},
    wave::{Levels, picture},
};
use collection::{Carried, Filter, Row, Rows};
use gpui_kit::{
    component::{
        WindowExt as _,
        input::{InputEvent, InputState},
        notification::Notification,
        slider::{SliderEvent, SliderState},
        table::{TableEvent, TableState},
    },
    *,
};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

actions!(
    strength_dj,
    [
        AddDrop,
        BarBack,
        BarForward,
        CloseWindow,
        Export,
        Import,
        LoadSelected,
        LoadSelectedB,
        Mark1,
        Mark2,
        Mark3,
        Mark4,
        Mark5,
        NewPlaylist,
        NextDrop,
        NextDropB,
        NudgeLater,
        NudgeEarlier,
        PhraseBack,
        PhraseForward,
        PreviousDrop,
        PreviousDropB,
        Quit,
        Redo,
        RemoveSelected,
        Search,
        ShowGrid,
        ShowLeadIn,
        ShowParts,
        StartSet,
        StartSetB,
        ToRest,
        ToRestB,
        ToggleLoop,
        ToggleMetronome,
        TogglePlay,
        TogglePlayB,
        ToggleTwo,
        Undo,
        ZoomIn,
        ZoomOut
    ]
);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Grid,
    Parts,
    LeadIn,
}

/// Seconds of music across the detailed waveform.
const SPANS: [f64; 8] = [2., 4., 8., 16., 32., 64., 128., 256.];
const DECKS: [&str; 2] = ["A", "B"];

/// A set that has been started, until its drop.
#[derive(Clone, Copy)]
struct Lead {
    /// Where the build-up is entered, and where the drop is, in seconds.
    enter: f64,
    drop: f64,
    plan: Plan,
    press: f64,
    /// The build-up has been joined.
    joined: bool,
}

#[derive(Default)]
struct Deck {
    track: Option<u32>,
    /// Which drop is being worked on.
    drop: usize,
    levels: Option<Arc<Levels>>,
    overview: Option<Arc<RenderImage>>,
    ready: bool,
    play_when_ready: bool,
    lead: Option<Lead>,
    /// On its way to a rest loop, at the next bar.
    leaving: bool,
    view: View,
    /// Where the overview and the detailed waveform are on screen.
    bounds: [Bounds<Pixels>; 2],
    _task: Option<Task<()>>,
}

/// What a change can be undone to.
#[derive(Clone, PartialEq)]
struct Before {
    id: u32,
    grid: Grid,
    drops: Vec<Drop>,
    checked: bool,
    parts: Parts,
    ends: Option<Ends>,
    genre: Genre,
}

impl Before {
    fn of(t: &Track) -> Self {
        Self {
            id: t.id,
            grid: t.grid.clone(),
            drops: t.drops.clone(),
            checked: t.grid_checked,
            parts: t.parts,
            ends: t.ends,
            genre: t.genre,
        }
    }
}

enum Drag {
    /// Moves the music under the playhead.
    Scrub {
        deck: usize,
        x: f32,
        pos: f64,
    },
    Overview {
        deck: usize,
    },
    Cross,
    /// Moves a part, from a bar in it that the pointer holds on to.
    Move {
        deck: usize,
        part: Part,
        grip: i32,
        before: Before,
    },
    /// Changes how long a loop is.
    End {
        deck: usize,
        part: Part,
        before: Before,
    },
    Change {
        deck: usize,
        index: usize,
        before: Before,
    },
}

pub struct Prep {
    store: Store,
    saved: Collection,
    engine: Engine,
    decks: [Deck; 2],
    active: usize,
    /// The logo, for the title bar.
    mark: Arc<Image>,
    two: bool,
    mode: Mode,
    part: Part,
    zoom: [usize; 3],
    looping: bool,
    metronome: bool,
    next_id: u32,
    drag: Option<Drag>,
    /// Where the pointer is, across the window.
    pointer: Option<Pixels>,
    /// How far the wheel has turned since the last step of zoom.
    scrolled: f32,
    /// Goes up when a cover is replaced, so that the new picture is shown.
    covers: usize,
    /// The bar under the pointer while dragging a part.
    hint: Option<(usize, i32)>,
    undo: Vec<Before>,
    redo: Vec<Before>,
    /// When the last small change was made, so that a row of them is undone together.
    last_edit: Option<(&'static str, Instant)>,
    importing: Option<Importing>,
    exporting: Option<(Arc<std::sync::atomic::AtomicUsize>, usize)>,
    filter: Filter,
    previews: HashMap<u32, Arc<RenderImage>>,
    table: Entity<TableState<Rows>>,
    search: Entity<InputState>,
    bpm: Entity<InputState>,
    /// The playlist being named, and the box for it.
    naming: Option<u32>,
    name: Entity<InputState>,
    press: Entity<SliderState>,
    /// The crossfader, from 0 for only player A to 1 for only player B.
    cross: f32,
    /// Where it is on screen.
    fader: Bounds<Pixels>,
    /// The player that goes at the other one's tempo and with its beats.
    synced: Option<usize>,
    focus: FocusHandle,
    saving: Option<Task<()>>,
    /// The window's width when the list was last fitted to it.
    fitted: Pixels,
    _subs: Vec<Subscription>,
}

fn plural(n: usize, what: &str) -> String {
    if n == 1 { format!("1 {what}") } else { format!("{n} {what}s") }
}

impl Prep {
    pub fn new(
        store: Store,
        mut saved: Collection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let app = cx.weak_entity();
        let table = cx.new(|cx| {
            TableState::new(Rows::new(app), window, cx).col_selectable(false).col_movable(false)
        });
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search title or artist"));
        let bpm = cx.new(|cx| InputState::new(window, cx).min(40.).max(250.).step(0.1));
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Untitled playlist"));
        let press = cx.new(|_| SliderState::new().min(0.).max(1.).step(0.001).default_value(0.4));
        let subs = vec![
            cx.subscribe_in(&table, window, |this, _, event: &TableEvent, window, cx| {
                if let TableEvent::DoubleClickedRow(row) = event {
                    this.load_row(*row, this.next_deck(), window, cx);
                }
            }),
            cx.subscribe(&search, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.sync_rows(cx);
                }
            }),
            cx.subscribe_in(
                &bpm,
                window,
                |this, input, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => {
                        if let Ok(bpm) = input.read(cx).value().replace(',', ".").parse::<f64>() {
                            this.set_bpm(bpm, cx);
                        }
                    }
                    InputEvent::PressEnter { .. } => window.focus(&this.focus, cx),
                    _ => {}
                },
            ),
            cx.subscribe_in(&name, window, |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => {
                    this.named(cx);
                    window.focus(&this.focus, cx);
                }
                InputEvent::Blur => this.named(cx),
                _ => {}
            }),
            cx.subscribe(&press, |_, _, _: &SliderEvent, cx| cx.notify()),
            cx.on_app_quit(|this, cx| {
                this.named(cx);
                // Its drops are only put in order at the end.
                this.drop_drag(cx);
                let _ = this.store.save(&this.saved);
                async {}
            }),
        ];
        // The red button has to end the app like cmd-Q, which saves. Without a window, there is
        // nothing left to do in it.
        window.on_window_should_close(cx, |_, cx| {
            cx.quit();
            false
        });
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let moved = saved.find_moved();
        // Tracks from before this was kept are taken to be right.
        for track in saved.tracks.iter_mut().filter(|t| t.seen.is_none()) {
            track.seen = Seen::at(&track.path);
        }
        let next_id = saved.tracks.iter().map(|t| t.id + 1).max().unwrap_or(0);
        let mut this = Self {
            store,
            saved,
            next_id,
            engine: Engine::new(),
            decks: Default::default(),
            active: 0,
            mark: Arc::new(Image::from_bytes(
                ImageFormat::Png,
                include_bytes!("../../assets/mark.png").to_vec(),
            )),
            two: false,
            mode: Mode::Parts,
            part: Part::Rest,
            zoom: [2, 6, 6],
            looping: true,
            metronome: false,
            drag: None,
            pointer: None,
            scrolled: 0.,
            covers: 0,
            hint: None,
            undo: Vec::new(),
            redo: Vec::new(),
            last_edit: None,
            importing: None,
            exporting: None,
            filter: Filter::All,
            previews: HashMap::new(),
            table,
            search,
            bpm,
            naming: None,
            name,
            press,
            cross: 0.5,
            fader: Bounds::default(),
            synced: None,
            focus,
            saving: None,
            fitted: px(0.),
            _subs: subs,
        };
        for id in this.saved.tracks.iter().map(|t| t.id).collect::<Vec<_>>() {
            this.make_preview(id);
        }
        this.sync_rows(cx);
        if let Some(id) = this.saved.tracks.first().map(|t| t.id) {
            this.load(0, id, window, cx);
        }
        if moved > 0 {
            this.save_soon(cx);
            let text = format!("Found {} in another folder", plural(moved, "moved track"));
            this.tell(Notification::info(text), cx);
        }
        this.suggest_missing(window, cx);
        this.check_files(false, window, cx);
        this
    }

    /// Listens to the files that were replaced since the app last did, and then exports if asked to.
    fn check_files(&mut self, export: bool, window: &mut Window, cx: &mut Context<Self>) {
        let replaced: Vec<Track> =
            self.saved.tracks.iter().filter(|t| t.is_replaced()).cloned().collect();
        if replaced.is_empty() {
            if export {
                self.export_now(&[], window, cx);
            }
            return;
        }
        if export {
            // Says that it is busy, so that it isn't asked for twice.
            self.exporting = Some((Arc::default(), replaced.len()));
        }
        let store = self.store.clone();
        cx.spawn_in(window, async move |this, cx| {
            let (mut other, mut unread, mut names) = (Vec::new(), Vec::new(), Vec::new());
            for old in replaced {
                let (store, id, seen) = (store.clone(), old.id, Seen::at(&old.path));
                let work = cx.background_spawn(async move { store.listen_again(&old) });
                let heard = work.await;
                let _ = this.update_in(cx, |this, window, cx| {
                    let Some(track) = this.track_mut(id) else { return };
                    let heard = match heard {
                        Ok(heard) => heard,
                        // It may still be on its way, such as a copy, so it is tried again later.
                        Err(_) => {
                            unread.push(id);
                            names.push(track.title.clone());
                            return;
                        }
                    };
                    track.seen = seen;
                    let Some((duration, wave)) = heard else {
                        this.save_soon(cx);
                        return;
                    };
                    track.replaced(duration);
                    other.push(track.title.clone());
                    if let Err(error) = this.store.save_wave(id, &wave) {
                        window.push_notification(Notification::error(format!("{error:#}")), cx);
                    }
                    // Undoing further back would say that it had been checked.
                    this.undo.retain(|b| b.id != id);
                    this.redo.retain(|b| b.id != id);
                    this.make_preview(id);
                    this.changed(id, cx);
                    let active = this.active;
                    for deck in 0..2 {
                        if this.decks[deck].track == Some(id) {
                            this.load(deck, id, window, cx);
                        }
                    }
                    this.active = active;
                });
            }
            let _ = this.update_in(cx, |this, window, cx| {
                if !other.is_empty() {
                    let text = format!(
                        "{} is not the same recording as before. Check the beatgrid and the parts before you export.",
                        other.join(", ")
                    );
                    let note = Notification::warning(text).title("Replaced file").autohide(false);
                    window.push_notification(note, cx);
                }
                if !names.is_empty() {
                    let text = format!("{} could not be read, and can't be exported now.", names.join(", "));
                    window.push_notification(Notification::warning(text).autohide(false), cx);
                }
                if export {
                    this.export_now(&unread, window, cx);
                }
            });
        })
        .detach();
    }

    // Finding things

    fn track(&self, id: u32) -> Option<&Track> {
        self.saved.tracks.iter().find(|t| t.id == id)
    }

    fn track_mut(&mut self, id: u32) -> Option<&mut Track> {
        self.saved.tracks.iter_mut().find(|t| t.id == id)
    }

    fn on(&self, deck: usize) -> Option<&Track> {
        self.track(self.decks[deck].track?)
    }

    fn drop_on(&self, deck: usize) -> Option<Drop> {
        self.on(deck)?.drops.get(self.decks[deck].drop).copied()
    }

    /// Where a part of the drop being worked on is, or of the whole track.
    fn range_on(&self, deck: usize, part: Part) -> Option<Bars> {
        self.on(deck)?.range(self.decks[deck].drop, part)
    }

    fn pos(&self, deck: usize) -> f64 {
        self.decks[deck].view.pos
    }

    fn mode_index(&self) -> usize {
        // Two players only listen, so they share the closest view of the beats.
        if self.two {
            2
        } else {
            [Mode::Grid, Mode::Parts, Mode::LeadIn]
                .iter()
                .position(|m| *m == self.mode)
                .unwrap_or(0)
        }
    }

    fn span(&self) -> f64 {
        SPANS[if self.two { self.zoom[0] } else { self.zoom[self.mode_index()] }]
    }

    /// The same, in a player's own music. When it goes faster, more of it takes as long, so the beats
    /// of two players that are in time are also as far apart on screen.
    fn span_of(&self, deck: usize) -> f64 {
        self.span() * if self.two { self.decks[deck].view.speed } else { 1. }
    }

    fn make_preview(&mut self, id: u32) {
        if let Some(wave) = self.store.wave(id) {
            self.previews.insert(id, picture(&wave.overview, 40));
        }
    }

    // Keeping everything in step

    /// Rebuilds the list of tracks, after a change to them or to what is being looked for.
    fn sync_rows(&mut self, cx: &mut Context<Self>) {
        let query = self.search.read(cx).value();
        let decks = if self.two { 2 } else { 1 };
        let loaded: Vec<Option<u32>> = self.decks.iter().take(decks).map(|d| d.track).collect();
        let playlist = match self.filter {
            Filter::Playlist(id) => self.saved.playlist(id),
            _ => None,
        };
        let shown: Vec<&Track> = match playlist {
            Some(list) => list.tracks.iter().filter_map(|id| self.track(*id)).collect(),
            None => self.saved.tracks.iter().filter(|t| self.filter.takes(t)).collect(),
        };
        let empty = playlist.is_some() && shown.is_empty();
        let rows = search(shown, |t| format!("{} {}", t.title, t.artist), &query)
            .into_iter()
            .map(|t| {
                Row::new(t, self.previews.get(&t.id).cloned(), self.store.thumb(t.id), &loaded)
            })
            .collect();
        let listed = playlist.is_some();
        let two = self.two;
        self.table.update(cx, |table, cx| {
            let selected =
                table.selected_row().and_then(|r| table.delegate().rows.get(r)).map(|r| r.id);
            table.delegate_mut().set(rows, two, listed, empty);
            let row = table.delegate().rows.iter().position(|r| Some(r.id) == selected);
            match row {
                Some(row) if table.selected_row() != Some(row) => table.set_selected_row(row, cx),
                None if table.selected_row().is_some() => table.clear_selection(cx),
                _ => {}
            }
            cx.notify();
        });
        cx.notify();
    }

    /// Tells the sound engine about the beatgrid and the loops of a deck.
    fn sync_deck(&self, deck: usize) {
        let Some(track) = self.on(deck) else { return };
        self.engine.set_grid(deck, track.grid.clone());
        let drop = self.drop_on(deck);
        let span = |part: Part| {
            let (from, to) = drop?.range(part)?;
            Some((track.grid.bar(from), track.grid.bar(to)))
        };
        let on = self.looping || self.decks[deck].lead.is_some() || self.two;
        let loops = if on { [span(Part::Rest), span(Part::Section)] } else { [None, None] };
        self.engine.set_loops(deck, loops);
    }

    fn save_soon(&mut self, cx: &mut Context<Self>) {
        self.saving = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(400)).await;
            let _ = this.update(cx, |this, cx| {
                if let Err(error) = this.store.save(&this.saved) {
                    this.tell(
                        Notification::error(format!("Could not save your work: {error:#}")),
                        cx,
                    );
                }
            });
        }));
    }

    fn tell(&self, note: Notification, cx: &mut Context<Self>) {
        let note = std::cell::RefCell::new(Some(note));
        cx.defer(move |cx| {
            if let Some(window) = cx.windows().first() {
                let _ = window.update(cx, |_, window, cx| {
                    if let Some(note) = note.take() {
                        window.push_notification(note, cx);
                    }
                });
            }
        });
    }

    // Loading and playing

    fn load(&mut self, deck: usize, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(track) = self.track(id) else { return };
        let (path, grid) = (track.path.clone(), track.grid.clone());
        let start = track.drops.first().and_then(|d| d.rest).map_or(0., |r| track.grid.bar(r.0));
        let wave = self.store.wave(id);
        let bounds = self.decks[deck].bounds;
        self.engine.load(deck, None, grid, start);
        self.decks[deck] = Deck {
            track: Some(id),
            overview: wave.as_ref().map(|w| picture(&w.overview, 88)),
            levels: wave.map(|w| Arc::new(Levels::new(w.detail))),
            bounds,
            _task: Some(cx.spawn_in(window, async move |this, cx| {
                let audio = cx.background_spawn(async move { decode(&path) }).await;
                let _ =
                    this.update_in(cx, |this, window, cx| this.loaded(deck, id, audio, window, cx));
            })),
            ..Deck::default()
        };
        self.active = deck;
        self.part = Part::Rest;
        self.sync_deck(deck);
        self.show_bpm(true, window, cx);
        self.sync_rows(cx);
        self.table.update(cx, |table, cx| {
            let row = table.delegate().rows.iter().position(|r| r.id == id);
            if let Some(row) = row {
                table.set_selected_row(row, cx);
            }
        });
    }

    fn loaded(
        &mut self,
        deck: usize,
        id: u32,
        audio: anyhow::Result<Audio>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.decks[deck].track != Some(id) {
            return;
        }
        match audio {
            Ok(audio) => {
                let Some(grid) = self.track(id).map(|t| t.grid.clone()) else { return };
                let pos = self.engine.view(deck).pos;
                self.engine.load(deck, Some(Arc::new(audio)), grid, pos);
                self.decks[deck].ready = true;
                self.sync_deck(deck);
                if std::mem::take(&mut self.decks[deck].play_when_ready) {
                    self.play(deck, window, cx);
                }
            }
            Err(error) => self.missing_file(id, &error, window, cx),
        }
        cx.notify();
    }

    /// Where a track goes when no player was named: an empty one first.
    fn next_deck(&self) -> usize {
        let other = 1 - self.active;
        if self.two && self.decks[self.active].track.is_some() && self.decks[other].track.is_none()
        {
            other
        } else {
            self.active
        }
    }

    fn load_row(&mut self, row: usize, deck: usize, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.table.read(cx).delegate().rows.get(row).map(|r| r.id);
        if let Some(id) = id {
            self.load(deck, id, window, cx);
            window.focus(&self.focus, cx);
        }
    }

    fn selected(&self, cx: &App) -> Option<u32> {
        let table = self.table.read(cx);
        table.delegate().rows.get(table.selected_row()?).map(|r| r.id)
    }

    fn play(&mut self, deck: usize, window: &mut Window, cx: &mut Context<Self>) {
        if !self.decks[deck].ready {
            self.decks[deck].play_when_ready = self.decks[deck].track.is_some();
            return;
        }
        if let Err(error) = self.engine.play(deck) {
            window.push_notification(Notification::error(format!("No sound: {error:#}")), cx);
        }
        cx.notify();
    }

    fn toggle_play(&mut self, deck: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.active = deck;
        if self.engine.view(deck).playing {
            self.engine.pause(deck);
        } else {
            self.play(deck, window, cx);
        }
        cx.notify();
    }

    fn seek(&mut self, deck: usize, pos: f64, cx: &mut Context<Self>) {
        let end = self.on(deck).map_or(0., |t| t.duration - 0.05);
        self.engine.seek(deck, pos.clamp(0., end.max(0.)));
        self.decks[deck].view = self.engine.view(deck);
        self.end_lead(deck);
        cx.notify();
    }

    fn end_lead(&mut self, deck: usize) {
        self.decks[deck].lead = None;
        self.decks[deck].leaving = false;
        self.sync_deck(deck);
    }

    /// Goes some bars back or on, landing on a bar line.
    fn step(&mut self, deck: usize, bars: i32, cx: &mut Context<Self>) {
        self.active = deck;
        let Some(track) = self.on(deck) else { return };
        let bar = track.grid.bar_of(self.pos(deck));
        let line = if bars < 0 { (bar - 0.1).ceil() } else { (bar + 0.1).floor() };
        let to = track.grid.at((line + f64::from(bars)).max(0.));
        self.seek(deck, to, cx);
    }

    fn go_to_rest(&mut self, deck: usize, cx: &mut Context<Self>) {
        let start = self
            .on(deck)
            .zip(self.drop_on(deck).and_then(|d| d.rest))
            .map(|(t, r)| t.grid.bar(r.0));
        self.active = deck;
        self.seek(deck, start.unwrap_or(0.), cx);
    }

    fn choose_drop(&mut self, deck: usize, drop: usize, cx: &mut Context<Self>) {
        self.decks[deck].drop = drop;
        self.end_lead(deck);
        self.engine.cancel_jump(deck);
        self.go_to_rest(deck, cx);
    }

    // The lead-in

    fn plan(&self, deck: usize, from: f64) -> Option<Lead> {
        let track = self.on(deck)?;
        let drop = self.drop_on(deck)?;
        let (rest, build) = (drop.range(Part::Rest)?, drop.range(Part::Build)?);
        let plan = plan_lead_in(&track.grid, rest, build, from, self.saved.least, true);
        let enter = track.grid.bar(build.0 + plan.skip);
        Some(Lead { enter, drop: track.grid.bar(build.1), plan, press: from, joined: false })
    }

    /// Starts a set as the Player would. Presses the button at `at` if given, and otherwise wherever
    /// the music is, which has to be in the rest loop.
    fn start_set(
        &mut self,
        deck: usize,
        at: Option<f64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(track) = self.on(deck) else { return };
        let Some(rest) = self.drop_on(deck).and_then(|d| d.range(Part::Rest)) else { return };
        // On the way to the first rest loop, a set can start from the verse as well.
        let verse = track.entry().filter(|_| self.decks[deck].drop == 0).map(|(at, _)| at);
        let from = track.grid.bar(rest.0);
        let heard = verse.unwrap_or(from).min(from)..track.grid.bar(rest.1);
        let now = self.engine.view(deck).pos;
        if let Some(at) = at.or((!heard.contains(&now)).then_some(from)) {
            self.seek(deck, at, cx);
        }
        let mut lead = None;
        self.engine.jump(deck, |pos| {
            lead = self.plan(deck, pos);
            lead.map_or((0., pos), |l| (l.plan.join, l.enter))
        });
        if lead.is_none() {
            self.engine.cancel_jump(deck);
            return;
        }
        self.decks[deck].lead = lead;
        self.active = deck;
        self.sync_deck(deck);
        self.play(deck, window, cx);
    }

    /// Skips ahead in a lead-in, to a little before the build-up or the drop.
    fn skip_to(&mut self, deck: usize, part: Part, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut lead) = self.plan(deck, self.press_at(deck, cx)) else { return };
        match part {
            Part::Section => {
                self.seek(deck, (lead.drop - 4.).max(lead.enter), cx);
                lead.joined = true;
            }
            _ => {
                let left = lead.plan.join.min(3.);
                let from = lead.press + lead.plan.join - left;
                let Some((track, rest)) =
                    self.on(deck).zip(self.drop_on(deck).and_then(|d| d.rest))
                else {
                    return;
                };
                let (start, end) = (track.grid.bar(rest.0), track.grid.bar(rest.1));
                let around = if from >= end { (from - end) % (end - start) } else { from - start };
                self.seek(deck, start + around, cx);
                self.engine.jump(deck, |_| (left, lead.enter));
            }
        }
        self.decks[deck].lead = Some(lead);
        self.sync_deck(deck);
        self.play(deck, window, cx);
    }

    /// Where the slider says the button is pressed, in seconds.
    fn press_at(&self, deck: usize, cx: &App) -> f64 {
        let share = f64::from(self.press.read(cx).value().start()).min(0.999);
        let rest = self.on(deck).zip(self.drop_on(deck).and_then(|d| d.rest));
        rest.map_or(0., |(t, r)| t.grid.bar(r.0) + share * t.grid.lasts(r))
    }

    fn cancel_set(&mut self, deck: usize, cx: &mut Context<Self>) {
        self.leave_for(deck, self.decks[deck].drop, cx);
    }

    /// Ends a set and goes to the next drop's rest loop.
    fn start_rest(&mut self, deck: usize, cx: &mut Context<Self>) {
        let count = self.on(deck).map_or(0, |t| t.drops.len());
        if count > 0 {
            self.leave_for(deck, (self.decks[deck].drop + 1) % count, cx);
        }
    }

    fn leave_for(&mut self, deck: usize, drop: usize, cx: &mut Context<Self>) {
        let Some(track) = self.on(deck) else { return };
        let Some(rest) = track.drops.get(drop).and_then(|d| d.rest) else { return };
        let grid = track.grid.clone();
        self.engine.jump(deck, |pos| (grid.next_bar(pos) - pos, grid.bar(rest.0)));
        let d = &mut self.decks[deck];
        (d.lead, d.leaving, d.drop) = (None, true, drop);
        cx.notify();
    }

    fn move_cross(&mut self, to: f32, cx: &mut Context<Self>) {
        // The middle is hard to hit, and the place where both are heard.
        self.cross = if (to - 0.5).abs() < 0.05 { 0.5 } else { to.clamp(0., 1.) };
        self.engine.set_cross(self.cross);
        cx.notify();
    }

    fn drag_cross(&mut self, y: Pixels, cx: &mut Context<Self>) {
        let share = (y - self.fader.origin.y) / self.fader.size.height.max(px(1.));
        self.move_cross(share, cx);
    }

    /// Makes a player follow the other one, or go back to its own tempo if it already does.
    fn toggle_sync(&mut self, deck: usize, cx: &mut Context<Self>) {
        self.synced = if self.synced == Some(deck) { None } else { Some(deck) };
        self.engine.sync(self.synced);
        cx.notify();
    }

    /// The player to switch to: the one that is heard the least.
    fn other_deck(&self) -> usize {
        let heard = |d: usize| {
            let view = self.decks[d].view;
            if view.playing { view.level } else { 0. }
        };
        if heard(1) > heard(0) { 0 } else { 1 }
    }

    /// Fades from one player's music to the other's, as when picking another track.
    fn switch_to(&mut self, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        // Picking a track always aims for its first drop.
        self.decks[to].drop = 0;
        let entry = self.on(to).and_then(Track::entry);
        let (at, seconds) = entry.unwrap_or((0., CROSSFADE));
        let seconds = seconds as f32;
        // Both volumes are the fade's to change, so the crossfader steps out of the way.
        self.engine.center_cross();
        self.move_cross(0.5, cx);
        self.engine.cancel_jump(to);
        self.active = to;
        self.seek(to, at, cx);
        self.play(to, window, cx);
        self.engine.fade(to, Some(0.), 1., seconds, false);
        self.engine.fade(1 - to, None, 0., seconds, true);
    }

    /// Seconds until the drop of a set that has been started.
    fn drop_in(&self, deck: usize) -> Option<f64> {
        let d = &self.decks[deck];
        let lead = d.lead?;
        let left = match d.view.jump_in {
            Some(left) => left + lead.drop - lead.enter,
            None => (lead.drop - d.view.pos.max(lead.enter)).max(0.),
        };
        Some(left / d.view.speed)
    }

    /// Reads what the players are doing, once for every frame.
    fn tick(&mut self) {
        self.engine.keep_awake();
        for deck in 0..2 {
            let view = self.engine.view(deck);
            self.decks[deck].view = view;
            if view.jump_in.is_none() && std::mem::take(&mut self.decks[deck].leaving) {
                self.sync_deck(deck);
            }
            // The count stays at the drop for a while before the set is over.
            if self.decks[deck].lead.is_some_and(|lead| view.pos >= lead.drop + 30.) {
                self.end_lead(deck);
            }
        }
    }

    // Changing a track

    /// Makes a change that can be undone. Small changes of one `kind` in a row count as one.
    fn edit(
        &mut self,
        kind: &'static str,
        id: u32,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Track),
    ) {
        let Some(track) = self.track_mut(id) else { return };
        let before = Before::of(track);
        change(track);
        // With the suggested parts gone, what the user marks next is their own.
        if track.drops.is_empty() && track.parts == Parts::Suggested {
            track.parts = Parts::Checked;
        }
        if Before::of(track) == before {
            return;
        }
        // Repeated small steps are undone together. Everything else is undone one by one.
        let again = matches!(kind, "nudge" | "length" | "bpm")
            && self.last_edit.is_some_and(|(k, at)| k == kind && at.elapsed().as_secs_f32() < 1.2);
        self.last_edit = Some((kind, Instant::now()));
        if !(again && self.undo.last().is_some_and(|b| b.id == id)) {
            self.undo.push(before);
            self.redo.clear();
        }
        self.changed(id, cx);
    }

    fn changed(&mut self, id: u32, cx: &mut Context<Self>) {
        for deck in 0..2 {
            if self.decks[deck].track == Some(id) {
                let count = self.track(id).map_or(0, |t| t.drops.len());
                let drop = self.decks[deck].drop.min(count.saturating_sub(1));
                self.decks[deck].drop = drop;
                self.sync_deck(deck);
            }
        }
        self.save_soon(cx);
        self.sync_rows(cx);
    }

    fn undo(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let from = if back { &mut self.undo } else { &mut self.redo };
        let Some(to) = from.pop() else { return };
        let Some(track) = self.track_mut(to.id) else { return };
        let now = Before::of(track);
        (track.grid, track.drops, track.grid_checked) = (to.grid, to.drops, to.checked);
        (track.parts, track.ends, track.genre) = (to.parts, to.ends, to.genre);
        if back { &mut self.redo } else { &mut self.undo }.push(now);
        self.last_edit = None;
        self.changed(to.id, cx);
        // Shows what was undone if it is on neither player.
        if self.decks.iter().all(|d| d.track != Some(to.id)) {
            self.load(self.active, to.id, window, cx);
        }
        self.show_bpm(true, window, cx);
    }

    /// Changes a drop of the track on the active player, and keeps showing it if the order changes.
    fn edit_drop(
        &mut self,
        kind: &'static str,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Track, usize),
    ) {
        let deck = self.active;
        let Some(id) = self.decks[deck].track else { return };
        let mut drop = self.decks[deck].drop;
        self.edit(kind, id, cx, |track| {
            if track.drops.is_empty() {
                track.drops.push(Drop::default());
            }
            drop = drop.min(track.drops.len() - 1);
            change(track, drop);
            drop = track.sort_drops(drop);
        });
        self.decks[deck].drop = drop;
        self.sync_deck(deck);
    }

    /// Changes a part of the drop being worked on, or of the whole track.
    fn edit_part(
        &mut self,
        kind: &'static str,
        part: Part,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Track, usize),
    ) {
        if !part.is_end() {
            self.edit_drop(kind, cx, change);
        } else if let Some(id) = self.decks[self.active].track {
            self.edit(kind, id, cx, |t| change(t, 0));
        }
    }

    /// Puts the start of a part at the playhead, or the end of the intro.
    fn mark(&mut self, part: Part, cx: &mut Context<Self>) {
        let deck = self.active;
        let Some(track) = self.on(deck) else { return };
        let bar = track.grid.nearest_bar(self.pos(deck));
        let length = self.range_on(deck, part).map_or(16, |(a, z)| z - a);
        let range = if part == Part::Intro { (0, bar) } else { (bar, bar + length) };
        self.part = part;
        self.edit_part("mark", part, cx, |t, drop| t.set_part(drop, part, range));
    }

    fn change_length(&mut self, phrases: i32, cx: &mut Context<Self>) {
        let part = self.part;
        self.edit_part("length", part, cx, |t, drop| {
            let Some((from, to)) = t.range(drop, part) else { return };
            let by = phrases * BARS_PER_PHRASE;
            if !part.moves().1 {
                // It is held at its end, so it grows at the start.
                let from = if to - from <= -by { from } else { from - by };
                t.set_part(drop, part, (from, to));
            } else if to + by > from && to + by <= t.last_bar() {
                t.set_part(drop, part, (from, to + by));
            }
        });
    }

    fn add_drop(&mut self, cx: &mut Context<Self>) {
        let deck = self.active;
        let Some(id) = self.decks[deck].track else { return };
        let mut new = 0;
        self.edit("add drop", id, cx, |t| new = t.add_drop());
        self.decks[deck].drop = new;
        self.part = Part::Section;
        self.sync_deck(deck);
        cx.notify();
    }

    fn remove_drop(&mut self, cx: &mut Context<Self>) {
        let deck = self.active;
        let Some(id) = self.decks[deck].track else { return };
        let drop = self.decks[deck].drop;
        self.edit("remove drop", id, cx, |t| t.remove_drop(drop));
    }

    // The beatgrid

    fn tempo_index(&self) -> usize {
        self.on(self.active).map_or(0, |t| t.grid.index_at(self.pos(self.active)))
    }

    fn edit_grid(
        &mut self,
        kind: &'static str,
        cx: &mut Context<Self>,
        change: impl FnOnce(&Grid) -> Grid,
    ) {
        let Some(id) = self.decks[self.active].track else { return };
        self.edit(kind, id, cx, |t| {
            let grid = change(&t.grid);
            t.set_grid(grid);
        });
    }

    fn set_bpm(&mut self, bpm: f64, cx: &mut Context<Self>) {
        let (index, pos) = (self.tempo_index(), self.pos(self.active));
        let now = self.on(self.active).map(|t| t.grid.tempos()[index].bpm);
        // The box shows two decimals, so an equal text is not a change.
        if (40. ..=250.).contains(&bpm) && now.is_some_and(|n| bpm_text(n) != bpm_text(bpm)) {
            self.edit_grid("bpm", cx, |g| g.with_bpm(index, bpm, pos));
        }
    }

    fn scale_bpm(&mut self, by: f64, window: &mut Window, cx: &mut Context<Self>) {
        let index = self.tempo_index();
        if let Some(bpm) = self.on(self.active).map(|t| t.grid.tempos()[index].bpm * by) {
            self.set_bpm(bpm, cx);
            self.show_bpm(true, window, cx);
        }
    }

    fn nudge(&mut self, seconds: f64, cx: &mut Context<Self>) {
        let index = self.tempo_index();
        self.edit_grid("nudge", cx, |g| {
            if g.tempos().len() == 1 { g.shifted(seconds) } else { g.shifted_from(index, seconds) }
        });
    }

    fn nudge_beats(&mut self, beats: f64, cx: &mut Context<Self>) {
        let pos = self.pos(self.active);
        if let Some(beat) = self.on(self.active).map(|t| t.grid.tempo_at(pos).bar_sec() / 4.) {
            self.nudge(beat * beats, cx);
        }
    }

    /// Makes the playhead the first beat of a bar.
    fn first_beat_here(&mut self, cx: &mut Context<Self>) {
        let pos = self.pos(self.active);
        if let Some(track) = self.on(self.active) {
            let line = track.grid.at(track.grid.bar_of(pos).round());
            self.nudge(pos - line, cx);
        }
    }

    fn change_tempo_here(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pos = self.pos(self.active);
        self.edit_grid("tempo change", cx, |g| g.with_change(pos, g.tempo_at(pos).bpm));
        self.show_bpm(true, window, cx);
        self.bpm.update(cx, |bpm, cx| bpm.focus(window, cx));
    }

    fn remove_tempo(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.edit_grid("remove tempo", cx, |g| g.without(index));
        self.show_bpm(true, window, cx);
    }

    fn grid_is_right(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.decks[self.active].track else { return };
        self.edit("checked", id, cx, |t| t.grid_checked = true);
    }

    fn parts_are_right(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.decks[self.active].track else { return };
        self.edit("parts checked", id, cx, |t| t.parts = Parts::Checked);
    }

    /// Keeps the BPM box on the tempo under the playhead, but never while the user types in it.
    fn show_bpm(&mut self, always: bool, window: &mut Window, cx: &mut Context<Self>) {
        let index = self.tempo_index();
        let Some(bpm) = self.on(self.active).map(|t| bpm_text(t.grid.tempos()[index].bpm)) else {
            return;
        };
        let typing = self.bpm.read(cx).focus_handle(cx).is_focused(window);
        if self.bpm.read(cx).value() != bpm.as_str() && (always || !typing) {
            self.bpm.update(cx, |input, cx| input.set_value(bpm, window, cx));
        }
    }

    // Adding tracks

    pub fn import(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let mut files = Vec::new();
        for path in paths {
            find_audio(&path.canonicalize().unwrap_or(path), &mut files);
        }
        let libraries: Vec<PathBuf> =
            files.extract_if(.., |f| f.extension().is_some_and(|e| e == "json")).collect();
        let known: HashSet<&Path> = self.saved.tracks.iter().map(|t| t.path.as_path()).collect();
        let found = files.len();
        let list = match self.filter {
            Filter::Playlist(id) => Some(id),
            _ => None,
        };
        let here = self.saved.tracks.iter().filter(|t| files.contains(&t.path)).map(|t| t.id);
        let here: Vec<u32> = here.collect();
        files.retain(|f| !known.contains(f.as_path()));
        if let Some(list) = list.and_then(|id| self.saved.playlist_mut(id)) {
            // Songs from the collection only have to join the playlist.
            let added = here.into_iter().filter(|id| list.add(*id)).count();
            if added > 0 {
                let text = format!("Added {} to {}", plural(added, "track"), list.name);
                window.push_notification(Notification::success(text), cx);
                self.save_soon(cx);
                self.sync_rows(cx);
                if files.is_empty() && libraries.is_empty() {
                    return;
                }
            }
        }
        if found > 0 && files.is_empty() && libraries.is_empty() {
            let text = if found == 1 {
                "That track is already here"
            } else {
                "Those tracks are already here"
            };
            window.push_notification(Notification::info(text), cx);
            return;
        }
        if found == 0 && libraries.is_empty() {
            window.push_notification(
                Notification::warning("There are no songs in what you chose"),
                cx,
            );
            return;
        }
        for library in libraries {
            self.adopt(library, window, cx);
        }
        let state = self.importing.get_or_insert_default();
        state.add(files, list);
        // Analysing uses a whole core for each, so leave some for the rest of the Mac.
        for _ in state.reading()..3 {
            self.import_next(window, cx);
        }
        self.imported(window, cx);
    }

    /// Files dropped on a player are added to the collection if they are new, and the first is loaded.
    fn drop_files(
        &mut self,
        deck: usize,
        paths: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut files = Vec::new();
        for path in paths {
            find_audio(&path.canonicalize().unwrap_or(path.clone()), &mut files);
        }
        let known = |f: &PathBuf| self.saved.tracks.iter().find(|t| t.path == *f).map(|t| t.id);
        let first = files.first().and_then(known);
        let new = files.is_empty() || files.iter().any(|f| known(f).is_none());
        if let Some(id) = first {
            self.load(deck, id, window, cx);
        }
        if new {
            self.import(paths.to_vec(), window, cx);
            if let Some(state) = self.importing.as_mut().filter(|_| first.is_none()) {
                state.drop_on(deck, files);
            }
        }
    }

    /// Files are read at the same time, so numbers are handed out before the tracks exist.
    fn take_ids(&mut self, count: u32) -> u32 {
        let id = self.next_id;
        self.next_id += count;
        id
    }

    fn import_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = &mut self.importing else { return };
        let Some(path) = state.next() else { return };
        let id = self.take_ids(1);
        let store = self.store.clone();
        cx.spawn_in(window, async move |this, cx| {
            let file = path.clone();
            let track = cx.background_spawn(async move { store.import(id, &file) }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(state) = &mut this.importing else { return };
                let lists = state.finish(&path);
                match track {
                    Ok(track) => {
                        state.added.push((path.clone(), id));
                        this.saved.tracks.push(track);
                        for list in lists {
                            if let Some(list) = this.saved.playlist_mut(list) {
                                list.add(id);
                            }
                        }
                        this.make_preview(id);
                        this.save_soon(cx);
                    }
                    Err(error) => {
                        let name = path.file_name().unwrap_or_default().to_string_lossy();
                        state.failed.push(format!("{name}: {error:#}"));
                    }
                }
                this.sync_rows(cx);
                this.import_next(window, cx);
                this.imported(window, cx);
            });
        })
        .detach();
        cx.notify();
    }

    /// Says how it went, once every file is read.
    fn imported(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.importing.take_if(|s| s.is_over()) else {
            return;
        };
        if !state.added.is_empty() {
            let text = format!(
                "Added {}. Check the beatgrid, then the suggested parts.",
                plural(state.added.len(), "track")
            );
            window.push_notification(Notification::success(text), cx);
            let dropped = state.to_load();
            for (deck, id) in &dropped {
                self.load(*deck, *id, window, cx);
            }
            if dropped.is_empty() && self.decks[self.active].track.is_none() {
                self.load(self.active, state.added[0].1, window, cx);
                self.set_mode(Mode::Grid, cx);
            }
        }
        if !state.failed.is_empty() {
            let text = state.failed.iter().take(4).cloned().collect::<Vec<_>>().join("\n");
            let title = format!("{} could not be added", plural(state.failed.len(), "file"));
            window.push_notification(Notification::error(text).title(title).autohide(false), cx);
        }
        cx.notify();
    }

    /// Takes tracks back from an exported Player, with their parts.
    fn adopt(&mut self, library: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let store = self.store.clone();
        cx.spawn_in(window, async move |this, cx| {
            let from = read_player_library(&library);
            let count = from.as_ref().map_or(0, |f| f.tracks.len());
            let Ok(first) = this.update(cx, |this, _| this.take_ids(count as u32)) else { return };
            let work = cx.background_spawn(async move {
                let from = from?;
                let tracks =
                    from.tracks.iter().zip(first..).map(|(t, id)| store.adopt(id, &library, t));
                let tracks: Vec<_> = tracks.filter_map(Result::ok).collect();
                let ids = from.tracks.iter().zip(first..).map(|(t, id)| (t.id, id));
                let ids: HashMap<u32, u32> =
                    ids.filter(|(_, id)| tracks.iter().any(|t| t.id == *id)).collect();
                anyhow::Ok((tracks, count, from.playlists, ids))
            });
            let tracks = work.await;
            let _ = this.update_in(cx, |this, window, cx| match tracks {
                Ok((tracks, count, playlists, ids)) => {
                    let lost = count - tracks.len();
                    let new: Vec<u32> = tracks.iter().map(|t| t.id).collect();
                    let added = this.saved.take_back(&this.store, tracks, &playlists, ids);
                    let text = format!("Added {} from the Player", plural(added, "track"));
                    let note = if lost == 0 {
                        Notification::success(text)
                    } else {
                        let lost = plural(lost, "track");
                        Notification::warning(format!("{text}. {lost} could not be read."))
                    };
                    window.push_notification(note, cx);
                    for id in new {
                        if this.track(id).is_some() {
                            this.make_preview(id);
                        }
                    }
                    this.save_soon(cx);
                    this.sync_rows(cx);
                }
                Err(error) => {
                    window.push_notification(Notification::error(format!("{error:#}")), cx)
                }
            });
        })
        .detach();
    }

    /// Suggests a new beatgrid from the audio.
    fn detect_again(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Some((path, genre)) = self.track(id).map(|t| (t.path.clone(), t.genre)) else {
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            let work = cx.background_spawn(async move {
                let audio = decode(&path)?;
                let grid = crate::analyse::detect(&crate::analyse::mono(&audio), genre);
                anyhow::Ok(grid.map(|grid| (parts::suggest(genre, &audio, &grid), grid)))
            });
            let grid = work.await;
            let _ = this.update_in(cx, |this, window, cx| match grid {
                Ok(Some((found, grid))) => {
                    let text = format!("Found {} BPM", grid.text());
                    this.edit("detect", id, cx, |t| {
                        t.set_grid(grid);
                        t.grid_checked = false;
                        // Suggested parts follow the new beatgrid. The user's own are kept.
                        let own = t.parts == Parts::Checked
                            || (!t.drops.is_empty() && t.parts != Parts::Suggested);
                        if !own && t.genre == genre {
                            t.suggest(found);
                        }
                    });
                    this.show_bpm(true, window, cx);
                    window.push_notification(Notification::success(text), cx);
                }
                Ok(None) => {
                    window.push_notification(Notification::warning("No clear beat was found"), cx)
                }
                Err(error) => {
                    window.push_notification(Notification::error(format!("{error:#}")), cx)
                }
            });
        })
        .detach();
    }

    /// Replaces a track's parts with suggested ones. Can be undone.
    fn suggest_again(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        let track = self.track(id).map(|t| (t.path.clone(), t.grid.clone(), t.genre));
        let Some((path, grid, genre)) = track else { return };
        cx.spawn_in(window, async move |this, cx| {
            let work = cx.background_spawn(async move {
                decode(&path).map(|a| parts::suggest(genre, &a, &grid))
            });
            let found = work.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let note = match found {
                    Ok(found) if found.drops.is_empty() => {
                        Notification::warning("No clear drop was found")
                    }
                    Ok(found) => {
                        let text = format!("Suggested {}", plural(found.drops.len(), "drop"));
                        this.edit("suggest", id, cx, |t| t.suggest(found));
                        Notification::success(text)
                    }
                    Err(error) => Notification::error(format!("{error:#}")),
                };
                window.push_notification(note, cx);
            });
        })
        .detach();
    }

    /// Suggests parts for tracks added before the app could do that. Tracks that have their drops
    /// only get an intro and outro.
    fn suggest_missing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let new = |t: &Track| t.drops.is_empty() && t.parts == Parts::New;
        let again = |t: &Track| {
            t.parts == Parts::Suggested && t.genre == Genre::Edm && t.looked < parts::VERSION
        };
        let missing = move |t: &Track| new(t) || t.ends.is_none() || again(t);
        let waiting: Vec<_> =
            self.saved.tracks.iter().filter(|t| missing(t)).map(|t| (t.clone(), new(t))).collect();
        if waiting.is_empty() {
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let (mut count, mut more) = (0, 0);
            for (old, new) in waiting {
                let again = again(&old);
                let (id, genre, path) = (old.id, old.genre, old.path.clone());
                let (from, placed) = (old.grid.clone(), old.drops.clone());
                // Nothing depends on this beatgrid yet, and the genre may be new.
                let regrid = new && !old.grid_checked;
                let work = cx.background_spawn(async move {
                    decode(&path).map(|audio| {
                        let mono = regrid.then(|| crate::analyse::mono(&audio));
                        let grid = mono.and_then(|m| crate::analyse::detect(&m, genre));
                        let grid = grid.unwrap_or(from);
                        let found = if new || again {
                            parts::suggest(genre, &audio, &grid)
                        } else {
                            let ends = parts::ends(&audio, &grid, &placed);
                            Found { drops: placed, ends }
                        };
                        (grid, found)
                    })
                });
                // A missing file is tried again the next time the app starts.
                let Ok((grid, found)) = work.await else { continue };
                let done = this.update(cx, |this, cx| {
                    // The user may have marked it or changed the beatgrid in the meantime.
                    let same = |t: &&mut Track| {
                        missing(t)
                            && t.genre == genre
                            && t.grid == old.grid
                            && t.grid_checked == old.grid_checked
                            && t.drops == old.drops
                    };
                    let Some(track) = this.track_mut(id).filter(same) else { return };
                    if new {
                        count += usize::from(!found.drops.is_empty());
                        track.grid = grid;
                        track.suggest(found);
                    } else if again {
                        if track.ends.is_none() {
                            track.ends = Some(found.ends);
                        }
                        more += usize::from(track.suggest_more(found));
                    } else {
                        track.ends = Some(found.ends);
                    }
                    this.changed(id, cx);
                });
                if done.is_err() {
                    return;
                }
            }
            let _ = this.update_in(cx, |_, window, cx| {
                if more > 0 {
                    let text = format!("Found more drops in {}.", plural(more, "track"));
                    window.push_notification(Notification::success(text), cx);
                }
                if count > 0 {
                    let text = format!(
                        "Suggested parts for {}. Listen to them before you export.",
                        plural(count, "track")
                    );
                    window.push_notification(Notification::success(text), cx);
                }
            });
        })
        .detach();
    }

    fn remove(&mut self, id: u32, window: &mut Window, cx: &mut Context<Self>) {
        for deck in 0..2 {
            if self.decks[deck].track == Some(id) {
                self.engine.load(deck, None, Grid::steady(128., 0.), 0.);
                self.decks[deck] = Deck::default();
            }
        }
        self.saved.remove(id);
        self.undo.retain(|b| b.id != id);
        self.redo.retain(|b| b.id != id);
        self.previews.remove(&id);
        self.store.forget(id);
        self.save_soon(cx);
        self.sync_rows(cx);
        window.focus(&self.focus, cx);
    }

    // Dragging in the waveforms

    /// The time under the pointer in the detailed waveform.
    fn time_at(&self, deck: usize, x: Pixels) -> f64 {
        let b = self.decks[deck].bounds[1];
        let share = f64::from((x - b.origin.x) / b.size.width.max(px(1.)));
        self.pos(deck) + (share - 0.5) * self.span_of(deck)
    }

    fn drag_to(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.drag.is_none() {
            return;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            self.drop_drag(cx);
            return;
        }
        let x = event.position.x;
        match &self.drag {
            Some(Drag::Scrub { deck, x: start, pos }) => {
                let (deck, pos) = (*deck, *pos);
                let width = f64::from(f32::from(self.decks[deck].bounds[1].size.width)).max(1.);
                let moved = f64::from(f32::from(x) - start);
                self.seek(deck, pos - moved / width * self.span_of(deck), cx);
            }
            Some(Drag::Cross) => self.drag_cross(event.position.y, cx),
            Some(Drag::Overview { deck }) => {
                let deck = *deck;
                self.seek_overview(deck, x, cx);
            }
            Some(Drag::Move { deck, part, grip, before }) => {
                let (deck, part, grip, before) = (*deck, *part, *grip, before.clone());
                let bar = before.grid.nearest_bar(self.time_at(deck, x)) - grip;
                self.redo_part(deck, part, &before, |(from, to)| (bar, bar + to - from), cx);
            }
            Some(Drag::End { deck, part, before }) => {
                let (deck, part, before) = (*deck, *part, before.clone());
                let bar = before.grid.nearest_bar(self.time_at(deck, x));
                self.redo_part(deck, part, &before, |(from, _)| (from, bar.max(from + 1)), cx);
            }
            Some(Drag::Change { deck, index, before }) => {
                let (deck, index, before) = (*deck, *index, before.clone());
                let by = self.time_at(deck, x) - before.grid.tempos()[index].at;
                if let Some(track) = self.track_mut(before.id) {
                    (track.grid, track.drops) = (before.grid.clone(), before.drops);
                    track.ends = before.ends;
                    track.set_grid(before.grid.shifted_from(index, by));
                    self.changed(before.id, cx);
                }
            }
            None => {}
        }
        self.show_bpm(false, window, cx);
    }

    /// Puts a part somewhere from how it was when the drag began, so that nothing it passes is lost.
    fn redo_part(
        &mut self,
        deck: usize,
        part: Part,
        before: &Before,
        range: impl FnOnce(Bars) -> Bars,
        cx: &mut Context<Self>,
    ) {
        let drop = self.decks[deck].drop;
        let Some(track) = self.track_mut(before.id) else { return };
        track.drops.clone_from(&before.drops);
        track.ends = before.ends;
        let Some(old) = track.range(drop, part) else { return };
        track.set_part(drop, part, range(old));
        let now = track.range(drop, part);
        let end = matches!(self.drag, Some(Drag::End { .. }));
        self.hint = now.map(|(from, to)| (deck, if end { to } else { from }));
        self.changed(before.id, cx);
    }

    fn drop_drag(&mut self, cx: &mut Context<Self>) {
        self.hint = None;
        let before = match self.drag.take() {
            Some(
                Drag::Move { before, .. } | Drag::End { before, .. } | Drag::Change { before, .. },
            ) => before,
            _ => return,
        };
        let deck = self.active;
        let drop = self.decks[deck].drop;
        let Some(track) = self.track_mut(before.id) else { return };
        let drop = track.sort_drops(drop);
        if Before::of(track) != before {
            self.undo.push(before);
            self.redo.clear();
            self.last_edit = None;
        }
        self.decks[deck].drop = drop;
        self.sync_deck(deck);
        cx.notify();
    }

    fn seek_overview(&mut self, deck: usize, x: Pixels, cx: &mut Context<Self>) {
        let b = self.decks[deck].bounds[0];
        let share = f64::from((x - b.origin.x) / b.size.width.max(px(1.)));
        if let Some(duration) = self.on(deck).map(|t| t.duration) {
            self.engine.cancel_jump(deck);
            self.seek(deck, share.clamp(0., 1.) * duration, cx);
        }
    }

    fn zoom_by(&mut self, by: isize, cx: &mut Context<Self>) {
        let i = if self.two { 0 } else { self.mode_index() };
        self.zoom[i] = self.zoom[i].saturating_add_signed(by).min(SPANS.len() - 1);
        cx.notify();
    }

    fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        if self.two {
            self.set_two(false, cx);
        }
        self.mode = mode;
        cx.notify();
    }

    fn set_two(&mut self, two: bool, cx: &mut Context<Self>) {
        self.two = two;
        // One player alone is always heard, wherever the crossfader was left.
        self.engine.set_cross(if two { self.cross } else { 0.5 });
        if !two {
            // The second player is out of sight, so it must not go on playing.
            self.engine.pause(1);
            self.active = 0;
            self.synced = None;
            self.engine.sync(None);
        }
        self.sync_deck(0);
        self.sync_deck(1);
        self.sync_rows(cx);
    }
}

/// Songs in a folder and the folders in it, or a Player's own list of tracks.
pub fn find_audio(path: &Path, found: &mut Vec<PathBuf>) {
    if path.is_dir() {
        // A Player's folder holds copies, and its list knows their parts.
        if path.join("library.json").is_file() {
            found.push(path.join("library.json"));
            return;
        }
        let mut inside: Vec<PathBuf> =
            std::fs::read_dir(path).into_iter().flatten().flatten().map(|f| f.path()).collect();
        inside.sort();
        inside.iter().for_each(|p| find_audio(p, found));
        return;
    }
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase());
    let hidden = path.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'));
    let library = path.file_name().is_some_and(|n| n == "library.json");
    if !hidden
        && (library
            || matches!(ext.as_deref(), Some("mp3" | "m4a" | "wav" | "aif" | "aiff" | "flac")))
    {
        found.push(path.to_owned());
    }
}

impl Prep {
    /// Letters typed into a text box are not shortcuts.
    fn typing(&self, window: &Window, cx: &App) -> bool {
        [&self.search, &self.bpm, &self.name]
            .iter()
            .any(|i| i.read(cx).focus_handle(cx).is_focused(window))
    }

    /// The player that a key without Shift works on. With two players, that is always the first.
    fn key_deck(&self) -> usize {
        if self.two { 0 } else { self.active }
    }

    fn next_drop(&mut self, deck: usize, by: isize, cx: &mut Context<Self>) {
        self.active = deck;
        let count = self.on(deck).map_or(0, |t| t.drops.len());
        let to = self.decks[deck].drop.saturating_add_signed(by);
        if to < count {
            self.choose_drop(deck, to, cx);
        }
    }

    fn shortcuts(&self, root: Div, cx: &mut Context<Self>) -> Div {
        macro_rules! on {
            ($root:expr, $($action:ident => |$s:ident, $w:ident, $cx:ident| $body:expr),* $(,)?) => {
                $root$(.on_action(cx.listener(|$s: &mut Self, _: &$action, $w: &mut Window, $cx: &mut Context<Self>| {
                    if $s.typing($w, $cx) {
                        $cx.propagate();
                        return;
                    }
                    $body;
                })))*
            };
        }
        let root = on!(root,
            TogglePlay => |s, w, cx| s.toggle_play(s.key_deck(), w, cx),
            BarBack => |s, _w, cx| s.step(s.key_deck(), -1, cx),
            BarForward => |s, _w, cx| s.step(s.key_deck(), 1, cx),
            // Shift means the second player when there are two.
            PhraseBack => |s, _w, cx| if s.two { s.step(1, -1, cx) } else { s.step(0, -4, cx) },
            PhraseForward => |s, _w, cx| if s.two { s.step(1, 1, cx) } else { s.step(0, 4, cx) },
            ToRest => |s, _w, cx| s.go_to_rest(s.key_deck(), cx),
            TogglePlayB => |s, w, cx| if s.two { s.toggle_play(1, w, cx) },
            ToRestB => |s, _w, cx| if s.two { s.go_to_rest(1, cx) },
            StartSetB => |s, w, cx| if s.two { s.start_set(1, None, w, cx) },
            PreviousDropB => |s, _w, cx| if s.two { s.next_drop(1, -1, cx) },
            NextDropB => |s, _w, cx| if s.two { s.next_drop(1, 1, cx) },
            LoadSelectedB => |s, w, cx| if let Some(id) = s.selected(cx).filter(|_| s.two) { s.load(1, id, w, cx) },
            Mark1 => |s, _w, cx| s.mark(Part::Rest, cx),
            Mark2 => |s, _w, cx| s.mark(Part::Build, cx),
            Mark3 => |s, _w, cx| s.mark(Part::Section, cx),
            Mark4 => |s, _w, cx| s.mark(Part::Intro, cx),
            Mark5 => |s, _w, cx| s.mark(Part::Outro, cx),
            NudgeEarlier => |s, _w, cx| s.nudge(-0.005, cx),
            NudgeLater => |s, _w, cx| s.nudge(0.005, cx),
            PreviousDrop => |s, _w, cx| s.next_drop(s.key_deck(), -1, cx),
            NextDrop => |s, _w, cx| s.next_drop(s.key_deck(), 1, cx),
            ToggleLoop => |s, _w, cx| s.toggle_loop(cx),
            ToggleMetronome => |s, _w, cx| s.toggle_metronome(cx),
            StartSet => |s, w, cx| if s.two { s.start_set(0, None, w, cx) } else { s.set_mode(Mode::LeadIn, cx); s.preview_set(w, cx) },
            LoadSelected => |s, w, cx| if let Some(id) = s.selected(cx) { s.load(s.key_deck(), id, w, cx) },
            RemoveSelected => |s, w, cx| if let Some(id) = s.selected(cx) {
                if matches!(s.filter, Filter::Playlist(_)) { s.take_out(id, cx) } else { s.ask_remove(id, w, cx) }
            },
        );
        root.on_action(cx.listener(|s, _: &Undo, w, cx| s.undo(true, w, cx)))
            .on_action(cx.listener(|s, _: &Redo, w, cx| s.undo(false, w, cx)))
            .on_action(cx.listener(|s, _: &Import, w, cx| s.choose_files(w, cx)))
            .on_action(cx.listener(|s, _: &Export, w, cx| s.ask_export(w, cx)))
            .on_action(cx.listener(|s, _: &NewPlaylist, w, cx| s.new_playlist(Vec::new(), w, cx)))
            .on_action(cx.listener(|s, _: &AddDrop, _, cx| s.add_drop(cx)))
            .on_action(cx.listener(|s, _: &ZoomIn, _, cx| s.zoom_by(-1, cx)))
            .on_action(cx.listener(|s, _: &ZoomOut, _, cx| s.zoom_by(1, cx)))
            .on_action(cx.listener(|s, _: &ShowGrid, _, cx| s.set_mode(Mode::Grid, cx)))
            .on_action(cx.listener(|s, _: &ShowParts, _, cx| s.set_mode(Mode::Parts, cx)))
            .on_action(cx.listener(|s, _: &ShowLeadIn, _, cx| s.set_mode(Mode::LeadIn, cx)))
            .on_action(cx.listener(|s, _: &ToggleTwo, _, cx| s.set_two(!s.two, cx)))
            .on_action(
                cx.listener(|s, _: &Search, w, cx| s.search.update(cx, |i, cx| i.focus(w, cx))),
            )
    }

    fn status(&self, cx: &App) -> String {
        if let Some(i) = &self.importing {
            let (done, total) = i.progress();
            return format!("Reading {} of {}", (done + 1).min(total), plural(total, "file"));
        }
        if let Some((done, total)) = &self.exporting {
            return format!(
                "Exporting {} of {total}",
                (done.load(std::sync::atomic::Ordering::Relaxed) + 1).min(*total)
            );
        }
        let shown = self.table.read(cx).delegate().rows.len();
        let all = self.saved.tracks.len();
        if shown == all {
            plural(all, "track")
        } else {
            format!("{shown} of {}", plural(all, "track"))
        }
    }
}

impl Render for Prep {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use gpui_kit::component::{
            ActiveTheme as _, Sizable as _, TitleBar,
            button::{Button, ButtonVariants as _},
            h_flex,
            tab::{Tab, TabBar},
            v_flex,
        };
        let width = window.viewport_size().width;
        if self.fitted != width {
            self.fitted = width;
            // The filters take 200 at the side, and the scroll bar a little.
            self.table.update(cx, |table, cx| {
                table.delegate_mut().fit(width - px(216.));
                table.refresh(cx);
            });
        }
        self.tick();
        self.show_bpm(false, window, cx);
        if self.decks.iter().any(|d| d.view.playing || d.play_when_ready)
            || self.exporting.is_some()
        {
            window.request_animation_frame();
        }
        let line = cx.theme().border;
        let top = if self.two {
            let deck = |deck: usize, cx: &mut Context<Self>| {
                let parts = [
                    self.head(deck, cx).into_any_element(),
                    self.overview(deck, cx).into_any_element(),
                    self.deck_tools(deck, cx).into_any_element(),
                    self.detail(deck, cx).into_any_element(),
                ];
                let column = v_flex().flex_1().min_h_0();
                // The second player is upside down, so that the waveforms meet in the middle.
                let column = if deck == 0 {
                    column.children(parts)
                } else {
                    column.border_t_1().border_color(line).children(parts.into_iter().rev())
                };
                self.takes_tracks(deck, column, cx)
            };
            h_flex()
                .h(px(530.))
                .flex_none()
                .items_stretch()
                .child(
                    v_flex()
                        .bg(cx.theme().sidebar)
                        .border_r_1()
                        .border_color(line)
                        .child(self.transport(0, true, cx))
                        .child(self.crossfader(cx))
                        .child(self.transport(1, true, cx)),
                )
                .child(v_flex().flex_1().min_w_0().child(deck(0, cx)).child(deck(1, cx)))
                .child(self.two_panel(cx))
        } else {
            h_flex()
                .h(px(430.))
                .flex_none()
                .items_stretch()
                .child(
                    div()
                        .bg(cx.theme().sidebar)
                        .border_r_1()
                        .border_color(line)
                        .child(self.transport(0, false, cx)),
                )
                .child({
                    let player = v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(self.head(0, cx))
                        .child(self.overview(0, cx))
                        .child(self.tools(cx))
                        .child(if self.mode == Mode::LeadIn {
                            self.lead_strip(cx).into_any_element()
                        } else {
                            self.detail(0, cx).into_any_element()
                        });
                    self.takes_tracks(0, player, cx)
                })
                .child(self.panel(cx))
        };
        let ready = self.saved.tracks.iter().filter(|t| t.status().is_ready()).count();
        let open = self.saved.tracks.len() - ready;
        let bar = TitleBar::new().child(
            h_flex()
                .w_full()
                .pr_2()
                .gap_2()
                .child(
                    TabBar::new("view")
                        .segmented()
                        .small()
                        .selected_index(usize::from(self.two))
                        .children(["Prepare", "Two players"].map(|l| Tab::new().label(l)))
                        .on_click(cx.listener(|s, i: &usize, _, cx| s.set_two(*i == 1, cx))),
                )
                .child(
                    h_flex()
                        .flex_1()
                        .justify_center()
                        .gap_2()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(img(self.mark.clone()).h(px(16.)).w(px(22.)).flex_none())
                        .child("Strength DJ"),
                )
                .child(
                    Button::new("import")
                        .icon(decks::icon("plus"))
                        .label("Import")
                        .ghost()
                        .small()
                        .tooltip_with_action("Add songs", &Import, None)
                        .on_click(cx.listener(|s, _, w, cx| s.choose_files(w, cx))),
                )
                .child(
                    Button::new("export")
                        .icon(decks::icon("hard-drive-download"))
                        .label("Export")
                        .primary()
                        .small()
                        .tooltip_with_action("Make the folder for the phone", &Export, None)
                        .on_click(cx.listener(|s, _, w, cx| s.ask_export(w, cx))),
                ),
        );
        let foot = h_flex()
            .h(px(28.))
            .flex_none()
            .px_3()
            .justify_between()
            .border_t_1()
            .border_color(line)
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(self.status(cx))
            .child(if open == 0 {
                format!("{ready} ready to export")
            } else {
                format!("{ready} ready to export, {open} unfinished")
            });
        let root = v_flex()
            .key_context("Prep")
            .track_focus(&self.focus)
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, w, cx| {
                s.pointer = Some(e.position.x);
                s.drag_to(e, w, cx);
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|s, _, _, cx| s.drop_drag(cx)));
        self.shortcuts(root, cx).child(bar).child(top).child(self.collection(cx)).child(foot)
    }
}

/// Shortcuts and the menu bar.
pub fn init(cx: &mut App) {
    let here = Some("Prep");
    cx.bind_keys([
        KeyBinding::new("space", TogglePlay, here),
        KeyBinding::new("left", BarBack, here),
        KeyBinding::new("right", BarForward, here),
        KeyBinding::new("shift-left", PhraseBack, here),
        KeyBinding::new("shift-right", PhraseForward, here),
        KeyBinding::new("home", ToRest, here),
        KeyBinding::new("1", Mark1, here),
        KeyBinding::new("2", Mark2, here),
        KeyBinding::new("3", Mark3, here),
        KeyBinding::new("4", Mark4, here),
        KeyBinding::new("5", Mark5, here),
        KeyBinding::new(",", NudgeEarlier, here),
        KeyBinding::new(".", NudgeLater, here),
        KeyBinding::new("[", PreviousDrop, here),
        KeyBinding::new("]", NextDrop, here),
        KeyBinding::new("l", ToggleLoop, here),
        KeyBinding::new("m", ToggleMetronome, here),
        KeyBinding::new("s", StartSet, here),
        KeyBinding::new("enter", LoadSelected, here),
        KeyBinding::new("shift-space", TogglePlayB, here),
        KeyBinding::new("shift-home", ToRestB, here),
        KeyBinding::new("shift-s", StartSetB, here),
        KeyBinding::new("shift-[", PreviousDropB, here),
        KeyBinding::new("shift-]", NextDropB, here),
        KeyBinding::new("shift-enter", LoadSelectedB, here),
        KeyBinding::new("cmd-backspace", RemoveSelected, here),
        KeyBinding::new("backspace", RemoveSelected, here),
        KeyBinding::new("delete", RemoveSelected, here),
        KeyBinding::new("cmd-n", NewPlaylist, None),
        KeyBinding::new("cmd-z", Undo, here),
        KeyBinding::new("cmd-shift-z", Redo, here),
        KeyBinding::new("cmd-o", Import, None),
        KeyBinding::new("cmd-e", Export, None),
        KeyBinding::new("cmd-d", AddDrop, None),
        KeyBinding::new("cmd-f", Search, None),
        KeyBinding::new("cmd-1", ShowGrid, None),
        KeyBinding::new("cmd-2", ShowParts, None),
        KeyBinding::new("cmd-3", ShowLeadIn, None),
        KeyBinding::new("cmd-4", ToggleTwo, None),
        KeyBinding::new("cmd-=", ZoomIn, None),
        KeyBinding::new("cmd--", ZoomOut, None),
        KeyBinding::new("cmd-w", CloseWindow, None),
        KeyBinding::new("cmd-q", Quit, None),
    ]);
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &CloseWindow, cx| cx.quit());
    let menu = |name: &'static str, items: Vec<MenuItem>| Menu {
        name: name.into(),
        items,
        disabled: false,
    };
    cx.set_menus([
        menu("Strength DJ", vec![MenuItem::action("Quit Strength DJ", Quit)]),
        menu(
            "File",
            vec![
                MenuItem::action("New Playlist", NewPlaylist),
                MenuItem::separator(),
                MenuItem::action("Import…", Import),
                MenuItem::action("Export…", Export),
                MenuItem::separator(),
                MenuItem::action("Close Window", CloseWindow),
            ],
        ),
        menu(
            "Edit",
            vec![
                MenuItem::action("Undo", Undo),
                MenuItem::action("Redo", Redo),
                MenuItem::separator(),
                MenuItem::action("Find", Search),
                MenuItem::action("Remove Track", RemoveSelected),
            ],
        ),
        menu(
            "Track",
            vec![
                MenuItem::action("Play or Pause", TogglePlay),
                MenuItem::action("Play or Pause Player B", TogglePlayB),
                MenuItem::action("Back to the Rest Loop", ToRest),
                MenuItem::action("Play from Start Set", StartSet),
                MenuItem::separator(),
                MenuItem::action("Rest Loop from Here", Mark1),
                MenuItem::action("Build-up from Here", Mark2),
                MenuItem::action("Drop Here", Mark3),
                MenuItem::action("Add a Drop", AddDrop),
                MenuItem::separator(),
                MenuItem::action("Loops", ToggleLoop),
                MenuItem::action("Metronome", ToggleMetronome),
            ],
        ),
        menu(
            "View",
            vec![
                MenuItem::action("Grid", ShowGrid),
                MenuItem::action("Parts", ShowParts),
                MenuItem::action("Lead-in", ShowLeadIn),
                MenuItem::action("Two Players", ToggleTwo),
                MenuItem::separator(),
                MenuItem::action("Zoom In", ZoomIn),
                MenuItem::action("Zoom Out", ZoomOut),
            ],
        ),
    ]);
}
