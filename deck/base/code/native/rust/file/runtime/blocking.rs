// Whole-path sync file calls over std::fs plus Unix dirfd-backed openat/unlinkat confinement
// (O_NOFOLLOW | O_DIRECTORY | O_CLOEXEC) with raw binary base64 I/O and fail-closed non-Unix errors.
mod blocking {
    #[derive(Clone)]
    pub struct RawBytes { pub refusal: String, pub step: String, pub note: String, pub body: Vec<u8> }

    #[derive(Clone)]
    pub struct RawStat { pub kind: String, pub size: i64, pub changed: f64, pub inode: f64 }

    pub fn bytes_refusal(raw: RawBytes) -> String { raw.refusal }
    pub fn bytes_step(raw: RawBytes) -> String { raw.step }
    pub fn bytes_note(raw: RawBytes) -> String { raw.note }
    pub fn bytes_body(raw: RawBytes) -> Vec<u8> { raw.body }
    pub fn stat_kind(raw: RawStat) -> String { raw.kind }
    pub fn stat_size(raw: RawStat) -> i64 { raw.size }
    pub fn stat_changed(raw: RawStat) -> f64 { raw.changed }
    pub fn stat_inode(raw: RawStat) -> f64 { raw.inode }

    // runtime-include: refusal.rs

    fn moment(time: std::io::Result<std::time::SystemTime>) -> f64 {
        let Ok(at) = time else { return 0.0 };
        let (s, ns) = match at.duration_since(std::time::UNIX_EPOCH) {
            Ok(since) => (since.as_secs() as i64, since.subsec_nanos() as i64),
            Err(before) => match (before.duration().as_secs() as i64, before.duration().subsec_nanos() as i64) {
                (sec, 0) => (-sec, 0),
                (sec, nan) => (-sec - 1, 1_000_000_000 - nan),
            },
        };
        s as f64 * 1000.0 + ns as f64 / 1e6
    }

    #[cfg(unix)] fn inode(meta: &std::fs::Metadata) -> f64 { use std::os::unix::fs::MetadataExt; meta.ino() as f64 }
    #[cfg(not(unix))] fn inode(_meta: &std::fs::Metadata) -> f64 { 0.0 }

    pub fn read_path(path: String) -> Vec<String> {
        use std::io::Read;
        let mut file = match std::fs::File::open(&path) { Ok(f) => f, Err(e) => return refused(&e, "open") };
        let mut bytes = Vec::new();
        match file.read_to_end(&mut bytes) {
            Ok(_) => { let mut out = carried(); out.push(String::from_utf8_lossy(&bytes).to_string()); out }
            Err(e) => refused(&e, "read"),
        }
    }

    fn bytes_raw(refusal: Vec<String>, body: Vec<u8>) -> RawBytes {
        let mut p = refusal.into_iter();
        RawBytes { refusal: p.next().unwrap_or_default(), step: p.next().unwrap_or_default(), note: p.next().unwrap_or_default(), body }
    }

    pub fn read_bytes_path(path: String) -> RawBytes {
        use std::io::Read;
        let mut file = match std::fs::File::open(&path) { Ok(f) => f, Err(e) => return bytes_raw(refused(&e, "open"), Vec::new()) };
        let mut bytes = Vec::new();
        match file.read_to_end(&mut bytes) { Ok(_) => bytes_raw(carried(), bytes), Err(e) => bytes_raw(refused(&e, "read"), Vec::new()) }
    }

    pub fn read_input() -> RawBytes {
        use std::io::Read;
        let mut bytes = Vec::new();
        match std::io::stdin().lock().read_to_end(&mut bytes) { Ok(_) => bytes_raw(carried(), bytes), Err(e) => bytes_raw(refused(&e, "read"), Vec::new()) }
    }

    pub fn exists_path(path: String) -> bool { std::path::Path::new(&path).exists() }

    pub fn stat_path(path: String) -> RawStat {
        match std::fs::metadata(&path) {
            Ok(m) => RawStat { kind: if m.is_dir() { "directory" } else if m.is_file() { "file" } else { "other" }.to_string(), size: m.len() as i64, changed: moment(m.modified()), inode: inode(&m) },
            Err(_) => RawStat { kind: "other".to_string(), size: 0, changed: 0.0, inode: 0.0 },
        }
    }

    pub fn list_path(path: String) -> Vec<String> {
        let entries = match std::fs::read_dir(&path) { Ok(e) => e, Err(e) => return refused(&e, "scandir") };
        let mut out = carried();
        for entry in entries {
            let entry = match entry { Ok(e) => e, Err(e) => return refused(&e, "scandir") };
            let kind = match entry.file_type() { Ok(k) if k.is_dir() => "directory", Ok(k) if k.is_symlink() => "link", Ok(k) if k.is_file() => "file", _ => "other" };
            out.push(entry.file_name().to_string_lossy().to_string());
            out.push(kind.to_string());
        }
        out
    }

