//! Lyrics for the song playing, looked for in order:
//!
//! 1. a `.lrc` file beside the song with the same name (`Song.flac` → `Song.lrc`);
//! 2. the song's own tags: ID3 synchronized lyrics (SYLT) in MP3s, then the lyrics tag
//!    (USLT, ©lyr, LYRICS), which is often LRC text itself;
//! 3. only when the listener turns it on, LRCLIB (lrclib.net), asked by title, artist, album and
//!    length; answers, "none" included, are kept in the store so each song is asked about once.
//!
//! Timed lyrics follow the song; plain ones are shown as text.

use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum From {
    File,
    Tag,
    Online,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Seconds into the song (0 for every line of plain lyrics).
    pub at: f64,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lyrics {
    pub lines: Vec<Line>,
    pub synced: bool,
    pub from: From,
}

impl Lyrics {
    /// The line being sung at `pos`: the last one started (None before the first).
    pub fn at(&self, pos: f64) -> Option<usize> {
        if !self.synced {
            return None;
        }
        let n = self.lines.partition_point(|l| l.at <= pos);
        n.checked_sub(1)
    }
}

/// What the finder answers: lyrics, none to be found, or an instrumental (LRCLIB says so).
#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    Lyrics(Lyrics),
    None,
    Instrumental,
    /// LRCLIB didn't answer, so nobody knows.
    Unreached,
}

const MAX_TEXT: usize = 1 << 20;
const MAX_LINES: usize = 20_000;

/// Reads LRC text (`[01:02.34]words`, several stamps a line, `[offset:+120]`, word stamps
/// `<01:02.50>` dropped). Text without a single stamp comes back as plain lines.
pub fn parse(text: &str, from: From) -> Option<Lyrics> {
    let text = text.trim_start_matches('\u{feff}');
    // No song has this many words: past it, the text is something else, or made to choke on.
    let text = &text[..text.floor_char_boundary(MAX_TEXT)];
    let mut timed: Vec<Line> = Vec::new();
    let mut plain: Vec<String> = Vec::new();
    let mut offset = 0.0;
    for raw in text.lines().take(MAX_LINES) {
        let mut rest = raw.trim();
        let mut stamps: Vec<f64> = Vec::new();
        let mut meta = false;
        while let Some(inner) = rest.strip_prefix('[') {
            let Some(end) = inner.find(']') else { break };
            let tag = &inner[..end];
            if let Some(t) = stamp(tag) {
                if stamps.len() < 100 {
                    stamps.push(t);
                }
            } else if let Some(v) = tag.strip_prefix("offset:") {
                // A positive offset shows the lines sooner.
                offset = v.trim().parse::<f64>().unwrap_or(0.0) / 1000.0;
            } else if stamps.is_empty() && tag.contains(':') {
                // [ar:Artist], [ti:Title] and the like: not lyrics.
                meta = true;
                break;
            } else {
                break;
            }
            rest = &inner[end + 1..];
        }
        let rest = &rest[..rest.floor_char_boundary(2000)];
        let words = strip_word_stamps(rest).trim().to_string();
        if stamps.is_empty() {
            if !meta && !raw.trim_start().starts_with("[offset:") {
                plain.push(words);
            }
        } else {
            for t in stamps.into_iter().take(MAX_LINES.saturating_sub(timed.len())) {
                timed.push(Line { at: t, text: words.clone() });
            }
        }
    }
    if !timed.is_empty() {
        for l in &mut timed {
            l.at = (l.at - offset).max(0.0);
        }
        timed.sort_by(|a, b| a.at.total_cmp(&b.at));
        return Some(Lyrics { lines: timed, synced: true, from });
    }
    // Plain text: no blank lines at the ends, no runs of them in the middle.
    while plain.last().is_some_and(|l| l.is_empty()) {
        plain.pop();
    }
    let first = plain.iter().position(|l| !l.is_empty())?;
    let mut lines: Vec<Line> = Vec::new();
    for l in plain.into_iter().skip(first) {
        if l.is_empty() && lines.last().is_some_and(|p: &Line| p.text.is_empty()) {
            continue;
        }
        lines.push(Line { at: 0.0, text: l });
    }
    Some(Lyrics { lines, synced: false, from })
}

