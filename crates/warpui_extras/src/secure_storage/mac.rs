//! Implementations of the [`SecureStorage`] service for the macOS platform.
//!
//! Two backends are supported:
//!
//! * Default ([`SecureStorage::new`]): store values in the user's macOS
//!   Keychain via the Security framework. This is what shipped, properly
//!   code-signed builds use.
//! * File-only ([`SecureStorage::new_with_fallback`]): store values in
//!   AES-256-GCM encrypted files under a per-app directory and never
//!   touch the macOS Keychain. This is intended for unsigned /
//!   ad-hoc-signed builds (e.g. `warpOSS`) whose code signature changes
//!   between rebuilds, which would otherwise cause the keychain to
//!   prompt the user for access on every launch.
//!
//!   The file-only backend deliberately does not migrate any pre-existing
//!   keychain values: even reading them once would trigger the very
//!   prompt we are trying to avoid. As a result, callers switching from
//!   the keychain backend to this one will need to log back in and
//!   re-enter any user-provided secrets (BYO API keys, etc.).

use std::{
    cell::OnceCell,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

use anyhow::{anyhow, Context};
use rand::RngCore;
use ring::aead;
use security_framework::os::macos::{
    keychain::SecKeychain, keychain_item::SecKeychainItem, passwords::SecKeychainItemPassword,
};

use super::Error;

const ENCRYPTION_KEY_FILENAME: &str = ".fallback-encryption-key";

/// Implementation of the SecureStorage service for macOS. Either uses the
/// macOS Keychain or an encrypted-file store, depending on which
/// constructor was used.
pub struct SecureStorage {
    /// The name of the service under which to store the values.
    service_name: String,

    /// When set, values are stored in encrypted files inside this
    /// directory and the macOS keychain is never accessed.
    file_storage_dir: Option<PathBuf>,

    /// Lazily-initialized encryption key for the file-storage backend.
    encryption_key: OnceCell<Option<aead::LessSafeKey>>,
}

impl SecureStorage {
    /// Creates a new [`SecureStorage`] backed by the macOS keychain.
    pub fn new(service_name: &str) -> Self {
        Self {
            service_name: service_name.to_owned(),
            file_storage_dir: None,
            encryption_key: OnceCell::new(),
        }
    }

    /// Creates a new [`SecureStorage`] backed entirely by encrypted files
    /// in `file_storage_dir`. The macOS keychain is not consulted in any
    /// code path; this avoids the "allow keychain access" prompt that
    /// would otherwise fire on every launch for builds whose code
    /// signature is not stable between rebuilds.
    pub fn new_with_fallback(service_name: &str, file_storage_dir: PathBuf) -> Self {
        Self {
            service_name: service_name.to_owned(),
            file_storage_dir: Some(file_storage_dir),
            encryption_key: OnceCell::new(),
        }
    }
}

// Keychain helpers (only used when `file_storage_dir` is None).
impl SecureStorage {
    fn get_password_item(
        &self,
        key: &str,
    ) -> Result<(SecKeychainItemPassword, SecKeychainItem), Error> {
        let keychain = SecKeychain::default()?;
        keychain
            .find_generic_password(&self.service_name, key)
            .map_err(|_| Error::NotFound)
    }

    fn read_keychain(&self, key: &str) -> Result<String, Error> {
        let (password, _) = self.get_password_item(key)?;
        String::from_utf8(password.as_ref().to_vec())
            .map_err(|err| Error::DecodeError(err.utf8_error()))
    }

    fn write_keychain(&self, key: &str, value: &str) -> Result<(), Error> {
        let keychain = SecKeychain::default()?;
        keychain
            .set_generic_password(self.service_name.as_str(), key, value.as_bytes())
            .map_err(Into::into)
    }

    fn delete_keychain(&self, key: &str) -> Result<(), Error> {
        let (_, item) = self.get_password_item(key)?;
        item.delete();
        Ok(())
    }
}

// Encrypted-file backend helpers.
impl SecureStorage {
    fn fallback_file(&self, key: &str) -> Result<PathBuf, Error> {
        let dir = self
            .file_storage_dir
            .as_ref()
            .ok_or_else(|| Error::Unknown(anyhow!("file-based storage not configured")))?;
        let mut path = dir.clone();
        path.push(format!("{}-{key}", self.service_name));
        Ok(path)
    }

    fn encryption_key(&self) -> Result<&aead::LessSafeKey, Error> {
        self.encryption_key
            .get_or_init(|| {
                let key_bytes = match self.load_or_create_encryption_key() {
                    Ok(key_bytes) => key_bytes,
                    Err(err) => {
                        log::error!("Failed to initialize fallback encryption key: {err:?}");
                        return None;
                    }
                };
                match aead::UnboundKey::new(&aead::AES_256_GCM, key_bytes.as_slice()) {
                    Ok(key) => Some(aead::LessSafeKey::new(key)),
                    Err(_) => {
                        log::error!("Failed to initialize fallback encryption key");
                        None
                    }
                }
            })
            .as_ref()
            .ok_or_else(|| Error::Unknown(anyhow!("Invalid encryption key")))
    }

    fn encryption_key_file(&self) -> Result<PathBuf, Error> {
        let dir = self
            .file_storage_dir
            .as_ref()
            .ok_or_else(|| Error::Unknown(anyhow!("file-based storage not configured")))?;
        Ok(dir.join(format!("{}-{ENCRYPTION_KEY_FILENAME}", self.service_name)))
    }

    fn load_or_create_encryption_key(&self) -> Result<Vec<u8>, Error> {
        let path = self.encryption_key_file()?;
        if let Some(parent) = path.parent() {
            Self::ensure_private_dir(parent)?;
        }

        match fs::read(&path) {
            Ok(key_bytes) => {
                Self::restrict_private_file(&path)?;
                Self::validate_encryption_key(key_bytes)
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                self.create_encryption_key(&path)
            }
            Err(err) => Err(Error::Unknown(err.into())),
        }
    }

    fn create_encryption_key(&self, path: &Path) -> Result<Vec<u8>, Error> {
        let mut key_bytes = vec![0u8; aead::AES_256_GCM.key_len()];
        rand::thread_rng().fill_bytes(&mut key_bytes);

        match Self::open_private_new_file(path) {
            Ok(mut file) => {
                file.write_all(&key_bytes)
                    .map_err(|err| Error::Unknown(err.into()))?;
                Ok(key_bytes)
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                Self::validate_encryption_key(
                    fs::read(path).map_err(|err| Error::Unknown(err.into()))?,
                )
            }
            Err(err) => Err(Error::Unknown(err.into())),
        }
    }

    fn validate_encryption_key(key_bytes: Vec<u8>) -> Result<Vec<u8>, Error> {
        if key_bytes.len() == aead::AES_256_GCM.key_len() {
            Ok(key_bytes)
        } else {
            Err(Error::Unknown(anyhow!(
                "Invalid fallback encryption key length"
            )))
        }
    }

    fn ensure_private_dir(path: &Path) -> Result<(), Error> {
        fs::create_dir_all(path).map_err(|err| Error::Unknown(err.into()))?;

        #[cfg(unix)]
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))
            .map_err(|err| Error::Unknown(err.into()))?;

        Ok(())
    }

    fn open_private_new_file(path: &Path) -> Result<fs::File, std::io::Error> {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);

        #[cfg(unix)]
        options.mode(0o600);

        options.open(path)
    }

    fn restrict_private_file(path: &Path) -> Result<(), Error> {
        #[cfg(unix)]
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))
            .map_err(|err| Error::Unknown(err.into()))?;

        Ok(())
    }

    fn fallback_encrypt(&self, value: &str) -> Result<Vec<u8>, Error> {
        let encryption_key = self.encryption_key()?;

        let mut rng = rand::thread_rng();
        let mut nonce_bytes = [0u8; aead::NONCE_LEN];
        rng.fill_bytes(&mut nonce_bytes);
        let nonce = aead::Nonce::assume_unique_for_key(nonce_bytes);

        let mut data = value.as_bytes().to_vec();
        encryption_key
            .seal_in_place_append_tag(nonce, aead::Aad::empty(), &mut data)
            .map_err(Into::<Error>::into)
            .context("Fallback encryption failed")?;

        let mut output = Vec::<u8>::with_capacity(aead::NONCE_LEN + data.len());
        output.extend_from_slice(&nonce_bytes);
        output.append(&mut data);
        Ok(output)
    }

    fn fallback_decrypt(&self, value: &[u8]) -> Result<String, Error> {
        if value.len() < aead::NONCE_LEN + 1 {
            return Err(Error::Unknown(anyhow!(
                "Attempting to decrypt too small value for fallback decryption"
            )));
        }

        let encryption_key = self.encryption_key()?;

        let nonce_bytes = &value[0..aead::NONCE_LEN];
        let nonce = aead::Nonce::try_assume_unique_for_key(nonce_bytes)
            .map_err(Into::<Error>::into)
            .context("Failed to parse nonce for fallback decryption")?;

        let mut data_bytes = value[aead::NONCE_LEN..].to_owned();
        let decrypted_length = encryption_key
            .open_in_place(nonce, aead::Aad::empty(), &mut data_bytes)
            .map_err(Into::<Error>::into)
            .context("Fallback decryption failed")?
            .len();

        data_bytes.resize(decrypted_length, 0);
        String::from_utf8(data_bytes).map_err(|err| Error::DecodeError(err.utf8_error()))
    }

    fn read_fallback_value(&self, key: &str) -> Result<String, Error> {
        let path = self.fallback_file(key)?;
        let data = std::fs::read(path).map_err(|err| match err.kind() {
            std::io::ErrorKind::NotFound => Error::NotFound,
            _ => Error::Unknown(err.into()),
        })?;
        self.fallback_decrypt(&data)
    }

    fn write_fallback_value(&self, key: &str, value: &str) -> Result<(), Error> {
        let path = self.fallback_file(key)?;
        if let Some(parent) = path.parent() {
            // `parent` may be empty if the configured storage dir was empty;
            // in that case nothing needs to be created.
            if !parent.as_os_str().is_empty() {
                Self::ensure_private_dir(parent)?;
            }
        }
        let encrypted = self.fallback_encrypt(value)?;
        std::fs::write(path, encrypted).map_err(|err| Error::Unknown(err.into()))
    }

    fn delete_fallback_value(&self, key: &str) -> Result<(), Error> {
        let path = self.fallback_file(key)?;
        std::fs::remove_file(path).map_err(|err| match err.kind() {
            std::io::ErrorKind::NotFound => Error::NotFound,
            _ => Error::Unknown(err.into()),
        })
    }
}

