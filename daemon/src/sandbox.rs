//! Loads the Seatbelt profile (DESIGN §9.3).

use crate::sys::Error;
use std::{
    ffi::{CStr, CString, c_char, c_int, c_void},
    fs::File,
    iter, mem,
    os::unix::ffi::OsStrExt,
    path::Path,
    ptr,
};

const PROFILE: &str = include_str!("../sandbox.sb");

/// The type of `sandbox_init_with_parameters`: profile, flags, parameters, error text. It is not in `sandbox.h`. Chromium
/// (`sandbox/mac/seatbelt.cc`) and WebKit (`wtf/spi/darwin/SandboxSPI.h`) declare it in the same way. The parameters are a
/// list of name, value, name, value and a null pointer.
type Init = unsafe extern "C" fn(*const c_char, u64, *const *const c_char, *mut *mut c_char) -> c_int;

/// Puts this process and all its later children into the profile. There is no way back. `state_dir` is the state folder
/// without a link in its path, `service` the name of the Mach service. `Err` is a fault: the caller goes to recovery mode
/// and must not start the core (DESIGN §5.2.1).
pub fn enter(state_dir: &Path, service: &CStr) -> Result<(), Error> {
    let state_dir = CString::new(state_dir.as_os_str().as_bytes()).map_err(|_| Error::new("sandbox state path", 0))?;
    load(c"sandbox_init_with_parameters", &[(c"STATE", &state_dir), (c"SERVICE", service)])
}

/// Calls the function with this name. After an `Err`, take the process as one **without** a sandbox.
fn load(function: &CStr, parameters: &[(&CStr, &CStr)]) -> Result<(), Error> {
    let profile = CString::new(PROFILE).map_err(|_| Error::new("sandbox profile", 0))?;
    let list: Vec<_> = parameters.iter().flat_map(|(name, value)| [name.as_ptr(), value.as_ptr()]).chain(iter::once(ptr::null())).collect();
    // SAFETY: `Init` is the type of this function, and null becomes `None`.
    let init = unsafe { mem::transmute::<*mut c_void, Option<Init>>(find(function)) }.ok_or(Error::new("sandbox symbol", 0))?;
    let mut message = ptr::null_mut();
    // SAFETY: this is the `errno` of this thread. An error in the profile does not set it, so an old value would stay.
    unsafe { *libc::__error() = 0 };
    // SAFETY: the texts and the list live until the end of this function. The list ends with null. `message` is writable.
    let result = unsafe { init(profile.as_ptr(), 0, list.as_ptr(), &mut message) };
    let error = Error::last("sandbox_init_with_parameters");
    // SAFETY: this is the type of `sandbox_free_error` in `sandbox.h`, and null becomes `None`.
    let free = unsafe { mem::transmute::<*mut c_void, Option<unsafe extern "C" fn(*mut c_char)>>(find(c"sandbox_free_error")) };
    if let Some(free) = free {
        // SAFETY: `message` is null or the text of the call above. Nobody uses it after this line.
        unsafe { free(message) };
    }
    if result != 0 {
        return Err(error);
    }
    // The status alone is no proof: this function is not public, and a later macOS could keep only its name (DESIGN §9.4 item
    // 12). Each user can read this file, and only the profile denies it.
    match File::open("/sbin/pfctl") {
        Err(error) if error.raw_os_error() == Some(libc::EPERM) => Ok(()),
        _ => Err(Error::new("sandbox has no effect", 0)),
    }
}

/// Null if macOS does not have the function. With a direct link, the daemon would then not start (DESIGN §9.4 item 10).
fn find(function: &CStr) -> *mut c_void {
    // SAFETY: `function` ends with NUL. The call only looks at the libraries that are already loaded.
    unsafe { libc::dlsym(libc::RTLD_DEFAULT, function.as_ptr()) }
}

