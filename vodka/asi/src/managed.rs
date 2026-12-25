// SPDX-License-Identifier: GPL-3.0-or-later
use std::ffi::{CString, c_char};
unsafe extern "C" {
    fn RelayStart(path: *const c_char, port: i32);
    fn RelayStop();
}
pub struct Managed;
pub fn vodka(path: &std::path::Path, port: u16) -> Option<Managed> {
    let s = CString::new(path.to_str()?).ok()?;
    // The Go entry point copies the path before returning.
    unsafe {
        RelayStart(s.as_ptr(), port.into());
    }
    Some(Managed)
}
impl Drop for Managed {
    fn drop(&mut self) {
        unsafe { RelayStop() }
    }
}
