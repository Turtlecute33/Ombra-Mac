//! The root daemon of Ombra Mac: its start-up order (DESIGN §5.2) and the choice of recovery mode (§5.2.1).
//!
//! **No check may end the process before the lock decision.** The listener comes before the sandbox and the core, so that Disconnect
//! also works after a fault of them. There is no clean exit: each end is a crash, and each start repairs (DESIGN §5.12).

#![warn(clippy::undocumented_unsafe_blocks)]
// The daemon must not end by a panic, and a number must not lose a part.
#![cfg_attr(
    not(test),
    warn(clippy::unwrap_used, clippy::expect_used, clippy::cast_possible_truncation, clippy::cast_possible_wrap, clippy::cast_sign_loss)
)]

mod account;
mod bridge;
mod cleanup;
mod control;
mod engine;
mod files;
mod ipc;
mod log;
mod machine;
mod protocol;
mod sandbox;
mod sys;

use crate::{
    bridge::Bridge,
    control::{Control, Event, Events, Look, Parts, keep_details, look, warn},
    engine::Engine,
    files::{Files, NO_FOLDER, STATE_DIR, Wish},
    log::Log,
    machine::{Link, Machine},
    protocol::Settings,
    sys::{
        Error, GROUP, MacSystem, System,
        cf::{Queue, Store},
        monitor, power,
    },
};
use std::{
    env,
    ffi::OsString,
    hint::black_box,
    io::{self, Write},
    mem,
    path::Path,
    process::{self, ExitCode},
    ptr,
};
use tokio::{
    runtime::{self, Runtime},
    sync::{mpsc, watch},
};

/// The hash of the one app that gets replies (DESIGN §7.3). A `static`, so that build.zsh finds the 20 bytes in the file (§13.5).
#[used]
static APP: Option<[u8; 20]> = ipc::app_cdhash();

/// So many starts in one boot without a run of 60 s give recovery mode (DESIGN §5.2.1).
const MAX_STARTS: u32 = 3;
// `sysexits.h`: a wrong argument (DESIGN §5.2 step 1), and a user that is not root.
const USAGE: u8 = 64;
const NO_PERMISSION: u8 = 77;

fn main() -> ExitCode {
    let log = log::init();
    let arguments: Vec<_> = env::args_os().skip(1).collect();
    // SAFETY: the call has no argument and cannot fail.
    let user = unsafe { libc::geteuid() };
    match is_cleanup(&arguments, user) {
        Err((status, text)) => {
            // Not `eprintln!`: it panics if nobody reads.
            let _ = writeln!(io::stderr(), "{text}");
            ExitCode::from(status)
        }
        Ok(is_cleanup) => {
            // SAFETY: the call has no pointer and cannot fail.
            unsafe { libc::umask(0o077) };
            if is_cleanup { cleanup::run() } else { run(log) }
        }
    }
}

/// Step 1: no argument is the daemon, `--cleanup` the recovery command (DESIGN §5.13). `Err`: the exit status, and why.
fn is_cleanup(arguments: &[OsString], user: libc::uid_t) -> Result<bool, (u8, &'static str)> {
    let is_cleanup = match arguments {
        [] => false,
        [argument] if argument == "--cleanup" => true,
        _ => return Err((USAGE, "The only argument is --cleanup.")),
    };
    if user == 0 { Ok(is_cleanup) } else { Err((NO_PERMISSION, "This program needs root.")) }
}

