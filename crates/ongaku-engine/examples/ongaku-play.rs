//! Plays files or folders through the default output device.
//!
//!     cargo run --release -p ongaku-engine --example ongaku-play -- <file or folder>... [--for <seconds>]
//!
//! Commands (type, then Enter): p pause/play, n next, b back, s <seconds> seek, + / - volume, q quit.

use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use ongaku_engine::{Event, Player, State, is_audio};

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

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let mut paths = Vec::new();
    let mut run_for: Option<f64> = None;
    while let Some(a) = args.next() {
        if a == "--for" {
            run_for = args.next().and_then(|s| s.parse().ok());
        } else {
            expand(PathBuf::from(a), &mut paths);
        }
    }
    if paths.is_empty() {
        eprintln!("usage: ongaku-play <file or folder>... [--for <seconds>]");
        std::process::exit(2);
    }

    let player = Player::new()?;
    player.set_volume(0.8);
    player.set_queue(paths.clone(), 0);

    let (line_tx, line_rx) = crossbeam_channel::unbounded::<String>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if line_tx.send(line).is_err() {
                break;
            }
        }
    });

    let started = Instant::now();
    loop {
        while let Ok(e) = player.events().try_recv() {
            match e {
                Event::TrackChanged(i) => {
                    let name = paths[i].file_name().unwrap_or_default().to_string_lossy();
                    println!("\n▶ {}/{}  {name}", i + 1, paths.len());
                }
                Event::QueueEnded => {
                    println!("\n■ end of queue");
                    return Ok(());
                }
                Event::TrackFailed { index, error } => println!("\n✕ track {}: {error}", index + 1),
                Event::OutputError(e) => anyhow::bail!("output: {e}"),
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
                        player.seek(t)
                    }
                }
                Some("+") => player.set_volume(player.volume() + 0.05),
                Some("-") => player.set_volume(player.volume() - 0.05),
                Some("q") => return Ok(()),
                _ => {}
            }
        }
        if run_for.is_some_and(|t| started.elapsed().as_secs_f64() > t) {
            println!();
            return Ok(());
        }

        let st = player.status();
        let fmt = st.format.map(|f| format!("{} Hz {} ch", f.rate, f.channels)).unwrap_or_default();
        let state = match st.state {
            State::Playing => "playing",
            State::Paused => "paused ",
            State::Stopped => "stopped",
        };
        print!(
            "\r{state}  {} / {}  vol {:>3}%  {fmt}    ",
            clock(st.position),
            st.duration.map(clock).unwrap_or_else(|| "--:--".into()),
            (player.volume() * 100.0).round()
        );
        let _ = std::io::stdout().flush();
        std::thread::sleep(Duration::from_millis(100));
    }
}
