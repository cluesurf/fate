// Synchronous file handles for the rust target, over `std::fs::File`. The asynchronous side is tokio; this is the
// same operations with nothing to await, for the places that cannot wait (reading configuration before a runtime
// is up) or should not (a small read where a task switch costs more than the read).
//
// Reached only through the public file/synchronous API.
mod grip {
    use std::cell::RefCell;
    use std::io::{Read, Seek, Write};
    use std::rc::Rc;

    // Rc so the emitted `synchronous-file` record stays Clone (every emitted struct derives it), RefCell<Option<File>>
    // so open failures never panic and close immediately drops the OS file descriptor for every alias.
    pub type Grip = Rc<RefCell<Option<std::fs::File>>>;

    pub fn grip_open(
        path: String,
        read: bool,
        write: bool,
        create: bool,
        append: bool,
        clear: bool,
    ) -> Grip {
        let mut options = std::fs::OpenOptions::new();
        options.read(read);

        if append {
            options.append(true);
        } else if write {
            options.write(true);
        }

        options.create(create).truncate(clear && !append);

        Rc::new(RefCell::new(options.open(&path).ok()))
    }

    // Flush and take the inner File so the OS descriptor closes immediately across all clones.
    pub fn grip_close(file: Grip) {
        if let Ok(mut slot) = file.try_borrow_mut() {
            if let Some(mut handle) = slot.take() {
                let _ = handle.flush();
            }
        }
    }

    pub fn grip_read(file: Grip, size: i64) -> String {
        if size <= 0 {
            return String::new();
        }
        let mut buffer = vec![0u8; size as usize];
        let count = file
            .try_borrow_mut()
            .ok()
            .and_then(|mut slot| slot.as_mut().and_then(|handle| handle.read(&mut buffer).ok()))
            .unwrap_or(0);

        String::from_utf8_lossy(&buffer[..count]).to_string()
    }

    pub fn grip_write(file: Grip, data: String) -> i64 {
        let bytes = data.as_bytes();
        let wrote = file
            .try_borrow_mut()
            .ok()
            .and_then(|mut slot| slot.as_mut().map(|handle| handle.write_all(bytes).is_ok()))
            .unwrap_or(false);

        if wrote { bytes.len() as i64 } else { 0 }
    }

    pub fn grip_seek(file: Grip, offset: i64, frame: String) {
        let seek = match frame.as_str() {
            "relative" => std::io::SeekFrom::Current(offset),
            "end" => std::io::SeekFrom::End(-offset),
            _ => std::io::SeekFrom::Start(offset.max(0) as u64),
        };
        if let Ok(mut slot) = file.try_borrow_mut() {
            if let Some(handle) = slot.as_mut() {
                let _ = handle.seek(seek);
            }
        }
    }

    pub fn grip_flush(file: Grip) {
        if let Ok(slot) = file.try_borrow() {
            if let Some(handle) = slot.as_ref() {
                let _ = handle.sync_data();
            }
        }
    }

    pub fn grip_clear(file: Grip, size: i64) {
        if let Ok(slot) = file.try_borrow() {
            if let Some(handle) = slot.as_ref() {
                let _ = handle.set_len(size.max(0) as u64);
            }
        }
    }
}
