//! What the setup does to the PC: copies Ongaku in, makes its shortcuts, and registers it with
//! Windows so it shows in Settings › Apps (with an uninstaller); and the reverse. Everything is
//! per user, so nothing needs admin. Every place it touches is in `Places`, so the self-test can
//! point all of them at a scratch folder.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use ongaku_words::{fill, key, sentences, tr};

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
    if !local(&dir) { return None; }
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
    /// What the uninstaller couldn't remove, in words for the listener.
    pub left: String,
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
        return miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(PACKED, 1 << 30).map_err(|_| tr("This setup is damaged. Download it again.").to_string());
    }
    let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(EXE)));
    match beside {
        Some(p) if p.is_file() => std::fs::read(&p).map_err(|e| e.to_string()),
        _ => Err(tr("This setup has no Ongaku inside it. Download it again from GitHub.").into()),
    }
}

/// A file on its way in. If it doesn't get there (a full disk), it doesn't stay behind.
struct Part(PathBuf);

impl Drop for Part {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// `start`, a number, `end`: the names of files that only a setup or uninstaller of Ongaku makes.
fn numbered(name: &str, start: &str, end: &str) -> bool {
    name.strip_prefix(start).and_then(|n| n.strip_suffix(end)).is_some_and(|n| !n.is_empty() && n.len() < 40 && n.split('-').all(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())))
}

/// What uninstallers before left in the folder for temporary files: their own file, which can't be
/// deleted while it runs, and its folder. A folder goes only if it is empty.
/// Nothing younger than `older`: another uninstaller may be running.
pub fn sweep(temp: &Path, older: std::time::Duration) {
    for e in std::fs::read_dir(temp).into_iter().flatten().flatten() {
        if !e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|a| a >= older)) {
            continue;
        }
        let (Ok(name), Ok(kind)) = (e.file_name().into_string(), e.file_type()) else { continue };
        if kind.is_file() && numbered(&name, "ongaku-uninstalled-", ".tmp") {
            let _ = std::fs::remove_file(e.path());
        } else if kind.is_dir() && numbered(&name, "ongaku-uninstall-", "") {
            let _ = std::fs::remove_dir(e.path());
        }
    }
}

/// Removes an empty folder. For two seconds, as Windows or an antivirus may still be in it.
pub fn remove_empty(dir: &Path) {
    let _ = patient(|| match std::fs::remove_dir(dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        r => r,
    });
}

