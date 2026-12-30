//! ⌃⌥N from any program. The old interface of Carbon is the one that needs no permission of the user.
use std::ffi::c_void;

#[repr(C)]
struct Id { signature: u32, id: u32 }
#[repr(C)]
struct Kind { class: u32, kind: u32 }
#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> *mut c_void;
    fn InstallEventHandler(target: *mut c_void, handler: extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32, count: usize, kinds: *const Kind, data: *mut c_void, out: *mut *mut c_void) -> i32;
    fn RegisterEventHotKey(key: u32, modifiers: u32, id: Id, target: *mut c_void, options: u32, out: *mut *mut c_void) -> i32;
    fn UnregisterEventHotKey(key: *mut c_void) -> i32;
}
const N: u32 = 45;
const CONTROL_OPTION: u32 = 0x1000 | 0x0800;

pub struct HotKey(*mut c_void);
extern "C" fn pressed(_: *mut c_void, _: *mut c_void, _: *mut c_void) -> i32 {
    if let Some(a) = crate::app::app() { a.called() }
    0
}
impl HotKey {
    /// None when another program has the key.
    pub fn new() -> Option<HotKey> {
        static ONCE: std::sync::Once = std::sync::Once::new();
        let mut key = std::ptr::null_mut();
        // SAFETY: called on the main thread with valid pointers; the handler lives as long as the program
        let status = unsafe {
            let target = GetApplicationEventTarget();
            ONCE.call_once(|| {
                let kind = Kind { class: u32::from_be_bytes(*b"keyb"), kind: 5 };
                InstallEventHandler(target, pressed, 1, &kind, std::ptr::null_mut(), std::ptr::null_mut());
            });
            RegisterEventHotKey(N, CONTROL_OPTION, Id { signature: u32::from_be_bytes(*b"NUMO"), id: 1 }, target, 0, &mut key)
        };
        (status == 0 && !key.is_null()).then_some(HotKey(key))
    }
}
impl Drop for HotKey {
    fn drop(&mut self) {
        // SAFETY: the key was registered by this program and is given back once
        unsafe { UnregisterEventHotKey(self.0) };
    }
}
