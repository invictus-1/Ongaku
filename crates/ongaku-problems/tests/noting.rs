//! The log as Ongaku uses it, in a program of its own: there is one log per program.

use ongaku_problems::*;

/// A crash in somebody else's code: the standard library names itself as the place.
fn others_crash() {
    // Cut in the middle of a letter.
    String::from("秘密").truncate(1);
}

#[test]
fn what_gets_in_and_what_doesnt() {
    let dir = std::env::temp_dir().join(format!("ongaku-noting-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let file = dir.join("Problems").join("problems.txt");
    assert_eq!(keeper(), Keeper::Nobody);
    note(Problem::Sound, Detail::None);
    assert!(!start(&dir));
    assert_eq!(keeper(), Keeper::Here);
    assert!(list().is_empty() && !file.exists());

    // Expected, and not in a file of ours (this one is in `tests`): nobody's business.
    assert!(caught(|| panic!("Hana Kurose - Yoru.flac")).is_err());
    assert!(caught(|| caught(|| panic!("Hana")).is_err() && caught(others_crash).is_err()).unwrap());
    assert!(list().is_empty());
    // Not expected: noted once, without the words.
    for _ in 0..3 {
        let _ = std::thread::spawn(|| panic!("Hana Kurose - Yoru.flac")).join();
    }
    let crashes = || list().iter().filter(|p| p.code == Problem::Crash as u16).map(|p| p.times).sum::<u32>();
    assert_eq!(crashes(), 1);
    assert_eq!(list()[0].spot, "other-code 0");

    // The same again says nothing new, with another number it does.
    for n in [5, 5, 112, 5] {
        note(Problem::SettingsSave, Detail::System(n));
    }
    let saves: Vec<_> = list().into_iter().filter(|p| p.code == Problem::SettingsSave as u16).map(|p| (p.detail, p.times)).collect();
    assert_eq!(saves, [("Windows error 112".to_string(), 1), ("Windows error 5".to_string(), 1)]);

    // The library's own words never get in.
    database(0x20a, r"os_win.c:47851: (112) winWrite(C:\Users\Hanako\library.db) - The disk is full");
    database(11, "database corruption at line 73123 of [Hanako]");
    for quiet in [0, 1, 5, 6, 17, 19, 27, 283, 284] {
        database(quiet, "SELECT * FROM tracks WHERE path = 'Hana'");
    }
    let of_library: Vec<_> = list().into_iter().filter(|p| (10..20).contains(&p.code)).map(|p| (p.code, p.detail)).collect();
    assert_eq!(of_library, [(11, String::new()), (13, "Windows error 112".to_string())]);

    let text = std::fs::read_to_string(&file).unwrap() + &report();
    for secret in ["Hana", "Kurose", "flac", "SELECT", "秘密", "Users", "library.db"] {
        assert!(!text.contains(secret), "{secret} in:\n{text}");
    }
    // Emptied, the same problem is news again.
    assert!(clear() && list().is_empty());
    note(Problem::LibraryFull, Detail::None);
    assert_eq!(list().len(), 1);
    let _ = std::thread::spawn(|| panic!("Hana")).join();
    assert_eq!(crashes(), 1);
    finish();
    assert!(!dir.join("Problems").join("open.txt").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}
