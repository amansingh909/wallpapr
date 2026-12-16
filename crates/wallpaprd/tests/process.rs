use std::process::{Command, Stdio};

use wallpaprd::process::spawn_clean;

fn blocked_in(mut cmd: Command, clean: bool) -> String {
    cmd.args(["-c", "grep SigBlk /proc/self/status"])
        .stdout(Stdio::piped());
    let child = if clean {
        spawn_clean(&mut cmd)
    } else {
        cmd.spawn()
    }
    .unwrap();
    let out = child.wait_with_output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn children_start_with_no_signals_blocked() {
    // wallpaprd blocks SIGTERM and SIGINT to read them from its event loop.
    // A window it started from the tray inherited that mask live (SigBlk
    // 4002) and ignored SIGTERM; spawn_clean clears it.
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        libc::sigaddset(&mut set, libc::SIGTERM);
        libc::sigaddset(&mut set, libc::SIGINT);
        assert_eq!(
            libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut()),
            0
        );
    }
    assert_eq!(
        blocked_in(Command::new("/bin/sh"), true),
        "SigBlk:\t0000000000000000"
    );
}
