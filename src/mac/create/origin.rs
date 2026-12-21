//! Only an action from this exact app's embedded extension can create a file.
//! Launch Services preserves the original process's audit token for both warm
//! and cold openURLs deliveries. Never accept a sender PID from the URL.
use super::*;
use std::{ffi::c_void, ptr};

type Ref = *const c_void;
#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    static kSecGuestAttributeAudit: *const NSString;
    fn SecCodeCopyGuestWithAttributes(host: Ref, attrs: Ref, flags: u32, code: *mut Ref) -> i32;
    fn SecCodeCheckValidity(code: Ref, flags: u32, requirement: Ref) -> i32;
    fn SecCodeCopyPath(code: Ref, flags: u32, path: *mut *mut NSURL) -> i32;
    fn CFRelease(value: Ref);
}

fn sender() -> Option<PathBuf> {
    let event = NSAppleEventManager::sharedAppleEventManager().currentAppleEvent()?;
    // keySenderAuditTokenAttr is supplied by macOS and is read-only.
    let token: Option<R<NSAppleEventDescriptor>> =
        unsafe { msg_send![&*event, attributeDescriptorForKeyword:u32::from_be_bytes(*b"tokn")] };
    let data = token?.data();
    // Darwin mach/message.h defines audit_token_t as eight opaque u32s.
    if data.length() != std::mem::size_of::<[u32; 8]>() {
        return None;
    }
    // CFString, CFData, CFDictionary and CFURL are toll-free bridged. Both
    // Copy calls return a +1 reference. Release the SecCode on either outcome.
    unsafe {
        let attrs = NSDictionary::from_slices(&[&*kSecGuestAttributeAudit], &[&*data]);
        let mut code = ptr::null();
        if SecCodeCopyGuestWithAttributes(ptr::null(), R::as_ptr(&attrs).cast(), 0, &mut code) != 0
            || code.is_null()
        {
            return None;
        }
        let mut location = ptr::null_mut();
        let valid = SecCodeCheckValidity(code, 0, ptr::null()) == 0
            && SecCodeCopyPath(code, 0, &mut location) == 0;
        CFRelease(code);
        if !valid {
            return None;
        }
        path(&*R::from_raw(location)?)
    }
}

pub(in crate::mac) fn trusted_sender() -> bool {
    let Some(sender) = sender() else { return false };
    let expected = PathBuf::from(NSBundle::mainBundle().bundlePath().to_string())
        .join("Contents/PlugIns/PastesFinder.appex");
    sender == expected && expected.is_dir()
}
