//! The licences that go with Ongaku: the setup puts them beside the exe, and an Ongaku that
//! updated itself brings them up to date.

use std::path::Path;

pub const LICENCES: [(&str, &str); 11] = [
    ("Ongaku (GPLv3).txt", include_str!("../../../LICENSE")),
    ("Ongaku, additional terms.md", include_str!("../../../ADDITIONAL-TERMS.md")),
    ("Third party.md", include_str!("../../../THIRD_PARTY.md")),
    ("Rust libraries.txt", include_str!("../assets/rust-libraries.txt")),
    ("Geist (OFL).txt", include_str!("../assets/fonts/Geist-OFL.txt")),
    ("Geist Mono (OFL).txt", include_str!("../assets/fonts/GeistMono-OFL.txt")),
    ("Bricolage Grotesque (OFL).txt", include_str!("../assets/fonts/BricolageGrotesque-OFL.txt")),
    ("Newsreader (OFL).txt", include_str!("../assets/fonts/Newsreader-OFL.txt")),
    ("DotGothic16 (OFL).txt", include_str!("../assets/fonts/DotGothic16-OFL.txt")),
    ("Rajdhani (OFL).txt", include_str!("../assets/fonts/Rajdhani-OFL.txt")),
    ("Audiowide (OFL).txt", include_str!("../assets/fonts/Audiowide-OFL.txt")),
];

/// What versions up to 0.3.3 called Ongaku's own licence.
pub const OLD: &str = "Ongaku (MIT).txt";

/// Writes them all into `dir`.
pub fn write(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    for (name, text) in LICENCES {
        std::fs::write(dir.join(name), text)?;
    }
    let _ = std::fs::remove_file(dir.join(OLD));
    Ok(())
}
