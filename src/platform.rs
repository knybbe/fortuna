//! WASM / native platform bridge: console logging, localStorage, prefers-color-scheme,
//! prefers-reduced-motion, accessibility DOM button sync + live announcements, and debug hooks.

use std::sync::Mutex;

static STATE_JSON_CACHE: Mutex<Vec<u8>> = Mutex::new(Vec::new());

pub fn update_state_json_cache(json: String) {
    if let Ok(mut buf) = STATE_JSON_CACHE.lock() {
        buf.clear();
        buf.extend_from_slice(json.as_bytes());
        buf.push(0); // NUL terminator for UTF8ToString(ptr, maxLen)
    }
}

#[cfg(target_arch = "wasm32")]
mod imp {
    use super::STATE_JSON_CACHE;
    use std::sync::Mutex;

    static PENDING_ACTIONS: Mutex<Vec<(i32, i32)>> = Mutex::new(Vec::new());
    static FOCUS: Mutex<(i32, i32)> = Mutex::new((0, 0));

    #[no_mangle]
    pub extern "C" fn fortuna_crate_version() -> u32 {
        1
    }

    #[no_mangle]
    pub extern "C" fn fortuna_action(code: i32, arg: i32) {
        if let Ok(mut q) = PENDING_ACTIONS.lock() {
            q.push((code, arg));
        }
    }

    #[no_mangle]
    pub extern "C" fn fortuna_focus(code: i32, arg: i32) {
        if let Ok(mut f) = FOCUS.lock() {
            *f = (code, arg);
        }
    }

    #[no_mangle]
    pub extern "C" fn fortuna_debug_cmd(cmd: i32, arg: i32) {
        crate::handle_debug_cmd_sync(cmd, arg);
    }

    #[no_mangle]
    pub extern "C" fn fortuna_state_json() -> *const u8 {
        crate::refresh_state_json_sync();
        if let Ok(mut buf) = STATE_JSON_CACHE.lock() {
            if buf.is_empty() {
                buf.extend_from_slice(b"{}\0");
            }
            buf.as_ptr()
        } else {
            c"{}".as_ptr() as *const u8
        }
    }

    pub fn focused() -> Option<(i32, i32)> {
        FOCUS.lock().ok().map(|f| *f).filter(|f| f.0 != 0)
    }

    pub fn take_actions() -> Vec<(i32, i32)> {
        PENDING_ACTIONS
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default()
    }

    #[link(wasm_import_module = "env")]
    extern "C" {
        fn fortuna_log(ptr: *const u8, len: u32);
        fn fortuna_ready();
        fn fortuna_dark_mode() -> i32;
        fn fortuna_reduced_motion() -> i32;
        fn fortuna_store_set(kptr: *const u8, klen: u32, vptr: *const u8, vlen: u32);
        fn fortuna_store_remove(kptr: *const u8, klen: u32);
        fn fortuna_store_get(kptr: *const u8, klen: u32, buf: *mut u8, buf_len: u32) -> i32;
        fn fortuna_sync(ptr: *const u8, len: u32);
        fn fortuna_date_str(buf: *mut u8, buf_len: u32) -> i32;
    }

    #[allow(dead_code)]
    pub fn log(s: &str) {
        unsafe { fortuna_log(s.as_ptr(), s.len() as u32) }
    }

    pub fn ready() {
        unsafe { fortuna_ready() }
    }

    pub fn dark_mode() -> bool {
        unsafe { fortuna_dark_mode() != 0 }
    }

    pub fn reduced_motion() -> bool {
        unsafe { fortuna_reduced_motion() != 0 }
    }

    pub fn store_set(key: &str, val: &str) {
        unsafe {
            fortuna_store_set(
                key.as_ptr(),
                key.len() as u32,
                val.as_ptr(),
                val.len() as u32,
            )
        }
    }

    pub fn store_remove(key: &str) {
        unsafe { fortuna_store_remove(key.as_ptr(), key.len() as u32) }
    }

    pub fn store_get(key: &str) -> Option<String> {
        let mut buf = vec![0u8; 8192];
        let n = unsafe {
            fortuna_store_get(
                key.as_ptr(),
                key.len() as u32,
                buf.as_mut_ptr(),
                buf.len() as u32,
            )
        };
        if n < 0 {
            return None;
        }
        buf.truncate(n as usize);
        String::from_utf8(buf).ok()
    }

    pub fn sync(json: &str) {
        unsafe { fortuna_sync(json.as_ptr(), json.len() as u32) }
    }

    pub fn today_label() -> String {
        let mut buf = vec![0u8; 32];
        let n = unsafe { fortuna_date_str(buf.as_mut_ptr(), buf.len() as u32) };
        if n > 0 {
            buf.truncate(n as usize);
            if let Ok(s) = String::from_utf8(buf) {
                if !s.is_empty() {
                    return s;
                }
            }
        }
        String::from("2026-12-18")
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use std::path::PathBuf;

    fn store_path(key: &str) -> PathBuf {
        let base = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .unwrap_or_else(std::env::temp_dir);
        base.join("fortuna").join(format!("{key}.json"))
    }

    #[allow(dead_code)]
    pub fn log(s: &str) {
        println!("{s}");
    }

    pub fn ready() {}

    pub fn dark_mode() -> bool {
        false
    }

    pub fn reduced_motion() -> bool {
        false
    }

    pub fn store_set(key: &str, val: &str) {
        let p = store_path(key);
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(p, val);
    }

    pub fn store_remove(key: &str) {
        let _ = std::fs::remove_file(store_path(key));
    }

    pub fn store_get(key: &str) -> Option<String> {
        std::fs::read_to_string(store_path(key)).ok()
    }

    pub fn sync(_json: &str) {}

    pub fn focused() -> Option<(i32, i32)> {
        None
    }

    pub fn take_actions() -> Vec<(i32, i32)> {
        Vec::new()
    }

    pub fn today_label() -> String {
        String::from("2026-12-18")
    }
}

pub use imp::{
    dark_mode, focused, ready, reduced_motion, store_get, store_remove, store_set, sync,
    take_actions, today_label,
};
