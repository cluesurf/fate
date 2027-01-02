    // Refusal helpers included by aio.rs and blocking.rs: `[code, step, host_text]`.
    #[allow(dead_code)]
    fn code_name(failure: &std::io::Error) -> String {
        if !cfg!(unix) { return "?".to_string(); }
        let linux = cfg!(target_os = "linux");
        let name = match failure.raw_os_error() {
            Some(1) => "EPERM",
            Some(2) => "ENOENT",
            Some(4) => "EINTR",
            Some(5) => "EIO",
            Some(9) => "EBADF",
            Some(13) => "EACCES",
            Some(16) => "EBUSY",
            Some(17) => "EEXIST",
            Some(20) => "ENOTDIR",
            Some(21) => "EISDIR",
            Some(22) => "EINVAL",
            Some(28) => "ENOSPC",
            Some(30) => "EROFS",
            Some(31) => "EMLINK",
            Some(32) => "EPIPE",
            Some(n) if n == (if linux { 36 } else { 63 }) => "ENAMETOOLONG",
            Some(n) if n == (if linux { 40 } else { 62 }) => "ELOOP",
            Some(n) if n == (if linux { 39 } else { 66 }) => "ENOTEMPTY",
            Some(n) if n == (if linux { 95 } else { 45 }) => "ENOTSUP",
            Some(102) if !linux => "EOPNOTSUPP",
            Some(n) if n == (if linux { 110 } else { 60 }) => "ETIMEDOUT",
            _ => "?",
        };
        name.to_string()
    }

    #[allow(dead_code)]
    fn refused(failure: &std::io::Error, step: &str) -> Vec<String> {
        vec![code_name(failure), step.to_string(), failure.to_string()]
    }

    #[allow(dead_code)]
    fn carried() -> Vec<String> {
        vec![String::new(), String::new(), String::new()]
    }
