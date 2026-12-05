//! Playlists from other players: AIMP's own `.aimppl4` files (found in AIMP's profile folder)
//! and plain `.m3u` / `.m3u8` lists. Each becomes a list of file paths; songs Ongaku doesn't
//! read yet are found by folder, so the listener can add those folders in one go.

use std::path::{Path, PathBuf};

/// A playlist read from another player.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub name: String,
    pub items: Vec<PathBuf>,
}

/// AIMP's playlist folder in its usual profile, if it is there.
pub fn aimp_dir() -> Option<PathBuf> {
    let d = PathBuf::from(std::env::var_os("ONGAKU_AIMP_DIR").or_else(|| std::env::var_os("APPDATA").map(|a| Path::new(&a).join("AIMP").into_os_string()))?).join("PLS");
    d.is_dir().then_some(d)
}

/// Every AIMP playlist in `dir`, by name.
pub fn aimp_playlists(dir: &Path) -> Vec<Found> {
    let mut out: Vec<Found> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("aimppl4")))
        .filter_map(|p| read_file(&p))
        .filter(|f| !f.items.is_empty())
        .collect();
    out.sort_by_key(|f| f.name.to_lowercase());
    out
}

/// A playlist file of any kind this module reads.
pub fn read_file(path: &Path) -> Option<Found> {
    let bytes = std::fs::read(path).ok()?;
    let text = decode(&bytes);
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "aimppl4" => Some(aimp(&text, &stem)),
        "m3u" | "m3u8" => Some(m3u(&text, &stem, path.parent().unwrap_or(Path::new("")))),
        _ => None,
    }
}

/// UTF-16 (either order, by its mark) or UTF-8, with or without a mark; Latin-1 at worst.
fn decode(b: &[u8]) -> String {
    match b {
        [0xFF, 0xFE, rest @ ..] => String::from_utf16_lossy(&rest.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>()),
        [0xFE, 0xFF, rest @ ..] => String::from_utf16_lossy(&rest.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c)).collect::<Vec<_>>()),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => match std::str::from_utf8(b) {
            Ok(s) => s.to_string(),
            Err(_) => b.iter().map(|&c| c as char).collect(),
        },
    }
}

/// AIMP 4/5: a `#-----SUMMARY-----#` section with `Name=`, then `#-----CONTENT-----#` with one
/// line per file (`path|title|artist|…`). Lines starting `-` are group headers.
fn aimp(text: &str, fallback: &str) -> Found {
    let mut name = None;
    let mut items = Vec::new();
    let mut content = false;
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if line.starts_with("#-----") {
            content = line.starts_with("#-----CONTENT");
            continue;
        }
        if !content {
            if let Some(n) = line.strip_prefix("Name=") {
                name = Some(n.trim().to_string());
            }
            continue;
        }
        if line.is_empty() || line.starts_with('-') || line.starts_with('+') {
            continue;
        }
        let path = line.split('|').next().unwrap_or("").trim();
        // Internet radio and other streams aren't files.
        if !path.is_empty() && !path.contains("://") {
            items.push(PathBuf::from(path));
        }
    }
    Found { name: name.filter(|n| !n.is_empty()).unwrap_or_else(|| fallback.to_string()), items }
}

/// M3U: one path per line, `#` lines are comments (`#PLAYLIST:` names it); relative paths are
/// from the list's own folder.
fn m3u(text: &str, fallback: &str, base: &Path) -> Found {
    let mut name = None;
    let mut items = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(n) = line.strip_prefix("#PLAYLIST:") {
            name = Some(n.trim().to_string());
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // VLC and others write local files as file:/// URLs; other URLs are streams.
        let line = match line.strip_prefix("file:///") {
            Some(rest) => percent_decode(rest),
            None if line.contains("://") => continue,
            None => line.to_string(),
        };
        let p = PathBuf::from(line.replace('/', "\\"));
        items.push(if p.is_absolute() { p } else { base.join(p) });
    }
    Found { name: name.filter(|n| !n.is_empty()).unwrap_or_else(|| fallback.to_string()), items }
}