/// The steps 2 to 10 of DESIGN §5.2.
fn run(log: &'static Log) -> ExitCode {
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "start");
    let folder = Path::new(STATE_DIR);
    // Step 2, before the first socket and the first thread: `pf` reads the group that a socket got when it was made (MT-21).
    // SAFETY: the call has no pointer.
    let group = if unsafe { libc::setgid(GROUP) } == 0 { Ok(()) } else { Err(Error::last("setgid")) };
    // Steps 3 and 4. The channel and the bridge do nothing yet.
    let stored = Stored::read(folder, 0);
    let (events, receiver) = mpsc::unbounded_channel();
    let (bridge, tun) = Bridge::new(events.clone());
    let mut machine = Machine::new(MacSystem::default(), tun);
    decide(&stored, &mut machine);
    // Step 5. From here on, only the end of the listener ends the process, or a Mac that gives us no thread.
    let end = move |error| -> ! { give_up(folder, 0, log, error) };
    let queue = match serve(APP, &events, move || end(Error::new("end of the listener", 0))) {
        Ok(queue) => queue,
        Err(error) => end(error),
    };
    // Step 6. The look at the config of the core comes first: the profile permits no rename of a link or a folder (code-pre-sandbox PS-3).
    let config = stored.files.as_ref().map_or(Ok(()), Files::check_core);
    let sandbox = sandbox::enter(folder, ipc::SERVICE);
    // Steps 7 and 8.
    if let Some(files) = &stored.files {
        let opened = files.open_log().map(|file| log.open(file));
        let details = keep_details(files, log, stored.settings.detailed_log);
        [opened, details].into_iter().filter_map(Result::err).for_each(warn);
    }
    log_memory_tagging();
    let can_start = can_start_core(stored.files.as_ref(), [group, config, sandbox]);
    // Step 9. The runtime is entered for the rest of this function: the core starts tasks (CI-15).
    let runtime = match start_runtime() {
        Ok(runtime) => runtime,
        Err(error) => end(Error::io("start of the runtime", &error)),
    };
    let _entered = runtime.enter();
    // An error means that there is a provider already (UD-11).
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let look = watch_mac(queue, &events);
    let (network, interface) = watch::channel(None);
    let core = can_start.then(|| Engine::new(&folder.join("core"), bridge, interface, events).ok()).flatten();
    if core.is_none() {
        tracing::warn!(step = "start", reason = "a fault", "recovery mode");
    }
    // Step 10.
    let Stored { files, settings, on } = stored;
    let push = Box::new(ipc::push);
    runtime.block_on(Control::new(Parts { machine, core, files, settings, on, look, network, push, log }).run(receiver));
    // "Try again" in recovery mode, or rules that only the next start can remove (LO-3). launchd starts the daemon again, whatever the
    // status is. Not a return: the end of the runtime waits for each name lookup of the core.
    process::exit(0)
}

/// What the state folder says about the last run (DESIGN §5.2 step 3).
struct Stored {
    /// `None`: a fault of the folder.
    files: Option<Files>,
    settings: Settings,
    /// The wish.
    on: bool,
}

impl Stored {
    fn read(folder: &Path, owner: libc::uid_t) -> Self {
        match Files::open(folder, owner) {
            Ok(mut files) => {
                if let Err(error) = take_record_lock(&mut files) {
                    warn(error);
                }
                let on = files.wish();
                Self { settings: files.load_settings().0, files: Some(files), on }
            }
            Err(error) => {
                warn(error);
                // Nobody asked for the VPN if there is no folder. In each other case nobody knows, and the closed values count.
                let is_absent = error.step == NO_FOLDER;
                let settings = if is_absent { Settings::default() } else { Settings::read(b"").0 };
                Self { files: None, settings, on: !is_absent }
            }
        }
    }
}

/// An older daemon that still lives would change the rules, so it ends here. A process of another program gets no signal: its lock on
/// our file must not decide about the lock of the Mac, and the start goes on without the record lock (IN-2).
fn take_record_lock(files: &mut Files) -> Result<(), Error> {
    let Some(holder) = files.lock()? else { return Ok(()) };
    let own = cleanup::program(cleanup::own_id());
    if holder <= 1 || own.is_none() || cleanup::program(holder) != own {
        return Err(Error::new("another program has the record lock", 0));
    }
    cleanup::end(vec![holder])?;
    match files.lock()? {
        None => Ok(()),
        Some(_) => Err(Error::new("a second daemon has the record lock", 0)),
    }
}

/// Step 4, the lock decision. The errors are in the log and in the state, and none stops the start.
fn decide<S: System, L: Link>(stored: &Stored, machine: &mut Machine<S, L>) {
    if !stored.on {
        let _ = machine.unlock();
        return;
    }
    let Settings { strict, lan, .. } = stored.settings;
    // In default mode, rules that `pfctl` could not remove in the sandbox must not come back (DESIGN §5.7.6, LO-3).
    let is_open = !strict && stored.files.as_ref().is_some_and(Files::starts_open);
    let _ = if is_open { machine.start_open(lan) } else { machine.lock(strict, lan) };
    // After the lock, which must not wait for the disk: the right line, if the old one was damaged or `always` (DESIGN §5.9).
    let line = Wish::on(stored.settings.kill_switch);
    if let Some(Err(error)) = stored.files.as_ref().map(|files| files.set_wish(line)) {
        warn(error);
    }
}

