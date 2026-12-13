//! Notes a crash whose place would say what someone listens to. The list takes an entry's place from
//! whoever calls it, and this file is in neither `FILES` nor `SOURCES` on purpose: its entries look like
//! those from other people's code.

pub fn crash() {
    crate::problems::note(crate::Problem::Crash, crate::Detail::None);
}
