//! Updates from GitHub: the releases of Ongaku's own repository, invictus-1/Ongaku. (Up to 0.2.0
//! they were published to a releases-only repository, invictus-1/Ongaku-releases; 0.3.0 was
//! published to both, so those versions find their way here.)
//!
//! A release is tagged `vX.Y.Z` and has `Ongaku-X.Y.Z.exe` attached, Ongaku itself, which takes
//! the running exe's place (the old one is renamed `Ongaku.exe.old` and removed at the next
//! start). It is only used if it matches GitHub's SHA-256 and `Ongaku-X.Y.Z.exe.sig`, made with
//! the suite's key for exactly that version.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;

use ongaku_problems::{Detail, Problem, note};
use ongaku_words::{fill, tr};

pub const REPO: &str = "invictus-1/Ongaku";
/// The suite's signing key, the public half. Seikatsu checks with the same one.
const KEY: &str = "RWTvWn+I0H+4jU0AK8kQllyIqMUQRXg/QL2jwxh4LCdH7JDIxERoRXyL";

/// Far more than Ongaku ever needs.
const MOST: u64 = 300 << 20;

/// This build's version.
pub fn current() -> (u32, u32, u32) {
    version(env!("CARGO_PKG_VERSION")).unwrap_or((0, 0, 0))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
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

/// "v1.2.3" as numbers, and nothing else.
pub fn version(tag: &str) -> Option<(u32, u32, u32)> {
    let mut parts = tag.strip_prefix('v').unwrap_or(tag).split('.').map(|p| p.parse::<u32>().ok());
    let (a, b, c) = (parts.next()??, parts.next()??, parts.next()??);
    if parts.next().is_some() {
        return None;
    }
    Some((a, b, c))
}

/// GitHub's answer for `releases/latest`.
pub fn parse(json: &[u8]) -> Option<Release> {
    let v: serde_json::Value = serde_json::from_slice(json).ok()?;
    let tag = v["tag_name"].as_str()?.to_string();
    let version = version(&tag)?;
    let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    let label = format!("{}.{}.{}", version.0, version.1, version.2);
    let name = format!("Ongaku-{label}.exe");
    let asset = v["assets"].as_array().into_iter().flatten().find(|a| a["name"].as_str() == Some(&name)).and_then(|a| {
        let sha256 = a["digest"].as_str()?.strip_prefix("sha256:")?.to_lowercase();
        let size = a["size"].as_u64().filter(|s| (1..=MOST).contains(s))?;
        // The address is ours, not the answer's.
        (sha256.len() == 64).then(|| Asset { url: format!("https://github.com/{REPO}/releases/download/v{label}/{name}"), name: name.clone(), size, sha256 })
    });
    Some(Release {
        name: if s("name").is_empty() { tag.clone() } else { s("name") },
        tag,
        version,
        notes: s("body"),
        date: s("published_at").get(..10).unwrap_or_default().to_string(),
        page: format!("https://github.com/{REPO}/releases/tag/v{label}"),
        asset,
    })
}

/// Asks GitHub for the newest release. None when there is no release to see.
pub fn latest() -> Result<Option<Release>, String> {
    let (status, body) = crate::net::get(&format!("https://api.github.com/repos/{REPO}/releases/latest"), 4 << 20, None).map_err(|e| {
        note(Problem::UpdateCheck, e.number());
        e.text
    })?;
    if !matches!(status, 200 | 404) {
        note(Problem::UpdateCheck, Detail::Http(status as u16));
    }
    match status {
        200 => parse(&body).map(Some).ok_or_else(|| {
            note(Problem::UpdateCheck, Detail::None);
            tr("GitHub's answer didn't make sense").into()
        }),
        404 => Ok(None),
        403 | 429 => Err(tr("GitHub asks to wait a while before checking again").into()),
        s => Err(fill("GitHub answered {code}", &[("code", &s)])),
    }
}

/// Where a download goes: beside Ongaku, so it can take the exe's place.
pub fn destination() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let new = exe.with_extension("exe.new");
    // Never truncate a previous download or a link while checking the destination.
    if new.try_exists().unwrap_or(true) {
        return Err(tr("An update file is already there. Restart Ongaku before trying again.").into());
    }
    // A folder Ongaku can't write to (Program Files) can't take a new exe: say so before downloading.
    // create_new never truncates or follows an existing name; the empty file goes again at once.
    if let Err(e) = std::fs::File::create_new(&new) {
        note(Problem::UpdateSave, &e);
        return Err(fill("Ongaku can't write to its own folder ({folder}). Download the new version from GitHub instead.", &[("folder", &exe.parent().map(|p| p.display().to_string()).unwrap_or_default())]));
    }
    let _ = std::fs::remove_file(&new);
    Ok(new)
}

