//! What the setup does to the PC: copies Ongaku in, makes its shortcuts, and registers it with
//! Windows so it shows in Settings › Apps (with an uninstaller); and the reverse. Everything is
//! per user, so nothing needs admin. Every place it touches is in `Places`, so the self-test can
//! point all of them at a scratch folder.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::licences::{self, LICENCES};

/// The uninstall entry, under HKEY_CURRENT_USER.
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Ongaku";
pub const EXE: &str = "Ongaku.exe";
pub const UNINSTALLER: &str = "Uninstall Ongaku.exe";
const LINK: &str = "Ongaku.lnk";

#[derive(Clone, Debug)]
pub struct Places {
    pub dir: PathBuf,
    pub start_menu: PathBuf,
    pub desktop: PathBuf,
    /// The uninstall entry's key under HKEY_CURRENT_USER.
    pub key: String,
    /// Where "Open with" and Default apps are registered: `Software`, or a key of the self-test's own.
    pub soft: String,
    /// Ongaku's settings and library, removed only when asked.
    pub data: Vec<PathBuf>,
}

impl Places {
    /// This user's real places: an existing install's folder, else `%LOCALAPPDATA%\Programs\Ongaku`.
    pub fn real() -> Places {
        // Windows' own answer first; the environment only if it has none. Never a relative path.
        let place = |f: Folder, var: &str| known_folder(f).or_else(|| std::env::var_os(var).map(PathBuf::from)).filter(|p| p.is_absolute());
        let local = place(Folder::LocalAppData, "LOCALAPPDATA");
        let roaming = place(Folder::RoamingAppData, "APPDATA");
        let dir = installed(UNINSTALL_KEY)
            .map(|i| i.dir)
            .or_else(|| local.as_ref().map(|l| l.join("Programs").join("Ongaku")))
            .unwrap_or_else(|| PathBuf::from(r"C:\Ongaku"));
        Places {
            dir,
            start_menu: place(Folder::Programs, "").unwrap_or_else(|| roaming.clone().unwrap_or_default().join(r"Microsoft\Windows\Start Menu\Programs")),
            desktop: place(Folder::Desktop, "").unwrap_or_default(),
            key: UNINSTALL_KEY.into(),
            soft: "Software".into(),
            data: [roaming, local].into_iter().flatten().map(|d| d.join("Ongaku")).collect(),
        }
    }

    /// Everything inside `root`, and a registry key of its own (the self-test).
    pub fn test(root: &Path) -> Places {
        Places {
            dir: root.join("Programs").join("Ongaku"),
            start_menu: root.join("Start menu"),
            desktop: root.join("Desktop"),
            key: format!(r"Software\Ongaku-setup-selftest-{}", std::process::id()),
            soft: format!(r"Software\Ongaku-setup-selftest-{}-types", std::process::id()),
            data: vec![root.join("Roaming").join("Ongaku"), root.join("Local").join("Ongaku")],
        }
    }

    pub fn exe(&self) -> PathBuf {
        self.dir.join(EXE)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub start_menu: bool,
    pub desktop: bool,
}

impl Options {
    /// Both shortcuts for a first install; an update keeps the ones that are there.
    pub fn usual(places: &Places) -> Options {
        let keep = |folder: &Path| installed(&places.key).is_none() || folder.join(LINK).exists();
        Options { start_menu: keep(&places.start_menu), desktop: keep(&places.desktop) }
    }
}

/// An install Windows knows about.
#[derive(Clone, Debug)]
pub struct Installed {
    pub dir: PathBuf,
    pub version: String,
}

pub fn installed(key: &str) -> Option<Installed> {
    let dir = PathBuf::from(reg::get(key, "InstallLocation")?);
    let version = reg::get(key, "DisplayVersion").unwrap_or_default();
    dir.join(EXE).is_file().then_some(Installed { dir, version })
}

/// How far a job has got, shared with the window.
#[derive(Default)]
pub struct Job {
    pub frac: f32,
    /// Each step as it began: how far along, and what it's doing.
    pub steps: Vec<(f32, String)>,
    pub done: Option<Result<(), String>>,
}

pub type Shared = Arc<Mutex<Job>>;

fn report(job: &Shared, frac: f32, step: &str) {
    let mut j = job.lock().unwrap();
    j.frac = frac;
    j.steps.push((frac, step.to_string()));
}

/// Ongaku's exe: packed into this setup at build time, or (a build with nothing packed in)
/// an `Ongaku.exe` beside the setup.
pub fn payload() -> Result<Vec<u8>, String> {
    static PACKED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.zlib"));
    if !PACKED.is_empty() {
        return miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(PACKED, 1 << 30).map_err(|_| "This setup is damaged. Download it again.".to_string());
    }
    let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(EXE)));
    match beside {
        Some(p) if p.is_file() => std::fs::read(&p).map_err(|e| e.to_string()),
        _ => Err("This setup has no Ongaku inside it. Download it again from GitHub.".into()),
    }
}

