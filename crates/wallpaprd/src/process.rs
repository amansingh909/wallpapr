//! Starting other programs from wallpaprd.

use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command};

/// Spawns `cmd` with no signals blocked. wallpaprd blocks SIGTERM and SIGINT
/// to read them from its event loop, and a child would inherit that mask:
/// a window started from the tray could then not be stopped with SIGTERM.
pub fn spawn_clean(cmd: &mut Command) -> io::Result<Child> {
    // SAFETY: the hook runs in the forked child before exec and only calls
    // sigemptyset and sigprocmask, which are async-signal-safe.
    unsafe {
        cmd.pre_exec(|| {
            let mut none: libc::sigset_t = std::mem::zeroed();
            libc::sigemptyset(&mut none);
            if libc::sigprocmask(libc::SIG_SETMASK, &none, std::ptr::null_mut()) != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    cmd.spawn()
}
