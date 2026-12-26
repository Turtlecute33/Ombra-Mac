//! The recovery command `--cleanup` (DESIGN §5.13): the way out of a Mac without internet when the daemon does not answer. It needs
//! no launchd job, no XPC, no settings and no core. `main` calls it only as root, before the sandbox.
//!
//! `program` and `end` are also for the start of the daemon, which ends an older one (DESIGN §5.2).

use crate::{
    files::{Files, STATE_DIR, Wish},
    machine::{Fault, Link, Machine},
    sys::{Error, MacSystem, System},
};
use std::{
    ffi::OsString,
    fs,
    io::{self, ErrorKind, Write},
    net::{Ipv4Addr, Ipv6Addr},
    os::{fd::OwnedFd, unix::ffi::OsStringExt},
    path::{Path, PathBuf},
    process::ExitCode,
    thread,
    time::{Duration, Instant},
};

/// The time for a process to end after `SIGKILL`.
const KILL_LIMIT: Duration = Duration::from_secs(2);
/// The size of the path buffer that `proc_pidpath` wants (`PROC_PIDPATHINFO_MAXSIZE`).
const PATH_SIZE: u16 = 4096;
/// More than the highest process ID of macOS (99998), so the list of all processes always has room.
const ALL_PROCESSES: usize = 100_000;

