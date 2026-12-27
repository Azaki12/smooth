//! Signatures of releases: ECDSA with P-256 and SHA-256, as Windows does it.
use std::io::{Error, Result};
use windows::core::PCWSTR;
use windows::Win32::Security::Cryptography::*;

/// The public half: both coordinates of the point.
pub type Public = [u8; 64];
/// Both halves.
pub type Private = [u8; 96];

struct Key(BCRYPT_KEY_HANDLE);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            let _ = BCryptDestroyKey(self.0);
        }
    }
}
const HEAD: usize = 8;
fn import(kind: PCWSTR, magic: u32, key: &[u8]) -> Result<Key> {
    let blob = [&magic.to_le_bytes()[..], &32u32.to_le_bytes(), key].concat();
    let mut h = BCRYPT_KEY_HANDLE::default();
    unsafe { BCryptImportKeyPair(BCRYPT_ECDSA_P256_ALG_HANDLE, None, kind, &mut h, &blob, 0) }.ok()?;
    Ok(Key(h))
}
fn hash(text: &str) -> Result<[u8; 32]> {
    let mut sum = [0; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, text.as_bytes(), &mut sum) }.ok()?;
    Ok(sum)
}

/// Whether whoever has the other half of this key has signed this text.
pub fn verify(key: &Public, text: &str, signature: &[u8; 64]) -> bool {
    let Ok(k) = import(BCRYPT_ECCPUBLIC_BLOB, BCRYPT_ECDSA_PUBLIC_P256_MAGIC, key) else { return false };
    hash(text).is_ok_and(|h| unsafe { BCryptVerifySignature(k.0, None, &h, signature, BCRYPT_FLAGS(0)) }.is_ok())
}
pub fn sign(key: &Private, text: &str) -> Result<[u8; 64]> {
    let k = import(BCRYPT_ECCPRIVATE_BLOB, BCRYPT_ECDSA_PRIVATE_P256_MAGIC, key)?;
    let (mut out, mut n) = ([0; 64], 0);
    unsafe { BCryptSignHash(k.0, None, &hash(text)?, Some(&mut out), &mut n, BCRYPT_FLAGS(0)) }.ok()?;
    Ok(out)
}
pub fn new_key() -> Result<Private> {
    unsafe {
        let mut h = BCRYPT_KEY_HANDLE::default();
        BCryptGenerateKeyPair(BCRYPT_ECDSA_P256_ALG_HANDLE, &mut h, 256, 0).ok()?;
        let k = Key(h);
        BCryptFinalizeKeyPair(k.0, 0).ok()?;
        let (mut b, mut n) = ([0; HEAD + 96], 0);
        BCryptExportKey(k.0, None, BCRYPT_ECCPRIVATE_BLOB, Some(&mut b), &mut n, 0).ok()?;
        b[HEAD..].try_into().map_err(Error::other)
    }
}
pub fn public(key: &Private) -> Public {
    std::array::from_fn(|i| key[i])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_right_key_and_the_right_text_fit() {
        let (a, b) = (new_key().unwrap(), new_key().unwrap());
        let s = sign(&a, "Smooth 1.2.3").unwrap();
        assert!(verify(&public(&a), "Smooth 1.2.3", &s));
        assert!(!verify(&public(&a), "Smooth 1.2.4", &s) && !verify(&public(&b), "Smooth 1.2.3", &s));
        let mut bent = s;
        bent[40] ^= 1;
        assert!(!verify(&public(&a), "Smooth 1.2.3", &bent));
        // Not even a key, and an empty signature.
        assert!(!verify(&[7; 64], "Smooth 1.2.3", &s) && !verify(&public(&a), "Smooth 1.2.3", &[0; 64]));
    }
    #[test]
    fn it_understands_others() {
        // RFC 6979, A.2.5: P-256 with SHA-256, message "sample".
        let hex = |s: &str| smooth_core::release::unhex::<64>(s).unwrap();
        let key = hex("60fed4ba255a9d31c961eb74c6356d68c049b8923b61fa6ce669622e60f29fb67903fe1008b8bc99a41ae9e95628bc64f2f1b20c2d7e9f5177a3c294d4462299");
        let s = hex("efd48b2aacb6a8fd1140dd9cd45e81d69d2c877b56aaf991c34d0ea84eaf3716f7cb1c942d657c41d436c7a1b6e29f65f3e900dbb9aff4064dc4ab2f843acda8");
        assert!(verify(&key, "sample", &s) && !verify(&key, "test", &s));
    }
}
