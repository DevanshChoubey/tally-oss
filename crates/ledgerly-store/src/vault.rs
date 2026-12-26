//! Encrypted company files (S23, gap report blocker 6: "company file encryption with a recovery
//! key, the equivalent of the product's vault").
//!
//! # What the product documents (read 2026-11-27)
//!
//! A company can be protected with a vault password, so its data cannot be read without it, and
//! the password "cannot be recovered" if forgotten
//! (<https://help.tallysolutions.com/data-security-faq/>). We add a recovery key, printed once
//! when the vault is made, which opens the file and sets a new password. That is a DELIBERATE
//! difference (PARITY-GAPS): a lost password otherwise loses the books.
//!
//! # Design
//!
//! `SQLCipher` would change how SQLite is built for the whole workspace, so the file is instead one
//! authenticated envelope around the whole SQLite database, with the `RustCrypto`
//! `chacha20poly1305` crate (XChaCha20-Poly1305, 24-byte random nonces). Its README, read
//! 2026-11-27 (<https://github.com/RustCrypto/AEADs/tree/master/chacha20poly1305>), says it "has
//! received one security audit by NCC Group, with no significant findings"; the audited version
//! is not stated there.
//!
//! - A random 32-byte data key encrypts the database image. It is stored twice, wrapped: once
//!   under a key derived from the password, once under a key derived from the recovery key, each
//!   with Argon2id (RFC 9106 second recommended option, as passwords are hashed) and its own salt.
//! - The database lives only in memory while the file is open: the image is decrypted into an
//!   in-memory SQLite database, and temporary tables stay in memory (`temp_store = MEMORY`), so no
//!   plaintext page is written to disk. Every write of the store ([`SqliteStore::persist`])
//!   re-encrypts the whole image with a fresh nonce and replaces the file atomically (write,
//!   flush, rename).
//! - The header (magic, cost parameters, both wrapped keys) is the associated data of the body,
//!   so a changed header is refused as damage.
//! - Before replacing the file, the store checks that the file on disk is still the one it wrote
//!   last; when another program has written it since, the write is refused and said, because the
//!   whole-file rewrite cannot merge two writers.
//! - The check and the replacement are one step for every other process: a writer holds the lock
//!   on `<file>.vault-lock` ([`crate::locking`]) from before the check until the file is replaced.
//!   A second writer waits for it, about five seconds, and is then refused with
//!   [`StoreError::FileBusy`] before anything changed, in memory or on disk. A process that dies
//!   while it writes loses the lock with its life and leaves the old file whole. The lock file
//!   stays beside the company file; it is empty and safe to delete while no program has the
//!   company open. Reading takes no lock: a reader sees the old file or the new one.
//! - A folder that keeps no locks refuses every save ([`StoreError::NoLock`]).
//!
//! # Limits (recorded in PARITY-GAPS)
//!
//! - Converting a plain file deletes the plain file and its `-wal` and `-shm` files; the disk
//!   blocks are not overwritten, so a copy may remain on the disk until reused.
//! - Every write rewrites the whole file, which is slower for a large company.
//! - Two computers writing one encrypted file on a network folder: not shown to be safe (see
//!   [`crate::locking`]). The hash check then still refuses a second writer, except in the moment
//!   between the check and the replacement.
//! - A build from before the lock takes none, so beside one the same moment stays open.
//! - Encrypting a file asks that no other connection has it open, but a program that opens it as
//!   a plain file in the moment between closing it and replacing it is not kept out.
//!
//! # File layout
//!
//! ```text
//! magic "LDGRVLT\x01" (8) | m KiB u32 | t u32 | p u32            (20, little-endian)
//! password slot: salt (16) | nonce (24) | wrapped key (48)
//! recovery slot: salt (16) | nonce (24) | wrapped key (48)
//! body nonce (24) | body ciphertext (rest)
//! ```

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, AeadCore, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rand_core::{OsRng, RngCore};
use rusqlite::{Connection, MAIN_DB};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::locking::FileLock;
use crate::replace::{
    io, real_path, remove_if_there, remove_old_parts, replace_with, sibling, write_flushed,
    write_part,
};
use crate::{SqliteStore, StoreError};

