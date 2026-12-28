//! Opens files on Windows, as double-clicking them does.

use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr::{null, null_mut};

use windows_sys::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
};
use windows_sys::Win32::UI::Shell::{SE_ERR_ASSOCINCOMPLETE, SE_ERR_NOASSOC, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use super::{NO_SLICER, TIME_LIMIT, open_within};

/// If no app is registered, Windows may ask the user to choose one instead of
/// failing.
pub fn open(file: &Path) -> Result<(), String> {
    let file: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
    open_within(TIME_LIMIT, move || execute(&file))
}

/// Opens a path that ends in a zero.
fn execute(file: &[u16]) -> Result<(), String> {
    debug_assert_eq!(file.last(), Some(&0));
    // Some of the shell's extensions need COM, which is started for each thread.
    let options = (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32;
    // SAFETY: these may be called on any thread. Each successful start, which is
    // never negative, is paired with an end. The path ends in a zero and outlives
    // the call, and the other pointers may be null.
    let result = unsafe {
        let started = CoInitializeEx(null(), options);
        // No verb means what double-clicking does.
        let result = ShellExecuteW(
            null_mut(),
            null(),
            file.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        );
        if started >= 0 {
            CoUninitialize();
        }
        // This is a number, and only has the type of a pointer for old programs.
        result as usize
    };
    match u32::try_from(result) {
        Ok(SE_ERR_NOASSOC | SE_ERR_ASSOCINCOMPLETE) => Err(NO_SLICER.to_owned()),
        Ok(error @ 0..=32) => Err(format!(
            "Could not open the slicer: Windows gave error {error}."
        )),
        _ => Ok(()),
    }
}
