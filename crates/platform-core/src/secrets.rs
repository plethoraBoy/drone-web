//! Reversible encryption for integration credentials.
//!
//! Credentials that must be presented back to a vendor (API tokens, passwords)
//! cannot be stored as one-way hashes. They are sealed with AES-256-GCM using a
//! key from `CREDENTIAL_ENCRYPTION_KEY` (base64 or 64-char hex, 32 bytes).
//! Ciphertext format: `v1:<base64(nonce || ciphertext+tag)>`.
//!
//! In development a key is derived from `JWT_SECRET` so local stacks work with
//! no extra setup. Production deployments must set the key explicitly
//! (ops-service refuses to boot without it, see `main`).

use crate::{ApiError, ApiResult, Config};
use base64::Engine;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM, NONCE_LEN};
use ring::rand::{SecureRandom, SystemRandom};

pub const CIPHERTEXT_PREFIX: &str = "v1:";

fn b64() -> base64::engine::general_purpose::GeneralPurpose {
    base64::engine::general_purpose::STANDARD
}

fn hex_decode(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}

fn key_bytes(cfg: &Config) -> ApiResult<[u8; 32]> {
    match cfg
        .credential_key
        .as_deref()
        .filter(|v| !v.trim().is_empty())
    {
        Some(raw) => {
            let raw = raw.trim();
            let decoded = if raw.len() == 64 && raw.bytes().all(|b| b.is_ascii_hexdigit()) {
                hex_decode(raw)
            } else {
                b64()
                    .decode(raw)
                    .or_else(|_| base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(raw))
                    .ok()
            }
            .ok_or_else(|| {
                ApiError::Validation(
                    "CREDENTIAL_ENCRYPTION_KEY must be 32 bytes encoded as base64 or hex".into(),
                )
            })?;
            decoded.try_into().map_err(|_| {
                ApiError::Validation("CREDENTIAL_ENCRYPTION_KEY must decode to 32 bytes".into())
            })
        }
        None if !cfg.is_production() => {
            // Development-only fallback, deterministic per JWT secret.
            let digest = ring::digest::digest(&ring::digest::SHA256, cfg.jwt_secret.as_bytes());
            let mut key = [0u8; 32];
            key.copy_from_slice(digest.as_ref());
            Ok(key)
        }
        None => Err(ApiError::Unavailable(
            "credential encryption is not configured (CREDENTIAL_ENCRYPTION_KEY)".into(),
        )),
    }
}

fn sealing_key(cfg: &Config) -> ApiResult<LessSafeKey> {
    let key = key_bytes(cfg)?;
    let unbound = UnboundKey::new(&AES_256_GCM, &key)
        .map_err(|_| ApiError::Internal("invalid credential encryption key".into()))?;
    Ok(LessSafeKey::new(unbound))
}

/// Encrypt a credential for storage. Never log the input or the output.
pub fn encrypt_secret(cfg: &Config, plaintext: &str) -> ApiResult<String> {
    let key = sealing_key(cfg)?;
    let mut nonce_bytes = [0u8; NONCE_LEN];
    SystemRandom::new()
        .fill(&mut nonce_bytes)
        .map_err(|_| ApiError::Internal("random source unavailable".into()))?;
    let nonce = Nonce::assume_unique_for_key(nonce_bytes);
    let mut out = plaintext.as_bytes().to_vec();
    key.seal_in_place_append_tag(nonce, Aad::empty(), &mut out)
        .map_err(|_| ApiError::Internal("credential encryption failed".into()))?;
    let mut envelope = nonce_bytes.to_vec();
    envelope.extend_from_slice(&out);
    Ok(format!("{CIPHERTEXT_PREFIX}{}", b64().encode(envelope)))
}

/// Decrypt a stored credential. Returns an error for malformed or tampered
/// ciphertext rather than any partial plaintext.
pub fn decrypt_secret(cfg: &Config, stored: &str) -> ApiResult<String> {
    let encoded = stored
        .strip_prefix(CIPHERTEXT_PREFIX)
        .ok_or_else(|| ApiError::Validation("credential is not sealed ciphertext".into()))?;
    let envelope = b64()
        .decode(encoded)
        .map_err(|_| ApiError::Validation("credential ciphertext is malformed".into()))?;
    if envelope.len() <= NONCE_LEN {
        return Err(ApiError::Validation(
            "credential ciphertext is malformed".into(),
        ));
    }
    let (nonce_bytes, ciphertext) = envelope.split_at(NONCE_LEN);
    let nonce = Nonce::try_assume_unique_for_key(nonce_bytes)
        .map_err(|_| ApiError::Validation("credential nonce is malformed".into()))?;
    let key = sealing_key(cfg)?;
    let mut buf = ciphertext.to_vec();
    let plaintext = key
        .open_in_place(nonce, Aad::empty(), &mut buf)
        .map_err(|_| ApiError::Validation("credential could not be decrypted".into()))?;
    String::from_utf8(plaintext.to_vec())
        .map_err(|_| ApiError::Validation("credential is not valid UTF-8".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev_cfg() -> Config {
        let mut cfg = Config::from_env("test", 0);
        cfg.credential_key = Some(b64().encode([7u8; 32]));
        cfg
    }

    #[test]
    fn roundtrip_is_reversible_and_unique() {
        let cfg = dev_cfg();
        let a = encrypt_secret(&cfg, "vendor-api-token").unwrap();
        let b = encrypt_secret(&cfg, "vendor-api-token").unwrap();
        assert_ne!(a, b, "nonce must make ciphertext unique");
        assert!(!a.contains("vendor-api-token"));
        assert_eq!(decrypt_secret(&cfg, &a).unwrap(), "vendor-api-token");
        assert_eq!(decrypt_secret(&cfg, &b).unwrap(), "vendor-api-token");
    }

    #[test]
    fn wrong_key_and_tampering_are_rejected() {
        let cfg = dev_cfg();
        let sealed = encrypt_secret(&cfg, "secret").unwrap();
        let mut other = dev_cfg();
        other.credential_key = Some(b64().encode([9u8; 32]));
        assert!(decrypt_secret(&other, &sealed).is_err());
        let mut tampered = sealed.clone();
        tampered.pop();
        tampered.push(if sealed.ends_with('A') { 'B' } else { 'A' });
        assert!(decrypt_secret(&cfg, &tampered).is_err());
        assert!(decrypt_secret(&cfg, "plaintext").is_err());
    }

    #[test]
    fn hex_keys_are_accepted() {
        let mut cfg = dev_cfg();
        cfg.credential_key = Some("11".repeat(32));
        let sealed = encrypt_secret(&cfg, "x").unwrap();
        assert_eq!(decrypt_secret(&cfg, &sealed).unwrap(), "x");
    }
}
