//! Screen Recording, Accessibility and Full Disk Access grants of klark itself.
//!
//! macOS judges a process by its *responsible* process, so a check made by a
//! klark command answers for whoever is responsible for that command: klark in
//! a klark pane, the terminal app anywhere else. The answer for klark comes from
//! a short-lived child running this same binary that is made responsible for
//! itself: to macOS that child is klark, as the klark server is. A fresh child
//! per check also avoids the answer CoreGraphics caches for a process's life.

use std::ffi::{CString, OsStr};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::time::{Duration, Instant};

use super::{cf_release, Boolean, CfStringRef, CfTypeRef};
use crate::platform::{PrivacyGrants, PrivacyPermission};

/// Exit code of the checking child: `PROBE_BASE` plus one bit per grant.
/// A crash or an older klark's "unknown option" (2) is not in this range.
const PROBE_BASE: i32 = 64;
const SCREEN_BIT: i32 = 1;
const ACCESSIBILITY_BIT: i32 = 2;
const FULL_DISK_BIT: i32 = 4;
const CHILD_TIMEOUT: Duration = Duration::from_secs(5);

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    #[link_name = "CGPreflightScreenCaptureAccess"]
    fn cg_preflight_screen_capture_access() -> bool;

    #[link_name = "CGRequestScreenCaptureAccess"]
    fn cg_request_screen_capture_access() -> bool;
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    #[link_name = "kAXTrustedCheckOptionPrompt"]
    static AX_TRUSTED_CHECK_OPTION_PROMPT: CfStringRef;

    #[link_name = "AXIsProcessTrusted"]
    fn ax_is_process_trusted() -> Boolean;

    #[link_name = "AXIsProcessTrustedWithOptions"]
    fn ax_is_process_trusted_with_options(options: CfTypeRef) -> Boolean;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    #[link_name = "kCFBooleanTrue"]
    static CF_BOOLEAN_TRUE: CfTypeRef;

    #[link_name = "kCFTypeDictionaryKeyCallBacks"]
    static CF_TYPE_DICTIONARY_KEY_CALLBACKS: libc::c_void;

    #[link_name = "kCFTypeDictionaryValueCallBacks"]
    static CF_TYPE_DICTIONARY_VALUE_CALLBACKS: libc::c_void;

    #[link_name = "CFDictionaryCreate"]
    fn cf_dictionary_create(
        allocator: CfTypeRef,
        keys: *const CfTypeRef,
        values: *const CfTypeRef,
        count: libc::c_long,
        key_callbacks: *const libc::c_void,
        value_callbacks: *const libc::c_void,
    ) -> CfTypeRef;
}

/// The grants macOS gives the klark binary at `exe`. `probe_args` make it call
/// [`privacy_probe_exit_code`] and exit with the result.
pub(crate) fn klark_privacy_grants(
    exe: &Path,
    probe_args: &[&str],
) -> io::Result<Option<PrivacyGrants>> {
    let code = run_as_own_responsible_process(exe, probe_args)?;
    decode_probe(code).map(Some).ok_or_else(|| {
        io::Error::other(format!(
            "the permission check of {} ended with status {code}",
            exe.display()
        ))
    })
}

/// Runs in the checking child.
pub(crate) fn privacy_probe_exit_code() -> i32 {
    // SAFETY: both calls take no arguments and only ask for this process's state.
    let (screen, accessibility) = unsafe {
        (
            cg_preflight_screen_capture_access(),
            ax_is_process_trusted(),
        )
    };
    encode_probe(PrivacyGrants {
        screen_recording: screen,
        accessibility: accessibility != 0,
        full_disk_access: crate::permissions::has_full_disk_access() != Some(false),
    })
}

fn encode_probe(grants: PrivacyGrants) -> i32 {
    PROBE_BASE
        + i32::from(grants.screen_recording) * SCREEN_BIT
        + i32::from(grants.accessibility) * ACCESSIBILITY_BIT
        + i32::from(grants.full_disk_access) * FULL_DISK_BIT
}