/// Installs (or updates) Ongaku. `exe` is Ongaku's exe as bytes, or None to unpack it here.
pub fn install(places: &Places, opts: Options, exe: Option<Vec<u8>>, job: &Shared) -> Result<(), String> {
    report(job, 0.02, "Unpacking Ongaku");
    let bytes = match exe {
        Some(b) => b,
        None => payload()?,
    };
    report(job, 0.3, "Copying Ongaku");
    let dir = &places.dir;
    std::fs::create_dir_all(dir).map_err(|e| cant_write(dir, &e))?;
    let target = places.exe();
    let new = dir.join("Ongaku.exe.new");
    let mut f = std::fs::File::create(&new).map_err(|e| cant_write(dir, &e))?;
    // On the disk before it takes the old one's place.
    std::io::Write::write_all(&mut f, &bytes).and_then(|_| f.sync_all()).map_err(|e| cant_write(dir, &e))?;
    drop(f);
    // A running Ongaku can be renamed but not replaced: the old one is set aside, and Ongaku
    // removes it the next time it starts. If the new one can't go in, the old one comes back.
    let old = dir.join("Ongaku.exe.old");
    let had = target.exists();
    if had {
        patient(|| std::fs::rename(&target, &old)).map_err(|e| format!("The Ongaku that's there couldn't be replaced ({e}). Close it, then try again."))?;
    }
    if let Err(e) = patient(|| std::fs::rename(&new, &target)) {
        if had {
            let _ = patient(|| std::fs::rename(&old, &target));
        }
        return Err(cant_write(dir, &e));
    }
    let _ = std::fs::remove_file(&old);
    // Installed somewhere new: the copy in the old folder goes (its uninstaller would now
    // remove this one).
    if let Some(old) = installed(&places.key).map(|i| i.dir).filter(|o| !same_file(o, dir)) {
        let _ = remove_files(&old);
    }

    report(job, 0.6, "Adding the licences and the uninstaller");
    licences::write(&dir.join("licenses")).map_err(|e| cant_write(dir, &e))?;
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let uninstaller = dir.join(UNINSTALLER);
    if !same_file(&me, &uninstaller) {
        std::fs::copy(&me, &uninstaller).map_err(|e| cant_write(dir, &e))?;
    }

    report(job, 0.72, "Registering with Windows");
    let size_kb = (dir_size(dir) / 1024) as u32;
    let d = dir.display().to_string();
    reg::set(
        &places.key,
        &[
            ("DisplayName", reg::Val::S("Ongaku".into())),
            ("DisplayVersion", reg::Val::S(env!("CARGO_PKG_VERSION").into())),
            ("Publisher", reg::Val::S("invictus-1".into())),
            ("DisplayIcon", reg::Val::S(format!("{},0", target.display()))),
            ("InstallLocation", reg::Val::S(d.clone())),
            ("UninstallString", reg::Val::S(format!("\"{}\"", uninstaller.display()))),
            ("QuietUninstallString", reg::Val::S(format!("\"{}\" --uninstall --quiet", uninstaller.display()))),
            ("URLInfoAbout", reg::Val::S(env!("CARGO_PKG_REPOSITORY").into())),
            ("HelpLink", reg::Val::S(format!("{}/issues", env!("CARGO_PKG_REPOSITORY")))),
            ("EstimatedSize", reg::Val::D(size_kb)),
            ("NoModify", reg::Val::D(1)),
            ("NoRepair", reg::Val::D(1)),
        ],
    )?;

    // Offered, never taken over: what opens music now stays as it is.
    register_types(places, &target)?;

    report(job, 0.86, "Adding Ongaku to the Start menu");
    for (on, folder) in [(opts.start_menu, &places.start_menu), (opts.desktop, &places.desktop)] {
        let lnk = folder.join(LINK);
        if on {
            let _ = std::fs::create_dir_all(folder);
            // Windows may refuse one (Controlled folder access): Ongaku is installed all the same.
            if let Err(e) = shortcut(&lnk, &target, "Music and audiobooks") {
                report(job, 0.9, &e);
            }
        } else if shortcut_target(&lnk).is_some_and(|t| same_path(&t, &target)) {
            let _ = std::fs::remove_file(&lnk);
        }
    }
    job.lock().unwrap().frac = 1.0;
    Ok(())
}

/// Music and audiobooks. Not mp4, mka or webm: those are mostly videos.
pub const TYPES: &[&str] = &[".flac", ".mp3", ".m4a", ".m4b", ".aac", ".alac", ".wav", ".aif", ".aiff", ".ogg", ".oga", ".opus", ".caf"];
const PROGID: &str = "Ongaku.Audio";

