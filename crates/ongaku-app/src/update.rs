//! Updates from GitHub: the releases of Ongaku's own repository, invictus-1/Ongaku. (Up to 0.2.0
//! they were published to a releases-only repository, invictus-1/Ongaku-releases; 0.3.0 was
//! published to both, so those versions find their way here.)
//!
//! A release is tagged `vX.Y.Z` and has an `.exe` attached: either Ongaku itself (it replaces
//! the running exe: the old one is renamed `Ongaku.exe.old` and removed at the next start), or
//! a setup program (its name has "setup" in it), which is run instead. GitHub's SHA-256 for the
//! file is checked when it gives one.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;

pub const REPO: &str = "invictus-1/Ongaku";

/// This build's version.
pub fn current() -> (u32, u32, u32) {
    version(env!("CARGO_PKG_VERSION")).unwrap_or((0, 0, 0))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: Option<String>,
    /// A setup program to run, rather than Ongaku itself.
    pub installer: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub tag: String,
    pub version: (u32, u32, u32),
    pub name: String,
    pub notes: String,
    /// "2026-12-04".
    pub date: String,
    /// The release's page on GitHub.
    pub page: String,
    pub asset: Option<Asset>,
}

impl Release {
    pub fn newer(&self) -> bool {
        self.version > current()
    }

    pub fn label(&self) -> String {
        let (a, b, c) = self.version;
        format!("{a}.{b}.{c}")
    }
}

/// "v1.2.3" (or "1.2", "1.2.3-beta") as numbers.
pub fn version(tag: &str) -> Option<(u32, u32, u32)> {
    let core = tag.trim().trim_start_matches(['v', 'V']);
    let core = core.split(['-', '+']).next()?;
    let mut parts = core.split('.').map(|p| p.parse::<u32>());
    let a = parts.next()?.ok()?;
    let b = parts.next().unwrap_or(Ok(0)).ok()?;
    let c = parts.next().unwrap_or(Ok(0)).ok()?;
    Some((a, b, c))
}

