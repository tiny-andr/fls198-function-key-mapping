//! SHA-256 over a byte slice, via Windows CNG (bcrypt.dll). No third-party crates.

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

/// Hashes `data` with SHA-256 and returns the raw 32-byte digest.
pub fn sha256(data: &[u8]) -> Option<[u8; DIGEST_LEN]> {
    unsafe {
        let alg_name = wide("SHA256");
        let mut alg = BcryptAlgHandle(std::ptr::null_mut());
        if BCryptOpenAlgorithmProvider(&mut alg, alg_name.as_ptr(), std::ptr::null(), 0) != 0 {
            return None;
        }
        let prop = wide("ObjectLength");
        let mut obj_len: u32 = 0;
        let mut got: u32 = 0;
        let mut status = BCryptGetProperty(
            alg.0,
            prop.as_ptr(),
            &mut obj_len as *mut u32 as *mut u8,
            4,
            &mut got,
            0,
        );
        if status != 0 {
            BCryptCloseAlgorithmProvider(alg, 0);
            return None;
        }
        let mut obj = vec![0u8; obj_len as usize];
        let mut hash = BcryptHashHandle(std::ptr::null_mut());
        status = BCryptCreateHash(alg, &mut hash, obj.as_mut_ptr(), obj_len, std::ptr::null_mut(), 0, 0);
        if status != 0 {
            BCryptCloseAlgorithmProvider(alg, 0);
            return None;
        }
        let mut buf = data.to_vec();
        let mut ok = BCryptHashData(hash, buf.as_mut_ptr(), buf.len() as u32, 0) == 0;
        let mut digest = [0u8; DIGEST_LEN];
        if ok {
            ok = BCryptFinishHash(hash, digest.as_mut_ptr(), DIGEST_LEN as u32, 0) == 0;
        }
        BCryptDestroyHash(hash);
        BCryptCloseAlgorithmProvider(alg, 0);
        if ok {
            Some(digest)
        } else {
            None
        }
    }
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