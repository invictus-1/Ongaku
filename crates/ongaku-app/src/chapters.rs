//! Chapters embedded in audiobook files, which `lofty` doesn't read:
//! - MP4/M4B: a QuickTime chapter track (what Apple and ffmpeg write), else a Nero `chpl` box.
//! - MP3: ID3v2 `CHAP` frames with a `TIT2` title.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct Chapter {
    /// Seconds into the file.
    pub start: f64,
    pub title: String,
}

/// The file's chapters in order, or none.
pub fn read(path: &Path) -> Vec<Chapter> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let found = match ext.as_str() {
        "m4b" | "m4a" | "mp4" | "m4p" => mp4(path),
        "mp3" => id3(path),
        _ => None,
    };
    let mut v = found.unwrap_or_default();
    v.retain(|c| c.start.is_finite() && c.start >= 0.0);
    v.sort_by(|a, b| a.start.total_cmp(&b.start));
    v.dedup_by(|a, b| (a.start - b.start).abs() < 0.001);
    v
}

/// One line per chapter, `start<TAB>title`, for the store.
pub fn encode(ch: &[Chapter]) -> String {
    ch.iter().map(|c| format!("{:.3}\t{}\n", c.start, c.title.replace(['\t', '\n'], " "))).collect()
}

pub fn decode(s: &str) -> Vec<Chapter> {
    s.lines()
        .filter_map(|l| {
            let (t, title) = l.split_once('\t')?;
            Some(Chapter { start: t.parse().ok()?, title: title.to_string() })
        })
        .collect()
}

// ---------- MP4 ----------

fn be16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?))
}
fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}
fn be64(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(b.get(at..at + 8)?.try_into().ok()?))
}

/// The boxes directly inside `data`: (type, payload).
fn boxes(data: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    let mut off = 0usize;
    std::iter::from_fn(move || {
        let size = be32(data, off)? as u64;
        let typ = data.get(off + 4..off + 8)?;
        let (size, hdr) = match size {
            1 => (be64(data, off + 8)?, 16),
            0 => ((data.len() - off) as u64, 8),
            s => (s, 8),
        };
        let end = off.checked_add(size as usize)?;
        if size < hdr as u64 || end > data.len() {
            return None;
        }
        let payload = &data[off + hdr..end];
        off = end;
        Some((typ, payload))
    })
}

fn child<'a>(data: &'a [u8], typ: &[u8]) -> Option<&'a [u8]> {
    boxes(data).find(|(t, _)| *t == typ).map(|(_, p)| p)
}

fn path<'a>(data: &'a [u8], types: &[&[u8]]) -> Option<&'a [u8]> {
    types.iter().try_fold(data, |d, t| child(d, t))
}

/// No book has more than a few hundred chapters; a table claiming millions is broken.
const MAX: usize = 10_000;

fn mp4(path_: &Path) -> Option<Vec<Chapter>> {
    let mut f = File::open(path_).ok()?;
    let len = f.metadata().ok()?.len();
    // Find moov at the top level without reading the audio.
    let mut off = 0u64;
    let mut tops = 0;
    let moov = loop {
        tops += 1;
        if off.saturating_add(8) > len || tops > MAX {
            return None;
        }
        f.seek(SeekFrom::Start(off)).ok()?;
        let mut h = [0u8; 16];
        f.read_exact(&mut h[..8]).ok()?;
        let mut size = u32::from_be_bytes(h[..4].try_into().ok()?) as u64;
        let mut hdr = 8;
        if size == 1 {
            f.read_exact(&mut h[8..16]).ok()?;
            size = u64::from_be_bytes(h[8..16].try_into().ok()?);
            hdr = 16;
        } else if size == 0 {
            size = len - off;
        }
        if size < hdr {
            return None;
        }
        if &h[4..8] == b"moov" {
            // A sane moov is a few megabytes at most.
            if size > 64 << 20 {
                return None;
            }
            let mut buf = vec![0u8; (size - hdr) as usize];
            f.read_exact(&mut buf).ok()?;
            break buf;
        }
        // A size from the file can't be trusted to move forward: checked, so it can't wrap.
        off = off.checked_add(size)?;
    };
    if let Some(v) = quicktime(&moov, &mut f).filter(|v| !v.is_empty()) {
        return Some(v);
    }
    nero(path(&moov, &[b"udta", b"chpl"])?)
}

