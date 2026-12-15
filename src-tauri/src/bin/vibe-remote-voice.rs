//! The only part that runs elevated: presses the microphone button on the Doubao toolbar. See `voice` in the core.
#![windows_subsystem = "windows"]

#[cfg(windows)]
fn main() {
    use vibe_remote_core::voice::{doubao, helper_loop};
    let mut args = std::env::args().skip(1);
    if let (Some(Ok(port)), Some(token)) = (args.next().map(|p| p.parse()), args.next()) {
        doubao::init();
        let _ = helper_loop(port, &token, doubao::start, doubao::stop);
    }
}

#[cfg(not(windows))]
fn main() {}
