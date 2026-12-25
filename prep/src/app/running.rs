//! What only shows in the running app: that every way out of it keeps the last edit, and that a song
//! that was replaced is noticed.
use super::{Before, Drag, Prep};
use crate::{
    store::Store,
    track::{Drop, Part, Status, Track, tests::track},
};
use gpui_kit::{
    AnyWindowHandle, AppContext as _, TestAppContext, VisualTestContext, WeakEntity, WindowOptions,
};
use std::{cell::RefCell, fs, path::Path, rc::Rc};

fn open(
    cx: &mut TestAppContext,
    home: &Path,
    tracks: Vec<Track>,
) -> (Store, WeakEntity<Prep>, AnyWindowHandle) {
    let store = Store::at(home.to_owned()).unwrap();
    let mut saved = store.load().unwrap();
    saved.tracks = tracks;
    store.save(&saved).unwrap();
    let kept = store.clone();
    cx.update(|cx| {
        gpui_kit::init(cx);
        super::init(cx);
    });
    let hold = Rc::new(RefCell::new(None));
    let held = hold.clone();
    let opening = cx.update(|cx| {
        gpui_kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            let app = cx.new(|cx| Prep::new(store, saved, window, cx));
            *held.borrow_mut() = Some(app.downgrade());
            app
        })
    });
    cx.run_until_parked();
    drop(opening);
    let app = hold.borrow().clone().unwrap();
    (kept, app, cx.windows()[0])
}

#[gpui_kit::test]
fn the_red_button_ends_the_app_and_keeps_the_last_edit(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (home, app, window) = open(cx, dir.path(), vec![track()]);
    app.update(cx, |app, cx| {
        app.track_mut(0).unwrap().title = "Last edit".into();
        app.save_soon(cx);
    })
    .unwrap();
    // The window stays until the app has ended, or there would be nothing left to save.
    assert!(!VisualTestContext::from_window(window, cx).simulate_close());
    assert!(app.upgrade().is_some());
    cx.update(|cx| cx.shutdown());
    assert_eq!(home.load().unwrap().tracks[0].title, "Last edit");
}

#[gpui_kit::test]
fn quitting_in_the_middle_of_a_drag_finishes_it(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut t = track();
    t.drops.push(Drop { rest: Some((8, 24)), build: Some(72), section: Some((80, 96)) });
    let (home, app, _) = open(cx, dir.path(), vec![t]);
    app.update(cx, |app, cx| {
        let before = Before::of(app.track(0).unwrap());
        let part = Part::Section;
        app.drag = Some(Drag::Move { deck: 0, part, grip: 0, before: before.clone() });
        app.redo_part(0, part, &before, |_| (100, 116), cx);
        let status = app.track(0).unwrap().status();
        assert!(!status.is_ready(), "the drops are out of order now: {status:?}");
    })
    .unwrap();
    cx.update(|cx| cx.shutdown());
    let saved = home.load().unwrap();
    let starts: Vec<_> = saved.tracks[0].drops.iter().map(|d| d.section.unwrap().0).collect();
    assert_eq!(starts, [80, 100]);
}

/// A few seconds of a tone that comes and goes, as a WAV file.
fn write_tone(path: &Path, seconds: u32, late: u32, extra: usize) {
    const RATE: u32 = 44100;
    let samples = (0..seconds * RATE).map(|i| {
        let on = i >= late && (i - late) % (RATE / 2) < RATE / 10;
        if on { ((f64::from(i) * 0.05).sin() * 20000.) as i16 } else { 0 }
    });
    let data: Vec<u8> = samples.flat_map(i16::to_le_bytes).collect();
    let mut file = b"RIFF".to_vec();
    file.extend((36 + data.len() as u32).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16u32.to_le_bytes());
    file.extend([1u16, 1].iter().flat_map(|v| v.to_le_bytes()));
    file.extend([RATE, RATE * 2].iter().flat_map(|v| v.to_le_bytes()));
    file.extend([2u16, 16].iter().flat_map(|v| v.to_le_bytes()));
    file.extend(b"data");
    file.extend((data.len() as u32).to_le_bytes());
    file.extend(data);
    // More after the sound, as tags are.
    if extra > 0 {
        file.extend(b"junk");
        file.extend((extra as u32).to_le_bytes());
        file.resize(file.len() + extra, 0);
    }
    fs::write(path, file).unwrap();
}

#[test]
fn a_replaced_song_has_to_be_checked_again() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("home")).unwrap();
    let path = dir.path().join("song.wav");
    write_tone(&path, 60, 0, 0);
    let mut t = store.import(0, &path).unwrap();
    (t.drops, t.parts) = (track().drops, crate::track::Parts::Checked);
    t.grid = crate::grid::Grid::steady(240., 0.);
    t.drops[0] = Drop { rest: Some((0, 4)), build: Some(4), section: Some((8, 12)) };
    t.ends = None;
    assert_eq!(t.status(), Status::Ready);
    assert!(!t.is_replaced());
    // Other tags are not another recording.
    write_tone(&path, 60, 0, 5000);
    assert!(t.is_replaced());
    assert!(store.listen_again(&t).unwrap().is_none());
    // The same length, but it starts later.
    write_tone(&path, 60, 9000, 3000);
    assert_eq!(store.listen_again(&t).unwrap().unwrap().0, 60.);
    // The app can stop before it has taken that in, and then it has to notice again.
    assert!(store.listen_again(&t).unwrap().is_some());
    write_tone(&path, 50, 0, 0);
    let (duration, _) = store.listen_again(&t).unwrap().unwrap();
    t.replaced(duration);
    assert_eq!((t.duration, t.status()), (50., Status::Suggested));
}
