use std::sync::OnceLock;

use hmac::{Hmac, KeyInit, Mac};
use jsonwebtoken::{
    Algorithm, AlgorithmFamily, DecodingKey, EncodingKey,
    crypto::{CryptoProvider, JwtSigner, JwtVerifier, KeyUtils},
    errors::{self, ErrorKind},
    signature::{self, Signer, Verifier},
};
use sha2::Sha256;

use crate::error::ApiError;

type HmacSha256 = Hmac<Sha256>;

static HMAC_PROVIDER: CryptoProvider = CryptoProvider {
    signer_factory,
    verifier_factory,
    key_utils: KeyUtils::new_unimplemented(),
};

static PROVIDER_INSTALLED: OnceLock<bool> = OnceLock::new();

pub(super) fn install_provider() -> Result<(), ApiError> {
    let installed = PROVIDER_INSTALLED.get_or_init(|| HMAC_PROVIDER.install_default().is_ok());

    if *installed {
        Ok(())
    } else {
        Err(ApiError::Internal(
            "JWT crypto provider initialization failed".to_string(),
        ))
    }
}

fn signer_factory(algorithm: &Algorithm, key: &EncodingKey) -> errors::Result<Box<dyn JwtSigner>> {
    if *algorithm != Algorithm::HS256 {
        return Err(ErrorKind::InvalidAlgorithm.into());
    }
    if key.family() != AlgorithmFamily::Hmac {
        return Err(ErrorKind::InvalidKeyFormat.into());
    }

    let signer =
        HmacSha256::new_from_slice(key.as_bytes()).map_err(|_| ErrorKind::InvalidKeyFormat)?;
    Ok(Box::new(HmacSha256Signer(signer)))
}

fn verifier_factory(
    algorithm: &Algorithm,
    key: &DecodingKey,
) -> errors::Result<Box<dyn JwtVerifier>> {
    if *algorithm != Algorithm::HS256 {
        return Err(ErrorKind::InvalidAlgorithm.into());
    }
    if key.family() != AlgorithmFamily::Hmac {
        return Err(ErrorKind::InvalidKeyFormat.into());
    }

    let verifier = HmacSha256::new_from_slice(key.try_get_as_bytes()?)
        .map_err(|_| ErrorKind::InvalidKeyFormat)?;
    Ok(Box::new(HmacSha256Verifier(verifier)))
}

struct HmacSha256Signer(HmacSha256);

impl Signer<Vec<u8>> for HmacSha256Signer {
    fn try_sign(&self, message: &[u8]) -> Result<Vec<u8>, signature::Error> {
        let mut signer = self.0.clone();
        signer.update(message);
        Ok(signer.finalize().into_bytes().to_vec())
    }
}

impl JwtSigner for HmacSha256Signer {
    fn algorithm(&self) -> Algorithm {
        Algorithm::HS256
    }
}

struct HmacSha256Verifier(HmacSha256);

impl Verifier<Vec<u8>> for HmacSha256Verifier {
    fn verify(&self, message: &[u8], signature: &Vec<u8>) -> Result<(), signature::Error> {
        let mut verifier = self.0.clone();
        verifier.update(message);
        verifier
            .verify_slice(signature)
            .map_err(|_| signature::Error::new())
    }
}

impl JwtVerifier for HmacSha256Verifier {
    fn algorithm(&self) -> Algorithm {
        Algorithm::HS256
    }
}
