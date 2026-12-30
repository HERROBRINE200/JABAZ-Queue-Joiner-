use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;
use zeroize::{Zeroize, ZeroizeOnDrop};

const VAULT_MAGIC: &[u8; 5] = b"JBZV1";

#[derive(Debug, Error)]
pub enum VaultError {
    #[error("Vault I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Vault serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Vault encryption/decryption failure (corrupted or tampered payload)")]
    Crypto,
    #[error("Platform key protection error: {0}")]
    KeyProtect(String),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, Zeroize, ZeroizeOnDrop, PartialEq, Eq)]
pub struct VaultSecrets {
    pub discord_oauth_access_token: Option<String>,
    pub discord_oauth_refresh_token: Option<String>,
    pub discord_bot_token: Option<String>,
    pub operator_api_token: Option<String>,
    pub relay_api_key: Option<String>,
}

pub trait KeyProtector: Send + Sync {
    fn backend_name(&self) -> &'static str;
    fn wrap_key(&self, raw_key: &[u8; 32]) -> Result<Vec<u8>, VaultError>;
    fn unwrap_key(&self, protected: &[u8]) -> Result<[u8; 32], VaultError>;
}

#[cfg(target_os = "windows")]
pub struct PlatformKeyProtector;

#[cfg(target_os = "windows")]
impl KeyProtector for PlatformKeyProtector {
    fn backend_name(&self) -> &'static str {
        "Windows DPAPI + AES-256-GCM"
    }

    fn wrap_key(&self, raw_key: &[u8; 32]) -> Result<Vec<u8>, VaultError> {
        dpapi::protect(raw_key)
    }

    fn unwrap_key(&self, protected: &[u8]) -> Result<[u8; 32], VaultError> {
        let plain = dpapi::unprotect(protected)?;
        if plain.len() != 32 {
            return Err(VaultError::KeyProtect("Invalid DPAPI unwrapped key length".into()));
        }
        let mut out = [0u8; 32];
        out.copy_from_slice(&plain);
        Ok(out)
    }
}

#[cfg(target_os = "windows")]
mod dpapi {
    use super::VaultError;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    pub fn protect(data: &[u8]) -> Result<Vec<u8>, VaultError> {
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_ptr() as *mut u8,
        };
        let mut out_blob = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: null_mut(),
        };
        let ok = unsafe {
            CryptProtectData(
                &in_blob,
                null(),
                null(),
                null_mut(),
                null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 {
            return Err(VaultError::KeyProtect("CryptProtectData failed".into()));
        }
        let bytes = unsafe {
            std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize).to_vec()
        };
        unsafe {
            LocalFree(out_blob.pbData as *mut _);
        }
        Ok(bytes)
    }

    pub fn unprotect(data: &[u8]) -> Result<Vec<u8>, VaultError> {
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_ptr() as *mut u8,
        };
        let mut out_blob = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &in_blob,
                null_mut(),
                null(),
                null_mut(),
                null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 {
            return Err(VaultError::KeyProtect("CryptUnprotectData failed".into()));
        }
        let bytes = unsafe {
            std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize).to_vec()
        };
        unsafe {
            LocalFree(out_blob.pbData as *mut _);
        }
        Ok(bytes)
    }
}

#[cfg(not(target_os = "windows"))]
pub struct PlatformKeyProtector {
    key_file: PathBuf,
}

#[cfg(not(target_os = "windows"))]
impl PlatformKeyProtector {
    pub fn for_dir(dir: &Path) -> Self {
        Self {
            key_file: dir.join(".vault.mk"),
        }
    }
}

#[cfg(not(target_os = "windows"))]
impl KeyProtector for PlatformKeyProtector {
    fn backend_name(&self) -> &'static str {
        "POSIX 0600 Master Key + AES-256-GCM"
    }

    fn wrap_key(&self, raw_key: &[u8; 32]) -> Result<Vec<u8>, VaultError> {
        use std::os::unix::fs::PermissionsExt;
        if let Some(parent) = self.key_file.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut kek = [0u8; 32];
        if self.key_file.exists() {
            let existing = fs::read(&self.key_file)?;
            if existing.len() == 32 {
                kek.copy_from_slice(&existing);
            } else {
                rand::thread_rng().fill_bytes(&mut kek);
                fs::write(&self.key_file, kek)?;
            }
        } else {
            rand::thread_rng().fill_bytes(&mut kek);
            fs::write(&self.key_file, kek)?;
        }
        let _ = fs::set_permissions(&self.key_file, fs::Permissions::from_mode(0o600));
        let cipher = Aes256Gcm::new_from_slice(&kek).map_err(|_| VaultError::Crypto)?;
        let mut nonce_bytes = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut nonce_bytes);
        let ct = cipher
            .encrypt(Nonce::from_slice(&nonce_bytes), raw_key.as_slice())
            .map_err(|_| VaultError::Crypto)?;
        let mut out = Vec::with_capacity(12 + ct.len());
        out.extend_from_slice(&nonce_bytes);
        out.extend_from_slice(&ct);
        kek.zeroize();
        Ok(out)
    }

    fn unwrap_key(&self, protected: &[u8]) -> Result<[u8; 32], VaultError> {
        if protected.len() < 13 {
            return Err(VaultError::Crypto);
        }
        let mut kek_bytes = fs::read(&self.key_file)
            .map_err(|e| VaultError::KeyProtect(format!("Missing vault master key file: {e}")))?;
        if kek_bytes.len() != 32 {
            return Err(VaultError::KeyProtect("Invalid master key length".into()));
        }
        let cipher = Aes256Gcm::new_from_slice(&kek_bytes).map_err(|_| VaultError::Crypto)?;
        kek_bytes.zeroize();
        let plain = cipher
            .decrypt(Nonce::from_slice(&protected[..12]), &protected[12..])
            .map_err(|_| VaultError::Crypto)?;
        if plain.len() != 32 {
            return Err(VaultError::Crypto);
        }
        let mut out = [0u8; 32];
        out.copy_from_slice(&plain);
        Ok(out)
    }
}