/// The first bytes of an encrypted company file.
pub const VAULT_MAGIC: &[u8; 8] = b"LDGRVLT\x01";

const PARAMS_LEN: usize = 20;
const SALT: usize = 16;
const NONCE: usize = 24;
const WRAPPED: usize = 48;
const SLOT: usize = SALT + NONCE + WRAPPED;
const HEADER: usize = PARAMS_LEN + 2 * SLOT;

/// RFC 9106 section 4, second recommended option: 64 MiB, 3 passes, 4 lanes.
const M_KIB: u32 = 1 << 16;
const T_COST: u32 = 3;
const P_LANES: u32 = 4;

/// The most a file may ask for: four times each cost this program has ever written (256 MiB, 12
/// passes, 16 lanes). The costs are read from the file before the password is checked, so a
/// changed header could otherwise ask for up to 4 TiB of memory or passes without end. Four times
/// leaves room for a later version to raise the costs a step and still be opened by this one.
const MAX_M_KIB: u32 = 4 * M_KIB;
const MAX_T_COST: u32 = 4 * T_COST;
const MAX_P_LANES: u32 = 4 * P_LANES;

/// What opens a vault.
#[derive(Clone, Copy)]
pub enum VaultSecret<'a> {
    /// The vault password.
    Password(&'a str),
    /// The recovery key printed when the vault was made (spaces and dashes are ignored).
    RecoveryKey(&'a str),
}

impl std::fmt::Debug for VaultSecret<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VaultSecret::Password(_) => f.write_str("Password(<hidden>)"),
            VaultSecret::RecoveryKey(_) => f.write_str("RecoveryKey(<hidden>)"),
        }
    }
}

/// The recovery key, shown to the user once: 64 hexadecimal digits in groups of four.
#[derive(Clone, PartialEq, Eq)]
pub struct RecoveryKey(Zeroizing<String>);

impl RecoveryKey {
    /// The key as the user writes it down.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for RecoveryKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RecoveryKey(<hidden>)")
    }
}

/// The open vault's keys and header.
pub(crate) struct VaultState {
    data_key: Zeroizing<[u8; 32]>,
    header: Mutex<Vec<u8>>,
    /// SHA-256 of the file as this store last read or wrote it.
    last_written: Mutex<[u8; 32]>,
    /// Set when a change reached memory but not the file; every later write is refused.
    failed: std::sync::atomic::AtomicBool,
}

impl VaultState {
    fn new(data_key: Zeroizing<[u8; 32]>, header: Vec<u8>, file: &[u8]) -> VaultState {
        VaultState {
            data_key,
            header: Mutex::new(header),
            last_written: Mutex::new(sha(file)),
            failed: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// Refuses every later write: a change is in memory but not in the file.
    fn fail(&self) {
        self.failed.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

impl std::fmt::Debug for VaultState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("VaultState(<keys hidden>)")
    }
}

const CHANGED_ELSEWHERE: &str = "the company file was written by another program since it was \
                                 opened here; close the company and open it again";

const NOT_SAVED: &str = "a change could not be written to the encrypted company file and is not \
                         saved; close the company and open it again";

/// How long a writer waits for another one, as long as SQLite's busy timeout of a plain file.
const LOCK_WAIT: Duration = Duration::from_secs(5);

/// The right to write a company file now: for an encrypted file the lock, held until dropped, and
/// the knowledge that the file on disk is the one this store holds. A plain file needs neither,
/// SQLite sees to it.
#[derive(Debug)]
#[must_use = "the write is only safe while this is held"]
pub(crate) struct WriteTurn {
    _lock: Option<FileLock>,
}

fn refused(reason: impl Into<String>) -> StoreError {
    StoreError::VaultRefused(reason.into())
}

/// Whether the file at `path` is an encrypted company file.
///
/// # Errors
/// [`StoreError::Io`] when the file cannot be read.
pub fn is_vault_file(path: &Path) -> Result<bool, StoreError> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).map_err(|e| io(path, e))?;
    let mut magic = [0u8; 8];
    match f.read_exact(&mut magic) {
        Ok(()) => Ok(&magic == VAULT_MAGIC),
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(io(path, e)),
    }
}

