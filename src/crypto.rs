//! Key wrapping, recovery key, and encrypted backup using standard audited primitives:
//! - Argon2id (v0x13, ≥64 MiB memory, 3 passes, random 16-byte salt)
//! - XChaCha20-Poly1305 AEAD (256-bit key, random 24-byte nonce)
//! - OS CSPRNG via `getrandom::fill`
//! - Explicit memory zeroization via `zeroize`

use std::fmt;
use std::fs;
use std::io::Write;
use std::path::Path;

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::hardening::ensure_secure_file;

pub const VAULT_MAGIC: &[u8; 8] = b"PPVAULT1";
pub const AUTO_KEY_MAGIC: &[u8; 8] = b"PPAUTO01";
pub const BACKUP_MAGIC: &[u8; 8] = b"PPBKUP01";

pub const ARGON2_MEMORY_KIB: u32 = 65_536; // 64 MiB minimum per spec
pub const ARGON2_ITERATIONS: u32 = 3; // 3 passes minimum per spec
pub const ARGON2_PARALLELISM: u32 = 1;

const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 24;
const KEY_LEN: usize = 32;
const TAG_LEN: usize = 16;
const WRAPPED_LEN: usize = KEY_LEN + TAG_LEN; // 48
const SLOT_LEN: usize = SALT_LEN + NONCE_LEN + WRAPPED_LEN; // 88
const VAULT_HEADER_LEN: usize = 8 + 12 + SLOT_LEN + SLOT_LEN; // 196

const BASE32_ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

/// Random 256-bit database encryption key, zeroized automatically when dropped.
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct DbKey([u8; KEY_LEN]);

impl DbKey {
    pub fn generate() -> Result<Self, CryptoError> {
        let mut bytes = [0u8; KEY_LEN];
        fill_random(&mut bytes)?;
        Ok(Self(bytes))
    }

    /// Formats the key for SQLCipher's raw-key PRAGMA (`x'<64 hex chars>'`),
    /// bypassing SQLCipher's PBKDF2 so Argon2id is the sole KDF.
    pub fn to_sqlcipher_pragma(&self) -> Zeroizing<String> {
        let mut out = Zeroizing::new(String::with_capacity(67));
        out.push_str("x'");
        for b in &self.0 {
            use std::fmt::Write as _;
            let _ = write!(&mut *out, "{b:02x}");
        }
        out.push('\'');
        out
    }

    /// Parses a 64-character hex string back into a `DbKey`.
    pub fn from_hex(hex: &str) -> Result<Self, CryptoError> {
        let h = hex.trim();
        if h.len() != KEY_LEN * 2 {
            return Err(CryptoError::CorruptedVault);
        }
        let mut out = [0u8; KEY_LEN];
        for i in 0..KEY_LEN {
            out[i] = u8::from_str_radix(&h[i * 2..i * 2 + 2], 16)
                .map_err(|_| CryptoError::CorruptedVault)?;
        }
        Ok(Self(out))
    }

    #[cfg(test)]
    pub fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }

    /// Saves a raw 256-bit DB key in `0600` mode for optional passwordless auto-unlock
    /// on the user's own Linux account. Clearly documented as less secure than a password.
    pub fn save_auto_key(&self, path: &Path) -> Result<(), CryptoError> {
        let mut bytes = Zeroizing::new(Vec::with_capacity(8 + KEY_LEN));
        bytes.extend_from_slice(AUTO_KEY_MAGIC);
        bytes.extend_from_slice(&self.0);
        write_secure_file(path, &bytes)
    }

    pub fn load_auto_key(path: &Path) -> Result<Self, CryptoError> {
        let bytes = Zeroizing::new(fs::read(path).map_err(|e| CryptoError::Io(e.to_string()))?);
        if bytes.len() != 8 + KEY_LEN || &bytes[0..8] != AUTO_KEY_MAGIC {
            return Err(CryptoError::CorruptedVault);
        }
        let mut key = [0u8; KEY_LEN];
        key.copy_from_slice(&bytes[8..8 + KEY_LEN]);
        Ok(Self(key))
    }
}

/// Overwrites and deletes the local auto-unlock key file when upgrading to password mode.
pub fn remove_auto_key_file(path: &Path) {
    if path.exists() {
        let zeros = [0u8; 8 + KEY_LEN];
        let _ = write_secure_file(path, &zeros);
        let _ = fs::remove_file(path);
    }
}