/// "01:02.34", "1:02:34" or "01:02" as seconds.
fn stamp(s: &str) -> Option<f64> {
    let s = s.trim();
    let (m, rest) = s.split_once(':')?;
    let m: f64 = m.trim().parse().ok().filter(|m: &f64| *m >= 0.0)?;
    if !m.is_finite() || !rest.chars().next()?.is_ascii_digit() {
        return None;
    }
    // Hundredths after a dot or a second colon.
    let rest = rest.replacen(':', ".", 1);
    let sec: f64 = rest.parse().ok()?;
    Some(m * 60.0 + sec)
}

fn strip_word_stamps(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        out += &rest[..i];
        match rest[i + 1..].find('>') {
            Some(j) if stamp(&rest[i + 1..i + 1 + j]).is_some() => rest = &rest[i + 2 + j..],
            _ => {
                out.push('<');
                rest = &rest[i + 1..];
            }
        }
    }
    out + rest
}

/// The `.lrc` file that goes with a song, if there is one.
pub fn sidecar(song: &Path) -> Option<PathBuf> {
    let lrc = song.with_extension("lrc");
    lrc.is_file().then_some(lrc)
}

/// Lyrics from beside the song or inside it.
pub fn local(song: &Path) -> Option<Lyrics> {
    if let Some(f) = sidecar(song)
        && let Some(bytes) = crate::import::read_small(&f, 4 << 20)
        && let Some(l) = parse(&crate::import::decode(&bytes), From::File)
    {
        return Some(l);
    }
    if let Some(l) = sylt(song) {
        return Some(l);
    }
    use lofty::file::TaggedFileExt;
    use lofty::tag::ItemKey;
    let f = lofty::read_from_path(song).ok()?;
    let text = f.tags().iter().find_map(|t| t.get_string(&ItemKey::Lyrics).map(str::to_string))?;
    parse(&text, From::Tag)
}

/// ID3 synchronized lyrics, timed in milliseconds.
fn sylt(song: &Path) -> Option<Lyrics> {
    use lofty::config::ParseOptions;
    use lofty::file::AudioFile;
    use lofty::id3::v2::{Frame, FrameId, SyncTextContentType, SynchronizedTextFrame, TimestampFormat};
    if !song.extension().is_some_and(|e| e.eq_ignore_ascii_case("mp3")) {
        return None;
    }
    let mut file = std::fs::File::open(song).ok()?;
    let mp3 = lofty::mpeg::MpegFile::read_from(&mut file, ParseOptions::new().read_properties(false)).ok()?;
    let tag = mp3.id3v2()?;
    let frame = tag.get(&FrameId::Valid("SYLT".into()))?;
    let Frame::Binary(b) = frame else { return None };
    let s = SynchronizedTextFrame::parse(&b.data, frame.flags()).ok()?;
    if s.timestamp_format != TimestampFormat::MS || !matches!(s.content_type, SyncTextContentType::Lyrics | SyncTextContentType::Other) || s.content.is_empty() {
        return None;
    }
    let mut lines: Vec<Line> = s.content.into_iter().take(MAX_LINES).map(|(ms, text)| Line { at: ms as f64 / 1000.0, text: text.trim_matches(['\r', '\n']).trim().to_string() }).collect();
    lines.sort_by(|a, b| a.at.total_cmp(&b.at));
    Some(Lyrics { lines, synced: true, from: From::Tag })
}

/// What LRCLIB is asked by.
pub struct Ask {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: f64,
}

/// Asks LRCLIB for a song; Err when it couldn't be reached (asked again another time).
pub fn online(ask: &Ask) -> Result<Found, String> {
    let q = format!(
        "/api/get?track_name={}&artist_name={}&album_name={}&duration={}",
        crate::net::encode(&ask.title),
        crate::net::encode(&ask.artist),
        crate::net::encode(&ask.album),
        ask.duration.round() as i64
    );
    let (status, body) = crate::net::get(&format!("https://lrclib.net{q}"), 2 << 20, None)?;
    match status {
        200 => Ok(answer(&body)),
        404 => Ok(Found::None),
        s => Err(format!("LRCLIB answered {s}")),
    }
}