/// Downloads a release's exe to `dest`, if it is what the release says and signed for `version`.
pub fn download(a: &Asset, version: &str, dest: &Path, progress: &AtomicU64) -> Result<(), String> {
    let cut = |e: crate::net::Failed| {
        note(Problem::UpdateDownload, e.number());
        e.text
    };
    let (status, body) = crate::net::get(&a.url, a.size as usize, Some(progress)).map_err(cut)?;
    if status != 200 {
        note(Problem::UpdateDownload, Detail::Http(status as u16));
        return Err(fill("GitHub answered {code}", &[("code", &status)]));
    }
    if body.len() as u64 != a.size {
        note(Problem::UpdateDownload, Detail::None);
        return Err(tr("the download was cut short").into());
    }
    if crate::net::sha256(&body).as_ref() != Some(&a.sha256) {
        note(Problem::UpdateDamaged, Detail::None);
        return Err(tr("the download doesn't match GitHub's checksum").into());
    }
    let (status, sig) = crate::net::get(&format!("{}.sig", a.url), 4000, None).map_err(cut)?;
    if status != 200 || !genuine(&body, &sig, version) {
        note(Problem::UpdateUnsafe, Detail::None);
        return Err(tr("the download isn't signed by Ongaku's maker, so it was thrown away").into());
    }
    let save = || -> std::io::Result<()> {
        let mut f = std::fs::File::create_new(dest)?;
        std::io::Write::write_all(&mut f, &body)?;
        // On the disk before it takes the old one's place.
        f.sync_all()
    };
    save().map_err(|e| {
        note(Problem::UpdateSave, &e);
        fill("couldn't save it: {error}", &[("error", &e)])
    })
}

/// Signed with the suite's key, and for this version: an old Ongaku can't pose as a new one.
fn genuine(exe: &[u8], sig: &[u8], version: &str) -> bool {
    let check = || {
        let sig = String::from_utf8(base64(sig)?).ok()?;
        let sig = minisign_verify::Signature::decode(&sig).ok()?;
        minisign_verify::PublicKey::from_base64(KEY).ok()?.verify(exe, &sig, false).ok()?;
        let name = format!("Ongaku-{version}.exe");
        sig.trusted_comment().split('\t').any(|p| p.trim().strip_prefix("file:") == Some(&name)).then_some(())
    };
    check().is_some()
}

fn base64(text: &[u8]) -> Option<Vec<u8>> {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let (mut out, mut bits, mut have) = (Vec::new(), 0u32, 0);
    for c in text.trim_ascii().iter().filter(|&&c| c != b'=') {
        bits = bits << 6 | LETTERS.iter().position(|l| l == c)? as u32;
        have += 6;
        if have >= 8 {
            have -= 8;
            out.push((bits >> have) as u8);
        }
    }
    Some(out)
}

/// Pin the file and containing directory. Read through the held handle, comparing
/// with the very digest matched by the signed bytes in download().
pub fn checked(file: &Path, a: &Asset) -> Option<(std::fs::File, std::fs::File)> {
    use std::io::Read;
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    const OPEN_REPARSE_POINT: u32 = 0x00200000;
    const BACKUP_SEMANTICS: u32 = 0x02000000;
    let dir = std::fs::File::options().access_mode(0).share_mode(3)
        .custom_flags(OPEN_REPARSE_POINT | BACKUP_SEMANTICS).open(file.parent()?).ok()?;
    let folder = dir.metadata().ok()?;
    if !folder.is_dir() || folder.file_attributes() & 0x400 != 0 { return None; }
    let exe = std::fs::File::options().read(true).share_mode(1).custom_flags(OPEN_REPARSE_POINT).open(file).ok()?;
    let m = exe.metadata().ok()?;
    if !m.is_file() || m.file_attributes() & 0x400 != 0 || m.len() != a.size || a.size > MOST { return None; }
    let mut bytes = Vec::new();
    (&exe).take(MOST + 1).read_to_end(&mut bytes).ok()?;
    (crate::net::sha256(&bytes)? == a.sha256).then_some((dir, exe))
}

