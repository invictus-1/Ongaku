//! Months, days of the week and dates as each language writes them.

use super::{Lang, lang};

/// January first. A name that stands alone, and the short one.
const MONTHS: [(Lang, [&str; 12], [&str; 12]); 4] = [
    (
        Lang::En,
        ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
        ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
    ),
    (
        Lang::De,
        ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"],
        ["Jan.", "Feb.", "März", "Apr.", "Mai", "Juni", "Juli", "Aug.", "Sep.", "Okt.", "Nov.", "Dez."],
    ),
    (
        Lang::Es,
        ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"],
        ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic"],
    ),
    (
        Lang::Ru,
        ["январь", "февраль", "март", "апрель", "май", "июнь", "июль", "август", "сентябрь", "октябрь", "ноябрь", "декабрь"],
        ["янв.", "февр.", "март", "апр.", "май", "июнь", "июль", "авг.", "сент.", "окт.", "нояб.", "дек."],
    ),
];
/// Russian says "4 of December": the names as they stand in a date.
const RU_IN_DATE: [&str; 12] = ["января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября", "ноября", "декабря"];
const RU_IN_DATE_SHORT: [&str; 12] = ["янв.", "февр.", "марта", "апр.", "мая", "июня", "июля", "авг.", "сент.", "окт.", "нояб.", "дек."];

/// Sunday first.
const DAYS: [(Lang, [&str; 7], [&str; 7]); 7] = [
    (Lang::En, ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"], ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]),
    (Lang::De, ["Sonntag", "Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag"], ["So", "Mo", "Di", "Mi", "Do", "Fr", "Sa"]),
    (Lang::Es, ["domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado"], ["dom", "lun", "mar", "mié", "jue", "vie", "sáb"]),
    (Lang::Ru, ["воскресенье", "понедельник", "вторник", "среда", "четверг", "пятница", "суббота"], ["вс", "пн", "вт", "ср", "чт", "пт", "сб"]),
    (Lang::Zh, ["星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六"], ["周日", "周一", "周二", "周三", "周四", "周五", "周六"]),
    (Lang::Ja, ["日曜日", "月曜日", "火曜日", "水曜日", "木曜日", "金曜日", "土曜日"], ["日", "月", "火", "水", "木", "金", "土"]),
    (Lang::Ko, ["일요일", "월요일", "화요일", "수요일", "목요일", "금요일", "토요일"], ["일", "월", "화", "수", "목", "금", "토"]),
];

fn names(m: usize, short: bool) -> String {
    let l = lang();
    match l {
        Lang::Zh | Lang::Ja => format!("{}月", m + 1),
        Lang::Ko => format!("{}월", m + 1),
        _ => {
            let row = MONTHS.iter().find(|r| r.0 == l).unwrap_or(&MONTHS[0]);
            (if short { row.2 } else { row.1 })[m % 12].to_string()
        }
    }
}

/// "December", from 0 for January.
pub fn month(m: usize) -> String {
    names(m, false)
}

/// "Dec".
pub fn month_short(m: usize) -> String {
    names(m, true)
}

fn days() -> &'static (Lang, [&'static str; 7], [&'static str; 7]) {
    DAYS.iter().find(|r| r.0 == lang()).unwrap_or(&DAYS[0])
}

/// "Friday", from 0 for Sunday.
pub fn weekday(d: usize) -> &'static str {
    days().1[d % 7]
}

/// "Fri".
pub fn weekday_short(d: usize) -> &'static str {
    days().2[d % 7]
}

/// "4 Dec 2026", the month from 0.
pub fn date(y: &str, m: usize, d: u32) -> String {
    match lang() {
        Lang::De => format!("{d}. {} {y}", month_short(m)),
        Lang::Ru => format!("{d} {} {y}", RU_IN_DATE_SHORT[m % 12]),
        Lang::Zh | Lang::Ja => format!("{y}年{}月{d}日", m + 1),
        Lang::Ko => format!("{y}년 {}월 {d}일", m + 1),
        _ => format!("{d} {} {y}", month_short(m)),
    }
}

/// "12 December 2026", the month from 0.
pub fn date_long(y: i64, m: usize, d: i64) -> String {
    match lang() {
        Lang::De => format!("{d}. {} {y}", month(m)),
        Lang::Es => format!("{d} de {} de {y}", month(m)),
        Lang::Ru => format!("{d} {} {y}\u{a0}г.", RU_IN_DATE[m % 12]),
        Lang::Zh | Lang::Ja => format!("{y}年{}月{d}日", m + 1),
        Lang::Ko => format!("{y}년 {}월 {d}일", m + 1),
        _ => format!("{d} {} {y}", month(m)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::set;

    #[test]
    fn dates_look_like_the_language() {
        let want = [
            (Lang::En, "4 Dec 2026", "4 December 2026", "Mar", "Friday", "Fri"),
            (Lang::De, "4. Dez. 2026", "4. Dezember 2026", "März", "Freitag", "Fr"),
            (Lang::Es, "4 dic 2026", "4 de diciembre de 2026", "mar", "viernes", "vie"),
            (Lang::Ru, "4 дек. 2026", "4 декабря 2026\u{a0}г.", "март", "пятница", "пт"),
            (Lang::Zh, "2026年12月4日", "2026年12月4日", "3月", "星期五", "周五"),
            (Lang::Ja, "2026年12月4日", "2026年12月4日", "3月", "金曜日", "金"),
            (Lang::Ko, "2026년 12월 4일", "2026년 12월 4일", "3월", "금요일", "금"),
        ];
        for (l, short, long, mar, fri, f) in want {
            set(l);
            assert_eq!((date("2026", 11, 4).as_str(), date_long(2026, 11, 4).as_str()), (short, long));
            assert_eq!((month_short(2).as_str(), weekday(5), weekday_short(5)), (mar, fri, f));
        }
    }
}
