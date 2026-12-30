//! Everything that differs between operating systems. Both modules offer the same functions.

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(target_os = "macos", path = "macos.rs")]
mod imp;

#[cfg(windows)]
mod windows_blur;

pub use imp::*;

#[cfg(not(any(windows, target_os = "macos")))]
compile_error!("Screen Draw supports Windows and macOS only");
