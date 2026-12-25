//! Smart playlists: rules that pick songs from the library and keep picking as it changes (new
//! songs, plays, likes). A playlist with rules stores them as JSON beside its name; its songs
//! are never stored.

use ongaku_words::{count, fill, key, tr};
use crate::library::{Library, Track};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Field {
    Title,
    Artist,
    Album,
    AlbumArtist,
    Folder,
    Year,
    Plays,
    Length,
    Added,
    LastPlayed,
    Liked,
    Quality,
}

/// What kind of value a field compares with, which decides its ways of comparing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Text,
    Number,
    Date,
    Flag,
    Choice,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Op {
    Contains,
    NotContains,
    Is,
    IsNot,
    StartsWith,
    AtLeast,
    AtMost,
    InLast,
    NotInLast,
}

/// Quality's values.
pub const QUALITY: [&str; 3] = [key("Lossless"), key("Hi-res"), key("Lossy")];

impl Field {
    pub const ALL: [Field; 12] = [
        Field::Title,
        Field::Artist,
        Field::Album,
        Field::AlbumArtist,
        Field::Folder,
        Field::Year,
        Field::Plays,
        Field::Length,
        Field::Added,
        Field::LastPlayed,
        Field::Liked,
        Field::Quality,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Field::Title => key("Title"),
            Field::Artist => key("Artist"),
            Field::Album => key("Album"),
            Field::AlbumArtist => key("Album artist"),
            Field::Folder => key("Folder"),
            Field::Year => key("Year"),
            Field::Plays => key("Plays"),
            Field::Length => key("Length"),
            Field::Added => key("Added"),
            Field::LastPlayed => key("Last played"),
            Field::Liked => key("Liked"),
            Field::Quality => key("Quality"),
        }
    }

    pub fn kind(self) -> Kind {
        match self {
            Field::Title | Field::Artist | Field::Album | Field::AlbumArtist | Field::Folder => Kind::Text,
            Field::Year | Field::Plays | Field::Length => Kind::Number,
            Field::Added | Field::LastPlayed => Kind::Date,
            Field::Liked => Kind::Flag,
            Field::Quality => Kind::Choice,
        }
    }

    pub fn ops(self) -> &'static [Op] {
        match self.kind() {
            Kind::Text => &[Op::Contains, Op::NotContains, Op::Is, Op::IsNot, Op::StartsWith],
            Kind::Number => &[Op::AtLeast, Op::AtMost, Op::Is, Op::IsNot],
            Kind::Date => &[Op::InLast, Op::NotInLast],
            Kind::Flag | Kind::Choice => &[Op::Is, Op::IsNot],
        }
    }

    /// The word after a number value.
    pub fn unit(self) -> &'static str {
        match self {
            Field::Plays => key("plays"),
            Field::Length => key("min"),
            Field::Added | Field::LastPlayed => key("days"),
            _ => "",
        }
    }

    /// The value a rule starts with when this field is picked.
    pub fn first_value(self) -> &'static str {
        match self {
            Field::Year => "2020",
            Field::Plays => "5",
            Field::Length => "5",
            Field::Added | Field::LastPlayed => "30",
            Field::Quality => QUALITY[0],
            _ => "",
        }
    }
}

