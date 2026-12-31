// IEEE 754 64-bit and 32-bit big-endian float byte codecs and single-precision exactness check over Rust.
mod float64 {
    pub fn to_bytes(value: f64) -> Vec<u8> {
        value.to_be_bytes().to_vec()
    }

    pub fn try_from_bytes(value: impl AsRef<[u8]>) -> Result<f64, String> {
        let slice = value.as_ref();
        let Some(head) = slice.get(0..8) else {
            return Err("float64::from_bytes requires at least 8 bytes".to_string());
        };
        let mut array = [0u8; 8];
        array.copy_from_slice(head);
        Ok(f64::from_be_bytes(array))
    }

    pub fn from_bytes(value: impl AsRef<[u8]>) -> f64 {
        try_from_bytes(value).unwrap_or(f64::NAN)
    }

    pub fn to_single_bytes(value: f64) -> Vec<u8> {
        (value as f32).to_be_bytes().to_vec()
    }

    pub fn try_from_single_bytes(value: impl AsRef<[u8]>) -> Result<f64, String> {
        let slice = value.as_ref();
        let Some(head) = slice.get(0..4) else {
            return Err("float64::from_single_bytes requires at least 4 bytes".to_string());
        };
        let mut array = [0u8; 4];
        array.copy_from_slice(head);
        Ok(f32::from_be_bytes(array) as f64)
    }

    pub fn from_single_bytes(value: impl AsRef<[u8]>) -> f64 {
        try_from_single_bytes(value).unwrap_or(f64::NAN)
    }

    pub fn fits_single(value: f64) -> bool {
        ((value as f32) as f64) == value
    }
}
