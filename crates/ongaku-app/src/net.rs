//! HTTPS requests through Windows' own HTTP stack (WinHTTP: the system's certificates and proxy
//! settings, nothing to bundle). Used for lyrics (when turned on) and the update check.

use std::sync::atomic::{AtomicU64, Ordering};

use ongaku_words::{fill, tr};

/// What went wrong, in words for the listener, and Windows' own number for it (0: none).
#[derive(Debug)]
pub struct Failed {
    pub text: String,
    code: i32,
}

impl Failed {
    /// For the problem log. Not for lyrics: what is looked up there is the listener's own business.
    pub fn number(&self) -> ongaku_problems::Detail {
        if self.code == 0 { ongaku_problems::Detail::None } else { ongaku_problems::Detail::System(self.code) }
    }
}

impl From<&str> for Failed {
    fn from(text: &str) -> Failed {
        Failed { text: text.into(), code: 0 }
    }
}

impl From<Failed> for String {
    fn from(f: Failed) -> String {
        f.text
    }
}

/// GETs `url` (https only); returns the status and up to `limit` bytes of body. `progress`
/// counts bytes as they arrive. Redirects are followed.
#[cfg(windows)]
pub fn get(url: &str, limit: usize, progress: Option<&AtomicU64>) -> Result<(u32, Vec<u8>), Failed> {
    use windows::Win32::Networking::WinHttp::*;
    use windows::core::{HSTRING, PCWSTR, w};
    struct Handle(*mut core::ffi::c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    let _ = WinHttpCloseHandle(self.0);
                }
            }
        }
    }
    let rest = url.strip_prefix("https://").ok_or("only https addresses")?;
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let err = |what: &str| {
        let e = std::io::Error::last_os_error();
        Failed { text: format!("{what}: {e}"), code: e.raw_os_error().unwrap_or(0) }
    };
    let failed = |what: &str, e: windows::core::Error| Failed { text: format!("{what}: {}", e.message()), code: e.code().0 };
    let agent = HSTRING::from(format!("Ongaku/{}", env!("CARGO_PKG_VERSION")));
    unsafe {
        let session = Handle(WinHttpOpen(&agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0));
        if session.0.is_null() {
            return Err(err(tr("the connection couldn't be made")));
        }
        let _ = WinHttpSetTimeouts(session.0, 8_000, 8_000, 10_000, 20_000);
        let connect = Handle(WinHttpConnect(session.0, &HSTRING::from(host), INTERNET_DEFAULT_HTTPS_PORT, 0));
        if connect.0.is_null() {
            return Err(err(tr("the connection couldn't be made")));
        }
        let request = Handle(WinHttpOpenRequest(connect.0, w!("GET"), &HSTRING::from(path), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE));
        if request.0.is_null() {
            return Err(err(tr("the connection couldn't be made")));
        }
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(|e| failed(&fill("couldn't reach {host}", &[("host", &host)]), e))?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(|e| failed(&fill("no answer from {host}", &[("host", &host)]), e))?;
        let mut status: u32 = 0;
        let mut len = 4u32;
        WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut status as *mut u32 as *mut _), &mut len, std::ptr::null_mut())
            .map_err(|e| failed(tr("the answer couldn't be read"), e))?;
        let mut body = Vec::new();
        loop {
            let mut avail = 0u32;
            WinHttpQueryDataAvailable(request.0, &mut avail).map_err(|e| failed(tr("the answer couldn't be read"), e))?;
            if avail == 0 {
                break;
            }
            let start = body.len();
            body.resize(start + avail as usize, 0);
            let mut read = 0u32;
            WinHttpReadData(request.0, body[start..].as_mut_ptr() as *mut _, avail, &mut read).map_err(|e| failed(tr("the answer couldn't be read"), e))?;
            body.truncate(start + read as usize);
            if let Some(p) = progress {
                p.store(body.len() as u64, Ordering::Relaxed);
            }
            if body.len() > limit {
                return Err(tr("the answer was longer than expected").into());
            }
        }
        Ok((status, body))
    }
}

#[cfg(not(windows))]
pub fn get(_url: &str, _limit: usize, _progress: Option<&AtomicU64>) -> Result<(u32, Vec<u8>), Failed> {
    Err("not on this system".into())
}

/// Hex SHA-256 of `bytes` (Windows' CNG).
#[cfg(windows)]
pub fn sha256(bytes: &[u8]) -> Option<String> {
    use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
    let mut out = [0u8; 32];
    let status = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, bytes, &mut out) };
    status.is_ok().then(|| out.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(not(windows))]
pub fn sha256(_bytes: &[u8]) -> Option<String> {
    None
}

/// Percent-encodes a query value.
pub fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.trim().bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out += &format!("%{b:02X}"),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn hashes_and_encodes() {
        assert_eq!(super::sha256(b"abc").as_deref(), Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
        assert_eq!(super::encode("Hana Kurose & Co/夜"), "Hana%20Kurose%20%26%20Co%2F%E5%A4%9C");
    }
}
