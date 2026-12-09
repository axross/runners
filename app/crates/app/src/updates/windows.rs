//! Windows' part of an update: a process handle tells when the agent has exited, without
//! unsafe code.

mod installer;
pub(super) use installer::{cleanup_staged, install};

use std::sync::{Arc, Mutex};

use marshal_session::{Process, Processes};
use winsafe::{self as w, co, guard::CloseHandleGuard};

// MSI packages use the Compound File Binary Format.
pub(super) const COMPOUND_FILE_HEADER: [u8; 8] = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];

pub(super) fn feed_target() -> Option<String> {
    let arch = match std::env::consts::ARCH {
        "x86" => "i686",
        "arm" => "armv7",
        arch @ ("x86_64" | "aarch64" | "riscv64") => arch,
        _ => return None,
    };
    Some(format!("windows-{arch}"))
}

/// opens processes by ID with the right to wait on them.
pub struct Handles;

impl Processes for Handles {
    fn open(&self, pid: u32) -> Result<Option<Arc<dyn Process>>, String> {
        match w::HPROCESS::OpenProcess(
            co::PROCESS::SYNCHRONIZE | co::PROCESS::QUERY_LIMITED_INFORMATION,
            false,
            pid,
        ) {
            Ok(handle) => Ok(Some(Arc::new(Handle(Mutex::new(handle))))),
            // no such process: it has exited
            Err(co::ERROR::INVALID_PARAMETER) => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }
}

struct Handle(Mutex<CloseHandleGuard<w::HPROCESS>>);

impl Process for Handle {
    fn has_exited(&self) -> bool {
        let handle = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        matches!(handle.WaitForSingleObject(Some(0)), Ok(co::WAIT::OBJECT_0))
    }
}