/// Runs all steps, also after an error, and prints one line for each. Exit 0 only if no rule is left and the next start of the
/// daemon finds no wish.
pub fn run() -> ExitCode {
    // Not `println!`: a closed output must not end the command before the lock is open.
    let print = |line: &str| drop(writeln!(io::stdout(), "{line}"));
    let program = program(own_id());
    if clean(Path::new(STATE_DIR), 0, program.as_deref(), MacSystem::default(), print) { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

/// `program` is the path of this file: step 2 ends each other process of it. So a test must give another path.
fn clean(state: &Path, owner: libc::uid_t, program: Option<&Path>, sys: impl System, print: impl Fn(&str)) -> bool {
    let step = |name: &str, result: Result<(), Error>| {
        print(&result.map_or_else(|error| format!("{name}: {error}"), |()| format!("{name}: done")));
        result.is_ok()
    };
    // The wish first: launchd can start the daemon again at each moment, and it must find none. Then one more time, because the daemon can
    // store it again until its end (code-pre-sandbox PS-7).
    const FORGET: &str = "Turn off the VPN and its kill switch";
    let (files, forgotten) = forget(state, owner);
    let is_forgotten = step(FORGET, forgotten);
    step("Stop the daemon", stop(files.as_ref(), program));
    let (_, again) = forget(state, owner);
    let is_forgotten = (again == forgotten || step(FORGET, again)) && is_forgotten;
    let unlocked = Machine::new(sys, NoDevice).unlock().map_err(|fault| match fault {
        Fault::Lock(error) | Fault::Unlock(error) | Fault::Device(error) | Fault::Dns(error) => error,
    });
    let unlocked = step("Remove the leak lock", unlocked);
    if unlocked {
        print("pf can stay on, without Ombra rules, until the next restart.");
    }
    is_forgotten && unlocked
}

/// Step 1. Deletes `wanted` and `starts`. An absent folder is good and stays absent. A folder that `Files::open` refuses gets the
/// name `Ombra.damaged`: with it, each start of the daemon would take the wish as on (DESIGN §5.2 step 3).
fn forget(state: &Path, owner: libc::uid_t) -> (Option<Files>, Result<(), Error>) {
    if fs::symlink_metadata(state).is_err_and(|error| error.kind() == ErrorKind::NotFound) {
        return (None, Ok(()));
    }
    match Files::open(state, owner) {
        Ok(files) => {
            let deleted = files.set_wish(Wish::Off).and(files.clear_starts());
            (Some(files), deleted)
        }
        Err(_) => (None, set_aside(state)),
    }
}

/// None of these calls follows a link. An older `Ombra.damaged` that cannot be deleted shows as an error of the rename.
fn set_aside(state: &Path) -> Result<(), Error> {
    let damaged = state.with_extension("damaged");
    let _ = if fs::symlink_metadata(&damaged).is_ok_and(|data| data.is_dir()) {
        fs::remove_dir_all(&damaged)
    } else {
        fs::remove_file(&damaged)
    };
    fs::rename(state, damaged).map_err(|error| Error::io("rename of the state folder", &error))
}

/// Step 2. Finds the daemon in two ways. The record lock also finds an old one whose file is replaced. The path also finds one that
/// has no lock, because its state folder is wrong.
fn stop(files: Option<&Files>, program: Option<&Path>) -> Result<(), Error> {
    let owner = files.map_or(Ok(None), Files::lock_owner);
    let all = program.ok_or(Error::new("path of this program", 0)).and_then(processes);
    end(owner.ok().flatten().into_iter().chain(all.iter().flatten().copied()).collect())?;
    owner.and(all).map(drop)
}

/// Sends `SIGKILL` to each process of the list, and waits until all are gone, at most 2 s. A process that is gone already is no
/// error. It leaves out this process and all that `is_target` refuses.
pub fn end(mut processes: Vec<libc::pid_t>) -> Result<(), Error> {
    // SAFETY: the call has no pointer.
    let signal = |process: libc::pid_t, signal| if unsafe { libc::kill(process, signal) } == 0 { 0 } else { Error::last("").code };
    let own = own_id();
    processes.retain(|process| is_target(*process, own));
    for process in &processes {
        signal(*process, libc::SIGKILL);
    }
    let deadline = Instant::now() + KILL_LIMIT;
    loop {
        // The signal 0 only asks.
        processes.retain(|process| signal(*process, 0) != libc::ESRCH);
        if processes.is_empty() {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(Error::new("a daemon does not end", 0));
        }
        thread::sleep(Duration::from_millis(10));
    }
}

/// Never this process or launchd. 0 and less are no process for `kill`: -1 is each process of the Mac.
fn is_target(process: libc::pid_t, own: libc::pid_t) -> bool {
    process > 1 && process != own
}

/// The path of the program file of a process, without a link in it. It does not work in the sandbox.
pub fn program(process: libc::pid_t) -> Option<PathBuf> {
    let mut path = vec![0_u8; usize::from(PATH_SIZE)];
    // SAFETY: the kernel writes at most the given size, which is the size of the buffer.
    let length = unsafe { libc::proc_pidpath(process, path.as_mut_ptr().cast(), u32::from(PATH_SIZE)) };
    path.truncate(usize::try_from(length).ok().filter(|length| *length > 0)?);
    Some(OsString::from_vec(path).into())
}

/// All processes with this program file.
fn processes(file: &Path) -> Result<Vec<libc::pid_t>, Error> {
    const STEP: &str = "proc_listallpids";
    let mut all = vec![0; ALL_PROCESSES];
    let size = libc::c_int::try_from(size_of_val(&all[..])).map_err(|_| Error::new(STEP, 0))?;
    // SAFETY: the kernel writes at most `size` bytes, which is the size of the buffer. The result is a number of IDs.
    let count = unsafe { libc::proc_listallpids(all.as_mut_ptr().cast(), size) };
    let count = usize::try_from(count).ok().filter(|count| *count > 0).ok_or_else(|| Error::last(STEP))?;
    all.truncate(count);
    all.retain(|process| program(*process).as_deref() == Some(file));
    Ok(all)
}

/// The ID of this process, for `program`.
pub fn own_id() -> libc::pid_t {
    // SAFETY: the call has no argument and cannot fail.
    unsafe { libc::getpid() }
}

/// This process has no device: `Machine::unlock` only calls `detach`.
struct NoDevice;

impl Link for NoDevice {
    type Sender = ();

    fn alive(&self) -> bool {
        false
    }

    fn attach(&mut self, _: OwnedFd, _: Ipv4Addr, _: Ipv6Addr, (): &()) -> io::Result<()> {
        Err(ErrorKind::Unsupported.into())
    }

    fn set_sender(&mut self, _: Option<&()>) {}
    fn detach(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        files::tests::{Temp, c_path, lock_in_a_child, user},
        sys::{RuleSet, fake::FakeSystem},
    };
    use std::{
        cell::RefCell,
        env,
        os::unix::fs::symlink,
        process::{Child, Command, Stdio},
    };

    /// No process has this program.
    const NOBODY: &str = "/nowhere/ombrad";
    const DONE: [&str; 4] = [
        "Turn off the VPN and its kill switch: done",
        "Stop the daemon: done",
        "Remove the leak lock: done",
        "pf can stay on, without Ombra rules, until the next restart.",
    ];

    /// A Mac with the lock of a daemon that is gone.
    fn locked_mac() -> FakeSystem {
        let mut fake = FakeSystem::default();
        fake.pf_load(&RuleSet { tunnel: None, others: Vec::new(), lan: true }).unwrap();
        fake.pf_enable().unwrap();
        fake
    }

    /// The result, and the lines. `at_line` runs directly after each line, so between two steps.
    fn clean_with(state: &Path, program: Option<&Path>, fake: &FakeSystem, at_line: impl Fn(usize)) -> (bool, Vec<String>) {
        let lines = RefCell::new(Vec::new());
        let good = clean(state, user(), program, fake.clone(), |line| {
            lines.borrow_mut().push(line.to_owned());
            at_line(lines.borrow().len());
        });
        (good, lines.into_inner())
    }

    fn clean_nobody(temp: &Temp, fake: &FakeSystem) -> (bool, Vec<String>) {
        clean_with(&temp.state(), Some(Path::new(NOBODY)), fake, |_| ())
    }

    fn lives(process: libc::pid_t) -> bool {
        // SAFETY: the call has no pointer. The signal 0 only asks.
        unsafe { libc::kill(process, 0) == 0 }
    }

    fn id(child: &Child) -> libc::pid_t {
        child.id().try_into().unwrap()
    }

    /// Else a child that is killed stays as a zombie, and a zombie is not gone. The parent of the daemon is launchd.
    fn bury(mut child: Child) -> thread::JoinHandle<()> {
        thread::spawn(move || {
            // `wait` closes the input, and this ends the holder of the lock.
            let _input = child.stdin.take();
            child.wait().unwrap();
        })
    }

    const WAIT: &str = "OMBRAD_TEST_WAIT";

    /// Only a child of the next test does something here: it is a daemon that holds no lock.
    #[test]
    fn a_child_process_waits() {
        if env::var_os(WAIT).is_some() {
            thread::sleep(Duration::from_secs(60));
        }
    }

    #[test]
    fn first_the_wish_goes_then_each_daemon_ends_then_the_lock_opens() {
        let (temp, fake) = (Temp::new(), locked_mac());
        let files = temp.open().unwrap();
        files.set_wish(Wish::Always).unwrap();
        files.save_settings(&crate::protocol::Settings::default()).unwrap();
        files.count_start().unwrap();
        // One has the lock and another program file. The other one has our file and no lock.
        let (holder, answer) = lock_in_a_child(&temp);
        assert_eq!(answer, "Ok(None)");
        let copy = temp.state().canonicalize().unwrap().with_file_name("daemon");
        fs::copy(env::current_exe().unwrap(), &copy).unwrap();
        let other = Command::new(&copy)
            .args(["--exact", "cleanup::tests::a_child_process_waits"])
            .env(WAIT, "1")
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let processes = [id(&holder), id(&other)];
        while program(id(&other)).as_ref() != Some(&copy) {
            thread::sleep(Duration::from_millis(1));
        }
        let graves = [bury(holder), bury(other)];

        let (good, lines) = clean_with(&temp.state(), Some(&copy), &fake, |line| {
            assert_eq!(temp.names(), ["ombrad.lock", "settings.json"]);
            assert_eq!(processes.map(lives), [line < 2; 2], "line {line}");
            assert_eq!(fake.model().rules.is_some(), line < 3, "line {line}");
            if line > 1 {
                // The next daemon gets the lock. Else it sends `SIGKILL` to the holder, which has its own path (DESIGN §5.2).
                let (mut next, answer) = lock_in_a_child(&temp);
                assert_eq!(answer, "Ok(None)");
                next.kill().and_then(|()| next.wait()).unwrap();
            }
        });
        assert_eq!((good, lines), (true, DONE.map(str::to_owned).to_vec()));
        graves.into_iter().for_each(|grave| grave.join().unwrap());
    }

    /// At the end of its lock decision and at a connect, the daemon writes the wish. It can do this until its end (code-pre-sandbox PS-7).
    #[test]
    fn a_wish_that_the_daemon_stores_before_its_end_goes_too() {
        for can_go in [true, false] {
            let (temp, fake) = (Temp::new(), locked_mac());
            temp.open().unwrap().set_wish(Wish::Always).unwrap();
            // SAFETY: the path ends with a NUL.
            let flag = |flag| assert_eq!(unsafe { libc::chflags(c_path(&temp.file("wanted")).as_ptr(), flag) }, 0);
            let (good, lines) = clean_with(&temp.state(), Some(Path::new(NOBODY)), &fake, |line| {
                if line == 1 {
                    assert!(!temp.file("wanted").exists());
                    temp.open().unwrap().set_wish(Wish::Always).unwrap();
                    flag(if can_go { 0 } else { libc::UF_IMMUTABLE });
                }
            });
            assert_eq!((good, temp.open().unwrap().wish()), (can_go, !can_go));
            assert!(fake.model().rules.is_none());
            // The second look has a line only with another result.
            let mut expected = DONE.map(str::to_owned).to_vec();
            if !can_go {
                expected.insert(2, "Turn off the VPN and its kill switch: delete in the state folder (1)".to_owned());
                flag(0);
            }
            assert_eq!(lines, expected);
        }
    }

    #[test]
    fn an_absent_folder_stays_absent_and_the_lock_opens() {
        let (temp, fake) = (Temp::new(), locked_mac());
        assert_eq!(clean_nobody(&temp, &fake), (true, DONE.map(str::to_owned).to_vec()));
        assert!(fake.model().rules.is_none() && !temp.state().exists());
    }

    /// Each start of the daemon takes a wrong folder as "the wish is on".
    #[test]
    fn a_wrong_folder_gets_another_name_and_the_next_start_finds_no_wish() {
        type Make = fn(&Path);
        let makes: [(&str, Make); 3] = [
            ("a link", |path| symlink("outside", path).unwrap()),
            ("a file", |path| fs::write(path, "wrong").unwrap()),
            ("a folder", |path| {
                fs::create_dir(path).unwrap();
                fs::write(path.join("wanted"), "always\n").unwrap();
            }),
        ];
        for (kind, make) in makes {
            for (older, make_older) in makes {
                let (temp, fake) = (Temp::new(), locked_mac());
                let damaged = temp.state().with_file_name("state.damaged");
                fs::create_dir(temp.outside()).unwrap();
                fs::write(temp.outside().join("wanted"), "always\n").unwrap();
                make(&temp.state());
                make_older(&damaged);
                // The folder is right except for its owner.
                let owner = if kind == "a folder" { user() + 1 } else { user() };
                assert!(clean(&temp.state(), owner, Some(Path::new(NOBODY)), fake.clone(), |_| ()), "{kind}, {older}");
                assert!(!temp.state().exists() && fake.model().rules.is_none());
                let data = fs::symlink_metadata(&damaged).unwrap();
                assert_eq!((data.is_symlink(), data.is_dir()), (kind == "a link", kind == "a folder"), "{kind}, {older}");
                assert_eq!(fs::read_to_string(temp.outside().join("wanted")).unwrap(), "always\n");
                assert!(!temp.open().unwrap().wish());
            }
        }
    }

    #[test]
    fn an_error_does_not_skip_the_next_step_and_is_no_success() {
        // The rules stay.
        let (temp, fake) = (Temp::new(), locked_mac());
        temp.open().unwrap().set_wish(Wish::ThisBoot).unwrap();
        fake.fail(|call| matches!(call, crate::sys::fake::Call::PfClear), usize::MAX);
        let (good, lines) = clean_with(&temp.state(), None, &fake, |_| ());
        assert!(!good && !temp.open().unwrap().wish());
        assert_eq!(lines, [DONE[0], "Stop the daemon: path of this program (0)", "Remove the leak lock: pf_clear (5)"]);
        // The daemon was not found, but no rule and no wish is left.
        fake.repair();
        assert!(clean_with(&temp.state(), None, &fake, |_| ()).0 && fake.model().rules.is_none());

        // The wish stays, so the lock comes back.
        let (temp, fake) = (Temp::new(), locked_mac());
        temp.open().unwrap().set_wish(Wish::ThisBoot).unwrap();
        // SAFETY: the path ends with a NUL.
        let flag = |flag| assert_eq!(unsafe { libc::chflags(c_path(&temp.file("wanted")).as_ptr(), flag) }, 0);
        flag(libc::UF_IMMUTABLE);
        let (good, lines) = clean_nobody(&temp, &fake);
        flag(0);
        assert!(!good && fake.model().rules.is_none());
        assert_eq!(lines[0], "Turn off the VPN and its kill switch: delete in the state folder (1)");
        assert_eq!(lines[1..], DONE[1..]);
    }

    #[test]
    fn a_process_that_stays_is_an_error_after_2_seconds_and_a_dead_one_is_none() {
        let mut child = Command::new("/bin/sleep").arg("60").spawn().unwrap();
        // Nobody buries it, so it stays as a zombie.
        let start = Instant::now();
        assert_eq!(end(vec![id(&child)]), Err(Error::new("a daemon does not end", 0)));
        assert!(start.elapsed() >= KILL_LIMIT && start.elapsed() < KILL_LIMIT * 2);
        child.wait().unwrap();
        assert_eq!(end(vec![id(&child)]), Ok(()));
    }

    /// Not with `end`: a fault in it would end all processes of the user.
    #[test]
    fn no_signal_goes_to_a_group_to_launchd_or_to_this_process() {
        for (process, target) in [(libc::pid_t::MIN, false), (-1, false), (0, false), (1, false), (2, true), (500, false), (501, true)] {
            assert_eq!(is_target(process, 500), target, "{process}");
        }
    }

    #[test]
    fn a_program_is_found_by_its_real_path() {
        let own = env::current_exe().unwrap().canonicalize().unwrap();
        assert_eq!(program(own_id()), Some(own.clone()));
        assert!(processes(&own).unwrap().contains(&own_id()));
        assert_eq!(processes(Path::new(NOBODY)), Ok(vec![]));
        assert_eq!(program(libc::pid_t::MAX), None);
    }
}
