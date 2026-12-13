//! Plays files or folders through Windows audio, with media keys and the Windows media overlay.
//!
//!     cargo run --release -p ongaku-engine --example ongaku-play -- <file or folder>... [--exclusive] [--device <name>] [--for <seconds>]
//!
//! Commands (type, then Enter):
//!   p pause/play   n next   b back   s <seconds> seek   + / - volume   q quit
//!   x toggle exclusive mode   d list devices   o <number> use that device (0 = follow the default)

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ongaku_engine::{Event, OutputConfig, OutputInfo, Player, State, is_audio, output_devices};
use ongaku_media::{Command, MediaControls, Playback, Track};

fn expand(path: PathBuf, out: &mut Vec<PathBuf>) {
    if path.is_dir() {
        let mut entries: Vec<_> = std::fs::read_dir(&path).into_iter().flatten().flatten().map(|e| e.path()).collect();
        entries.sort();
        for e in entries {
            expand(e, out);
        }
    } else if is_audio(&path) {
        out.push(path);
    }
}

fn clock(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

fn describe(o: &OutputInfo) -> String {
    let depth = if o.float { format!("{}-bit float", o.bits) } else { format!("{}-bit", o.bits) };
    format!("{} · {} · {} Hz {} · {} ch", o.device, if o.exclusive { "exclusive" } else { "shared" }, o.rate, depth, o.channels)
}

/// A cover image next to the file (cover.jpg, folder.jpg, front.png…), for the overlay.
fn folder_art(file: &Path) -> Option<Vec<u8>> {
    let dir = file.parent()?;
    for name in ["cover.jpg", "cover.png", "folder.jpg", "folder.png", "front.jpg", "front.png"] {
        if let Ok(b) = std::fs::read(dir.join(name)) {
            return Some(b);
        }
    }
    None
}

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let mut paths = Vec::new();
    let mut run_for: Option<f64> = None;
    let mut cfg = OutputConfig::default();
    let mut want_device: Option<String> = None;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--for" => run_for = args.next().and_then(|s| s.parse().ok()),
            "--exclusive" => cfg.exclusive = true,
            "--device" => want_device = args.next(),
            _ => expand(PathBuf::from(a), &mut paths),
        }
    }
    if paths.is_empty() {
        eprintln!("usage: ongaku-play <file or folder>... [--exclusive] [--device <name>] [--for <seconds>]");
        std::process::exit(2);
    }
    if let Some(want) = want_device {
        let found = output_devices()?.into_iter().find(|d| d.name.to_lowercase().contains(&want.to_lowercase()));
        match found {
            Some(d) => cfg.device = Some(d.id),
            None => eprintln!("no device matches \"{want}\"; using the default"),
        }
    }

    let player = Player::new()?;
    player.set_output(cfg);
    player.set_volume(1.0);
    player.set_queue(paths.clone(), 0);

    // Media keys and the overlay talk to us through this channel.
    let (media_tx, media_rx) = crossbeam_channel::unbounded::<Command>();
    let media = match MediaControls::new(move |c| {
        let _ = media_tx.send(c);
    }) {
        Ok(m) => Some(m),
        Err(e) => {
            eprintln!("media keys unavailable: {e:#}");
            None
        }
    };

    let (line_tx, line_rx) = crossbeam_channel::unbounded::<String>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if line_tx.send(line).is_err() {
                break;
            }
        }
    });

    let started = Instant::now();
    let mut last_state = None;
    let mut last_timeline = Instant::now();
    let mut cur_track: Option<usize> = None;
    loop {
        while let Ok(e) = player.events().try_recv() {
            match e {
                Event::TrackChanged(i) => {
                    let name = paths[i].file_stem().unwrap_or_default().to_string_lossy().into_owned();
                    let album = paths[i].parent().and_then(|p| p.file_name()).unwrap_or_default().to_string_lossy().into_owned();
                    println!("\n▶ {}/{}  {name}", i + 1, paths.len());
                    cur_track = Some(i);
                    if let Some(m) = &media {
                        let art = folder_art(&paths[i]);
                        let _ = m.set_track(&Track { title: &name, artist: "", album: &album, art: art.as_deref() });
                        last_timeline = Instant::now() - Duration::from_secs(60);
                    }
                }
                Event::QueueEnded { .. } => {
                    println!("\n■ end of queue");
                    if let Some(m) = &media {
                        let _ = m.set_playback(Playback::Stopped);
                    }
                    return Ok(());
                }
                Event::TrackFailed { index, error } => println!("\n✕ track {}: {error}", index + 1),
                Event::OutputError { error, .. } => println!("\n⚠ output: {error} (retrying)"),
                Event::OutputChanged(o) => {
                    println!("\n♪ {}", describe(&o));
                    if let Some(note) = &o.note {
                        println!("  {note}");
                    }
                }
            }
        }
        while let Ok(c) = media_rx.try_recv() {
            println!("\n⌨ media key: {c:?}");
            match c {
                Command::Play => player.play(),
                Command::Pause => player.pause(),
                Command::Toggle => player.toggle(),
                Command::Next => player.next(),
                Command::Previous => player.prev(),
                Command::Stop => player.pause(),
                Command::Seek(t) => player.seek(t),
            }
        }
        while let Ok(line) = line_rx.try_recv() {
            let mut parts = line.split_whitespace();
            match parts.next() {
                Some("p") => player.toggle(),
                Some("n") => player.next(),
                Some("b") => player.prev(),
                Some("s") => {
                    if let Some(t) = parts.next().and_then(|s| s.parse().ok()) {
                        player.seek(t);
                        last_timeline = Instant::now() - Duration::from_secs(60);
                    }
                }
                Some("+") => player.set_volume(player.volume() + 0.05),
                Some("-") => player.set_volume(player.volume() - 0.05),
                Some("x") => {
                    let mut c = player.output();
                    c.exclusive = !c.exclusive;
                    player.set_output(c);
                }
                Some("d") => {
                    println!();
                    for (i, d) in output_devices()?.iter().enumerate() {
                        println!("  {}  {}{}", i + 1, d.name, if d.is_default { "  (default)" } else { "" });
                    }
                }
                Some("o") => {
                    if let Some(n) = parts.next().and_then(|s| s.parse::<usize>().ok()) {
                        let mut c = player.output();
                        c.device = if n == 0 { None } else { output_devices()?.get(n - 1).map(|d| d.id.clone()) };
                        player.set_output(c);
                    }
                }
                Some("q") => return Ok(()),
                _ => {}
            }
        }
        if run_for.is_some_and(|t| started.elapsed().as_secs_f64() > t) {
            println!();
            return Ok(());
        }

        let st = player.status();
        if let Some(m) = &media {
            if last_state != Some(st.state) {
                last_state = Some(st.state);
                let _ = m.set_playback(match st.state {
                    State::Playing => Playback::Playing,
                    State::Paused => Playback::Paused,
                    State::Stopped => Playback::Stopped,
                });
            }
            if cur_track.is_some() && last_timeline.elapsed() > Duration::from_secs(5) {
                last_timeline = Instant::now();
                let _ = m.set_timeline(st.position, st.duration.unwrap_or(0.0));
            }
        }
        let state = match st.state {
            State::Playing => "playing",
            State::Paused => "paused ",
            State::Stopped => "stopped",
        };
        let out = st.output.as_ref().map(|o| format!("{} {}/{}", if o.exclusive { "excl" } else { "shared" }, o.rate, o.bits)).unwrap_or_default();
        print!(
            "\r{state}  {} / {}  vol {:>3}%  {out}    ",
            clock(st.position),
            st.duration.map(clock).unwrap_or_else(|| "--:--".into()),
            (player.volume() * 100.0).round()
        );
        let _ = std::io::stdout().flush();
        std::thread::sleep(Duration::from_millis(100));
    }
}
