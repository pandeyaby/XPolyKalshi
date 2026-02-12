use anyhow::{Context, Result};
use base64::Engine;
use rsa::pkcs8::DecodePrivateKey;
use rsa::signature::RandomizedSigner;
use rsa::signature::SignatureEncoding;
use rsa::{pss::SigningKey, RsaPrivateKey};
use sha2::Sha256;
use std::fs;

pub struct KalshiAuth {
    pub api_key_id: String,
    signing_key: SigningKey<Sha256>,
}

impl KalshiAuth {
    pub fn from_pem_file(api_key_id: String, pem_path: &str) -> Result<Self> {
        let pem = fs::read_to_string(pem_path)
            .with_context(|| format!("failed reading KALSHI_PRIVATE_KEY_PATH: {}", pem_path))?;
        let private_key = RsaPrivateKey::from_pkcs8_pem(&pem)
            .context("failed to parse Kalshi private key (expected PKCS#8 PEM)")?;
        let signing_key = SigningKey::<Sha256>::new(private_key);

        Ok(Self {
            api_key_id,
            signing_key,
        })
    }

    pub fn signed_headers(
        &self,
        method: &str,
        path_with_optional_query: &str,
    ) -> Result<[(String, String); 3]> {
        let timestamp = chrono::Utc::now().timestamp_millis().to_string();
        let path_for_sig = path_with_optional_query
            .split('?')
            .next()
            .unwrap_or(path_with_optional_query);
        let message = format!("{}{}{}", timestamp, method.to_uppercase(), path_for_sig);

        let mut rng = rand::thread_rng();
        let signature = self.signing_key.sign_with_rng(&mut rng, message.as_bytes());
        let signature_b64 = base64::engine::general_purpose::STANDARD.encode(signature.to_vec());

        Ok([
            ("KALSHI-ACCESS-KEY".to_string(), self.api_key_id.clone()),
            ("KALSHI-ACCESS-TIMESTAMP".to_string(), timestamp),
            ("KALSHI-ACCESS-SIGNATURE".to_string(), signature_b64),
        ])
    }
}
