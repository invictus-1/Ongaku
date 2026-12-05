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
}

/// Reads LRC text (`[01:02.34]words`, several stamps a line, `[offset:+120]`, word stamps
/// `<01:02.50>` dropped). Text without a single stamp comes back as plain lines.
pub fn parse(text: &str, from: From) -> Option<Lyrics> {
    let text = text.trim_start_matches('\u{feff}');
    let mut timed: Vec<Line> = Vec::new();
    let mut plain: Vec<String> = Vec::new();
    let mut offset = 0.0;
    for raw in text.lines() {
        let mut rest = raw.trim();
        let mut stamps: Vec<f64> = Vec::new();
        let mut meta = false;
        while let Some(inner) = rest.strip_prefix('[') {
            let Some(end) = inner.find(']') else { break };
            let tag = &inner[..end];
            if let Some(t) = stamp(tag) {
                stamps.push(t);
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
        let words = strip_word_stamps(rest).trim().to_string();
        if stamps.is_empty() {
            if !meta && !raw.trim_start().starts_with("[offset:") {
                plain.push(words);
            }
        } else {
            for t in stamps {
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

/// Text from a file that may be UTF-8, UTF-16 (with a mark) or an older Windows code page.
fn decode(bytes: &[u8]) -> String {
    match bytes {
        [0xFF, 0xFE, rest @ ..] => String::from_utf16_lossy(&rest.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()),
        [0xFE, 0xFF, rest @ ..] => String::from_utf16_lossy(&rest.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>()),
        _ => match std::str::from_utf8(bytes) {
            Ok(s) => s.to_string(),
            // Latin-1 keeps accented letters readable when the file isn't UTF-8.
            Err(_) => bytes.iter().map(|&b| b as char).collect(),
        },
    }
}

/// The `.lrc` file that goes with a song, if there is one.
pub fn sidecar(song: &Path) -> Option<PathBuf> {
    let lrc = song.with_extension("lrc");
    lrc.is_file().then_some(lrc)
}

/// Lyrics from beside the song or inside it.
pub fn local(song: &Path) -> Option<Lyrics> {
    if let Some(f) = sidecar(song)
        && let Ok(bytes) = std::fs::read(&f)
        && let Some(l) = parse(&decode(&bytes), From::File)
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
    let mut lines: Vec<Line> = s.content.into_iter().map(|(ms, text)| Line { at: ms as f64 / 1000.0, text: text.trim_matches(['\r', '\n']).trim().to_string() }).collect();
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
        encode(&ask.title),
        encode(&ask.artist),
        encode(&ask.album),
        ask.duration.round() as i64
    );
    let (status, body) = http_get("lrclib.net", &q)?;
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

fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.trim().bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out += &format!("%{b:02X}"),
        }
    }
    out
}

/// One HTTPS GET through Windows' own HTTP stack (proxy settings included).
#[cfg(windows)]
fn http_get(host: &str, path: &str) -> Result<(u32, Vec<u8>), String> {
    use windows::Win32::Networking::WinHttp::*;
    use windows::core::{HSTRING, PCWSTR, w};
    struct Handle(*mut core::ffi::c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    let _ = WinHttpCloseHandle(self.0);
                }
            }
        }
    }
    let err = |what: &str| format!("{what}: {}", std::io::Error::last_os_error());
    unsafe {
        let session = Handle(WinHttpOpen(w!("Ongaku"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0));
        if session.0.is_null() {
            return Err(err("open"));
        }
        let _ = WinHttpSetTimeouts(session.0, 5_000, 5_000, 8_000, 8_000);
        let connect = Handle(WinHttpConnect(session.0, &HSTRING::from(host), INTERNET_DEFAULT_HTTPS_PORT, 0));
        if connect.0.is_null() {
            return Err(err("connect"));
        }
        let request = Handle(WinHttpOpenRequest(connect.0, w!("GET"), &HSTRING::from(path), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE));
        if request.0.is_null() {
            return Err(err("request"));
        }
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(|e| format!("send: {e}"))?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(|e| format!("receive: {e}"))?;
        let mut status: u32 = 0;
        let mut len = 4u32;
        WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut status as *mut u32 as *mut _), &mut len, std::ptr::null_mut())
            .map_err(|e| format!("status: {e}"))?;
        let mut body = Vec::new();
        loop {
            let mut avail = 0u32;
            WinHttpQueryDataAvailable(request.0, &mut avail).map_err(|e| format!("read: {e}"))?;
            if avail == 0 {
                break;
            }
            let start = body.len();
            body.resize(start + avail as usize, 0);
            let mut read = 0u32;
            WinHttpReadData(request.0, body[start..].as_mut_ptr() as *mut _, avail, &mut read).map_err(|e| format!("read: {e}"))?;
            body.truncate(start + read as usize);
            // Lyrics are small; anything this big isn't them.
            if body.len() > 2 << 20 {
                return Err("answer too long".into());
            }
        }
        Ok((status, body))
    }
}

#[cfg(not(windows))]
fn http_get(_host: &str, _path: &str) -> Result<(u32, Vec<u8>), String> {
    Err("not on this system".into())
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
        assert_eq!(encode("Hana Kurose & Co/夜"), "Hana%20Kurose%20%26%20Co%2F%E5%A4%9C");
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