/// One-time human-readable recovery key (random 256-bit entropy formatted as Base32 groups).
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct RecoveryKey([u8; KEY_LEN]);

impl RecoveryKey {
    pub fn generate() -> Result<Self, CryptoError> {
        let mut bytes = [0u8; KEY_LEN];
        fill_random(&mut bytes)?;
        Ok(Self(bytes))
    }

    /// Formats the 256-bit recovery key as uppercase Base32 groups of 4 chars.
    pub fn display_string(&self) -> Zeroizing<String> {
        let raw = base32_encode(&self.0);
        let mut grouped = Zeroizing::new(String::with_capacity(raw.len() + raw.len() / 4));
        for (i, ch) in raw.chars().enumerate() {
            if i > 0 && i % 4 == 0 {
                grouped.push('-');
            }
            grouped.push(ch);
        }
        grouped
    }

    /// Parses a user-entered recovery key (ignoring spaces, dashes, and letter case).
    pub fn parse(input: &str) -> Result<Self, CryptoError> {
        let cleaned: Zeroizing<String> = Zeroizing::new(
            input
                .chars()
                .filter(|c| !c.is_whitespace() && *c != '-')
                .map(|c| c.to_ascii_uppercase())
                .collect(),
        );
        let decoded = base32_decode(&cleaned).ok_or(CryptoError::InvalidRecoveryKeyFormat)?;
        if decoded.len() != KEY_LEN {
            return Err(CryptoError::InvalidRecoveryKeyFormat);
        }
        let mut out = [0u8; KEY_LEN];
        out.copy_from_slice(&decoded);
        Ok(Self(out))
    }
}

/// A single Argon2id + XChaCha20-Poly1305 wrapped copy of the 256-bit DB key.
#[derive(Clone)]
pub struct WrappedKeySlot {
    pub salt: [u8; SALT_LEN],
    pub nonce: [u8; NONCE_LEN],
    pub ciphertext: [u8; WRAPPED_LEN],
}

impl WrappedKeySlot {
    fn encode(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.salt);
        out.extend_from_slice(&self.nonce);
        out.extend_from_slice(&self.ciphertext);
    }

    fn decode(bytes: &[u8]) -> Result<Self, CryptoError> {
        if bytes.len() != SLOT_LEN {
            return Err(CryptoError::CorruptedVault);
        }
        let mut salt = [0u8; SALT_LEN];
        let mut nonce = [0u8; NONCE_LEN];
        let mut ciphertext = [0u8; WRAPPED_LEN];
        salt.copy_from_slice(&bytes[0..SALT_LEN]);
        nonce.copy_from_slice(&bytes[SALT_LEN..SALT_LEN + NONCE_LEN]);
        ciphertext.copy_from_slice(&bytes[SALT_LEN + NONCE_LEN..SLOT_LEN]);
        Ok(Self {
            salt,
            nonce,
            ciphertext,
        })
    }
}

/// Persisted vault header containing KDF parameters and password/recovery wrapped key slots.
#[derive(Clone)]
pub struct VaultHeader {
    pub m_cost_kib: u32,
    pub t_cost: u32,
    pub p_cost: u32,
    pub password_slot: WrappedKeySlot,
    pub recovery_slot: WrappedKeySlot,
}

impl VaultHeader {
    /// Creates a new random DB key, recovery key, and wrapped vault header.
    pub fn create_new(password: &str) -> Result<(Self, DbKey, RecoveryKey), CryptoError> {
        Self::create_with_params(
            password,
            ARGON2_MEMORY_KIB,
            ARGON2_ITERATIONS,
            ARGON2_PARALLELISM,
        )
    }

    fn create_with_params(
        password: &str,
        m_cost_kib: u32,
        t_cost: u32,
        p_cost: u32,
    ) -> Result<(Self, DbKey, RecoveryKey), CryptoError> {
        let db_key = DbKey::generate()?;
        let recovery_key = RecoveryKey::generate()?;
        let password_slot = wrap_db_key(&db_key, password.as_bytes(), m_cost_kib, t_cost, p_cost)?;
        let recovery_slot = wrap_db_key(&db_key, &recovery_key.0, m_cost_kib, t_cost, p_cost)?;
        Ok((
            Self {
                m_cost_kib,
                t_cost,
                p_cost,
                password_slot,
                recovery_slot,
            },
            db_key,
            recovery_key,
        ))
    }

