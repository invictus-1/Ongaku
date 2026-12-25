//! What can go wrong in Ongaku: a number that never changes, where it was, what happened, what to try.
//! These words are all the problem log ever says (see `problems.rs`).
//!
//! Not in here on purpose: which file wouldn't play and why, lyrics that weren't found, playlists that
//! couldn't be imported, and anything else that says what someone listens to or with what.

pub const APP: &str = "Ongaku";

/// The app's own source files, the only names an entry may give as its place. A test compares them
/// with the folders in `SOURCES`. Those in `TELLING` never get that far.
#[rustfmt::skip]
pub const FILES: &[&str] = &[
    "app.rs", "art.rs", "backups.rs", "books.rs", "chapters.rs", "cozy.rs", "deck.rs", "dlls.rs", "dsp.rs", "icons.rs", "illustrated.rs", "import.rs", "importer.rs",
    "keys.rs", "lib.rs", "library.rs", "licences.rs", "lists.rs", "lyrics.rs", "main.rs", "mini.rs", "motion.rs", "moved.rs", "net.rs",
    "output.rs", "perf.rs", "player.rs", "prefs.rs", "problem_list.rs", "problem_page.rs", "problems.rs", "problems_test.rs",
    "sampler.rs", "scene.rs", "settings.rs", "shell.rs", "single.rs", "smart.rs", "source.rs", "stats.rs", "store.rs",
    "stretch.rs", "taskbar.rs", "theme.rs", "titlebar.rs", "ui.rs", "update.rs", "updates.rs", "views.rs", "viz.rs", "voice_test.rs",
    "watch.rs", "wrapped.rs",
];
#[cfg(test)]
pub const SOURCES: &[&str] = &["src", "../ongaku-app/src", "../ongaku-engine/src"];

/// Source files whose name says what someone has or does: audiobooks, lyrics, playlists of another
/// player. A crash in one is noted without its place.
#[rustfmt::skip]
pub const TELLING: &[&str] = &[
    "books.rs", "chapters.rs", "import.rs", "importer.rs", "lyrics.rs", "smart.rs", "stats.rs", "wrapped.rs",
];

#[rustfmt::skip]
problems! {
    Crash = 1, "Inside Ongaku", "Something failed that shouldn't have.", "If it keeps happening, copy the report below and send it to whoever helps you with Ongaku.";
    ClosedUnexpectedly = 2, "The last time Ongaku was open", "It ended without closing. It crashed, or it was ended from outside, in Task Manager for example.", "If it keeps happening, look for other entries around the same time.";
    // `problems_test.rs` wants this name in every app.
    Page = 3, "Ongaku's window", "It couldn't be shown. Most often that's the graphics driver.", "Install the driver from the maker of the graphics card.";

    LibraryOpen = 10, "Opening the library", "It couldn't be opened, so nothing new was kept that time.", "Close Ongaku and open it again. Check that the disk isn't full.";
    LibraryDamaged = 11, "Ongaku's library", "Its file is damaged, or its backup is.", "Close Ongaku and open it again. If likes or playlists are missing, ask whoever helps you with Ongaku before you change anything.";
    LibraryReplaced = 12, "Opening the library", "It was damaged. The last daily backup took its place, or a new one if there was none.", "If it happens again, check the disk.";
    LibraryAccess = 13, "Ongaku's library", "Windows couldn't read or write its file.", "Check that the disk isn't full. An antivirus or a backup program may have been using the file.";
    LibraryFull = 14, "Saving to the library", "The disk is full.", "Make some room.";
    LibraryRead = 15, "Going through the library", "It stopped partway, so some of it may be missing or out of date.", "Close Ongaku and open it again.";
    LibraryBackup = 16, "The library's daily backup", "It couldn't be made.", "Check that the disk isn't full.";
    LibraryGone = 17, "Opening the library", "Its file was gone or had been emptied. The last daily backup took its place, or a new one if that couldn't be used.", "An antivirus or a cleaning program may have taken it. If likes or playlists are missing, ask whoever helps you with Ongaku before you change anything.";
    LibraryLess = 18, "Opening the library", "It held less than its last backup, so that backup was kept under another name.", "If likes or playlists are missing, ask whoever helps you with Ongaku before you change anything.";

    SettingsRead = 20, "Reading your settings", "They couldn't be read, or not all of them, so Ongaku used its own for the rest.", "Look at the Settings page.";
    SettingsSave = 21, "Saving your settings", "They couldn't be saved.", "Check that the disk isn't full.";

    Sound = 30, "Playing sound", "Windows' sound output couldn't be used.", "Check the output under Settings, Playback, and whether another program has the device for itself.";

    UpdateCheck = 40, "Looking for updates", "GitHub couldn't be reached, or didn't answer properly.", "Check the internet connection, or try again later.";
    UpdateDownload = 41, "Updating Ongaku", "The download stopped before it was complete.", "Check the internet connection and try again.";
    UpdateDamaged = 42, "Updating Ongaku", "The download arrived damaged, or was changed or taken away afterwards, so it wasn't used.", "Try again. An antivirus may have taken it.";
    UpdateUnsafe = 43, "Updating Ongaku", "The update couldn't be proven to be ours, so it wasn't used.", "Try again later. If it stays, download Ongaku from its GitHub page.";
    UpdateSave = 44, "Updating Ongaku", "The update couldn't be saved or put in place.", "Check that the disk isn't full, or run Ongaku Setup from its GitHub page.";
    UpdateStart = 45, "Updating Ongaku", "The new version couldn't be started.", "An antivirus may have stopped it. Open Ongaku from the Start menu.";

    Write = 50, "Making a file", "Windows couldn't write it.", "Check that the disk isn't full, and that you may write to that folder.";
    Shell = 51, "Opening a folder or a page", "File Explorer couldn't be started.", "Restart the PC.";
}
