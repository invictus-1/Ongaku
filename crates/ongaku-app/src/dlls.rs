//! Windows looks for some DLLs beside the exe first, and an exe run from Downloads has strangers
//! for neighbours. Those this program loads by name are loaded from System32 before anything asks
//! for them. (The ones it links to are covered by /DEPENDENTLOADFLAG in build.rs.)

pub fn from_system() {
    use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW, SetDllDirectoryW};
    // Nor from the current folder, which is a song's when Explorer opens one.
    let _ = unsafe { SetDllDirectoryW(windows::core::w!("")) };
    for name in ["opengl32.dll", "dwmapi.dll", "uxtheme.dll", "version.dll", "cryptbase.dll", "propsys.dll", "profapi.dll"] {
        let _ = unsafe { LoadLibraryExW(&windows::core::HSTRING::from(name), None, LOAD_LIBRARY_SEARCH_SYSTEM32) };
    }
}

/// A program of Windows' own, by its whole path: "explorer.exe", r"System32\cmd.exe".
pub fn windows_exe(name: &str) -> std::path::PathBuf {
    std::env::var_os("SystemRoot").map(std::path::PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| r"C:\Windows".into()).join(name)
}