fn derive(
    secret: &[u8],
    salt: &[u8],
    m: u32,
    t: u32,
    p: u32,
) -> Result<Zeroizing<[u8; 32]>, StoreError> {
    let params = Params::new(m, t, p, Some(32)).map_err(|e| refused(e.to_string()))?;
    let mut out = Zeroizing::new([0u8; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(secret, salt, out.as_mut())
        .map_err(|e| refused(e.to_string()))?;
    Ok(out)
}

/// The recovery key's 32 bytes from what the user typed.
fn recovery_bytes(text: &str) -> Result<Zeroizing<Vec<u8>>, StoreError> {
    let digits: Zeroizing<String> = Zeroizing::new(
        text.chars()
            .filter(|c| !c.is_whitespace() && *c != '-')
            .collect(),
    );
    let bytes = hex::decode(digits.as_bytes())
        .map_err(|_| refused("the recovery key is not 64 hexadecimal digits"))?;
    if bytes.len() != 32 {
        return Err(refused("the recovery key is not 64 hexadecimal digits"));
    }
    Ok(Zeroizing::new(bytes))
}

fn format_recovery(bytes: &[u8; 32]) -> RecoveryKey {
    let hex = Zeroizing::new(hex::encode(bytes));
    let groups: Vec<&str> = hex
        .as_bytes()
        .chunks(4)
        .filter_map(|c| std::str::from_utf8(c).ok())
        .collect();
    RecoveryKey(Zeroizing::new(groups.join("-")))
}

fn cipher(key: &[u8; 32]) -> XChaCha20Poly1305 {
    XChaCha20Poly1305::new(key.into())
}

/// Wraps `data_key` under `secret` into one slot.
fn wrap(params: &[u8], secret: &[u8], data_key: &[u8; 32]) -> Result<Vec<u8>, StoreError> {
    let mut salt = [0u8; SALT];
    OsRng.fill_bytes(&mut salt);
    let kek = derive(secret, &salt, M_KIB, T_COST, P_LANES)?;
    let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
    let wrapped = cipher(&kek)
        .encrypt(
            &nonce,
            Payload {
                msg: data_key,
                aad: params,
            },
        )
        .map_err(|_| refused("the key could not be wrapped"))?;
    let mut slot = Vec::with_capacity(SLOT);
    slot.extend_from_slice(&salt);
    slot.extend_from_slice(&nonce);
    slot.extend_from_slice(&wrapped);
    Ok(slot)
}

fn unwrap_slot(
    params: &[u8],
    slot: &[u8],
    secret: &[u8],
) -> Result<Zeroizing<[u8; 32]>, StoreError> {
    let (m, t, p) = read_params(params)?;
    let salt = slot
        .get(..SALT)
        .ok_or_else(|| refused("the file is damaged"))?;
    let nonce = slot
        .get(SALT..SALT + NONCE)
        .ok_or_else(|| refused("the file is damaged"))?;
    let wrapped = slot
        .get(SALT + NONCE..SLOT)
        .ok_or_else(|| refused("the file is damaged"))?;
    let kek = derive(secret, salt, m, t, p)?;
    let key = Zeroizing::new(
        cipher(&kek)
            .decrypt(
                XNonce::from_slice(nonce),
                Payload {
                    msg: wrapped,
                    aad: params,
                },
            )
            .map_err(|_| refused("the password or recovery key is not right"))?,
    );
    let mut out = Zeroizing::new([0u8; 32]);
    if key.len() != 32 {
        return Err(refused("the file is damaged"));
    }
    out.copy_from_slice(&key);
    Ok(out)
}

/// The costs in a header, refused when they are far above what this program writes: nothing is
/// allocated for them then.
fn read_params(params: &[u8]) -> Result<(u32, u32, u32), StoreError> {
    let word = |at: usize| -> Result<u32, StoreError> {
        params
            .get(at..at + 4)
            .and_then(|b| <[u8; 4]>::try_from(b).ok())
            .map(u32::from_le_bytes)
            .ok_or_else(|| refused("the file is damaged"))
    };
    let (m, t, p) = (word(8)?, word(12)?, word(16)?);
    if m > MAX_M_KIB || t > MAX_T_COST || p > MAX_P_LANES {
        return Err(refused(
            "the file asks for far more memory or time to unlock than this program ever sets, so \
             it is damaged or was changed outside this program",
        ));
    }
    Ok((m, t, p))
}

fn params_bytes() -> Vec<u8> {
    let mut v = Vec::with_capacity(PARAMS_LEN);
    v.extend_from_slice(VAULT_MAGIC);
    v.extend_from_slice(&M_KIB.to_le_bytes());
    v.extend_from_slice(&T_COST.to_le_bytes());
    v.extend_from_slice(&P_LANES.to_le_bytes());
    v
}

/// The database image of `conn`, copied through SQLite's backup API into a private in-memory
/// database (so `conn` is only read), with the header marked as a rollback-journal database so
/// the image opens writable in memory.
pub(crate) fn image_of(conn: &Connection) -> Result<Zeroizing<Vec<u8>>, StoreError> {
    let mut copy = Connection::open_in_memory()?;
    {
        let backup = rusqlite::backup::Backup::new(conn, &mut copy)?;
        backup.run_to_completion(i32::MAX, std::time::Duration::ZERO, None)?;
    }
    let data = copy.serialize(MAIN_DB)?;
    let mut image = Zeroizing::new(data.to_vec());
    // Bytes 18 and 19 are the file format write and read versions: 2 is WAL, 1 legacy.
    if let Some(versions) = image.get_mut(18..20) {
        versions.copy_from_slice(&[1, 1]);
    }
    Ok(image)
}

fn seal(header: &[u8], data_key: &[u8; 32], image: &[u8]) -> Result<Vec<u8>, StoreError> {
    let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
    let body = cipher(data_key)
        .encrypt(
            &nonce,
            Payload {
                msg: image,
                aad: header,
            },
        )
        .map_err(|_| refused("the company could not be encrypted"))?;
    let mut out = Vec::with_capacity(header.len() + NONCE + body.len());
    out.extend_from_slice(header);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&body);
    Ok(out)
}

/// The database image in a vault file's bytes, decrypted with `data_key`.
fn decrypt_body(bytes: &[u8], data_key: &[u8; 32]) -> Result<Zeroizing<Vec<u8>>, StoreError> {
    let header = bytes
        .get(..HEADER)
        .ok_or_else(|| refused("the file is damaged"))?;
    let nonce = bytes
        .get(HEADER..HEADER + NONCE)
        .ok_or_else(|| refused("the file is damaged"))?;
    let body = bytes.get(HEADER + NONCE..).unwrap_or_default();
    Ok(Zeroizing::new(
        cipher(data_key)
            .decrypt(
                XNonce::from_slice(nonce),
                Payload {
                    msg: body,
                    aad: header,
                },
            )
            .map_err(|_| refused("the file is damaged or was changed outside this program"))?,
    ))
}

fn sha(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// Makes this connection the only one on its plain file and keeps every other from writing until
/// it is closed: leaving WAL mode fails while another connection is open, and the shared lock that
/// exclusive locking mode never gives back stops a later one from writing.
fn keep_others_out(conn: &Connection) -> Result<(), StoreError> {
    let busy = || {
        let path = conn.path().unwrap_or("the company file").to_owned();
        StoreError::FileBusy(path)
    };
    let settled = (|| {
        conn.query_row("PRAGMA journal_mode = DELETE", [], |_| Ok(()))?;
        conn.query_row("PRAGMA locking_mode = EXCLUSIVE", [], |_| Ok(()))?;
        conn.query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))?;
        // Another program could have opened the file, and put it back in WAL mode, before the
        // read above took the lock.
        conn.query_row("PRAGMA journal_mode", [], |r| r.get::<_, String>(0))
    })();
    match settled {
        Ok(mode) if mode.eq_ignore_ascii_case("delete") => Ok(()),
        Ok(_) => Err(busy()),
        Err(e) => {
            let e = StoreError::from(e);
            Err(if e.is_in_use() { busy() } else { e })
        }
    }
}