    pub fn real_path(path: String) -> String {
        match std::fs::canonicalize(&path) {
            Ok(real) => {
                let text = real.to_string_lossy().to_string();
                #[cfg(windows)] {
                    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") { return format!(r"\\{}", rest); }
                    if let Some(rest) = text.strip_prefix(r"\\?\") { return rest.replace('\\', "/"); }
                    return text.replace('\\', "/");
                }
                #[cfg(not(windows))] text
            }
            Err(_) => path,
        }
    }

    pub fn kind_path(path: String) -> String {
        match std::fs::symlink_metadata(&path) {
            Ok(meta) => { let k = meta.file_type(); if k.is_symlink() { "link" } else if k.is_dir() { "directory" } else if k.is_file() { "file" } else { "other" }.to_string() }
            Err(_) => String::new(),
        }
    }

    pub fn rename_path(from: String, to: String) -> bool { std::fs::rename(&from, &to).is_ok() }
    pub fn remove_folder_path(path: String) -> bool { std::fs::remove_dir(&path).is_ok() }
    pub fn write_path(path: String, body: String) -> bool { std::fs::write(&path, body.as_bytes()).is_ok() }
    pub fn read_link_path(path: String) -> String { std::fs::read_link(&path).map(|t| t.to_string_lossy().to_string()).unwrap_or_default() }

    pub fn link_path(target: String, at: String) -> bool {
        #[cfg(unix)] { std::os::unix::fs::symlink(&target, &at).is_ok() }
        #[cfg(windows)] { std::os::windows::fs::symlink_dir(&target, &at).is_ok() }
    }

    fn parse_no_follow_frame(path: &str) -> (&str, &str, &str) {
        if let Some(rest) = path.strip_prefix('\0') {
            let mut it = rest.split('\0');
            return (it.next().unwrap_or(""), it.next().unwrap_or(""), it.next().unwrap_or(""));
        }
        if let Some(rel) = path.strip_prefix('/') { ("t", "/", rel) } else { ("t", ".", path) }
    }