/// `%20` and friends back to the characters (UTF-8).
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Folders to add so that `files` show up: each file's folder, but where two or more of those
/// sit side by side (albums of one artist, say), their shared parent instead. It never goes up
/// to a drive's root, and nothing is inside another folder of the list.
pub fn folders_for(files: &[PathBuf]) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = files.iter().filter_map(|f| f.parent().map(Path::to_path_buf)).collect();
    dirs.sort();
    dirs.dedup();
    let mut out: Vec<PathBuf> = Vec::new();
    for d in &dirs {
        let up = d.parent().filter(|p| p.parent().is_some() && dirs.iter().filter(|o| o.parent() == Some(p)).count() >= 2);
        out.push(up.map_or_else(|| d.clone(), Path::to_path_buf));
    }
    out.sort();
    out.dedup();
    let all = out.clone();
    out.retain(|d| !all.iter().any(|o| o != d && d.starts_with(o)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(s: &str) -> Vec<u8> {
        let mut b = vec![0xFF, 0xFE];
        for u in s.encode_utf16() {
            b.extend_from_slice(&u.to_le_bytes());
        }
        b
    }

    #[test]
    fn reads_an_aimp_playlist() {
        let text = "#-----SUMMARY-----#\r\nID={0}\r\nName=Late night\r\nContentFiles=2\r\n\r\n#-----SETTINGS-----#\r\nFlags=2047\r\nGroupFormatLine=%FileDir\r\n\r\n#-----CONTENT-----#\r\n-D:\\Music\\Maren Vale\r\nD:\\Music\\Maren Vale\\01 Glass.flac|Glass|Maren Vale|Weather|||||||||1411|2|44100|200000|1000|0|1|0||||16||FLAC||\r\nhttp://radio.example/stream|Radio\r\nD:\\Music\\Ida Rennick\\02 Salt.mp3|Salt|Ida Rennick|||||||||||320|2|44100|180000|1000|0|1|1||||0||MP3||\r\n";
        let dir = std::env::temp_dir().join(format!("ongaku-import-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("Late night.aimppl4");
        std::fs::write(&p, utf16(text)).unwrap();
        let f = read_file(&p).unwrap();
        assert_eq!(f.name, "Late night");
        assert_eq!(f.items, [PathBuf::from("D:\\Music\\Maren Vale\\01 Glass.flac"), PathBuf::from("D:\\Music\\Ida Rennick\\02 Salt.mp3")]);
        assert_eq!(aimp_playlists(&dir).len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reads_m3u_with_relative_paths() {
        let f = m3u("#EXTM3U\n#PLAYLIST:Road trip\n#EXTINF:200,Maren Vale - Glass\nWeather/01 Glass.flac\nD:\\Other\\x.mp3\nhttps://example.com/a.mp3\nfile:///E:/Rips/Ida%20Rennick/02%20Salt.flac\n", "list", Path::new("D:\\Music"));
        assert_eq!(f.name, "Road trip");
        assert_eq!(f.items, [PathBuf::from("D:\\Music\\Weather\\01 Glass.flac"), PathBuf::from("D:\\Other\\x.mp3"), PathBuf::from("E:\\Rips\\Ida Rennick\\02 Salt.flac")]);
    }

    #[test]
    fn suggests_few_folders() {
        let files: Vec<PathBuf> = ["D:\\Music\\Vale\\Weather\\1.flac", "D:\\Music\\Vale\\Weather\\2.flac", "D:\\Music\\Vale\\Glass\\1.flac", "E:\\Rips\\Solo\\1.mp3", "F:\\a.mp3"]
            .iter()
            .map(PathBuf::from)
            .collect();
        assert_eq!(folders_for(&files), [PathBuf::from("D:\\Music\\Vale"), PathBuf::from("E:\\Rips\\Solo"), PathBuf::from("F:\\")]);
    }
}

#[cfg(test)]
mod live {
    /// The AIMP playlists on this PC, read only: counts, nothing written.
    #[test]
    #[ignore]
    fn aimp_here() {
        let Some(dir) = super::aimp_dir() else { return println!("no AIMP") };
        let found = super::aimp_playlists(&dir);
        let files: Vec<_> = found.iter().flat_map(|f| f.items.iter().cloned()).collect();
        let exist = files.iter().filter(|p| p.is_file()).count();
        println!("{} playlists, {} songs, {} on disk, {} folders to add", found.len(), files.len(), exist, super::folders_for(&files).len());
    }
}
