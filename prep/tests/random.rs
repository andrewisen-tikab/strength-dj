//! Presses whatever is on the screen of the real app, and checks that nothing breaks, that undo gives
//! back what there was, and that the work can be opened again. Set SEED to repeat a run that failed.
mod common;

use common::*;
use serde_json::Value;
use std::{fs, process::Command, thread, time::Instant};

/// They open a system window, which would stay open, or show another app.
const LEAVE: [&str; 7] =
    ["import", "first-import", "locate", "choose-cover", "choose", "reveal", "window-close"];
const KEYS: [&str; 46] = [
    "backspace",
    "space",
    "left",
    "right",
    "shift-left",
    "shift-right",
    "home",
    "1",
    "2",
    "3",
    "4",
    "5",
    ",",
    ".",
    ",",
    ".",
    "[",
    "]",
    "l",
    "m",
    "s",
    "enter",
    "shift-space",
    "shift-home",
    "shift-s",
    "shift-[",
    "shift-]",
    "shift-enter",
    "cmd-n",
    "cmd-z",
    "cmd-shift-z",
    "cmd-d",
    "cmd-d",
    "cmd-f",
    "cmd-1",
    "cmd-1",
    "cmd-2",
    "cmd-2",
    "cmd-2",
    "cmd-3",
    "cmd-4",
    "cmd-=",
    "cmd--",
    "up",
    "down",
    "escape",
];

struct Random(u64);
impl Random {
    fn next(&mut self) -> f64 {
        self.0 = (self.0 * 1_664_525 + 1_013_904_223) % (1 << 32);
        self.0 as f64 / (1u64 << 32) as f64
    }
    fn below(&mut self, n: usize) -> usize {
        ((self.next() * n as f64) as usize).min(n - 1)
    }
}

/// What can be undone, of every track.
fn work(saved: &Value) -> Vec<Value> {
    let tracks = saved["tracks"].as_array().unwrap();
    let keep = ["id", "grid", "grid_checked", "drops", "parts", "ends", "genre"];
    tracks.iter().map(|t| keep.iter().map(|k| (k.to_string(), t[*k].clone())).collect()).collect()
}

/// What has to be true of everything that is saved.
fn check(saved: &Value, about: &str) {
    for t in saved["tracks"].as_array().unwrap() {
        let grid = t["grid"].as_array().unwrap();
        assert!(!grid.is_empty(), "no beatgrid: {t}\n{about}");
        for pair in grid.windows(2) {
            assert!(pair[0]["at"].as_f64() < pair[1]["at"].as_f64(), "tempos: {t}\n{about}");
        }
        let mut last = i64::MIN;
        for d in t["drops"].as_array().unwrap() {
            let bars = |part: &str| {
                let bars = d[part].as_array()?;
                Some((bars[0].as_i64().unwrap(), bars[1].as_i64().unwrap()))
            };
            // The rest loop may come from anywhere in the track.
            let (rest, section) = (bars("rest"), bars("section"));
            for (from, to) in rest.into_iter().chain(section) {
                assert!(from >= 0 && from < to && (to - from) % 4 == 0, "{d}\n{about}");
            }
            let build = d["build"].as_i64();
            if let (Some(build), Some((from, _))) = (build, section) {
                assert!(build < from, "the build-up is after its drop: {d}\n{about}");
            }
            // A new drop is last until its drop section is marked.
            let order = section.map_or(last, |s| s.0);
            assert!(order >= last, "the drops are out of order: {t}\n{about}");
            last = order;
        }
    }
    let ids: Vec<_> = saved["tracks"].as_array().unwrap().iter().map(|t| &t["id"]).collect();
    for list in saved["playlists"].as_array().unwrap() {
        let known = list["tracks"].as_array().unwrap().iter().all(|t| ids.contains(&t));
        assert!(known, "a playlist has a track that is gone: {list}\n{about}");
    }
}

/// The time moves on a player whose button says Pause, and stands still on one that says Play.
fn moves_as_it_says(app: &mut App, about: &str) {
    for deck in 0..2 {
        let look = |app: &mut App| -> Option<(Value, Value)> {
            let button = app.all(&format!("id:play-{deck}")).pop()?;
            let time = app.all(&format!("id:time-{deck}")).pop()?;
            Some((button["label"].clone(), time["label"].clone()))
        };
        let Some((says, from)) = look(app) else { continue };
        app.tell("wait 400");
        let Some((still, to)) = look(app) else { continue };
        // A track that has just come to its end changes both.
        if says == still {
            assert_eq!(
                says == "Pause",
                from != to,
                "player {deck}: {says}, {from} to {to}\n{about}"
            );
        }
    }
}

/// Presses a key a number of times, and waits until the work is saved.
fn press(app: &mut App, key: &str, times: usize) {
    for _ in 0..times {
        app.tell(&format!("key {key}"));
    }
    app.tell("wait 600");
}

