//! OS integration. Each platform module provides the same set of functions;
//! everything above this layer is platform-independent.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;

#[cfg(not(any(target_os = "macos", windows)))]
compile_error!("GibberishFix supports macOS and Windows");
