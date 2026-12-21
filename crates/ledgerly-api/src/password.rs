//! Password hashing for company users (argon2id, PHC string format).
//!
//! Provenance: derived. The algorithm and its cost come from RFC 9106
//! (<https://www.rfc-editor.org/rfc/rfc9106.txt>, read 2026-11-27). Section 4 gives the SECOND
//! RECOMMENDED option, "Argon2id with t=3 iterations, p=4 lanes, m=2^(16) (64 MiB of RAM),
//! 128-bit salt, and 256-bit tag size", for hosts with less memory; a desktop accounting program
//! is such a host, so `params` uses exactly that. The known-answer test below checks the crate
//! against the RFC's own vector; the expected tag is copied from RFC 9106 section 5.3 (checked
//! byte by byte against the RFC text on 2026-11-27), not produced by this module.
//!
//! Passwords are never logged, never placed in an error message and never stored in the audit
//! log. [`Password`] hides its text from `Debug`. Only the PHC hash string is kept, and it is
//! kept outside the event log (see `users.rs`).

use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Version};
use rand_core::OsRng;

/// Why a password could not be hashed or checked.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PasswordError {
    /// The stored hash is not a PHC string this build can read. The password was not checked.
    #[error("the stored password hash is malformed")]
    MalformedHash,
    /// The stored hash asks for far more memory or time than this program ever sets. The password
    /// was not checked.
    #[error(
        "the stored password hash asks for far more memory or time than this program ever sets; \
         the file is damaged or was changed outside this program"
    )]
    TooCostly,
    /// The hashing step failed. The message never contains the password.
    #[error("the password could not be hashed")]
    Hashing,
}

/// Hashes `password` with a fresh random salt and returns the PHC string to store.
///
/// # Errors
/// [`PasswordError::Hashing`] when the operating system gives no randomness or the hashing
/// parameters are rejected.
pub fn hash_password(password: &str) -> Result<String, PasswordError> {
    let salt = SaltString::generate(&mut OsRng);
    let params = params().map_err(|_| PasswordError::Hashing)?;
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|_| PasswordError::Hashing)
}

/// Checks `password` against a PHC string written by [`hash_password`].
///
/// # Errors
/// [`PasswordError::MalformedHash`] when `stored` is not a PHC string, and
/// [`PasswordError::TooCostly`] when its cost is over four times what [`hash_password`] sets (256
/// MiB, 12 passes or 16 lanes), before anything is allocated for it. A wrong password is not an
/// error: it returns `Ok(false)`.
pub fn verify_password(password: &str, stored: &str) -> Result<bool, PasswordError> {
    let parsed = PasswordHash::new(stored).map_err(|_| PasswordError::MalformedHash)?;
    // The cost is read from the PHC string itself, so a hash written with other parameters
    // still verifies, up to the bound: a changed file could ask for terabytes.
    let cost = argon2::Params::try_from(&parsed).map_err(|_| PasswordError::MalformedHash)?;
    let own = params().map_err(|_| PasswordError::Hashing)?;
    if cost.m_cost() > own.m_cost().saturating_mul(4)
        || cost.t_cost() > own.t_cost().saturating_mul(4)
        || cost.p_cost() > own.p_cost().saturating_mul(4)
    {
        return Err(PasswordError::TooCostly);
    }
    Ok(Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok())
}

/// RFC 9106 section 4, second recommended option: t = 3, p = 4, m = 2^16 KiB, 32-byte tag.
///
/// # Errors
/// The crate's error when it rejects the parameters (it accepts these).
pub(crate) fn params() -> Result<argon2::Params, argon2::Error> {
    argon2::Params::new(1 << 16, 3, 4, Some(32))
}

/// A password as typed. Its `Debug` never shows the text, so a traced command or message cannot
/// leak it.
#[derive(Clone, PartialEq, Eq)]
pub struct Password(String);

impl Password {
    /// Wraps the typed text.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    /// The typed text, for hashing only.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Whether nothing was typed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl std::fmt::Debug for Password {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Password(<hidden>)")
    }
}

