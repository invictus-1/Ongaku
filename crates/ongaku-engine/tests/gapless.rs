//! Engine tests that need no audio device: the capture backend hands back every sample.

use std::path::{Path, PathBuf};
use std::time::Duration;

use ongaku_engine::{Backend, Event, Player, Source};

const RATE: u32 = 44_100;

/// A stereo test signal: different tones left and right, so a channel swap or a dropped frame shows.
fn signal(frames: usize) -> Vec<f32> {
    let mut v = Vec::with_capacity(frames * 2);
    for i in 0..frames {
        let t = i as f32 / RATE as f32;
        v.push((t * 440.0 * std::f32::consts::TAU).sin() * 0.5);
        v.push((t * 660.0 * std::f32::consts::TAU).sin() * 0.25);
    }
    v
}

/// Writes 32-bit float stereo WAV.
fn write_wav(path: &Path, samples: &[f32]) {
    let data_len = (samples.len() * 4) as u32;
    let mut b = Vec::with_capacity(44 + data_len as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&3u16.to_le_bytes()); // IEEE float
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&RATE.to_le_bytes());
    b.extend_from_slice(&(RATE * 8).to_le_bytes());
    b.extend_from_slice(&8u16.to_le_bytes());
    b.extend_from_slice(&32u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        b.extend_from_slice(&s.to_le_bytes());
    }
    std::fs::write(path, b).unwrap();
}

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ongaku-test-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Splits `sig` at frame boundaries into WAV files.
fn split(dir: &Path, sig: &[f32], cuts: &[usize]) -> Vec<PathBuf> {
    let mut edges = vec![0];
    edges.extend_from_slice(cuts);
    edges.push(sig.len() / 2);
    edges
        .windows(2)
        .enumerate()
        .map(|(i, w)| {
            let p = dir.join(format!("{i}.wav"));
            write_wav(&p, &sig[w[0] * 2..w[1] * 2]);
            p
        })
        .collect()
}

/// Plays `paths` through the capture backend and returns every sample and every event.
fn play_all(paths: Vec<PathBuf>) -> (Vec<f32>, Vec<Event>) {
    let (tx, rx) = crossbeam_channel::unbounded();
    let player = Player::with_backend(Backend::Capture(tx)).unwrap();
    player.set_queue(paths, 0);
    let mut events = Vec::new();
    loop {
        let e = player.events().recv_timeout(Duration::from_secs(10)).expect("playback stalled");
        let end = e == Event::QueueEnded;
        events.push(e);
        if end {
            break;
        }
    }
    drop(player);
    (rx.try_iter().flatten().collect(), events)
}

