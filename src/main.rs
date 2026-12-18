#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
fn main() {
    objc2::rc::autoreleasepool(|_| {
        if let Err(e) = mac::run() {
            eprintln!("Pastes: {e}");
            std::process::exit(1);
        }
    })
}
#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("Pastes requires macOS 26 or later.");
    std::process::exit(1);
}
