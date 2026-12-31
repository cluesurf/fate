// ECDSA over RustCrypto p256, p384, p521, and k256 crates.
// Reached only through @fate/base/cryptography/ecdsa.
mod ecdsa {
    pub fn is_error<T>(outcome: Result<T, String>) -> bool {
        outcome.is_err()
    }

    pub fn error_message<T>(outcome: Result<T, String>) -> String {
        outcome.err().unwrap_or_default()
    }

    pub fn unwrap_bytes(outcome: Result<Vec<u8>, String>) -> Vec<u8> {
        outcome.unwrap_or_default()
    }

    pub fn unwrap_text(outcome: Result<String, String>) -> String {
        outcome.unwrap_or_default()
    }

    pub fn generate_private_pem(curve_name: String) -> Result<String, String> {
        match curve_name.as_str() {
            "p256" => {
                use p256::elliptic_curve::Generate;
                use p256::pkcs8::EncodePrivateKey;
                p256::SecretKey::generate()
                    .to_pkcs8_pem(p256::pkcs8::LineEnding::LF)
                    .map(|pem| pem.to_string())
                    .map_err(|_| "P-256 PKCS#8 encode failed".to_string())
            }
            "p384" => {
                use p384::elliptic_curve::Generate;
                use p384::pkcs8::EncodePrivateKey;
                p384::SecretKey::generate()
                    .to_pkcs8_pem(p384::pkcs8::LineEnding::LF)
                    .map(|pem| pem.to_string())
                    .map_err(|_| "P-384 PKCS#8 encode failed".to_string())
            }
            "p521" => {
                use p521::elliptic_curve::Generate;
                use p521::pkcs8::EncodePrivateKey;
                p521::SecretKey::generate()
                    .to_pkcs8_pem(p521::pkcs8::LineEnding::LF)
                    .map(|pem| pem.to_string())
                    .map_err(|_| "P-521 PKCS#8 encode failed".to_string())
            }
            "secp256k1" => {
                use k256::elliptic_curve::Generate;
                use k256::pkcs8::EncodePrivateKey;
                k256::SecretKey::generate()
                    .to_pkcs8_pem(k256::pkcs8::LineEnding::LF)
                    .map(|pem| pem.to_string())
                    .map_err(|_| "secp256k1 PKCS#8 encode failed".to_string())
            }
            other => Err(format!("unsupported ECDSA curve: {}", other)),
        }
    }

    pub fn derive_public_pem(private_key_pem: String) -> Result<String, String> {
        if let Ok(secret) =
            <p256::SecretKey as p256::pkcs8::DecodePrivateKey>::from_pkcs8_pem(&private_key_pem)
        {
            return <p256::PublicKey as p256::pkcs8::EncodePublicKey>::to_public_key_pem(
                &secret.public_key(),
                p256::pkcs8::LineEnding::LF,
            )
            .map_err(|_| "P-256 SPKI encode failed".to_string());
        }
        if let Ok(secret) =
            <p384::SecretKey as p384::pkcs8::DecodePrivateKey>::from_pkcs8_pem(&private_key_pem)
        {
            return <p384::PublicKey as p384::pkcs8::EncodePublicKey>::to_public_key_pem(
                &secret.public_key(),
                p384::pkcs8::LineEnding::LF,
            )
            .map_err(|_| "P-384 SPKI encode failed".to_string());
        }
        if let Ok(secret) =
            <p521::SecretKey as p521::pkcs8::DecodePrivateKey>::from_pkcs8_pem(&private_key_pem)
        {
            return <p521::PublicKey as p521::pkcs8::EncodePublicKey>::to_public_key_pem(
                &secret.public_key(),
                p521::pkcs8::LineEnding::LF,
            )
            .map_err(|_| "P-521 SPKI encode failed".to_string());
        }
        if let Ok(secret) =
            <k256::SecretKey as k256::pkcs8::DecodePrivateKey>::from_pkcs8_pem(&private_key_pem)
        {
            return <k256::PublicKey as k256::pkcs8::EncodePublicKey>::to_public_key_pem(
                &secret.public_key(),
                k256::pkcs8::LineEnding::LF,
            )
            .map_err(|_| "secp256k1 SPKI encode failed".to_string());
        }
        Err("invalid ECDSA private key PEM".to_string())
    }