/// Nero chapters: start times in 100 ns units and Pascal-string titles.
fn nero(chpl: &[u8]) -> Option<Vec<Chapter>> {
    let version = *chpl.first()?;
    let mut at = if version == 1 { 8 } else { 4 };
    let count = *chpl.get(at)? as usize;
    at += 1;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let start = be64(chpl, at)?;
        let n = *chpl.get(at + 8)? as usize;
        let title = String::from_utf8_lossy(chpl.get(at + 9..at + 9 + n)?).into_owned();
        out.push(Chapter { start: start as f64 / 10_000_000.0, title });
        at += 9 + n;
    }
    Some(out)
}

fn track_id(trak: &[u8]) -> Option<u32> {
    let tkhd = child(trak, b"tkhd")?;
    if *tkhd.first()? == 1 { be32(tkhd, 20) } else { be32(tkhd, 12) }
}

/// The chapter track an audio track points at through `tref/chap`: a text track whose samples
/// are the titles, timed by its sample table.
fn quicktime(moov: &[u8], f: &mut File) -> Option<Vec<Chapter>> {
    let traks: Vec<&[u8]> = boxes(moov).filter(|(t, _)| *t == b"trak").map(|(_, p)| p).collect();
    let target = traks.iter().find_map(|t| be32(path(t, &[b"tref", b"chap"])?, 0))?;
    let trak = traks.iter().find(|t| track_id(t) == Some(target))?;
    let mdhd = path(trak, &[b"mdia", b"mdhd"])?;
    let timescale = if *mdhd.first()? == 1 { be32(mdhd, 20)? } else { be32(mdhd, 12)? };
    if timescale == 0 {
        return None;
    }
    let stbl = path(trak, &[b"mdia", b"minf", b"stbl"])?;

    let stts = child(stbl, b"stts")?;
    let mut starts = Vec::new();
    let mut t = 0u64;
    'table: for e in 0..be32(stts, 4)? as usize {
        let (n, d) = (be32(stts, 8 + e * 8)?, be32(stts, 12 + e * 8)?);
        for _ in 0..n {
            if starts.len() >= MAX {
                break 'table;
            }
            starts.push(t);
            t = t.saturating_add(d as u64);
        }
    }
    let stsz = child(stbl, b"stsz")?;
    let (fixed, count) = (be32(stsz, 4)?, be32(stsz, 8)? as usize);
    let sizes: Vec<u32> = (0..count.min(starts.len())).map(|i| if fixed != 0 { Some(fixed) } else { be32(stsz, 12 + i * 4) }).collect::<Option<_>>()?;
    let chunks: Vec<u64> = if let Some(co) = child(stbl, b"stco") {
        (0..(be32(co, 4)? as usize).min(MAX)).map(|i| be32(co, 8 + i * 4).map(u64::from)).collect::<Option<_>>()?
    } else {
        let co = child(stbl, b"co64")?;
        (0..(be32(co, 4)? as usize).min(MAX)).map(|i| be64(co, 8 + i * 8)).collect::<Option<_>>()?
    };
    let stsc = child(stbl, b"stsc")?;
    let runs: Vec<(u32, u32)> = (0..(be32(stsc, 4)? as usize).min(MAX)).map(|i| Some((be32(stsc, 8 + i * 12)?, be32(stsc, 12 + i * 12)?))).collect::<Option<_>>()?;

    // Each sample's file offset: chunks hold runs of samples back to back.
    let mut offsets = Vec::with_capacity(sizes.len());
    let mut sample = 0usize;
    for (ci, &chunk_off) in chunks.iter().enumerate() {
        if sample >= sizes.len() {
            break;
        }
        let per = runs.iter().rev().find(|r| r.0 as usize <= ci + 1).map_or(1, |r| r.1);
        let mut o = chunk_off;
        for _ in 0..per {
            if sample >= sizes.len() {
                break;
            }
            offsets.push(o);
            o = o.saturating_add(sizes[sample] as u64);
            sample += 1;
        }
    }
    let mut out = Vec::with_capacity(offsets.len());
    for (i, &o) in offsets.iter().enumerate() {
        let size = sizes[i].min(4096) as usize;
        let mut buf = vec![0u8; size];
        f.seek(SeekFrom::Start(o)).ok()?;
        f.read_exact(&mut buf).ok()?;
        let n = (be16(&buf, 0)? as usize).min(size.saturating_sub(2));
        let text = &buf[2..2 + n];
        let title = if text.starts_with(&[0xFE, 0xFF]) { utf16(&text[2..], true) } else { String::from_utf8_lossy(text).into_owned() };
        out.push(Chapter { start: starts[i] as f64 / timescale as f64, title });
    }
    Some(out)
}