/// Installs (or updates) Ongaku. `exe` is Ongaku's exe as bytes, or None to unpack it here.
pub fn install(places: &Places, opts: Options, exe: Option<Vec<u8>>, job: &Shared) -> Result<(), String> {
    report(job, 0.02, tr("Unpacking Ongaku"));
    let bytes = match exe {
        Some(b) => b,
        None => payload()?,
    };
    report(job, 0.3, tr("Copying Ongaku"));
    let dir = &places.dir;
    if !no_links(&dir.join("licenses").join("check")) {
        return Err(tr("Choose a local program folder without links.").into());
    }
    std::fs::create_dir_all(dir).map_err(|e| cant_write(dir, &e))?;
    let target = places.exe();
    let new = Part(dir.join(format!("Ongaku-{}.new", std::process::id())));
    let new = &new.0;
    let mut f = std::fs::File::create_new(new).map_err(|e| cant_write(dir, &e))?;
    // On the disk before it takes the old one's place.
    std::io::Write::write_all(&mut f, &bytes).and_then(|_| f.sync_all()).map_err(|e| cant_write(dir, &e))?;
    drop(f);
    // A running Ongaku can be renamed but not replaced: the old one is set aside, and Ongaku
    // removes it the next time it starts. If the new one can't go in, the old one comes back.
    let old = dir.join("Ongaku.exe.old");
    let had = target.exists();
    if had {
        patient(|| std::fs::rename(&target, &old)).map_err(|e| fill("The Ongaku that's there couldn't be replaced ({error}). Close it, then try again.", &[("error", &e)]))?;
    }
    if let Err(e) = patient(|| std::fs::rename(new, &target)) {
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

    report(job, 0.6, tr("Adding the licences and the uninstaller"));
    licences::write(&dir.join("licenses")).map_err(|e| cant_write(dir, &e))?;
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let uninstaller = dir.join(UNINSTALLER);
    if !same_file(&me, &uninstaller) {
        let part = Part(dir.join(format!("Uninstall-{}.new", std::process::id())));
        let part = &part.0;
        let mut src = std::fs::File::open(&me).map_err(|e| cant_write(dir, &e))?;
        let mut dst = std::fs::File::create_new(part).map_err(|e| cant_write(dir, &e))?;
        std::io::copy(&mut src, &mut dst).and_then(|_| dst.sync_all()).map_err(|e| cant_write(dir, &e))?;
        drop(dst);
        std::fs::rename(part, &uninstaller).map_err(|e| cant_write(dir, &e))?;
    }

    report(job, 0.72, tr("Registering with Windows"));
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

    report(job, 0.86, tr("Adding Ongaku to the Start menu"));
    for (on, folder) in [(opts.start_menu, &places.start_menu), (opts.desktop, &places.desktop)] {
        let lnk = folder.join(LINK);
        if !no_links(&lnk) || is_link(&lnk) { continue; }
        if on {
            let _ = std::fs::create_dir_all(folder);
            // Windows may refuse one (Controlled folder access): Ongaku is installed all the same.
            if let Err(e) = shortcut(&lnk, &target, tr("Music and audiobooks")) {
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
/// `data` is set. The list of problems goes either way. Music is never touched.
pub fn uninstall(places: &Places, data: bool, job: &Shared) -> Result<(), String> {
    uninstall_as(places, data, ongaku_problems::raised(), job)
}

fn uninstall_as(places: &Places, data: bool, admin: bool, job: &Shared) -> Result<(), String> {
    if !removal_root(&places.dir.join("licenses")) || places.data.iter().any(|d| !removal_root(&d.join("Problems")) || !removal_root(&d.join("art"))) {
        return Err(tr("Ongaku's program or data folder is a link to another place, or can't be read, so nothing was removed. Move the folder back, or remove the link, then try again.").into());
    }
    report(job, 0.05, tr("Removing Ongaku"));
    let exe = places.exe();
    // Anyone could have put the link there, to lead an administrator's rights to a folder that isn't theirs.
    if !no_links(&exe) {
        return Err(tr("The program folder could not be checked or leads through a link, so nothing was removed.").into());
    }
    remove_files(&places.dir)?;

    report(job, 0.4, tr("Removing the shortcuts"));
    // Only ones that open this Ongaku: a shortcut of the listener's own stays.
    for folder in [&places.start_menu, &places.desktop] {
        let lnk = folder.join(LINK);
        if no_links(&lnk) && !is_link(&lnk) && shortcut_target(&lnk).is_some_and(|t| same_path(&t, &exe)) {
            let _ = std::fs::remove_file(&lnk);
        }
    }

    report(job, 0.6, tr("Unregistering from Windows"));
    reg::delete(&places.key);
    unregister_types(places);

    report(job, 0.75, if data { tr("Removing your library and settings") } else { tr("Tidying up") });
    let ours: Vec<&PathBuf> = places.data.iter().filter(|d| d.is_absolute() && d.file_name().is_some_and(|n| n == "Ongaku")).collect();
    let lists: Vec<List> = ours.iter().map(|d| forget_problems(d, admin)).collect();
    let (mut left, mut failed) = (Vec::new(), Vec::new());
    for d in ours.iter().filter(|_| data) {
        match forget(d, admin) {
            Ok(said) => left.push(said),
            Err(said) => failed.push(said),
        }
    }
    let there = ours.iter().zip(&lists).any(|(d, l)| matches!(l, List::There) && !list_gone(d));
    for list in lists {
        match list {
            List::Link => left.push(tr("The folder for Ongaku's list of problems was a link to another place. The link is gone, but the files behind it are still there.").into()),
            List::Gone | List::There => {}
        }
    }
    // It may have gone with the rest a moment later.
    if there {
        left.push(tr("The list of problems Ongaku kept (problems.txt) couldn't be deleted. It names no music, only what went wrong and when.").into());
    }
    let all = |said: &[String]| sentences(&said.iter().map(String::as_str).filter(|s| !s.is_empty()).collect::<Vec<_>>());
    if !failed.is_empty() {
        failed.append(&mut left);
        return Err(all(&failed));
    }
    let mut j = job.lock().unwrap();
    (j.frac, j.left) = (1.0, all(&left));
    Ok(())
}

/// A symbolic link or a junction. Other reparse points aren't links: a Desktop or Start menu kept
/// in OneDrive carries one too, and its shortcuts must still be made and removed.
fn is_link(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| linked(&m))
}

/// Rust's `is_symlink` on Windows: a reparse point whose tag is a "name surrogate", which is what
/// symbolic links and junctions are, and OneDrive's cloud files aren't.
fn linked(m: &std::fs::Metadata) -> bool {
    m.file_type().is_symlink()
}

fn local(p: &Path) -> bool {
    use std::path::{Component, Prefix};
    matches!(p.components().next(), Some(Component::Prefix(c)) if matches!(c.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
        && p.is_absolute() && !p.components().any(|c| c == Component::ParentDir)
}

/// Every folder on the way to `file` is a real one, not a link to somewhere else.
fn no_links(file: &Path) -> bool {
    local(file) && file.ancestors().skip(1).all(|d| match std::fs::symlink_metadata(d) {
        Ok(m) => m.is_dir() && !linked(&m),
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    })
}

/// Removes the list of problems from Ongaku's data folder: its own three files and the folder, never
/// whatever else is there. A link never gives permission to erase another folder's list.
fn forget_problems(data: &Path, _admin: bool) -> List {
    let dir = data.join("Problems");
    if !no_links(&dir) { return List::There; }
    if is_link(&dir) {
        return if std::fs::remove_dir(&dir).or_else(|_| std::fs::remove_file(&dir)).is_ok() { List::Link } else { List::There };
    }
    // Another program may be reading one of them, so this is tried for a moment.
    for wait in [0, 250, 250, 500] {
        std::thread::sleep(std::time::Duration::from_millis(wait));
        for f in LIST {
            // Asked every time: a link could have been put there in between.
            if no_links(&dir.join(f)) {
                let _ = std::fs::remove_file(dir.join(f));
            }
        }
        if no_links(&dir) && std::fs::remove_dir(&dir).is_ok() || std::fs::symlink_metadata(&dir).is_err() {
            return List::Gone;
        }
    }
    if list_gone(data) { List::Gone } else { List::There }
}

/// All that the list of problems is made of.
const LIST: [&str; 3] = ["problems.txt", "problems.tmp", "open.txt"];

fn list_gone(data: &Path) -> bool {
    LIST.iter().all(|f| std::fs::symlink_metadata(data.join("Problems").join(f)).is_err())
}

/// What became of the list of problems.
enum List {
    Gone,
    /// Its folder was a link, and only that went.
    Link,
    There,
}

/// Removes one of Ongaku's data folders. Where it is a link, or a folder in it is, only the link goes.
/// Says what is still there.
fn forget(d: &Path, admin: bool) -> Result<String, String> {
    let Ok(about) = std::fs::symlink_metadata(d) else { return Ok(String::new()) };
    if !no_links(d) || (admin || !about.is_symlink()) && !no_links(&d.join("x")) {
        return Ok(fill("{folder} could not be checked or leads through a link. Its contents were left alone.", &[("folder", &d.display())]));
    }
    let linked = about.is_symlink() || std::fs::read_dir(d).into_iter().flatten().flatten().any(|e| is_link(&e.path()));
    if about.is_symlink() {
        // Removes the link, never what is behind it.
        std::fs::remove_dir(d).or_else(|_| std::fs::remove_file(d))
    } else {
        std::fs::remove_dir_all(d)
    }
    .map_err(|e| fill("Some of Ongaku's data couldn't be removed ({error}). It's in {folder}.", &[("error", &e), ("folder", &d.display())]))?;
    Ok(if linked { fill("{folder} was a link to another place, or had one in it. The link is gone, but the files behind it are still there.", &[("folder", &d.display())]) } else { String::new() })
}

/// Ongaku's own files in `dir`, and the folder if that leaves it empty (someone may have put
/// Ongaku in a folder of their own).
fn remove_files(dir: &Path) -> Result<(), String> {
    let exe = dir.join(EXE);
    if !no_links(&exe) { return Err(tr("The folder could not be checked. Nothing was removed.").into()); }
    if exe.exists() {
        std::fs::remove_file(&exe).map_err(|_| tr("Ongaku is still open. Close it, then try again.").to_string())?;
    }
    for f in ["Ongaku.exe.old", "Ongaku.exe.new", UNINSTALLER] {
        let _ = std::fs::remove_file(dir.join(f));
    }
    // From a setup that was cut off.
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name();
        let name = name.to_string_lossy();
        if (numbered(&name, "Ongaku-", ".new") || numbered(&name, "Uninstall-", ".new")) && e.file_type().is_ok_and(|t| t.is_file()) {
            let _ = std::fs::remove_file(e.path());
        }
    }
    let lic = dir.join("licenses");
    // If it's a link, only that goes.
    for name in LICENCES.iter().map(|l| l.0).chain([licences::OLD]).filter(|_| !is_link(&lic)) {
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

/// Ends what is said when another folder would help.
const ELSEWHERE: &str = key("Choose another folder in Options.");

/// True when the listener is asked to choose another folder.
pub fn elsewhere(said: &str) -> bool {
    said.ends_with(tr(ELSEWHERE))
}

fn cant_write(dir: &Path, e: &std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::PermissionDenied {
        sentences(&[&fill("Setup can't write to {folder}.", &[("folder", &dir.display())]), tr(ELSEWHERE)])
    } else {
        fill("Setup couldn't write to {folder} ({error}).", &[("folder", &dir.display()), ("error", e)])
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
    ongaku_problems::quietly(|| std::process::Command::new(places.exe()).current_dir(&places.dir).spawn()).map(|_| ()).map_err(|e| e.to_string())
}

/// Reads a shortcut's target (the self-test checks them).
pub fn shortcut_target(lnk: &Path) -> Option<PathBuf> {
    win::link_target(lnk)
}

fn shortcut(lnk: &Path, target: &Path, about: &str) -> Result<(), String> {
    win::make_link(lnk, target, about).map_err(|e| fill("The shortcut {file} couldn't be made ({error}).", &[("file", &lnk.display()), ("error", &e)]))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn link(at: &Path, to: &Path) {
        // With every test running at once, mklink now and then fails without a word: a few tries.
        let mut made = None;
        for _ in 0..5 {
            let m = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(at).arg(to).output().unwrap();
            if m.status.success() {
                return;
            }
            made = Some(m);
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let made = made.unwrap();
        panic!("mklink {} -> {} ({}): {}{}", at.display(), to.display(), made.status, String::from_utf8_lossy(&made.stdout), String::from_utf8_lossy(&made.stderr));
    }

    /// Ongaku's folders as it leaves them.
    fn fill(p: &Places) {
        let (roaming, local) = (&p.data[0], &p.data[1]);
        for file in [p.exe(), p.dir.join(UNINSTALLER), roaming.join("settings.json"), local.join("library.db"), local.join(r"Problems\problems.txt"), local.join(r"Problems\open.txt")] {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "x").unwrap();
        }
    }

    fn fresh(name: &str) -> (PathBuf, Places) {
        let root = std::env::temp_dir().join(format!("ongaku-uninstall-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        // Without a link on the way, whatever the temp folder is called.
        std::fs::create_dir_all(&root).unwrap();
        let mut places = Places::test(&root);
        // Keys of its own, so the tests don't meet.
        places.key += name;
        places.soft += name;
        (root, places)
    }

    fn run(p: &Places, data: bool, admin: bool) -> Result<String, String> {
        let job = Shared::default();
        uninstall_as(p, data, admin, &job).map(|()| job.lock().unwrap().left.clone())
    }

    #[test]
    fn the_list_of_problems_always_goes() {
        let (root, p) = fresh("list");
        let local = p.data[1].clone();
        for (data, admin) in [(false, false), (false, true), (true, false), (true, true)] {
            fill(&p);
            assert_eq!(run(&p, data, admin).unwrap(), "");
            assert!(!local.join("Problems").exists() && !p.dir.exists());
            assert_eq!((local.join("library.db").exists(), p.data[0].join("settings.json").exists()), (!data, !data));
        }
        // Someone else's file in there stays.
        fill(&p);
        std::fs::write(local.join(r"Problems\theirs.txt"), "x").unwrap();
        assert_eq!(run(&p, false, false).unwrap(), "");
        assert!(local.join(r"Problems\theirs.txt").exists() && !local.join(r"Problems\problems.txt").exists());
        // Held by another program: it says so.
        use std::os::windows::fs::OpenOptionsExt;
        fill(&p);
        let held = std::fs::File::options().read(true).share_mode(1).open(local.join(r"Problems\problems.txt")).unwrap();
        assert!(run(&p, false, false).unwrap().contains("problems.txt"));
        drop(held);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_setup_that_fails_leaves_nothing_half_done() {
        use std::os::windows::fs::OpenOptionsExt;
        let (root, p) = fresh("failed");
        fill(&p);
        // Open in another program, so the new one can't take its place.
        let held = std::fs::File::options().read(true).share_mode(1).open(p.exe()).unwrap();
        assert!(install(&p, Options { start_menu: false, desktop: false }, Some(b"new".to_vec()), &Shared::default()).is_err());
        drop(held);
        let mut there: Vec<_> = std::fs::read_dir(&p.dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        there.sort();
        assert_eq!(there, [EXE, UNINSTALLER]);
        // One that was cut off (a power cut) can't clean up: the uninstaller does, and only that.
        std::fs::write(p.dir.join("Ongaku-4711.new"), "x").unwrap();
        std::fs::write(p.dir.join("Uninstall-4711.new"), "x").unwrap();
        assert_eq!(run(&p, false, false).unwrap(), "");
        assert!(!p.dir.exists());
        fill(&p);
        std::fs::write(p.dir.join("Ongaku-mine.new"), "x").unwrap();
        run(&p, false, false).unwrap();
        assert!(p.dir.join("Ongaku-mine.new").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn leftovers_of_uninstallers_go_and_nothing_else() {
        let (root, _) = fresh("sweep");
        for d in ["ongaku-uninstall-12-1797964545", "ongaku-uninstall-13-1797964545", "ongaku-uninstall-mine"] {
            std::fs::create_dir(root.join(d)).unwrap();
        }
        std::fs::write(root.join("ongaku-uninstall-13-1797964545").join("theirs.txt"), "x").unwrap();
        for f in ["ongaku-uninstalled-12.tmp", "ongaku-uninstalled-x.tmp", "ongaku-uninstalled-12.txt"] {
            std::fs::write(root.join(f), "x").unwrap();
        }
        sweep(&root, std::time::Duration::from_secs(600));
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 6, "too young");
        sweep(&root, std::time::Duration::ZERO);
        let mut there: Vec<_> = std::fs::read_dir(&root).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        there.sort();
        assert_eq!(there, ["ongaku-uninstall-13-1797964545", "ongaku-uninstall-mine", "ongaku-uninstalled-12.txt", "ongaku-uninstalled-x.tmp"]);
        // A folder something is still in for a moment goes too.
        let dir = root.join("held");
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("x");
        std::fs::write(&file, "x").unwrap();
        let later = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(400));
            std::fs::remove_file(file).unwrap();
        });
        remove_empty(&dir);
        later.join().unwrap();
        assert!(!dir.exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn only_direct_local_names() {
        assert!(local(Path::new(r"C:\Demo\Ongaku")));
        for p in [r"relative", r"C:relative", r"C:\Demo\..\Other", r"\\example\share\Ongaku"] {
            assert!(!local(Path::new(p)));
        }
    }

    #[test]
    fn links_lead_nowhere() {
        let (root, p) = fresh("links");
        let (_, other) = fresh("links-other");
        let local = p.data[1].clone();
        let list = other.data[1].join(r"Problems\problems.txt");
        let reset = || {
            // Patiently: a file another program glances at can stay for a moment, and the link
            // made next would then find the last one still there.
            // Windows can say a folder is deleted while it's still on its way out: wait until it's gone.
            for _ in 0..100 {
                let _ = std::fs::remove_dir_all(&root);
                if std::fs::symlink_metadata(&root).is_err() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            std::fs::create_dir_all(local.parent().unwrap()).unwrap();
            fill(&other);
        };

        // The program's folder: as administrator nothing at all is removed.
        reset();
        fill(&p);
        std::fs::remove_dir_all(&p.dir).unwrap();
        link(&p.dir, &other.dir);
        assert!(run(&p, true, true).unwrap_err().contains("nothing was removed"));
        assert!(other.exe().exists() && local.join(r"Problems\problems.txt").exists() && local.join("library.db").exists());

        // Without the exe the folder is a link all the same.
        std::fs::remove_file(other.exe()).unwrap();
        assert!(run(&p, true, true).is_err() && other.dir.join(UNINSTALLER).exists());

        // The data folder.
        for data in [false, true] {
            reset();
            link(&local, &other.data[1]);
            assert!(run(&p, data, true).is_err());
            assert!(list.exists() && other.data[1].join("library.db").exists());
        }
        // The link and its target stay in either mode.
        assert!(run(&p, true, false).is_err());
        assert!(list.exists() && other.data[1].join("library.db").exists() && std::fs::symlink_metadata(&local).is_ok());

        // One folder further down.
        for admin in [true, false] {
            reset();
            std::fs::create_dir_all(&local).unwrap();
            link(&local.join("Problems"), list.parent().unwrap());
            link(&local.join("art"), &other.dir);
            assert!(run(&p, true, admin).is_err());
            assert!(list.exists() && other.exe().exists() && local.exists());
            // Only the list's folder, with the library kept.
            reset();
            std::fs::create_dir_all(&local).unwrap();
            link(&local.join("Problems"), list.parent().unwrap());
            assert!(run(&p, false, admin).is_err());
            assert!(list.exists() && local.exists() && local.join("Problems").exists());
            // The licences.
            reset();
            fill(&p);
            let (lic, theirs) = (p.dir.join("licenses"), other.dir.join(LICENCES[0].0));
            std::fs::write(&theirs, "x").unwrap();
            link(&lic, &other.dir);
            assert!(run(&p, false, admin).is_err());
            assert!(theirs.exists() && p.dir.exists());
        }
        std::fs::remove_dir_all(&root).unwrap();
        std::fs::remove_dir_all(other.dir.ancestors().nth(2).unwrap()).unwrap();
    }
}

/// Check before closing the app, changing registration or removing any shortcuts.
/// A missing leaf is normal. An unreadable or redirected ancestor is not.
fn removal_root(root: &std::path::Path) -> bool {
    removal_chain(root, |p| match std::fs::symlink_metadata(p) {
        Ok(m) => m.is_dir() && !linked(&m),
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    })
}
fn removal_chain(root: &std::path::Path, check: impl FnMut(&std::path::Path) -> bool) -> bool {
    use std::path::{Component, Prefix};
    root.is_absolute() && matches!(root.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)))
        && root.file_name().is_some()
        && !root.to_string_lossy().split(['/', '\\']).skip(1).any(|s| s.contains(':') || s.ends_with([' ', '.']))
        && root.ancestors().collect::<Vec<_>>().into_iter().rev().all(check)
}

#[test]
fn both_modes_stop_before_a_linked_root() {
    use std::path::Path;
    let root = Path::new(r"Q:\Sample\Books\Local");
    assert!(removal_chain(root, |_| true));
    for denied in root.ancestors() {
        let mut reached = false;
        assert!(!removal_chain(root, |p| {
            assert!(!reached);
            reached = p == denied;
            !reached
        }));
        assert!(reached);
    }
    for bad in [r"relative", r"Q:\Sample\..\Local", r"Q:\Sample. \Local", r"Q:\", r"\\server\share\App"] {
        assert!(!removal_chain(Path::new(bad), |_| true));
    }
}
