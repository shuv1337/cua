//! Keep the display awake while an agent is working.
//!
//! On macOS 14 and later the screen saver and display sleep put the login
//! session behind the lock screen, even when no password is required. While
//! that holds, every app's accessibility windows read as empty and input goes
//! to the lock screen, so background actions cannot run. An agent working on
//! an idle Mac (no one touching the keyboard or mouse) hits this as soon as
//! the idle timer fires.
//!
//! Each tool call holds an IOKit `PreventUserIdleDisplaySleep` assertion (the
//! one `caffeinate -d` and video players take) until no tool has run for the
//! idle window. It only stops the *idle* timer: it never wakes a sleeping
//! display, dismisses the screen saver, or gets past a lock or password, and
//! the user can still sleep or lock the Mac by hand.
//!
//! The idle display-sleep path dims the display first, and loginwindow can
//! lock on that dim (`kLWLockFromDisplayDim`) without the screen saver ever
//! running. A `PreventUserIdleDisplaySleep` assertion holds off the idle dim as
//! well as the sleep that follows (the display stays at full brightness during
//! video playback, which takes the same assertion), so that lock does not fire
//! while the guard is held. It is not a system-sleep assertion: keeping the
//! machine awake is not enough, because the lock comes from the display path.
//!
//! `CUA_DRIVER_KEEP_DISPLAY_AWAKE` sets the idle window in seconds (default
//! 600); `0`, `off` or `false` turns the guard off.

use std::sync::OnceLock;
use std::time::Duration;

use core_foundation::base::TCFType;
use core_foundation::string::{CFString, CFStringRef};

use cua_driver_core::display_awake::ActivityGuard;
pub use cua_driver_core::display_awake::{
    idle_window_from_env, DEFAULT_IDLE_WINDOW, KEEP_DISPLAY_AWAKE_ENV,
};

type IOPMAssertionID = u32;
type IOReturn = i32;
const K_IOPM_ASSERTION_LEVEL_ON: u32 = 255;
const K_IO_RETURN_SUCCESS: IOReturn = 0;

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOPMAssertionCreateWithName(
        assertion_type: CFStringRef,
        assertion_level: u32,
        assertion_name: CFStringRef,
        assertion_id: *mut IOPMAssertionID,
    ) -> IOReturn;
    fn IOPMAssertionRelease(assertion_id: IOPMAssertionID) -> IOReturn;
}

struct Assertion(IOPMAssertionID);

impl Drop for Assertion {
    fn drop(&mut self) {
        unsafe { IOPMAssertionRelease(self.0) };
        tracing::debug!("display-awake guard released");
    }
}

/// Register the guard as the registry's tool-activity hook, unless the env
/// turns it off. Safe to call more than once.
pub fn install() {
    let Some(idle) = idle_window_from_env(std::env::var(KEEP_DISPLAY_AWAKE_ENV).ok().as_deref())
    else {
        tracing::info!("display-awake guard off ({KEEP_DISPLAY_AWAKE_ENV})");
        return;
    };
    cua_driver_core::tool_activity::set_tool_activity_fn(move || note_activity(idle));
}

/// Request an assertion and keep it until `idle` passes with no activity.
pub fn note_activity(idle: Duration) {
    static WORKER: OnceLock<Option<ActivityGuard>> = OnceLock::new();
    if let Some(worker) = WORKER.get_or_init(|| {
        ActivityGuard::start(idle, || create_assertion().map(Assertion))
            .map_err(|error| tracing::warn!(%error, "could not start display-awake worker"))
            .ok()
    }) {
        worker.note_activity();
    }
}

fn create_assertion() -> Option<IOPMAssertionID> {
    let kind = CFString::from_static_string("PreventUserIdleDisplaySleep");
    let name = CFString::from_static_string("Cua Driver: an agent is working on this Mac");
    let mut id: IOPMAssertionID = 0;
    let status = unsafe {
        IOPMAssertionCreateWithName(
            kind.as_concrete_TypeRef(),
            K_IOPM_ASSERTION_LEVEL_ON,
            name.as_concrete_TypeRef(),
            &mut id,
        )
    };
    if status == K_IO_RETURN_SUCCESS {
        tracing::debug!("display-awake guard held");
        Some(id)
    } else {
        tracing::warn!("could not keep the display awake: IOPMAssertionCreateWithName {status}");
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Holding and releasing the real assertion works and leaves nothing
    /// held. The idle timer is not reset, so this does not wake the display.
    #[test]
    fn assertion_is_created_and_released() {
        let id = create_assertion().expect("IOPMAssertionCreateWithName");
        assert_eq!(unsafe { IOPMAssertionRelease(id) }, K_IO_RETURN_SUCCESS);
    }
}