/// Undoes [`keep_others_out`].
fn let_others_in(conn: &Connection) -> Result<(), StoreError> {
    conn.query_row("PRAGMA locking_mode = NORMAL", [], |_| Ok(()))?;
    // The lock is given back at the next read.
    conn.query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))?;
    crate::schema::configure(conn)
}

/// Settings of an in-memory company database.
pub(crate) fn configure_memory(conn: &Connection) -> Result<(), StoreError> {
    conn.pragma_update(None, "foreign_keys", true)?;
    conn.pragma_update(None, "temp_store", "MEMORY")?;
    Ok(())
}

/// A plain company encrypted beside its file, not yet in its place.
struct Sealed {
    part: PathBuf,
    bytes: Vec<u8>,
    header: Vec<u8>,
    data_key: Zeroizing<[u8; 32]>,
    recovery: RecoveryKey,
    memory: Connection,
}

/// Encrypts the whole database of `conn`, whose file is `path`, into a new file beside it.
fn seal_whole(conn: &Connection, path: &Path, password: &str) -> Result<Sealed, StoreError> {
    let image = image_of(conn)?;
    let mut data_key = Zeroizing::new([0u8; 32]);
    OsRng.fill_bytes(data_key.as_mut());
    let mut recovery = Zeroizing::new([0u8; 32]);
    OsRng.fill_bytes(recovery.as_mut());
    let params = params_bytes();
    let mut header = params.clone();
    header.extend_from_slice(&wrap(&params, password.as_bytes(), &data_key)?);
    header.extend_from_slice(&wrap(&params, recovery.as_ref(), &data_key)?);
    let sealed = seal(&header, &data_key, &image)?;
    let mut memory = Connection::open_in_memory()?;
    memory.deserialize_read_exact(MAIN_DB, Cursor::new(image.as_slice()), image.len(), false)?;
    configure_memory(&memory)?;
    let part = write_part(&real_path(path), &sealed)?;
    Ok(Sealed {
        part,
        bytes: sealed,
        header,
        data_key,
        recovery: format_recovery(&recovery),
        memory,
    })
}

