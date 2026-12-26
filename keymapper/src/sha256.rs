//! SHA-256 via Windows CNG (bcrypt.dll). No third-party crates.
//! Supports both one-shot buffers and incremental hashing of streamed chunks/files.

use std::ffi::c_void;

#[repr(C)]
#[derive(Clone, Copy)]
struct BcryptAlgHandle(*mut c_void);
#[repr(C)]
#[derive(Clone, Copy)]
struct BcryptHashHandle(*mut c_void);

#[link(name = "bcrypt")]
extern "system" {
    fn BCryptOpenAlgorithmProvider(handle: *mut BcryptAlgHandle, alg: *const u16, imp: *const u16, flags: u32) -> i32;
    fn BCryptGetProperty(obj: *mut c_void, name: *const u16, out: *mut u8, len: u32, result: *mut u32, flags: u32) -> i32;
    fn BCryptCreateHash(alg: BcryptAlgHandle, out: *mut BcryptHashHandle, obj: *mut u8, objlen: u32, secret: *mut u8, secretlen: u32, flags: u32) -> i32;
    fn BCryptHashData(hash: BcryptHashHandle, data: *mut u8, len: u32, flags: u32) -> i32;
    fn BCryptFinishHash(hash: BcryptHashHandle, out: *mut u8, len: u32, flags: u32) -> i32;
    fn BCryptDestroyHash(hash: BcryptHashHandle) -> i32;
    fn BCryptCloseAlgorithmProvider(alg: BcryptAlgHandle, flags: u32) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub const DIGEST_LEN: usize = 32;

/// Incremental SHA-256 state. Callers can feed download chunks or file reads
/// without ever holding the whole payload in memory.
pub struct Sha256 {
    alg: BcryptAlgHandle,
    hash: BcryptHashHandle,
    /// CNG requires caller-owned hash object storage; it must outlive `hash`.
    _obj: Vec<u8>,
}

impl Sha256 {
    pub fn new() -> Option<Self> {
        unsafe {
            let alg_name = wide("SHA256");
            let mut alg = BcryptAlgHandle(std::ptr::null_mut());
            if BCryptOpenAlgorithmProvider(&mut alg, alg_name.as_ptr(), std::ptr::null(), 0) != 0 {
                return None;
            }
            let prop = wide("ObjectLength");
            let mut obj_len: u32 = 0;
            let mut got: u32 = 0;
            if BCryptGetProperty(alg.0, prop.as_ptr(), &mut obj_len as *mut u32 as *mut u8, 4, &mut got, 0) != 0 {
                BCryptCloseAlgorithmProvider(alg, 0);
                return None;
            }
            let mut obj = vec![0u8; obj_len as usize];
            let mut hash = BcryptHashHandle(std::ptr::null_mut());
            if BCryptCreateHash(alg, &mut hash, obj.as_mut_ptr(), obj_len, std::ptr::null_mut(), 0, 0) != 0 {
                BCryptCloseAlgorithmProvider(alg, 0);
                return None;
            }
            Some(Sha256 { alg, hash, _obj: obj })
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        while !data.is_empty() {
            let take = data.len().min(u32::MAX as usize);
            let status = unsafe { BCryptHashData(self.hash, data.as_ptr() as *mut u8, take as u32, 0) };
            // BCryptHashData has no failure mode for an initialized SHA-256 state.
            debug_assert_eq!(status, 0);
            data = &data[take..];
        }
    }

    pub fn finish(self) -> Option<[u8; DIGEST_LEN]> {
        let mut digest = [0u8; DIGEST_LEN];
        let ok = unsafe { BCryptFinishHash(self.hash, digest.as_mut_ptr(), DIGEST_LEN as u32, 0) == 0 };
        if ok {
            Some(digest)
        } else {
            None
        }
    }
}

impl Drop for Sha256 {
    fn drop(&mut self) {
        unsafe {
            if !self.hash.0.is_null() {
                BCryptDestroyHash(self.hash);
                self.hash.0 = std::ptr::null_mut();
            }
            if !self.alg.0.is_null() {
                BCryptCloseAlgorithmProvider(self.alg, 0);
                self.alg.0 = std::ptr::null_mut();
            }
        }
    }
}

/// Hashes `data` with SHA-256 and returns the raw 32-byte digest.
#[cfg(test)]
pub fn sha256(data: &[u8]) -> Option<[u8; DIGEST_LEN]> {
    let mut h = Sha256::new()?;
    h.update(data);
    h.finish()
}

pub fn to_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{:02x}", b));
    }
    s
}

/// Compares a lowercase hex digest against an expected hex string, case-insensitively.
pub fn hex_eq(actual: &[u8], expected: &str) -> bool {
    let want = expected.trim();
    if want.len() != DIGEST_LEN * 2 {
        return false;
    }
    if !want.bytes().all(|c| c.is_ascii_hexdigit()) {
        return false;
    }
    to_hex(actual).eq_ignore_ascii_case(want)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incremental_matches_oneshot() {
        let data: Vec<u8> = (0u32..10_000).map(|i| (i.wrapping_mul(31) & 0xff) as u8).collect();
        let one = sha256(&data).unwrap();
        let mut h = Sha256::new().unwrap();
        for chunk in data.chunks(97) {
            h.update(chunk);
        }
        h.update(&[]);
        assert_eq!(to_hex(&h.finish().unwrap()), to_hex(&one));
    }

    #[test]
    fn empty_vector() {
        assert_eq!(
            to_hex(&sha256(b"").unwrap()),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }
}
