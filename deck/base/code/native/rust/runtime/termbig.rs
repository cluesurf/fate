// Arbitrary-precision integers over Rust `num_bigint::BigInt`. Reached through `native/rust/integer/big.term`.
mod termbig {
    use num_bigint::BigInt;
    use std::any::Any;
    use std::cmp::Ordering;
    use std::rc::Rc;
    use std::str::FromStr;

    fn zero() -> &'static BigInt {
        static ZERO: std::sync::OnceLock<BigInt> = std::sync::OnceLock::new();
        ZERO.get_or_init(|| BigInt::from(0))
    }

    fn unbox(value: &Rc<dyn Any>) -> &BigInt {
        value.downcast_ref::<BigInt>().unwrap_or_else(|| zero())
    }

    pub fn try_parse(value: impl AsRef<str>) -> Result<Rc<dyn Any>, String> {
        BigInt::from_str(value.as_ref())
            .map(|parsed| Rc::new(parsed) as Rc<dyn Any>)
            .map_err(|_| "invalid big integer literal".to_string())
    }

    pub fn parse(value: impl AsRef<str>) -> Rc<dyn Any> {
        Rc::new(BigInt::from_str(value.as_ref()).unwrap_or_default()) as Rc<dyn Any>
    }

    pub fn from_int(value: i64) -> Rc<dyn Any> {
        Rc::new(BigInt::from(value)) as Rc<dyn Any>
    }

    pub fn text(value: Rc<dyn Any>) -> String {
        unbox(&value).to_string()
    }

    pub fn add(a: Rc<dyn Any>, b: Rc<dyn Any>) -> Rc<dyn Any> {
        Rc::new(unbox(&a) + unbox(&b)) as Rc<dyn Any>
    }

    pub fn subtract(a: Rc<dyn Any>, b: Rc<dyn Any>) -> Rc<dyn Any> {
        Rc::new(unbox(&a) - unbox(&b)) as Rc<dyn Any>
    }

    pub fn multiply(a: Rc<dyn Any>, b: Rc<dyn Any>) -> Rc<dyn Any> {
        Rc::new(unbox(&a) * unbox(&b)) as Rc<dyn Any>
    }

    pub fn divide(a: Rc<dyn Any>, b: Rc<dyn Any>) -> Rc<dyn Any> {
        let divisor = unbox(&b);
        if divisor == zero() {
            return Rc::new(BigInt::from(0)) as Rc<dyn Any>;
        }
        Rc::new(unbox(&a) / divisor) as Rc<dyn Any>
    }

    pub fn remainder(a: Rc<dyn Any>, b: Rc<dyn Any>) -> Rc<dyn Any> {
        let divisor = unbox(&b);
        if divisor == zero() {
            return Rc::new(BigInt::from(0)) as Rc<dyn Any>;
        }
        Rc::new(unbox(&a) % divisor) as Rc<dyn Any>
    }

    pub fn negate(value: Rc<dyn Any>) -> Rc<dyn Any> {
        Rc::new(-unbox(&value)) as Rc<dyn Any>
    }

    pub fn compare(a: Rc<dyn Any>, b: Rc<dyn Any>) -> i64 {
        match unbox(&a).cmp(unbox(&b)) {
            Ordering::Less => -1i64,
            Ordering::Equal => 0i64,
            Ordering::Greater => 1i64,
        }
    }
}