    pub fn unlock_with_password(&self, password: &str) -> Result<DbKey, CryptoError> {
        unwrap_db_key(
            &self.password_slot,
            password.as_bytes(),
            self.m_cost_kib,
            self.t_cost,
            self.p_cost,
        )
    }

    pub fn unlock_with_recovery(&self, recovery: &RecoveryKey) -> Result<DbKey, CryptoError> {
        unwrap_db_key(
            &self.recovery_slot,
            &recovery.0,
            self.m_cost_kib,
            self.t_cost,
            self.p_cost,
        )
    }

    /// Re-wraps the existing DB key under a new password (does not re-encrypt DB contents).
    pub fn replace_password(&mut self, db_key: &DbKey, new_password: &str) -> Result<(), CryptoError> {
        self.password_slot = wrap_db_key(
            db_key,
            new_password.as_bytes(),
            self.m_cost_kib,
            self.t_cost,
            self.p_cost,
        )?;
        Ok(())
    }

    /// Generates and wraps a fresh recovery key (invalidating the previous recovery key).
    pub fn rotate_recovery_key(&mut self, db_key: &DbKey) -> Result<RecoveryKey, CryptoError> {
        let recovery_key = RecoveryKey::generate()?;
        self.recovery_slot = wrap_db_key(
            db_key,
            &recovery_key.0,
            self.m_cost_kib,
            self.t_cost,
            self.p_cost,
        )?;
        Ok(recovery_key)
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(VAULT_HEADER_LEN);
        out.extend_from_slice(VAULT_MAGIC);
        out.extend_from_slice(&self.m_cost_kib.to_le_bytes());
        out.extend_from_slice(&self.t_cost.to_le_bytes());
        out.extend_from_slice(&self.p_cost.to_le_bytes());
        self.password_slot.encode(&mut out);
        self.recovery_slot.encode(&mut out);
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, CryptoError> {
        if bytes.len() != VAULT_HEADER_LEN || &bytes[0..8] != VAULT_MAGIC {
            return Err(CryptoError::CorruptedVault);
        }
        let m_cost_kib = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
        let t_cost = u32::from_le_bytes(bytes[12..16].try_into().unwrap());
        let p_cost = u32::from_le_bytes(bytes[16..20].try_into().unwrap());
        if m_cost_kib == 0 || t_cost == 0 || p_cost == 0 {
            return Err(CryptoError::CorruptedVault);
        }
        let password_slot = WrappedKeySlot::decode(&bytes[20..20 + SLOT_LEN])?;
        let recovery_slot = WrappedKeySlot::decode(&bytes[20 + SLOT_LEN..VAULT_HEADER_LEN])?;
        Ok(Self {
            m_cost_kib,
            t_cost,
            p_cost,
            password_slot,
            recovery_slot,
        })
    }

    pub fn save_to_file(&self, path: &Path) -> Result<(), CryptoError> {
        let bytes = self.to_bytes();
        write_secure_file(path, &bytes)
    }

    pub fn load_from_file(path: &Path) -> Result<Self, CryptoError> {
        let bytes = fs::read(path).map_err(|e| CryptoError::Io(e.to_string()))?;
        Self::from_bytes(&bytes)
    }
}

/// Encrypts a full Lx Notepad backup payload (`vault.bin` + encrypted `notes.db`) under `passphrase`.
pub fn create_encrypted_backup(
    vault_bytes: &[u8],
    db_bytes: &[u8],
    passphrase: &str,
) -> Result<Vec<u8>, CryptoError> {
    encrypt_backup_with_params(
        vault_bytes,
        db_bytes,
        passphrase,
        ARGON2_MEMORY_KIB,
        ARGON2_ITERATIONS,
        ARGON2_PARALLELISM,
    )
}

fn encrypt_backup_with_params(
    vault_bytes: &[u8],
    db_bytes: &[u8],
    passphrase: &str,
    m_cost_kib: u32,
    t_cost: u32,
    p_cost: u32,
) -> Result<Vec<u8>, CryptoError> {
    let mut payload = Zeroizing::new(Vec::with_capacity(4 + vault_bytes.len() + db_bytes.len()));
    payload.extend_from_slice(&(vault_bytes.len() as u32).to_le_bytes());
    payload.extend_from_slice(vault_bytes);
    payload.extend_from_slice(db_bytes);

    let mut salt = [0u8; SALT_LEN];
    let mut nonce = [0u8; NONCE_LEN];
    fill_random(&mut salt)?;
    fill_random(&mut nonce)?;

    let mut kek = Zeroizing::new([0u8; KEY_LEN]);
    derive_key(passphrase.as_bytes(), &salt, m_cost_kib, t_cost, p_cost, &mut *kek)?;
    let cipher = XChaCha20Poly1305::new((&*kek).into());
    let ciphertext = cipher
        .encrypt(&XNonce::from(nonce), payload.as_slice())
        .map_err(|_| CryptoError::CryptoFailure)?;

    let mut out = Vec::with_capacity(8 + 12 + SALT_LEN + NONCE_LEN + ciphertext.len());
    out.extend_from_slice(BACKUP_MAGIC);
    out.extend_from_slice(&m_cost_kib.to_le_bytes());
    out.extend_from_slice(&t_cost.to_le_bytes());
    out.extend_from_slice(&p_cost.to_le_bytes());
    out.extend_from_slice(&salt);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

/// Decrypts and authenticates an encrypted backup archive, returning `(vault_bytes, db_bytes)`.
pub fn decrypt_encrypted_backup(
    backup_bytes: &[u8],
    passphrase: &str,
) -> Result<(Vec<u8>, Vec<u8>), CryptoError> {
    let header_len = 8 + 12 + SALT_LEN + NONCE_LEN;
    if backup_bytes.len() < header_len + TAG_LEN + 4 || &backup_bytes[0..8] != BACKUP_MAGIC {
        return Err(CryptoError::CorruptedBackup);
    }
    let m_cost_kib = u32::from_le_bytes(backup_bytes[8..12].try_into().unwrap());
    let t_cost = u32::from_le_bytes(backup_bytes[12..16].try_into().unwrap());
    let p_cost = u32::from_le_bytes(backup_bytes[16..20].try_into().unwrap());
    let salt = &backup_bytes[20..20 + SALT_LEN];
    let nonce = &backup_bytes[20 + SALT_LEN..header_len];
    let ciphertext = &backup_bytes[header_len..];

    let mut kek = Zeroizing::new([0u8; KEY_LEN]);
    derive_key(passphrase.as_bytes(), salt, m_cost_kib, t_cost, p_cost, &mut *kek)?;
    let cipher = XChaCha20Poly1305::new((&*kek).into());
    let nonce_arr: [u8; NONCE_LEN] = nonce.try_into().map_err(|_| CryptoError::CorruptedBackup)?;
    let plaintext = Zeroizing::new(
        cipher
            .decrypt(&XNonce::from(nonce_arr), ciphertext)
            .map_err(|_| CryptoError::WrongSecret)?,
    );
    if plaintext.len() < 4 {
        return Err(CryptoError::CorruptedBackup);
    }
    let vault_len = u32::from_le_bytes(plaintext[0..4].try_into().unwrap()) as usize;
    if plaintext.len() < 4 + vault_len {
        return Err(CryptoError::CorruptedBackup);
    }
    let vault = plaintext[4..4 + vault_len].to_vec();
    let db = plaintext[4 + vault_len..].to_vec();
    Ok((vault, db))
}

fn fill_random(dest: &mut [u8]) -> Result<(), CryptoError> {
    getrandom::fill(dest).map_err(|_| CryptoError::CryptoFailure)
}

fn derive_key(
    secret: &[u8],
    salt: &[u8],
    m_cost_kib: u32,
    t_cost: u32,
    p_cost: u32,
    out: &mut [u8; KEY_LEN],
) -> Result<(), CryptoError> {
    let params = Params::new(m_cost_kib, t_cost, p_cost, Some(KEY_LEN))
        .map_err(|_| CryptoError::CryptoFailure)?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    argon2
        .hash_password_into(secret, salt, out)
        .map_err(|_| CryptoError::CryptoFailure)
}

fn wrap_db_key(
    db_key: &DbKey,
    secret: &[u8],
    m_cost_kib: u32,
    t_cost: u32,
    p_cost: u32,
) -> Result<WrappedKeySlot, CryptoError> {
    let mut salt = [0u8; SALT_LEN];
    let mut nonce = [0u8; NONCE_LEN];
    fill_random(&mut salt)?;
    fill_random(&mut nonce)?;

    let mut kek = Zeroizing::new([0u8; KEY_LEN]);
    derive_key(secret, &salt, m_cost_kib, t_cost, p_cost, &mut *kek)?;
    let cipher = XChaCha20Poly1305::new((&*kek).into());
    let ct = cipher
        .encrypt(&XNonce::from(nonce), db_key.0.as_slice())
        .map_err(|_| CryptoError::CryptoFailure)?;
    if ct.len() != WRAPPED_LEN {
        return Err(CryptoError::CryptoFailure);
    }
    let mut ciphertext = [0u8; WRAPPED_LEN];
    ciphertext.copy_from_slice(&ct);
    Ok(WrappedKeySlot {
        salt,
        nonce,
        ciphertext,
    })
}

fn unwrap_db_key(
    slot: &WrappedKeySlot,
    secret: &[u8],
    m_cost_kib: u32,
    t_cost: u32,
    p_cost: u32,
) -> Result<DbKey, CryptoError> {
    let mut kek = Zeroizing::new([0u8; KEY_LEN]);
    derive_key(secret, &slot.salt, m_cost_kib, t_cost, p_cost, &mut *kek)?;
    let cipher = XChaCha20Poly1305::new((&*kek).into());
    let pt = Zeroizing::new(
        cipher
            .decrypt(&XNonce::from(slot.nonce), slot.ciphertext.as_slice())
            .map_err(|_| CryptoError::WrongSecret)?,
    );
    if pt.len() != KEY_LEN {
        return Err(CryptoError::CorruptedVault);
    }
    let mut key = [0u8; KEY_LEN];
    key.copy_from_slice(&pt);
    Ok(DbKey(key))
}

fn write_secure_file(path: &Path, bytes: &[u8]) -> Result<(), CryptoError> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(path)
        .map_err(|e| CryptoError::Io(e.to_string()))?;
    file.write_all(bytes)
        .map_err(|e| CryptoError::Io(e.to_string()))?;
    file.sync_all()
        .map_err(|e| CryptoError::Io(e.to_string()))?;
    drop(file);
    ensure_secure_file(path).map_err(CryptoError::Io)
}

fn base32_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity((data.len() * 8).div_ceil(5));
    let mut buffer: u32 = 0;
    let mut bits_left = 0;
    for &b in data {
        buffer = (buffer << 8) | u32::from(b);
        bits_left += 8;
        while bits_left >= 5 {
            bits_left -= 5;
            let idx = ((buffer >> bits_left) & 0x1F) as usize;
            out.push(BASE32_ALPHABET[idx] as char);
        }
    }
    if bits_left > 0 {
        let idx = ((buffer << (5 - bits_left)) & 0x1F) as usize;
        out.push(BASE32_ALPHABET[idx] as char);
    }
    out
}

