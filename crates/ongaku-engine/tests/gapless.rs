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
        let end = matches!(e, Event::QueueEnded { .. });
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
        if matches!(player.events().recv_timeout(Duration::from_secs(10)).expect("playback stalled"), Event::QueueEnded { .. }) {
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
            Event::QueueEnded { .. } => break,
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

/// Plays `paths` with a crossfade of `secs`, returning every sample and the track changes.
fn play_faded(paths: Vec<PathBuf>, secs: f32, keep_albums: bool) -> (Vec<f32>, Vec<usize>) {
    let (tx, rx) = crossbeam_channel::unbounded();
    let player = Player::with_backend(Backend::Capture(tx)).unwrap();
    player.set_crossfade(secs, keep_albums);
    player.set_queue(paths, 0);
    let mut changes = Vec::new();
    loop {
        match player.events().recv_timeout(Duration::from_secs(10)).expect("playback stalled") {
            Event::QueueEnded { .. } => break,
            Event::TrackChanged(i) => changes.push(i),
            _ => {}
        }
    }
    drop(player);
    (rx.try_iter().flatten().collect(), changes)
}

/// Two flat stereo songs, one at `a` and one at `b`, in separate folders (or one folder).
fn two_songs(name: &str, frames: usize, a: f32, b: f32, one_folder: bool) -> (PathBuf, Vec<PathBuf>) {
    let dir = temp_dir(name);
    let (da, db) = if one_folder { (dir.clone(), dir.clone()) } else { (dir.join("A"), dir.join("B")) };
    std::fs::create_dir_all(&da).unwrap();
    std::fs::create_dir_all(&db).unwrap();
    let (pa, pb) = (da.join("1.wav"), db.join("2.wav"));
    write_wav(&pa, &vec![a; frames * 2]);
    write_wav(&pb, &vec![b; frames * 2]);
    (dir, vec![pa, pb])
}

#[test]
fn crossfade_overlaps_songs_from_different_albums() {
    let frames = RATE as usize * 3;
    let (dir, paths) = two_songs("crossfade", frames, 0.5, 0.25, false);
    let (out, changes) = play_faded(paths, 1.0, true);
    let n = out.len() / 2;
    let fade = RATE as usize;
    // The overlap starts on a chunk boundary within the last second of the first song.
    assert!(n >= frames * 2 - fade && n < frames * 2 - fade + 2048, "length {n}");
    assert_eq!(changes, [0, 1]);
    assert_eq!(out[0], 0.5);
    assert_eq!(*out.last().unwrap(), 0.25);
    // Through the overlap the level moves smoothly from one song to the other, never dipping.
    let start = out.iter().position(|s| *s != 0.5).unwrap() / 2;
    let end = out.iter().rposition(|s| *s != 0.25).unwrap() / 2;
    assert!(end - start > fade - 2048 && end - start <= fade, "overlap {}", end - start);
    for w in out[start * 2..=end * 2].windows(2) {
        assert!((w[0] - w[1]).abs() < 0.001, "a jump in the fade");
    }
    assert!(out[start * 2..=end * 2].iter().all(|s| *s > 0.24 && *s < 0.6));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn crossfade_leaves_an_album_gapless() {
    let frames = RATE as usize * 2;
    let (dir, paths) = two_songs("crossfade-album", frames, 0.5, 0.25, true);
    let (out, _) = play_faded(paths.clone(), 1.0, true);
    let mut want = vec![0.5; frames * 2];
    want.extend(vec![0.25; frames * 2]);
    assert!(out == want, "songs from one folder should still join sample for sample");
    // With albums not kept apart, the same pair fades.
    let (out, _) = play_faded(paths, 1.0, false);
    assert!(out.len() < want.len());
    let _ = std::fs::remove_dir_all(dir);
}

/// Plays `paths` from `start` in strict mode and returns the events.
fn strict(paths: Vec<PathBuf>, start: usize) -> Vec<Event> {
    let (tx, _rx) = crossbeam_channel::unbounded();
    let player = Player::with_backend(Backend::Capture(tx)).unwrap();
    player.set_strict(true);
    player.set_queue(paths, start);
    let mut events = Vec::new();
    while !matches!(events.last(), Some(Event::QueueEnded { .. })) {
        events.push(player.events().recv_timeout(Duration::from_secs(10)).expect("playback stalled"));
    }
    events
}

#[test]
fn a_book_never_moves_past_a_file_it_cannot_read() {
    let dir = temp_dir("strict");
    let mut paths = split(&dir, &signal(RATE as usize), &[30_000]);
    paths.insert(1, dir.join("gone.wav"));
    let events = strict(paths.clone(), 0);
    assert!(events.contains(&Event::TrackChanged(0)) && !events.contains(&Event::TrackChanged(2)), "{events:?}");
    assert_eq!(events.last(), Some(&Event::QueueEnded { failed: true }));
    // Starting on the missing file says so too, instead of waiting forever.
    assert_eq!(strict(paths, 1).last(), Some(&Event::QueueEnded { failed: true }));
    let _ = std::fs::remove_dir_all(dir);
}

/// A song chosen just as the last one ended: that end mustn't be taken for the new queue's.
#[test]
fn an_end_belongs_to_its_queue() {
    let dir = temp_dir("late-end");
    let paths = split(&dir, &signal(RATE as usize / 4), &[]);
    let (tx, _rx) = crossbeam_channel::unbounded();
    let player = Player::with_backend(Backend::Capture(tx)).unwrap();
    let next_end = || while !matches!(player.events().recv_timeout(Duration::from_secs(10)).expect("playback stalled"), Event::QueueEnded { .. }) {};
    player.set_queue(paths.clone(), 0);
    next_end();
    player.set_queue(paths.clone(), 0);
    assert!(!player.end_is_current(), "the end of the queue before");
    next_end();
    assert!(player.end_is_current());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_queue_where_nothing_opens_ends() {
    let (_, events) = play_all(vec!["C:/nowhere/a.mp3".into(), "C:/nowhere/b.mp3".into()]);
    assert_eq!(events.last(), Some(&Event::QueueEnded { failed: true }));
}

/// Holds the capture paused, edits the queue once everything is read ahead, and plays on.
fn edited(name: &str, first: &[usize], then: &[usize]) -> (Vec<f32>, Vec<f32>) {
    // Songs of half a second: the read-ahead holds several.
    let n = RATE as usize / 2;
    let dir = temp_dir(name);
    let songs: Vec<(PathBuf, Vec<f32>)> = (0..4)
        .map(|i| {
            let (p, data) = (dir.join(format!("{i}.wav")), vec![(i + 1) as f32 / 8.0; n * 2]);
            write_wav(&p, &data);
            (p, data)
        })
        .collect();
    let pick = |ix: &[usize]| -> Vec<PathBuf> { ix.iter().map(|&i| songs[i].0.clone()).collect() };
    let (tx, rx) = crossbeam_channel::unbounded();
    let player = Player::with_backend(Backend::Capture(tx)).unwrap();
    player.set_queue_paused(pick(first), 0, 0.0);
    std::thread::sleep(Duration::from_millis(300));
    player.edit_queue(pick(then));
    std::thread::sleep(Duration::from_millis(100));
    player.play();
    while !matches!(player.events().recv_timeout(Duration::from_secs(10)).expect("playback stalled"), Event::QueueEnded { .. }) {}
    drop(player);
    let want = then.iter().flat_map(|&i| songs[i].1.clone()).collect();
    let _ = std::fs::remove_dir_all(dir);
    (rx.try_iter().flatten().collect(), want)
}

#[test]
fn queue_edits_reach_songs_already_read_ahead() {
    for (name, first, then) in [
        ("next", &[0, 1, 2][..], &[0, 3, 1, 2][..]),
        ("remove", &[0, 1, 2], &[0, 2]),
        ("remove-all", &[0, 1, 2], &[0]),
        ("add-at-end", &[0, 1], &[0, 1, 2]),
        ("same", &[0, 1, 2], &[0, 1, 2]),
    ] {
        let (out, want) = edited(name, first, then);
        assert_eq!(out.len(), want.len(), "{name}");
        assert!(out == want, "{name}: not the songs asked for");
    }
}

/// The files of a queue go to another folder while its first song is held in the middle.
#[test]
fn a_queue_that_was_moved_plays_on_without_a_gap() {
    let sig = signal(RATE as usize * 3);
    let dir = temp_dir("moved");
    let paths = split(&dir, &sig, &[RATE as usize, RATE as usize * 2]);
    let to = dir.join("elsewhere");
    let there: Vec<PathBuf> = paths.iter().map(|p| to.join(p.file_name().unwrap())).collect();
    // Takes one piece at a time, so the first song is surely open, and not over, when the files go.
    let (tx, rx) = crossbeam_channel::bounded(0);
    let player = Player::with_backend(Backend::Capture(tx)).unwrap();
    player.set_queue(paths.clone(), 0);
    let mut out: Vec<f32> = rx.recv_timeout(Duration::from_secs(10)).expect("playback stalled");
    std::fs::create_dir_all(&to).unwrap();
    for (a, b) in paths.iter().zip(&there) {
        std::fs::rename(a, b).unwrap();
    }
    player.edit_queue(there);
    let rest = std::thread::spawn(move || rx.iter().flatten().collect::<Vec<f32>>());
    while !matches!(player.events().recv_timeout(Duration::from_secs(10)).expect("playback stalled"), Event::QueueEnded { .. }) {}
    drop(player);
    out.extend(rest.join().unwrap());
    assert!(out == sig, "{} of {} samples", out.len(), sig.len());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn repeat_one_starts_the_song_again() {
    let dir = temp_dir("repeat");
    let paths = split(&dir, &signal(RATE as usize), &[30_000]);
    let (tx, _rx) = crossbeam_channel::unbounded();
    let player = Player::with_backend(Backend::Capture(tx)).unwrap();
    player.set_repeat_one(true);
    player.set_queue(paths, 0);
    for _ in 0..3 {
        assert_eq!(player.events().recv_timeout(Duration::from_secs(10)), Ok(Event::TrackChanged(0)));
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// Opus files made with ffmpeg, if `ONGAKU_TEST_OPUS` names one of 24 s.
#[test]
fn opus_plays_if_present() {
    let Some(f) = std::env::var_os("ONGAKU_TEST_OPUS") else { return };
    let mut src = Source::open(std::path::Path::new(&f)).unwrap();
    let mut out = Vec::new();
    while src.read(&mut out, 4096).unwrap() {}
    let secs = out.len() as f64 / src.format.channels as f64 / src.format.rate as f64;
    assert!((secs - 24.0).abs() < 0.05, "{secs} s");
    assert!(out.iter().any(|s| s.abs() > 0.05), "silent");
    src.seek(12.0).unwrap();
}