/// LRCLIB's answer: timed lyrics if it has them, else plain ones.
pub fn answer(body: &[u8]) -> Found {
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(body) else { return Found::None };
    if v["instrumental"].as_bool() == Some(true) {
        return Found::Instrumental;
    }
    for key in ["syncedLyrics", "plainLyrics"] {
        if let Some(t) = v[key].as_str()
            && let Some(l) = parse(t, From::Online)
        {
            return Found::Lyrics(l);
        }
    }
    Found::None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lrc_reads_stamps_offsets_and_tags() {
        let text = "\u{feff}[ar:Hana Kurose]\n[ti:Lanterns]\n[offset:+500]\n[00:12.00]Lanterns on the water\n[00:15.50][01:02.25]<00:15.60>Carry <00:16.10>the light\n\n[00:20:30]Home again\n[00:22.00]\n";
        let l = parse(text, From::File).unwrap();
        assert!(l.synced);
        let got: Vec<(f64, &str)> = l.lines.iter().map(|l| ((l.at * 100.0).round() / 100.0, l.text.as_str())).collect();
        assert_eq!(got, [(11.5, "Lanterns on the water"), (15.0, "Carry the light"), (19.8, "Home again"), (21.5, ""), (61.75, "Carry the light")]);
        assert_eq!(l.at(0.0), None);
        assert_eq!(l.at(16.0), Some(1));
        assert_eq!(l.at(999.0), Some(4));
    }

    #[test]
    fn lyrics_made_to_choke_on_stay_small() {
        let t = std::time::Instant::now();
        let many = "[0:1]".repeat(150_000) + &"x".repeat(1 << 20);
        let l = parse(&many, From::Tag);
        assert!(l.is_none_or(|l| l.lines.iter().map(|l| l.text.len()).sum::<usize>() < 1 << 20));
        assert!(parse(&format!("[0:1]{}", "<".repeat(1 << 20)), From::Tag).unwrap().lines.len() == 1);
        let long = format!("{}{}\n", "[0:1]".repeat(400), "夜".repeat(5000)).repeat(60);
        assert!(parse(&long, From::Tag).unwrap().lines.len() <= MAX_LINES);
        assert!(t.elapsed().as_secs() < 5);
    }

    #[test]
    fn plain_text_and_lrclib_answers() {
        let l = parse("\n\nFirst line\n\n\n\nSecond <b>line</b>\n\n", From::Tag).unwrap();
        assert!(!l.synced);
        let got: Vec<&str> = l.lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(got, ["First line", "", "Second <b>line</b>"]);
        assert!(parse("  \n", From::Tag).is_none());
        let synced = br#"{"instrumental":false,"plainLyrics":"a\nb","syncedLyrics":"[00:01.00]a\n[00:02.00]b"}"#;
        assert!(matches!(answer(synced), Found::Lyrics(Lyrics { synced: true, .. })));
        let plain = br#"{"instrumental":false,"plainLyrics":"a\nb","syncedLyrics":null}"#;
        assert!(matches!(answer(plain), Found::Lyrics(Lyrics { synced: false, .. })));
        assert_eq!(answer(br#"{"instrumental":true,"plainLyrics":null,"syncedLyrics":null}"#), Found::Instrumental);
    }

    /// Asks LRCLIB for a well-known song (needs the internet): `cargo test -- --ignored lrclib`.
    #[test]
    #[ignore]
    fn lrclib_live() {
        let ask = Ask { title: "Bohemian Rhapsody".into(), artist: "Queen".into(), album: "A Night at the Opera".into(), duration: 355.0 };
        let got = online(&ask).unwrap();
        assert!(matches!(got, Found::Lyrics(Lyrics { synced: true, .. })), "{got:?}");
    }
}