// ---------- ID3v2 ----------

fn utf16(b: &[u8], big: bool) -> String {
    let units: Vec<u16> = b.chunks_exact(2).map(|c| if big { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) }).collect();
    String::from_utf16_lossy(&units)
}

fn syncsafe(b: &[u8]) -> u32 {
    b.iter().take(4).fold(0, |a, &x| (a << 7) | (x & 0x7f) as u32)
}

/// An ID3 text frame: an encoding byte, then the text.
fn id3_text(data: &[u8]) -> String {
    let Some((&enc, rest)) = data.split_first() else { return String::new() };
    let s = match enc {
        0 => rest.iter().map(|&c| c as char).collect(),
        1 if rest.starts_with(&[0xFF, 0xFE]) => utf16(&rest[2..], false),
        1 if rest.starts_with(&[0xFE, 0xFF]) => utf16(&rest[2..], true),
        1 => utf16(rest, false),
        2 => utf16(rest, true),
        _ => String::from_utf8_lossy(rest).into_owned(),
    };
    s.trim_end_matches('\0').to_string()
}

/// Frames in an ID3v2.3/2.4 tag body: (id, payload).
fn frames(data: &[u8], v4: bool) -> Vec<(&[u8], &[u8])> {
    let mut out = Vec::new();
    let mut at = 0;
    while at + 10 <= data.len() {
        let id = &data[at..at + 4];
        if id[0] == 0 {
            break;
        }
        let size = if v4 { syncsafe(&data[at + 4..at + 8]) } else { be32(data, at + 4).unwrap_or(0) } as usize;
        let end = (at + 10 + size).min(data.len());
        out.push((id, &data[at + 10..end]));
        at = end;
    }
    out
}