impl super::SecureStorage for SecureStorage {
    fn write_value(&self, key: &str, value: &str) -> Result<(), Error> {
        if self.file_storage_dir.is_some() {
            self.write_fallback_value(key, value)
        } else {
            self.write_keychain(key, value)
        }
    }

    fn read_value(&self, key: &str) -> Result<String, Error> {
        // When using the file-only backend we never touch the keychain,
        // even to migrate prior values out of it. Doing so would trigger
        // the very prompts this backend exists to avoid. Callers will see
        // `NotFound` for items that previously lived in the keychain and
        // are expected to recover (e.g. by prompting the user to log in
        // again).
        if self.file_storage_dir.is_some() {
            self.read_fallback_value(key)
        } else {
            self.read_keychain(key)
        }
    }

    fn remove_value(&self, key: &str) -> Result<(), Error> {
        if self.file_storage_dir.is_some() {
            self.delete_fallback_value(key)
        } else {
            self.delete_keychain(key)
        }
    }
}

impl From<security_framework::base::Error> for Error {
    fn from(value: security_framework::base::Error) -> Self {
        Error::Unknown(anyhow!(value))
    }
}

impl From<ring::error::Unspecified> for Error {
    fn from(value: ring::error::Unspecified) -> Self {
        Error::Unknown(anyhow!(value))
    }
}