/// Closes what is open and gives the keys back to the window.
fn calm(app: &mut App) {
    app.tell("key escape");
    app.tell("wait 250");
    app.tell("key escape");
    app.tell("wait 250");
    if !app.all("id:overview-0").is_empty() {
        app.tell("click id:overview-0");
    }
}

#[test]
fn whatever_is_pressed() {
    let number =
        |name: &str, or: u64| std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(or);
    let now = std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    let seed = number("SEED", now % 1_000_000);
    let mut random = Random(seed);
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().join("home");
    let songs = folder.path().join("songs/EDM");
    fs::create_dir_all(&songs).unwrap();
    thread::scope(|s| {
        for (name, bpm) in [("One", 128.), ("Two", 122.), ("Three", 140.)] {
            let path = songs.join(format!("{name}.wav"));
            s.spawn(move || write_song(&path, bpm));
        }
    });
    let add = Command::new(APP).arg("--add").arg(&songs).env("STRENGTH_DJ_HOME", &home).output();
    assert!(add.unwrap().status.success());
    let file = home.join("collection.json");
    let mut saved = read(&file);
    saved["export_to"] = folder.path().join("export").to_str().unwrap().into();
    fs::write(&file, saved.to_string()).unwrap();

    let mut app = App::open(&home);
    app.wait_for("role:row", |rows| (rows.len() == 3).then_some(()));
    app.tell("click label:\"One\" count=2");
    app.tell("wait 1500");
    let original = work(&read(&file));
    let start = Instant::now();
    let (mut rounds, mut changed) = (0, 0);
    let mut said: Vec<String> = Vec::new();
    while start.elapsed().as_secs() < number("SECONDS", 25) {
        let told = said.len();
        for _ in 0..40 {
            let chance = random.next();
            let command = if chance < 0.45 {
                format!("key {}", KEYS[random.below(KEYS.len())])
            } else if chance < 0.52 {
                if !app.all("role:textinput").iter().any(|f| f["focused"] == true) {
                    continue;
                }
                format!("type {}", ["128", "Legs", "93.5", "one", "0"][random.below(5)])
            } else if chance < 0.62 {
                let mut at = |from: f64, to: f64| from + random.next() * (to - from);
                format!(
                    "drag {:.0} {:.0} {:.0} {:.0}",
                    at(120., 1080.),
                    at(40., 420.),
                    at(120., 1080.),
                    at(40., 420.)
                )
            } else {
                let found: Vec<Value> = app
                    .all(if chance < 0.68 { "role:row" } else { "role:button" })
                    .into_iter()
                    .filter(|b| b["visible"] == true && b["disabled"] != true)
                    .filter(|b| {
                        let id =
                            b["path"].as_array().and_then(|p| p.last()?.as_str()).unwrap_or("");
                        !LEAVE.contains(&id)
                    })
                    .collect();
                if found.is_empty() {
                    continue;
                }
                let b = &found[random.below(found.len())];
                let side = |at: &str, size: &str| {
                    b["bounds"][at].as_f64().unwrap() + b["bounds"][size].as_f64().unwrap() / 2.
                };
                let twice = if chance < 0.68 && random.next() < 0.5 { " count=2" } else { "" };
                said.push(format!("({})", b["label"].as_str().unwrap_or("?")));
                format!("click {:.0} {:.0}{twice}", side("x", "width"), side("y", "height"))
            };
            said.push(command.clone());
            app.story =
                format!("SEED={seed}: {}", said[said.len().saturating_sub(60)..].join(" | "));
            app.tell(&command);
            app.tell(&format!("wait {}", random.below(120)));
        }
        // What was asked for in the background arrives, and is saved.
        app.tell("wait 1500");
        calm(&mut app);
        app.tell("wait 600");
        let about = format!("SEED={seed}: {}", said[told..].join(" | "));
        let after = read(&file);
        check(&after, &about);
        moves_as_it_says(&mut app, &about);

        // Undoing everything gives back what the app was opened with, and redoing it brings it back.
        let undone = said[told..].iter().filter(|s| *s == "key cmd-z").count();
        press(&mut app, "cmd-shift-z", undone);
        let latest = work(&read(&file));
        press(&mut app, "cmd-z", 45);
        let undone = work(&read(&file));
        let kept = |t: &&Value| undone.iter().any(|u| u["id"] == t["id"]);
        let before: Vec<Value> = original.iter().filter(kept).cloned().collect();
        assert_eq!(undone, before, "undo\n{about}");
        changed += usize::from(latest != before);
        rounds += 1;
        press(&mut app, "cmd-shift-z", 45);
        assert_eq!(work(&read(&file)), latest, "redo\n{about}");
        press(&mut app, "cmd-z", 45);
    }
    println!("SEED={seed}: {changed} of {rounds} rounds changed a track");
    let rows = read(&file)["tracks"].as_array().unwrap().len();
    app.quit();
    let mut app = App::open(&home);
    app.wait_for("role:row", |found| (found.len() == rows).then_some(()));
    app.quit();
}