    #[cfg(any(target_vendor = "apple", target_os = "linux", target_os = "android", target_os = "freebsd"))]
    mod sys {
        use std::ffi::{c_char, c_int, c_uint};
        pub const EINVAL: i32 = 22;
        pub const O_RDONLY: c_int = 0;
        pub const O_WRONLY: c_int = 1;
        #[cfg(target_vendor = "apple")]
        pub const FLAGS: (c_int, c_int, c_int, c_int, c_int, c_int) = (0x0200, 0x0400, 0x0100, 0x0010_0000, 0x0100_0000, 0x0080);
        #[cfg(all(any(target_os = "linux", target_os = "android"), any(target_arch = "aarch64", target_arch = "arm", target_arch = "powerpc", target_arch = "powerpc64")))]
        pub const FLAGS: (c_int, c_int, c_int, c_int, c_int, c_int) = (0o100, 0o1000, 0o100000, 0o40000, 0o2000000, 0x0200);
        #[cfg(all(any(target_os = "linux", target_os = "android"), not(any(target_arch = "aarch64", target_arch = "arm", target_arch = "powerpc", target_arch = "powerpc64"))))]
        pub const FLAGS: (c_int, c_int, c_int, c_int, c_int, c_int) = (0o100, 0o1000, 0o400000, 0o200000, 0o2000000, 0x0200);
        #[cfg(target_os = "freebsd")]
        pub const FLAGS: (c_int, c_int, c_int, c_int, c_int, c_int) = (0x0200, 0x0400, 0x0100, 0x0002_0000, 0x0010_0000, 0x0800);
        pub const O_CREAT: c_int = FLAGS.0; pub const O_TRUNC: c_int = FLAGS.1; pub const O_NOFOLLOW: c_int = FLAGS.2;
        pub const O_DIRECTORY: c_int = FLAGS.3; pub const O_CLOEXEC: c_int = FLAGS.4; pub const AT_REMOVEDIR: c_int = FLAGS.5;
        extern "C" {
            pub fn close(fd: c_int) -> c_int;
            pub fn open(path: *const c_char, oflag: c_int, ...) -> c_int;
            pub fn openat(dirfd: c_int, path: *const c_char, oflag: c_int, ...) -> c_int;
            pub fn unlinkat(dirfd: c_int, path: *const c_char, flag: c_int) -> c_int;
        }
        pub fn b64_ch(v: u8) -> u8 { match v { 0..=25 => b'A' + v, 26..=51 => b'a' + (v - 26), 52..=61 => b'0' + (v - 52), 62 => b'+', _ => b'/' } }
        pub fn b64_val(b: u8) -> Option<u8> { match b { b'A'..=b'Z' => Some(b - b'A'), b'a'..=b'z' => Some(b - b'a' + 26), b'0'..=b'9' => Some(b - b'0' + 52), b'+' => Some(62), b'/' => Some(63), _ => None } }
        pub fn b64_encode(bytes: &[u8]) -> String {
            let mut out = Vec::with_capacity((bytes.len() + 2) / 3 * 4);
            for chunk in bytes.chunks(3) {
                let a = chunk[0]; out.push(b64_ch(a >> 2));
                if chunk.len() == 1 { out.extend_from_slice(&[b64_ch((a & 3) << 4), b'=', b'=']); }
                else if chunk.len() == 2 { let b = chunk[1]; out.extend_from_slice(&[b64_ch(((a & 3) << 4) | (b >> 4)), b64_ch((b & 15) << 2), b'=']); }
                else { let (b, c) = (chunk[1], chunk[2]); out.extend_from_slice(&[b64_ch(((a & 3) << 4) | (b >> 4)), b64_ch(((b & 15) << 2) | (c >> 6)), b64_ch(c & 63)]); }
            }
            String::from_utf8(out).unwrap_or_default()
        }
        pub fn b64_decode(raw: &[u8]) -> Option<Vec<u8>> {
            if raw.len() % 4 != 0 { return None; }
            let mut out = Vec::with_capacity(raw.len() / 4 * 3);
            for (idx, c) in raw.chunks_exact(4).enumerate() {
                let (last, a, b) = ((idx + 1) * 4 == raw.len(), b64_val(c[0])?, b64_val(c[1])?);
                if c[2] == b'=' { if !last || c[3] != b'=' || (b & 0x0f) != 0 { return None; } out.push((a << 2) | (b >> 4)); }
                else if c[3] == b'=' { if !last { return None; } let v = b64_val(c[2])?; if (v & 3) != 0 { return None; } out.extend_from_slice(&[(a << 2) | (b >> 4), (b << 4) | (v >> 2)]); }
                else { let (v, d) = (b64_val(c[2])?, b64_val(c[3])?); out.extend_from_slice(&[(a << 2) | (b >> 4), (b << 4) | (v >> 2), (v << 6) | d]); }
            }
            Some(out)
        }
        pub struct DirFd(pub c_int);
        impl Drop for DirFd {
            fn drop(&mut self) {
                if self.0 >= 0 {
                    // SAFETY: `self.0` is a uniquely owned, non-negative directory fd returned by `open`/`openat` and closed once on drop.
                    unsafe { close(self.0); }
                }
            }
        }
        pub fn mode_644() -> c_uint { 0o644u32 as c_uint }
    }

    #[cfg(any(target_vendor = "apple", target_os = "linux", target_os = "android", target_os = "freebsd"))]
    fn open_dir_chain(root: &str, rel: &str) -> std::io::Result<(sys::DirFd, std::ffi::CString)> {
        let einval = || std::io::Error::from_raw_os_error(sys::EINVAL);
        if root.is_empty() || rel.is_empty() { return Err(einval()); }
        let segs: Vec<&str> = rel.split('/').filter(|s| !s.is_empty() && *s != ".").collect();
        if segs.is_empty() || segs.iter().any(|s| *s == ".." || s.contains('\\')) { return Err(einval()); }
        let root_c = std::ffi::CString::new(root).map_err(|_| einval())?;
        // SAFETY: `root_c` is a valid NUL-terminated `CString` alive across `open`; no variadic mode argument is read without `O_CREAT`.
        let root_fd = unsafe { sys::open(root_c.as_ptr(), sys::O_RDONLY | sys::O_DIRECTORY | sys::O_CLOEXEC) };
        if root_fd < 0 { return Err(std::io::Error::last_os_error()); }
        let mut dir = sys::DirFd(root_fd);
        for seg in &segs[..segs.len() - 1] {
            let seg_c = std::ffi::CString::new(*seg).map_err(|_| einval())?;
            // SAFETY: `dir.0` is an open directory fd owned by `dir` and `seg_c` is a valid NUL-terminated `CString` alive across `openat`.
            let next_fd = unsafe { sys::openat(dir.0, seg_c.as_ptr(), sys::O_RDONLY | sys::O_NOFOLLOW | sys::O_DIRECTORY | sys::O_CLOEXEC) };
            if next_fd < 0 { return Err(std::io::Error::last_os_error()); }
            dir = sys::DirFd(next_fd);
        }
        Ok((dir, std::ffi::CString::new(segs[segs.len() - 1]).map_err(|_| einval())?))
    }

