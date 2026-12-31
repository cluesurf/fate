// Contiguous typed-array storage primitives for Rust. Reached only through the public float/array API.
mod float_array {
    use std::any::Any;
    use std::cell::RefCell;
    use std::rc::Rc;

    pub fn make_float64(length: i64) -> Rc<dyn Any> {
        let count = usize::try_from(length).unwrap_or(0);
        Rc::new(RefCell::new(vec![0.0_f64; count])) as Rc<dyn Any>
    }

    pub fn from_list_float64(values: Rc<RefCell<Vec<f64>>>) -> Rc<dyn Any> {
        let cloned = values
            .try_borrow()
            .map(|buf| buf.clone())
            .unwrap_or_default();
        Rc::new(RefCell::new(cloned)) as Rc<dyn Any>
    }

    pub fn to_list_float64(dock: Rc<dyn Any>) -> Rc<RefCell<Vec<f64>>> {
        let cloned = dock
            .downcast_ref::<RefCell<Vec<f64>>>()
            .and_then(|cell| cell.try_borrow().ok())
            .map(|buf| buf.clone())
            .unwrap_or_default();
        Rc::new(RefCell::new(cloned))
    }

    pub fn length_float64(dock: Rc<dyn Any>) -> i64 {
        dock.downcast_ref::<RefCell<Vec<f64>>>()
            .and_then(|cell| cell.try_borrow().ok())
            .map(|buf| buf.len() as i64)
            .unwrap_or(0)
    }

    pub fn get_float64(dock: Rc<dyn Any>, index: i64) -> f64 {
        let Ok(offset) = usize::try_from(index) else {
            return 0.0;
        };
        dock.downcast_ref::<RefCell<Vec<f64>>>()
            .and_then(|cell| cell.try_borrow().ok())
            .and_then(|buf| buf.get(offset).copied())
            .unwrap_or(0.0)
    }

    pub fn set_float64(dock: Rc<dyn Any>, index: i64, value: f64) {
        let Ok(offset) = usize::try_from(index) else {
            return;
        };
        if let Some(cell) = dock.downcast_ref::<RefCell<Vec<f64>>>() {
            if let Ok(mut buf) = cell.try_borrow_mut() {
                if let Some(slot) = buf.get_mut(offset) {
                    *slot = value;
                }
            }
        }
    }

    pub fn make_int32(length: i64) -> Rc<dyn Any> {
        let count = usize::try_from(length).unwrap_or(0);
        Rc::new(RefCell::new(vec![0_i32; count])) as Rc<dyn Any>
    }

    pub fn from_list_int32(values: Rc<RefCell<Vec<i64>>>) -> Rc<dyn Any> {
        let converted: Vec<i32> = values
            .try_borrow()
            .map(|buf| buf.iter().map(|&x| x as i32).collect())
            .unwrap_or_default();
        Rc::new(RefCell::new(converted)) as Rc<dyn Any>
    }

    pub fn to_list_int32(dock: Rc<dyn Any>) -> Rc<RefCell<Vec<i64>>> {
        let converted: Vec<i64> = dock
            .downcast_ref::<RefCell<Vec<i32>>>()
            .and_then(|cell| cell.try_borrow().ok())
            .map(|buf| buf.iter().map(|&x| x as i64).collect())
            .unwrap_or_default();
        Rc::new(RefCell::new(converted))
    }

    pub fn length_int32(dock: Rc<dyn Any>) -> i64 {
        dock.downcast_ref::<RefCell<Vec<i32>>>()
            .and_then(|cell| cell.try_borrow().ok())
            .map(|buf| buf.len() as i64)
            .unwrap_or(0)
    }

    pub fn get_int32(dock: Rc<dyn Any>, index: i64) -> i64 {
        let Ok(offset) = usize::try_from(index) else {
            return 0;
        };
        dock.downcast_ref::<RefCell<Vec<i32>>>()
            .and_then(|cell| cell.try_borrow().ok())
            .and_then(|buf| buf.get(offset).copied())
            .map(|value| value as i64)
            .unwrap_or(0)
    }

    pub fn set_int32(dock: Rc<dyn Any>, index: i64, value: i64) {
        let Ok(offset) = usize::try_from(index) else {
            return;
        };
        if let Some(cell) = dock.downcast_ref::<RefCell<Vec<i32>>>() {
            if let Ok(mut buf) = cell.try_borrow_mut() {
                if let Some(slot) = buf.get_mut(offset) {
                    *slot = value as i32;
                }
            }
        }
    }
}
