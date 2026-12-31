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

    pub fn generate_private_pem(modulus_bits: i64) -> String {
        use ::rsa::pkcs8::EncodePrivateKey;
        assert!(modulus_bits >= 2048, "RSA modulus must be at least 2048 bits");
        let private = ::rsa::PrivateKey::new(&mut OsRng, modulus_bits as usize)
            .expect("failed to generate RSA keypair");
        private
            .to_pkcs8_pem(::rsa::pkcs8::LineEnding::LF)
            .map(|pem| pem.to_string())
            .expect("RSA PKCS#8 encode failed")
    }

    pub fn derive_public_pem(private_key_pem: String) -> String {
        use ::rsa::pkcs8::{DecodePrivateKey, EncodePublicKey};
        let private = ::rsa::PrivateKey::from_pkcs8_pem(&private_key_pem)
            .expect("invalid RSA private key PEM");
        let public = private.to_public_key();
        public
            .to_public_key_pem(::rsa::pkcs8::LineEnding::LF)
            .expect("RSA SPKI encode failed")
    }

    pub fn sign_bytes(private_key_pem: String, message: Vec<u8>, padding_name: String) -> Vec<u8> {
        use ::rsa::pkcs8::DecodePrivateKey;
        let private = ::rsa::PrivateKey::from_pkcs8_pem(&private_key_pem)
            .expect("invalid RSA private key PEM");
        if padding_name == "pkcs1" {
            private
                .pkcs1v15_sign::<::rsa::sha2::Sha256>(&message)
                .expect("RSA PKCS#1 signing failed")
        } else {
            private
                .pss_sign::<::rsa::sha2::Sha256>(&message)
                .expect("RSA PSS signing failed")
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

    pub fn encrypt_bytes(public_key_pem: String, plaintext: Vec<u8>, padding_name: String) -> Vec<u8> {
        use ::rsa::pkcs8::DecodePublicKey;
        let public = ::rsa::PublicKey::from_public_key_pem(&public_key_pem)
            .expect("invalid RSA public key PEM");
        if padding_name == "pkcs1" {
            public
                .pkcs1v15_encrypt(&plaintext)
                .expect("RSA PKCS#1 encryption failed")
        } else {
            public
                .oaep_encrypt::<::rsa::sha2::Sha256>(&plaintext)
                .expect("RSA OAEP encryption failed")
        }
    }

    pub fn decrypt_bytes(private_key_pem: String, ciphertext: Vec<u8>, padding_name: String) -> Vec<u8> {
        use ::rsa::pkcs8::DecodePrivateKey;
        let private = ::rsa::PrivateKey::from_pkcs8_pem(&private_key_pem)
            .expect("invalid RSA private key PEM");
        if padding_name == "pkcs1" {
            private
                .pkcs1v15_decrypt(&ciphertext)
                .expect("RSA PKCS#1 decryption failed")
        } else {
            private
                .oaep_decrypt::<::rsa::sha2::Sha256>(&ciphertext)
                .expect("RSA OAEP decryption failed")
        }
    }
}
