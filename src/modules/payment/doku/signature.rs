use base64::prelude::*;
use hmac::{Hmac, KeyInit, Mac};
use rsa::PrivateKey;
use rsa::pkcs1::DecodeRsaPrivateKey;
use rsa::pkcs1v15::SigningKey;
use rsa::pkcs8::DecodePrivateKey;
use rsa::signature::{SignatureEncoding, Signer};
use serde_json::Value;
use sha2::{Digest, Sha256, Sha512};

/// The `X-SIGNATURE` of the B2B access token request: SHA256withRSA over `clientId|timestamp`, base64.
///
/// See <https://developers.doku.com/get-started-with-doku-api/signature-component/snap/asymmetric-signature>.
pub fn access_token_signature(client_id: &str, timestamp: &str, key: &PrivateKey) -> String {
    let signature = SigningKey::<Sha256>::new(key.clone()).sign(format!("{client_id}|{timestamp}").as_bytes());

    BASE64_STANDARD.encode(signature.to_bytes())
}

/// The `X-SIGNATURE` of transactions and notifications: HMAC-SHA512 with the client secret over
/// `METHOD:path:accessToken:lowercase(hex(sha256(minifiedBody))):timestamp`, base64.
///
/// See <https://developers.doku.com/get-started-with-doku-api/signature-component/snap/symmetric-signature>.
pub fn transaction_signature(
    method: &str,
    path: &str,
    access_token: &str,
    minified_body: &[u8],
    timestamp: &str,
    client_secret: &str,
) -> String {
    let body_hash = hex::encode(Sha256::digest(minified_body));
    let string_to_sign = [
        method.to_uppercase().as_str(),
        path,
        access_token,
        &body_hash,
        timestamp,
    ]
    .join(":");
    let mut mac = Hmac::<Sha512>::new_from_slice(client_secret.as_bytes()).expect("HMAC takes a key of any length");
    mac.update(string_to_sign.as_bytes());

    BASE64_STANDARD.encode(mac.finalize().into_bytes())
}

/// Encodes a body the same way for sending and for signing: compact, with slashes and HTML characters as they are.
pub fn minify(body: &Value) -> Vec<u8> {
    serde_json::to_vec(body).unwrap_or_default()
}

/// Reads an RSA key in PEM (PKCS#1 `RSA PRIVATE KEY`, PKCS#8 `PRIVATE KEY`, or PKCS#8 `ENCRYPTED PRIVATE KEY` with
/// the passphrase), or the file it names. A key with legacy PEM encryption (`Proc-Type: 4,ENCRYPTED`) must be
/// converted to PKCS#8 first: `openssl pkcs8 -topk8 -in old.pem -out new.pem`.
pub fn parse_private_key(key_or_path: &str, passphrase: &str) -> Result<PrivateKey, String> {
    let pem = if key_or_path.contains("-----BEGIN") {
        key_or_path.to_owned()
    } else {
        std::fs::read_to_string(key_or_path).map_err(|_| "The DOKU private key cannot be read.".to_owned())?
    };

    if pem.contains("Proc-Type: 4,ENCRYPTED") {
        return Err("The DOKU private key uses legacy PEM encryption; convert it to PKCS#8 with openssl.".into());
    }
    if pem.contains("BEGIN ENCRYPTED PRIVATE KEY") {
        return PrivateKey::from_pkcs8_encrypted_pem(&pem, passphrase.as_bytes())
            .map_err(|_| "The DOKU private key passphrase is wrong.".into());
    }
    if pem.contains("BEGIN RSA PRIVATE KEY") {
        return PrivateKey::from_pkcs1_pem(&pem).map_err(|_| "The DOKU private key cannot be parsed.".into());
    }

    PrivateKey::from_pkcs8_pem(&pem).map_err(|_| "The DOKU private key cannot be parsed or is not RSA.".into())
}

#[cfg(test)]
mod tests {
    use rsa::pkcs1::{EncodeRsaPrivateKey, LineEnding};
    use rsa::pkcs8::EncodePrivateKey;

    use super::*;

    #[test]
    fn reads_pkcs1_pkcs8_and_encrypted_pkcs8_keys() {
        let key = PrivateKey::new(&mut rand::rng(), 1024).unwrap();
        let pkcs1 = key.to_pkcs1_pem(LineEnding::LF).unwrap();
        let pkcs8 = key.to_pkcs8_pem(LineEnding::LF).unwrap();
        let encrypted = key.to_pkcs8_encrypted_pem("rahasia", LineEnding::LF).unwrap();

        assert_eq!(parse_private_key(&pkcs1, "").unwrap(), key);
        assert_eq!(parse_private_key(&pkcs8, "").unwrap(), key);
        assert_eq!(parse_private_key(&encrypted, "rahasia").unwrap(), key);
        assert!(parse_private_key(&encrypted, "salah").is_err());
        assert!(parse_private_key("-----BEGIN RSA PRIVATE KEY-----\nProc-Type: 4,ENCRYPTED\n", "x").is_err());
    }
}