#[test]
fn tracks_join_sample_for_sample() {
    let sig = signal(RATE as usize * 3 / 2);
    let dir = temp_dir("gapless");
    // Cuts that land mid-chunk and mid-wave on purpose.
    let paths = split(&dir, &sig, &[20_011, 47_777]);
    let (out, events) = play_all(paths);
    assert_eq!(out.len(), sig.len(), "frames lost or added at a track boundary");
    assert!(out == sig, "samples differ from the original signal");
    let changes: Vec<_> = events.iter().filter_map(|e| if let Event::TrackChanged(i) = e { Some(*i) } else { None }).collect();
    assert_eq!(changes, [0, 1, 2]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_broken_track_is_skipped_without_a_gap() {
    let sig = signal(RATE as usize);
    let dir = temp_dir("broken");
    let mut paths = split(&dir, &sig, &[30_000]);
    let bad = dir.join("broken.flac");
    std::fs::write(&bad, b"not audio at all").unwrap();
    paths.insert(1, bad);
    let (out, events) = play_all(paths);
    assert!(out == sig, "audio around the broken track is not continuous");
    assert!(events.iter().any(|e| matches!(e, Event::TrackFailed { index: 1, .. })));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn seek_is_sample_accurate() {
    let sig = signal(RATE as usize * 2);
    let dir = temp_dir("seek");
    let path = dir.join("a.wav");
    write_wav(&path, &sig);
    let mut src = Source::open(&path).unwrap();
    assert_eq!(src.frames, Some(RATE as u64 * 2));
    for &secs in &[1.25, 0.0, 0.5, 1.999] {
        let at = src.seek(secs).unwrap() as usize;
        assert_eq!(at, (secs * RATE as f64).round() as usize);
        let mut buf = Vec::new();
        src.read(&mut buf, 64).unwrap();
        let n = buf.len().min(128).min(sig.len() - at * 2);
        assert_eq!(&buf[..n], &sig[at * 2..at * 2 + n], "audio after seeking to {secs}s is not from {secs}s");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_restored_queue_waits_then_plays_what_was_added() {
    // The first track is long enough that read-ahead can't reach its end while paused.
    let sig = signal(RATE as usize * 4);
    let dir = temp_dir("edit");
    let paths = split(&dir, &sig, &[RATE as usize * 3]);
    let (tx, rx) = crossbeam_channel::unbounded();
    let player = Player::with_backend(Backend::Capture(tx)).unwrap();
    // Restore the first track paused, then add the second while still paused.
    player.set_queue_paused(vec![paths[0].clone()], 0, 0.0);
    std::thread::sleep(Duration::from_millis(100));
    assert!(rx.try_recv().is_err(), "a paused queue played");
    player.edit_queue(paths.clone());
    player.play();
    loop {
        if player.events().recv_timeout(Duration::from_secs(10)).expect("playback stalled") == Event::QueueEnded {
            break;
        }
    }
    drop(player);
    let out: Vec<f32> = rx.try_iter().flatten().collect();
    assert!(out == sig, "the added track did not follow gaplessly");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn speed_shortens_playback_and_keeps_book_time() {
    let sig = signal(RATE as usize * 4);
    let dir = temp_dir("speed");
    let paths = split(&dir, &sig, &[RATE as usize * 3]);
    let (tx, rx) = crossbeam_channel::unbounded();
    let player = Player::with_backend(Backend::Capture(tx)).unwrap();
    player.set_speed(1.5);
    player.set_queue(paths, 0);
    let mut changes = Vec::new();
    loop {
        match player.events().recv_timeout(Duration::from_secs(10)).expect("playback stalled") {
            Event::QueueEnded => break,
            Event::TrackChanged(i) => changes.push(i),
            _ => {}
        }
    }
    // Position is in the source's time, not the listener's: the 1 s second track ends at 1 s.
    let st = player.status();
    assert_eq!(st.track, Some(1));
    assert!((st.position - 1.0).abs() < 0.03, "ended at {:.3} s", st.position);
    drop(player);
    let out: Vec<f32> = rx.try_iter().flatten().collect();
    let secs = out.len() as f64 / 2.0 / RATE as f64;
    assert!((secs - 4.0 / 1.5).abs() < 0.08, "played {secs:.3} s at 1.5x");
    assert_eq!(changes, [0, 1]);
    let _ = std::fs::remove_dir_all(dir);
}

/// ReplayGain tags read from real files. `ONGAKU_TEST_RG=<dir>` holds `tagged.*` files made with
/// ffmpeg (track -6.5 dB, peak 0.5; album -4.25 dB, peak 0.7).
#[test]
fn replaygain_tags_are_read_if_present() {
    let Some(dir) = std::env::var_os("ONGAKU_TEST_RG") else { return };
    for ext in ["flac", "mp3", "m4a", "ogg"] {
        let path = std::path::Path::new(&dir).join(format!("tagged.{ext}"));
        if !path.exists() {
            continue;
        }
        let l = ongaku_engine::Source::open(&path).unwrap().loudness;
        println!("{ext}: {l:?}");
        assert_eq!(l.track_gain, Some(-6.5), "{ext}");
        assert_eq!(l.album_gain, Some(-4.25), "{ext}");
        assert_eq!(l.track_peak, Some(0.5), "{ext}");
    }
}
