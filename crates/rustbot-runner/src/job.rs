//! Ends the launcher's bot together with the launcher on Windows (D-206). `schtasks /End`
//! ends only the program the task started, the launcher, and the bot, its child, would
//! stay online.

// std has no job objects (D-206 allows `windows-sys` for them).
#![allow(unsafe_code)]

use std::io;
use std::mem::size_of;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, IntoRawHandle as _, OwnedHandle};
use std::ptr;

use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// From now on, every program this process starts ends when this process does, however it
/// ends. Programs started before are not affected.
///
/// # Errors
/// Windows refused the job object.
pub fn end_children_with_this_process() -> io::Result<()> {
    let checked = |ok: i32| {
        if ok == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    };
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
    // SAFETY: both handles are valid; the second always means this process.
    checked(unsafe { AssignProcessToJobObject(job.as_raw_handle(), GetCurrentProcess()) })?;
    // The job ends its programs once its last handle closes, and this process is one of
    // them. So the handle stays open, and Windows closes it when this process is gone.
    let _ = job.into_raw_handle();
    Ok(())
}