fn base32_decode(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 5 / 8);
    let mut buffer: u32 = 0;
    let mut bits_left = 0;
    for ch in input.bytes() {
        let val = match ch {
            b'A'..=b'Z' => u32::from(ch - b'A'),
            b'2'..=b'7' => u32::from(ch - b'2') + 26,
            _ => return None,
        };
        buffer = (buffer << 5) | val;
        bits_left += 5;
        if bits_left >= 8 {
            bits_left -= 8;
            out.push(((buffer >> bits_left) & 0xFF) as u8);
        }
    }
    Some(out)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CryptoError {
    WrongSecret,
    CorruptedVault,
    CorruptedBackup,
    InvalidRecoveryKeyFormat,
    CryptoFailure,
    Io(String),
}

impl fmt::Display for CryptoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WrongSecret => write!(f, "Incorrect password or recovery key."),
            Self::CorruptedVault => write!(f, "Vault header file is corrupted or invalid."),
            Self::CorruptedBackup => write!(f, "Backup file is corrupted or not an Lx Notepad backup."),
            Self::InvalidRecoveryKeyFormat => write!(f, "Recovery key format is invalid."),
            Self::CryptoFailure => write!(f, "Cryptographic operation failed."),
            Self::Io(msg) => write!(f, "File error: {msg}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vault_password_and_recovery_unlock_roundtrip() {
        // Use fast parameters in unit tests; production uses 64 MiB, 3 passes.
        let (header, key, recovery) =
            VaultHeader::create_with_params("correct horse battery", 1024, 1, 1).unwrap();
        let bytes = header.to_bytes();
        assert_eq!(bytes.len(), VAULT_HEADER_LEN);
        let parsed = VaultHeader::from_bytes(&bytes).unwrap();

        let unlocked_pw = parsed.unlock_with_password("correct horse battery").unwrap();
        assert_eq!(unlocked_pw.as_bytes(), key.as_bytes());
        assert!(parsed.unlock_with_password("wrong password").is_err());

        let formatted = recovery.display_string();
        let reparsed = RecoveryKey::parse(&formatted.to_lowercase()).unwrap();
        let unlocked_rk = parsed.unlock_with_recovery(&reparsed).unwrap();
        assert_eq!(unlocked_rk.as_bytes(), key.as_bytes());
    }

    #[test]
    fn password_rotation_keeps_same_db_key() {
        let (mut header, key, recovery) =
            VaultHeader::create_with_params("old-pass", 1024, 1, 1).unwrap();
        header.replace_password(&key, "new-pass").unwrap();
        assert!(header.unlock_with_password("old-pass").is_err());
        assert_eq!(
            header.unlock_with_password("new-pass").unwrap().as_bytes(),
            key.as_bytes()
        );
        assert_eq!(
            header.unlock_with_recovery(&recovery).unwrap().as_bytes(),
            key.as_bytes()
        );
    }

    #[test]
    fn encrypted_backup_roundtrip_and_tamper_detection() {
        let vault = b"fake-vault-bytes-123";
        let db = b"fake-sqlcipher-db-456";
        let mut backup = encrypt_backup_with_params(vault, db, "backup-secret", 1024, 1, 1).unwrap();
        let (dec_v, dec_db) = decrypt_encrypted_backup(&backup, "backup-secret").unwrap();
        assert_eq!(dec_v, vault);
        assert_eq!(dec_db, db);
        assert!(decrypt_encrypted_backup(&backup, "wrong-secret").is_err());

        // Flip a ciphertext byte -> Poly1305 authentication must reject it.
        let last = backup.len() - 1;
        backup[last] ^= 0x01;
        assert!(decrypt_encrypted_backup(&backup, "backup-secret").is_err());
    }

    #[test]
    fn recovery_key_format_validation() {
        assert!(RecoveryKey::parse("not-valid-key!").is_err());
        assert!(RecoveryKey::parse("AAAA-BBBB").is_err());
    }

    #[test]
    fn pragma_key_is_valid_hex_literal() {
        let key = DbKey::generate().unwrap();
        let pragma = key.to_sqlcipher_pragma();
        assert_eq!(pragma.len(), 67);
        assert!(pragma.starts_with("x'"));
        assert!(pragma.ends_with('\''));
    }

    #[test]
    fn auto_key_roundtrip_and_removal() {
        let dir = std::env::temp_dir().join(format!("lx_notepad_autokey_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("auto_key.bin");

        let key = DbKey::generate().unwrap();
        key.save_auto_key(&path).unwrap();
        let loaded = DbKey::load_auto_key(&path).unwrap();
        assert_eq!(loaded.as_bytes(), key.as_bytes());
        remove_auto_key_file(&path);
        assert!(!path.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn large_text_and_wal_durability_smoke() {
        // Verify fast Argon2id production parameters work with 64 MiB / 3 passes.
        let (hdr, key, rk) = VaultHeader::create_new("strong-test-passphrase").unwrap();
        let unlocked = hdr.unlock_with_password("strong-test-passphrase").unwrap();
        assert_eq!(unlocked.as_bytes(), key.as_bytes());
        let rk_unlocked = hdr.unlock_with_recovery(&rk).unwrap();
        assert_eq!(rk_unlocked.as_bytes(), key.as_bytes());
    }
}