impl SqliteStore {
    /// Whether this store is an open vault.
    #[must_use]
    pub fn is_vault(&self) -> bool {
        self.vault.is_some()
    }

    /// Encrypts this company file in place with `password`; the store is then a vault, held in
    /// memory. Returns the recovery key, which is shown once and never stored.
    ///
    /// The plain file and its `-wal` and `-shm` files are deleted (not overwritten on disk).
    ///
    /// # Errors
    /// [`StoreError::VaultRefused`] for an empty password or a store that is already a vault;
    /// [`StoreError::FileBusy`] when another program has the file open (what it saved while the
    /// file is replaced would be lost);
    /// [`StoreError::Sqlite`] or [`StoreError::Io`] when the image cannot be taken or written.
    pub fn convert_to_vault(&mut self, password: &str) -> Result<RecoveryKey, StoreError> {
        if self.vault.is_some() {
            return Err(refused("this company file is already encrypted"));
        }
        if password.is_empty() {
            return Err(refused("the vault password is empty"));
        }
        keep_others_out(&self.conn)
            .and_then(|()| seal_whole(&self.conn, &self.path, password))
            .inspect_err(|_| {
                if let Err(back) = let_others_in(&self.conn) {
                    tracing::warn!(error = %back, "the plain company file stays locked");
                }
            })
            .and_then(|made| self.become_vault(made))
    }

