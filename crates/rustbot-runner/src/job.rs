//! Ends a bot together with the program that started it on Windows (D-206): the launcher's,
//! since `schtasks /End` ends only the program the task started, and the one Run started,
//! also when the app crashes. The bot, their child, would stay online.

// std has no job objects (D-206 allows `windows-sys` for them).
#![allow(unsafe_code)]

use std::io;
use std::mem::size_of;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, IntoRawHandle as _, OwnedHandle};
use std::process::Child;
use std::ptr;

use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// Ends the program it holds, and what that one started, once it is dropped. Windows drops
/// it when this process ends, however that happens.
#[derive(Debug)]
pub(crate) struct Leash(#[allow(dead_code)] OwnedHandle); // its handle is all it does

impl Leash {
    /// Holds `child`.
    pub(crate) fn hold(child: &Child) -> io::Result<Self> {
        let job = new_job()?;
        // SAFETY: both handles are valid while `job` and `child` are.
        checked(unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) })?;
        Ok(Self(job))
    }
}

/// From now on, every program this process starts ends when this process does, however it
/// ends. Programs started before are not affected.
///
/// # Errors
/// Windows refused the job object.
pub fn end_children_with_this_process() -> io::Result<()> {
    let job = new_job()?;
    // SAFETY: both handles are valid; the second always means this process.
    checked(unsafe { AssignProcessToJobObject(job.as_raw_handle(), GetCurrentProcess()) })?;
    // The job ends its programs once its last handle closes, and this process is one of
    // them. So the handle stays open, and Windows closes it when this process is gone.
    let _ = job.into_raw_handle();
    Ok(())
}

fn checked(ok: i32) -> io::Result<()> {
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// A job object that ends its programs once its last handle closes.
fn new_job() -> io::Result<OwnedHandle> {
    // SAFETY: null means default security, so the handle is not inherited, and no name.
    let job = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
    if job.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the handle was just made, and nothing else owns it.
    let job = unsafe { OwnedHandle::from_raw_handle(job) };
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    #[allow(clippy::cast_possible_truncation)] // a struct of about 150 bytes
    let size = size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
    // SAFETY: `limits` is the struct this class of information takes, of `size` bytes.
    checked(unsafe {
        SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size,
        )
    })?;
    Ok(job)
}