pub struct InMemoryKeyProtector {
    kek: [u8; 32],
}

impl InMemoryKeyProtector {
    pub fn with_random_key() -> Self {
        let mut kek = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut kek);
        Self { kek }
    }
}

impl KeyProtector for InMemoryKeyProtector {
    fn backend_name(&self) -> &'static str {
        "InMemory Test KEK + AES-256-GCM"
    }

    fn wrap_key(&self, raw_key: &[u8; 32]) -> Result<Vec<u8>, VaultError> {
        let cipher = Aes256Gcm::new_from_slice(&self.kek).map_err(|_| VaultError::Crypto)?;
        let mut nonce = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut nonce);
        let ct = cipher
            .encrypt(Nonce::from_slice(&nonce), raw_key.as_slice())
            .map_err(|_| VaultError::Crypto)?;
        let mut out = Vec::with_capacity(12 + ct.len());
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&ct);
        Ok(out)
    }

    fn unwrap_key(&self, protected: &[u8]) -> Result<[u8; 32], VaultError> {
        if protected.len() < 13 {
            return Err(VaultError::Crypto);
        }
        let cipher = Aes256Gcm::new_from_slice(&self.kek).map_err(|_| VaultError::Crypto)?;
        let plain = cipher
            .decrypt(Nonce::from_slice(&protected[..12]), &protected[12..])
            .map_err(|_| VaultError::Crypto)?;
        if plain.len() != 32 {
            return Err(VaultError::Crypto);
        }
        let mut out = [0u8; 32];
        out.copy_from_slice(&plain);
        Ok(out)
    }
}

pub struct EncryptedVault {
    vault_path: PathBuf,
    protector: Box<dyn KeyProtector>,
}

impl EncryptedVault {
    pub fn open_platform(app_data_dir: &Path) -> Self {
        #[cfg(target_os = "windows")]
        let protector = Box::new(PlatformKeyProtector);
        #[cfg(not(target_os = "windows"))]
        let protector = Box::new(PlatformKeyProtector::for_dir(app_data_dir));

        Self {
            vault_path: app_data_dir.join("secrets.vault"),
            protector,
        }
    }

    pub fn with_protector(vault_path: PathBuf, protector: Box<dyn KeyProtector>) -> Self {
        Self {
            vault_path,
            protector,
        }
    }

    pub fn backend_name(&self) -> &'static str {
        self.protector.backend_name()
    }

    pub fn load(&self) -> Result<VaultSecrets, VaultError> {
        if !self.vault_path.exists() {
            return Ok(VaultSecrets::default());
        }
        let bytes = fs::read(&self.vault_path)?;
        if bytes.len() < 5 + 4 + 12 + 16 || &bytes[..5] != VAULT_MAGIC {
            return Err(VaultError::Crypto);
        }
        let wk_len = u32::from_le_bytes([bytes[5], bytes[6], bytes[7], bytes[8]]) as usize;
        let header_end = 9 + wk_len;
        if bytes.len() <= header_end + 12 {
            return Err(VaultError::Crypto);
        }
        let wrapped_key = &bytes[9..header_end];
        let nonce_bytes = &bytes[header_end..header_end + 12];
        let ciphertext = &bytes[header_end + 12..];

        let mut dek = self.protector.unwrap_key(wrapped_key)?;
        let cipher = Aes256Gcm::new_from_slice(&dek).map_err(|_| VaultError::Crypto)?;
        dek.zeroize();

        let mut plain = cipher
            .decrypt(Nonce::from_slice(nonce_bytes), ciphertext)
            .map_err(|_| VaultError::Crypto)?;
        let secrets: VaultSecrets = serde_json::from_slice(&plain)?;
        plain.zeroize();
        Ok(secrets)
    }

    pub fn save(&self, secrets: &VaultSecrets) -> Result<(), VaultError> {
        if let Some(parent) = self.vault_path.parent() {
            fs::create_dir_all(parent)?;
        }

        let mut dek = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut dek);
        let wrapped_key = self.protector.wrap_key(&dek)?;

        let cipher = Aes256Gcm::new_from_slice(&dek).map_err(|_| VaultError::Crypto)?;
        dek.zeroize();

        let mut nonce_bytes = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut nonce_bytes);
        let mut plain = serde_json::to_vec(secrets)?;
        let ciphertext = cipher
            .encrypt(Nonce::from_slice(&nonce_bytes), plain.as_slice())
            .map_err(|_| VaultError::Crypto)?;
        plain.zeroize();

        let mut out = Vec::with_capacity(9 + wrapped_key.len() + 12 + ciphertext.len());
        out.extend_from_slice(VAULT_MAGIC);
        out.extend_from_slice(&(wrapped_key.len() as u32).to_le_bytes());
        out.extend_from_slice(&wrapped_key);
        out.extend_from_slice(&nonce_bytes);
        out.extend_from_slice(&ciphertext);

        let tmp = self.vault_path.with_extension("vault.tmp");
        fs::write(&tmp, &out)?;
        #[cfg(not(target_os = "windows"))]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
        }
        fs::rename(&tmp, &self.vault_path)?;
        Ok(())
    }

    pub fn clear(&self) -> Result<(), VaultError> {
        if self.vault_path.exists() {
            fs::remove_file(&self.vault_path)?;
        }
        Ok(())
    }
}
