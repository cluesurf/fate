// Atomic integer runtime over std AtomicI64, shared through an Arc so the Clone-derived seed struct can hold it. Reached
// only through the public atomic API.
mod atomic {
    use std::sync::atomic::{AtomicI64, Ordering};
    use std::sync::Arc;

    pub fn make(initial: i64) -> Arc<AtomicI64> {
        Arc::new(AtomicI64::new(initial))
    }

    pub fn load(cell: Arc<AtomicI64>) -> i64 {
        cell.load(Ordering::SeqCst)
    }

    pub fn store(cell: Arc<AtomicI64>, value: i64) {
        cell.store(value, Ordering::SeqCst);
    }

    pub fn try_increase(cell: Arc<AtomicI64>, delta: i64) -> Result<i64, String> {
        loop {
            let current = cell.load(Ordering::SeqCst);
            let Some(next) = current.checked_add(delta) else {
                return Err(if delta >= 0 {
                    "excess: atomic number past i64".to_string()
                } else {
                    "shortage: atomic number past i64".to_string()
                });
            };
            if cell
                .compare_exchange(current, next, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
            {
                return Ok(next);
            }
        }
    }

    pub fn increase(cell: Arc<AtomicI64>, delta: i64) -> i64 {
        match try_increase(cell.clone(), delta) {
            Ok(next) => next,
            Err(_) => cell.load(Ordering::SeqCst),
        }
    }

    pub fn swap(cell: Arc<AtomicI64>, value: i64) -> i64 {
        cell.swap(value, Ordering::SeqCst)
    }

    pub fn cas(cell: Arc<AtomicI64>, expected: i64, desired: i64) -> i64 {
        match cell.compare_exchange(expected, desired, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(previous) => previous,
            Err(actual) => actual,
        }
    }

    pub fn try_make_i64<S: AsRef<str>>(initial: S) -> Result<Arc<AtomicI64>, String> {
        let parsed = initial
            .as_ref()
            .parse::<i64>()
            .map_err(|_| "defect: invalid 64-bit integer".to_string())?;
        Ok(make(parsed))
    }

    pub fn make_i64<S: AsRef<str>>(initial: S) -> Arc<AtomicI64> {
        let parsed = initial.as_ref().parse::<i64>().unwrap_or(0);
        make(parsed)
    }

    pub fn load_i64(cell: Arc<AtomicI64>) -> String {
        load(cell).to_string()
    }

    pub fn try_store_i64<S: AsRef<str>>(cell: Arc<AtomicI64>, value: S) -> Result<(), String> {
        let parsed = value
            .as_ref()
            .parse::<i64>()
            .map_err(|_| "defect: invalid 64-bit integer".to_string())?;
        store(cell, parsed);
        Ok(())
    }

    pub fn store_i64<S: AsRef<str>>(cell: Arc<AtomicI64>, value: S) {
        if let Ok(parsed) = value.as_ref().parse::<i64>() {
            store(cell, parsed);
        }
    }

    pub fn try_increase_i64<S: AsRef<str>>(cell: Arc<AtomicI64>, delta: S) -> Result<String, String> {
        let step = delta
            .as_ref()
            .parse::<i64>()
            .map_err(|_| "defect: invalid 64-bit integer".to_string())?;
        try_increase(cell, step).map(|next| next.to_string())
    }

    pub fn increase_i64<S: AsRef<str>>(cell: Arc<AtomicI64>, delta: S) -> String {
        match delta.as_ref().parse::<i64>() {
            Ok(step) => increase(cell, step).to_string(),
            Err(_) => load(cell).to_string(),
        }
    }
}
