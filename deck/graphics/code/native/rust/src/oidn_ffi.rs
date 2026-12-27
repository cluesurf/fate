#[cfg(unix)]
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::Path;

#[cfg(unix)]
unsafe extern "C" {
    fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> c_int;
}

#[cfg(all(unix, target_os = "macos"))]
const RTLD_FLAGS: c_int = 0x2 | 0x4;
#[cfg(all(unix, not(target_os = "macos")))]
const RTLD_FLAGS: c_int = 0x2;

#[cfg(unix)]
struct DynamicLibrary(*mut c_void);

#[cfg(unix)]
impl DynamicLibrary {
    fn open(path: &str) -> Option<Self> {
        let c_path = CString::new(path).ok()?;
        let handle = unsafe { dlopen(c_path.as_ptr(), RTLD_FLAGS) };
        (!handle.is_null()).then_some(Self(handle))
    }

    unsafe fn symbol<T: Copy>(&self, name: &CStr) -> Option<T> {
        let ptr = unsafe { dlsym(self.0, name.as_ptr()) };
        (!ptr.is_null()).then(|| unsafe { std::mem::transmute_copy(&ptr) })
    }
}

#[cfg(unix)]
impl Drop for DynamicLibrary {
    fn drop(&mut self) {
        if !self.0.is_null() { unsafe { dlclose(self.0) }; }
    }
}

/// Zero-vendoring runtime OIDN 2.x library discovery using pure-Fate candidate paths.
pub fn probe_oidn_runtime_library() -> Option<String> {
    let env_override = std::env::var("CLUESURF_OIDN_LIB").unwrap_or_default();
    let candidates = crate::host_oidn_candidate_library_paths(env_override);
    for candidate in candidates.borrow().iter() {
        if Path::new(candidate).is_file() { return Some(candidate.clone()); }
        #[cfg(unix)]
        if !candidate.contains('/') && DynamicLibrary::open(candidate).is_some() { return Some(candidate.clone()); }
    }
    None
}

/// Attempt runtime Metal/CPU OIDN 2.x denoising on planar RGB3 linear floats,
/// returning `None` cleanly whenever OIDN is unavailable on the host machine.
#[cfg(unix)]
pub fn try_denoise_rgb_with_oidn(linear_rgb: &[f64], width: usize, height: usize, hdr: bool) -> Option<Vec<f64>> {
    let plan = crate::host_build_oidn_denoise_plan(true, width as i64, height as i64, false, hdr, 8);
    let rgb_count = plan.rgb_float_count.max(0) as usize;
    if !plan.use_oidn || rgb_count == 0 || linear_rgb.len() < rgb_count {
        return None;
    }
    let env_override = std::env::var("CLUESURF_OIDN_LIB").unwrap_or_default();
    let candidates = crate::host_oidn_candidate_library_paths(env_override);
    let lib = candidates.borrow().iter().find_map(|p| DynamicLibrary::open(p))?;

    type FnNewDev = unsafe extern "C" fn(c_int) -> *mut c_void;
    type FnPtr = unsafe extern "C" fn(*mut c_void);
    type FnNewFlt = unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void;
    type FnSetImg = unsafe extern "C" fn(*mut c_void, *const c_char, *mut c_void, c_int, usize, usize, usize, usize, usize);
    type FnSetBool = unsafe extern "C" fn(*mut c_void, *const c_char, bool);
    type FnGetErr = unsafe extern "C" fn(*mut c_void, *mut *const c_char) -> c_int;

    let (new_dev, commit_dev, rel_dev, new_flt, set_img, set_bool, commit_flt, exec_flt, rel_flt, get_err) = unsafe {
        (
            lib.symbol::<FnNewDev>(c"oidnNewDevice")?, lib.symbol::<FnPtr>(c"oidnCommitDevice")?,
            lib.symbol::<FnPtr>(c"oidnReleaseDevice")?, lib.symbol::<FnNewFlt>(c"oidnNewFilter")?,
            lib.symbol::<FnSetImg>(c"oidnSetSharedFilterImage")?, lib.symbol::<FnSetBool>(c"oidnSetFilterBool")?,
            lib.symbol::<FnPtr>(c"oidnCommitFilter")?, lib.symbol::<FnPtr>(c"oidnExecuteFilter")?,
            lib.symbol::<FnPtr>(c"oidnReleaseFilter")?, lib.symbol::<FnGetErr>(c"oidnGetDeviceError")?,
        )
    };
    let device = unsafe { new_dev(0) }; // OIDN_DEVICE_TYPE_DEFAULT (Metal on macOS)
    if device.is_null() { return None; }
    unsafe { commit_dev(device) };
    if unsafe { get_err(device, std::ptr::null_mut()) } != 0 {
        unsafe { rel_dev(device) };
        return None;
    }
    let filter = unsafe { new_flt(device, c"RT".as_ptr()) };
    if filter.is_null() {
        unsafe { rel_dev(device) };
        return None;
    }
    let mut color_f32: Vec<f32> = linear_rgb[..rgb_count].iter().map(|&v| if v.is_finite() { v as f32 } else { 0.0 }).collect();
    let mut output_f32 = vec![0.0_f32; rgb_count];
    unsafe {
        set_img(filter, c"color".as_ptr(), color_f32.as_mut_ptr() as *mut c_void, 3, width, height, 0, 0, 0);
        set_img(filter, c"output".as_ptr(), output_f32.as_mut_ptr() as *mut c_void, 3, width, height, 0, 0, 0);
        set_bool(filter, c"hdr".as_ptr(), plan.hdr_mode);
        commit_flt(filter);
        exec_flt(filter);
    }
    let err = unsafe { get_err(device, std::ptr::null_mut()) };
    unsafe { rel_flt(filter); rel_dev(device); }
    (err == 0).then(|| output_f32.into_iter().map(|v| if v.is_finite() { v as f64 } else { 0.0 }).collect())
}

#[cfg(not(unix))]
pub fn try_denoise_rgb_with_oidn(_linear_rgb: &[f64], _width: usize, _height: usize, _hdr: bool) -> Option<Vec<f64>> { None }