fn decode_probe(code: i32) -> Option<PrivacyGrants> {
    let bits = code - PROBE_BASE;
    (0..=SCREEN_BIT | ACCESSIBILITY_BIT | FULL_DISK_BIT)
        .contains(&bits)
        .then_some(PrivacyGrants {
            screen_recording: bits & SCREEN_BIT != 0,
            accessibility: bits & ACCESSIBILITY_BIT != 0,
            full_disk_access: bits & FULL_DISK_BIT != 0,
        })
}

/// Has the klark binary at `exe` ask macOS for a permission, which also puts it
/// in that System Settings list. `request_args` make it call
/// [`request_privacy_permission`].
pub(crate) fn request_klark_privacy(exe: &Path, request_args: &[&str]) -> io::Result<()> {
    run_as_own_responsible_process(exe, request_args).map(|_| ())
}

/// Runs in the asking child.
pub(crate) fn request_privacy_permission(permission: PrivacyPermission) {
    match permission {
        PrivacyPermission::ScreenRecording => {
            // SAFETY: takes no arguments; macOS shows its own dialog.
            unsafe { cg_request_screen_capture_access() };
        }
        PrivacyPermission::Accessibility => {
            // SAFETY: the keys and values are constants owned by the frameworks, the
            // callbacks are CoreFoundation's own, and the dictionary is released once.
            unsafe {
                let keys: [CfTypeRef; 1] = [AX_TRUSTED_CHECK_OPTION_PROMPT];
                let values = [CF_BOOLEAN_TRUE];
                let options = cf_dictionary_create(
                    std::ptr::null(),
                    keys.as_ptr(),
                    values.as_ptr(),
                    1,
                    &raw const CF_TYPE_DICTIONARY_KEY_CALLBACKS,
                    &raw const CF_TYPE_DICTIONARY_VALUE_CALLBACKS,
                );
                ax_is_process_trusted_with_options(options);
                if !options.is_null() {
                    cf_release(options);
                }
            }
        }
        // macOS has no way to ask for it.
        PrivacyPermission::FullDiskAccess => {}
    }
}

/// `responsibility_spawnattrs_setdisclaim` is not in the SDK headers (browsers and
/// debuggers use it), so it is looked up at run time.
fn disclaim_function(
) -> Option<unsafe extern "C" fn(*mut libc::posix_spawnattr_t, libc::c_int) -> libc::c_int> {
    // SAFETY: a lookup by constant name; the signature is the one Chromium and LLDB declare.
    unsafe {
        let address = libc::dlsym(
            libc::RTLD_DEFAULT,
            c"responsibility_spawnattrs_setdisclaim".as_ptr(),
        );
        (!address.is_null()).then(|| {
            std::mem::transmute::<
                *mut libc::c_void,
                unsafe extern "C" fn(*mut libc::posix_spawnattr_t, libc::c_int) -> libc::c_int,
            >(address)
        })
    }
}

fn check(result: libc::c_int) -> io::Result<()> {
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(result))
    }
}

