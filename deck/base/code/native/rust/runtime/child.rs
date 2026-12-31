// Child process runtime. The child record's opaque dock handle carries the platform process as
// Rc<RefCell<std::process::Child>>; each accessor downcasts and borrows it. A handle of the wrong
// shape reads as an already-finished process rather than crashing. Reached only through the public
// process API.
mod child_runtime {
    use std::io::{Read, Write};

    fn of(dock: &std::rc::Rc<dyn std::any::Any>) -> Option<&std::cell::RefCell<std::process::Child>> {
        dock.downcast_ref::<std::cell::RefCell<std::process::Child>>()
    }

    pub fn wait(dock: std::rc::Rc<dyn std::any::Any>) -> i64 {
        match of(&dock) {
            Some(cell) => cell
                .try_borrow_mut()
                .ok()
                .and_then(|mut child| child.wait().ok())
                .and_then(|status| status.code())
                .unwrap_or(-1) as i64,
            None => -1,
        }
    }

    pub fn stop(dock: std::rc::Rc<dyn std::any::Any>) {
        if let Some(cell) = of(&dock) {
            #[cfg(unix)]
            {
                if let Ok(child) = cell.try_borrow() {
                    if let Ok(pid) = i32::try_from(child.id()) {
                        if pid > 0 {
                            // SAFETY: `pid` is checked strictly positive (`> 0`), so `libc::kill`
                            // targets only this child process and never process group `0` or
                            // broadcast `-1`; `libc::SIGTERM` is a valid POSIX signal.
                            unsafe {
                                libc::kill(pid, libc::SIGTERM);
                            }
                        }
                    }
                }
            }
            #[cfg(not(unix))]
            {
                if let Ok(mut child) = cell.try_borrow_mut() {
                    let _ = child.kill();
                }
            }
        }
    }

    pub fn kill(dock: std::rc::Rc<dyn std::any::Any>) {
        if let Some(cell) = of(&dock) {
            if let Ok(mut child) = cell.try_borrow_mut() {
                let _ = child.kill();
            }
        }
    }

    pub fn write(dock: std::rc::Rc<dyn std::any::Any>, data: String) {
        if let Some(cell) = of(&dock) {
            if let Ok(mut child) = cell.try_borrow_mut() {
                if let Some(stdin) = child.stdin.as_mut() {
                    let _ = stdin.write_all(data.as_bytes());
                }
            }
        }
    }

    pub fn close(dock: std::rc::Rc<dyn std::any::Any>) {
        if let Some(cell) = of(&dock) {
            if let Ok(mut child) = cell.try_borrow_mut() {
                std::mem::drop(child.stdin.take());
            }
        }
    }

    pub fn read_out(dock: std::rc::Rc<dyn std::any::Any>) -> String {
        let mut buf = String::new();
        if let Some(cell) = of(&dock) {
            if let Ok(mut child) = cell.try_borrow_mut() {
                if let Some(stdout) = child.stdout.as_mut() {
                    let _ = stdout.read_to_string(&mut buf);
                }
            }
        }
        buf
    }

    pub fn read_error(dock: std::rc::Rc<dyn std::any::Any>) -> String {
        let mut buf = String::new();
        if let Some(cell) = of(&dock) {
            if let Ok(mut child) = cell.try_borrow_mut() {
                if let Some(stderr) = child.stderr.as_mut() {
                    let _ = stderr.read_to_string(&mut buf);
                }
            }
        }
        buf
    }
}