fn id3(path: &Path) -> Option<Vec<Chapter>> {
    let mut f = File::open(path).ok()?;
    let mut h = [0u8; 10];
    f.read_exact(&mut h).ok()?;
    if &h[..3] != b"ID3" || !(h[3] == 3 || h[3] == 4) {
        return None;
    }
    let v4 = h[3] == 4;
    // Read only what's there: the header's size isn't trusted for an allocation.
    let want = syncsafe(&h[6..10]) as u64;
    let mut tag = Vec::new();
    (&mut f).take(want).read_to_end(&mut tag).ok()?;
    if (tag.len() as u64) < want {
        return None;
    }
    let mut body = &tag[..];
    if h[5] & 0x40 != 0 {
        // Extended header: its size counts itself in v2.4, not in v2.3.
        let n = if v4 { syncsafe(tag.get(..4)?) as usize } else { be32(&tag, 0)? as usize + 4 };
        body = tag.get(n..)?;
    }
    let mut out = Vec::new();
    for (id, data) in frames(body, v4) {
        if id != b"CHAP" {
            continue;
        }
        let name_end = data.iter().position(|&b| b == 0)?;
        let start_ms = be32(data, name_end + 1)?;
        let subs = data.get(name_end + 17..).unwrap_or(&[]);
        let title = frames(subs, v4).into_iter().find(|(i, _)| *i == b"TIT2").map(|(_, d)| id3_text(d)).unwrap_or_default();
        out.push(Chapter { start: start_ms as f64 / 1000.0, title });
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hostile files end quickly with no chapters: a box size that would wrap the offset back
    /// to the start, empty tkhd/mdhd boxes, an ID3 tag claiming 256 MB.
    #[test]
    fn broken_files_neither_hang_nor_panic() {
        let dir = std::env::temp_dir().join(format!("ongaku-chapters-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut wrap = bx(b"free", &[]);
        wrap.extend_from_slice(&1u32.to_be_bytes());
        wrap.extend_from_slice(b"mdat");
        wrap.extend_from_slice(&(u64::MAX - 7).to_be_bytes());
        let empty = bx(b"moov", &[bx(b"trak", &[bx(b"tref", &bx(b"chap", &1u32.to_be_bytes())), bx(b"tkhd", &[])].concat())].concat());
        let mut id3 = b"ID3\x04\x00\x40\x7f\x7f\x7f\x7f".to_vec();
        id3.extend_from_slice(&[0, 0]);
        for (name, bytes) in [("wrap.m4b", wrap), ("empty.m4b", empty), ("big.mp3", id3)] {
            let p = dir.join(name);
            std::fs::write(&p, bytes).unwrap();
            assert!(read(&p).is_empty(), "{name}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn bx(typ: &[u8], payload: &[u8]) -> Vec<u8> {
        let mut v = ((payload.len() + 8) as u32).to_be_bytes().to_vec();
        v.extend_from_slice(typ);
        v.extend_from_slice(payload);
        v
    }

    fn temp(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("ongaku-ch-{}-{name}", std::process::id()));
        std::fs::write(&p, bytes).unwrap();
        p
    }

    #[test]
    fn nero_chapters_in_an_m4b() {
        let mut chpl = vec![1, 0, 0, 0, 0, 0, 0, 0, 2];
        for (t, s) in [(0u64, "Prologue"), (125_500_000_000, "The Salt Road")] {
            chpl.extend_from_slice(&t.to_be_bytes());
            chpl.push(s.len() as u8);
            chpl.extend_from_slice(s.as_bytes());
        }
        let mut file = bx(b"ftyp", b"M4B \0\0\0\0");
        file.extend(bx(b"mdat", &[0; 32]));
        file.extend(bx(b"moov", &bx(b"udta", &bx(b"chpl", &chpl))));
        let p = temp("a.m4b", &file);
        let ch = read(&p);
        let _ = std::fs::remove_file(&p);
        assert_eq!(ch, vec![Chapter { start: 0.0, title: "Prologue".into() }, Chapter { start: 12550.0, title: "The Salt Road".into() }]);
    }

    #[test]
    fn quicktime_chapter_track() {
        // Two text samples in one chunk inside mdat, timed 0 s and 90 s at timescale 1000.
        let texts: Vec<Vec<u8>> = ["Coast", "夜の音"].iter().map(|t| {
            let mut v = (t.len() as u16).to_be_bytes().to_vec();
            v.extend_from_slice(t.as_bytes());
            v
        }).collect();
        let ftyp = bx(b"ftyp", b"M4B \0\0\0\0");
        let mdat_at = ftyp.len() as u32 + 8;
        let mdat = bx(b"mdat", &texts.concat());
        let full = |v: &[u32]| -> Vec<u8> { let mut b = vec![0u8; 4]; v.iter().for_each(|x| b.extend_from_slice(&x.to_be_bytes())); b };
        let stbl = [
            bx(b"stts", &full(&[2, 1, 90_000, 1, 30_000])),
            bx(b"stsz", &full(&[0, 2, texts[0].len() as u32, texts[1].len() as u32])),
            bx(b"stsc", &full(&[1, 1, 2, 1])),
            bx(b"stco", &full(&[1, mdat_at])),
        ].concat();
        let tkhd = |id: u32| { let mut b = vec![0u8; 12]; b.extend_from_slice(&id.to_be_bytes()); b.extend_from_slice(&[0; 68]); bx(b"tkhd", &b) };
        let mdhd = bx(b"mdhd", &full(&[0, 0, 1000, 120_000]));
        let audio = bx(b"trak", &[tkhd(1), bx(b"tref", &bx(b"chap", &2u32.to_be_bytes())), bx(b"mdia", &mdhd)].concat());
        let text = bx(b"trak", &[tkhd(2), bx(b"mdia", &[mdhd.clone(), bx(b"minf", &bx(b"stbl", &stbl))].concat())].concat());
        let file = [ftyp, mdat, bx(b"moov", &[audio, text].concat())].concat();
        let p = temp("b.m4a", &file);
        let ch = read(&p);
        let _ = std::fs::remove_file(&p);
        assert_eq!(ch, vec![Chapter { start: 0.0, title: "Coast".into() }, Chapter { start: 90.0, title: "夜の音".into() }]);
    }

    #[test]
    fn id3_chap_frames_in_an_mp3() {
        let frame = |id: &[u8], data: &[u8]| { let mut v = id.to_vec(); v.extend_from_slice(&(data.len() as u32).to_be_bytes()); v.extend_from_slice(&[0, 0]); v.extend_from_slice(data); v };
        let chap = |name: &str, ms: u32, title: &str| {
            let mut d = name.as_bytes().to_vec();
            d.push(0);
            d.extend_from_slice(&ms.to_be_bytes());
            d.extend_from_slice(&(ms + 1000).to_be_bytes());
            d.extend_from_slice(&[0xFF; 8]);
            let mut t = vec![3u8];
            t.extend_from_slice(title.as_bytes());
            d.extend(frame(b"TIT2", &t));
            frame(b"CHAP", &d)
        };
        let body = [frame(b"TIT2", b"\x03Salt and Signal"), chap("ch1", 61_000, "Static"), chap("ch0", 0, "Part One")].concat();
        let n = body.len() as u32;
        let mut file = b"ID3\x03\x00\x00".to_vec();
        file.extend_from_slice(&[(n >> 21) as u8 & 0x7f, (n >> 14) as u8 & 0x7f, (n >> 7) as u8 & 0x7f, n as u8 & 0x7f]);
        file.extend(body);
        file.extend_from_slice(&[0xFF, 0xFB, 0x90, 0x00]);
        let p = temp("c.mp3", &file);
        let ch = read(&p);
        let _ = std::fs::remove_file(&p);
        assert_eq!(ch, vec![Chapter { start: 0.0, title: "Part One".into() }, Chapter { start: 61.0, title: "Static".into() }]);
    }

    #[test]
    fn store_text_round_trips() {
        let ch = vec![Chapter { start: 0.0, title: "One".into() }, Chapter { start: 1234.5, title: "Tab\there".into() }];
        let back = decode(&encode(&ch));
        assert_eq!(back[1].start, 1234.5);
        assert_eq!(back[1].title, "Tab here");
    }

    /// The demo books, when `ONGAKU_TEST_BOOKS` names their folder.
    #[test]
    fn demo_books_if_present() {
        let Some(dir) = std::env::var_os("ONGAKU_TEST_BOOKS") else { return };
        let dir = std::path::PathBuf::from(dir);
        let m4b = read(&dir.join("E. M. Hollis/The Cartographer's Daughter/The Cartographer's Daughter.m4b"));
        assert_eq!(m4b.len(), 24);
        assert_eq!(m4b[6].title, "The Salt Road");
        let mp3 = read(&dir.join("Priya Venn/Salt and Signal/Salt and Signal.mp3"));
        assert_eq!(mp3.len(), 10);
        assert_eq!(mp3[0].title, "Part One: The Station");
        println!("m4b: {:?}\nmp3: {:?}", &m4b[..3], &mp3[..3]);
    }
}
