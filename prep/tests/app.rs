//! The real app, from importing songs to exporting them, with songs that are made up here. It opens a
//! window without taking over the screen, plays without sound, and keeps to a folder of its own.
//!
//! Run it with: cargo test --features driver --test app
//! Set PICTURES to a folder to get a picture of the window at every step.
mod common;

use common::*;
use serde_json::Value;
use std::{
    fs,
    process::Command,
    time::{Duration, Instant},
};

fn sections(track: &Value) -> Vec<i64> {
    let drops = track["drops"].as_array().unwrap();
    drops.iter().map(|d| d["section"][0].as_i64().unwrap()).collect()
}

#[test]
fn from_songs_to_the_phone() {
    let folder = tempfile::tempdir().unwrap();
    let (home, export) = (folder.path().join("home"), folder.path().join("export"));
    let songs = folder.path().join("songs/EDM");
    fs::create_dir_all(&songs).unwrap();
    let made = [("Iron Hours", 128.), ("Low Ceiling", 122.)];
    std::thread::scope(|s| {
        for (name, bpm) in made {
            let path = songs.join(format!("{name}.wav"));
            s.spawn(move || write_song(&path, bpm));
        }
    });

    // Importing finds the tempo and both drops.
    let add = Command::new(APP).arg("--add").arg(&songs).env("STRENGTH_DJ_HOME", &home).output();
    let add = add.unwrap();
    assert!(add.status.success(), "{}", String::from_utf8_lossy(&add.stderr));
    let file = home.join("collection.json");
    let mut saved = read(&file);
    for (track, (name, bpm)) in saved["tracks"].as_array().unwrap().iter().zip(made) {
        assert_eq!((&track["title"], &track["genre"]), (&name.into(), &"edm".into()));
        let found = track["grid"][0]["bpm"].as_f64().unwrap();
        assert!((found - bpm).abs() < 0.05, "{name}: {found} BPM");
        assert_eq!(sections(track), [40, 80], "{name}");
        assert_eq!(track["parts"], "suggested");
    }
    // The folder is chosen in a system window, which a test cannot use.
    saved["export_to"] = export.to_str().unwrap().into();
    fs::write(&file, saved.to_string()).unwrap();

    let mut app = App::open(&home);
    app.wait_for("role:row", |rows| (rows.len() == 2).then_some(()));

    // Searching forgives a typo, and clearing it brings everything back.
    app.click("role:textinput label:\"Search title or artist\"");
    app.tell("type iorn hous");
    app.tell("wait 200");
    let rows = app.rows();
    assert!(rows.len() == 1 && rows[0].starts_with("Iron Hours"), "{rows:?}");
    app.picture("search");
    app.tell("key cmd-a");
    app.tell("key backspace");
    app.wait_for("role:row", |rows| (rows.len() == 2).then_some(()));

    // Loading, playing and going back to the rest loop.
    app.tell("click label:\"Iron Hours\" count=2");
    assert_eq!(app.label("id:tempo-0"), "128.00 BPM");
    app.tell("key cmd-2");
    let start = app.label("id:time-0");
    app.click("label:Play");
    app.wait_for("label:Pause", |found| (!found.is_empty()).then_some(()));
    let at = app.label("id:time-0");
    app.tell("wait 700");
    assert_ne!(app.label("id:time-0"), at);
    app.picture("parts");
    app.tell("key space");
    assert_ne!(app.label("id:time-0"), start);
    app.click("label:\"Cue: back to the rest loop\"");
    app.wait_for("id:time-0", |t| (t.first()?["label"] == start.as_str()).then_some(()));

    // Starting on a second playlist keeps the name that was typed for the first.
    for name in ["Legs", "Arms"] {
        app.tell("key cmd-n");
        app.tell("wait 200");
        app.tell(&format!("type {name}"));
    }
    app.tell("key enter");
    app.wait_for("role:button label:Legs", |found| (!found.is_empty()).then_some(()));
    app.wait_for("role:button label:Arms", |found| (!found.is_empty()).then_some(()));

    // Two players, with one following the other.
    app.tell("key cmd-4");
    app.tell("click label:\"Low Ceiling\"");
    app.click("id:load-b");
    assert_eq!(app.label("id:tempo-1"), "122.00 BPM");
    app.tell("wait 1500");
    app.tell("key space");
    app.tell("key shift-space");
    app.click("id:sync-1");
    app.wait_for("id:tempo-1", |t| (t.first()?["label"] == "128.00 BPM").then_some(()));
    assert_eq!(app.label("id:tempo-0"), "128.00 BPM");
    app.tell("wait 1500");
    app.picture("two-players");
    app.click("id:sync-1");
    app.wait_for("id:tempo-1", |t| (t.first()?["label"] == "122.00 BPM").then_some(()));
    app.tell("key space");
    app.tell("key shift-space");

    // Only what the user has checked is exported.
    app.tell("click label:\"Iron Hours\" count=2");
    app.tell("key cmd-3");
    app.tell("wait 500");
    app.picture("lead-in");
    app.tell("key cmd-2");
    app.tell("scroll 1330 300 0 -600");
    app.tell("wait 200");
    app.click("label:\"They're right\"");
    app.click("id:export");
    app.tell("wait 400");
    app.picture("export");
    app.click("id:yes");
    let library = export.join("library.json");
    let start = Instant::now();
    while !library.exists() {
        assert!(start.elapsed() < Duration::from_secs(30), "nothing was exported");
        app.tell("wait 200");
    }
    app.tell("wait 600");

    // A song that is replaced by another version is not exported until it has been checked again.
    write_song(&songs.join("Iron Hours.wav"), 126.);
    app.click("id:export");
    app.tell("wait 400");
    app.click("id:yes");
    let start = Instant::now();
    while read(&file)["tracks"][0]["parts"] != "suggested" {
        assert!(start.elapsed() < Duration::from_secs(30), "nobody noticed the new version");
        app.tell("wait 200");
    }
    app.picture("replaced");
    app.quit();

    // The export from before it was replaced.
    let library = read(&library);
    let tracks = library["tracks"].as_array().unwrap();
    assert_eq!(tracks.len(), 1);
    assert_eq!((&tracks[0]["title"], sections(&tracks[0])), (&"Iron Hours".into(), vec![40, 80]));
    assert!(export.join("index.html").exists());
    let saved = read(&file);
    assert_eq!(saved["tracks"][1]["parts"], "suggested");
}
