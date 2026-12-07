//! Packs Ongaku into the setup: the exe named by ONGAKU_PAYLOAD, zlib-compressed into OUT_DIR.
//! Without it the setup has nothing inside and installs an `Ongaku.exe` found beside itself
//! (handy while building). Also gives the setup Ongaku's icon, a version block and a manifest.

#[path = "../ongaku-app/build/winres.rs"]
mod winres;

use std::path::Path;

/// Runs as the user who opened it (never asks for admin: Ongaku installs for one user), and
/// is DPI-aware per monitor.
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
      <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
    </windowsSettings>
  </application>
</assembly>
"#;

fn main() {
    // DLLs linked to come from System32, never from beside the exe.
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    let icons = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("ongaku-app").join("assets").join("icon");
    let icons: Vec<_> = [256, 64, 48, 40, 32, 24, 20, 16].iter().map(|px| icons.join(format!("{px}.png"))).collect();
    winres::link(&icons, "Ongaku Setup", "ongaku-setup", "Ongaku-Setup.exe", Some(MANIFEST));

    println!("cargo:rerun-if-env-changed=ONGAKU_PAYLOAD");
    let packed = match std::env::var_os("ONGAKU_PAYLOAD") {
        Some(p) => {
            println!("cargo:rerun-if-changed={}", Path::new(&p).display());
            let raw = std::fs::read(&p).expect("ONGAKU_PAYLOAD names a file that can't be read");
            miniz_oxide::deflate::compress_to_vec_zlib(&raw, 9)
        }
        None => Vec::new(),
    };
    std::fs::write(Path::new(&std::env::var("OUT_DIR").unwrap()).join("payload.zlib"), packed).unwrap();
}
