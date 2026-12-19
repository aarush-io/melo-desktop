//! Secrets kept on disk, encrypted with ChaCha20-Poly1305. The key lives in the system's
//! keychain, or, where there is none, in a file only this user can read.

use std::path::{Path, PathBuf};

use chacha20poly1305::aead::{Aead, KeyInit, OsRng};
use chacha20poly1305::{AeadCore, ChaCha20Poly1305, Key, Nonce};
use tracing::warn;

const KEYCHAIN_SERVICE: &str = "Melo Desktop";

/// One encrypted secret.
pub struct SecretStore {
    pub file: PathBuf,
    /// Holds the key where there is no keychain.
    pub key_file: PathBuf,
    /// The key's name in the keychain.
    pub keychain_entry: &'static str,
    /// Marks the file's format.
    pub magic: &'static [u8],
}

impl SecretStore {
    pub fn load(&self) -> Option<Vec<u8>> {
        let bytes = std::fs::read(&self.file).ok()?;
        let key = self.key(false)?;
        decrypt(&key, self.magic, &bytes)
    }

    pub fn save(&self, plain: &[u8]) -> std::io::Result<()> {
        let key = self
            .key(true)
            .ok_or_else(|| std::io::Error::other("no key to protect it with"))?;
        let bytes = encrypt(&key, self.magic, plain)
            .ok_or_else(|| std::io::Error::other("it could not be encrypted"))?;
        if let Some(dir) = self.file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        write_private(&self.file, &bytes)
    }

    pub fn clear(&self) {
        let _ = std::fs::remove_file(&self.file);
        let _ = std::fs::remove_file(&self.key_file);
        if let Ok(entry) = keyring::Entry::new(KEYCHAIN_SERVICE, self.keychain_entry) {
            let _ = entry.delete_credential();
        }
    }

    /// The encryption key: from the keychain, or the key file where there is no keychain.
    /// `create` makes one when there is none yet.
    fn key(&self, create: bool) -> Option<[u8; 32]> {
        match keyring::Entry::new(KEYCHAIN_SERVICE, self.keychain_entry) {
            Ok(entry) => match entry.get_password() {
                Ok(hex) => return from_hex(&hex),
                Err(keyring::Error::NoEntry) if create => {
                    let key = new_key();
                    if entry.set_password(&to_hex(&key)).is_ok() {
                        return Some(key);
                    }
                }
                Err(keyring::Error::NoEntry) => {}
                Err(e) => warn!(error = %e, "the system keychain is unavailable"),
            },
            Err(e) => warn!(error = %e, "the system keychain is unavailable"),
        }
        if let Some(key) = std::fs::read_to_string(&self.key_file)
            .ok()
            .and_then(|hex| from_hex(hex.trim()))
        {
            return Some(key);
        }
        if !create {
            return None;
        }
        let key = new_key();
        if let Some(dir) = self.key_file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        write_private(&self.key_file, to_hex(&key).as_bytes()).ok()?;
        Some(key)
    }
}

fn new_key() -> [u8; 32] {
    ChaCha20Poly1305::generate_key(&mut OsRng).into()
}

fn encrypt(key: &[u8; 32], magic: &[u8], plain: &[u8]) -> Option<Vec<u8>> {
    let cipher = ChaCha20Poly1305::new(Key::from_slice(key));
    let nonce = ChaCha20Poly1305::generate_nonce(&mut OsRng);
    let sealed = cipher.encrypt(&nonce, plain).ok()?;
    let mut out = magic.to_vec();
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&sealed);
    Some(out)
}

fn decrypt(key: &[u8; 32], magic: &[u8], bytes: &[u8]) -> Option<Vec<u8>> {
    let rest = bytes.strip_prefix(magic)?;
    if rest.len() < 12 {
        return None;
    }
    let (nonce, sealed) = rest.split_at(12);
    ChaCha20Poly1305::new(Key::from_slice(key))
        .decrypt(Nonce::from_slice(nonce), sealed)
        .ok()
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn from_hex(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

/// Writes a file only this user can read.
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&tmp)?;
        std::io::Write::write_all(&mut file, bytes)?;
        file.sync_all()?;
    }
    std::fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAGIC: &[u8] = b"MELOYT1";

    #[test]
    fn sealed_secrets_open_only_with_their_key() {
        let key = new_key();
        let sealed = encrypt(&key, MAGIC, b"cookies").unwrap();
        assert!(sealed.starts_with(MAGIC));
        assert!(!sealed.windows(7).any(|w| w == b"cookies"));
        assert_eq!(decrypt(&key, MAGIC, &sealed).unwrap(), b"cookies");
        assert!(decrypt(&new_key(), MAGIC, &sealed).is_none());
        assert!(decrypt(&key, MAGIC, b"MELOYT1short").is_none());
    }

    #[test]
    fn keys_round_trip_through_hex() {
        let key = new_key();
        assert_eq!(from_hex(&to_hex(&key)), Some(key));
        assert_eq!(from_hex("zz"), None);
    }

    #[test]
    fn the_secret_file_is_private() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f");
        write_private(&path, b"x").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0);
        }
    }
}