    pub fn read_no_follow_path(path: String) -> Vec<String> {
        if path == "\0p\0" { let mut out = carried(); out.push("dirfd".to_string()); return out; }
        #[cfg(not(any(target_vendor = "apple", target_os = "linux", target_os = "android", target_os = "freebsd")))]
        { return vec!["ENOTSUP".to_string(), "open".to_string(), "O_NOFOLLOW dirfd operations require Unix".to_string()]; }
        #[cfg(any(target_vendor = "apple", target_os = "linux", target_os = "android", target_os = "freebsd"))]
        {
            use std::io::Read; use std::os::unix::io::FromRawFd;
            let (op, root, rel) = parse_no_follow_frame(&path);
            let (dir, leaf) = match open_dir_chain(root, rel) { Ok(pair) => pair, Err(e) => return refused(&e, "open") };
            // SAFETY: `dir.0` is an open directory fd owned by `dir` and `leaf` is a valid NUL-terminated `CString` alive across `openat`.
            let fd = unsafe { sys::openat(dir.0, leaf.as_ptr(), sys::O_RDONLY | sys::O_NOFOLLOW | sys::O_CLOEXEC) };
            if fd < 0 { return refused(&std::io::Error::last_os_error(), "open"); }
            let mut bytes = Vec::new();
            // SAFETY: `fd` was just checked `>= 0` from `openat`, transferring sole ownership to `File` so it closes automatically on drop.
            match unsafe { std::fs::File::from_raw_fd(fd) }.read_to_end(&mut bytes) {
                Ok(_) => { let mut out = carried(); out.push(if op == "b" { sys::b64_encode(&bytes) } else { String::from_utf8_lossy(&bytes).to_string() }); out }
                Err(e) => refused(&e, "read"),
            }
        }
    }

    pub fn write_no_follow_path(path: String, body: String) -> Vec<String> {
        #[cfg(not(any(target_vendor = "apple", target_os = "linux", target_os = "android", target_os = "freebsd")))]
        { let _ = (path, body); return vec!["ENOTSUP".to_string(), "open".to_string(), "O_NOFOLLOW dirfd operations require Unix".to_string()]; }
        #[cfg(any(target_vendor = "apple", target_os = "linux", target_os = "android", target_os = "freebsd"))]
        {
            use std::io::Write; use std::os::unix::io::FromRawFd;
            let (op, root, rel) = parse_no_follow_frame(&path);
            let (dir, leaf) = match open_dir_chain(root, rel) { Ok(pair) => pair, Err(e) => return refused(&e, "open") };
            if op == "u" {
                // SAFETY: `dir.0` is an open directory fd owned by `dir` and `leaf` is a valid NUL-terminated `CString` alive across `unlinkat`.
                return if unsafe { sys::unlinkat(dir.0, leaf.as_ptr(), 0) } == 0 { carried() } else { refused(&std::io::Error::last_os_error(), "unlink") };
            }
            if op == "d" {
                // SAFETY: `dir.0` is an open directory fd owned by `dir` and `leaf` is a valid NUL-terminated `CString` alive across `unlinkat`.
                return if unsafe { sys::unlinkat(dir.0, leaf.as_ptr(), sys::AT_REMOVEDIR) } == 0 { carried() } else { refused(&std::io::Error::last_os_error(), "rmdir") };
            }
            let payload = if op == "b" {
                match sys::b64_decode(body.as_bytes()) { Some(bytes) => bytes, None => return vec!["EINVAL".to_string(), "write".to_string(), "invalid base64 payload".to_string()] }
            } else { body.into_bytes() };
            let flags = sys::O_WRONLY | sys::O_CREAT | sys::O_TRUNC | sys::O_NOFOLLOW | sys::O_CLOEXEC;
            // SAFETY: `dir.0` is an open directory fd owned by `dir`, `leaf` is a valid NUL-terminated `CString`, and `O_CREAT` passes a `c_uint` mode.
            let fd = unsafe { sys::openat(dir.0, leaf.as_ptr(), flags, sys::mode_644()) };
            if fd < 0 { return refused(&std::io::Error::last_os_error(), "open"); }
            // SAFETY: `fd` was just checked `>= 0` from `openat`, transferring sole ownership to `File` so it closes automatically on drop.
            match unsafe { std::fs::File::from_raw_fd(fd) }.write_all(&payload) { Ok(()) => carried(), Err(e) => refused(&e, "write") }
        }
    }
}
