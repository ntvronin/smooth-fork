//! Small secrets in a file that only this user of this PC can read back.
use std::path::Path;
use windows::core::*;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::*;

fn turn(data: &[u8], hide: bool) -> Result<Vec<u8>> {
    let from = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut to = CRYPT_INTEGER_BLOB::default();
    // SAFETY: `from` is only read and outlives the call; Windows allocates `to`, which is copied before it is freed.
    unsafe {
        if hide {
            CryptProtectData(&from, w!("Smooth"), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to)?;
        } else {
            CryptUnprotectData(&from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to)?;
        }
        let v = std::slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(to.pbData as _)));
        Ok(v)
    }
}

pub fn save(file: &Path, secret: &str) -> bool {
    turn(secret.as_bytes(), true).is_ok_and(|b| smooth_core::store::write_atomic(file, &b).is_ok())
}
pub fn load(file: &Path) -> Option<String> {
    String::from_utf8(turn(&std::fs::read(file).ok()?, false).ok()?).ok().filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_secret_comes_back_and_is_not_in_the_file() {
        let f = std::env::temp_dir().join(format!("smooth-secret-{}", std::process::id()));
        assert!(save(&f, "tpt_abcdefghijkl"));
        let raw = std::fs::read(&f).unwrap();
        assert!(!raw.windows(8).any(|w| w == b"abcdefgh"));
        assert_eq!(load(&f).as_deref(), Some("tpt_abcdefghijkl"));
        std::fs::write(&f, "not a secret").unwrap();
        assert_eq!(load(&f), None);
        let _ = std::fs::remove_file(&f);
        assert_eq!(load(&f), None);
    }
}