    /// Puts the encrypted file in the place of the plain one and goes on from memory.
    fn become_vault(&mut self, made: Sealed) -> Result<RecoveryKey, StoreError> {
        // Close the plain connection first: Windows does not replace an open file, and nothing
        // may reopen the plain pages.
        drop(std::mem::replace(&mut self.conn, made.memory));
        if let Err(e) = replace_with(&real_path(&self.path), &made.part) {
            // The plain file is still in place: go back to it, so the store keeps saving there.
            match crate::schema::reopen_plain(&self.path) {
                Ok(conn) => self.conn = conn,
                Err(reopen) => {
                    tracing::warn!(error = %reopen, "could not reopen the plain company file");
                    let vault = VaultState::new(made.data_key, made.header, &[]);
                    vault.fail();
                    self.vault = Some(vault);
                }
            }
            return Err(e);
        }
        remove_if_there(&sibling(&self.path, "-wal"));
        remove_if_there(&sibling(&self.path, "-shm"));
        self.vault = Some(VaultState::new(made.data_key, made.header, &made.bytes));
        Ok(made.recovery)
    }

    /// Opens an encrypted company file with its password or recovery key. The books are
    /// decrypted into memory only.
    ///
    /// # Errors
    /// [`StoreError::VaultRefused`] for a wrong password or key, or a damaged file;
    /// [`StoreError::NotACompanyFile`] when the file is not a vault; the errors of reading it.
    pub fn open_vault(path: &Path, secret: VaultSecret<'_>) -> Result<SqliteStore, StoreError> {
        let bytes = std::fs::read(path).map_err(|e| io(path, e))?;
        if bytes.get(..8) != Some(VAULT_MAGIC.as_slice()) {
            return Err(StoreError::NotACompanyFile(path.display().to_string()));
        }
        let header = bytes
            .get(..HEADER)
            .ok_or_else(|| refused("the file is damaged"))?;
        let params = header
            .get(..PARAMS_LEN)
            .ok_or_else(|| refused("the file is damaged"))?;
        let data_key = match secret {
            VaultSecret::Password(p) => unwrap_slot(
                params,
                header
                    .get(PARAMS_LEN..PARAMS_LEN + SLOT)
                    .unwrap_or_default(),
                p.as_bytes(),
            )?,
            VaultSecret::RecoveryKey(k) => unwrap_slot(
                params,
                header.get(PARAMS_LEN + SLOT..HEADER).unwrap_or_default(),
                &recovery_bytes(k)?,
            )?,
        };
        let image = decrypt_body(&bytes, &data_key)?;
        let mut conn = Connection::open_in_memory()?;
        conn.deserialize_read_exact(MAIN_DB, Cursor::new(image.as_slice()), image.len(), false)?;
        configure_memory(&conn)?;
        let found = crate::schema::read_version(&conn, path)?;
        crate::schema::refuse_too_new(found)?;
        let migrated = crate::schema::migrate(&mut conn, found)?;
        let store = SqliteStore {
            conn,
            path: path.to_path_buf(),
            keeps_checkpoints: false,
            vault: Some(VaultState::new(data_key, header.to_vec(), &bytes)),
        };
        store.require_company_row(path)?;
        if migrated {
            store.persist()?;
        }
        Ok(store)
    }

