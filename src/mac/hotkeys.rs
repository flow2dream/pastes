//! HIToolbox still supplies system-wide hot keys without a keyboard event tap.
use super::*;
use std::{ffi::c_void, ptr::null_mut};
type Handle = *mut c_void;
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct KeyId {
    signature: u32,
    serial: u32,
}
#[repr(C)]
struct Spec {
    class: u32,
    kind: u32,
}
const SIGN: u32 = u32::from_be_bytes(*b"Pstr");
#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> Handle;
    fn CreateEvent(
        allocator: Handle,
        class: u32,
        kind: u32,
        time: f64,
        flags: u32,
        result: *mut Handle,
    ) -> i32;
    fn SetEventParameter(
        event: Handle,
        name: u32,
        kind: u32,
        length: usize,
        data: *const KeyId,
    ) -> i32;
    fn ReleaseEvent(event: Handle);
    fn InstallEventHandler(
        target: Handle,
        handler: extern "C" fn(Handle, Handle, Handle) -> i32,
        count: usize,
        spec: *const Spec,
        context: Handle,
        result: *mut Handle,
    ) -> i32;
    fn RemoveEventHandler(handler: Handle) -> i32;
    fn GetEventParameter(
        event: Handle,
        name: u32,
        kind: u32,
        actual: *mut u32,
        length: usize,
        used: *mut usize,
        buffer: *mut KeyId,
    ) -> i32;
    fn RegisterEventHotKey(
        code: u32,
        mods: u32,
        id: KeyId,
        target: Handle,
        options: u32,
        result: *mut Handle,
    ) -> i32;
    fn UnregisterEventHotKey(key: Handle) -> i32;
}
extern "C" fn pressed(_: Handle, event: Handle, _: Handle) -> i32 {
    let mut id = KeyId::default();
    // The system provides the EventRef for the duration of this callback only.
    let r = unsafe {
        GetEventParameter(
            event,
            u32::from_be_bytes(*b"----"),
            u32::from_be_bytes(*b"hkid"),
            null_mut(),
            size_of::<KeyId>(),
            null_mut(),
            &mut id,
        )
    };
    if r != 0 || id.signature != SIGN {
        return -9874;
    }
    super::hotkey_pressed(id.serial);
    0
}
/// Check the Carbon ABI on a local event, without reserving a key combination
/// or posting any input to the system event queue.
pub fn check() -> Result<()> {
    let _handler = Hotkeys::new(false)?;
    let mut event = null_mut();
    // SAFETY: the event is owned from CreateEvent until ReleaseEvent. SetEventParameter
    // copies the repr(C) value, which stays valid for the entire call.
    unsafe {
        let status = CreateEvent(
            null_mut(),
            u32::from_be_bytes(*b"keyb"),
            5,
            0.,
            0,
            &mut event,
        );
        if status != 0 || event.is_null() {
            return Err(format!("CreateEvent ({status})").into());
        }
        let result = (|| -> Result<()> {
            for (signature, expected) in [(0, -9874), (SIGN, 0)] {
                let key = KeyId {
                    signature,
                    serial: 42,
                };
                let status = SetEventParameter(
                    event,
                    u32::from_be_bytes(*b"----"),
                    u32::from_be_bytes(*b"hkid"),
                    size_of::<KeyId>(),
                    &key,
                );
                if status != 0 || pressed(null_mut(), event, null_mut()) != expected {
                    return Err(format!("HIToolbox event check failed ({status})").into());
                }
            }
            Ok(())
        })();
        ReleaseEvent(event);
        result?;
    }
    println!("Carbon event handler, hotkey parameter and signature filtering passed");
    Ok(())
}
pub struct Hotkeys {
    handler: Handle,
    refs: [Option<(u32, Handle)>; PREFIX.len()],
    counter: u32,
    isolated: bool,
}
impl Hotkeys {
    pub fn new(isolated: bool) -> Result<Self> {
        let mut handler = null_mut();
        let spec = Spec {
            class: u32::from_be_bytes(*b"keyb"),
            kind: 5,
        };
        // One handler on the main event target. Drop unregisters all active references first.
        if !isolated {
            let status = unsafe {
                InstallEventHandler(
                    GetApplicationEventTarget(),
                    pressed,
                    1,
                    &spec,
                    null_mut(),
                    &mut handler,
                )
            };
            if status != 0 {
                return Err(format!("HIToolbox ({status})").into());
            }
        }
        Ok(Self {
            handler,
            refs: [None; PREFIX.len()],
            counter: 0,
            isolated,
        })
    }
    pub fn action(&self, serial: u32) -> Option<usize> {
        self.refs
            .iter()
            .position(|key| key.is_some_and(|(s, _)| s == serial))
    }
    pub fn install(&mut self, index: usize, key: Binding) -> Result<()> {
        if self.isolated || self.refs[index].is_some() {
            return Ok(());
        }
        self.counter = self.counter.wrapping_add(1).max(1);
        let id = KeyId {
            signature: SIGN,
            serial: self.counter,
        };
        let mut handle = null_mut();
        let status = unsafe {
            RegisterEventHotKey(
                key.code,
                key.mods,
                id,
                GetApplicationEventTarget(),
                1,
                &mut handle,
            )
        };
        if status != 0 || handle.is_null() {
            return Err(format!("{} ({status})", key.label()).into());
        }
        self.refs[index] = Some((id.serial, handle));
        Ok(())
    }
    pub fn stop(&mut self) {
        for key in &mut self.refs {
            if let Some((_, p)) = key.take() {
                unsafe {
                    UnregisterEventHotKey(p);
                }
            }
        }
    }
}
impl Drop for Hotkeys {
    fn drop(&mut self) {
        self.stop();
        if !self.handler.is_null() {
            unsafe {
                RemoveEventHandler(self.handler);
            }
        }
    }
}
pub fn mods(flags: NSEventModifierFlags) -> u32 {
    let mut m = 0;
    for (flag, key) in [
        (NSEventModifierFlags::Command, CMD),
        (NSEventModifierFlags::Shift, SHIFT),
        (NSEventModifierFlags::Option, ALT),
        (NSEventModifierFlags::Control, CTRL),
    ] {
        if flags.contains(flag) {
            m |= key
        }
    }
    m
}