/// The raw argon2id output for the given inputs, with the RFC 9106 parameters. Used by the
/// known-answer test only.
#[cfg(test)]
fn raw_argon2id(
    password: &[u8],
    salt: &[u8],
    secret: &[u8],
    ad: &[u8],
    out_len: usize,
) -> Result<Vec<u8>, argon2::Error> {
    let mut builder = argon2::ParamsBuilder::new();
    builder
        .m_cost(32)
        .t_cost(3)
        .p_cost(4)
        .output_len(out_len)
        .data(argon2::AssociatedData::new(ad)?);
    let params = builder.build()?;
    let argon = Argon2::new_with_secret(secret, Algorithm::Argon2id, Version::V0x13, params)?;
    let mut out = vec![0u8; out_len];
    argon.hash_password_into(password, salt, &mut out)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RFC 9106 section 5.3 (Argon2id test vector, version 19): tag as printed in the RFC.
    #[test]
    fn crate_matches_rfc_9106_argon2id_vector() {
        let password = [0x01u8; 32];
        let salt = [0x02u8; 16];
        let secret = [0x03u8; 8];
        let ad = [0x04u8; 12];
        let expected: [u8; 32] = [
            0x0d, 0x64, 0x0d, 0xf5, 0x8d, 0x78, 0x76, 0x6c, 0x08, 0xc0, 0x37, 0xa3, 0x4a, 0x8b,
            0x53, 0xc9, 0xd0, 0x1e, 0xf0, 0x45, 0x2d, 0x75, 0xb6, 0x5e, 0xb5, 0x25, 0x20, 0xe9,
            0x6b, 0x01, 0xe6, 0x59,
        ];
        let got = raw_argon2id(&password, &salt, &secret, &ad, 32).unwrap();
        assert_eq!(got, expected.to_vec());
    }

    #[test]
    fn hash_then_verify_accepts_the_right_password_and_refuses_others() {
        let stored = hash_password("correct horse").unwrap();
        // provenance: derived, RFC 9106 section 4 second option (m=65536 KiB, t=3, p=4).
        assert!(
            stored.starts_with("$argon2id$v=19$m=65536,t=3,p=4$"),
            "{stored}"
        );
        assert_eq!(verify_password("correct horse", &stored), Ok(true));
        assert_eq!(verify_password("Correct horse", &stored), Ok(false));
        assert_eq!(verify_password("", &stored), Ok(false));
    }

    #[test]
    fn debug_of_a_password_hides_it() {
        let text = format!("{:?}", Password::new("s3cret-value"));
        assert!(!text.contains("s3cret"), "{text}");
    }

    #[test]
    fn each_hash_gets_its_own_salt() {
        let a = hash_password("same").unwrap();
        let b = hash_password("same").unwrap();
        assert_ne!(a, b);
    }

    #[test]
    fn a_malformed_stored_hash_is_an_error_not_a_refusal() {
        assert_eq!(
            verify_password("anything", "not-a-phc-string"),
            Err(PasswordError::MalformedHash)
        );
    }

    /// `derived`: four times m = 65536 KiB, t = 3 and p = 4 is 262144, 12 and 16; one more of any
    /// is refused, with the right password too.
    #[test]
    fn a_stored_hash_asking_for_far_more_than_we_set_is_refused_before_the_work() {
        let stored = hash_password("correct horse").unwrap();
        for cost in ["m=262145,t=3,p=4", "m=65536,t=13,p=4", "m=65536,t=3,p=17"] {
            let changed = stored.replace("m=65536,t=3,p=4", cost);
            assert_ne!(changed, stored);
            assert_eq!(
                verify_password("correct horse", &changed),
                Err(PasswordError::TooCostly),
                "{cost}"
            );
        }
    }

    #[test]
    fn the_error_text_never_contains_the_password() {
        let err = verify_password("s3cret-value", "garbage").unwrap_err();
        assert!(!err.to_string().contains("s3cret-value"));
    }
}