    /// Sets a new vault password; the recovery key keeps working.
    ///
    /// # Errors
    /// [`StoreError::VaultRefused`] when this store is not a vault or the password is empty;
    /// the errors of [`SqliteStore::persist`].
    pub fn change_vault_password(&self, password: &str) -> Result<(), StoreError> {
        let Some(vault) = &self.vault else {
            return Err(refused("this company file is not encrypted"));
        };
        if password.is_empty() {
            return Err(refused("the vault password is empty"));
        }
        let params = params_bytes();
        let slot = wrap(&params, password.as_bytes(), &vault.data_key)?;
        let turn = self.begin_write()?;
        {
            let mut header = vault.header.lock().map_err(|_| refused(NOT_SAVED))?;
            if header.get(..PARAMS_LEN) != Some(params.as_slice()) {
                return Err(refused(
                    "this vault uses other cost settings; it cannot be rekeyed here",
                ));
            }
            if let Some(s) = header.get_mut(PARAMS_LEN..PARAMS_LEN + SLOT) {
                s.copy_from_slice(&slot);
            }
        }
        self.finish_write(turn)
    }

    /// Writes an encrypted copy of this vault to `path` (a backup). Plain stores use
    /// `VACUUM INTO` instead.
    ///
    /// # Errors
    /// As [`SqliteStore::persist`]; the errors of [`crate::check::check_copy`].
    pub(crate) fn write_vault_copy(&self, path: &Path) -> Result<(), StoreError> {
        let Some(vault) = &self.vault else {
            return Err(refused("this company file is not encrypted"));
        };
        let header = vault.header.lock().map_err(|_| refused(NOT_SAVED))?.clone();
        let image = image_of(&self.conn)?;
        let sealed = seal(&header, &vault.data_key, &image)?;
        write_flushed(path, &sealed, false)?;
        // Read the copy back, decrypt it, compare its newest event with this company's and check
        // it as a plain backup is checked.
        let written = std::fs::read(path).map_err(|e| io(path, e))?;
        let copy = decrypt_body(&written, &vault.data_key)?;
        let mut conn = Connection::open_in_memory()?;
        conn.deserialize_read_exact(MAIN_DB, Cursor::new(copy.as_slice()), copy.len(), true)?;
        if crate::backup::chain_head(&conn)? != crate::backup::chain_head(&self.conn)? {
            return Err(StoreError::Encoding(
                "backup verification failed: the encrypted copy's newest event differs".to_owned(),
            ));
        }
        crate::check::check_copy(&SqliteStore {
            conn,
            path: path.to_path_buf(),
            keeps_checkpoints: false,
            vault: None,
        })
    }