/// Step 5: the listener, and the queue of all callbacks. `Err`: the app can never come in.
fn serve(app: Option<[u8; 20]>, events: &Events, on_end: impl Fn() + Send + Sync + 'static) -> Result<Queue, Error> {
    let app = app.ok_or(Error::new("a build without the hash of the app", 0))?;
    let queue = Queue::new(c"app.ombra.mac.events")?;
    let events = events.clone();
    let on_request = move |user, request, answer| drop(events.send(Event::Request(user, request, answer)));
    ipc::listen(ipc::SERVICE, &app, queue, on_request, on_end)?;
    Ok(queue)
}

/// Ends the process with status 1, because without its service nobody can use the daemon (DESIGN §5.2 step 5). The lock stays as it is.
/// It can run on the events queue at each moment, so it opens the log by itself: the early lines have the reason.
fn give_up(folder: &Path, owner: libc::uid_t, log: &Log, Error { step, code }: Error) -> ! {
    tracing::error!(step, code, "the daemon ends");
    if let Ok(file) = Files::open(folder, owner).and_then(|files| files.open_log()) {
        log.open(file);
    }
    process::exit(1)
}

/// False: recovery mode (DESIGN §5.2.1). `faults`: the results of the steps 2 and 6. Each fault gets its line.
fn can_start_core(files: Option<&Files>, faults: [Result<(), Error>; 3]) -> bool {
    let mut faults: Vec<_> = faults.into_iter().filter_map(Result::err).collect();
    if let Some(files) = files {
        match files.count_start() {
            Ok(starts) if starts >= MAX_STARTS => faults.push(Error::new("three short runs", 0)),
            Ok(_) => {}
            // It never stops the start (OR-19).
            Err(error) => warn(error),
        }
    }
    faults.iter().copied().for_each(warn);
    files.is_some() && faults.is_empty()
}

/// Starts both monitors and gives the network of this moment. An error does not stop the start: Disconnect must work, and the log
/// has the reason (DESIGN §6.17).
fn watch_mac(queue: Queue, events: &Events) -> Look {
    let (network, wake) = (events.clone(), events.clone());
    let watched = monitor::watch(queue, move |snapshot| drop(network.send(Event::Network(look(&snapshot)))));
    let woken = power::watch(queue, move || drop(wake.send(Event::Wake)));
    [watched, woken].into_iter().filter_map(Result::err).for_each(warn);
    // After `watch`, so that no change is lost between the two.
    Store::open().and_then(|store| monitor::read(&store)).map_or_else(
        |error| {
            warn(error);
            Look::default()
        },
        |snapshot| look(&snapshot),
    )
}

/// The runtime with the one data thread (DESIGN §4.2).
fn start_runtime() -> io::Result<Runtime> {
    let runtime = runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build()?;
    // Not `on_thread_start`: tokio calls that one also for the threads of blocking calls, and they must not come before packets. This is
    // the first task, so the data thread has its class before the first packet.
    runtime.spawn(async {
        match raise_data_thread() {
            // 37. Less: a limit of the process holds the thread down, for example without `ProcessType` (PF-17).
            Ok(priority) => tracing::info!(priority, "data thread"),
            Err(error) => warn(error),
        }
    });
    Ok(runtime)
}

/// Gives this thread the class `USER_INITIATED`, and returns the priority that is then in force. Without a class it has 31, as most
/// programs. Then a build on all cores delays packets by some milliseconds, and a program with a higher class by some 100 ms (lab,
/// PF-19). `USER_INTERACTIVE` gives a daemon no more: the kernel lowers it to this class. The main thread stays at 31, so `pfctl`
/// never comes before a packet. If the main thread holds a lock that this thread needs, macOS lends it the priority.
fn raise_data_thread() -> Result<i32, Error> {
    // SAFETY: the call changes only this thread.
    let code = unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INITIATED, 0) };
    if code != 0 {
        return Err(Error::new("class of the data thread", code));
    }
    // SAFETY: the type has only numbers, so zeros are a valid value.
    let mut info: libc::thread_extended_info = unsafe { mem::zeroed() };
    let mut count = libc::THREAD_EXTENDED_INFO_COUNT;
    // SAFETY: the port is that of this thread and needs no release. The kernel writes at most `count` numbers into `info`.
    let code = unsafe {
        let thread = libc::pthread_mach_thread_np(libc::pthread_self());
        libc::thread_info(thread, libc::THREAD_EXTENDED_INFO as libc::thread_flavor_t, (&raw mut info).cast(), &raw mut count)
    };
    if code == libc::KERN_SUCCESS { Ok(info.pth_priority) } else { Err(Error::new("priority of the data thread", code)) }
}

