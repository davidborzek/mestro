//! Restarting the board for an update: the last code that runs on
//! it — no shutdown script comes after this.

use std::ffi::CStr;
use std::io;
use std::time::Duration;

const DATA: &CStr = c"/data";
const BOOT: &CStr = c"/boot";

/// how often a busy /data is retried while processes wind down
const RELEASE_POLL: Duration = Duration::from_millis(100);
/// retries after SIGTERM (3 s): mestro, squeezelite and dropbear
/// get time to close their files
const TERM_POLLS: u32 = 30;
/// retries after SIGKILL (1 s): what ignored SIGTERM is gone
const KILL_POLLS: u32 = 10;

/// one thing the shutdown does to the system
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Sync,
    /// the terminal this runs in goes down with the other
    /// processes: its SIGHUP must not end the reboot
    IgnoreHangup,
    /// SIGTERM to every process but this one and init
    Terminate,
    /// SIGKILL to every process but this one and init
    Kill,
    Unmount(&'static CStr),
    RemountReadOnly(&'static CStr),
}

/// a FAT volume is marked clean when its superblock goes read-only
/// (remount) or away (the last unmount). /data has TWO mounts of the
/// same superblock: kinit mounts it before the chroot, S02data again
/// inside it — so an unmount of /data here only drops the inner one,
/// the outer stays read-write and the volume dirty. A remount
/// read-only changes the shared superblock itself, whatever points at
/// it. It fails with EBUSY while files are open for writing, so like
/// a shutdown: sync, ask everybody to exit (TERM, then KILL), remount
/// /data read-only as soon as it lets go, then drop the inner mount
/// and /boot (no-op errors when not mounted). Every step is best
/// effort: the reboot goes on
fn release_partitions(act: &mut dyn FnMut(Action) -> io::Result<()>, pause: &mut dyn FnMut()) {
    let _ = act(Action::Sync);
    let _ = act(Action::IgnoreHangup);
    let _ = act(Action::Terminate);
    if !read_only(act, pause, TERM_POLLS) {
        let _ = act(Action::Kill);
        read_only(act, pause, KILL_POLLS);
    }
    let _ = act(Action::Unmount(DATA));
    let _ = act(Action::Unmount(BOOT));
    let _ = act(Action::Sync);
}

/// remount /data read-only, retrying while it is busy; true when it
/// went read-only or is not mounted at all (a volatile run)
fn read_only(
    act: &mut dyn FnMut(Action) -> io::Result<()>,
    pause: &mut dyn FnMut(),
    polls: u32,
) -> bool {
    for _ in 0..polls {
        match act(Action::RemountReadOnly(DATA)) {
            Err(e) if e.raw_os_error() == Some(libc::EBUSY) => pause(),
            _ => return true,
        }
    }
    false
}

/// a libc return value as a result; call it right after the libc
/// call, errno is only good until the next one
fn check(ret: libc::c_int) -> io::Result<()> {
    if ret == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// clean reboot of the board: sync, shut the partitions down (see
/// [`release_partitions`]), then the raw reboot(2). busybox
/// `reboot` asks PID 1 to restart userspace, but the whole system
/// lives in an initramfs: busybox init would tear everything down
/// and re-exec nothing — a black limbo instead of a reboot.
/// `into_trial` passes the `0 tryboot` argument busybox cannot —
/// the firmware's one-shot flag: that boot reads tryboot.txt, any
/// boot after it is back on config.txt — the audited unsafe site of
/// this crate
pub(super) fn reboot(into_trial: bool) -> io::Result<()> {
    // SAFETY: libc calls with our own arguments only: sync(2),
    // signal(2) (SIG_IGN), kill(2), umount(2) and mount(2) (remount,
    // no source or data) take no references beyond the NUL-terminated C strings
    // above, which live for the whole program, and for the raw
    // reboot(2) the magic and command constants come from libc,
    // with a NUL-terminated C string we own as RESTART2's
    // argument — nothing else is referenced
    // (unsafe_code is denied crate-wide — this is the audited
    // reboot path)
    #[allow(unsafe_code)]
    let ret = unsafe {
        release_partitions(
            &mut |action| match action {
                Action::Sync => {
                    libc::sync();
                    Ok(())
                }
                Action::IgnoreHangup => {
                    if libc::signal(libc::SIGHUP, libc::SIG_IGN) == libc::SIG_ERR {
                        Err(io::Error::last_os_error())
                    } else {
                        Ok(())
                    }
                }
                Action::Terminate => check(libc::kill(-1, libc::SIGTERM)),
                Action::Kill => check(libc::kill(-1, libc::SIGKILL)),
                Action::Unmount(path) => check(libc::umount(path.as_ptr())),
                Action::RemountReadOnly(path) => check(libc::mount(
                    std::ptr::null(),
                    path.as_ptr(),
                    std::ptr::null(),
                    libc::MS_REMOUNT | libc::MS_RDONLY,
                    std::ptr::null(),
                )),
            },
            &mut || std::thread::sleep(RELEASE_POLL),
        );
        libc::syscall(
            libc::SYS_reboot,
            libc::LINUX_REBOOT_MAGIC1 as libc::c_long,
            libc::LINUX_REBOOT_MAGIC2 as libc::c_long,
            if into_trial {
                libc::LINUX_REBOOT_CMD_RESTART2 as libc::c_long
            } else {
                libc::LINUX_REBOOT_CMD_RESTART as libc::c_long
            },
            if into_trial {
                c"0 tryboot".as_ptr() as libc::c_long
            } else {
                0
            },
        )
    };
    if ret == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// run the shutdown against a fake system: `remount_data`
    /// answers each read-only remount of /data (by its call number);
    /// unmounts succeed for /data and fail (not mounted) for /boot.
    /// The actions and the number of pauses are recorded
    fn shutdown(remount_data: impl Fn(usize) -> io::Result<()>) -> (Vec<Action>, usize) {
        let mut actions = Vec::new();
        let mut pauses = 0;
        let mut data_remounts = 0;
        release_partitions(
            &mut |action| {
                actions.push(action);
                match action {
                    Action::RemountReadOnly(path) if path == DATA => {
                        data_remounts += 1;
                        remount_data(data_remounts)
                    }
                    Action::Unmount(path) if path == BOOT => {
                        Err(io::Error::from_raw_os_error(libc::EINVAL))
                    }
                    _ => Ok(()),
                }
            },
            &mut || pauses += 1,
        );
        (actions, pauses)
    }

    fn busy() -> io::Result<()> {
        Err(io::Error::from_raw_os_error(libc::EBUSY))
    }

    fn count(actions: &[Action], action: Action) -> usize {
        actions.iter().filter(|a| **a == action).count()
    }

    #[test]
    fn data_goes_read_only_after_the_processes_were_asked_to_exit() {
        let (actions, pauses) = shutdown(|_| Ok(()));
        assert_eq!(
            actions,
            [
                Action::Sync,
                Action::IgnoreHangup,
                Action::Terminate,
                Action::RemountReadOnly(DATA),
                Action::Unmount(DATA),
                Action::Unmount(BOOT),
                Action::Sync,
            ]
        );
        assert_eq!(pauses, 0);
    }

    #[test]
    fn the_shared_superblock_goes_read_only_even_when_the_inner_unmount_would_succeed() {
        // /data is mounted twice (kinit outside the chroot, S02data
        // inside): only the read-only remount marks the FAT clean,
        // an unmount alone drops just the inner mount. The remount
        // must come first, the unmount is only tidying up
        let (actions, _) = shutdown(|_| Ok(()));
        let remount = actions
            .iter()
            .position(|a| *a == Action::RemountReadOnly(DATA))
            .expect("the read-only remount of /data runs");
        let unmount = actions
            .iter()
            .position(|a| *a == Action::Unmount(DATA))
            .unwrap();
        assert!(remount < unmount);
    }

    #[test]
    fn a_busy_data_partition_is_retried_without_killing() {
        let (actions, pauses) = shutdown(|call| if call < 4 { busy() } else { Ok(()) });
        assert_eq!(pauses, 3);
        assert!(!actions.contains(&Action::Kill));
        assert_eq!(count(&actions, Action::RemountReadOnly(DATA)), 4);
    }

    #[test]
    fn processes_that_ignore_term_are_killed_before_giving_up() {
        let kill_at = 1 + TERM_POLLS as usize;
        let (actions, _) = shutdown(|call| if call <= kill_at { busy() } else { Ok(()) });
        let kill = actions.iter().position(|a| *a == Action::Kill).unwrap();
        assert_eq!(
            count(&actions[..kill], Action::RemountReadOnly(DATA)),
            TERM_POLLS as usize
        );
        assert_eq!(
            actions[kill + 1..kill + 3],
            [Action::RemountReadOnly(DATA), Action::RemountReadOnly(DATA)]
        );
    }

    #[test]
    fn a_data_partition_that_stays_busy_still_lets_the_reboot_go_on() {
        let (actions, pauses) = shutdown(|_| busy());
        assert_eq!(pauses, (TERM_POLLS + KILL_POLLS) as usize);
        assert_eq!(
            actions[actions.len() - 3..],
            [Action::Unmount(DATA), Action::Unmount(BOOT), Action::Sync]
        );
    }

    #[test]
    fn a_data_partition_that_is_not_mounted_needs_nothing_more() {
        let (actions, pauses) = shutdown(|_| Err(io::Error::from_raw_os_error(libc::EINVAL)));
        assert_eq!(pauses, 0);
        assert!(!actions.contains(&Action::Kill));
        assert_eq!(count(&actions, Action::RemountReadOnly(DATA)), 1);
    }

    #[test]
    fn the_boot_unmount_failing_changes_nothing() {
        // the fake answers EINVAL for /boot (not mounted): the last
        // sync still happens
        let (actions, _) = shutdown(|_| Ok(()));
        assert_eq!(actions.last(), Some(&Action::Sync));
        assert!(actions.contains(&Action::Unmount(BOOT)));
    }
}
