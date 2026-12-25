//! Every way out of the app keeps the last edit, also one made just before.
use super::Prep;
use crate::store::Store;
use gpui_kit::{AppContext as _, TestAppContext, VisualTestContext, WindowOptions};

#[gpui_kit::test]
fn the_red_button_ends_the_app_and_keeps_the_last_edit(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().to_owned()).unwrap();
    let mut saved = store.load().unwrap();
    saved.tracks.push(crate::track::tests::track());
    store.save(&saved).unwrap();
    let home = store.clone();
    cx.update(|cx| {
        gpui_kit::init(cx);
        super::init(cx);
    });
    let hold = std::rc::Rc::new(std::cell::RefCell::new(None));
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
    app.update(cx, |app, cx| {
        app.track_mut(0).unwrap().title = "Last edit".into();
        app.save_soon(cx);
    })
    .unwrap();
    // The window stays until the app has ended, or there would be nothing left to save.
    let window = cx.windows()[0];
    assert!(!VisualTestContext::from_window(window, cx).simulate_close());
    assert!(app.upgrade().is_some());
    cx.update(|cx| cx.shutdown());
    assert_eq!(home.load().unwrap().tracks[0].title, "Last edit");
}