/// Memory tagging needs the entitlements of the signature (DESIGN §9.2). With it, a pointer of `malloc` has a tag in the bits 56 to 59.
/// Some blocks, because one tag can be 0.
fn log_memory_tagging() {
    let blocks = black_box([(); 8].map(|()| Box::new([0_u8; 64])));
    let on = blocks.iter().any(|block| ptr::from_ref(&**block).addr() >> 56 & 0xf != 0);
    tracing::info!(on, "memory tagging");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        files::tests::{Temp, lock_in_a_child, user},
        protocol::{Code, Lock, Phase, Reply, Request, State},
        sys::fake::{Call, FakeSystem},
    };
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
        process::{Child, Command, Stdio},
        thread,
        time::Duration,
    };
    use tokio::{sync::oneshot, time};

    /// The state folder of a child of these tests.
    const CHILD: &str = "OMBRAD_TEST_START";
    const CORE_CHILD: &str = "OMBRAD_TEST_CORE";

    #[test]
    fn only_root_starts_the_daemon_and_the_only_argument_is_cleanup() {
        let of = |arguments: &[&str], user| {
            is_cleanup(&arguments.iter().map(OsString::from).collect::<Vec<_>>(), user).map_err(|(status, _)| status)
        };
        assert_eq!((of(&[], 0), of(&["--cleanup"], 0)), (Ok(false), Ok(true)));
        for wrong in [&["--clean"][..], &[""], &["--cleanup", "--cleanup"], &["-h"], &["--cleanup", ""]] {
            assert_eq!((of(wrong, 0), of(wrong, 501)), (Err(64), Err(64)), "{wrong:?}");
        }
        assert_eq!((of(&[], 501), of(&["--cleanup"], 501)), (Err(77), Err(77)));
    }

    fn class() -> u32 {
        let (mut class, mut offset) = (libc::qos_class_t::QOS_CLASS_UNSPECIFIED, 0);
        // SAFETY: both pointers are writable, and the thread is this one.
        assert_eq!(unsafe { libc::pthread_get_qos_class_np(libc::pthread_self(), &mut class, &mut offset) }, 0);
        class as u32
    }

    /// A child of a terminal stays at the priority 31 in each class (`task_policy.c` of XNU), so this test sees only the class.
    #[test]
    fn only_the_data_thread_has_the_higher_class() {
        let own = class();
        let runtime = start_runtime().unwrap();
        let (data, blocking) =
            runtime.block_on(async { (runtime.spawn(async { class() }).await.unwrap(), runtime.spawn_blocking(class).await.unwrap()) });
        assert_eq!(data, libc::qos_class_t::QOS_CLASS_USER_INITIATED as u32);
        assert_eq!(blocking, libc::qos_class_t::QOS_CLASS_DEFAULT as u32);
        assert_eq!(class(), own);
    }

    /// The steps of DESIGN §5.2 in the source. Only a start as root runs them, so this test holds their order.
    #[test]
    fn the_lock_decision_comes_before_the_listener_and_the_sandbox_before_the_network() {
        let source = include_str!("main.rs").split("#[cfg(test)]").next().unwrap();
        let run = source.split_once("\nfn run(").unwrap().1.split_once("\n}\n").unwrap().0;
        let steps = [
            "libc::setgid(GROUP)",
            "Stored::read(",
            "decide(&stored, &mut machine)",
            "serve(APP, ",
            "Files::check_core",
            "sandbox::enter(",
            "open_log()",
            "can_start_core(",
            "runtime.enter()",
            "install_default()",
            "watch_mac(",
            "Engine::new(",
            ".run(receiver)",
            "process::exit(0)",
        ];
        let places: Vec<_> = steps.iter().map(|step| run.find(step).expect(step)).collect();
        assert!(places.is_sorted(), "{places:?}");
        // Nothing before the lock decision can end the process.
        for end in ["end(", "return", "exit", "?;", "unwrap", "panic"] {
            assert!(!run[..places[2]].contains(end), "{end}");
        }
        let main = source.split_once("\nfn main(").unwrap().1.split_once("\n}\n").unwrap().0;
        assert!(main.find("log::init()").unwrap() < main.find("env::args_os()").unwrap());
        // No result is lost: without one of these, the core reads the network as root without a profile, or the folder of a user counts
        // (code-pre-sandbox PS-6).
        for text in [
            "let group = if unsafe { libc::setgid(GROUP) } == 0 { Ok(()) } else { Err(Error::last(\"setgid\")) };",
            "let stored = Stored::read(folder, 0);",
            "let sandbox = sandbox::enter(folder, ipc::SERVICE);",
            "let can_start = can_start_core(stored.files.as_ref(), [group, config, sandbox]);",
            "let core = can_start.then(|| Engine::new(",
        ] {
            assert_eq!(run.matches(text).count(), 1, "{text}");
        }
    }

    /// Reads the folder and decides. The calls of the system, and what is left of the folder.
    fn start(temp: &Temp) -> (Stored, FakeSystem, Vec<Call>) {
        let fake = FakeSystem::default();
        let stored = Stored::read(&temp.state(), user());
        decide(&stored, &mut Machine::new(fake.clone(), fake.clone()));
        let calls = fake.take_calls();
        (stored, fake, calls)
    }

    fn wanted(temp: &Temp) -> Option<String> {
        fs::read_to_string(temp.file("wanted")).ok()
    }

    #[test]
    fn with_the_wish_on_the_rules_are_the_first_call_and_they_have_the_stored_mode() {
        for (strict, lan) in [(false, true), (false, false), (true, true)] {
            for kill_switch in [false, true] {
                let temp = Temp::new();
                let files = temp.open().unwrap();
                files.save_settings(&Settings { strict, lan, kill_switch, ..Settings::default() }).unwrap();
                files.set_wish(Wish::Always).unwrap();
                let (stored, fake, calls) = start(&temp);
                assert!(matches!(&calls[0], Call::PfLoad(rules) if rules.lan == (lan && !strict) && rules.tunnel.is_none()), "{calls:?}");
                assert!(stored.on && fake.model().is_closed());
                // `always` without the switch lasts one restart at most.
                assert_eq!(wanted(&temp).unwrap() == "always\n", kill_switch);
            }
        }
    }

    /// Rules that `pfctl` could not remove in the sandbox must not come back at the next start (LO-3).
    #[test]
    fn with_the_mark_of_this_boot_a_start_in_default_mode_only_empties_the_anchor() {
        for (strict, on) in [(false, true), (true, true), (false, false)] {
            let temp = Temp::new();
            let files = temp.open().unwrap();
            files.save_settings(&Settings { strict, ..Settings::default() }).unwrap();
            files.set_wish(if on { Wish::ThisBoot } else { Wish::Off }).unwrap();
            files.mark_open_start().unwrap();
            let (stored, fake, calls) = start(&temp);
            let loads = calls.iter().filter(|call| matches!(call, Call::PfLoad(_))).count();
            assert_eq!((stored.on, loads, fake.model().rules.is_some()), (on, usize::from(strict), strict));
            assert_eq!(calls.contains(&Call::PfClear), !strict);
            assert_eq!(wanted(&temp).is_some(), on, "the wish stays");
        }
    }

    #[test]
    fn without_a_wish_the_anchor_is_emptied_and_an_error_does_not_stop_the_start() {
        let temp = Temp::new();
        let (stored, _, calls) = start(&temp);
        assert!(!stored.on && stored.files.is_some());
        assert!(calls.contains(&Call::PfClear) && !calls.iter().any(|call| matches!(call, Call::PfLoad(_) | Call::PfEnable)));
        assert_eq!(wanted(&temp), None);

        let fake = FakeSystem::default();
        fake.fail(Call::is_pf, usize::MAX);
        decide(&stored, &mut Machine::new(fake.clone(), fake));
    }

    /// The table of DESIGN §5.2 step 3.
    #[test]
    fn a_wrong_folder_locks_with_the_closed_values_and_only_a_folder_that_cannot_be_made_does_not() {
        type Make = fn(&Temp);
        let makes: [Make; 2] = [
            |temp| fs::write(temp.state(), "").unwrap(),
            |temp| {
                fs::create_dir(temp.outside()).unwrap();
                fs::write(temp.outside().join("settings.json"), r#"{"strict":false,"lan":true}"#).unwrap();
                symlink(temp.outside(), temp.state()).unwrap();
            },
        ];
        for make in makes {
            let temp = Temp::new();
            make(&temp);
            let (stored, _, calls) = start(&temp);
            assert!(stored.files.is_none() && stored.on && stored.settings.strict);
            assert!(matches!(&calls[0], Call::PfLoad(rules) if !rules.lan));
            assert!(!can_start_core(None, [Ok(()); 3]));
        }

        // Another mode is repaired, and its files count.
        let temp = Temp::new();
        temp.open().unwrap().save_settings(&Settings { kill_switch: true, ..Settings::default() }).unwrap();
        fs::set_permissions(temp.state(), fs::Permissions::from_mode(0o755)).unwrap();
        let (stored, ..) = start(&temp);
        assert!(stored.files.is_some() && !stored.on && stored.settings.kill_switch);

        // A full disk, and nobody asked for the VPN.
        let temp = Temp::new();
        let parent = temp.state().parent().unwrap().to_owned();
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o500)).unwrap();
        let (stored, fake, _) = start(&temp);
        assert!(stored.files.is_none() && !stored.on && !stored.settings.strict && fake.model().rules.is_none());
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).unwrap();
    }

    /// DESIGN §9.2: no kind of damage opens the local network.
    #[test]
    fn damaged_settings_lock_with_the_closed_rules() {
        for text in ["", "{", "[]", r#"{"lan":1}"#, r#"{"strict":"no","lan":true}"#] {
            let temp = Temp::new();
            temp.open().unwrap().set_wish(Wish::ThisBoot).unwrap();
            fs::write(temp.file("settings.json"), text).unwrap();
            let (stored, _, calls) = start(&temp);
            assert!(matches!(&calls[0], Call::PfLoad(rules) if !rules.lan && rules.others.is_empty()), "{text}");
            assert!(stored.settings.strict && !stored.settings.lan);
        }
    }

    /// `postinstall` makes a lost state folder again while rules are loaded. Without its settings, a strict lock would open for the local
    /// network and for other tunnels (code-pre-sandbox PS-1).
    #[test]
    fn an_install_over_a_lost_state_folder_locks_with_the_closed_values() {
        let script = include_str!("../../packaging/scripts/postinstall");
        let line = script.lines().find(|line| line.contains(r#">"$state.new/settings.json""#)).expect("postinstall writes the settings");
        let text = line.split('\'').nth(1).unwrap();
        let (settings, bad) = Settings::read(text.as_bytes());
        assert_eq!((settings.strict, settings.lan, bad), (true, false, vec![]));

        let temp = Temp::new();
        temp.open().unwrap().set_wish(Wish::ThisBoot).unwrap();
        fs::write(temp.file("settings.json"), format!("{text}\n")).unwrap();
        let (stored, _, calls) = start(&temp);
        assert!(stored.on && matches!(&calls[0], Call::PfLoad(rules) if !rules.lan && rules.others.is_empty()), "{calls:?}");
    }

    /// `wait` in its own thread: else a child that is killed stays as a zombie, and a zombie is not gone.
    fn bury(mut child: Child) -> thread::JoinHandle<Option<i32>> {
        thread::spawn(move || {
            let _input = child.stdin.take();
            std::os::unix::process::ExitStatusExt::signal(&child.wait().unwrap())
        })
    }

    /// The child has the program file of this test, as an older daemon has ours.
    #[test]
    fn an_older_daemon_ends_and_the_record_lock_is_ours() {
        let temp = Temp::new();
        let mut files = temp.open().unwrap();
        let (child, answer) = lock_in_a_child(&temp);
        assert_eq!(answer, "Ok(None)");
        let grave = bury(child);
        assert_eq!(take_record_lock(&mut files), Ok(()));
        assert_eq!(grave.join().unwrap(), Some(libc::SIGKILL));
        let (mut child, answer) = lock_in_a_child(&temp);
        assert_eq!(answer, format!("Ok(Some({}))", process::id()));
        child.kill().and_then(|()| child.wait()).unwrap();
    }

    #[test]
    fn another_program_with_the_record_lock_gets_no_signal_and_the_start_goes_on() {
        let temp = Temp::new();
        temp.open().unwrap().set_wish(Wish::ThisBoot).unwrap();
        fs::write(temp.file("ombrad.lock"), "").unwrap();
        // perl of macOS: a program with another path that takes the same kind of lock and waits for the end of its input.
        let code = "use Fcntl; my $lock = pack('qqiss', 0, 0, 0, F_WRLCK, 0); open(F, '+<', $ARGV[0]) or die; \
            fcntl(F, F_SETLK, $lock) or die; $| = 1; print \"ready\\n\"; <STDIN>";
        let mut child = Command::new("/usr/bin/perl")
            .args(["-e", code])
            .arg(temp.file("ombrad.lock"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        io::BufRead::read_line(&mut io::BufReader::new(child.stdout.take().unwrap()), &mut line).unwrap();
        assert_eq!(line, "ready\n");
        assert_eq!(take_record_lock(&mut temp.open().unwrap()), Err(Error::new("another program has the record lock", 0)));
        let (stored, fake, _) = start(&temp);
        assert!(stored.on && stored.files.is_some() && fake.model().is_closed());
        assert!(child.try_wait().unwrap().is_none(), "it lives");
        drop(child.stdin.take());
        assert!(child.wait().unwrap().success());
    }

    #[test]
    fn a_fault_of_the_group_the_config_or_the_sandbox_and_three_short_runs_give_recovery_mode() {
        let temp = Temp::new();
        let files = temp.open().unwrap();
        for place in 0..3 {
            let mut faults = [Ok(()); 3];
            faults[place] = Err(Error::new("test", 1));
            assert!(!can_start_core(Some(&files), faults));
            files.clear_starts().unwrap();
        }

        let start = || can_start_core(Some(&files), [Ok(()); 3]);
        assert_eq!([start(), start(), start(), start()], [true, true, false, false]);
        files.clear_starts().unwrap();
        assert!(start());
        // A count that cannot be stored is no fault (OR-19).
        fs::set_permissions(temp.state(), fs::Permissions::from_mode(0o500)).unwrap();
        assert!(start() && start() && start());
    }

    /// Only a child of the next test does something here: it ends as the daemon does.
    #[test]
    fn a_child_process_gives_up() {
        let Some(state) = env::var_os(CHILD) else { return };
        let (log, state) = (log::init(), std::path::PathBuf::from(state));
        let end = move |error| -> ! { give_up(&state, user(), log, error) };
        match env::var("OMBRAD_TEST_CAUSE").unwrap().as_str() {
            "hash" => match serve(None, &mpsc::unbounded_channel().0, || ()) {
                Err(error) => end(error),
                Ok(_) => process::exit(2),
            },
            // launchd does not know this name for this process, so libxpc ends the listener.
            "end" => {
                let (events, _receiver) = mpsc::unbounded_channel();
                assert!(serve(Some([1; 20]), &events, move || end(Error::new("end of the listener", 0))).is_ok());
                thread::sleep(Duration::from_secs(20));
            }
            // The shim starts one listener in a process. The second call is an error, as one of the pin call.
            "pin" => {
                let (events, _receiver) = mpsc::unbounded_channel();
                let _ = ipc::listen(c"app.ombra.mac.test", &[1; 20], Queue::new(c"app.ombra.mac.test").unwrap(), |_, _, _| (), || ());
                match serve(Some([1; 20]), &events, || ()) {
                    Err(error) => end(error),
                    Ok(_) => process::exit(2),
                }
            }
            _ => unreachable!(),
        }
    }

    /// DESIGN §5.2 step 5: the reason is in the file, and the lock and the wish stay.
    #[test]
    fn without_its_service_the_daemon_ends_with_status_1_and_writes_the_reason() {
        for (cause, reason) in [
            ("hash", "step=a build without the hash of the app code=0"),
            ("pin", "step=ombra_xpc_listen code=37"),
            ("end", "step=end of the listener code=0"),
        ] {
            let temp = Temp::new();
            temp.open().unwrap().set_wish(Wish::ThisBoot).unwrap();
            let child = Command::new(env::current_exe().unwrap())
                .args(["--exact", "tests::a_child_process_gives_up"])
                .env(CHILD, temp.state())
                .env("OMBRAD_TEST_CAUSE", cause)
                .output()
                .unwrap();
            let log = fs::read_to_string(temp.file("ombrad.log")).unwrap_or_default();
            assert_eq!(child.status.code(), Some(1), "{cause}: {log}");
            assert!(log.ends_with(&format!(" ERROR the daemon ends {reason}\n")), "{log}");
            assert!(wanted(&temp).is_some());
        }
    }

    #[test]
    fn the_monitors_start_without_root_and_give_the_network_of_this_moment() {
        let (events, mut receiver) = mpsc::unbounded_channel();
        let look = watch_mac(Queue::new(c"app.ombra.mac.test").unwrap(), &events);
        assert!(!look.ours);
        // Nothing changed, so there is no event.
        assert!(receiver.try_recv().is_err());
    }

    /// The start as a normal user, with a model of the system: the real core, the real bridge and the real `Tun` behind `Control`, all in
    /// the profile. There is no network for the core and no account, so it contacts nobody. As in the daemon, the loop runs on this
    /// thread and the core on one worker. Only a child does it, because there is no way out of the profile.
    #[test]
    fn the_real_core_runs_behind_the_loop_in_the_profile() {
        let Some(folder) = env::var_os(CORE_CHILD) else {
            let temp = Temp::new();
            temp.open().unwrap().set_wish(Wish::ThisBoot).unwrap();
            // What code in the sandbox can leave does not stop the VPN at a later start: a config that is too large
            // (code-pre-sandbox PS-3).
            fs::File::create(temp.file("core/config.json")).unwrap().set_len((16 << 20) + 1).unwrap();
            // The profile needs a path without a link.
            let child = Command::new(env::current_exe().unwrap())
                .args(["--exact", "tests::the_real_core_runs_behind_the_loop_in_the_profile"])
                .env(CORE_CHILD, temp.state().canonicalize().unwrap())
                .output()
                .unwrap();
            assert!(child.status.success(), "{}", String::from_utf8_lossy(&child.stdout));
            // The log has the steps, and the packet that nobody wanted.
            let log = temp.open().unwrap().read_log(false);
            for line in [
                "INFO state phase=Connecting problem=Some(NoInternet) lock=Off",
                "INFO dropped packets foreign=1 unwritten=0",
                "WARN core/config.json is set aside step=size of the config code=0",
            ] {
                assert_eq!(log.matches(line).count(), 1, "{log}");
            }
            // Without an account, the engine deletes each backup at once: it can have the number (CI-11).
            assert!(!temp.file("core/config-backup-refused.json").exists());
            assert!(!temp.file("wanted").exists() && !log.contains("recovery mode"));
            return;
        };
        let folder = Path::new(&folder);
        let log = log::init();
        let fake = FakeSystem::default();
        let stored = Stored::read(folder, user());
        let (events, receiver) = mpsc::unbounded_channel();
        let (bridge, tun) = Bridge::new(events.clone());
        let mut machine = Machine::new(fake.clone(), tun);
        decide(&stored, &mut machine);
        let config = stored.files.as_ref().unwrap().check_core();
        assert_eq!(sandbox::enter(folder, ipc::SERVICE), Ok(()));
        log.open(stored.files.as_ref().unwrap().open_log().unwrap());
        assert!(can_start_core(stored.files.as_ref(), [Ok(()), config, Ok(())]));
        let runtime = runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let _entered = runtime.enter();
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let (network, interface) = watch::channel(None);
        // The monitors work in the profile, and nobody hears of this network: the core must stay alone.
        let look = watch_mac(Queue::new(c"app.ombra.mac.test").unwrap(), &mpsc::unbounded_channel().0);
        assert!(!look.ours);
        let core = Engine::new(&folder.join("core"), bridge, interface, events.clone()).ok();
        assert!(core.is_some());
        let Stored { files, settings, on } = stored;
        let parts = Parts { machine, core, files, settings, on, look: Look::default(), network, push: Box::new(|_| ()), log };

        let ask = async |request| {
            let (sender, reply) = oneshot::channel();
            let answer = Box::new(move |reply: &Reply| drop(sender.send(reply.clone())));
            assert!(events.send(Event::Request(user(), request, answer)).is_ok());
            time::timeout(Duration::from_secs(10), reply).await.unwrap().unwrap()
        };
        let state = async || -> State {
            let Reply::Hello { state, .. } = ask(Request::Hello {}).await else { panic!() };
            *state
        };
        let script = async {
            // The core asks for its placeholder config, because the wish is on.
            while fake.model().dns.is_none() || state().await.problem != Some(Code::NoInternet) {
                time::sleep(Duration::from_millis(5)).await;
            }
            let now = state().await;
            assert_eq!((now.phase, now.lock, now.account.unwrap().logged_in), (Phase::Connecting, Lock::Off, false));
            // The reader takes this packet from the device and drops it: it has no address of ours.
            fake.model().device.as_ref().unwrap().peer.send(&[0; 24]).unwrap();
            time::sleep(Duration::from_millis(50)).await;
            assert_eq!(ask(Request::Connect { exit: None }).await, Reply::Error { error: Code::NotLoggedIn });
            // The close waits for the worker, which is another thread.
            assert_eq!(ask(Request::Disconnect {}).await, Reply::Done { ok: true });
            assert!(fake.model().device.is_none() && fake.model().rules.is_none());
            assert_eq!(state().await.phase, Phase::Off);
        };
        runtime.block_on(async {
            tokio::select! {
                () = Control::new(parts).run(receiver) => panic!("the loop ended"),
                () = script => {}
            }
        });
    }
}