/// Runs `exe args` silently as its own responsible process; returns its exit code.
fn run_as_own_responsible_process(exe: &Path, args: &[&str]) -> io::Result<i32> {
    let disclaim = disclaim_function()
        .ok_or_else(|| io::Error::other("this macOS cannot check klark's own permissions"))?;
    let exe = CString::new(exe.as_os_str().as_bytes()).map_err(io::Error::other)?;
    let args = args
        .iter()
        .map(|arg| CString::new(*arg))
        .collect::<Result<Vec<_>, _>>()
        .map_err(io::Error::other)?;
    let environment = std::env::vars_os()
        .filter_map(|(key, value)| {
            CString::new(
                [key.as_os_str(), OsStr::new("="), value.as_os_str()]
                    .map(OsStrExt::as_bytes)
                    .concat(),
            )
            .ok()
        })
        .collect::<Vec<_>>();
    let mut argv: Vec<*mut libc::c_char> = std::iter::once(&exe)
        .chain(&args)
        .map(|arg| arg.as_ptr().cast_mut())
        .collect();
    argv.push(std::ptr::null_mut());
    let mut envp: Vec<*mut libc::c_char> = environment
        .iter()
        .map(|entry| entry.as_ptr().cast_mut())
        .collect();
    envp.push(std::ptr::null_mut());

    let mut pid: libc::pid_t = 0;
    // SAFETY: attributes and file actions are initialised before use and destroyed
    // after the spawn; every pointer handed over outlives the call.
    unsafe {
        let mut attributes: libc::posix_spawnattr_t = std::mem::zeroed();
        check(libc::posix_spawnattr_init(&mut attributes))?;
        let mut actions: libc::posix_spawn_file_actions_t = std::mem::zeroed();
        let mut result = check(libc::posix_spawn_file_actions_init(&mut actions));
        if result.is_ok() {
            result = check(disclaim(&mut attributes, 1));
            for fd in 0..=2 {
                result = result.and_then(|()| {
                    check(libc::posix_spawn_file_actions_addopen(
                        &mut actions,
                        fd,
                        c"/dev/null".as_ptr(),
                        libc::O_RDWR,
                        0,
                    ))
                });
            }
            result = result.and_then(|()| {
                check(libc::posix_spawn(
                    &mut pid,
                    exe.as_ptr(),
                    &actions,
                    &attributes,
                    argv.as_ptr(),
                    envp.as_ptr(),
                ))
            });
            libc::posix_spawn_file_actions_destroy(&mut actions);
        }
        libc::posix_spawnattr_destroy(&mut attributes);
        result?;
    }
    wait_for_exit(pid)
}

fn wait_for_exit(pid: libc::pid_t) -> io::Result<i32> {
    let deadline = Instant::now() + CHILD_TIMEOUT;
    let mut status = 0;
    loop {
        // SAFETY: `pid` is our own child and has not been reaped yet.
        match unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) } {
            0 if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            0 => {
                // SAFETY: as above; the blocking wait follows a SIGKILL.
                unsafe {
                    libc::kill(pid, libc::SIGKILL);
                    libc::waitpid(pid, &mut status, 0);
                }
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "the permission check did not finish",
                ));
            }
            -1 => {
                let error = io::Error::last_os_error();
                if error.kind() != io::ErrorKind::Interrupted {
                    return Err(error);
                }
            }
            _ if libc::WIFEXITED(status) => return Ok(libc::WEXITSTATUS(status)),
            _ => return Err(io::Error::other("the permission check crashed")),
        }
    }
}

/// Opens System Settings at the list for `permission`.
pub(crate) fn open_privacy_settings(permission: PrivacyPermission) -> io::Result<()> {
    let pane = match permission {
        PrivacyPermission::ScreenRecording => "Privacy_ScreenCapture",
        PrivacyPermission::Accessibility => "Privacy_Accessibility",
        PrivacyPermission::FullDiskAccess => "Privacy_AllFiles",
    };
    let status = std::process::Command::new("/usr/bin/open")
        .arg(format!(
            "x-apple.systempreferences:com.apple.preference.security?{pane}"
        ))
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other("System Settings did not open"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_codes_round_trip_and_other_exits_are_not_answers() {
        for bits in 0..8 {
            let grants = PrivacyGrants {
                screen_recording: bits & 1 != 0,
                accessibility: bits & 2 != 0,
                full_disk_access: bits & 4 != 0,
            };
            assert_eq!(encode_probe(grants), PROBE_BASE + bits);
            assert_eq!(decode_probe(PROBE_BASE + bits), Some(grants));
        }
        for code in [0, 1, 2, 63, 72, 101, 127] {
            assert_eq!(decode_probe(code), None, "{code}");
        }
        assert!(decode_probe(privacy_probe_exit_code()).is_some());
    }

    #[test]
    fn a_disclaimed_child_returns_its_exit_code() {
        let sh = Path::new("/bin/sh");
        assert_eq!(
            run_as_own_responsible_process(sh, &["-c", "exit 66"]).unwrap(),
            66
        );
        assert!(run_as_own_responsible_process(sh, &["-c", "kill -9 $$"]).is_err());
        assert!(run_as_own_responsible_process(Path::new("/nonexistent/klark"), &[]).is_err());
    }
}
