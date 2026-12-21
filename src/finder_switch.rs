//! One non-sensitive UI preference shared with the sandboxed Finder extension.
//! The notification never authorizes a request. The host independently checks
//! both its preference and the system-supplied identity of the sending process.
use block2::{Block, RcBlock};
use dispatch2::DispatchQueue;
use std::ffi::{CString, c_char};

// Public libSystem notify.h functions. No file, clipboard, path or URL is sent.
unsafe extern "C" {
    fn getuid() -> u32;
    fn notify_register_check(name: *const c_char, token: *mut i32) -> u32;
    fn notify_register_dispatch(
        name: *const c_char,
        token: *mut i32,
        queue: &DispatchQueue,
        handler: &Block<dyn Fn(i32)>,
    ) -> u32;
    fn notify_get_state(token: i32, state: *mut u64) -> u32;
    fn notify_set_state(token: i32, state: u64) -> u32;
    fn notify_post(name: *const c_char) -> u32;
    fn notify_cancel(token: i32) -> u32;
}

pub struct MenuState {
    name: CString,
    token: i32,
}
impl MenuState {
    fn name(bundle: &str) -> Option<CString> {
        let uid = unsafe { getuid() };
        CString::new(format!("user.uid.{uid}.{bundle}.newFileMenu")).ok()
    }
    pub fn host(bundle: &str) -> Option<Self> {
        let name = Self::name(bundle)?;
        let mut token = -1;
        // notifyd owns the state while at least one registration is alive.
        if unsafe { notify_register_check(name.as_ptr(), &mut token) } != 0 {
            return None;
        }
        Some(Self { name, token })
    }
    pub fn publish(&self, enabled: bool) -> bool {
        // Zero is uninitialized, e.g. Finder started before its containing app.
        unsafe {
            notify_set_state(self.token, if enabled { 1 } else { 2 }) == 0
                && notify_post(self.name.as_ptr()) == 0
        }
    }
    pub fn observe(bundle: &str, on_change: fn(bool)) -> Option<Self> {
        let name = Self::name(bundle)?;
        let mut token = -1;
        let block = RcBlock::new(move |id: i32| {
            if let Some(enabled) = Self::read(id) {
                on_change(enabled)
            }
        });
        // The system copies the block. It captures no objects or borrowed state.
        if unsafe {
            notify_register_dispatch(name.as_ptr(), &mut token, DispatchQueue::main(), &block)
        } != 0
        {
            return None;
        }
        let registration = Self { name, token };
        if let Some(value) = registration.current() {
            on_change(value)
        }
        Some(registration)
    }
    pub fn current(&self) -> Option<bool> {
        Self::read(self.token)
    }
    fn read(token: i32) -> Option<bool> {
        let mut state = 0;
        if unsafe { notify_get_state(token, &mut state) } != 0 {
            return None;
        }
        match state {
            1 => Some(true),
            2 => Some(false),
            _ => None,
        }
    }
}
impl Drop for MenuState {
    fn drop(&mut self) {
        if self.token >= 0 {
            unsafe {
                notify_cancel(self.token);
            }
        }
    }
}
