mod random {
    use ::rand::Rng;

    pub fn number() -> f64 {
        if crate::deterministic_runtime::is_enabled() {
            return crate::deterministic_runtime::random_number();
        }
        ::rand::thread_rng().gen::<f64>()
    }

    pub fn integer(low: i64, high: i64) -> i64 {
        if crate::deterministic_runtime::is_enabled() {
            return crate::deterministic_runtime::random_integer(low, high);
        }
        ::rand::thread_rng().gen_range(low..=high)
    }
}