/// GitHub's answer for `releases/latest`.
pub fn parse(json: &[u8]) -> Option<Release> {
    let v: serde_json::Value = serde_json::from_slice(json).ok()?;
    let tag = v["tag_name"].as_str()?.to_string();
    let version = version(&tag)?;
    let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    let assets = v["assets"].as_array().cloned().unwrap_or_default();
    let exes: Vec<Asset> = assets
        .iter()
        .filter_map(|a| {
            let name = a["name"].as_str()?.to_string();
            if !name.to_lowercase().ends_with(".exe") {
                return None;
            }
            Some(Asset {
                installer: name.to_lowercase().contains("setup"),
                url: a["browser_download_url"].as_str()?.to_string(),
                size: a["size"].as_u64().unwrap_or(0),
                sha256: a["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).map(|d| d.to_lowercase()),
                name,
            })
        })
        .collect();
    // Ongaku itself first: it updates in place.
    let asset = exes.iter().find(|a| !a.installer).or(exes.first()).cloned();
    Some(Release {
        name: if s("name").is_empty() { tag.clone() } else { s("name") },
        tag,
        version,
        notes: s("body"),
        date: s("published_at").get(..10).unwrap_or_default().to_string(),
        page: s("html_url"),
        asset,
    })
}

/// Asks GitHub for the newest release. None when there is no release to see.
pub fn latest() -> Result<Option<Release>, String> {
    // Another repository only for the tests: in a real build nothing outside can redirect updates.
    let repo = if cfg!(test) { std::env::var("ONGAKU_UPDATE_REPO").unwrap_or_else(|_| REPO.into()) } else { REPO.into() };
    let (status, body) = crate::net::get(&format!("https://api.github.com/repos/{repo}/releases/latest"), 4 << 20, None)?;
    match status {
        200 => parse(&body).map(Some).ok_or_else(|| "GitHub's answer didn't make sense".into()),
        404 => Ok(None),
        403 | 429 => Err("GitHub asks to wait a while before checking again".into()),
        s => Err(format!("GitHub answered {s}")),
    }
}

/// Where a download goes: beside Ongaku (so it can take the exe's place), or the temp folder
/// for a setup program.
pub fn destination(a: &Asset) -> Result<PathBuf, String> {
    if a.installer {
        // Only the name's last part: never a path out of the temp folder.
        let name = Path::new(&a.name).file_name().ok_or("the release's file has no name")?;
        return Ok(std::env::temp_dir().join(name));
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let new = exe.with_extension("exe.new");
    // A folder Ongaku can't write to (Program Files) can't take a new exe.
    std::fs::write(&new, b"").map_err(|_| format!("Ongaku can't write to its own folder ({}). Download the new version from GitHub instead.", exe.parent().map(|p| p.display().to_string()).unwrap_or_default()))?;
    Ok(new)
}

/// Downloads a release file to `dest`, checking its size and SHA-256.
pub fn download(a: &Asset, dest: &Path, progress: &AtomicU64) -> Result<(), String> {
    // A release says how big its file is and what its SHA-256 is; one that doesn't isn't trusted.
    let Some(want) = &a.sha256 else { return Err("GitHub gave no checksum for the file, so it wasn't downloaded".into()) };
    if a.size == 0 || a.size > 1 << 30 {
        return Err("the release's file size doesn't make sense".into());
    }
    let limit = a.size as usize + 1;
    let (status, body) = crate::net::get(&a.url, limit, Some(progress))?;
    if status != 200 {
        return Err(format!("GitHub answered {status}"));
    }
    if body.len() as u64 != a.size {
        return Err("the download was cut short".into());
    }
    if crate::net::sha256(&body).as_deref() != Some(want.as_str()) {
        return Err("the download doesn't match GitHub's checksum".into());
    }
    std::fs::write(dest, &body).map_err(|e| format!("couldn't save it: {e}"))
}

/// Puts a downloaded exe in `exe`'s place, keeping the running one as `.exe.old` (Windows lets a
/// running exe be renamed, not replaced).
pub fn swap(new: &Path, exe: &Path) -> Result<(), String> {
    let old = exe.with_extension("exe.old");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old).map_err(|e| format!("couldn't move the old version aside: {e}"))?;
    if let Err(e) = std::fs::rename(new, exe) {
        let _ = std::fs::rename(&old, exe);
        return Err(format!("couldn't put the new version in place: {e}"));
    }
    Ok(())
}

/// Removes what an update left: the old exe and an unfinished download.
pub fn tidy() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(exe.with_extension("exe.old"));
        let _ = std::fs::remove_file(exe.with_extension("exe.new"));
    }
}

/// An Ongaku the setup installed shows its version in Settings › Apps; after updating itself
/// in place it puts the new one there.
pub fn note_installed() {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ, RRF_RT_REG_SZ, RegCloseKey, RegGetValueW, RegOpenKeyExW, RegSetValueExW};
    use windows::core::HSTRING;
    const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Ongaku";
    let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) else { return };
    let read = |name: &str| -> Option<String> {
        let mut buf = vec![0u16; 1024];
        let mut len = (buf.len() * 2) as u32;
        let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(KEY), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) };
        (r == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(0)]))
    };
    let mine = read("InstallLocation").is_some_and(|l| l.trim_end_matches('\\').eq_ignore_ascii_case(&dir.display().to_string()));
    let now = env!("CARGO_PKG_VERSION");
    if !mine || read("DisplayVersion").as_deref() == Some(now) {
        return;
    }
    unsafe {
        let mut hk = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(KEY), None, KEY_SET_VALUE, &mut hk) == ERROR_SUCCESS {
            let v: Vec<u8> = now.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
            let _ = RegSetValueExW(hk, &HSTRING::from("DisplayVersion"), None, REG_SZ, Some(&v));
            let _ = RegCloseKey(hk);
        }
    }
}