/// Each test starts its own test program again, because there is no way out of a profile.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        files::{Files, Wish},
        protocol::Settings,
        sys::{
            cf::{Queue, Store},
            pf, power,
        },
    };
    use std::{
        collections::BTreeSet,
        env,
        fs::{self, Permissions},
        io::{self, Write},
        net::{TcpListener, TcpStream, ToSocketAddrs, UdpSocket},
        os::{
            fd::{AsRawFd, FromRawFd, OwnedFd},
            unix::{
                fs::{OpenOptionsExt, PermissionsExt, chown, symlink},
                net::{UnixListener, UnixStream},
                process::ExitStatusExt,
            },
        },
        process::{Command, Output},
        time::UNIX_EPOCH,
    };

    /// The folder of the test. Only the child has this variable.
    const CHILD: &str = "OMBRA_SANDBOX_TEST";
    const SECRET: &str = "password = \"not-a-real-one\"\n";

    /// Runs `body` in a child: the same program, with `test` as the only test. The folder has `state`, made by `Files` as in the
    /// daemon, and the file `outside`. `Command` and not `fork`: the test program has many threads.
    fn in_child(test: &str, body: impl FnOnce(&Path)) {
        if let Some(folder) = env::var_os(CHILD) {
            return body(Path::new(&folder));
        }
        // The profile needs a path without a link: `/var` is one. The time and not the process ID: an aborted run leaves its
        // folder, and a later run can get the same ID.
        let folder = env::temp_dir().canonicalize().unwrap().join(format!("ombra-{}-{test}", UNIX_EPOCH.elapsed().unwrap().as_nanos()));
        fs::create_dir(&folder).unwrap();
        open_files(&folder);
        fs::write(folder.join("outside"), SECRET).unwrap();
        let child = Command::new(env::current_exe().unwrap())
            .args(["--exact", &format!("sandbox::tests::{test}"), "--test-threads=1"])
            .env(CHILD, &folder)
            .output();
        fs::remove_dir_all(&folder).unwrap();
        let Output { status, stdout, stderr } = child.unwrap();
        let (stdout, stderr) = (String::from_utf8_lossy(&stdout), String::from_utf8_lossy(&stderr));
        // With a wrong name, no test runs, and this is also a success.
        assert!(status.success() && stdout.contains("1 passed"), "{status}\n{stdout}\n{stderr}");
    }

    fn open_files(folder: &Path) -> Files {
        // SAFETY: the call has no argument and cannot fail.
        Files::open(&folder.join("state"), unsafe { libc::getuid() }).unwrap()
    }

    fn in_profile(test: &str, body: impl FnOnce(&Path)) {
        in_child(test, |folder| {
            assert_eq!(fs::read_to_string(folder.join("outside")).unwrap(), SECRET);
            enter(&folder.join("state"), c"app.ombra.mac.test").unwrap();
            body(folder);
        });
    }

    /// The one of the daemon (DESIGN §5.7.1). `-n`: it loads nothing.
    fn pfctl(arguments: &[&str]) -> Command {
        pf::child("/sbin/pfctl", arguments)
    }

    fn check_rules(text: &str) -> Output {
        let mut child = pfctl(&["-o", "none", "-nf", "-"]).spawn().unwrap();
        child.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
        child.wait_with_output().unwrap()
    }

    #[track_caller]
    fn denied<T>(result: io::Result<T>) {
        // Not `ErrorKind::PermissionDenied`: this is also EACCES, the answer of the mode of a file.
        assert_eq!(result.err().and_then(|error| error.raw_os_error()), Some(libc::EPERM));
    }

    /// The result of a system call, directly after it.
    fn result(value: c_int) -> io::Result<c_int> {
        if value < 0 { Err(io::Error::last_os_error()) } else { Ok(value) }
    }

    fn c_path(path: &Path) -> CString {
        CString::new(path.as_os_str().as_bytes()).unwrap()
    }

    /// Each form of the rule text (DESIGN §13.1) and the main ruleset of macOS.
    #[test]
    fn pfctl_checks_rules_in_the_profile() {
        // Before the profile, which closes this folder.
        let folder = fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../fixtures/pf")).unwrap();
        let forms: Vec<_> = folder.map(|file| fs::read_to_string(file.unwrap().path()).unwrap()).collect();
        assert!(!forms.is_empty());
        in_profile("pfctl_checks_rules_in_the_profile", |_| {
            for rules in &forms {
                let good = check_rules(rules);
                assert!(good.status.success(), "{}", String::from_utf8_lossy(&good.stderr));
            }
            assert!(!check_rules("pass quick on\n").status.success());
            // A real reload of the main ruleset also reads this list (`-n` does not).
            assert!(!fs::read("/etc/pf.os").unwrap().is_empty());
            let main = pfctl(&["-nf", "/etc/pf.conf"]).output().unwrap();
            assert!(main.status.success(), "{}", String::from_utf8_lossy(&main.stderr));
        });
    }

    /// The runtime starts after the profile.
    #[test]
    fn the_data_thread_gets_its_class_in_the_profile() {
        in_profile("the_data_thread_gets_its_class_in_the_profile", |_| {
            crate::raise_data_thread().unwrap();
        });
    }

    #[test]
    fn a_file_outside_the_state_folder_is_closed() {
        in_profile("a_file_outside_the_state_folder_is_closed", |folder| {
            let outside = folder.join("outside");
            denied(fs::read(&outside));
            denied(fs::write(&outside, "x"));
            denied(fs::hard_link(&outside, folder.join("state/hard")));
            denied(fs::rename(&outside, folder.join("state/moved")));
            denied(fs::write(folder.join("new"), "x"));
            denied(fs::read("/etc/hosts"));
        });
    }

    /// Without the profile, `pfctl` prints each line `name = value` of a file (PI-1).
    #[test]
    fn pfctl_cannot_print_a_file_outside_the_state_folder() {
        let print = |file: &Path| pfctl(&["-vnf", file.to_str().unwrap()]).output().unwrap();
        in_child("pfctl_cannot_print_a_file_outside_the_state_folder", |folder| {
            let outside = folder.join("outside");
            assert!(String::from_utf8_lossy(&print(&outside).stdout).contains("not-a-real-one"));
            enter(&folder.join("state"), c"app.ombra.mac.test").unwrap();
            let Output { status, stdout, stderr } = print(&outside);
            assert!(!status.success() && stdout.is_empty());
            assert!(String::from_utf8_lossy(&stderr).contains("Operation not permitted"));
        });
    }

    #[test]
    fn no_other_program_can_start() {
        in_profile("no_other_program_can_start", |folder| {
            let own = folder.join("state/program");
            File::options().write(true).create_new(true).mode(0o700).open(&own).unwrap().write_all(b"#!/bin/sh\n").unwrap();
            // In the way of the daemon. `posix_spawn` is closed for each program (code-pre-sandbox PS-2), and this says nothing about the
            // program.
            for program in ["/sbin/route", "/bin/sh", own.to_str().unwrap()] {
                denied(pf::child(program, &[]).spawn());
            }
        });
    }

    #[test]
    fn a_waiting_pfctl_can_be_killed() {
        in_profile("a_waiting_pfctl_can_be_killed", |_| {
            let mut child = pfctl(&["-nf", "-"]).spawn().unwrap();
            // It waits for the end of its input.
            std::thread::sleep(std::time::Duration::from_millis(100));
            assert!(child.try_wait().unwrap().is_none());
            child.kill().unwrap();
            assert_eq!(child.wait().unwrap().signal(), Some(libc::SIGKILL));
        });
    }

    /// Each of these would stay in the folder after an attacker is gone. The next start opens files before the sandbox.
    #[test]
    fn the_state_folder_has_only_normal_files_and_nobody_changes_their_attributes() {
        // `sys/acl.h`, `sys/fcntl.h` and `sys/stat.h`. A `filesec_t` has the owner, the mode and the access list for a new file.
        unsafe extern "C" {
            fn acl_init(count: c_int) -> *mut c_void;
            fn acl_from_text(text: *const c_char) -> *mut c_void;
            fn acl_set_file(path: *const c_char, kind: c_int, list: *mut c_void) -> c_int;
            fn filesec_init() -> *mut c_void;
            fn filesec_set_property(security: *mut c_void, property: c_int, value: *const c_void) -> c_int;
            fn openx_np(path: *const c_char, flags: c_int, security: *mut c_void) -> c_int;
            fn umaskx_np(security: *mut c_void) -> c_int;
        }
        const ACL_TYPE_EXTENDED: c_int = 0x100;
        const FILESEC_GROUP: c_int = 2;
        const FILESEC_ACL: c_int = 5;
        in_profile("the_state_folder_has_only_normal_files_and_nobody_changes_their_attributes", |folder| {
            let (state, core) = (folder.join("state"), folder.join("state/core"));
            let file = state.join("wanted");
            File::create_new(&file).unwrap();
            for place in [&state, &core] {
                let new = place.join("new");
                denied(symlink("/etc/hosts", &new));
                denied(fs::hard_link(&file, &new));
                denied(fs::create_dir(&new));
                // The full path is too long for a socket.
                env::set_current_dir(place).unwrap();
                denied(UnixListener::bind("new"));
                let (from, to) = (c_path(&file), c_path(&new));
                // SAFETY: both paths end with a NUL.
                denied(result(unsafe { libc::mkfifo(to.as_ptr(), 0o600) }));
                // SAFETY: as above.
                denied(result(unsafe { libc::clonefile(from.as_ptr(), to.as_ptr(), 0) }));
            }

            // SAFETY: the call has no argument and cannot fail.
            let user = unsafe { libc::getuid() };
            for path in [&state, &core, &file] {
                denied(fs::set_permissions(path, Permissions::from_mode(0o755)));
                denied(chown(path, Some(user), None));
                let (path, name) = (c_path(path), c"app.ombra.mac.test".as_ptr());
                // SAFETY: both texts end with a NUL, and the value has 1 byte.
                denied(result(unsafe { libc::setxattr(path.as_ptr(), name, name.cast(), 1, 0, 0) }));
                // SAFETY: the path ends with a NUL. The list is new and empty, and it stays.
                denied(result(unsafe { acl_set_file(path.as_ptr(), ACL_TYPE_EXTENDED, acl_init(1)) }));
                // SAFETY: the path ends with a NUL.
                denied(result(unsafe { libc::chflags(path.as_ptr(), libc::UF_IMMUTABLE) }));
            }
            let (path, name) = (c_path(&state), c"com.apple.metadata:com_apple_backup_excludeItem");
            // SAFETY: both texts end with a NUL. `Files::open` set this attribute.
            denied(result(unsafe { libc::removexattr(path.as_ptr(), name.as_ptr(), 0) }));

            // The rules above are for a file that exists. These calls give a new file its group and its access list at once
            // (code-pre-sandbox PS-4).
            let text = c"!#acl 1\ngroup:ABCDEFAB-CDEF-ABCD-EFAB-CDEF0000000C:everyone:12:deny:read\n";
            // SAFETY: the text ends with a NUL. The list stays.
            let list = unsafe { acl_from_text(text.as_ptr()) };
            assert!(!list.is_null());
            let everyone: libc::gid_t = 12;
            for (property, value) in [(FILESEC_ACL, (&raw const list).cast()), (FILESEC_GROUP, (&raw const everyone).cast())] {
                let path = c_path(&core.join(format!("new-{property}")));
                // SAFETY: the value has the type of its property, the path ends with a NUL, and the new object stays.
                let (open, mask) = unsafe {
                    let security = filesec_init();
                    assert_eq!(filesec_set_property(security, property, value), 0);
                    let open = result(openx_np(path.as_ptr(), libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL, security));
                    (open, result(umaskx_np(security)))
                };
                denied(open);
                denied(mask);
            }

            // A new folder would have a new mode, and a folder can take the name of each file. macOS ignores the case.
            for path in [&state, &core, &state.join("CORE")] {
                denied(fs::remove_dir(path));
                denied(fs::rename(path, state.join("starts")));
                denied(fs::rename(path, folder.join("away")));
                let (one, two) = (c_path(path), c_path(&file));
                // SAFETY: both paths end with a NUL.
                denied(result(unsafe { libc::renamex_np(one.as_ptr(), two.as_ptr(), libc::RENAME_SWAP) }));
            }
            assert!(fs::metadata(&file).unwrap().is_file());
        });
    }

    #[test]
    fn a_missing_state_folder_cannot_be_made() {
        in_child("a_missing_state_folder_cannot_be_made", |folder| {
            let state = folder.join("state");
            fs::remove_dir_all(&state).unwrap();
            enter(&state, c"app.ombra.mac.test").unwrap();
            denied(fs::create_dir(&state));
            denied(File::create(&state));
        });
    }

    #[test]
    fn files_and_locks_work_in_the_state_folder() {
        in_profile("files_and_locks_work_in_the_state_folder", |folder| {
            let mut files = open_files(folder);
            assert_eq!((files.set_wish(Wish::ThisBoot), files.wish()), (Ok(()), true));
            assert_eq!((files.set_wish(Wish::Off), files.wish()), (Ok(()), false));
            assert_eq!((files.save_settings(&Settings::default()), files.load_settings()), (Ok(()), (Settings::default(), vec![])));
            assert_eq!((files.count_start(), files.count_start(), files.clear_starts()), (Ok(1), Ok(2), Ok(())));
            assert_eq!((files.lock(), files.check_core()), (Ok(None), Ok(())));
            assert_eq!((files.set_login_user(Some(501)), files.login_user()), (Ok(()), Some(501)));
            for mut log in [files.open_log().unwrap(), files.open_detailed().unwrap()] {
                log.write_all(b"text\n").unwrap();
                // At its limit, a log starts again.
                log.set_len(0).unwrap();
                log.write_all(b"line\n").unwrap();
            }
            assert_eq!(files.read_log(true), "line\n\ndetailed.log\nline\n");
            files.delete_detailed().unwrap();
            // The flush of a connect. `Files` would go back to the slow one without a word.
            files.set_wish(Wish::ThisBoot).unwrap();
            for path in [folder.join("state"), folder.join("state/wanted")] {
                // SAFETY: the call has no pointer, and the descriptor is open until the end of the statement.
                assert_eq!(unsafe { libc::fcntl(File::open(path).unwrap().as_raw_fd(), libc::F_BARRIERFSYNC) }, 0);
            }

            // The calls of the core. It also asks for its folder, which is there.
            let (state, new) = (folder.join("state"), folder.join("state/core/new"));
            fs::create_dir_all(state.join("core")).unwrap();
            let mut file = File::options().write(true).create_new(true).mode(0o600).open(&new).unwrap();
            file.write_all(b"text").unwrap();
            file.sync_all().unwrap();
            fs::rename(&new, state.join("settings.json")).unwrap();
            File::open(&state).unwrap().sync_all().unwrap();
            assert_eq!(fs::read(state.join("settings.json")).unwrap(), b"text");
            // SAFETY: `flock` is plain data, and zero is a good value for each field.
            let mut lock: libc::flock = unsafe { mem::zeroed() };
            lock.l_type = libc::F_WRLCK;
            // SAFETY: the descriptor is open, and `lock` is a valid `flock`.
            assert_eq!(unsafe { libc::fcntl(file.as_raw_fd(), libc::F_SETLK, &raw const lock) }, 0);
            fs::remove_file(state.join("settings.json")).unwrap();
        });
    }

    /// The daemon opens its log in the profile. A wrong file there loses its name (code-pre-sandbox PS-3), as before the profile.
    #[test]
    fn a_wrong_log_is_replaced_in_the_profile() {
        in_child("a_wrong_log_is_replaced_in_the_profile", |folder| {
            let state = folder.join("state");
            symlink(folder.join("outside"), state.join("ombrad.log")).unwrap();
            fs::hard_link(folder.join("outside"), state.join("detailed.log")).unwrap();
            enter(&state, c"app.ombra.mac.test").unwrap();
            let files = open_files(folder);
            files.open_log().unwrap().write_all(b"line\n").unwrap();
            files.open_detailed().unwrap().write_all(b"more\n").unwrap();
            assert_eq!(files.read_log(true), "line\n\ndetailed.log\nmore\n");
        });
    }

    #[test]
    fn the_sockets_and_the_dynamic_store_of_the_daemon_work() {
        fn socket(domain: c_int, kind: c_int, protocol: c_int) -> io::Result<OwnedFd> {
            // SAFETY: the call has no pointer.
            let fd = result(unsafe { libc::socket(domain, kind, protocol) })?;
            // SAFETY: the descriptor is new, and nobody else has it.
            Ok(unsafe { OwnedFd::from_raw_fd(fd) })
        }
        in_profile("the_sockets_and_the_dynamic_store_of_the_daemon_work", |_| {
            socket(libc::PF_ROUTE, libc::SOCK_RAW, 0).unwrap();
            let connect_control = |name: &str| {
                let control = socket(libc::PF_SYSTEM, libc::SOCK_DGRAM, libc::SYSPROTO_CONTROL).unwrap();
                let mut info = libc::ctl_info { ctl_id: 0, ctl_name: [0; 96] };
                for (to, from) in info.ctl_name.iter_mut().zip(name.bytes()) {
                    *to = from.cast_signed();
                }
                // SAFETY: the descriptor is open, and the request reads and writes one `ctl_info`.
                result(unsafe { libc::ioctl(control.as_raw_fd(), libc::CTLIOCGINFO, &raw mut info) }).unwrap();
                let (family, address) = (libc::AF_SYSTEM.try_into().unwrap(), libc::AF_SYS_CONTROL.try_into().unwrap());
                let to = libc::sockaddr_ctl {
                    sc_len: 32,
                    sc_family: family,
                    ss_sysaddr: address,
                    sc_id: info.ctl_id,
                    sc_unit: 0,
                    sc_reserved: [0; 5],
                };
                // SAFETY: the pointer and the size are of one valid `sockaddr_ctl`.
                result(unsafe { libc::connect(control.as_raw_fd(), (&raw const to).cast(), 32) })
            };
            // The address lookup of libsystem uses this control. A connect to the utun control needs root.
            connect_control("com.apple.netsrc").unwrap();
            // Each user can connect to this one, and it names the connections of all programs. Only the profile denies it
            // (code-pre-sandbox PS-6).
            denied(connect_control("com.apple.network.statistics"));
            denied(socket(libc::PF_SYSTEM, libc::SOCK_RAW, libc::SYSPROTO_EVENT));
            let (a, b) = (UdpSocket::bind("127.0.0.1:0").unwrap(), UdpSocket::bind("127.0.0.1:0").unwrap());
            a.send_to(b"x", b.local_addr().unwrap()).unwrap();
            assert_eq!(b.recv(&mut [0; 8]).unwrap(), 1);
            UnixStream::connect("/var/run/mDNSResponder").unwrap();
            // This name needs no network. The lookup works without the directory service.
            assert!(("localhost", 1).to_socket_addrs().unwrap().all(|address| address.ip().is_loopback()));
            // Each Mac has this key.
            assert!(!Store::open().unwrap().get_many(&["Setup:/System"], &[]).unwrap().is_empty());
        });
    }

    /// Real calls, so that a line that is missing or too wide in the profile gives another answer. The child is no root.
    #[test]
    fn the_profile_opens_these_doors_and_no_other_one() {
        unsafe extern "C" {
            static bootstrap_port: libc::mach_port_t;
            fn bootstrap_look_up(bootstrap: libc::mach_port_t, name: *const c_char, port: *mut libc::mach_port_t) -> c_int;
            fn bootstrap_check_in(bootstrap: libc::mach_port_t, name: *const c_char, port: *mut libc::mach_port_t) -> c_int;
        }
        const NOT_PRIVILEGED: c_int = 1100; // BOOTSTRAP_NOT_PRIVILEGED
        in_profile("the_profile_opens_these_doors_and_no_other_one", |_| {
            // The profile lets it through, and then the mode of the device refuses a normal user.
            let pf = File::options().read(true).write(true).open("/dev/pf");
            assert_eq!(pf.unwrap_err().raw_os_error(), Some(libc::EACCES));
            for closed in ["/dev/null", "/Users", "/Library/Keychains/System.keychain", "/Library/LaunchDaemons", "/private/etc/passwd"] {
                denied(File::open(closed));
            }
            denied(File::create_new("/Library/LaunchDaemons/app.ombra.mac.test"));

            let mut port = 0;
            for (name, code) in [
                (c"com.apple.SystemConfiguration.configd", 0),
                (c"com.apple.system.opendirectoryd.libinfo", NOT_PRIVILEGED),
                (c"com.apple.securityd.xpc", NOT_PRIVILEGED),
            ] {
                // SAFETY: the name is a C string, and `port` is writable. libSystem set `bootstrap_port` at the start.
                assert_eq!(unsafe { bootstrap_look_up(bootstrap_port, name.as_ptr(), &raw mut port) }, code, "{name:?}");
            }
            for (name, code) in [(c"app.ombra.mac.test", 0), (c"app.ombra.mac.other", NOT_PRIVILEGED)] {
                // SAFETY: as above.
                assert_eq!(unsafe { bootstrap_check_in(bootstrap_port, name.as_ptr(), &raw mut port) }, code, "{name:?}");
            }

            // SAFETY: the calls have no pointer. The signal 0 only asks.
            denied(result(unsafe { libc::kill(libc::getppid(), 0) }));
            denied(TcpListener::bind("127.0.0.1:0"));
            // Nobody listens on this port: the packet went out.
            assert_eq!(TcpStream::connect("127.0.0.1:1").unwrap_err().raw_os_error(), Some(libc::ECONNREFUSED));
            power::watch(Queue::new(c"app.ombra.mac.test").unwrap(), || ()).unwrap();
        });
    }

    /// All that is open, and no line more: launchd, IOKit, the kernel values and the attributes of files each have an operation here
    /// (code-pre-sandbox PS-6). The kernel answers without a call. If this test fails after an update of macOS, look at each new name. An
    /// operation that helps an attacker goes into the second rule of the profile, another one into this list.
    #[test]
    fn the_profile_opens_exactly_these_operations_and_these_values() {
        unsafe extern "C" {
            // `libsystem_sandbox`. 0 is open, 1 is closed, -1 an error, for example a name that is no operation.
            fn sandbox_check(process: libc::pid_t, operation: *const c_char, filter: c_int, ...) -> c_int;
            fn getsectiondata(image: *const c_void, segment: *const c_char, section: *const c_char, size: *mut libc::c_ulong) -> *const u8;
        }
        const NO_REPORT: c_int = 0x4000_0000;
        const PATH: c_int = 1;
        const GLOBAL_NAME: c_int = 2;
        const INFO_TYPE: c_int = 8;
        // The profile itself opens `file-read-metadata`, `process-fork`, `process-info-codesignature` and `sysctl-read`. Version 1 opens
        // all others.
        const OPEN: [&str; 39] = [
            "asr-parser-enter",
            "coalition-info",
            "consume-extension",
            "darwin-notification-post",
            "exception-entitlement",
            "file-lock",
            "file-read-metadata",
            "file-test-existence",
            "fs-info",
            "iokit-open-service",
            "isp-command-send",
            "mach-bootstrap",
            "mach-cross-domain-lookup",
            "mach-derive-port",
            "mach-task-exception-port-set",
            "mach-task-special-port*",
            "mach-task-special-port-get",
            "mach-task-special-port-set",
            "necp-client-open",
            "process-codesigning",
            "process-exec-update-label",
            "process-fork",
            "process-info-codesignature",
            "process-info-sandbox-container",
            "process-iopolicy*",
            "process-iopolicy-get",
            "process-iopolicy-set",
            "sandbox-check",
            "socket-ioctl",
            "socket-option-get",
            "socket-option-set",
            "syscall-mach",
            "syscall-mig",
            "syscall-unix",
            "sysctl-read",
            "system-fcntl",
            "system-mac-syscall",
            "system-necp-client-action",
            "system-privilege",
        ];
        in_child("the_profile_opens_exactly_these_operations_and_these_values", |folder| {
            // The names are texts in the compiler of the profiles. Each other text there is no operation.
            // SAFETY: all texts end with a NUL. The library stays, so its texts also stay. `image` is writable.
            let texts = unsafe {
                let library = libc::dlopen(c"/usr/lib/libsandbox.1.dylib".as_ptr(), libc::RTLD_NOW);
                let mut image: libc::Dl_info = mem::zeroed();
                assert!(libc::dladdr(libc::dlsym(library, c"sandbox_compile_string".as_ptr()), &raw mut image) != 0);
                let mut size = 0;
                let texts = getsectiondata(image.dli_fbase, c"__TEXT".as_ptr(), c"__cstring".as_ptr(), &raw mut size);
                std::slice::from_raw_parts(texts, size.try_into().unwrap())
            };
            let names: BTreeSet<_> =
                texts.split_inclusive(|byte| *byte == 0).filter_map(|text| CStr::from_bytes_with_nul(text).ok()).collect();
            // SAFETY: the call has no pointer except the name, which ends with a NUL.
            let check = |name: &CStr| unsafe { sandbox_check(libc::getpid(), name.as_ptr(), NO_REPORT) };
            let names: Vec<_> = names.into_iter().filter(|name| check(name) != -1).collect();
            assert!(names.len() > 150, "{names:?}");
            enter(&folder.join("state"), c"app.ombra.mac.test").unwrap();
            let open: Vec<_> = names.into_iter().filter(|name| check(name) == 0).map(|name| name.to_str().unwrap()).collect();
            assert_eq!(open, OPEN);

            // The rules with a filter: the values of the profile, and some that must not come in with them.
            for (operation, filter, opened, closed) in [
                (c"process-exec*", PATH, &[c"/sbin/pfctl"][..], &[c"/bin/sh", c"/sbin/route"][..]),
                (
                    c"file-read-data",
                    PATH,
                    &[c"/", c"/dev/pf", c"/private/etc/pf.conf", c"/private/etc/pf.anchors/com.apple", c"/private/etc/protocols"],
                    &[c"/private/etc/hosts", c"/private/etc/master.passwd", c"/dev/bpf0", c"/Users", c"/Applications"],
                ),
                (c"file-write-data", PATH, &[c"/dev/pf"], &[c"/private/etc/pf.conf", c"/dev/bpf0", c"/Library/LaunchDaemons"]),
                (c"file-write-create", PATH, &[], &[c"/Library/LaunchDaemons/x", c"/private/tmp/x"]),
                (
                    c"network-outbound",
                    PATH,
                    &[c"/private/var/run/mDNSResponder"],
                    &[c"/private/var/run/usbmuxd", c"/private/var/run/syslog"],
                ),
                (
                    c"mach-lookup",
                    GLOBAL_NAME,
                    &[c"com.apple.SystemConfiguration.configd"],
                    &[c"com.apple.xpc.smd", c"com.apple.securityd", c"com.apple.diskarbitrationd"],
                ),
                (c"mach-register", GLOBAL_NAME, &[c"app.ombra.mac.test"], &[c"app.ombra.mac.other"]),
                (c"system-info", INFO_TYPE, &[c"net.link.addr"], &[c"net.other"]),
            ] {
                for (value, answer) in opened.iter().map(|value| (value, 0)).chain(closed.iter().map(|value| (value, 1))) {
                    // SAFETY: each of these filters takes one text, and both texts end with a NUL.
                    let found = unsafe { sandbox_check(libc::getpid(), operation.as_ptr(), filter | NO_REPORT, value.as_ptr()) };
                    assert_eq!(found, answer, "{operation:?} {value:?}");
                }
            }
        });
    }

    /// `(deny default)` does not cover these operations (DESIGN §9.3).
    #[test]
    fn other_processes_and_the_registry_of_this_mac_are_closed() {
        // `sys/cf.rs` and `sys/power.rs` link the two frameworks.
        unsafe extern "C" {
            fn IORegistryEntryFromPath(port: libc::mach_port_t, path: *const c_char) -> libc::mach_port_t;
            fn IORegistryEntryCreateCFProperties(
                entry: libc::mach_port_t,
                properties: *mut *mut c_void,
                allocator: *const c_void,
                options: u32,
            ) -> c_int;
            fn IORegistryEntrySetCFProperty(entry: libc::mach_port_t, name: *const c_void, value: *const c_void) -> c_int;
            fn CFDictionaryGetCount(dictionary: *const c_void) -> isize;
            fn CFStringCreateWithCString(allocator: *const c_void, text: *const c_char, encoding: u32) -> *const c_void;
        }
        const OPTIONS: &CStr = c"IODeviceTree:/options";
        const NOT_PERMITTED: c_int = 0xe000_02e2_u32.cast_signed(); // kIOReturnNotPermitted
        fn arguments_of_the_parent() -> io::Result<c_int> {
            // SAFETY: the call has no argument and cannot fail.
            let mut name = [libc::CTL_KERN, libc::KERN_PROCARGS2, unsafe { libc::getppid() }];
            let (mut value, mut size) = (vec![0_u8; 1 << 20], 1 << 20);
            // SAFETY: the name has 3 numbers, and the kernel writes at most `size` bytes. There is no new value.
            result(unsafe { libc::sysctl(name.as_mut_ptr(), 3, value.as_mut_ptr().cast(), &raw mut size, ptr::null_mut(), 0) })
        }
        // The first entry has the serial number, the second one the NVRAM. Only their number: the values are private.
        let properties = || {
            [c"IODeviceTree:/", OPTIONS].map(|path| {
                let mut found = ptr::null_mut();
                // SAFETY: the path is a C string, and `found` is writable. After a success it is a dictionary, which stays.
                unsafe {
                    let entry = IORegistryEntryFromPath(0, path.as_ptr());
                    let error = IORegistryEntryCreateCFProperties(entry, &raw mut found, ptr::null(), 0);
                    if error == 0 && !found.is_null() { CFDictionaryGetCount(found) } else { 0 }
                }
            })
        };
        // No NVRAM variable has this name, so the delete changes nothing.
        let delete_a_variable = || {
            // SAFETY: the texts are C strings, and 0x600 is ASCII. The two new objects are valid and stay.
            unsafe {
                let text = |text: &CStr| CFStringCreateWithCString(ptr::null(), text.as_ptr(), 0x600);
                let (name, value) = (text(c"IONVRAM-DELETE-PROPERTY"), text(c"ombra-absent-variable"));
                IORegistryEntrySetCFProperty(IORegistryEntryFromPath(0, OPTIONS.as_ptr()), name, value)
            }
        };
        // SAFETY: without a buffer, the call only gives the number of processes.
        let processes = || unsafe { libc::proc_listallpids(ptr::null_mut(), 0) };
        in_child("other_processes_and_the_registry_of_this_mac_are_closed", |folder| {
            arguments_of_the_parent().unwrap();
            assert!(processes() > 1 && properties().iter().all(|count| *count > 1));
            assert_eq!(delete_a_variable(), 0);
            enter(&folder.join("state"), c"app.ombra.mac.test").unwrap();
            denied(arguments_of_the_parent());
            assert!(processes() <= 0);
            assert_eq!((properties(), delete_a_variable()), ([0, 0], NOT_PERMITTED));
        });
    }

    /// launchd ends only the processes in the group of its job. A `pfctl` with its own group would live longer than the daemon and
    /// could open the lock under the next one (code-pre-sandbox PS-2). Both ways: the two calls, and the flags of `posix_spawn`, with which
    /// the kernel makes the group itself.
    #[test]
    fn a_child_cannot_leave_the_process_group_of_the_daemon() {
        in_profile("a_child_cannot_leave_the_process_group_of_the_daemon", |_| {
            // SAFETY: a new process, and not this one, because `setsid` always fails for the leader of a group. It makes only
            // calls that are permitted after a `fork`.
            let child = result(unsafe {
                let child = libc::fork();
                if child == 0 {
                    let one = libc::setsid() == -1 && *libc::__error() == libc::EPERM;
                    let two = libc::setpgid(0, 0) == -1 && *libc::__error() == libc::EPERM;
                    libc::_exit(if one && two { 0 } else { 1 });
                }
                child
            });
            let mut status = 0;
            // SAFETY: `status` is writable.
            let ended = unsafe { libc::waitpid(child.unwrap(), &raw mut status, 0) };
            assert!(ended > 0 && status == 0, "{status:#x}");

            const POSIX_SPAWN_SETSID: c_int = 0x400;
            for flag in [libc::POSIX_SPAWN_SETPGROUP, POSIX_SPAWN_SETSID] {
                let (mut attributes, mut child) = (ptr::null_mut(), 0);
                let arguments = [c"pfctl".as_ptr().cast_mut(), ptr::null_mut()];
                // SAFETY: the attributes are new and stay. All texts end with a NUL, and the list ends with null. Without rules and without
                // a command, `pfctl` only prints its usage.
                let error = unsafe {
                    assert_eq!(libc::posix_spawnattr_init(&raw mut attributes), 0);
                    assert_eq!(libc::posix_spawnattr_setflags(&raw mut attributes, flag.try_into().unwrap()), 0);
                    let program = c"/sbin/pfctl".as_ptr();
                    libc::posix_spawn(&raw mut child, program, ptr::null(), &raw const attributes, arguments.as_ptr(), ptr::null())
                };
                assert_eq!(error, libc::EPERM, "{flag:#x}");
            }
        });
    }

    #[test]
    fn a_missing_parameter_or_function_is_an_error() {
        // In a child: a wrong success would put all other tests into the profile.
        in_child("a_missing_parameter_or_function_is_an_error", |folder| {
            let state = CString::new(folder.join("state").into_os_string().into_encoded_bytes()).unwrap();
            let (state, service) = ((c"STATE", state.as_c_str()), (c"SERVICE", c"app.ombra.mac.test"));
            let init = c"sandbox_init_with_parameters";
            for parameters in [&[][..], &[state], &[service]] {
                assert_eq!(load(init, parameters), Err(Error::new("sandbox_init_with_parameters", 0)));
            }
            assert_eq!(load(c"sandbox_init_absent", &[state, service]), Err(Error::new("sandbox symbol", 0)));
            // This function has no arguments and gives 0. So the call works and does nothing.
            assert_eq!(load(c"issetugid", &[state, service]), Err(Error::new("sandbox has no effect", 0)));
            assert_eq!(enter(Path::new("a\0b"), service.1), Err(Error::new("sandbox state path", 0)));
            // The process is still open, and the same call with both parameters closes it.
            fs::read(folder.join("outside")).unwrap();
            load(init, &[state, service]).unwrap();
            denied(fs::read(folder.join("outside")));
        });
    }
}
