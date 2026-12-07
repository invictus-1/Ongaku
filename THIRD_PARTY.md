# Third-party components

Ongaku's own code, pictures and text are under the GPLv3 with additional terms (see `LICENSE` and `ADDITIONAL-TERMS.md`). Built into it:

| Component | Where | Licence |
| --- | --- | --- |
| **Fonts**: Geist, Geist Mono, Bricolage Grotesque, Newsreader, DotGothic16, Rajdhani, Audiowide | `crates/ongaku-app/assets/fonts` | SIL Open Font License 1.1, each beside its font |
| **SQLite** | inside `Ongaku.exe` (through rusqlite) | public domain |
| **libopus** (Xiph.Org, Skype, Octasic and others) | inside `Ongaku.exe` (through symphonia-adapter-libopus) | BSD-3-Clause |
| **Symphonia** audio decoders | inside `Ongaku.exe` | MPL-2.0. Source code: [github.com/pdeljanov/Symphonia](https://github.com/pdeljanov/Symphonia) |
| All other Rust libraries | inside `Ongaku.exe` and the installer | listed with their licences in `crates/ongaku-app/assets/rust-libraries.txt` |

Where Ongaku is installed, all the licences are in its `licenses` folder. The portable exe writes them out from Settings › Updates › Open licences.