/// Ongaku under "Open with" for music and audiobooks, and on Windows' Default apps page, where only
/// the listener can make it the default.
fn register_types(places: &Places, exe: &Path) -> Result<(), String> {
    let s = &places.soft;
    let open = format!("\"{}\" \"%1\"", exe.display());
    reg::set(&format!(r"{s}\Classes\{PROGID}"), &[("", reg::Val::S("Audio".into()))])?;
    reg::set(&format!(r"{s}\Classes\{PROGID}\DefaultIcon"), &[("", reg::Val::S(format!("{},0", exe.display())))])?;
    reg::set(&format!(r"{s}\Classes\{PROGID}\shell\open\command"), &[("", reg::Val::S(open.clone()))])?;
    reg::set(&format!(r"{s}\Classes\Applications\{EXE}\shell\open\command"), &[("", reg::Val::S(open))])?;
    reg::set(&format!(r"{s}\Ongaku\Capabilities"), &[("ApplicationName", reg::Val::S("Ongaku".into())), ("ApplicationDescription", reg::Val::S("Music and audiobooks.".into()))])?;
    for ext in TYPES {
        reg::set(&format!(r"{s}\Classes\{ext}\OpenWithProgids"), &[(PROGID, reg::Val::S(String::new()))])?;
        reg::set(&format!(r"{s}\Classes\Applications\{EXE}\SupportedTypes"), &[(ext, reg::Val::S(String::new()))])?;
        reg::set(&format!(r"{s}\Ongaku\Capabilities\FileAssociations"), &[(ext, reg::Val::S(PROGID.into()))])?;
    }
    reg::set(&format!(r"{s}\RegisteredApplications"), &[("Ongaku", reg::Val::S(format!(r"{s}\Ongaku\Capabilities")))])?;
    changed();
    Ok(())
}

/// Only what `register_types` made.
fn unregister_types(places: &Places) {
    let s = &places.soft;
    reg::delete(&format!(r"{s}\Classes\{PROGID}"));
    reg::delete(&format!(r"{s}\Classes\Applications\{EXE}"));
    reg::delete(&format!(r"{s}\Ongaku"));
    for ext in TYPES {
        reg::delete_value(&format!(r"{s}\Classes\{ext}\OpenWithProgids"), PROGID);
    }
    reg::delete_value(&format!(r"{s}\RegisteredApplications"), "Ongaku");
    changed();
}

