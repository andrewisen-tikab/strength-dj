//! The Preparation App: marks the user's songs for the Strength DJ Player.
mod analyse;
mod app;
mod audio;
mod chorus;
mod decode;
mod export;
mod follow;
mod grid;
mod importing;
mod parts;
mod search;
mod store;
mod track;
mod wave;

use decode::read_tags;
use gpui_kit::{
    component::{
        TitleBar,
        theme::{Theme, ThemeMode},
    },
    *,
};
use std::path::PathBuf;
use track::Genre;

fn main() {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    match args.first().and_then(|a| a.to_str()) {
        Some("--grid") => return print_grids(&args[1..]),
        Some("--parts") => return print_parts(&args[1..]),
        Some("--add") => {
            if let Err(error) = add(&args[1..]) {
                eprintln!("{error:#}");
                std::process::exit(1);
            }
            return;
        }
        _ => {}
    }
    let opened = store::Store::open().and_then(|store| {
        store.claim()?;
        Ok((store.load()?, store))
    });
    let (saved, store) = match opened {
        Ok(opened) => opened,
        Err(error) => {
            // Starting empty would save over the collection, so stop and say why instead.
            let text = format!("Strength DJ could not open your collection.\n\n{error:#}")
                .replace(['"', '\\'], "'");
            let script = format!("display alert \"Strength DJ\" message \"{text}\" as critical");
            let _ = std::process::Command::new("/usr/bin/osascript").args(["-e", &script]).status();
            std::process::exit(1);
        }
    };
    gpui_kit::application().with_assets(gpui_kit::assets::AllAssets).run(move |cx: &mut App| {
        gpui_kit::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        // The greys and blues of rekordbox.
        Theme::update(cx, |theme| {
            let c = |hex: u32| Hsla::from(rgb(hex));
            (theme.background, theme.title_bar) = (c(0x121212), c(0x1c1c1c));
            (theme.sidebar, theme.border) = (c(0x212121), c(0x303030));
            (theme.primary, theme.primary_foreground) = (c(0x1a73e8), c(0xffffff));
            (theme.primary_hover, theme.primary_active) = (c(0x3485ee), c(0x155fc2));
            (theme.button_primary, theme.button_primary_foreground) = (c(0x1a73e8), c(0xffffff));
            (theme.button_primary_hover, theme.button_primary_active) = (c(0x3485ee), c(0x155fc2));
            (theme.table, theme.table_even) = (c(0x121212), c(0x1c1c1c));
            (theme.table_active, theme.table_active_border) = (c(0x26506f), c(0x26506f));
            (theme.table_head, theme.table_hover) = (c(0x212121), c(0x2a2a2a));
            theme.table_head_foreground = c(0xa3a3a3);
            (theme.radius, theme.radius_lg) = (px(3.), px(6.));
        });
        // Messages stay clear of the players at the top.
        Theme::global_mut(cx).notification.placement = Anchor::BottomRight;
        app::init(cx);
        let screen = cx.primary_display().map_or(size(px(1440.), px(900.)), |d| d.bounds().size);
        let room = size(screen.width.min(px(1520.)), (screen.height - px(80.)).min(px(980.)));
        let bounds = Bounds::centered(None, room, cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(1260.), px(760.))),
            ..TitleBar::window_options()
        };
        gpui_kit::open_window(options, cx, move |window, cx| {
            window.set_window_title("Strength DJ");
            cx.new(|cx| {
                let mut prep = app::Prep::new(store, saved, window, cx);
                // Songs named on the command line are added, as if they were dropped on the window.
                if !args.is_empty() {
                    prep.import(args, window, cx);
                }
                prep
            })
        })
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}

/// `strength-dj --grid song.mp3 …` prints what would be suggested, to compare changes to the detection.
fn print_grids(files: &[PathBuf]) {
    for path in files {
        let grid = match decode::decode(path) {
            Ok(audio) => {
                let genre = read_tags(path).genre;
                analyse::detect(&analyse::mono(&audio), Genre::of(path, genre.as_deref()))
            }
            Err(error) => {
                eprintln!("{}: {error:#}", path.display());
                continue;
            }
        };
        let tempos = grid.iter().flat_map(|g| g.tempos());
        let text: Vec<_> = tempos.map(|t| format!("{:.3}={}", t.at, t.bpm)).collect();
        println!("{}\t{}", path.file_name().unwrap_or_default().to_string_lossy(), text.join(" "));
    }
}

/// `strength-dj --parts [id …]` prints the parts of tracks in the collection beside what would be
/// suggested for them, to compare changes to the detection. It changes nothing.
fn print_parts(ids: &[PathBuf]) {
    let Ok(saved) = store::Store::open().and_then(|s| s.load()) else { return };
    let ids: Vec<u32> = ids.iter().filter_map(|i| i.to_str()?.parse().ok()).collect();
    let wanted = |id: u32| ids.is_empty() || ids.contains(&id);
    for track in saved.tracks.iter().filter(|t| wanted(t.id)) {
        let Ok(audio) = decode::decode(&track.path) else { continue };
        let text = |drops: &[track::Drop]| {
            let all: Vec<_> = drops
                .iter()
                .map(|d| format!("{:?} {:?} {:?}", d.rest, d.build, d.section).replace("Some", ""))
                .collect();
            all.join(" | ")
        };
        let ends = |e: track::Ends| format!("{:?} {:?}", e.intro, e.outro).replace("Some", "");
        let found = parts::suggest(track.genre, &audio, &track.grid);
        println!(
            "{} {}\n  saved      {} ends {}\n  suggested  {} ends {}",
            track.id,
            track.title,
            text(&track.drops),
            ends(track.ends.unwrap_or_else(|| parts::ends(&audio, &track.grid, &track.drops))),
            text(&found.drops),
            ends(found.ends)
        );
        for (name, line) in ["low ", "mid ", "high"].iter().zip(parts::picture(&audio, &track.grid))
        {
            println!("  {name} {line}");
        }
    }
}

/// `strength-dj --add music …` adds songs, folders or a Player's `library.json` without the window.
/// The app has to be closed, since it would save over them, and this says so if it isn't.
fn add(paths: &[PathBuf]) -> anyhow::Result<()> {
    let store = store::Store::open()?;
    store.claim()?;
    let mut saved = store.load()?;
    let mut files = Vec::new();
    for path in paths {
        app::find_audio(&path.canonicalize()?, &mut files);
    }
    let mut id = saved.tracks.iter().map(|t| t.id + 1).max().unwrap_or(0);
    for file in files {
        let mut found = Vec::new();
        let mut playlists = Vec::new();
        let mut ids = std::collections::HashMap::new();
        if file.extension().is_some_and(|e| e == "json") {
            let library = store::read_player_library(&file)?;
            for (track, id) in library.tracks.iter().zip(id..) {
                found.push(store.adopt(id, &file, track)?);
                ids.insert(track.id, id);
            }
            playlists = library.playlists;
        } else if saved.tracks.iter().all(|t| t.path != file) {
            found.push(store.import(id, &file)?);
        }
        id += found.len() as u32;
        let known = saved.tracks.len();
        saved.take_back(&store, found, &playlists, ids);
        for track in &saved.tracks[known..] {
            println!("{}\t{} BPM\t{}", track.title, track.grid.text(), track.status().text());
        }
        store.save(&saved)?;
    }
    Ok(())
}