impl Op {
    pub fn label(self, field: Field) -> &'static str {
        match (field.kind(), self) {
            (Kind::Flag, Op::Is) => key("yes"),
            (Kind::Flag, _) => key("no"),
            (Kind::Number, Op::AtLeast) => key("at least"),
            (Kind::Number, Op::AtMost) => key("at most"),
            (Kind::Date, Op::InLast) => key("in the last"),
            (Kind::Date, _) => key("not in the last"),
            (_, Op::Contains) => key("contains"),
            (_, Op::NotContains) => key("doesn't contain"),
            (_, Op::Is) => key("is"),
            (_, Op::IsNot) => key("is not"),
            (_, Op::StartsWith) => key("starts with"),
            _ => key("is"),
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Rule {
    pub field: Field,
    pub op: Op,
    pub value: String,
}

impl Rule {
    pub fn new(field: Field) -> Rule {
        Rule { field, op: field.ops()[0], value: field.first_value().into() }
    }

    /// Changes the field, keeping the way of comparing when the new field has it.
    pub fn set_field(&mut self, field: Field) {
        if field.kind() != self.field.kind() {
            self.op = field.ops()[0];
            self.value = field.first_value().into();
        }
        self.field = field;
    }

    /// Whether the rule has what it needs; one that doesn't is left out.
    pub fn ready(&self) -> bool {
        match self.field.kind() {
            Kind::Text => !self.value.trim().is_empty(),
            Kind::Number | Kind::Date => self.value.trim().parse::<f64>().is_ok(),
            Kind::Flag => true,
            Kind::Choice => QUALITY.contains(&self.value.as_str()),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Sort {
    /// Artist, then album, then track number.
    #[default]
    Library,
    MostPlayed,
    LeastPlayed,
    RecentlyAdded,
    RecentlyPlayed,
    Title,
    Newest,
    Random,
}

impl Sort {
    pub const ALL: [Sort; 8] = [Sort::Library, Sort::MostPlayed, Sort::LeastPlayed, Sort::RecentlyAdded, Sort::RecentlyPlayed, Sort::Title, Sort::Newest, Sort::Random];
    pub const LABELS: [&'static str; 8] = [key("Artist and album"), key("Most played"), key("Least played"), key("Recently added"), key("Recently played"), key("Title"), key("Newest first"), key("Random")];

    pub fn label(self) -> &'static str {
        Self::LABELS[Self::ALL.iter().position(|&s| s == self).unwrap_or(0)]
    }
}

/// The limits on offer (0: every song that matches).
pub const LIMITS: [u32; 7] = [0, 10, 25, 50, 100, 250, 500];

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Smart {
    /// Every rule must match (or any one).
    pub all: bool,
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub sort: Sort,
    /// Most songs kept, after sorting (0: no limit).
    #[serde(default)]
    pub limit: u32,
    /// The Random order's shuffle; a new one deals a new mix.
    #[serde(default)]
    pub seed: u64,
}

impl Default for Smart {
    fn default() -> Smart {
        Smart { all: true, rules: vec![Rule::new(Field::Artist)], sort: Sort::Library, limit: 0, seed: 1 }
    }
}

/// What the rules look at beyond the songs themselves.
pub struct Context<'a> {
    pub liked: &'a HashSet<PathBuf>,
    /// Seconds since 1970.
    pub now: i64,
}

/// A rule made ready to test many songs: text folded once, numbers parsed once.
struct Ready {
    field: Field,
    op: Op,
    text: String,
    num: f64,
}

fn fold(s: &str) -> String {
    s.to_lowercase()
}

impl Ready {
    fn test(&self, t: &Track, cx: &Context) -> bool {
        match self.field.kind() {
            Kind::Text => {
                let hay = match self.field {
                    Field::Title => fold(&t.title),
                    Field::Artist => fold(&t.artist),
                    Field::Album => fold(&t.album),
                    Field::AlbumArtist => fold(if t.album_artist.is_empty() { &t.artist } else { &t.album_artist }),
                    _ => t.path.parent().map(|p| fold(&p.to_string_lossy())).unwrap_or_default(),
                };
                match self.op {
                    Op::Contains => hay.contains(&self.text),
                    Op::NotContains => !hay.contains(&self.text),
                    Op::Is => hay == self.text,
                    Op::IsNot => hay != self.text,
                    _ => hay.starts_with(&self.text),
                }
            }
            Kind::Number => {
                // Whole years and plays; lengths to the second.
                let (v, n) = match self.field {
                    Field::Year => match t.year {
                        Some(y) => (y as i64, self.num.round() as i64),
                        // A song without a year matches no year test, not even "is not".
                        None => return false,
                    },
                    Field::Plays => (t.plays as i64, self.num.round() as i64),
                    _ => (t.duration.round() as i64, (self.num * 60.0).round() as i64),
                };
                match self.op {
                    Op::AtLeast => v >= n,
                    Op::AtMost => v <= n,
                    Op::Is => v == n,
                    _ => v != n,
                }
            }
            Kind::Date => {
                let at = if self.field == Field::Added { t.added } else { t.last };
                let within = at > 0 && (cx.now - at) as f64 <= self.num * 86_400.0;
                if self.op == Op::InLast { within } else { !within }
            }
            Kind::Flag => cx.liked.contains(&t.path) == (self.op == Op::Is),
            Kind::Choice => {
                let hires = t.lossless() && (t.bits.unwrap_or(16) > 16 || t.rate.unwrap_or(44_100) > 48_000);
                let has = match self.text.as_str() {
                    "lossless" => t.lossless(),
                    "hi-res" => hires,
                    _ => !t.lossless(),
                };
                has == (self.op == Op::Is)
            }
        }
    }
}

impl Smart {
    /// The library indices of the songs the rules pick, sorted and cut to the limit.
    pub fn pick(&self, lib: &Library, cx: &Context) -> Vec<usize> {
        let ready: Vec<Ready> = self
            .rules
            .iter()
            .filter(|r| r.ready())
            .map(|r| Ready { field: r.field, op: r.op, text: fold(r.value.trim()), num: r.value.trim().parse().unwrap_or(0.0) })
            .collect();
        let tr = &lib.tracks;
        let mut v: Vec<usize> = (0..tr.len())
            .filter(|&i| {
                let t = &tr[i];
                ready.is_empty() || if self.all { ready.iter().all(|r| r.test(t, cx)) } else { ready.iter().any(|r| r.test(t, cx)) }
            })
            .collect();
        // The library's own order first; the sorts below keep it for ties.
        let mut rank = vec![usize::MAX; tr.len()];
        let mut n = 0;
        for a in &lib.albums {
            for &i in &a.tracks {
                if let Some(r) = rank.get_mut(i) {
                    *r = n;
                    n += 1;
                }
            }
        }
        v.sort_by_key(|&i| (rank[i], i));
        use std::cmp::Reverse;
        match self.sort {
            Sort::Library => {}
            Sort::MostPlayed => v.sort_by_key(|&i| Reverse(tr[i].plays)),
            Sort::LeastPlayed => v.sort_by_key(|&i| tr[i].plays),
            Sort::RecentlyAdded => v.sort_by_key(|&i| Reverse(tr[i].added)),
            Sort::RecentlyPlayed => v.sort_by_key(|&i| Reverse(tr[i].last)),
            Sort::Title => v.sort_by_cached_key(|&i| crate::library::sort_name(&tr[i].title)),
            Sort::Newest => v.sort_by_key(|&i| Reverse(tr[i].year.unwrap_or(0))),
            Sort::Random => v.sort_by_cached_key(|&i| mix(self.seed, &tr[i].path)),
        }
        if self.limit > 0 {
            v.truncate(self.limit as usize);
        }
        v
    }

    /// The rules in a sentence: "Plays at least 5 and added in the last 30 days · most played
    /// first · up to 50 songs".
    pub fn describe(&self) -> String {
        let parts: Vec<String> = self
            .rules
            .iter()
            .filter(|r| r.ready())
            .map(Rule::say)
            .collect();
        let mut s = match parts.split_first() {
            None => tr("Every song").to_string(),
            Some((first, more)) => {
                let s = more.iter().fold(first.clone(), |a, b| {
                    // Mid-sentence it goes on in lower case; quoted values keep theirs.
                    let mut c = b.chars();
                    let b = c.next().map(|c| lower(&c.to_string())).unwrap_or_default() + c.as_str();
                    if self.all { fill("{a} and {b}||two rules, one after the other", &[("a", &a), ("b", &b)]) } else { fill("{a} or {b}||two rules, one after the other", &[("a", &a), ("b", &b)]) }
                });
                // "at least 5 plays" may lead.
                let mut c = s.chars();
                c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
            }
        };
        if self.sort != Sort::Library {
            s += &format!(" · {}", lower(tr(self.sort.label())));
        }
        if self.limit > 0 {
            s += &format!(" · {}", count("up to {n} songs", self.limit as u64, &[]));
        }
        s
    }
}

/// As it stands inside a sentence. German keeps its capitals.
fn lower(s: &str) -> String {
    if ongaku_words::lang() == ongaku_words::Lang::De { s.to_string() } else { s.to_lowercase() }
}

impl Rule {
    /// One rule in words.
    fn say(&self) -> String {
        let value = self.value.trim();
        let n = value.parse::<f64>().unwrap_or(0.0).round().max(0.0) as u64;
        let text = |key| fill(key, &[("field", &tr(self.field.label())), ("text", &value)]);
        let year = |key| fill(key, &[("year", &value)]);
        match (self.field.kind(), self.op) {
            (Kind::Text, Op::NotContains) => text(key("{field} doesn't contain “{text}”")),
            (Kind::Text, Op::Is) => text(key("{field} is “{text}”")),
            (Kind::Text, Op::IsNot) => text(key("{field} is not “{text}”")),
            (Kind::Text, Op::StartsWith) => text(key("{field} starts with “{text}”")),
            (Kind::Text, _) => text(key("{field} contains “{text}”")),
            // "at least 5 plays" reads better without the field's name.
            (Kind::Number, op) if self.field == Field::Plays => match op {
                Op::AtLeast => count("at least {n} plays", n, &[]),
                Op::AtMost => count("at most {n} plays", n, &[]),
                Op::Is => count("exactly {n} plays", n, &[]),
                _ => count("not exactly {n} plays", n, &[]),
            },
            (Kind::Number, op) if self.field == Field::Year => match op {
                Op::AtLeast => year(key("Year at least {year}")),
                Op::AtMost => year(key("Year at most {year}")),
                Op::Is => year(key("Year is {year}")),
                _ => year(key("Year is not {year}")),
            },
            (Kind::Number, op) => {
                let min = |key| fill(key, &[("m", &value)]);
                match op {
                    Op::AtLeast => min(key("Length at least {m} min")),
                    Op::AtMost => min(key("Length at most {m} min")),
                    Op::Is => min(key("Length is {m} min")),
                    _ => min(key("Length is not {m} min")),
                }
            }
            (Kind::Date, op) => match (self.field == Field::Added, op == Op::InLast) {
                (true, true) => count("Added in the last {n} days", n, &[]),
                (true, false) => count("Not added in the last {n} days", n, &[]),
                (false, true) => count("Played in the last {n} days", n, &[]),
                (false, false) => count("Not played in the last {n} days", n, &[]),
            },
            (Kind::Flag, op) => (if op == Op::Is { tr("Liked||songs you like") } else { tr("Not liked") }).into(),
            (Kind::Choice, op) => {
                let q = QUALITY.iter().find(|q| **q == self.value).map_or(String::new(), |q| lower(tr(q)));
                if op == Op::Is { fill("Quality is {quality}", &[("quality", &q)]) } else { fill("Quality is not {quality}", &[("quality", &q)]) }
            }
        }
    }
}

/// A stable shuffle key for one song under one seed.
fn mix(seed: u64, path: &std::path::Path) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    for b in path.as_os_str().as_encoded_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h ^ (h >> 29)
}

/// Ready-made playlists for the New smart playlist menu: a name and its rules.
pub fn presets() -> Vec<(&'static str, Smart)> {
    let rule = |field, op, value: &str| Rule { field, op, value: value.into() };
    vec![
        (key("Heavy rotation"), Smart { all: true, rules: vec![rule(Field::Plays, Op::AtLeast, "3")], sort: Sort::MostPlayed, limit: 50, seed: 1 }),
        (key("Recently added"), Smart { all: true, rules: vec![rule(Field::Added, Op::InLast, "30")], sort: Sort::RecentlyAdded, limit: 0, seed: 1 }),
        (
            key("Forgotten favourites"),
            Smart { all: true, rules: vec![rule(Field::Plays, Op::AtLeast, "5"), rule(Field::LastPlayed, Op::NotInLast, "90")], sort: Sort::MostPlayed, limit: 100, seed: 1 },
        ),
        (key("Never played"), Smart { all: true, rules: vec![rule(Field::Plays, Op::Is, "0")], sort: Sort::Random, limit: 100, seed: 1 }),
        (key("Hi-res"), Smart { all: true, rules: vec![rule(Field::Quality, Op::Is, "Hi-res")], sort: Sort::Library, limit: 0, seed: 1 }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{build, BookSpec};
    use std::collections::HashMap;

    fn lib() -> Library {
        let t = |path: &str, title: &str, artist: &str, plays: u32, year: Option<u32>, codec: &'static str, bits: Option<u8>| Track {
            path: PathBuf::from(path),
            title: title.into(),
            artist: artist.into(),
            album: "A".into(),
            number: 1,
            disc: 1,
            duration: 200.0,
            codec,
            bits,
            rate: Some(44_100),
            year,
            plays,
            ..Default::default()
        };
        let mut v = vec![
            t(r"C:\m\Hana\1.flac", "Lanterns", "Hana Kurose", 9, Some(2021), "FLAC", Some(24)),
            t(r"C:\m\Hana\2.flac", "Paper Moon", "Hana Kurose", 2, Some(2019), "FLAC", Some(16)),
            t(r"C:\m\Other\3.mp3", "Night Bus", "Tomo Ishida", 0, None, "MP3", None),
        ];
        v[0].last = 1_000_000;
        v[1].added = 1_000_000 - 86_400 * 3;
        let plays: HashMap<PathBuf, (u32, i64)> = v.iter().map(|t| (t.path.clone(), (t.plays, t.last))).collect();
        build(vec![PathBuf::from(r"C:\m")], v, &plays, &BookSpec::default())
    }

    fn titles(lib: &Library, v: &[usize]) -> Vec<String> {
        v.iter().map(|&i| lib.tracks[i].title.to_string()).collect()
    }

    #[test]
    fn rules_pick_sort_and_limit() {
        let lib = lib();
        let liked: HashSet<PathBuf> = [PathBuf::from(r"C:\m\Other\3.mp3")].into();
        let cx = Context { liked: &liked, now: 1_000_000 };
        let r = |field, op, value: &str| Rule { field, op, value: value.into() };
        let s = |rules, all, sort, limit| Smart { all, rules, sort, limit, seed: 7 };
        // Text folds case; "all" needs every rule, "any" one.
        let hana = s(vec![r(Field::Artist, Op::Contains, "hana")], true, Sort::MostPlayed, 0);
        assert_eq!(titles(&lib, &hana.pick(&lib, &cx)), ["Lanterns", "Paper Moon"]);
        let both = s(vec![r(Field::Artist, Op::Contains, "hana"), r(Field::Plays, Op::AtLeast, "5")], true, Sort::Library, 0);
        assert_eq!(titles(&lib, &both.pick(&lib, &cx)), ["Lanterns"]);
        let either = s(vec![r(Field::Plays, Op::AtLeast, "5"), r(Field::Liked, Op::Is, "")], false, Sort::Title, 0);
        assert_eq!(titles(&lib, &either.pick(&lib, &cx)), ["Lanterns", "Night Bus"]);
        // Dates: played and added within days of now; never played is "not in the last".
        let fresh = s(vec![r(Field::Added, Op::InLast, "7")], true, Sort::Library, 0);
        assert_eq!(titles(&lib, &fresh.pick(&lib, &cx)), ["Paper Moon"]);
        let stale = s(vec![r(Field::LastPlayed, Op::NotInLast, "30")], true, Sort::Library, 0);
        assert_eq!(stale.pick(&lib, &cx).len(), 2);
        // Quality, years (a song with none never matches), the limit, and unfinished rules.
        let hires = s(vec![r(Field::Quality, Op::Is, "Hi-res")], true, Sort::Library, 0);
        assert_eq!(titles(&lib, &hires.pick(&lib, &cx)), ["Lanterns"]);
        let lossy = s(vec![r(Field::Quality, Op::Is, "Lossy")], true, Sort::Library, 0);
        assert_eq!(titles(&lib, &lossy.pick(&lib, &cx)), ["Night Bus"]);
        let old = s(vec![r(Field::Year, Op::AtMost, "2020")], true, Sort::Library, 0);
        assert_eq!(titles(&lib, &old.pick(&lib, &cx)), ["Paper Moon"]);
        let top = s(vec![r(Field::Title, Op::Contains, "  ")], true, Sort::MostPlayed, 1);
        assert_eq!(titles(&lib, &top.pick(&lib, &cx)), ["Lanterns"]);
        // Random is stable for a seed.
        let mixed = s(vec![], true, Sort::Random, 0);
        assert_eq!(mixed.pick(&lib, &cx), mixed.pick(&lib, &cx));
        assert_eq!(mixed.pick(&lib, &cx).len(), 3);
        // Rules survive a trip through JSON, and read as a sentence.
        let json = serde_json::to_string(&both).unwrap();
        assert_eq!(serde_json::from_str::<Smart>(&json).unwrap(), both);
        assert_eq!(both.describe(), "Artist contains “hana” and at least 5 plays");
    }
}