/// Tells Explorer that file types changed.
fn changed() {
    use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

/// Removes Ongaku: its files, shortcuts and uninstall entry, and its settings and library when
/// `data` is set. Music is never touched.
pub fn uninstall(places: &Places, data: bool, job: &Shared) -> Result<(), String> {
    report(job, 0.05, "Removing Ongaku");
    let exe = places.exe();
    remove_files(&places.dir)?;

    report(job, 0.4, "Removing the shortcuts");
    // Only ones that open this Ongaku: a shortcut of the listener's own stays.
    for folder in [&places.start_menu, &places.desktop] {
        let lnk = folder.join(LINK);
        if shortcut_target(&lnk).is_some_and(|t| same_path(&t, &exe)) {
            let _ = std::fs::remove_file(&lnk);
        }
    }

    report(job, 0.6, "Unregistering from Windows");
    reg::delete(&places.key);
    unregister_types(places);

    if data {
        report(job, 0.75, "Removing your library and settings");
        for d in &places.data {
            if d.is_absolute() && d.file_name().is_some_and(|n| n == "Ongaku") && d.is_dir() {
                std::fs::remove_dir_all(d).map_err(|e| format!("Some of Ongaku's data couldn't be removed ({e}). It's in {}.", d.display()))?;
            }
        }
    }
    job.lock().unwrap().frac = 1.0;
    Ok(())
}

/// Ongaku's own files in `dir`, and the folder if that leaves it empty (someone may have put
/// Ongaku in a folder of their own).
fn remove_files(dir: &Path) -> Result<(), String> {
    let exe = dir.join(EXE);
    if exe.exists() {
        std::fs::remove_file(&exe).map_err(|_| "Ongaku is still open. Close it, then try again.".to_string())?;
    }
    for f in ["Ongaku.exe.old", "Ongaku.exe.new", UNINSTALLER] {
        let _ = std::fs::remove_file(dir.join(f));
    }
    let lic = dir.join("licenses");
    for name in LICENCES.iter().map(|l| l.0).chain([licences::OLD]) {
        let _ = std::fs::remove_file(lic.join(name));
    }
    let _ = std::fs::remove_dir(&lic);
    let _ = std::fs::remove_dir(dir);
    Ok(())
}

/// Tries for two seconds: an antivirus often holds a new file for a moment.
fn patient(mut f: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
    for _ in 0..20 {
        if f().is_ok() {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    f()
}

fn same_path(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
}

fn cant_write(dir: &Path, e: &std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::PermissionDenied {
        format!("Setup can't write to {}. Choose another folder in Options.", dir.display())
    } else {
        format!("Setup couldn't write to {} ({e}).", dir.display())
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn dir_size(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => dir_size(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

/// Starts the installed Ongaku.
pub fn launch(places: &Places) -> Result<(), String> {
    std::process::Command::new(places.exe()).current_dir(&places.dir).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Reads a shortcut's target (the self-test checks them).
pub fn shortcut_target(lnk: &Path) -> Option<PathBuf> {
    win::link_target(lnk)
}

fn shortcut(lnk: &Path, target: &Path, about: &str) -> Result<(), String> {
    win::make_link(lnk, target, about).map_err(|e| format!("The shortcut {} couldn't be made ({e}).", lnk.display()))
}

enum Folder {
    Programs,
    Desktop,
    LocalAppData,
    RoamingAppData,
}

fn known_folder(f: Folder) -> Option<PathBuf> {
    win::known_folder(f)
}

#[cfg(windows)]
mod win {
    use std::path::{Path, PathBuf};

    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile, STGM_READ};
    use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_LocalAppData, FOLDERID_Programs, FOLDERID_RoamingAppData, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellLink};
    use windows::core::{HSTRING, Interface};

    use super::Folder;

    pub fn known_folder(f: Folder) -> Option<PathBuf> {
        let id = match f {
            Folder::Programs => &FOLDERID_Programs,
            Folder::Desktop => &FOLDERID_Desktop,
            Folder::LocalAppData => &FOLDERID_LocalAppData,
            Folder::RoamingAppData => &FOLDERID_RoamingAppData,
        };
        unsafe {
            let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as _));
            s.map(PathBuf::from)
        }
    }

    pub fn make_link(lnk: &Path, target: &Path, about: &str) -> windows::core::Result<()> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(target.as_os_str()))?;
            if let Some(d) = target.parent() {
                link.SetWorkingDirectory(&HSTRING::from(d.as_os_str()))?;
            }
            link.SetDescription(&HSTRING::from(about))?;
            link.SetIconLocation(&HSTRING::from(target.as_os_str()), 0)?;
            link.cast::<IPersistFile>()?.Save(&HSTRING::from(lnk.as_os_str()), true)
        }
    }

    pub fn link_target(lnk: &Path) -> Option<PathBuf> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            link.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(lnk.as_os_str()), STGM_READ).ok()?;
            let mut buf = [0u16; 1024];
            link.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
            let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            Some(PathBuf::from(String::from_utf16_lossy(&buf[..n])))
        }
    }
}

/// HKEY_CURRENT_USER only.
pub mod reg {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegGetValueW, RegSetValueExW,
    };
    use windows::core::{HSTRING, PCWSTR};

    pub enum Val {
        S(String),
        D(u32),
    }

    pub fn set(key: &str, values: &[(&str, Val)]) -> Result<(), String> {
        unsafe {
            let mut hk = HKEY::default();
            let r = RegCreateKeyExW(HKEY_CURRENT_USER, &HSTRING::from(key), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut hk, None);
            if r != ERROR_SUCCESS {
                return Err(format!("Windows didn't let setup register Ongaku (error {}).", r.0));
            }
            let mut out = Ok(());
            for (name, v) in values {
                let r = match v {
                    Val::S(s) => {
                        let w: Vec<u8> = s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
                        RegSetValueExW(hk, &HSTRING::from(*name), None, REG_SZ, Some(&w))
                    }
                    Val::D(d) => RegSetValueExW(hk, &HSTRING::from(*name), None, REG_DWORD, Some(&d.to_le_bytes())),
                };
                if r != ERROR_SUCCESS {
                    out = Err(format!("Windows didn't let setup register Ongaku (error {}).", r.0));
                }
            }
            let _ = RegCloseKey(hk);
            out
        }
    }

    pub fn get(key: &str, name: &str) -> Option<String> {
        unsafe {
            let mut buf = vec![0u16; 2048];
            let mut len = (buf.len() * 2) as u32;
            let r = RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len));
            if r != ERROR_SUCCESS {
                return None;
            }
            let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            Some(String::from_utf16_lossy(&buf[..n]))
        }
    }

    pub fn delete(key: &str) {
        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key));
        }
    }

    pub fn delete_value(key: &str, name: &str) {
        unsafe {
            let _ = windows::Win32::System::Registry::RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name));
        }
    }
}