    pub fn sign_bytes(
        curve_name: String,
        private_key_pem: String,
        message: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        match curve_name.as_str() {
            "p256" => {
                use p256::ecdsa::signature::Signer;
                let secret = <p256::SecretKey as p256::pkcs8::DecodePrivateKey>::from_pkcs8_pem(
                    &private_key_pem,
                )
                .map_err(|_| "invalid P-256 private key PEM".to_string())?;
                let signer = p256::ecdsa::SigningKey::from(secret);
                let signature: p256::ecdsa::DerSignature = signer.sign(&message);
                Ok(signature.as_bytes().to_vec())
            }
            "p384" => {
                use p384::ecdsa::signature::Signer;
                let secret = <p384::SecretKey as p384::pkcs8::DecodePrivateKey>::from_pkcs8_pem(
                    &private_key_pem,
                )
                .map_err(|_| "invalid P-384 private key PEM".to_string())?;
                let signer = p384::ecdsa::SigningKey::from(secret);
                let signature: p384::ecdsa::DerSignature = signer.sign(&message);
                Ok(signature.as_bytes().to_vec())
            }
            "p521" => {
                use p521::ecdsa::signature::Signer;
                let secret = <p521::SecretKey as p521::pkcs8::DecodePrivateKey>::from_pkcs8_pem(
                    &private_key_pem,
                )
                .map_err(|_| "invalid P-521 private key PEM".to_string())?;
                let signer = p521::ecdsa::SigningKey::from_bytes(&secret.to_bytes())
                    .map_err(|_| "invalid P-521 signing scalar".to_string())?;
                let signature: p521::ecdsa::Signature = signer.sign(&message);
                Ok(signature.to_der().as_bytes().to_vec())
            }
            "secp256k1" => {
                use k256::ecdsa::signature::Signer;
                let secret = <k256::SecretKey as k256::pkcs8::DecodePrivateKey>::from_pkcs8_pem(
                    &private_key_pem,
                )
                .map_err(|_| "invalid secp256k1 private key PEM".to_string())?;
                let signer = k256::ecdsa::SigningKey::from(secret);
                let signature: k256::ecdsa::DerSignature = signer.sign(&message);
                Ok(signature.as_bytes().to_vec())
            }
            other => Err(format!("unsupported ECDSA curve: {}", other)),
        }
    }

    pub fn verify_bytes(
        curve_name: String,
        public_key_pem: String,
        message: Vec<u8>,
        signature: Vec<u8>,
    ) -> bool {
        match curve_name.as_str() {
            "p256" => {
                use p256::ecdsa::signature::Verifier;
                match (
                    <p256::PublicKey as p256::pkcs8::DecodePublicKey>::from_public_key_pem(
                        &public_key_pem,
                    ),
                    p256::ecdsa::DerSignature::try_from(signature.as_slice()),
                ) {
                    (Ok(key), Ok(sig)) => {
                        p256::ecdsa::VerifyingKey::from(key).verify(&message, &sig).is_ok()
                    }
                    _ => false,
                }
            }
            "p384" => {
                use p384::ecdsa::signature::Verifier;
                match (
                    <p384::PublicKey as p384::pkcs8::DecodePublicKey>::from_public_key_pem(
                        &public_key_pem,
                    ),
                    p384::ecdsa::DerSignature::try_from(signature.as_slice()),
                ) {
                    (Ok(key), Ok(sig)) => {
                        p384::ecdsa::VerifyingKey::from(key).verify(&message, &sig).is_ok()
                    }
                    _ => false,
                }
            }
            "p521" => {
                use p521::ecdsa::signature::Verifier;
                match (
                    <p521::PublicKey as p521::pkcs8::DecodePublicKey>::from_public_key_pem(
                        &public_key_pem,
                    ),
                    p521::ecdsa::Signature::from_der(signature.as_slice()),
                ) {
                    (Ok(key), Ok(sig)) => {
                        p521::ecdsa::VerifyingKey::from_affine(*key.as_affine())
                            .map(|verifier| verifier.verify(&message, &sig).is_ok())
                            .unwrap_or(false)
                    }
                    _ => false,
                }
            }
            "secp256k1" => {
                use k256::ecdsa::signature::Verifier;
                match (
                    <k256::PublicKey as k256::pkcs8::DecodePublicKey>::from_public_key_pem(
                        &public_key_pem,
                    ),
                    k256::ecdsa::DerSignature::try_from(signature.as_slice()),
                ) {
                    (Ok(key), Ok(sig)) => {
                        k256::ecdsa::VerifyingKey::from(key).verify(&message, &sig).is_ok()
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }
}