/// Release notes (Markdown) as plain lines: headings, bullets and emphasis tidied.
pub fn plain_notes(md: &str) -> Vec<String> {
    let mut out = Vec::new();
    for l in md.lines() {
        let l = l.trim_end();
        let t = l.trim_start();
        let t = t.trim_start_matches('#').trim_start();
        let line = if let Some(rest) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
            let indent = if l.starts_with("  ") { "    " } else { "" };
            format!("{indent}• {rest}")
        } else {
            t.to_string()
        };
        let line = line.replace("**", "").replace('`', "");
        if line.is_empty() && out.last().is_none_or(|p: &String| p.is_empty()) {
            continue;
        }
        out.push(line);
    }
    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_releases_and_versions() {
        assert_eq!(version("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(version("0.10"), Some((0, 10, 0)));
        assert_eq!(version("v2.0.0-beta.1"), Some((2, 0, 0)));
        assert_eq!(version("ocr-models-1"), None);
        let json = br###"{"tag_name":"v9.1.0","name":"Ongaku 9.1","body":"## New\r\n- **Lyrics** in the Deck\r\n  - from .lrc files\r\n\r\n\r\nThanks","published_at":"2026-12-05T10:00:00Z","html_url":"https://github.com/o/r/releases/tag/v9.1.0",
            "assets":[{"name":"Ongaku-Setup-9.1.0.exe","browser_download_url":"https://x/s.exe","size":10},{"name":"Ongaku.exe","browser_download_url":"https://x/o.exe","size":20,"digest":"sha256:ABCD"},{"name":"licenses.zip","browser_download_url":"https://x/l.zip","size":3}]}"###;
        let r = parse(json).unwrap();
        assert_eq!((r.version, r.date.as_str(), r.label()), ((9, 1, 0), "2026-12-05", "9.1.0".to_string()));
        assert!(r.newer());
        let a = r.asset.as_ref().unwrap();
        assert_eq!((a.name.as_str(), a.installer, a.size, a.sha256.as_deref()), ("Ongaku.exe", false, 20, Some("abcd")));
        assert_eq!(plain_notes(&r.notes), ["New", "• Lyrics in the Deck", "    • from .lrc files", "", "Thanks"]);
        // An old release isn't newer.
        let old = parse(br#"{"tag_name":"v0.0.1","assets":[]}"#).unwrap();
        assert!(!old.newer() && old.asset.is_none());
    }

    #[test]
    fn swap_puts_the_new_exe_in_place() {
        let dir = std::env::temp_dir().join(format!("ongaku-swap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (exe, new) = (dir.join("Ongaku.exe"), dir.join("Ongaku.exe.new"));
        std::fs::write(&exe, b"old").unwrap();
        std::fs::write(&new, b"new").unwrap();
        swap(&new, &exe).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"new");
        assert_eq!(std::fs::read(dir.join("Ongaku.exe.old")).unwrap(), b"old");
        assert!(!new.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Reads a real public repository's latest release (needs the internet):
    /// `cargo test -- --ignored github`.
    #[test]
    #[ignore]
    fn github_live() {
        unsafe { std::env::set_var("ONGAKU_UPDATE_REPO", "invictus-1/Shorui") };
        let r = latest().unwrap().expect("a release");
        assert!(r.version >= (0, 5, 0), "{r:?}");
        assert!(r.asset.is_some_and(|a| a.url.starts_with("https://") && a.size > 0));
    }

    /// Ongaku's own releases: the newest has an exe with a checksum, and it's no older than this build.
    #[test]
    #[ignore]
    fn own_releases_live() {
        let r = latest().unwrap().expect("a release");
        assert!(r.version >= current(), "{r:?}");
        let a = r.asset.expect("an exe");
        assert!(a.name.ends_with(".exe") && a.size > 1_000_000 && a.sha256.is_some(), "{a:?}");
    }
}
