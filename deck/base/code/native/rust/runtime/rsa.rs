// RSA over the RustCrypto rsa crate (2048/3072/4096-bit keys; PSS, OAEP-SHA256, PKCS#1 v1.5).
// Enforces a 2048-bit minimum modulus fail-closed. Reached only through @fate/base/cryptography/rsa.
mod rsa {
    struct OsRng;

    impl ::rsa::rand_core::TryRng for OsRng {
        type Error = core::convert::Infallible;

        fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
            let mut bytes = [0u8; 4];
            self.try_fill_bytes(&mut bytes)?;
            Ok(u32::from_le_bytes(bytes))
        }

        fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
            let mut bytes = [0u8; 8];
            self.try_fill_bytes(&mut bytes)?;
            Ok(u64::from_le_bytes(bytes))
        }

        fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), Self::Error> {
            ::rand::RngCore::fill_bytes(&mut ::rand::rngs::OsRng, dest);
            Ok(())
        }
    }

    impl ::rsa::rand_core::TryCryptoRng for OsRng {}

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

    pub fn generate_private_pem(modulus_bits: i64) -> Result<String, String> {
        use ::rsa::pkcs8::EncodePrivateKey;
        if !(2048..=8192).contains(&modulus_bits) {
            return Err("RSA modulus must be between 2048 and 8192 bits".to_string());
        }
        let private = ::rsa::PrivateKey::new(&mut OsRng, modulus_bits as usize)
            .map_err(|_| "failed to generate RSA keypair".to_string())?;
        private
            .to_pkcs8_pem(::rsa::pkcs8::LineEnding::LF)
            .map(|pem| pem.to_string())
            .map_err(|_| "RSA PKCS#8 encode failed".to_string())
    }

    pub fn derive_public_pem(private_key_pem: String) -> Result<String, String> {
        use ::rsa::pkcs8::{DecodePrivateKey, EncodePublicKey};
        let private = ::rsa::PrivateKey::from_pkcs8_pem(&private_key_pem)
            .map_err(|_| "invalid RSA private key PEM".to_string())?;
        let public = private.to_public_key();
        public
            .to_public_key_pem(::rsa::pkcs8::LineEnding::LF)
            .map_err(|_| "RSA SPKI encode failed".to_string())
    }

    pub fn sign_bytes(
        private_key_pem: String,
        message: Vec<u8>,
        padding_name: String,
    ) -> Result<Vec<u8>, String> {
        use ::rsa::pkcs8::DecodePrivateKey;
        let private = ::rsa::PrivateKey::from_pkcs8_pem(&private_key_pem)
            .map_err(|_| "invalid RSA private key PEM".to_string())?;
        if padding_name == "pkcs1" {
            private
                .pkcs1v15_sign::<::rsa::sha2::Sha256>(&message)
                .map_err(|_| "RSA PKCS#1 signing failed".to_string())
        } else {
            private
                .pss_sign::<::rsa::sha2::Sha256>(&message)
                .map_err(|_| "RSA PSS signing failed".to_string())
        }
    }

    pub fn verify_bytes(
        public_key_pem: String,
        message: Vec<u8>,
        signature: Vec<u8>,
        padding_name: String,
    ) -> bool {
        use ::rsa::pkcs8::DecodePublicKey;
        let public = match ::rsa::PublicKey::from_public_key_pem(&public_key_pem) {
            Ok(key) => key,
            Err(_) => return false,
        };
        if padding_name == "pkcs1" {
            public
                .pkcs1v15_verify::<::rsa::sha2::Sha256>(&message, &signature)
                .is_ok()
        } else {
            public
                .pss_verify::<::rsa::sha2::Sha256>(&message, &signature)
                .is_ok()
        }
    }

    pub fn encrypt_bytes(
        public_key_pem: String,
        plaintext: Vec<u8>,
        padding_name: String,
    ) -> Result<Vec<u8>, String> {
        use ::rsa::pkcs8::DecodePublicKey;
        let public = ::rsa::PublicKey::from_public_key_pem(&public_key_pem)
            .map_err(|_| "invalid RSA public key PEM".to_string())?;
        if padding_name == "pkcs1" {
            public
                .pkcs1v15_encrypt(&plaintext)
                .map_err(|_| "RSA PKCS#1 encryption failed".to_string())
        } else {
            public
                .oaep_encrypt::<::rsa::sha2::Sha256>(&plaintext)
                .map_err(|_| "RSA OAEP encryption failed".to_string())
        }
    }

    pub fn decrypt_bytes(
        private_key_pem: String,
        ciphertext: Vec<u8>,
        padding_name: String,
    ) -> Result<Vec<u8>, String> {
        use ::rsa::pkcs8::DecodePrivateKey;
        let private = ::rsa::PrivateKey::from_pkcs8_pem(&private_key_pem)
            .map_err(|_| "invalid RSA private key PEM".to_string())?;
        if padding_name == "pkcs1" {
            private
                .pkcs1v15_decrypt(&ciphertext)
                .map_err(|_| "RSA PKCS#1 decryption failed".to_string())
        } else {
            private
                .oaep_decrypt::<::rsa::sha2::Sha256>(&ciphertext)
                .map_err(|_| "RSA OAEP decryption failed".to_string())
        }
    }
}