#[test]
fn keep_checked_bytes_still() {
    let dir = std::env::temp_dir().join(format!("ongaku-checked-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("sample.bin");
    std::fs::write(&path, b"demo").unwrap();
    let mut a = Asset { name: String::new(), url: String::new(), size: 4, sha256: crate::net::sha256(b"demo").unwrap() };
    let held = checked(&path, &a).unwrap();
    assert!(std::fs::File::options().write(true).open(&path).is_err());
    drop(held);
    assert!(std::fs::File::options().write(true).open(&path).is_ok());
    a.sha256 = crate::net::sha256(b"test").unwrap();
    assert!(checked(&path, &a).is_none());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Puts a downloaded exe in `exe`'s place, keeping the running one as `.exe.old` (Windows lets a
/// running exe be renamed, not replaced).
pub fn swap(new: &Path, exe: &Path) -> Result<(), String> {
    let old = exe.with_extension("exe.old");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old).map_err(|e| {
        note(Problem::UpdateSave, &e);
        fill("couldn't move the old version aside: {error}", &[("error", &e)])
    })?;
    if let Err(e) = std::fs::rename(new, exe) {
        let _ = std::fs::rename(&old, exe);
        note(Problem::UpdateSave, &e);
        return Err(fill("couldn't put the new version in place: {error}", &[("error", &e)]));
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
    if !mine {
        return;
    }
    // An update from the MIT days, or an update since: the licences beside the exe follow.
    let lic = dir.join("licenses");
    if crate::licences::LICENCES.iter().any(|(name, text)| std::fs::metadata(lic.join(name)).map_or(true, |m| m.len() != text.len() as u64)) {
        let _ = crate::licences::write(&lic);
    }
    // Updated in place from before 0.4.4: the listing the setup now writes.
    if let Ok(exe) = std::env::current_exe() {
        list_with_windows("Software", &exe);
    }
    if read("DisplayVersion").as_deref() == Some(now) {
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

/// The music and audiobook types, as in ongaku-setup's `install::TYPES`.
const TYPES: &[&str] = &[".flac", ".mp3", ".m4a", ".m4b", ".aac", ".alac", ".wav", ".aif", ".aiff", ".ogg", ".oga", ".opus", ".caf"];

/// Ongaku under "Open with" and on Windows' Default apps page, as the setup lists it (and its
/// uninstaller removes it). Never the default for anything. Does nothing when it's there already.
/// `soft` is `Software` (a test uses a key of its own).
fn list_with_windows(soft: &str, exe: &Path) {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey, RegCreateKeyExW, RegSetValueExW};
    use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
    use windows::core::{HSTRING, PCWSTR};
    const PROGID: &str = "Ongaku.Audio";
    let open = format!("\"{}\" \"%1\"", exe.display());
    let listed = reg_text(&format!(r"{soft}\RegisteredApplications"), "Ongaku").is_some();
    if listed && reg_text(&format!(r"{soft}\Classes\{PROGID}\shell\open\command"), "").as_deref() == Some(open.as_str()) {
        return;
    }
    let set = |key: &str, name: &str, value: &str| unsafe {
        let mut hk = HKEY::default();
        if RegCreateKeyExW(HKEY_CURRENT_USER, &HSTRING::from(key), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut hk, None) == ERROR_SUCCESS {
            let v: Vec<u8> = value.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
            let _ = RegSetValueExW(hk, &HSTRING::from(name), None, REG_SZ, Some(&v));
            let _ = RegCloseKey(hk);
        }
    };
    let name = exe.file_name().map_or("Ongaku.exe".into(), |n| n.to_string_lossy().into_owned());
    let caps = format!(r"{soft}\Ongaku\Capabilities");
    set(&format!(r"{soft}\Classes\{PROGID}"), "", "Audio");
    set(&format!(r"{soft}\Classes\{PROGID}\DefaultIcon"), "", &format!("{},0", exe.display()));
    set(&format!(r"{soft}\Classes\{PROGID}\shell\open\command"), "", &open);
    set(&format!(r"{soft}\Classes\Applications\{name}\shell\open\command"), "", &open);
    set(&caps, "ApplicationName", "Ongaku");
    set(&caps, "ApplicationDescription", "Music and audiobooks.");
    for ext in TYPES {
        set(&format!(r"{soft}\Classes\{ext}\OpenWithProgids"), PROGID, "");
        set(&format!(r"{soft}\Classes\Applications\{name}\SupportedTypes"), ext, "");
        set(&format!(r"{caps}\FileAssociations"), ext, PROGID);
    }
    set(&format!(r"{soft}\RegisteredApplications"), "Ongaku", &caps);
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

/// A text value under HKEY_CURRENT_USER.
fn reg_text(key: &str, name: &str) -> Option<String> {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
    use windows::core::HSTRING;
    let mut buf = vec![0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) };
    (r == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(0)]))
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
        assert!(version("0.10").is_none() && version("v2.0.0-beta.1").is_none() && version("v1.2.3.4").is_none() && version("v1.2.3/..").is_none());
        assert_eq!(version("ocr-models-1"), None);
        let json = br###"{"tag_name":"v9.1.0","name":"Ongaku 9.1","body":"## New\r\n- **Lyrics** in the Deck\r\n  - from .lrc files\r\n\r\n\r\nThanks","published_at":"2026-12-05T10:00:00Z","html_url":"https://github.com/o/r/releases/tag/v9.1.0",
            "assets":[{"name":"Ongaku-Setup-9.1.0.exe","browser_download_url":"https://x/s.exe","size":10,"digest":"sha256:SUM"},{"name":"Ongaku-9.1.0.exe","browser_download_url":"https://x/o.exe","size":20,"digest":"sha256:SUM"},{"name":"licenses.zip","browser_download_url":"https://x/l.zip","size":3}]}"###;
        let json = String::from_utf8_lossy(json).replace("SUM", &"AB".repeat(32));
        let r = parse(json.as_bytes()).unwrap();
        assert_eq!((r.version, r.date.as_str(), r.label()), ((9, 1, 0), "2026-12-05", "9.1.0".to_string()));
        assert!(r.newer());
        let a = r.asset.as_ref().unwrap();
        assert_eq!((a.name.as_str(), a.size, a.sha256.as_str()), ("Ongaku-9.1.0.exe", 20, "ab".repeat(32).as_str()));
        assert_eq!(a.url, "https://github.com/invictus-1/Ongaku/releases/download/v9.1.0/Ongaku-9.1.0.exe");
        // Without a checksum there is nothing to install.
        assert!(parse(json.replace("sha256:", "").as_bytes()).unwrap().asset.is_none());
        assert_eq!(plain_notes(&r.notes), ["New", "• Lyrics in the Deck", "    • from .lrc files", "", "Thanks"]);
        // An old release isn't newer.
        let old = parse(br#"{"tag_name":"v0.0.1","assets":[]}"#).unwrap();
        assert!(!old.newer() && old.asset.is_none());
    }

    #[test]
    fn unsigned_updates_are_refused() {
        assert!(!genuine(b"exe", b"", "1.0.0") && !genuine(b"exe", b"bm90IGEgc2lnbmF0dXJl", "1.0.0"));
        assert!(minisign_verify::PublicKey::from_base64(KEY).is_ok());
    }

    /// The exe tools/build-installer.ps1 just made is one Ongaku would accept. The build runs this.
    #[test]
    #[ignore]
    fn own_build() {
        let v = env!("CARGO_PKG_VERSION");
        let file = format!("../../dist/v{v}/Ongaku-{v}.exe");
        let (exe, sig) = (std::fs::read(&file).unwrap(), std::fs::read(format!("{file}.sig")).unwrap());
        assert!(genuine(&exe, &sig, v));
        assert!(!genuine(&exe, &sig, "99.0.0"), "another version");
        assert!(!genuine(&exe[1..], &sig, v), "another file");
    }

    #[test]
    fn lists_itself_under_a_key_of_its_own() {
        use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RegDeleteTreeW};
        let soft = format!(r"Software\Ongaku-app-test-{}", std::process::id());
        let exe = std::path::Path::new(r"C:\Programs\Ongaku\Ongaku.exe");
        super::list_with_windows(&soft, exe);
        let get = |k: &str, n: &str| super::reg_text(&format!(r"{soft}\{k}"), n);
        let gone = || unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &windows::core::HSTRING::from(soft.as_str())) };
        let open = get(r"Classes\Ongaku.Audio\shell\open\command", "");
        let listed = get("RegisteredApplications", "Ongaku");
        let all = super::TYPES.iter().all(|e| get(&format!(r"Classes\{e}\OpenWithProgids"), "Ongaku.Audio").as_deref() == Some("") && get(r"Ongaku\Capabilities\FileAssociations", e).as_deref() == Some("Ongaku.Audio"));
        let _ = gone();
        assert_eq!(open.as_deref(), Some(r#""C:\Programs\Ongaku\Ongaku.exe" "%1""#));
        assert_eq!(listed, Some(format!(r"{soft}\Ongaku\Capabilities")));
        assert!(all);
    }

    #[test]
    fn same_types_as_the_setup() {
        // An Ongaku updated in place lists itself for exactly what the setup lists.
        let setup = include_str!("../../ongaku-setup/src/install.rs");
        let line = setup.lines().find(|l| l.starts_with("pub const TYPES")).unwrap();
        let theirs: Vec<&str> = line.split('"').skip(1).step_by(2).collect();
        assert_eq!(theirs, super::TYPES);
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

    /// Ongaku's own releases: the newest has an exe with a checksum, and it's no older than this build.
    #[test]
    #[ignore]
    fn own_releases_live() {
        let r = latest().unwrap().expect("a release");
        assert!(r.version >= current(), "{r:?}");
        assert!(r.version < (0, 4, 0) || r.asset.is_some_and(|a| a.size > 1_000_000));
    }
}