    /// Starts a write. For a vault: takes the lock, then refuses when another program wrote the
    /// file, or an earlier change could not be saved. Nothing is changed on error, so the caller
    /// asks before it changes the database in memory. Free for a plain store.
    ///
    /// # Errors
    /// [`StoreError::VaultRefused`] as above; [`StoreError::FileBusy`] while another program is
    /// writing; [`StoreError::NoLock`] when the lock cannot be used; [`StoreError::Io`] when the
    /// file cannot be read.
    pub(crate) fn begin_write(&self) -> Result<WriteTurn, StoreError> {
        let Some(vault) = &self.vault else {
            return Ok(WriteTurn { _lock: None });
        };
        if vault.failed.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(refused(NOT_SAVED));
        }
        let lock_file = sibling(&real_path(&self.path), ".vault-lock");
        let lock = FileLock::take(&lock_file, LOCK_WAIT)
            .map_err(|source| StoreError::NoLock {
                path: lock_file.display().to_string(),
                source,
            })?
            .ok_or_else(|| StoreError::FileBusy(self.path.display().to_string()))?;
        let last = *vault.last_written.lock().map_err(|_| refused(NOT_SAVED))?;
        self.check_unchanged(last)?;
        // Asked before the database in memory changes: a change that cannot reach the file would
        // stop every later one until the company is opened again.
        self.folder_takes_a_file()?;
        Ok(WriteTurn { _lock: Some(lock) })
    }

    /// Whether a new file can be made beside this one, as every save of an encrypted file does.
    ///
    /// # Errors
    /// [`StoreError::Io`] when it cannot.
    pub(crate) fn folder_takes_a_file(&self) -> Result<(), StoreError> {
        let probe = write_part(&real_path(&self.path), &[])?;
        remove_if_there(&probe);
        Ok(())
    }

    fn check_unchanged(&self, last: [u8; 32]) -> Result<(), StoreError> {
        let on_disk = std::fs::read(&self.path).map_err(|e| io(&self.path, e))?;
        if sha(&on_disk) != last {
            return Err(refused(CHANGED_ELSEWHERE));
        }
        Ok(())
    }

    /// Ends the write `turn` began: re-encrypts the whole database and replaces the vault file.
    /// Does nothing for a plain store. Every write of the store calls it, and reports the change
    /// as saved only when it returns `Ok`.
    ///
    /// # Errors
    /// As [`SqliteStore::persist`].
    pub(crate) fn finish_write(&self, turn: WriteTurn) -> Result<(), StoreError> {
        let Some(vault) = &self.vault else {
            return Ok(());
        };
        let result = self.replace_file(vault);
        if result.is_err() {
            // The change is in memory but not in the file: refuse everything after it, so no
            // later write builds on books that were never saved.
            vault.fail();
        }
        drop(turn);
        result
    }

    /// Re-encrypts the whole database and replaces the vault file. Does nothing for a plain
    /// store.
    ///
    /// # Errors
    /// [`StoreError::VaultRefused`] when the file on disk is not the one this store last wrote
    /// (another program wrote it); [`StoreError::FileBusy`] or [`StoreError::NoLock`] when the
    /// lock cannot be had; [`StoreError::Io`] or [`StoreError::Sqlite`].
    pub fn persist(&self) -> Result<(), StoreError> {
        match self.begin_write() {
            Ok(turn) => self.finish_write(turn),
            Err(e) => {
                if let Some(vault) = &self.vault {
                    vault.fail();
                }
                Err(e)
            }
        }
    }

    /// Replaces the file. The caller holds the lock.
    fn replace_file(&self, vault: &VaultState) -> Result<(), StoreError> {
        let header = vault.header.lock().map_err(|_| refused(NOT_SAVED))?.clone();
        let sealed = seal(&header, &vault.data_key, &image_of(&self.conn)?)?;
        let mut last = vault.last_written.lock().map_err(|_| refused(NOT_SAVED))?;
        let path = real_path(&self.path);
        remove_old_parts(&path);
        let part = write_part(&path, &sealed)?;
        // Asked again as late as can be, for a writer that takes no lock (an older build).
        self.check_unchanged(*last)
            .inspect_err(|_| remove_if_there(&part))?;
        #[cfg(test)]
        race::between_check_and_replacement();
        replace_with(&path, &part)?;
        *last = sha(&sealed);
        Ok(())
    }
}

#[cfg(test)]
#[path = "vault_race.rs"]
mod race;

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic, reason = "tests")]

    use super::*;

    #[test]
    fn a_recovery_key_reads_back_whatever_the_grouping() {
        let mut b = [0u8; 32];
        b[0] = 0xab;
        b[31] = 0x01;
        let key = format_recovery(&b);
        assert_eq!(key.expose().len(), 64 + 15);
        assert_eq!(
            recovery_bytes(key.expose()).unwrap().as_slice(),
            b.as_slice()
        );
        let spaced = key.expose().replace('-', " ");
        assert_eq!(recovery_bytes(&spaced).unwrap().as_slice(), b.as_slice());
        assert!(recovery_bytes("abc").is_err());
    }

    #[test]
    fn debug_never_shows_a_secret() {
        let key = format_recovery(&[7u8; 32]);
        assert_eq!(format!("{key:?}"), "RecoveryKey(<hidden>)");
        assert_eq!(
            format!("{:?}", VaultSecret::Password("pw")),
            "Password(<hidden>)"
        );
    }
}
