//! The event loop on the main thread (DESIGN §4.2, §5.1): each sequence of DESIGN part 6, and each command of §7.4.2.
//!
//! All work of the daemon that changes the Mac runs in this one loop, one event after the other. So no lock is necessary, and no
//! callback does any work: it copies its data into one `Event` and returns. **The loop never waits for the core** (CI-5): a slow call
//! comes back as `Event::Done`. So Disconnect works at each time.
//!
//! `Control` owns the wish, the settings and the timers. `Machine` owns the order of all system calls, `Files` the disk, and
//! `engine::view` makes the state.

use crate::{
    engine::{self, Act, Args, Call, Core, CoreTunnel, CoreView, Net, Outcome, Own},
    files::{Files, Wish},
    ipc,
    log::{self, Log},
    machine::{FAST_REPAIRS, Fault, Link, Machine, Want},
    protocol::{
        Change, Code, Dns, DnsMode, Lock, MAX_PINNED_RELAYS, Place, Push, Relay, Reply, Request, Server, Settings, Side, State, What,
    },
    sys::{
        Error, System, TunConfig,
        monitor::{self, Generation, Phys, Snapshot},
    },
};
use obscuravpn_client::{
    net::NetworkInterface,
    network_config::{DnsContentBlock, OsNetworkConfig},
    quicwg::QuicWgConnPacketSender,
};
use std::{
    collections::BTreeMap,
    mem,
    net::IpAddr,
    rc::Rc,
    time::{Duration, UNIX_EPOCH},
};
use tokio::{
    sync::{mpsc, oneshot, watch},
    time::{self, Instant},
};

/// While the wish is on: `Machine::tick`, and `Machine::check` (DESIGN §5.7.5).
const TICK: Duration = Duration::from_secs(5);
const CHECK: Duration = Duration::from_secs(60);
/// The waits before the fast repairs of a broken lock, in milliseconds. After them, each tick repairs it (DESIGN §4.4.1).
const REPAIRS: [u64; 5] = [100, 200, 500, 1000, 2000];
const _: () = assert!(FAST_REPAIRS.as_millis() == (REPAIRS[0] + REPAIRS[1] + REPAIRS[2] + REPAIRS[3] + REPAIRS[4]) as u128);
/// After this time, our DNS service must be the primary one (DESIGN §5.6).
const DNS_LIMIT: Duration = Duration::from_secs(5);
/// The limit of a request to the service (N9).
const REQUEST_LIMIT: Duration = Duration::from_secs(65);
/// The account and the lists are asked again after this time, the account of a new user sooner (DESIGN §5.3.3, EX-117).
const ACCOUNT_AGE: Duration = Duration::from_secs(12 * 60 * 60);
const NEW_ACCOUNT_AGE: Duration = Duration::from_secs(60);
/// A daemon that ran for this time did not crash at its start (DESIGN §5.2.1).
const GOOD_RUN: Duration = Duration::from_secs(60);
/// The events queue sends the last reply in this time, before the process ends.
const LAST_REPLY: Duration = Duration::from_millis(200);

const DONE: Reply = Reply::Done { ok: true };

/// One message to `Control`. `T` is the packet sender: the one of the core in the daemon, a plain value in a test. It has no
/// `Debug`, because it can hold addresses and the account number: never log an event.
pub enum Event<T> {
    /// A request of the app, with the user ID of its peer. From the callback of `ipc::listen`, on the events queue. The user owns
    /// the console at this moment, but can be another one than at the login (DESIGN §7.3). `Control` gives each `Answer` one time,
    /// maybe after other events. A drop without a call answers `other`.
    Request(u32, Request, ipc::Answer),
    /// The end of the task that `Core::start` made with this ID. From the tokio worker. `Control` ignores an ID that it does not
    /// wait for: the task ended just before its `Core::stop`.
    Done(u64, Result<Outcome, Code>),
    /// `Core::view` can give another value. From the tokio worker. Many changes can give one event.
    CoreChanged,
    /// `Core::lists` gives another list. From the tokio worker.
    ListsChanged,
    /// The core wants this config on the Mac, and its connect waits for the answer. From `Bridge`, on the tokio worker. There is
    /// never a second one before the answer. It holds the tunnel addresses.
    ///
    /// `Control` must answer each one: `Ok` if the config is applied, `Err` for `Fault::Device` and, at once, while the wish is off
    /// (DESIGN §4.4, §4.4.2 rule 3). A drop without an answer is also `Err`. The core can stop to wait: then the answer fails, and
    /// this is no fault.
    Config(OsNetworkConfig, T, oneshot::Sender<Result<(), ()>>),
    /// The reader of the current device ended by itself, for example after an error of the device. From the tokio worker.
    /// `Control` does Replace with the last config (DESIGN §5.3.5, CI-3), but not two times in 5 s: then the next tick does it. It can
    /// be in the queue from before a `Link::detach`, so it can be old: the present device then has a reader, and nothing happens.
    ReaderEnded,
    /// The network of the Mac, at each notification of the dynamic store after its debounce, also with the same value. From
    /// `monitor::watch`, on the events queue. Each one is also the reason to look at our DNS keys and at the other tunnels
    /// (DESIGN §5.6, §5.7.3).
    Network(Look),
    /// The Mac woke up. From `power::watch`, on the events queue.
    Wake,
}

/// The way of all threads to `Control`. `send` never waits, so a callback and the packet thread can use it. An error means that
/// `Control` has ended and the process ends too: ignore it.
pub type Events = mpsc::UnboundedSender<Event<QuicWgConnPacketSender>>;

/// The network of the Mac as plain values, so that a test of `Control` needs no dynamic store (DESIGN §5.8). `look` makes it from
/// one snapshot, in the callback. The default is a Mac without a network.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Look {
    /// The best physical network, from `monitor::choose`. `None`: offline. If it is different from the last one, `Control` tells the
    /// core, and calls `Machine::set_interface` and then `Machine::check`. A signature that comes after the address is no other
    /// network, and the test results of the lock stay. It holds the network key: never log it.
    pub phys: Option<Phys>,
    /// Another VPN is the primary service, from `monitor::other_vpn`.
    pub other_vpn: bool,
    /// Our DNS service is the primary service, from `monitor::is_ours`. Never true together with `other_vpn`.
    pub ours: bool,
}

/// It asks the kernel for the index of an interface, so call it at the moment of the snapshot.
pub fn look(snapshot: &Snapshot) -> Look {
    Look { phys: monitor::choose(snapshot), other_vpn: monitor::other_vpn(snapshot), ours: monitor::is_ours(snapshot) }
}

/// The config of the core with the DNS servers of the user's choice (DESIGN §5.6). An empty list: the mode `system`.
pub fn tun_config(config: &OsNetworkConfig, dns: &Dns) -> TunConfig {
    let dns = match dns.mode {
        DnsMode::Obscura => config.dns.clone(),
        // `::ffff:9.9.9.9` is an IPv4 server, and only its IPv4 address can have a route.
        DnsMode::Custom => dns.servers.iter().map(IpAddr::to_canonical).collect(),
        DnsMode::System => Vec::new(),
    };
    TunConfig { v4: config.ipv4, v6: config.ipv6.ip(), v6_prefix: config.ipv6.prefix(), dns, mtu: config.mtu }
}

/// Starts or ends `detailed.log` as the setting `detailedLog` says (DESIGN §5.11). Off also deletes the file of an earlier run.
pub fn keep_details(files: &Files, log: &Log, on: bool) -> Result<(), Error> {
    log.set_detailed(None);
    if on { files.open_detailed().map(|file| log.set_detailed(Some(file))) } else { files.delete_detailed() }
}

/// The line of a fault that does not stop its caller (DESIGN §5.11).
pub fn warn(Error { step, code }: Error) {
    tracing::warn!(step, code, "failed");
}

/// What `main` gives to `Control` after the steps 1 to 9 of DESIGN §5.2.
pub struct Parts<S: System, L: Link, C> {
    /// The lock decision of step 4 is done.
    pub machine: Machine<S, L>,
    /// `None`: recovery mode (DESIGN §5.2.1).
    pub core: Option<C>,
    /// `None`: the state folder is wrong or absent. Then there is also no core.
    pub files: Option<Files>,
    pub settings: Settings,
    /// The wish at the start.
    pub on: bool,
    /// The network at the start: a request can be in the queue before the first `Event::Network`.
    pub look: Look,
    pub network: watch::Sender<Option<NetworkInterface>>,
    /// `ipc::push` in the daemon.
    pub push: Box<dyn Fn(&Push)>,
    pub log: &'static Log,
}

pub struct Control<S: System, L: Link, C> {
    machine: Machine<S, L>,
    /// `Rc`, so that a method can use the core and change `self`. Only this thread has it.
    core: Option<Rc<C>>,
    files: Option<Files>,
    network: watch::Sender<Option<NetworkInterface>>,
    push: Box<dyn Fn(&Push)>,
    log: &'static Log,

    /// The wish. It changes only in `turn_on` and `turn_off` (DESIGN §4.4.2).
    on: bool,
    settings: Settings,
    /// The exit of the last `Args`.
    exit: Place,
    /// The last config of the core that counts, with its sender. After a config that was refused, it is the placeholder.
    tunnel: Option<(OsNetworkConfig, L::Sender)>,
    /// The core got `Err` for its last config. True inside: it was the config of a tunnel, and not the placeholder.
    refused: Option<bool>,
    /// The core waits after such an `Err`, and no device was open (DESIGN §5.3.5).
    waits_for_device: bool,

    look: Look,
    generation: Generation,
    /// Since when our DNS service is there and not the primary one.
    dns_since: Option<Instant>,

    /// The last Replace after `Event::ReaderEnded`.
    reader_ended: Option<Instant>,

    /// The user of the last request, the one of the account (N14), and the one of the last login request.
    user: Option<libc::uid_t>,
    login_user: Option<libc::uid_t>,
    login_by: Option<libc::uid_t>,
    /// The core had an account at the last look.
    logged_in: bool,
    /// The last error of the core was `accountExpired`.
    has_expired: bool,
    /// The last question for the account: its time in Unix seconds, and if the service could not be reached.
    asked: u64,
    missed: bool,

    /// The slow calls that run, by their ID.
    jobs: BTreeMap<u64, Job>,
    last_id: u64,

    tick_at: Option<Instant>,
    check_at: Option<Instant>,
    /// The next fast repair of the lock, and how many there were.
    repair_at: Option<Instant>,
    repairs: usize,
    good_run_at: Option<Instant>,
    account_at: Instant,
    lists_at: Instant,

    /// What the app has: the last push of the state, and of each list.
    state: Option<State>,
    lists: (Vec<Server>, Vec<Relay>),
    /// The process must end, so that launchd starts it again.
    ends: bool,
    /// The same, but a change of the account ends first, and a `connect` cancels it.
    ends_soon: bool,
    /// The start could not empty the anchor. So one more start does not help (LO-3).
    start_failed: bool,
    /// `Control` tried one time to end for rules that stop the VPN.
    tried_open_start: bool,
}

/// A slow call of the core.
struct Job {
    work: Work,
    /// `None`: `Control` started it by itself.
    answer: Option<ipc::Answer>,
    /// `None` for a log out: it only writes the disk, and nobody can end it.
    limit: Option<Instant>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Work {
    /// Also a new account.
    Login,
    Logout,
    Delete,
    Account,
    Other,
}

impl<S: System, L: Link<Sender: Clone>, C: Core<Sender = L::Sender>> Control<S, L, C> {
    /// No call to the system, the core or the disk: `run` starts with them.
    pub fn new(parts: Parts<S, L, C>) -> Self {
        let Parts { machine, core, files, settings, on, look, network, push, log } = parts;
        let now = Instant::now();
        Self {
            machine,
            core: core.map(Rc::new),
            files,
            network,
            push,
            log,
            on,
            settings,
            exit: Place::Any,
            tunnel: None,
            refused: None,
            waits_for_device: false,
            look,
            generation: Generation::default(),
            dns_since: None,
            reader_ended: None,
            user: None,
            login_user: None,
            login_by: None,
            logged_in: false,
            has_expired: false,
            asked: 0,
            missed: false,
            jobs: BTreeMap::new(),
            last_id: 0,
            tick_at: None,
            check_at: None,
            repair_at: None,
            repairs: 0,
            good_run_at: Some(now + GOOD_RUN),
            account_at: now,
            lists_at: now + ACCOUNT_AGE,
            state: None,
            lists: (Vec::new(), Vec::new()),
            ends: false,
            ends_soon: false,
            start_failed: false,
            tried_open_start: false,
        }
    }

    /// Returns when the process must end. An event always comes before a timer. The timers and the push wait until no event is in
    /// the queue: so many network changes give one check, and a Disconnect behind them does not wait for a check of each one.
    pub async fn run(mut self, mut events: mpsc::UnboundedReceiver<Event<L::Sender>>) {
        self.begin();
        while !self.ends {
            tokio::select! {
                biased;
                event = events.recv() => match event {
                    Some(event) => self.event(event),
                    None => return,
                },
                () = time::sleep_until(self.next()) => {}
            }
            if events.is_empty() {
                self.on_time();
                self.publish();
                self.ends |= self.ends_soon && !self.runs(&[Work::Login, Work::Logout, Work::Delete]);
            }
        }
        time::sleep(LAST_REPLY).await;
    }

    fn begin(&mut self) {
        self.start_failed = self.machine.status().unlock_failed;
        if let Some(core) = self.core.clone() {
            let view = core.view();
            // An account and its user exist together. The file can be old: the core lost its account, or the last run ended in a log out.
            // The next account must not get its user (AN-2).
            if view.logged_in {
                self.login_user = self.files.as_ref().and_then(Files::login_user);
            } else {
                // The core lost its account without a log out. Each user can read the detailed log again (`may_use_details`), so the
                // lines of that account go first, and the log starts again in a new file.
                if self.files.as_ref().and_then(Files::login_user).is_some() {
                    let on = self.settings.detailed_log;
                    let _ = self.write(|files| keep_details(files, self.log, false).and_then(|()| keep_details(files, self.log, on)));
                }
                let _ = self.write(|files| files.set_login_user(None));
            }
            // The tunnel goes to the same place as before the start (DESIGN §5.3.3).
            (self.exit, self.logged_in, self.lists) = (view.exit, view.logged_in, core.lists());
            self.push_settings(&core);
        } else {
            // Recovery mode: the detailed log still belongs to this user.
            self.login_user = self.files.as_ref().and_then(Files::login_user);
        }
        self.new_network();
        self.machine.set_interface(self.index());
        if self.on {
            let _ = self.machine.check();
            // One more check soon: at a boot, macOS can load `/etc/pf.conf` in this time (DESIGN §6.2).
            (self.tick_at, self.check_at) = (Some(Instant::now() + TICK), Some(Instant::now() + TICK));
        }
        self.settle();
        self.publish();
    }

    fn event(&mut self, event: Event<L::Sender>) {
        let core = self.core.clone();
        match (event, core) {
            (Event::Request(user, request, answer), _) => self.request(user, request, answer),
            (Event::Config(config, sender, reply), _) => {
                let _ = reply.send(if self.on { self.apply(config, sender) } else { Err(()) });
            }
            (Event::ReaderEnded, _) => {
                // If each new device ends at once, this would never stop: a device, its rules, its routes, the next end. The tick repairs
                // a tunnel without a device too (`repair_tunnel`), and the first lines of the fault stay in the log.
                let is_soon = self.reader_ended.is_some_and(|at| at.elapsed() < TICK);
                if self.on && !self.machine.status().device && !is_soon {
                    self.reader_ended = Some(Instant::now());
                    let _ = self.machine.reconcile(&self.want());
                }
            }
            (Event::Network(look), _) => {
                let is_new = look.phys != self.look.phys;
                self.look = look;
                if is_new && self.new_network() {
                    self.machine.set_interface(self.index());
                    self.check_soon();
                }
                let _ = self.machine.check_dns();
                let _ = self.machine.check_others();
            }
            (Event::Wake, core) => {
                if let Some(core) = core {
                    core.act(Act::Wake);
                    // The timers did not run in the sleep.
                    self.plan_account(&core.view());
                }
                self.check_soon();
            }
            (Event::Done(id, result), Some(core)) => self.done(&core, id, result),
            (Event::CoreChanged, Some(core)) => self.core_changed(&core),
            (Event::ListsChanged, Some(core)) => {
                let (exits, relays) = core.lists();
                if exits != self.lists.0 {
                    (self.push)(&Push::Exits { exits: exits.clone() });
                }
                if relays != self.lists.1 {
                    (self.push)(&Push::Relays { relays: relays.clone() });
                }
                self.lists = (exits, relays);
            }
            // Without a core, nobody sends these.
            (Event::Done(..) | Event::CoreChanged | Event::ListsChanged, None) => {}
        }
    }

    // ---- The commands (DESIGN §7.4.2). ----

    fn request(&mut self, user: libc::uid_t, request: Request, answer: ipc::Answer) {
        self.user = Some(user);
        let mut answer = Some(answer);
        let reply = self.reply(request, &mut answer).unwrap_or_else(|error| Reply::Error { error });
        if let Some(answer) = answer {
            answer(&reply);
        }
    }

    /// A command that starts a slow call takes the answer: then the result here does not count, and `done` answers.
    fn reply(&mut self, request: Request, answer: &mut Option<ipc::Answer>) -> Result<Reply, Code> {
        let core = self.core.clone();
        match (request, &core) {
            (Request::Hello {}, _) => {
                let (exits, relays) = core.map(|core| core.lists()).unwrap_or_default();
                return Ok(Reply::hello(self.state(), exits, relays));
            }
            (Request::Log { detailed }, _) => {
                let is_open = self.may_use_details();
                let mut saved = self.files.as_ref().map(|files| files.read_log(detailed && is_open)).unwrap_or_default();
                if detailed && !is_open {
                    saved += log::NOT_YOURS;
                }
                return Ok(Reply::Log { text: log::head(&self.state()) + &self.log.unsaved() + &saved });
            }
            (Request::Disconnect {}, _) => self.disconnect()?,
            // "Try again" (DESIGN §5.2.1).
            (Request::Connect { .. }, None) => {
                let _ = self.write(Files::clear_starts);
                self.ends = true;
            }
            (_, None) => return Err(Code::ServiceFault),
            (Request::Connect { exit }, Some(core)) => self.connect(core, exit)?,
            (Request::Login { account }, Some(core)) => self.log_in(core, Call::Login(account), answer)?,
            (Request::CreateAccount { referral }, Some(core)) => self.log_in(core, Call::Create { referral }, answer)?,
            (Request::Logout {}, Some(core)) => {
                if self.runs(&[Work::Logout, Work::Delete]) {
                    return Err(Code::Other);
                }
                self.log_out(core, answer.take());
            }
            (Request::DeleteAccount {}, Some(core)) => {
                self.check_owner(core)?;
                if self.runs(&[Work::Login, Work::Logout, Work::Delete]) {
                    return Err(Code::Other);
                }
                self.start(core, Call::Delete, answer.take());
            }
            (Request::AccountNumber {}, Some(core)) => {
                self.check_owner(core)?;
                return core.number().map(|number| Reply::Number { number }).ok_or(Code::NotLoggedIn);
            }
            (Request::EndNewAccount {}, Some(core)) => core.act(Act::NewAccount(false)),
            (Request::Set(change), Some(core)) => self.set(core, &change)?,
            (Request::Pin { side, place, on }, Some(core)) => self.pin(core, side, place, on)?,
            (Request::Refresh { what }, Some(core)) => {
                check_login(&core.view())?;
                match what {
                    What::Account => self.ask_account(core, answer.take()),
                    What::Lists => self.ask_lists(core, answer.take()),
                }
            }
            (Request::RotateKey {}, Some(core)) => {
                check_login(&core.view())?;
                core.act(Act::RotateKey);
            }
            (Request::Traffic {}, Some(core)) => return Ok(Reply::Traffic(core.traffic())),
            (Request::Trial {}, Some(core)) => {
                if core.view().logged_in {
                    return Err(Code::Other);
                }
                self.start(core, Call::Trial, answer.take());
            }
        }
        Ok(DONE)
    }

    /// DESIGN §6.3. From the phase `off`, an error changes nothing. While the wish is on, the same place or none means "try now".
    fn connect(&mut self, core: &C, exit: Option<Place>) -> Result<(), Code> {
        let view = core.view();
        check_login(&view)?;
        // The log out ends the wish at its start, and nothing may turn it on again before the account is gone.
        if self.runs(&[Work::Logout]) {
            return Err(Code::Other);
        }
        if !self.on && self.look.phys.is_none() {
            return Err(Code::NoInternet);
        }
        if !self.on && self.look.other_vpn {
            return Err(Code::OtherVpn);
        }
        let exit = exit.unwrap_or(if self.on { self.exit.clone() } else { view.last });
        if !core.knows_exit(&exit) {
            return Err(Code::UnknownExit);
        }
        if self.on && exit == self.exit {
            // Rules that stopped the VPN come back at a connect (DESIGN §5.7.6), and `check` alone leaves them away.
            if self.machine.status().lock != Lock::Ok {
                let _ = self.machine.lock(self.settings.strict, self.settings.lan);
            }
            let _ = self.machine.check();
            self.repair_tunnel();
            core.act(Act::RetryNow);
            return Ok(());
        }
        if !self.on {
            self.turn_on()?;
            // The lock flushed the states of `pf`. Without this, the first request of the core fails, and the connect waits 1 s.
            core.act(Act::ForgetConnections);
        }
        self.exit = exit;
        core.target(Some(&self.args()), Some(true));
        // The core does not see that a disconnect closed the device, if this connect follows at once (CI-3).
        core.act(Act::ApplyConfigAgain);
        Ok(())
    }

    /// The steps 2 and 3 of DESIGN §6.3. Only strict mode needs a proven lock (N6).
    fn turn_on(&mut self) -> Result<(), Code> {
        if let Err(code) = self.write(|files| files.set_wish(Wish::on(self.settings.kill_switch))) {
            // The new line can be there, and only not safe on the disk.
            let _ = self.write(|files| files.set_wish(Wish::Off));
            return Err(code);
        }
        if !self.lock_is_proven(self.settings.strict, self.settings.lan) && self.settings.strict {
            let _ = self.turn_off();
            return Err(Code::LockFailed);
        }
        (self.on, self.ends_soon) = (true, false);
        (self.tick_at, self.check_at) = (Some(Instant::now() + TICK), Some(Instant::now() + CHECK));
        Ok(())
    }

    /// The steps 1 to 3 of DESIGN §6.7. Each one runs, also after an error. From here on, each config of the core gets `Err`. If rules
    /// are left and the wish is gone, the next start removes them before the sandbox (DESIGN §5.12, LO-3).
    fn turn_off(&mut self) -> Result<(), Code> {
        // With a wrong state folder, the lock comes back at the next start, and the reply says it (DESIGN §5.2.1).
        let may_be_stored = self.on || self.files.is_some();
        let forgotten = if may_be_stored { self.write(|files| files.set_wish(Wish::Off)) } else { Ok(()) };
        (self.on, self.tunnel, self.refused, self.waits_for_device) = (false, None, None, false);
        (self.tick_at, self.check_at) = (None, None);
        if let Some(core) = &self.core {
            core.target(None, Some(false));
        }
        let unlocked = self.machine.reconcile(&self.want());
        if unlocked.is_err() && forgotten.is_ok() && !self.start_failed {
            self.start_again();
        }
        unlocked.map_err(|_| Code::UnlockFailed).and(forgotten)
    }

    /// Ends the process soon, because only a start can do what is left: it runs `pfctl` before the sandbox. This is no crash, so it does
    /// not count.
    fn start_again(&mut self) {
        tracing::warn!(step = "leak lock", reason = "rules are left", "the daemon ends");
        let _ = self.write(Files::clear_starts);
        self.ends_soon = true;
    }

    fn disconnect(&mut self) -> Result<(), Code> {
        // The lookup of the API names works only on the open network, and the next connect needs it (DESIGN §6.7 step 4, OR-11).
        let lost_api = |core: &Rc<C>| matches!(core.view().tunnel, CoreTunnel::Connecting { error: Some(Code::ApiUnreachable), .. });
        let core = self.core.clone().filter(|core| self.on && lost_api(core));
        let result = self.turn_off();
        if let Some(core) = core {
            self.ask_account(&core, None);
        }
        result
    }

    /// Checks all, stores all, then applies all. After an error nothing changes. Strict mode must prove its lock before the store
    /// (DESIGN §4.4.1).
    fn set(&mut self, core: &C, change: &Change) -> Result<(), Code> {
        // Only a new entry or a change of the hosting rules needs the lists (DESIGN §7.4.4).
        let (exits, relays) = if change.entry.is_some() || change.hosting.is_some() { core.lists() } else { Default::default() };
        let new = self.settings.with(change, &exits, &relays)?;
        if new.detailed_log != self.settings.detailed_log && !self.may_use_details() {
            return Err(Code::Other);
        }
        let must_prove = self.on && new.strict && !self.settings.strict;
        let stored = if must_prove && !self.lock_is_proven(true, new.lan) { Err(Code::LockFailed) } else { self.save(&new) };
        if stored.is_err() && must_prove {
            let _ = self.machine.lock(self.settings.strict, self.settings.lan);
        }
        stored?;
        let old = mem::replace(&mut self.settings, new);
        if old.detailed_log != self.settings.detailed_log {
            let _ = self.write(|files| keep_details(files, self.log, self.settings.detailed_log));
        }
        if self.on {
            // The rules and the DNS servers. A fault is in the state, and the next tick tries again.
            let _ = self.machine.reconcile(&self.want());
        }
        core.settings(&self.settings);
        core.target(Some(&self.args()), None);
        Ok(())
    }

    /// An exit pin is a city, an entry pin is one relay. To remove a pin that is not in the list any more must work.
    fn pin(&mut self, core: &C, side: Side, place: Place, on: bool) -> Result<(), Code> {
        match (side, &place) {
            (Side::Exit, Place::City(_)) if on && !core.knows_exit(&place) => Err(Code::UnknownExit),
            (Side::Exit, Place::City(city)) => {
                core.pin(city, on);
                Ok(())
            }
            (Side::Entry, Place::One(id)) => {
                let mut new = self.settings.clone();
                match new.pinned_relays.iter().position(|pin| pin == id) {
                    Some(at) if !on => drop(new.pinned_relays.remove(at)),
                    // Without a list there is no relay to pin.
                    None if on && new.pinned_relays.len() < MAX_PINNED_RELAYS && core.has_relay(id) => new.pinned_relays.push(id.clone()),
                    None if on => return Err(Code::InvalidValue),
                    _ => return Ok(()),
                }
                self.save(&new)?;
                self.settings = new;
                Ok(())
            }
            _ => Err(Code::InvalidValue),
        }
    }

    // ---- The account (DESIGN §6.15, §6.16). ----

    /// Only this user gets the number and can delete the account (N14, DESIGN §7.3).
    fn check_owner(&self, core: &C) -> Result<(), Code> {
        check_login(&core.view())?;
        if self.is_owner() { Ok(()) } else { Err(Code::Other) }
    }

    fn is_owner(&self) -> bool {
        self.login_user.is_some() && self.login_user == self.user
    }

    /// `detailed.log` has the exits, relays and DNS servers of the user who logged in. So only this user reads it and changes its
    /// setting (N14, N15). While nobody owns an account and none is logged in, each user can: the page Log In can need it. In recovery
    /// mode nobody can ask the core, and `login-user` decides.
    fn may_use_details(&self) -> bool {
        let logged_in = self.core.as_ref().is_some_and(|core| core.view().logged_in);
        self.is_owner() || (self.login_user.is_none() && !logged_in)
    }

    /// `login` and `createAccount`. A login over an account would stop the tunnel and forget the account (PI-9). First the user of an old
    /// account goes: a stop or an error before `see_account` then leaves an account without an owner, and never with a wrong one (AN-2).
    fn log_in(&mut self, core: &C, call: Call, answer: &mut Option<ipc::Answer>) -> Result<(), Code> {
        if core.view().logged_in || self.runs(&[Work::Login, Work::Logout, Work::Delete]) {
            return Err(Code::Other);
        }
        self.write(|files| files.set_login_user(None))?;
        (self.login_user, self.login_by) = (None, self.user);
        self.start(core, call, answer.take());
        Ok(())
    }

    /// Ends a login that runs, disconnects, then starts the log out of the core. `after_logout` does the rest.
    fn log_out(&mut self, core: &C, answer: Option<ipc::Answer>) {
        let login = self.jobs.iter().find(|(_, job)| job.work == Work::Login).map(|(id, _)| *id);
        if let Some(id) = login {
            core.stop(id);
            // The drop of its answer is `other`.
            self.jobs.remove(&id);
        }
        // `after_logout` deletes the wish again, and rules that are left are in the state.
        let _ = self.turn_off();
        self.start(core, Call::Logout, answer);
    }

    /// The reset of DESIGN §5.9, also after an error of the core: it then has no account, and only its file is old (CI-4).
    fn after_logout(&mut self, core: &C) -> Result<(), Code> {
        self.settings = self.settings.after_logout();
        (self.exit, self.login_user, self.login_by, self.logged_in) = (Place::Any, None, None, core.view().logged_in);
        self.push_settings(core);
        // Each one runs, also after an error.
        let results = [
            self.write(|files| files.set_wish(Wish::Off)),
            self.write(|files| files.save_settings(&self.settings)),
            self.write(|files| files.set_login_user(None)),
            self.write(|files| keep_details(files, self.log, self.settings.detailed_log)),
        ];
        results.into_iter().collect()
    }

    /// Looks if the core has a new account. It belongs to the user who asked for it. This stays in memory, also if the file fails
    /// (SE-16).
    fn see_account(&mut self, core: &C) -> Result<(), Code> {
        let logged_in = core.view().logged_in;
        if mem::replace(&mut self.logged_in, logged_in) || !logged_in {
            return Ok(());
        }
        self.login_user = self.login_by;
        (self.account_at, self.lists_at) = (Instant::now(), Instant::now());
        self.write(|files| files.set_login_user(self.login_user))
    }

    fn core_changed(&mut self, core: &C) {
        let view = core.view();
        let has_expired = matches!(view.tunnel, CoreTunnel::Connecting { error: Some(Code::AccountExpired), .. });
        if has_expired && !self.has_expired {
            self.account_at = Instant::now();
        }
        self.has_expired = has_expired;
        self.plan_account(&view);
        // Else `done` looks. This is the rare case that a login stored its account at the moment of its limit.
        if view.logged_in != self.logged_in && !self.runs(&[Work::Login, Work::Logout, Work::Delete]) {
            let _ = self.see_account(core);
            self.push_settings(core);
        }
    }

    /// The account is asked again at the end of its time, one time.
    fn plan_account(&mut self, view: &CoreView) {
        let until = view.account.and_then(|account| account.until).and_then(|until| u64::try_from(until).ok());
        if let Some(until) = until.filter(|until| self.asked < *until) {
            let left = Duration::from_secs(until.saturating_sub(unix_time()));
            // `min` first: a time in the far future cannot be an `Instant`.
            self.account_at = self.account_at.min(Instant::now() + left.min(ACCOUNT_AGE));
        }
    }

    fn ask_account(&mut self, core: &C, answer: Option<ipc::Answer>) {
        let age = if core.view().new_account { NEW_ACCOUNT_AGE } else { ACCOUNT_AGE };
        (self.asked, self.account_at) = (unix_time(), Instant::now() + age);
        self.start(core, Call::Account, answer);
    }

    fn ask_lists(&mut self, core: &C, answer: Option<ipc::Answer>) {
        self.lists_at = Instant::now() + ACCOUNT_AGE;
        self.start(core, Call::Lists, answer);
    }

    // ---- The slow calls. ----

    fn runs(&self, works: &[Work]) -> bool {
        self.jobs.values().any(|job| works.contains(&job.work))
    }

    fn start(&mut self, core: &C, call: Call, answer: Option<ipc::Answer>) {
        let work = match call {
            Call::Login(_) | Call::Create { .. } => Work::Login,
            Call::Logout => Work::Logout,
            Call::Delete => Work::Delete,
            Call::Account => Work::Account,
            Call::Lists | Call::Trial => Work::Other,
        };
        let limit = (work != Work::Logout).then(|| Instant::now() + REQUEST_LIMIT);
        self.last_id += 1;
        self.jobs.insert(self.last_id, Job { work, answer, limit });
        core.start(self.last_id, call);
    }

    /// The end of a slow call, also by its limit. After each change of the account, and after each try, the core gets the settings
    /// again: it can have forgotten them (CI-4).
    fn done(&mut self, core: &C, id: u64, result: Result<Outcome, Code>) {
        let Some(Job { work, answer, .. }) = self.jobs.remove(&id) else { return };
        let result = match work {
            Work::Login => {
                let saved = self.see_account(core);
                self.push_settings(core);
                result.and_then(|outcome| saved.map(|()| outcome))
            }
            Work::Logout => {
                let reset = self.after_logout(core);
                result.and_then(|outcome| reset.map(|()| outcome))
            }
            Work::Delete if result.is_ok() => return self.log_out(core, answer),
            Work::Delete => {
                self.push_settings(core);
                result
            }
            Work::Account => {
                self.missed = matches!(result, Err(Code::ApiUnreachable | Code::Timeout));
                result
            }
            Work::Other => result,
        };
        if let Some(answer) = answer {
            answer(&match result {
                Ok(Outcome::Trial(available)) => Reply::Trial { available },
                result => result.map(|_| ()).into(),
            });
        }
    }

    // ---- The Mac. ----

    /// DESIGN §5.3.5. `Err` only if the config is not applied: a fault of the lock or of DNS is in the state.
    fn apply(&mut self, config: OsNetworkConfig, sender: L::Sender) -> Result<(), ()> {
        self.tunnel = Some((config, sender));
        let want = self.want();
        let is_real = want.tunnel.as_ref().is_some_and(|(config, _)| !config.is_placeholder());
        if !matches!(self.machine.reconcile(&want), Err(Fault::Device(_))) {
            // The placeholder comes before each try. It does not end the fault of a real config, else the text would change each time.
            self.refused = self.refused.filter(|was_real| *was_real && !is_real);
            self.waits_for_device = false;
            return Ok(());
        }
        (self.refused, self.waits_for_device) = (Some(is_real), !self.machine.status().device);
        // The core closes the tunnel of a config that was refused. The placeholder holds the traffic until the next one.
        if let Some((config, _)) = &mut self.tunnel {
            *config = OsNetworkConfig::dummy(DnsContentBlock::default(), false);
        }
        Err(())
    }

    fn want(&self) -> Want<L::Sender> {
        let Settings { strict, lan, .. } = self.settings;
        let tunnel = self.tunnel.clone().map(|(config, sender)| (tun_config(&config, &self.settings.dns), sender));
        Want { on: self.on, strict, lan, tunnel }
    }

    /// Strict mode also needs a test result (N6). In default mode the result does not matter.
    fn lock_is_proven(&mut self, strict: bool, lan: bool) -> bool {
        self.machine.lock(strict, lan).is_ok() && self.machine.status().lock == Lock::Ok
    }

    /// What needs `Want`, or a look at the primary service: a config that is not applied, and DNS keys that macOS does not use.
    fn repair_tunnel(&mut self) {
        let sys = self.machine.status();
        // After a config that was refused, an open device holds the traffic until the core comes again.
        if self.tunnel.is_some() && (!sys.device || (sys.setup_failed && self.refused.is_none())) {
            let _ = self.machine.reconcile(&self.want());
        }
        // One time: if a real config fails again and again, the wait of the core stays (DESIGN §5.3.5).
        if self.waits_for_device && self.machine.status().device {
            self.waits_for_device = false;
            self.core.iter().for_each(|core| core.act(Act::RetryNow));
        }
        if self.dns_since.is_some() {
            let _ = self.machine.publish_dns();
        }
    }

    /// The index of the best network, for the tests of the lock.
    fn index(&self) -> Option<u32> {
        self.look.phys.as_ref().map(|phys| phys.index)
    }

    /// Tells the core the new best network, or none. False: for the core it is the network of before, because only its signature came,
    /// some 100 ms after the address (DESIGN §5.8). Else the results of the lock do not count any more, and the caller also does a check.
    fn new_network(&mut self) -> bool {
        let phys = self.look.phys.as_ref();
        let network_handle = self.generation.update(phys);
        // An index that is no `PositiveU31` does not exist on macOS.
        let interface = phys.and_then(|Phys { name, index, .. }| {
            Some(NetworkInterface { name: name.clone(), index: (*index).try_into().ok()?, network_handle, mtu_hint: None })
        });
        let is_other = self.network.send_replace(interface.clone()) != interface;
        if self.missed && phys.is_some() {
            self.account_at = Instant::now();
        }
        is_other
    }

    fn check_soon(&mut self) {
        self.check_at = self.on.then(Instant::now);
    }

    // ---- The timers (DESIGN §4.2). ----

    /// The next moment for `on_time`. With the wish off there is no timer of the lock.
    fn next(&self) -> Instant {
        let now = Instant::now();
        let dns_at = self.dns_since.map(|since| since + DNS_LIMIT).filter(|at| *at > now);
        let ask_at = self.logged_in.then(|| self.account_at.min(self.lists_at));
        let limits = self.jobs.values().map(|job| job.limit);
        [self.tick_at, self.check_at, self.repair_at, self.good_run_at, dns_at, ask_at]
            .into_iter()
            .chain(limits)
            .flatten()
            .min()
            .unwrap_or(now + ACCOUNT_AGE)
    }

    /// Does all that is due.
    fn on_time(&mut self) {
        fn take(at: &mut Option<Instant>) -> bool {
            at.take_if(|at| *at <= Instant::now()).is_some()
        }
        if let Some(core) = self.core.clone() {
            let is_late = |job: &Job| job.limit.is_some_and(|limit| limit <= Instant::now());
            let late: Vec<u64> = self.jobs.iter().filter(|(_, job)| is_late(job)).map(|(id, _)| *id).collect();
            for id in late {
                tracing::warn!(step = "request", reason = "no end in 65 s", "failed");
                core.stop(id);
                self.done(&core, id, Err(Code::Timeout));
            }
            if self.logged_in && self.account_at <= Instant::now() {
                self.ask_account(&core, None);
            }
            if self.logged_in && self.lists_at <= Instant::now() {
                self.ask_lists(&core, None);
            }
        }
        if take(&mut self.good_run_at) {
            let _ = self.write(Files::clear_starts);
        }
        if take(&mut self.tick_at) {
            let connected = self.core.as_ref().is_some_and(|core| matches!(core.view().tunnel, CoreTunnel::Connected(_)));
            let _ = self.machine.tick(connected);
            self.repair_tunnel();
            self.tick_at = Some(Instant::now() + TICK);
        }
        let (is_check, is_repair) = (take(&mut self.check_at), take(&mut self.repair_at));
        if is_check || is_repair {
            let _ = self.machine.check();
        }
        if is_check {
            self.check_at = Some(Instant::now() + CHECK);
        }
        self.settle();
    }

    /// Plans what follows from the state of the system.
    fn settle(&mut self) {
        let sys = self.machine.status();
        // Without a network nobody looks up a name.
        let is_waiting = sys.device && self.settings.dns.mode != DnsMode::System && self.look.phys.is_some() && !self.look.ours;
        self.dns_since = is_waiting.then(|| self.dns_since.unwrap_or_else(Instant::now));
        if !self.on || (sys.lock != Lock::Broken && !sys.blocked) {
            (self.repair_at, self.repairs) = (None, 0);
        } else if self.repair_at.is_none()
            && let Some(wait) = REPAIRS.get(self.repairs)
        {
            (self.repair_at, self.repairs) = (Some(Instant::now() + Duration::from_millis(*wait)), self.repairs + 1);
        }
        // Default mode: a broken lock must not stop the VPN (DESIGN §5.7.6, LO-3). Without the mark, the next start would lock again.
        if self.on
            && self.machine.is_stuck()
            && !mem::replace(&mut self.tried_open_start, true)
            && self.write(Files::mark_open_start).is_ok()
        {
            self.start_again();
        }
    }

    // ---- To the disk, the core and the app. ----

    fn args(&self) -> Args {
        let Settings { entry, transport, speed_mtu, hosting, .. } = self.settings.clone();
        Args { exit: self.exit.clone(), entry, transport, speed_mtu, hosting }
    }

    /// One change of the state folder. An error gets its line, and the app gets `saveFailed`.
    fn write(&self, change: impl FnOnce(&Files) -> Result<(), Error>) -> Result<(), Code> {
        change(self.files.as_ref().ok_or(Code::SaveFailed)?).map_err(|error| {
            warn(error);
            Code::SaveFailed
        })
    }

    /// Stores new settings. After an error the old values come back: the new file can be there, and only not safe on the disk.
    fn save(&self, new: &Settings) -> Result<(), Code> {
        self.write(|files| files.save_settings(new)).inspect_err(|_| {
            let _ = self.write(|files| files.save_settings(&self.settings));
        })
    }

    /// The settings push of DESIGN §5.3.3. The target always comes last.
    fn push_settings(&self, core: &C) {
        core.settings(&self.settings);
        core.target(Some(&self.args()), Some(self.on));
    }

    fn state(&self) -> State {
        let mut sys = self.machine.status();
        sys.setup_failed |= self.refused.is_some();
        let dns_late = self.dns_since.is_some_and(|since| since.elapsed() >= DNS_LIMIT);
        let net = Net { online: self.look.phys.is_some(), other_vpn: self.look.other_vpn, dns_late };
        let own = Own { settings: self.settings.clone(), exit: self.exit.clone(), mine: self.is_owner() };
        engine::view(self.on, self.core.as_ref().map(|core| core.view()), &sys, &net, own)
    }

    /// Pushes the state if it changed. The log gets only the three fixed words of it (DESIGN §5.11).
    fn publish(&mut self) {
        let state = self.state();
        if self.state.as_ref() == Some(&state) {
            return;
        }
        let words = |state: &State| (state.phase, state.problem, state.lock);
        let (phase, problem, lock) = words(&state);
        if self.state.as_ref().map(words) != Some((phase, problem, lock)) {
            tracing::info!(?phase, ?problem, ?lock, "state");
        }
        (self.push)(&Push::State { state: state.clone() });
        self.state = Some(state);
    }
}

fn check_login(view: &CoreView) -> Result<(), Code> {
    if view.logged_in { Ok(()) } else { Err(Code::NotLoggedIn) }
}

/// Now in Unix seconds, for the times of the service.
fn unix_time() -> u64 {
    UNIX_EPOCH.elapsed().map_or(0, |time| time.as_secs())
}

/// The scripts of DESIGN §14.2: the real `Machine` and the real `Files` in a temporary folder, `FakeSystem`, a scripted core and a
/// paused clock. The start is the one of `main`.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Stored, can_start_core, decide,
        files::tests::{SYNC_FAILS, Temp, user},
        protocol::{Account, AccountNumber, BlockLists, City, Phase, Traffic, to_json},
        sys::{
            FilterState, Probe, UtunName,
            fake::{Call as SysCall, FakeSystem, Guard, Kind, Line, log_of},
            monitor::Key,
        },
    };
    use serde_json::{Value, json};
    use std::{
        cell::{Cell, RefCell},
        collections::BTreeSet,
        fs,
        os::unix::fs::PermissionsExt,
        panic,
        sync::OnceLock,
    };
    use tokio::{
        runtime,
        task::{self, JoinHandle, LocalSet},
    };

    const USER: libc::uid_t = 501;
    const OTHER_USER: libc::uid_t = 502;
    /// Not a real number.
    const NUMBER: &str = "12345678901234567895";
    /// The index of the physical interface.
    const INTERFACE: u32 = 4;
    const MODES: [bool; 2] = [false, true];

    fn error(error: Code) -> Reply {
        Reply::Error { error }
    }

    /// The one log of the process. `init` also takes the panic hook, and a test that fails must show its message.
    fn test_log() -> &'static Log {
        static LOG: OnceLock<&'static Log> = OnceLock::new();
        LOG.get_or_init(|| {
            let hook = panic::take_hook();
            let log = log::init();
            panic::set_hook(hook);
            log
        })
    }

    #[derive(Clone, Debug, PartialEq)]
    enum CoreCall {
        Settings(Settings),
        Target(Option<Args>, Option<bool>),
        Pin(City, bool),
        Act(Act),
        /// The account number left the core.
        Number,
        Start(u64, Call),
        Stop(u64),
    }

    /// The scripted core: a list of calls, and the values that a test sets. It follows only the target.
    struct Script {
        view: CoreView,
        lists: (Vec<Server>, Vec<Relay>),
        calls: Vec<CoreCall>,
    }

    impl Core for Rc<RefCell<Script>> {
        type Sender = u32;

        fn view(&self) -> CoreView {
            self.borrow().view.clone()
        }
        fn lists(&self) -> (Vec<Server>, Vec<Relay>) {
            self.borrow().lists.clone()
        }
        fn knows_exit(&self, place: &Place) -> bool {
            let exits = &self.borrow().lists.0;
            exits.is_empty() || place.is_in(exits)
        }
        fn has_relay(&self, id: &str) -> bool {
            self.borrow().lists.1.iter().any(|relay| relay.id == id)
        }
        fn settings(&self, settings: &Settings) {
            self.borrow_mut().calls.push(CoreCall::Settings(settings.clone()));
        }
        fn target(&self, args: Option<&Args>, on: Option<bool>) {
            let mut script = self.borrow_mut();
            script.calls.push(CoreCall::Target(args.cloned(), on));
            if let Some(args) = args {
                script.view.exit = args.exit.clone();
            }
            match on {
                Some(true) if script.view.tunnel == CoreTunnel::Off => script.view.tunnel = connecting(None),
                Some(false) => script.view.tunnel = CoreTunnel::Off,
                _ => {}
            }
        }
        fn pin(&self, city: &City, on: bool) {
            self.borrow_mut().calls.push(CoreCall::Pin(city.clone(), on));
        }
        fn act(&self, act: Act) {
            self.borrow_mut().calls.push(CoreCall::Act(act));
        }
        fn number(&self) -> Option<AccountNumber> {
            self.borrow_mut().calls.push(CoreCall::Number);
            self.borrow().view.logged_in.then(|| serde_json::from_value(NUMBER.into()).unwrap())
        }
        fn traffic(&self) -> Traffic {
            Traffic { connection: Some("session".into()), ms: 7, up: 1, down: 2, latency_ms: Some(28) }
        }
        fn start(&self, id: u64, call: Call) {
            self.borrow_mut().calls.push(CoreCall::Start(id, call));
        }
        fn stop(&self, id: u64) {
            self.borrow_mut().calls.push(CoreCall::Stop(id));
        }
    }

    fn connecting(error: Option<Code>) -> CoreTunnel {
        CoreTunnel::Connecting { error, reconnecting: false }
    }

    fn connected() -> CoreTunnel {
        let mut fixture: Value = serde_json::from_str(include_str!("../../fixtures/ipc.json")).unwrap();
        CoreTunnel::Connected(serde_json::from_value(fixture["states"]["connected"]["tunnel"].take()).unwrap())
    }

    /// The lists of the example of `hello`: the exits exit-1 and exit-2 in SE got, exit-3 in DE ber, and the relays relay-1 and relay-2.
    fn lists() -> (Vec<Server>, Vec<Relay>) {
        let mut fixture: Value = serde_json::from_str(include_str!("../../fixtures/ipc.json")).unwrap();
        let mut list = |name: &str| fixture["replies"]["hello"][name].take();
        (serde_json::from_value(list("exits")).unwrap(), serde_json::from_value(list("relays")).unwrap())
    }

    fn city(country: &str, city: &str) -> City {
        City { country: country.into(), city: city.into() }
    }

    fn phys(n: u8) -> Phys {
        Phys { name: "en0".into(), index: INTERFACE, key: Key::fake(n) }
    }

    fn online() -> Look {
        Look { phys: Some(phys(1)), ..Look::default() }
    }

    fn placeholder() -> OsNetworkConfig {
        OsNetworkConfig::dummy(DnsContentBlock::default(), false)
    }

    /// The config of the tunnel number `n`.
    fn real(n: u8) -> OsNetworkConfig {
        let ipv6 = format!("2001:db8:1::{n}/128").parse().unwrap();
        OsNetworkConfig { dns: vec![[198, 51, 100, 53].into()], ipv4: [10, 75, 76, 100 + n].into(), ipv6, mtu: 1280, use_system_dns: false }
    }

    fn now(text: &str) -> Request {
        Request::decode(text).unwrap()
    }

    /// One daemon on a model of the Mac.
    struct Mac {
        temp: Temp,
        fake: FakeSystem,
        core: Rc<RefCell<Script>>,
        events: mpsc::UnboundedSender<Event<u32>>,
        pushes: Rc<RefCell<Vec<Push>>>,
        network: watch::Receiver<Option<NetworkInterface>>,
        look: Look,
        /// The calls that always fail in the sandbox, and work before it (LO-3).
        profile: Option<Kind>,
        control: JoinHandle<()>,
    }

    impl Mac {
        /// A Mac with an account and a network, and the VPN off.
        async fn new(settings: Settings) -> Self {
            let temp = Temp::new();
            let files = temp.open().unwrap();
            files.save_settings(&settings).unwrap();
            files.set_login_user(Some(USER)).unwrap();
            let view = CoreView {
                tunnel: CoreTunnel::Off,
                logged_in: true,
                new_account: false,
                account: None,
                pins: Vec::new(),
                last: Place::City(city("SE", "got")),
                last_chosen: None,
                exit: Place::Any,
            };
            let core = Rc::new(RefCell::new(Script { view, lists: lists(), calls: Vec::new() }));
            let mac = Self::start(temp, FakeSystem::default(), core, online(), None);
            mac.settle().await;
            mac.finish(1, Ok(Outcome::Done)).await;
            mac.forget();
            mac
        }

        async fn in_mode(strict: bool) -> Self {
            Self::new(Settings { strict, ..Settings::default() }).await
        }

        /// The steps 3 to 10 of the start.
        fn start(temp: Temp, fake: FakeSystem, core: Rc<RefCell<Script>>, look: Look, profile: Option<Kind>) -> Self {
            let stored = Stored::read(&temp.state(), user());
            let mut machine = Machine::new(fake.clone(), fake.clone());
            if profile.is_some() {
                fake.repair();
            }
            decide(&stored, &mut machine);
            if let Some(kind) = profile {
                fake.fail(kind, usize::MAX);
            }
            let config = stored.files.as_ref().map_or(Ok(()), Files::check_core);
            let has_core = can_start_core(stored.files.as_ref(), [Ok(()), config, Ok(())]);
            let (events, receiver) = mpsc::unbounded_channel();
            let (network, interface) = watch::channel(None);
            let pushes = Rc::new(RefCell::new(Vec::new()));
            let list = pushes.clone();
            let parts = Parts {
                machine,
                core: has_core.then(|| core.clone()),
                files: stored.files,
                settings: stored.settings,
                on: stored.on,
                look: look.clone(),
                network,
                push: Box::new(move |push| list.borrow_mut().push(push.clone())),
                log: test_log(),
            };
            let control = task::spawn_local(Control::new(parts).run(receiver));
            Self { temp, fake, core, events, pushes, network: interface, look, profile, control }
        }

        /// The daemon ends and launchd starts it again. The kernel keeps the rules, and removes all else (DESIGN §5.12).
        async fn crash(self) -> Self {
            self.control.abort();
            let _ = self.control.await;
            {
                let mut model = self.fake.model();
                (model.device, model.old, model.dns, model.attached, model.reader, model.sender) = (None, None, None, None, false, None);
                model.routes.clear();
            }
            self.core.borrow_mut().view.tunnel = CoreTunnel::Off;
            let mac = Self::start(self.temp, self.fake, self.core, Look { ours: false, ..self.look }, self.profile);
            mac.settle().await;
            mac
        }

        /// The Mac restarts: no rule is left, and the boot has another ID.
        async fn restart(self) -> Self {
            for file in ["wanted", "open-start"].map(|name| self.temp.file(name)) {
                if fs::read_to_string(&file).is_ok_and(|line| line.len() == 37) {
                    fs::write(&file, "00000000-0000-4000-8000-000000000001\n").unwrap();
                }
            }
            {
                let mut model = self.fake.model();
                (model.rules, model.pf_enabled, model.old_states) = (None, false, true);
            }
            self.crash().await
        }

        /// The clock of `Machine` follows the one of tokio.
        async fn wait(&self, time: Duration) {
            let (end, step) = (Instant::now() + time, (time / 100).max(Duration::from_millis(100)));
            while Instant::now() < end {
                let step = step.min(end - Instant::now());
                time::sleep(step).await;
                self.fake.model().now += step;
            }
        }

        async fn seconds(&self, seconds: u64) {
            self.wait(Duration::from_secs(seconds)).await;
        }

        /// Until `Control` waits again.
        async fn settle(&self) {
            time::sleep(Duration::from_millis(1)).await;
        }

        fn send(&self, event: Event<u32>) {
            let _ = self.events.send(event);
        }

        /// A request whose answer comes later. A dropped answer is an error of the receiver.
        fn request_as(&self, user: libc::uid_t, request: Value) -> oneshot::Receiver<Reply> {
            let (sender, reply) = oneshot::channel();
            let answer = Box::new(move |reply: &Reply| drop(sender.send(reply.clone())));
            self.send(Event::Request(user, now(&request.to_string()), answer));
            reply
        }

        fn request(&self, request: Value) -> oneshot::Receiver<Reply> {
            self.request_as(USER, request)
        }

        async fn ask_as(&self, user: libc::uid_t, request: Value) -> Reply {
            let reply = self.request_as(user, request);
            self.settle().await;
            // As the shim: a drop is `other`.
            get(reply).unwrap_or(error(Code::Other))
        }

        async fn ask(&self, request: Value) -> Reply {
            self.ask_as(USER, request).await
        }

        /// A command without a field.
        async fn run(&self, cmd: &str) -> Reply {
            self.ask(json!({ "cmd": cmd })).await
        }

        /// The core asks for this config.
        async fn config(&self, config: OsNetworkConfig, sender: u32) -> Result<(), ()> {
            let (reply, answer) = oneshot::channel();
            self.send(Event::Config(config, sender, reply));
            self.settle().await;
            answer.await.unwrap()
        }

        /// Something changes in the core.
        async fn change(&self, change: impl FnOnce(&mut CoreView)) {
            change(&mut self.core.borrow_mut().view);
            self.send(Event::CoreChanged);
            self.settle().await;
        }

        async fn look(&mut self, change: impl FnOnce(&mut Look)) {
            let before = self.look.phys.clone();
            change(&mut self.look);
            // A result of another network does not count.
            self.fake.model().passed &= self.look.phys == before;
            self.send(Event::Network(self.look.clone()));
            self.settle().await;
        }

        /// The end of a slow call.
        async fn finish(&self, id: u64, result: Result<Outcome, Code>) {
            self.send(Event::Done(id, result));
            self.settle().await;
        }

        /// What the core and macOS do after a `connect` that works.
        async fn bring_up(&mut self, n: u8) {
            assert_eq!(self.config(placeholder(), 0).await, Ok(()));
            self.look(|look| look.ours = true).await;
            assert_eq!(self.config(real(n), n.into()).await, Ok(()));
            self.change(|view| view.tunnel = connected()).await;
        }

        /// The full connect.
        async fn connect(&mut self) {
            assert_eq!(self.run("connect").await, DONE);
            self.bring_up(1).await;
            assert_eq!(self.state().phase, Phase::Connected);
            self.forget();
        }

        /// The last state that the app got.
        fn state(&self) -> State {
            let pushes = self.pushes.borrow();
            pushes.iter().rev().find_map(|push| if let Push::State { state } = push { Some(state.clone()) } else { None }).unwrap()
        }

        /// Phase, problem and lock of it.
        fn words(&self) -> (Phase, Option<Code>, Lock) {
            let State { phase, problem, lock, .. } = self.state();
            (phase, problem, lock)
        }

        /// Forgets all calls until now.
        fn forget(&self) {
            self.fake.take_calls();
            self.core.borrow_mut().calls.clear();
        }

        fn core_calls(&self) -> Vec<CoreCall> {
            mem::take(&mut self.core.borrow_mut().calls)
        }

        /// The IDs of the calls that `is` accepts, since the last `forget`.
        fn started(&self, is: fn(&Call) -> bool) -> Vec<u64> {
            let calls = &self.core.borrow().calls;
            calls.iter().filter_map(|call| if let CoreCall::Start(id, call) = call { is(call).then_some(*id) } else { None }).collect()
        }

        fn count(&self, kind: Kind) -> usize {
            self.fake.model().calls.iter().filter(|call| kind(call)).count()
        }

        fn guard(&self) -> Guard {
            self.fake.model().guard()
        }

        /// The line in `wanted`: `None`, or if it is `always`.
        fn wanted(&self) -> Option<bool> {
            fs::read_to_string(self.temp.file("wanted")).ok().map(|line| line == "always\n")
        }

        fn stored(&self) -> Settings {
            self.temp.open().unwrap().load_settings().0
        }

        /// With `false`, no file can be written or deleted.
        fn permit_writes(&self, on: bool) {
            fs::set_permissions(self.temp.state(), fs::Permissions::from_mode(if on { 0o700 } else { 0o500 })).unwrap();
        }

        /// The VPN is off, and nothing of Ombra is left on the Mac.
        fn assert_open(&self) {
            let model = self.fake.model();
            assert!(model.rules.is_none() && model.device.is_none() && model.dns.is_none() && model.routes.is_empty());
            assert!(!model.reader);
            drop(model);
            assert_eq!((self.wanted(), self.state().phase), (None, Phase::Off));
        }
    }

    fn get(mut reply: oneshot::Receiver<Reply>) -> Option<Reply> {
        reply.try_recv().ok()
    }

    /// Runs a script with a paused clock: the time goes on only while all tasks wait.
    fn script<T>(body: impl Future<Output = T>) -> T {
        let runtime = runtime::Builder::new_current_thread().enable_time().start_paused(true).build().unwrap();
        LocalSet::new().block_on(&runtime, body)
    }

    fn args(exit: Place, settings: &Settings) -> Args {
        let Settings { entry, transport, speed_mtu, hosting, .. } = settings.clone();
        Args { exit, entry, transport, speed_mtu, hosting }
    }

    fn is_clear(call: &SysCall) -> bool {
        matches!(call, SysCall::PfClear)
    }

    fn is_load(call: &SysCall) -> bool {
        matches!(call, SysCall::PfLoad(_))
    }

    fn is_probe(call: &SysCall) -> bool {
        matches!(call, SysCall::Probe(..))
    }

    fn is_open(call: &SysCall) -> bool {
        matches!(call, SysCall::UtunOpen(_))
    }

    /// Each run of `pfctl`.
    fn is_pfctl(call: &SysCall) -> bool {
        call.is_pf() && *call != SysCall::FilterState
    }

    fn is_publish(call: &SysCall) -> bool {
        matches!(call, SysCall::DnsPublish(_))
    }

    fn is_account(call: &Call) -> bool {
        *call == Call::Account
    }

    fn is_lists(call: &Call) -> bool {
        *call == Call::Lists
    }

    fn any(_: &Call) -> bool {
        true
    }

    // ---- Connect and disconnect (DESIGN §6.3, §6.7). ----

    #[test]
    fn a_connect_locks_first_then_starts_the_core_and_a_disconnect_removes_all() {
        for strict in MODES {
            script(async {
                let mut mac = Mac::in_mode(strict).await;
                let place = Place::City(city("SE", "got"));
                assert_eq!(mac.run("connect").await, DONE);
                assert_eq!((mac.wanted(), mac.words()), (Some(false), (Phase::Connecting, None, Lock::Ok)));
                assert_eq!(mac.state().target, Some(place.clone()), "the last place that worked");
                // The flush of the lock ends the old connections to the service, so the core first forgets them.
                assert_eq!(
                    mac.core_calls(),
                    [
                        CoreCall::Act(Act::ForgetConnections),
                        CoreCall::Target(Some(args(place, &mac.state().settings)), Some(true)),
                        CoreCall::Act(Act::ApplyConfigAgain),
                    ]
                );
                // The lock is there before the first packet, and there is no device before the first config.
                assert!(mac.count(is_probe) > 0 && mac.count(is_open) == 0);

                mac.bring_up(1).await;
                let state = mac.state();
                assert_eq!((mac.words(), state.tunnel.is_some()), ((Phase::Connected, None, Lock::Ok), true));
                {
                    let model = mac.fake.model();
                    let rules = model.rules.clone().unwrap();
                    assert_eq!((rules.lan, rules.tunnel.map(|tunnel| tunnel.v4)), (!strict, Some(real(1).ipv4)));
                    assert_eq!((model.guard(), model.sender, model.old_states), (Guard::Closed, Some(1), false));
                }

                mac.forget();
                assert_eq!(mac.run("disconnect").await, DONE);
                assert_eq!(mac.core_calls(), [CoreCall::Target(None, Some(false))]);
                mac.assert_open();
                assert_eq!(mac.words(), (Phase::Off, None, Lock::Off));
                // No timer of the lock runs with the wish off.
                mac.forget();
                mac.seconds(3600).await;
                assert_eq!(mac.fake.take_calls(), []);
                // A second one is good too.
                assert_eq!(mac.run("disconnect").await, DONE);
            });
        }
    }

    #[test]
    fn each_refusal_of_a_connect_changes_nothing() {
        type Prepare = fn(&mut Mac);
        let refusals: [(Code, Value, Prepare); 5] = [
            (Code::NotLoggedIn, json!({}), |mac| mac.core.borrow_mut().view.logged_in = false),
            (Code::NoInternet, json!({}), |mac| mac.look = Look::default()),
            (Code::OtherVpn, json!({}), |mac| mac.look.other_vpn = true),
            (Code::UnknownExit, json!({"exit": {"country": "FR"}}), |_| ()),
            (Code::SaveFailed, json!({}), |mac| mac.permit_writes(false)),
        ];
        for strict in MODES {
            for (place, (code, fields, prepare)) in refusals.iter().enumerate() {
                script(async {
                    let mut mac = Mac::in_mode(strict).await;
                    // The checks have an order: all later faults are there too.
                    refusals[place..].iter().for_each(|(_, _, prepare)| prepare(&mut mac));
                    prepare(&mut mac);
                    mac.look(|_| ()).await;
                    mac.forget();
                    let mut request = fields.clone();
                    request["cmd"] = "connect".into();
                    if place < 4 {
                        request["exit"] = json!({"country": "FR"});
                    } else {
                        mac.permit_writes(false);
                    }
                    let state = mac.state();
                    assert_eq!(mac.ask(request).await, error(*code));
                    assert_eq!((mac.core_calls(), mac.fake.take_calls()), (vec![], vec![]), "{code:?}");
                    assert_eq!((mac.wanted(), mac.state().phase), (None, state.phase));
                    mac.permit_writes(true);
                });
            }
        }
    }

    #[test]
    fn a_connect_without_an_exit_uses_the_last_one_that_worked_and_an_empty_list_refuses_none() {
        script(async {
            let mac = Mac::in_mode(false).await;
            mac.core.borrow_mut().view.last = Place::One("exit-9".into());
            assert_eq!(mac.run("connect").await, error(Code::UnknownExit), "the service removed it");
            mac.core.borrow_mut().lists = Default::default();
            assert_eq!(mac.run("connect").await, DONE);
            assert_eq!(mac.state().target, Some(Place::One("exit-9".into())));
        });
    }

    #[test]
    fn a_lock_that_fails_at_a_connect_stops_only_strict_mode() {
        script(async {
            let mut mac = Mac::in_mode(false).await;
            mac.fake.fail(is_load, usize::MAX);
            mac.connect().await;
            assert_eq!(mac.words(), (Phase::Connected, None, Lock::Broken));
            assert_eq!(mac.fake.model().guard(), Guard::RoutingOnly);
            assert_eq!(mac.wanted(), Some(false));

            let mac = Mac::in_mode(true).await;
            mac.fake.fail(is_load, usize::MAX);
            assert_eq!(mac.run("connect").await, error(Code::LockFailed));
            mac.assert_open();
            assert_eq!(mac.words(), (Phase::Off, None, Lock::Off));
            assert!(!mac.core_calls().iter().any(|call| matches!(call, CoreCall::Target(_, Some(true)))));
            // With a good lock the same command works.
            mac.fake.repair();
            assert_eq!(mac.run("connect").await, DONE);
        });
    }

    /// "Proven" means a test that passed (N6).
    #[test]
    fn no_test_result_stops_a_strict_connect_and_is_broken_after_60_seconds_in_default_mode() {
        script(async {
            let mac = Mac::in_mode(true).await;
            mac.fake.model().probe = Some(Probe::NoResult);
            assert_eq!(mac.run("connect").await, error(Code::LockFailed));
            mac.assert_open();

            let mut mac = Mac::in_mode(false).await;
            mac.fake.model().probe = Some(Probe::NoResult);
            mac.connect().await;
            mac.seconds(55).await;
            assert_eq!(mac.words(), (Phase::Connected, None, Lock::Off));
            mac.seconds(10).await;
            assert_eq!(mac.words(), (Phase::Connected, None, Lock::Broken));
            mac.fake.model().probe = None;
            mac.seconds(5).await;
            assert_eq!(mac.words(), (Phase::Connected, None, Lock::Ok));
        });
    }

    /// DESIGN §9.2: a broken lock never stops the VPN of default mode, and is never shown as a lock that works.
    #[test]
    fn in_default_mode_no_fault_of_pf_stops_a_connect() {
        let kinds: [Kind; 11] = [
            is_load,
            |call| matches!(call, SysCall::PfEnable),
            |call| matches!(call, SysCall::PfFlushStates),
            |call| matches!(call, SysCall::PfMainAnchor),
            |call| matches!(call, SysCall::PfEmpty),
            |call| matches!(call, SysCall::PfCounters),
            |call| matches!(call, SysCall::FilterState),
            is_probe,
            |call| matches!(call, SysCall::ProbeOwn(_)),
            is_clear,
            SysCall::is_pf,
        ];
        for (place, kind) in kinds.into_iter().enumerate() {
            for late in [false, true] {
                script(async {
                    let mut mac = Mac::in_mode(false).await;
                    mac.fake.model().late = late;
                    mac.fake.fail(kind, usize::MAX);
                    mac.connect().await;
                    let mut ends = 0;
                    for _ in 0..30 {
                        mac.seconds(5).await;
                        if mac.control.is_finished() {
                            // LO-3 added this end. Only if each run of `pfctl` comes to its time limit, rules can be there that nobody can
                            // remove, and only one time.
                            ends += 1;
                            mac = mac.crash().await;
                            mac.bring_up(1).await;
                        }
                        let (state, model) = (mac.state(), mac.fake.model());
                        assert_eq!((state.phase, model.sender), (Phase::Connected, Some(1)), "{place}");
                        assert!(state.lock != Lock::Ok || model.is_closed(), "{place}");
                        assert_ne!(model.guard(), Guard::Open, "{place}");
                    }
                    assert_eq!(ends, usize::from(place == 10 && late), "{place}");
                    mac.fake.repair();
                    mac.run("connect").await;
                    assert_eq!(mac.words(), (Phase::Connected, None, Lock::Ok), "{place}");
                });
            }
        }
    }

    #[test]
    fn a_config_that_waits_when_a_disconnect_comes_gets_an_error_at_once() {
        for strict in MODES {
            script(async {
                let mac = Mac::in_mode(strict).await;
                assert_eq!(mac.config(real(1), 1).await, Err(()), "nobody asked for the VPN");
                mac.run("connect").await;
                let reply = mac.request(json!({"cmd": "disconnect"}));
                assert_eq!(mac.config(real(1), 1).await, Err(()));
                assert_eq!(get(reply), Some(DONE));
                assert_eq!(mac.count(is_open), 0);
                mac.assert_open();
            });
        }
    }

    /// The core perhaps never sees the short time with the wish off, and then it would send no config (CI-3).
    #[test]
    fn after_a_disconnect_and_a_fast_connect_the_core_sends_its_config_again() {
        for strict in MODES {
            script(async {
                let mut mac = Mac::in_mode(strict).await;
                mac.connect().await;
                let replies = [mac.request(json!({"cmd": "disconnect"})), mac.request(json!({"cmd": "connect"}))];
                mac.settle().await;
                assert_eq!(replies.map(get), [Some(DONE), Some(DONE)]);
                assert_eq!(mac.core_calls().last(), Some(&CoreCall::Act(Act::ApplyConfigAgain)));
                assert_eq!((mac.wanted(), mac.words()), (Some(false), (Phase::Connecting, None, Lock::Ok)));
                assert_eq!(mac.config(real(1), 1).await, Ok(()));
                assert_eq!(mac.fake.model().sender, Some(1));
            });
        }
    }

    #[test]
    fn a_connect_while_connected_changes_the_place_or_means_try_now() {
        for strict in MODES {
            script(async {
                let mut mac = Mac::in_mode(strict).await;
                mac.connect().await;
                let settings = mac.state().settings;
                for request in [json!({"cmd": "connect"}), json!({"cmd": "connect", "exit": {"country": "SE", "city": "got"}})] {
                    assert_eq!(mac.ask(request).await, DONE);
                    // The core ends its wait, and the full check runs. The lock stays as it is.
                    assert_eq!(mac.core_calls(), [CoreCall::Act(Act::RetryNow)]);
                    let calls = mac.fake.take_calls();
                    assert!(
                        calls.contains(&SysCall::PfMainAnchor) && !calls.iter().any(|call| is_load(call) || is_clear(call)),
                        "{calls:?}"
                    );
                }

                let place = Place::One("exit-3".into());
                assert_eq!(mac.ask(json!({"cmd": "connect", "exit": {"id": "exit-3"}})).await, DONE);
                assert_eq!(
                    mac.core_calls(),
                    [CoreCall::Target(Some(args(place.clone(), &settings)), Some(true)), CoreCall::Act(Act::ApplyConfigAgain)]
                );
                assert_eq!((mac.fake.take_calls(), mac.state().target), (vec![], Some(place.clone())));
                // The old device stays without a sender until the new tunnel is there (DESIGN §6.4).
                mac.change(|view| view.tunnel = connecting(None)).await;
                assert_eq!(mac.config(placeholder(), 0).await, Ok(()));
                assert_eq!((mac.count(is_open), mac.fake.model().sender), (0, None));
                assert_eq!(mac.words(), (Phase::Connecting, None, Lock::Ok));
                mac.bring_up(2).await;
                assert_eq!((mac.count(is_open), mac.words()), (1, (Phase::Connected, None, Lock::Ok)));
                assert!(mac.fake.model().halves.iter().all(|halves| *halves >= 3), "each route is absent only between two calls");

                // A place that is not in the list changes nothing.
                assert_eq!(mac.ask(json!({"cmd": "connect", "exit": {"country": "FR"}})).await, error(Code::UnknownExit));
                assert_eq!((mac.state().target, mac.state().phase), (Some(place), Phase::Connected));
            });
        }
    }

    #[test]
    fn a_connect_while_the_vpn_is_on_works_also_offline_and_with_another_vpn() {
        script(async {
            let mut mac = Mac::in_mode(false).await;
            mac.connect().await;
            mac.look(|look| *look = Look { other_vpn: true, ..Look::default() }).await;
            assert_eq!(mac.ask(json!({"cmd": "connect", "exit": {}})).await, DONE);
            assert_eq!((mac.state().target, mac.wanted()), (Some(Place::Any), Some(false)));
        });
    }

    #[test]
    fn a_disconnect_does_all_its_steps_and_names_the_worst_fault() {
        for strict in MODES {
            script(async {
                // The wish stays on the disk.
                let mut mac = Mac::in_mode(strict).await;
                mac.connect().await;
                mac.permit_writes(false);
                assert_eq!(mac.run("disconnect").await, error(Code::SaveFailed));
                assert!(mac.fake.model().rules.is_none() && mac.fake.model().device.is_none());
                assert_eq!((mac.wanted(), mac.words()), (Some(false), (Phase::Off, None, Lock::Off)));
                mac.permit_writes(true);
                assert_eq!(mac.run("disconnect").await, DONE);
                mac.assert_open();

                // The rules stay too. A second Disconnect tries again.
                mac.connect().await;
                mac.permit_writes(false);
                mac.fake.fail(is_clear, usize::MAX);
                assert_eq!(mac.run("disconnect").await, error(Code::UnlockFailed));
                assert_eq!(mac.words(), (Phase::Off, Some(Code::UnlockFailed), Lock::Off));
                mac.permit_writes(true);
                mac.fake.repair();
                assert_eq!(mac.run("disconnect").await, DONE);
                assert_eq!(mac.words(), (Phase::Off, None, Lock::Off));
                mac.assert_open();
            });
        }
    }

    /// DESIGN §6.7 step 4: the lookup of the API names needs the open network.
    #[test]
    fn after_api_unreachable_a_disconnect_asks_for_the_account_exactly_one_time() {
        for strict in MODES {
            script(async {
                let mac = Mac::in_mode(strict).await;
                mac.run("connect").await;
                mac.change(|view| view.tunnel = connecting(Some(Code::ApiUnreachable))).await;
                assert_eq!(mac.state().problem, Some(Code::ApiUnreachable));
                mac.forget();
                assert_eq!(mac.run("disconnect").await, DONE);
                assert_eq!(mac.core_calls().len(), 2, "after the end of the wish");
                mac.run("disconnect").await;
                assert!(mac.started(any).is_empty(), "only one time");
                // Not after another error.
                mac.run("connect").await;
                mac.change(|view| view.tunnel = connecting(Some(Code::NoRelay))).await;
                mac.run("disconnect").await;
                assert!(mac.started(any).is_empty());
            });
        }
    }

    // ---- The lock while the wish is on (DESIGN §4.4.1, §5.7.5, §5.7.6). ----

    #[test]
    fn a_lock_that_fails_at_the_start_and_works_soon_after_is_repaired_in_100_ms() {
        for strict in MODES {
            script(async {
                let mut mac = Mac::in_mode(strict).await;
                mac.connect().await;
                // Two faults: the lock of the start, and the check with the first network.
                mac.fake.fail(is_load, 2);
                let mac = mac.crash().await;
                assert_eq!(mac.words(), (Phase::Connecting, None, Lock::Broken));
                mac.wait(Duration::from_millis(100)).await;
                assert_eq!((mac.words(), mac.wanted()), ((Phase::Connecting, None, Lock::Ok), Some(false)));
                // The tunnel comes back without a click.
                assert_eq!(mac.config(real(1), 1).await, Ok(()));
            });
        }
    }

    /// 0.1, 0.2, 0.5, 1 and 2 s, then at each tick (DESIGN §4.4.1). The tunnel stays in both modes.
    #[test]
    fn a_broken_lock_is_tried_again_fast_and_then_at_each_tick_until_it_is_ok() {
        for strict in MODES {
            script(async {
                let mut mac = Mac::in_mode(strict).await;
                mac.connect().await;
                // Another program empties the anchor, and `pfctl` loads nothing any more.
                mac.fake.model().rules = None;
                mac.fake.fail(is_load, usize::MAX);
                let mut tries = Vec::new();
                for tenth in 1..=250 {
                    mac.wait(Duration::from_millis(100)).await;
                    if mac.fake.take_calls().iter().any(is_load) {
                        tries.push(tenth);
                    }
                }
                let first = tries[0];
                let after: Vec<_> = tries.iter().map(|at| at - first).take(8).collect();
                assert_eq!(after, [0, 1, 3, 8, 18, 38, 50, 100], "{tries:?}");
                assert_eq!((mac.words(), mac.wanted()), ((Phase::Connected, None, Lock::Broken), Some(false)));
                assert_eq!(mac.fake.model().sender, Some(1));
                mac.fake.repair();
                mac.seconds(5).await;
                assert_eq!(mac.words(), (Phase::Connected, None, Lock::Ok));
                assert!(mac.fake.model().is_closed());
            });
        }
    }

    /// A tunnel is better than no tunnel (DESIGN §4.4.1, §6.2, LO-1). Only a connect of the user needs a proven lock in strict mode.
    #[test]
    fn at_a_boot_where_no_rule_loads_the_tunnel_comes_up_in_both_modes() {
        for strict in MODES {
            script(async {
                let mut mac = Mac::new(Settings { strict, kill_switch: true, ..Settings::default() }).await;
                mac.connect().await;
                mac.fake.fail(is_load, usize::MAX);
                let mut mac = mac.restart().await;
                assert_eq!(mac.words(), (Phase::Connecting, None, Lock::Broken));
                assert_eq!(mac.config(placeholder(), 0).await, Ok(()));
                assert_eq!(mac.guard(), Guard::RoutingOnly);
                mac.look(|look| look.ours = true).await;
                assert_eq!(mac.config(real(2), 2).await, Ok(()));
                mac.change(|view| view.tunnel = connected()).await;
                for _ in 0..60 {
                    mac.seconds(60).await;
                    assert_eq!((mac.words(), mac.wanted()), ((Phase::Connected, None, Lock::Broken), Some(true)));
                    assert_eq!(mac.guard(), Guard::RoutingOnly);
                    assert_eq!(mac.fake.model().sender, Some(2));
                }
                assert_eq!(mac.run("disconnect").await, DONE);
                assert_eq!(mac.run("connect").await, if strict { error(Code::LockFailed) } else { DONE });
            });
        }
    }

    /// The rules still name the device: they only miss the device of another program (LO-2).
    #[test]
    fn no_failed_load_removes_rules_that_do_not_stop_the_vpn() {
        async fn other_tunnel(mac: &mut Mac) {
            mac.fake.model().others = vec![UtunName::parse("utun3").unwrap()];
            mac.look(|_| ()).await;
        }
        async fn strict(mac: &mut Mac) {
            assert_eq!(mac.ask(json!({"cmd": "set", "strict": true})).await, error(Code::LockFailed));
        }
        async fn check(cause: impl AsyncFn(&mut Mac)) {
            let mut mac = Mac::in_mode(false).await;
            mac.connect().await;
            mac.fake.fail(is_load, usize::MAX);
            cause(&mut mac).await;
            for _ in 0..100 {
                mac.wait(Duration::from_millis(600)).await;
                assert_eq!((mac.words(), mac.guard()), ((Phase::Connected, None, Lock::Broken), Guard::Closed));
            }
            assert_eq!(mac.count(is_clear), 0);
        }
        script(check(other_tunnel));
        script(check(strict));
    }

    /// Another exit, and the rules of the old device block the new one: E4 needs the tunnel after the five fast repairs (LO-2).
    #[test]
    fn rules_of_an_old_device_that_cannot_be_replaced_go_away_after_4_seconds_only_in_default_mode() {
        for strict in MODES {
            script(async {
                let mut mac = Mac::in_mode(strict).await;
                mac.connect().await;
                mac.fake.fail(is_load, usize::MAX);
                assert_eq!(mac.config(real(2), 2).await, if strict { Err(()) } else { Ok(()) });
                mac.wait(Duration::from_millis(3700)).await;
                assert_eq!((mac.guard(), mac.count(is_clear)), (Guard::Closed, 0));
                mac.wait(Duration::from_millis(1400)).await;
                for _ in 0..12 {
                    assert_eq!(mac.guard(), if strict { Guard::Closed } else { Guard::RoutingOnly });
                    mac.seconds(5).await;
                }
                assert_eq!(mac.count(is_clear) == 0, strict);
                assert_eq!(
                    mac.words(),
                    if strict { (Phase::Connected, Some(Code::SetupFailed), Lock::Broken) } else { (Phase::Connected, None, Lock::Broken) }
                );
            });
        }
    }

    /// The rules block the daemon itself, and the self-test cannot pass, so no test can show it (LO-5).
    #[test]
    fn rules_without_a_proof_stop_a_connect_only_for_some_seconds_in_default_mode() {
        for strict in MODES {
            script(async {
                let mut mac = Mac::in_mode(strict).await;
                {
                    let mut model = mac.fake.model();
                    (model.probe, model.own) = (Some(Probe::Broken), Some(Probe::Broken));
                }
                if strict {
                    assert_eq!(mac.run("connect").await, error(Code::LockFailed));
                    return mac.assert_open();
                }
                assert_eq!(mac.run("connect").await, DONE);
                assert_eq!(mac.config(placeholder(), 0).await, Ok(()));
                mac.look(|look| look.ours = true).await;
                mac.seconds(3).await;
                assert_eq!(mac.guard(), Guard::Closed);
                mac.seconds(8).await;
                assert_eq!((mac.guard(), mac.words()), (Guard::RoutingOnly, (Phase::Connecting, None, Lock::Broken)));
                // Now the core reaches a relay. The new device gets one more try of the rules, and they stop no tunnel that works.
                mac.bring_up(1).await;
                mac.seconds(60).await;
                assert_eq!((mac.guard(), mac.words()), (Guard::Closed, (Phase::Connected, None, Lock::Broken)));
            });
        }
    }

    // ---- Rules that `pfctl` cannot remove in the sandbox (DESIGN §5.7.6, §5.12, LO-3). ----

    /// After a crash, the lock loads before the sandbox, and nothing can change it in the sandbox.
    #[test]
    fn rules_that_stop_the_vpn_and_cannot_go_away_end_the_daemon_one_time_and_the_next_start_removes_them() {
        script(async {
            let mut mac = Mac::new(Settings { kill_switch: true, ..Settings::default() }).await;
            mac.connect().await;
            mac.profile = Some(is_pfctl);
            let mut mac = mac.crash().await;
            assert_eq!((mac.guard(), mac.words()), (Guard::Closed, (Phase::Connecting, None, Lock::Broken)));
            mac.bring_up(2).await;
            mac.wait(Duration::from_millis(3500)).await;
            assert!(!mac.control.is_finished(), "a short fault does not end it");
            mac.seconds(7).await;
            assert!(mac.control.is_finished() && mac.guard() == Guard::Closed);
            // It is no crash, and the wish stays.
            assert_eq!((mac.wanted(), mac.temp.file("starts").exists()), (Some(true), false));

            let mut mac = mac.crash().await;
            assert!(mac.fake.model().rules.is_none());
            mac.bring_up(3).await;
            for _ in 0..60 {
                mac.seconds(60).await;
                assert_eq!((mac.words(), mac.guard()), ((Phase::Connected, None, Lock::Broken), Guard::RoutingOnly));
            }
            // The next start of this boot needs no second end.
            let mut mac = mac.crash().await;
            assert!(mac.fake.model().rules.is_none());
            mac.bring_up(4).await;
            mac.seconds(3600).await;
            assert!(!mac.control.is_finished());
            // After a restart of the Mac, the lock comes first again.
            let mut mac = mac.restart().await;
            assert_eq!(mac.guard(), Guard::Closed);
            mac.bring_up(5).await;
            mac.seconds(10).await;
            assert!(mac.control.is_finished());
            let mac = mac.crash().await;
            assert!(mac.fake.model().rules.is_none());

            // Disconnect: nobody can prove in the sandbox that the anchor is empty.
            assert_eq!(mac.run("disconnect").await, error(Code::UnlockFailed));
            mac.seconds(1).await;
            assert!(mac.control.is_finished());
            let mac = mac.crash().await;
            assert_eq!(mac.words(), (Phase::Off, None, Lock::Off));
            mac.assert_open();
        });
    }

    /// The mark only moves the lock behind the sandbox. It waits for no config of the core.
    #[test]
    fn after_a_start_without_rules_the_lock_comes_back_at_once_if_pfctl_works() {
        script(async {
            let mut mac = Mac::in_mode(false).await;
            mac.connect().await;
            mac.temp.open().unwrap().mark_open_start().unwrap();
            mac.forget();
            mac.fake.model().old_states = true;
            let mac = mac.crash().await;
            let calls = mac.fake.take_calls();
            let place = |kind: fn(&SysCall) -> bool| calls.iter().position(kind).unwrap();
            assert!(place(is_clear) < place(is_load), "{calls:?}");
            assert_eq!((mac.guard(), mac.words()), (Guard::Closed, (Phase::Connecting, None, Lock::Ok)));
            assert!(!mac.fake.model().old_states);
        });
    }

    /// The last line of DESIGN §6.17: after Disconnect, the Mac works without the VPN.
    #[test]
    fn a_disconnect_that_cannot_remove_the_rules_ends_the_daemon_and_the_next_start_removes_them() {
        for strict in MODES {
            script(async {
                let mut mac = Mac::in_mode(strict).await;
                mac.connect().await;
                mac.profile = Some(is_pfctl);
                let mac = mac.crash().await;
                assert_eq!(mac.config(placeholder(), 0).await.is_ok(), !strict);
                if strict {
                    // The rules are the promise: no timer opens them.
                    mac.seconds(3600).await;
                    assert!(!mac.control.is_finished() && mac.guard() == Guard::Closed);
                }
                let reply = mac.request(json!({"cmd": "disconnect"}));
                mac.settle().await;
                assert_eq!((get(reply), mac.control.is_finished()), (Some(error(Code::UnlockFailed)), false), "the reply needs some time");
                assert_eq!(mac.words(), (Phase::Off, Some(Code::UnlockFailed), Lock::Off));
                mac.seconds(1).await;
                assert!(mac.control.is_finished() && mac.fake.model().rules.is_some());
                let mac = mac.crash().await;
                assert_eq!(mac.words(), (Phase::Off, None, Lock::Off));
                mac.assert_open();
            });
        }
    }

    /// No start may end by itself again and again.
    #[test]
    fn if_the_next_start_cannot_remove_the_rules_too_the_daemon_ends_no_more() {
        script(async {
            let mut mac = Mac::in_mode(false).await;
            mac.connect().await;
            mac.fake.fail(is_pfctl, usize::MAX);
            assert_eq!(mac.config(real(2), 2).await, Ok(()));
            mac.seconds(10).await;
            assert!(mac.control.is_finished());
            let mut mac = mac.crash().await;
            mac.bring_up(3).await;
            mac.seconds(3600).await;
            assert!(!mac.control.is_finished() && mac.guard() == Guard::Closed);

            mac.run("disconnect").await;
            mac.seconds(1).await;
            assert!(mac.control.is_finished());
            let mac = mac.crash().await;
            for _ in 0..3 {
                assert_eq!(mac.words(), (Phase::Off, Some(Code::UnlockFailed), Lock::Off));
                assert_eq!(mac.run("disconnect").await, error(Code::UnlockFailed));
                mac.seconds(60).await;
                assert!(!mac.control.is_finished());
            }
            mac.fake.repair();
            assert_eq!(mac.run("disconnect").await, DONE);
            mac.assert_open();
        });
    }

    /// Without the mark on the disk, the next start would lock again, and so on. Without the delete of the wish too.
    #[test]
    fn a_full_disk_never_ends_the_daemon() {
        script(async {
            let mut mac = Mac::in_mode(false).await;
            mac.connect().await;
            mac.permit_writes(false);
            mac.fake.fail(is_pfctl, usize::MAX);
            assert_eq!(mac.config(real(2), 2).await, Ok(()));
            mac.seconds(60).await;
            assert_eq!(mac.run("disconnect").await, error(Code::UnlockFailed));
            mac.seconds(60).await;
            assert!(!mac.control.is_finished());
            mac.permit_writes(true);
        });
    }

    #[test]
    fn the_end_waits_for_a_log_out_and_a_new_connect_cancels_it() {
        for strict in MODES {
            script(async {
                let mut mac = Mac::in_mode(strict).await;
                mac.connect().await;
                mac.fake.fail(is_clear, usize::MAX);
                let reply = mac.request(json!({"cmd": "logout"}));
                mac.seconds(5).await;
                assert!(!mac.control.is_finished(), "the core writes the disk");
                mac.core.borrow_mut().view.logged_in = false;
                mac.finish(mac.started(any)[0], Ok(Outcome::Done)).await;
                assert_eq!(get(reply), Some(DONE));
                mac.seconds(1).await;
                assert!(mac.control.is_finished());

                let mut mac = Mac::in_mode(strict).await;
                mac.connect().await;
                mac.fake.fail(is_clear, 2);
                let replies = [mac.request(json!({"cmd": "disconnect"})), mac.request(json!({"cmd": "connect"}))];
                mac.settle().await;
                assert_eq!(replies.map(get), [Some(error(Code::UnlockFailed)), Some(DONE)]);
                mac.seconds(60).await;
                assert_eq!((mac.control.is_finished(), mac.words()), (false, (Phase::Connecting, None, Lock::Ok)));
            });
        }
        // A strict connect that is refused must not leave its rules either.
        script(async {
            let mac = Mac::in_mode(true).await;
            mac.fake.fail(is_probe, usize::MAX);
            mac.fake.fail(is_clear, usize::MAX);
            assert_eq!(mac.run("connect").await, error(Code::LockFailed));
            mac.seconds(1).await;
            assert!(mac.control.is_finished());
            mac.fake.repair();
            mac.crash().await.assert_open();
        });
    }

    #[test]
    fn strict_mode_while_connected_needs_a_proven_lock_and_else_goes_back() {
        type Fault = fn(&FakeSystem);
        let faults: [(Code, Fault); 4] = [
            (Code::LockFailed, |fake| fake.fail(is_probe, 2)),
            (Code::LockFailed, |fake| fake.fail(is_load, 1)),
            (Code::LockFailed, |fake| fake.model().probe = Some(Probe::NoResult)),
            (Code::LockFailed, |fake| fake.model().own = Some(Probe::Broken)),
        ];
        for (code, fault) in faults {
            script(async {
                let mut mac = Mac::in_mode(false).await;
                mac.connect().await;
                fault(&mac.fake);
                let before = mac.stored();
                assert_eq!(mac.ask(json!({"cmd": "set", "strict": true, "lan": false, "transport": "speed"})).await, error(code));
                assert_eq!((mac.stored(), mac.state().settings), (before.clone(), before));
                assert_eq!((mac.state().phase, mac.core_calls()), (Phase::Connected, vec![]));
                {
                    let mut model = mac.fake.model();
                    assert!(model.rules.as_ref().is_none_or(|rules| rules.lan), "the old rules");
                    (model.probe, model.own) = (None, None);
                }
                mac.fake.repair();
                assert_eq!(mac.ask(json!({"cmd": "set", "strict": true})).await, DONE);
                assert!(mac.stored().strict && !mac.fake.model().rules.as_ref().unwrap().lan);
                assert_eq!(mac.words(), (Phase::Connected, None, Lock::Ok));
                // And back, without a test.
                mac.fake.model().probe = Some(Probe::NoResult);
                assert_eq!(mac.ask(json!({"cmd": "set", "strict": false})).await, DONE);
                assert!(!mac.stored().strict && mac.fake.model().rules.as_ref().unwrap().lan);
            });
        }
    }

    #[test]
    fn strict_mode_that_cannot_be_stored_goes_back_too() {
        script(async {
            let mut mac = Mac::in_mode(false).await;
            mac.connect().await;
            mac.permit_writes(false);
            assert_eq!(mac.ask(json!({"cmd": "set", "strict": true})).await, error(Code::SaveFailed));
            mac.permit_writes(true);
            assert!(mac.fake.model().rules.as_ref().unwrap().lan && !mac.state().settings.strict);
            // With the wish off there is nothing to test: the next connect does it.
            mac.run("disconnect").await;
            mac.fake.model().probe = Some(Probe::Broken);
            mac.forget();
            assert_eq!(mac.ask(json!({"cmd": "set", "strict": true})).await, DONE);
            assert_eq!(mac.fake.take_calls(), []);
            assert_eq!(mac.run("connect").await, error(Code::LockFailed));
        });
    }

    /// The packets of the daemon can fail for a short time, because one lookup of the kernel failed (MT-21).
    #[test]
    fn strict_rules_that_stop_the_daemon_itself_are_tested_again_soon() {
        script(async {
            let mut mac = Mac::in_mode(true).await;
            mac.connect().await;
            mac.fake.model().own = Some(Probe::Broken);
            mac.look(|look| look.phys = Some(phys(2))).await;
            assert_eq!(mac.words(), (Phase::Connecting, Some(Code::LockFailed), Lock::Ok));
            mac.fake.model().own = None;
            mac.wait(Duration::from_millis(100)).await;
            assert_eq!((mac.words(), mac.count(is_clear)), ((Phase::Connected, None, Lock::Ok), 0));
        });
    }

    /// A tunnel without answers is no proof against the lock: a hostile network can make one (SE-1).
    #[test]
    fn a_tunnel_without_a_packet_for_60_seconds_never_opens_the_lock() {
        for strict in MODES {
            script(async {
                let mut mac = Mac::in_mode(strict).await;
                mac.connect().await;
                mac.fake.model().set_answers(0, 5000, 19);
                mac.seconds(60).await;
                assert_eq!((mac.count(is_clear), mac.words()), (0, (Phase::Connected, None, Lock::Ok)));
            });
        }
    }

    #[test]
    fn rules_that_refuse_each_answer_go_away_in_default_mode_and_stay_in_strict_mode() {
        script(async {
            let mut mac = Mac::in_mode(false).await;
            mac.connect().await;
            mac.fake.model().set_answers(0, 20, 20);
            mac.seconds(5).await;
            assert_eq!((mac.words(), mac.wanted()), ((Phase::Connected, None, Lock::Broken), Some(false)));
            assert_eq!(mac.fake.model().guard(), Guard::RoutingOnly);
            // Not before the first minute, a network change or a connect.
            mac.forget();
            mac.seconds(50).await;
            assert_eq!(mac.count(is_load), 0);
            mac.look(|look| look.phys = Some(phys(2))).await;
            assert_eq!(mac.words(), (Phase::Connected, None, Lock::Ok));
            mac.fake.model().set_answers(0, 20, 20);
            mac.seconds(5).await;
            assert_eq!(mac.state().lock, Lock::Broken);
            assert_eq!(mac.run("connect").await, DONE);
            assert_eq!(mac.words(), (Phase::Connected, None, Lock::Ok));

            let mut mac = Mac::in_mode(true).await;
            mac.connect().await;
            mac.fake.model().set_answers(0, 20, 20);
            mac.seconds(60).await;
            assert_eq!(mac.words(), (Phase::Connecting, Some(Code::LockFailed), Lock::Ok));
            assert_eq!((mac.count(is_clear), mac.fake.model().guard()), (0, Guard::Closed));
            // The way out of the notice: strict mode off.
            assert_eq!(mac.ask(json!({"cmd": "set", "strict": false})).await, DONE);
            assert_eq!(mac.state().phase, Phase::Connected);
        });
    }

    /// The property of DESIGN §4.4.2 over random events, requests and faults: the wish, the one opening of the lock, and an honest state.
    #[test]
    fn in_a_random_walk_only_the_user_ends_the_wish_and_strict_mode_never_opens_the_lock() {
        let all_ends = Cell::new([0, 0]);
        for seed in 1..=8_u64 {
            script(async {
                let mut random = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
                let mut roll = move |sides: u64| {
                    random ^= random << 13;
                    random ^= random >> 7;
                    random ^= random << 17;
                    random % sides
                };
                let mut mac = Mac::in_mode(seed % 2 == 0).await;
                let (mut on, mut ends) = (false, [0, 0]);
                for step in 0..400 {
                    mac.forget();
                    let strict = mac.state().settings.strict;
                    match roll(16) {
                        0 | 1 => {
                            let reply = mac.run("connect").await;
                            if !on && mac.look.phys.is_some() && !mac.look.other_vpn {
                                assert_eq!(reply, if reply == DONE || !strict { DONE } else { error(Code::LockFailed) });
                                on = reply == DONE;
                            }
                        }
                        2 => {
                            mac.run("disconnect").await;
                            on = false;
                        }
                        3 => {
                            mac.ask(json!({"cmd": "set", "strict": roll(2) == 0})).await;
                        }
                        4 => drop(mac.ask(json!({"cmd": "set", "lan": roll(2) == 0, "killSwitch": roll(2) == 0})).await),
                        5 => {
                            let n = u8::try_from(roll(3)).unwrap();
                            mac.look(|look| look.phys = (n > 0).then(|| phys(n))).await;
                        }
                        6 => mac.look(|look| look.ours = !look.ours).await,
                        7 => mac.look(|look| look.other_vpn = !look.other_vpn).await,
                        8 => {
                            let n = u8::try_from(roll(4)).unwrap();
                            let config = if n == 0 { placeholder() } else { real(n) };
                            let answer = mac.config(config, n.into()).await;
                            assert!(on || answer == Err(()));
                            assert!(answer.is_ok() || !on || mac.state().problem.is_some());
                        }
                        9 => {
                            let error = [None, Some(Code::NoRelay), Some(Code::AccountExpired), Some(Code::Other)][roll(4) as usize];
                            let tunnel = if roll(2) == 0 { connected() } else { connecting(error) };
                            mac.change(|view| view.tunnel = if on { tunnel } else { CoreTunnel::Off }).await;
                        }
                        10 => {
                            mac.fake.model().reader = false;
                            mac.send(Event::ReaderEnded);
                        }
                        11 => mac.send(Event::Wake),
                        12 => {
                            let kinds: [Kind; 4] = [SysCall::is_pf, is_open, is_probe, |call| matches!(call, SysCall::RouteAdd(_))];
                            // Some faults stay (LO-3).
                            mac.fake.fail(kinds[roll(4) as usize], [0, 1, 2, 3, 4, 5, usize::MAX][roll(7) as usize]);
                        }
                        13 => mac.fake.repair(),
                        14 => mac.fake.model().set_answers(roll(2) * 5, 40, roll(40)),
                        _ => {
                            let bad = roll(4) == 0;
                            mac.fake.model().own = bad.then_some(Probe::Broken);
                        }
                    }
                    mac.settle().await;
                    mac.wait(Duration::from_millis([1, 300, 5000, 61_000][roll(4) as usize])).await;
                    if mac.control.is_finished() {
                        // Rules did not go away, and launchd starts it again. With the wish on, this happens one time in each boot at
                        // most (LO-3).
                        ends[usize::from(on)] += 1;
                        assert!(ends[1] <= 1, "seed {seed}, step {step}: a loop");
                        mac = mac.crash().await;
                    }
                    let state = mac.state();
                    assert_eq!((state.phase != Phase::Off, mac.wanted().is_some()), (on, on), "seed {seed}, step {step}");
                    let model = mac.fake.model();
                    assert!(state.lock != Lock::Ok || model.passed && model.is_closed(), "seed {seed}, step {step}");
                    assert!(state.phase != Phase::Connected || model.reader, "seed {seed}, step {step}");
                    let clears = model.calls.iter().filter(|call| is_clear(call)).count();
                    // Default mode can remove rules that stop the VPN, before a change of the mode or after it.
                    assert!(clears == 0 || !on || !strict || !state.settings.strict, "seed {seed}, step {step}: {:?}", model.calls);
                }
                let [off, wish] = all_ends.get();
                all_ends.set([off + ends[0], wish + ends[1]]);
            });
        }
        assert_ne!(all_ends.get(), [0, 0]);
    }

    // ---- The network, sleep, and the device (DESIGN §5.3.5, §5.6, §6.5, §6.6, §6.13). ----

    #[test]
    fn a_new_network_goes_to_the_core_and_tests_the_lock_again() {
        for strict in MODES {
            script(async {
                let mut mac = Mac::in_mode(strict).await;
                mac.connect().await;
                let handle = |mac: &Mac| mac.network.borrow().as_ref().map(|interface| (interface.name.clone(), interface.network_handle));
                assert_eq!(handle(&mac), Some(("en0".into(), 1)));
                // The same network again: only the DNS keys are looked at.
                mac.look(|_| ()).await;
                assert_eq!(mac.count(is_probe), 0);
                assert_eq!(mac.fake.take_calls().len(), 1);
                // The same interface with another network.
                mac.look(|look| look.phys = Some(phys(2))).await;
                assert_eq!((handle(&mac), mac.words()), (Some(("en0".into(), 2)), (Phase::Connected, None, Lock::Ok)));
                assert_eq!(mac.count(is_probe), 2);
                // No network: the device and the lock stay, and the wish too.
                mac.forget();
                mac.look(|look| *look = Look::default()).await;
                mac.change(|view| view.tunnel = connecting(Some(Code::NoInternet))).await;
                assert_eq!((handle(&mac), mac.state().online), (None, false));
                assert_eq!(mac.words(), (Phase::Connecting, Some(Code::NoInternet), Lock::Off));
                mac.seconds(3600).await;
                assert_eq!((mac.count(is_probe), mac.count(is_clear), mac.wanted()), (0, 0, Some(false)));
                assert_eq!(mac.fake.model().guard(), Guard::Closed);
                // Nobody waits for our DNS service without a network.
                assert_eq!(mac.count(is_publish), 0);
            });
        }
    }

    /// At a Wi-Fi join, macOS stores the signature some 100 ms after the address (DESIGN §5.8).
    #[test]
    fn a_signature_that_comes_after_the_address_does_not_test_the_lock_again() {
        for strict in MODES {
            script(async {
                let mut mac = Mac::in_mode(strict).await;
                mac.connect().await;
                let address = Phys { key: Key::fake(2).without_signature(), ..phys(2) };
                mac.look(|look| look.phys = Some(address)).await;
                assert_eq!((mac.count(is_probe), mac.words()), (2, (Phase::Connected, None, Lock::Ok)));
                let interface = mac.network.borrow().clone();
                assert_eq!(interface.as_ref().unwrap().network_handle, 2);

                mac.forget();
                // From here on, a new test has no result. So the lock is `ok` only with the result from before.
                mac.fake.model().probe = Some(Probe::NoResult);
                mac.look(|look| look.phys = Some(phys(2))).await;
                assert_eq!((mac.count(is_probe), mac.words()), (0, (Phase::Connected, None, Lock::Ok)));
                assert_eq!(mac.fake.take_calls().len(), 1, "only the look at the DNS keys, as for the same network");
                assert_eq!(*mac.network.borrow(), interface);

                // Another signature is another network.
                mac.look(|look| look.phys = Some(phys(3))).await;
                assert_eq!((mac.count(is_probe), mac.words()), (2, (Phase::Connected, None, Lock::Off)));
            });
        }
    }

    #[test]
    fn a_hundred_fast_network_changes_give_one_check_and_a_disconnect_does_not_wait_for_them() {
        for strict in MODES {
            script(async {
                let mut mac = Mac::in_mode(strict).await;
                mac.connect().await;
                for n in 2..=101 {
                    mac.look.phys = Some(phys(n));
                    mac.send(Event::Network(mac.look.clone()));
                }
                mac.settle().await;
                assert_eq!(mac.count(is_probe), 2, "one test for each family");
                assert_eq!(mac.network.borrow().as_ref().unwrap().network_handle, 101);
                assert_eq!(mac.words(), (Phase::Connected, None, Lock::Ok));

                mac.forget();
                for n in 1..=100 {
                    mac.look.phys = Some(phys(n));
                    mac.send(Event::Network(mac.look.clone()));
                }
                assert_eq!(mac.run("disconnect").await, DONE);
                assert_eq!(mac.count(is_probe), 0);
                mac.assert_open();
            });
        }
    }

    /// Tailscale starts while the VPN is on (DESIGN §5.7.3, part O).
    #[test]
    fn a_new_tunnel_device_of_another_program_passes_only_in_default_mode() {
        for strict in MODES {
            script(async {
                let mut mac = Mac::in_mode(strict).await;
                mac.connect().await;
                let others = vec![UtunName::parse("utun3").unwrap()];
                mac.fake.model().others = others.clone();
                mac.look(|_| ()).await;
                assert_eq!(mac.fake.model().rules.as_ref().unwrap().others, if strict { vec![] } else { others });
                assert_eq!(mac.count(|call| matches!(call, SysCall::PfFlushStates)), 0);
            });
        }
    }

    #[test]
    fn after_a_wake_the_core_wakes_and_the_full_check_runs() {
        script(async {
            let mut mac = Mac::in_mode(false).await;
            mac.connect().await;
            mac.send(Event::Wake);
            mac.settle().await;
            assert_eq!(mac.core_calls(), [CoreCall::Act(Act::Wake)]);
            assert!(mac.fake.take_calls().contains(&SysCall::PfMainAnchor));
            // With the wish off, only the core.
            mac.run("disconnect").await;
            mac.forget();
            mac.send(Event::Wake);
            mac.settle().await;
            assert_eq!((mac.core_calls().len(), mac.fake.take_calls()), (1, vec![]));
        });
    }

    #[test]
    fn a_reader_that_ends_gets_a_new_device_and_a_device_that_fails_is_tried_at_each_tick() {
        for strict in MODES {
            script(async {
                let mut mac = Mac::in_mode(strict).await;
                mac.connect().await;
                let end = |mac: &Mac| {
                    mac.fake.model().reader = false;
                    mac.send(Event::ReaderEnded);
                };
                end(&mac);
                mac.settle().await;
                assert_eq!((mac.count(is_open), mac.words()), (1, (Phase::Connected, None, Lock::Ok)));
                assert_eq!(mac.fake.model().sender, Some(1));
                // An old event changes nothing.
                mac.send(Event::ReaderEnded);
                mac.settle().await;
                assert_eq!(mac.count(is_open), 1);

                mac.seconds(5).await;
                mac.fake.fail(is_open, 3);
                end(&mac);
                mac.settle().await;
                assert_eq!(mac.words(), (Phase::Connecting, Some(Code::SetupFailed), Lock::Ok));
                mac.seconds(10).await;
                assert_eq!((mac.state().problem, mac.fake.model().device.is_none()), (Some(Code::SetupFailed), true));
                assert_eq!(mac.fake.model().guard(), Guard::Closed, "the traffic waits");
                mac.seconds(5).await;
                assert_eq!((mac.words(), mac.fake.model().sender), ((Phase::Connected, None, Lock::Ok), Some(1)));
                // The core is connected all the time, so its wait does not matter.
                assert_eq!(mac.core_calls(), []);
            });
        }
    }

    /// Else a device that always gives an error would never let the loop rest, and its lines would push the first ones out of the log.
    #[test]
    fn a_second_end_of_the_reader_in_5_seconds_waits_for_the_tick() {
        for strict in MODES {
            script(async {
                let mut mac = Mac::in_mode(strict).await;
                mac.connect().await;
                let end = |mac: &Mac| {
                    mac.fake.model().reader = false;
                    mac.send(Event::ReaderEnded);
                };
                end(&mac);
                mac.settle().await;
                assert_eq!((mac.count(is_open), mac.words()), (1, (Phase::Connected, None, Lock::Ok)));
                mac.wait(Duration::from_millis(500)).await;
                end(&mac);
                mac.settle().await;
                assert_eq!((mac.count(is_open), mac.words()), (1, (Phase::Connecting, Some(Code::SetupFailed), Lock::Ok)));
                // The old device is still open, and its routes too.
                assert!(mac.fake.model().is_closed() && mac.fake.model().device.is_some());
                mac.wait(Duration::from_millis(3500)).await;
                assert_eq!(mac.count(is_open), 1);
                mac.seconds(1).await;
                assert_eq!((mac.count(is_open), mac.words()), (2, (Phase::Connected, None, Lock::Ok)));

                // Each new device ends at once, for one minute.
                mac.forget();
                for _ in 0..600 {
                    if mac.fake.model().reader {
                        end(&mac);
                    }
                    mac.wait(Duration::from_millis(100)).await;
                }
                let opened = mac.count(is_open);
                assert!((12..=24).contains(&opened), "{opened}: one at each tick, and one more at most");
                mac.seconds(5).await;
                assert_eq!((mac.words(), mac.wanted()), ((Phase::Connected, None, Lock::Ok), Some(false)));
            });
        }
    }

    /// Only one time, because each try of the core makes a tunnel at the API (DESIGN §5.3.5).
    #[test]
    fn after_a_refused_config_the_placeholder_opens_a_device_and_the_core_tries_again_one_time() {
        for strict in MODES {
            script(async {
                let mut mac = Mac::in_mode(strict).await;
                mac.look(|look| look.ours = true).await;
                mac.run("connect").await;
                mac.forget();
                mac.fake.fail(is_open, 2);
                assert_eq!(mac.config(placeholder(), 0).await, Err(()));
                assert_eq!(mac.state().problem, Some(Code::SetupFailed));
                mac.seconds(5).await;
                assert_eq!((mac.core_calls(), mac.fake.model().device.is_none()), (vec![], true));
                mac.seconds(5).await;
                assert_eq!((mac.core_calls(), mac.fake.model().device.is_some()), (vec![CoreCall::Act(Act::RetryNow)], true));
                mac.seconds(60).await;
                assert_eq!(mac.core_calls(), []);
                assert_eq!(mac.config(placeholder(), 0).await, Ok(()));
                assert_eq!(mac.state().problem, None);

                // The config of the tunnel fails: the first device holds the traffic, and the core keeps its own wait.
                mac.fake.fail(is_open, usize::MAX);
                assert_eq!(mac.config(real(1), 1).await, Err(()));
                mac.seconds(60).await;
                let (sender, device) = {
                    let model = mac.fake.model();
                    (model.sender, model.device.is_some())
                };
                assert_eq!((mac.core_calls(), sender, device), (vec![], None, true));
                // Also between two tries, when the placeholder is good.
                assert_eq!(mac.config(placeholder(), 0).await, Ok(()));
                mac.seconds(5).await;
                assert_eq!(mac.words(), (Phase::Connecting, Some(Code::SetupFailed), Lock::Ok));
                mac.fake.repair();
                assert_eq!(mac.config(real(1), 1).await, Ok(()));
                mac.change(|view| view.tunnel = connected()).await;
                assert_eq!(mac.words(), (Phase::Connected, None, Lock::Ok));
            });
        }
    }

    #[test]
    fn a_dns_service_that_is_not_the_primary_one_after_5_seconds_is_a_problem_and_is_written_again() {
        for strict in MODES {
            script(async {
                let mut mac = Mac::in_mode(strict).await;
                mac.connect().await;
                mac.look(|look| look.ours = false).await;
                mac.seconds(4).await;
                assert_eq!(mac.state().problem, None);
                mac.seconds(1).await;
                assert_eq!(mac.words(), (Phase::Connected, Some(Code::DnsFailed), Lock::Ok));
                mac.forget();
                mac.seconds(10).await;
                assert_eq!(mac.count(is_publish), 2);
                mac.look(|look| look.ours = true).await;
                assert_eq!(mac.state().problem, None);
                mac.forget();
                mac.seconds(60).await;
                assert_eq!(mac.count(is_publish), 0);
                // Without a DNS server of ours, nobody waits for it.
                mac.look(|look| look.ours = false).await;
                mac.ask(json!({"cmd": "set", "dns": {"mode": "system", "servers": [], "block": BlockLists::default()}})).await;
                mac.seconds(10).await;
                assert_eq!(mac.state().problem, None);
                // A write that fails is a problem at once, and the next tick tries again.
                mac.ask(json!({"cmd": "set", "dns": Dns::default()})).await;
                mac.look(|look| look.ours = true).await;
                mac.fake.model().dns = None;
                mac.fake.fail(is_publish, 1);
                mac.look(|_| ()).await;
                assert_eq!(mac.state().problem, Some(Code::DnsFailed));
                mac.seconds(5).await;
                assert_eq!(mac.state().problem, None);
            });
        }
    }

    #[test]
    fn another_vpn_is_a_problem_while_it_is_the_primary_one_and_the_wish_stays() {
        for strict in MODES {
            script(async {
                let mut mac = Mac::in_mode(strict).await;
                mac.connect().await;
                mac.look(|look| (look.ours, look.other_vpn) = (false, true)).await;
                assert_eq!(mac.words(), (Phase::Connected, Some(Code::OtherVpn), Lock::Ok));
                mac.seconds(60).await;
                assert_eq!((mac.state().problem, mac.wanted()), (Some(Code::OtherVpn), Some(false)));
                mac.look(|look| (look.ours, look.other_vpn) = (true, false)).await;
                assert_eq!(mac.words(), (Phase::Connected, None, Lock::Ok));
            });
        }
    }

    #[test]
    fn no_error_of_the_core_ends_the_wish_or_opens_the_lock() {
        for strict in MODES {
            script(async {
                let mac = Mac::in_mode(strict).await;
                mac.run("connect").await;
                for code in [Code::NoRelay, Code::AccountExpired, Code::TooOld, Code::NotLoggedIn, Code::Other] {
                    mac.change(|view| view.tunnel = connecting(Some(code))).await;
                    mac.seconds(60).await;
                    assert_eq!(mac.words(), (Phase::Connecting, Some(code), Lock::Ok));
                }
                // The core lost its account, for example with a damaged file.
                mac.change(|view| view.logged_in = false).await;
                mac.seconds(60).await;
                assert_eq!((mac.count(is_clear), mac.wanted(), mac.fake.model().guard()), (0, Some(false), Guard::Closed));
                assert_eq!(mac.run("connect").await, error(Code::NotLoggedIn));
                assert_eq!(mac.run("disconnect").await, DONE);
                mac.assert_open();
            });
        }
    }

    /// The daemon hears nothing of a closed connection (MT-44): the answers are gone, and nobody asks.
    #[test]
    fn a_client_that_is_gone_changes_nothing_in_each_phase() {
        for strict in MODES {
            script(async {
                let mut mac = Mac::in_mode(strict).await;
                let gone = |mac: &Mac, request: Value| drop(mac.request(request));
                gone(&mac, json!({"cmd": "hello"}));
                gone(&mac, json!({"cmd": "refresh", "what": "account"}));
                mac.seconds(120).await;
                assert_eq!((mac.wanted(), mac.words()), (None, (Phase::Off, None, Lock::Off)));
                gone(&mac, json!({"cmd": "connect"}));
                mac.seconds(120).await;
                assert_eq!((mac.wanted(), mac.words()), (Some(false), (Phase::Connecting, None, Lock::Ok)));
                mac.bring_up(1).await;
                gone(&mac, json!({"cmd": "traffic"}));
                mac.seconds(3600).await;
                assert_eq!((mac.wanted(), mac.words()), (Some(false), (Phase::Connected, None, Lock::Ok)));
                gone(&mac, json!({"cmd": "disconnect"}));
                mac.settle().await;
                mac.assert_open();
            });
        }
    }

    // ---- The start (DESIGN §5.2, §5.9, §6.2, §6.8). ----

    #[test]
    fn a_crash_keeps_the_lock_closed_and_the_tunnel_goes_to_the_same_place() {
        for strict in MODES {
            for lan in [false, true] {
                script(async {
                    let mut mac = Mac::new(Settings { strict, lan, ..Settings::default() }).await;
                    mac.ask(json!({"cmd": "connect", "exit": {"id": "exit-3"}})).await;
                    mac.bring_up(1).await;
                    mac.forget();
                    let mac = mac.crash().await;
                    let calls = mac.fake.take_calls();
                    let SysCall::PfLoad(rules) = &calls[0] else { panic!("{calls:?}") };
                    assert_eq!((rules.lan, rules.tunnel), (lan && !strict, None), "the old rule for a device is gone");
                    assert!(!calls.iter().any(is_clear));
                    let settings = mac.stored();
                    let target = CoreCall::Target(Some(args(Place::One("exit-3".into()), &settings)), Some(true));
                    assert_eq!(mac.core_calls()[..2], [CoreCall::Settings(settings), target]);
                    assert_eq!((mac.words(), mac.wanted()), ((Phase::Connecting, None, Lock::Ok), Some(false)));
                });
            }
        }
    }

    /// macOS can load `/etc/pf.conf` a short time after the start of the daemon (DESIGN §6.2).
    #[test]
    fn the_full_check_runs_5_seconds_after_the_start_and_then_each_minute() {
        script(async {
            let mut mac = Mac::in_mode(false).await;
            mac.connect().await;
            let mac = mac.crash().await;
            mac.forget();
            for (seconds, checks) in [(4, 0), (2, 1), (58, 1), (2, 2)] {
                mac.seconds(seconds).await;
                assert_eq!(mac.count(|call| matches!(call, SysCall::PfMainAnchor)), checks);
            }
        });
    }

    /// The wish of §5.9 for each line, after a crash and after a restart of the Mac.
    #[test]
    fn a_restart_ends_the_wish_unless_the_kill_switch_is_on() {
        for strict in MODES {
            for kill_switch in [false, true] {
                script(async {
                    let mut mac = Mac::new(Settings { strict, kill_switch, ..Settings::default() }).await;
                    mac.connect().await;
                    assert_eq!(mac.wanted(), Some(kill_switch));
                    let mut mac = mac.crash().await;
                    assert_eq!((mac.wanted(), mac.state().phase), (Some(kill_switch), Phase::Connecting));
                    mac.seconds(60).await;
                    mac.forget();
                    mac = mac.restart().await;
                    if kill_switch {
                        assert_eq!((mac.wanted(), mac.words()), (Some(true), (Phase::Connecting, None, Lock::Ok)));
                        assert_eq!(mac.run("disconnect").await, DONE);
                        mac.seconds(60).await;
                        mac.forget();
                        mac = mac.restart().await;
                    }
                    mac.assert_open();
                    assert!(!mac.core_calls().iter().any(|call| matches!(call, CoreCall::Target(_, Some(true)))));
                });
            }
        }
    }

    #[test]
    fn a_change_of_the_kill_switch_while_connected_decides_about_the_next_restart() {
        script(async {
            let mut mac = Mac::in_mode(false).await;
            // With the wish off, only the setting changes.
            assert_eq!(mac.ask(json!({"cmd": "set", "killSwitch": true})).await, DONE);
            assert_eq!(mac.wanted(), None);
            mac.ask(json!({"cmd": "set", "killSwitch": false})).await;
            mac.connect().await;
            assert_eq!(mac.ask(json!({"cmd": "set", "killSwitch": true})).await, DONE);
            assert_eq!((mac.wanted(), mac.fake.take_calls().iter().any(SysCall::is_pf)), (Some(true), false));
            let mac = mac.restart().await;
            assert_eq!((mac.wanted(), mac.words()), (Some(true), (Phase::Connecting, None, Lock::Ok)));
            assert_eq!(mac.ask(json!({"cmd": "set", "killSwitch": false})).await, DONE);
            assert_eq!(mac.wanted(), Some(false));
            mac.restart().await.assert_open();
        });
    }

    #[test]
    fn a_start_with_the_kill_switch_waits_for_no_network() {
        script(async {
            let mut mac = Mac::new(Settings { kill_switch: true, ..Settings::default() }).await;
            mac.connect().await;
            mac.look = Look::default();
            let mut mac = mac.restart().await;
            assert_eq!((mac.state().phase, mac.state().online, mac.fake.model().guard()), (Phase::Connecting, false, Guard::Closed));
            mac.look(|look| look.phys = Some(phys(1))).await;
            assert_eq!(mac.words(), (Phase::Connecting, None, Lock::Ok));
        });
    }

    #[test]
    fn the_wish_of_a_damaged_file_is_on_and_the_right_line_comes_after_the_lock() {
        script(async {
            for line in ["", "yes\n", "always\n"] {
                let mac = Mac::in_mode(false).await;
                fs::write(mac.temp.file("wanted"), line).unwrap();
                mac.forget();
                let mac = mac.crash().await;
                assert!(is_load(&mac.fake.take_calls()[0]));
                // The switch is off, so the difference lasts one restart at most.
                assert_eq!((mac.wanted(), mac.state().phase), (Some(false), Phase::Connecting), "{line:?}");
            }
        });
    }

    #[test]
    fn rules_that_are_left_at_a_start_without_a_wish_are_removed_or_shown() {
        script(async {
            let mut mac = Mac::in_mode(false).await;
            mac.connect().await;
            fs::remove_file(mac.temp.file("wanted")).unwrap();
            mac.fake.fail(is_clear, usize::MAX);
            let mac = mac.crash().await;
            assert_eq!(mac.words(), (Phase::Off, Some(Code::UnlockFailed), Lock::Off));
            mac.fake.repair();
            assert_eq!(mac.run("disconnect").await, DONE);
            mac.assert_open();
        });
    }

    /// DESIGN §5.2.1. Three short runs in one boot, a wrong state folder.
    #[test]
    fn recovery_mode_answers_four_commands_and_keeps_the_lock() {
        for strict in MODES {
            script(async {
                let mut mac = Mac::in_mode(strict).await;
                mac.connect().await;
                mac.crash().await.forget();
                let mac = Mac::in_mode(strict).await;
                mac.run("connect").await;
                let mac = mac.crash().await.crash().await;
                mac.forget();
                assert_eq!(mac.words(), (Phase::Connecting, Some(Code::ServiceFault), Lock::Ok));
                assert!(mac.state().account.is_none() && mac.state().target.is_none());

                let fixture: Value = serde_json::from_str(include_str!("../../fixtures/ipc.json")).unwrap();
                let mut commands = BTreeSet::new();
                for request in fixture["requests"].as_object().unwrap().values() {
                    let cmd = request["cmd"].as_str().unwrap();
                    commands.insert(cmd);
                    if !["hello", "log", "connect", "disconnect"].contains(&cmd) {
                        assert_eq!(mac.ask(request.clone()).await, error(Code::ServiceFault), "{cmd}");
                    }
                }
                assert_eq!(commands.len(), 16);
                let Reply::Hello { state, exits, relays, .. } = mac.run("hello").await else { panic!() };
                assert_eq!((state.phase, exits, relays), (Phase::Connecting, vec![], vec![]));
                let Reply::Log { text } = mac.ask(json!({"cmd": "log", "detailed": false})).await else { panic!() };
                assert!(text.contains("problem serviceFault\n"), "{text}");
                // No call went to a core, and the lock is still tested.
                assert_eq!(mac.core_calls(), []);
                mac.seconds(5).await;
                assert!(mac.count(is_probe) > 0 && mac.fake.model().is_closed());
                assert_eq!(mac.run("disconnect").await, DONE);
                mac.assert_open();
                assert_eq!(mac.state().problem, Some(Code::ServiceFault));
            });
        }
    }

    #[test]
    fn connect_in_recovery_mode_ends_the_process_and_the_next_start_has_a_core() {
        script(async {
            let mac = Mac::in_mode(false).await;
            mac.run("connect").await;
            let mac = mac.crash().await.crash().await;
            assert_eq!(mac.state().problem, Some(Code::ServiceFault));
            let reply = mac.request(json!({"cmd": "connect"}));
            mac.settle().await;
            assert_eq!((get(reply), mac.control.is_finished()), (Some(DONE), false), "the reply needs some time");
            mac.seconds(1).await;
            assert!(mac.control.is_finished() && !mac.temp.file("starts").exists());
            let mac = mac.crash().await;
            assert_eq!((mac.words(), mac.wanted()), ((Phase::Connecting, None, Lock::Ok), Some(false)));
        });
    }

    #[test]
    fn a_run_of_60_seconds_is_no_short_run() {
        script(async {
            let mut mac = Mac::in_mode(false).await;
            for _ in 0..4 {
                mac.seconds(59).await;
                assert!(mac.temp.file("starts").exists());
                mac.seconds(1).await;
                assert!(!mac.temp.file("starts").exists());
                mac = mac.crash().await;
            }
            assert_eq!(mac.state().problem, None);
        });
    }

    #[test]
    fn with_a_wrong_state_folder_disconnect_opens_the_lock_and_tells_that_the_wish_stays() {
        script(async {
            let mut mac = Mac::in_mode(false).await;
            mac.connect().await;
            // Not a folder.
            fs::remove_dir_all(mac.temp.state()).unwrap();
            fs::write(mac.temp.state(), "").unwrap();
            let mac = mac.crash().await;
            assert_eq!(mac.words(), (Phase::Connecting, Some(Code::ServiceFault), Lock::Ok));
            assert!(mac.state().settings.strict && !mac.fake.model().rules.as_ref().unwrap().lan, "the closed values");
            assert_eq!(mac.run("disconnect").await, error(Code::SaveFailed));
            assert!(mac.fake.model().rules.is_none());
            fs::remove_file(mac.temp.state()).unwrap();
        });
    }

    // ---- Settings and pins (DESIGN §7.4.4). ----

    #[test]
    fn a_set_stores_all_then_applies_all_and_the_target_comes_last() {
        for strict in MODES {
            script(async {
                let mut mac = Mac::in_mode(strict).await;
                mac.connect().await;
                let block = BlockLists { ads: true, ..BlockLists::default() };
                let dns = json!({"mode": "custom", "servers": ["9.9.9.9", "::ffff:149.112.112.112"], "block": block});
                let change = json!({"cmd": "set", "entry": {"id": "relay-1"}, "transport": "speed", "speedMtu": 1400, "padding": false,
                    "lan": false, "connectAtLaunch": true, "dns": dns, "sniHost": "cdn.example.org", "keyAge": 0});
                assert_eq!(mac.ask(change).await, DONE);
                let settings = mac.stored();
                assert_eq!((&settings, settings.speed_mtu, settings.connect_at_launch), (&mac.state().settings, 1400, true));
                let target = CoreCall::Target(Some(args(Place::City(city("SE", "got")), &settings)), None);
                assert_eq!(mac.core_calls(), [CoreCall::Settings(settings), target]);
                // The rules and the DNS servers change on the open device, and no state is flushed.
                let calls = mac.fake.take_calls();
                assert!(!calls.iter().any(|call| is_open(call) || matches!(call, SysCall::PfFlushStates)), "{calls:?}");
                {
                    let model = mac.fake.model();
                    let servers: Vec<IpAddr> = vec![[9, 9, 9, 9].into(), [149, 112, 112, 112].into()];
                    assert_eq!((&model.dns.as_ref().unwrap().1.dns, model.rules.as_ref().unwrap().lan), (&servers, false));
                }
                assert_eq!(mac.words(), (Phase::Connected, None, Lock::Ok));

                // The empty text is the default of the core.
                assert_eq!(mac.ask(json!({"cmd": "set", "sniHost": ""})).await, DONE);
                let calls = mac.core_calls();
                assert!(matches!(&calls[0], CoreCall::Settings(settings) if settings.sni_host.is_empty()), "{calls:?}");
            });
        }
    }

    #[test]
    fn a_set_that_is_refused_changes_nothing() {
        script(async {
            let mut mac = Mac::in_mode(false).await;
            mac.connect().await;
            let before = mac.state();
            // One bad value refuses all fields.
            for change in [json!({"keyAge": 7}), json!({"entry": {"id": "relay-9"}}), json!({"speedMtu": 9000})] {
                let mut request = change;
                (request["cmd"], request["lan"]) = ("set".into(), false.into());
                assert_eq!(mac.ask(request).await, error(Code::InvalidValue));
            }
            mac.permit_writes(false);
            assert_eq!(mac.ask(json!({"cmd": "set", "lan": false})).await, error(Code::SaveFailed));
            mac.permit_writes(true);
            assert_eq!((mac.state(), mac.stored()), (before.clone(), before.settings));
            assert_eq!((mac.core_calls(), mac.fake.take_calls()), (vec![], vec![]));
        });
    }

    /// The core decides if the tunnel obeys the new rules and stays (core patch P53). So the daemon does not touch the device, the
    /// rules of `pf` or the state, and it never changes the exit by itself.
    #[test]
    fn a_hosting_rule_is_stored_and_goes_to_the_core_and_the_last_company_of_a_hop_stays() {
        script(async {
            let mut mac = Mac::in_mode(false).await;
            mac.connect().await;
            let rules = |different: bool, entry: &[&str], exit: &[&str]| json!({"different": different, "excludedEntry": entry, "excludedExit": exit});
            let set = |rules: Value| json!({"cmd": "set", "hosting": rules});
            let good = rules(true, &["Test Hosting"], &["Test Hosting"]);
            assert_eq!(mac.ask(set(good.clone())).await, DONE);
            let settings = mac.stored();
            assert_eq!(serde_json::to_value(&settings.hosting).unwrap(), good);
            let target = CoreCall::Target(Some(args(Place::City(city("SE", "got")), &settings)), None);
            assert_eq!(mac.core_calls(), [CoreCall::Settings(settings.clone()), target]);
            assert!(!mac.fake.take_calls().iter().any(|call| is_open(call) || is_load(call)));
            assert_eq!((mac.words(), &mac.state().settings), ((Phase::Connected, None, Lock::Ok), &settings));

            for refused in [
                rules(true, &["Example Hosting"], &[]),
                rules(true, &[], &["Sample Hosting"]),
                rules(false, &[], &["Example Hosting", "Sample Hosting"]),
            ] {
                assert_eq!(mac.ask(set(refused)).await, error(Code::InvalidValue));
            }
            assert_eq!((mac.stored(), mac.core_calls()), (settings, vec![]));

            // New lists that leave no route stop neither another setting nor the way out.
            mac.core.borrow_mut().lists.0.iter_mut().for_each(|exit| exit.hosting = None);
            assert_eq!(mac.ask(json!({"cmd": "set", "keyAge": 1})).await, DONE);
            mac.core.borrow_mut().lists = Default::default();
            assert_eq!(mac.ask(set(rules(true, &[], &[]))).await, DONE, "a looser rule");
            assert_eq!(mac.ask(set(rules(true, &["Test Hosting"], &[]))).await, error(Code::InvalidValue), "no list");
            assert_eq!(mac.ask(set(rules(false, &[], &[]))).await, DONE);
            assert_eq!(mac.stored(), Settings { key_age: 1, ..Settings::default() });
        });
    }

    /// The next start reads the file, and the user got `saveFailed`.
    #[test]
    fn a_change_that_is_not_safe_on_the_disk_is_taken_back() {
        script(async {
            let mut mac = Mac::in_mode(false).await;
            mac.connect().await;
            let before = mac.stored();
            for request in [
                json!({"cmd": "set", "lan": false}),
                json!({"cmd": "set", "strict": true}),
                json!({"cmd": "set", "killSwitch": true}),
                json!({"cmd": "pin", "side": "entry", "place": {"id": "relay-1"}, "on": true}),
            ] {
                SYNC_FAILS.set(true);
                assert_eq!(mac.ask(request.clone()).await, error(Code::SaveFailed), "{request}");
                SYNC_FAILS.set(false);
                assert_eq!((mac.stored(), mac.state().settings), (before.clone(), before.clone()), "{request}");
                assert_eq!(mac.ask(request).await, DONE);
                assert_ne!(mac.stored(), before);
                mac.ask(json!({"cmd": "set", "lan": true, "strict": false, "killSwitch": false})).await;
            }
        });
    }

    #[test]
    fn a_fault_of_a_dns_route_after_a_set_is_repaired_at_the_next_tick() {
        script(async {
            let mut mac = Mac::in_mode(false).await;
            mac.connect().await;
            mac.fake.fail(|call| matches!(call, SysCall::RouteAdd(_)), 1);
            let dns = json!({"mode": "custom", "servers": ["9.9.9.9"], "block": BlockLists::default()});
            assert_eq!(mac.ask(json!({"cmd": "set", "dns": dns})).await, DONE);
            assert_eq!(mac.state().problem, Some(Code::SetupFailed));
            mac.seconds(5).await;
            assert_eq!(mac.words(), (Phase::Connected, None, Lock::Ok));
        });
    }

    #[test]
    fn the_detailed_log_exists_only_while_its_setting_is_on() {
        script(async {
            let mac = Mac::in_mode(false).await;
            let file = mac.temp.file("detailed.log");
            assert_eq!(mac.ask(json!({"cmd": "set", "detailedLog": true})).await, DONE);
            assert!(file.exists());
            assert_eq!(mac.ask(json!({"cmd": "set", "detailedLog": false})).await, DONE);
            assert!(!file.exists());
            mac.ask(json!({"cmd": "set", "detailedLog": true})).await;
            mac.request(json!({"cmd": "logout"}));
            mac.settle().await;
            mac.core.borrow_mut().view.logged_in = false;
            mac.finish(mac.started(any)[0], Ok(Outcome::Done)).await;
            assert!(!file.exists() && !mac.stored().detailed_log);
        });
    }

    /// Not a real address.
    const DETAIL: &str = "relay 198.51.100.7\n";

    fn details(on: bool) -> Value {
        json!({"cmd": "set", "detailedLog": on})
    }

    /// Puts a line into both logs, and gives the answer to `log` for this user.
    async fn read_logs(mac: &Mac, user: libc::uid_t) -> String {
        fs::write(mac.temp.file("ombrad.log"), "plain line\n").unwrap();
        fs::write(mac.temp.file("detailed.log"), DETAIL).unwrap();
        let Reply::Log { text } = mac.ask_as(user, json!({"cmd": "log", "detailed": true})).await else { panic!() };
        assert!(text.starts_with("ombrad ") && text.contains("plain line\n"), "{text}");
        text
    }

    async fn assert_reads(mac: &Mac, user: libc::uid_t) {
        let text = read_logs(mac, user).await;
        assert!(text.contains(DETAIL) && !text.contains(log::NOT_YOURS), "{user}: {text}");
    }

    /// The plain log and one line that tells the reason, so that the diagnostics can still be saved.
    async fn assert_does_not_read(mac: &Mac, user: libc::uid_t) {
        let text = read_logs(mac, user).await;
        assert!(text.ends_with(log::NOT_YOURS) && !text.contains(DETAIL), "{user}: {text}");
        let Reply::Log { text } = mac.ask_as(user, json!({"cmd": "log", "detailed": false})).await else { panic!() };
        assert!(!text.contains(log::NOT_YOURS), "nobody asked for it");
    }

    /// The detailed log has the places, relays and DNS servers of the user who logged in (N14, N15).
    #[test]
    fn another_user_gets_no_line_of_the_detailed_log_and_cannot_turn_it_on_or_off() {
        script(async {
            let mut mac = Mac::in_mode(false).await;
            mac.connect().await;
            let file = mac.temp.file("detailed.log");
            assert_eq!(mac.ask_as(OTHER_USER, details(true)).await, error(Code::Other));
            assert!(!file.exists() && !mac.stored().detailed_log);
            assert_eq!(mac.ask(details(true)).await, DONE);
            assert_does_not_read(&mac, OTHER_USER).await;
            assert_reads(&mac, USER).await;

            // The refusal changes no other field, and strict mode does not try its lock.
            mac.forget();
            let before = mac.stored();
            let all = json!({"cmd": "set", "detailedLog": false, "strict": true, "padding": false, "killSwitch": true});
            for request in [details(false), all] {
                assert_eq!(mac.ask_as(OTHER_USER, request).await, error(Code::Other));
            }
            assert_eq!((mac.core_calls(), mac.fake.take_calls()), (vec![], vec![]));
            assert_eq!((mac.stored(), mac.wanted(), &mac.state().settings), (before.clone(), Some(false), &before));
            assert!(before.detailed_log && file.exists());

            // All else works for this user, also with the value that the setting has.
            assert_eq!(mac.ask_as(OTHER_USER, json!({"cmd": "set", "detailedLog": true, "padding": false})).await, DONE);
            assert_eq!(mac.stored(), Settings { padding: false, ..before });
            assert_eq!(mac.ask(details(false)).await, DONE);
            assert!(!file.exists() && !mac.stored().detailed_log);
        });
    }

    /// The first install and the page Log In can need the detailed log. An account without an owner is as one of another user.
    #[test]
    fn without_a_login_each_user_can_use_the_detailed_log_and_then_only_the_user_who_logs_in() {
        script(async {
            let mac = logged_out().await;
            for user in [USER, OTHER_USER] {
                assert_eq!(mac.ask_as(user, details(true)).await, DONE);
                assert_reads(&mac, user).await;
                assert_eq!(mac.ask_as(user, details(false)).await, DONE);
            }
            assert_eq!(mac.ask_as(OTHER_USER, details(true)).await, DONE);
            mac.request(json!({"cmd": "login", "account": NUMBER}));
            mac.settle().await;
            mac.core.borrow_mut().view.logged_in = true;
            mac.finish(1, Ok(Outcome::Done)).await;
            assert_does_not_read(&mac, OTHER_USER).await;
            assert_eq!(mac.ask_as(OTHER_USER, details(false)).await, error(Code::Other));
            assert_reads(&mac, USER).await;

            fs::remove_file(mac.temp.file("login-user")).unwrap();
            let mac = new_start(mac).await;
            for user in [USER, OTHER_USER] {
                assert_does_not_read(&mac, user).await;
                assert_eq!(mac.ask_as(user, details(false)).await, error(Code::Other));
            }
        });
    }

    /// The core can lose its account without a log out, for example with a config that the start refused (N22). Then each user can
    /// read the detailed log again, so the lines of that account must be gone before.
    #[test]
    fn a_start_without_the_account_of_before_deletes_its_detailed_lines() {
        script(async {
            let mac = Mac::in_mode(false).await;
            assert_eq!(mac.ask(details(true)).await, DONE);
            fs::write(mac.temp.file("detailed.log"), DETAIL).unwrap();
            mac.core.borrow_mut().view.logged_in = false;
            let mac = mac.crash().await;
            assert!(!mac.temp.file("login-user").exists());
            let Reply::Log { text } = mac.ask_as(OTHER_USER, json!({"cmd": "log", "detailed": true})).await else { panic!() };
            assert!(!text.contains(DETAIL) && !text.contains(log::NOT_YOURS), "{text}");
            assert!(mac.stored().detailed_log && mac.temp.file("detailed.log").exists(), "the log goes on in a new file");

            // With an account, the lines stay over a start.
            let mac = Mac::in_mode(false).await;
            assert_eq!(mac.ask(details(true)).await, DONE);
            fs::write(mac.temp.file("detailed.log"), DETAIL).unwrap();
            let mac = mac.crash().await;
            assert_reads(&mac, USER).await;
        });
    }

    /// DESIGN §5.2.1: there is no core to ask for the account, so the file of its user decides.
    #[test]
    fn in_recovery_mode_the_stored_user_decides_who_reads_the_detailed_log() {
        script(async {
            let mac = Mac::in_mode(false).await;
            assert_eq!(mac.ask(details(true)).await, DONE);
            let mac = mac.crash().await.crash().await;
            assert_eq!(mac.state().problem, Some(Code::ServiceFault));
            assert_does_not_read(&mac, OTHER_USER).await;
            assert_reads(&mac, USER).await;

            fs::remove_file(mac.temp.file("login-user")).unwrap();
            let mac = mac.crash().await;
            assert_eq!(mac.state().problem, Some(Code::ServiceFault));
            assert_reads(&mac, OTHER_USER).await;
            assert_eq!(mac.ask(details(false)).await, error(Code::ServiceFault));
        });
    }

    #[test]
    fn an_exit_pin_is_a_city_and_an_entry_pin_is_one_relay_of_the_list() {
        script(async {
            let mac = Mac::in_mode(false).await;
            let pin = |side: &str, place: Value, on: bool| json!({"cmd": "pin", "side": side, "place": place, "on": on});
            let (got, par) = (json!({"country": "SE", "city": "got"}), json!({"country": "FR", "city": "par"}));
            assert_eq!(mac.ask(pin("exit", got.clone(), true)).await, DONE);
            assert_eq!(mac.ask(pin("exit", par.clone(), true)).await, error(Code::UnknownExit));
            // The service can remove a city that has a pin.
            assert_eq!(mac.ask(pin("exit", par, false)).await, DONE);
            assert_eq!(mac.core_calls(), [CoreCall::Pin(city("SE", "got"), true), CoreCall::Pin(city("FR", "par"), false)]);
            for (side, place) in
                [("exit", json!({"id": "exit-1"})), ("exit", json!({})), ("entry", got), ("entry", json!({"id": "relay-9"}))]
            {
                assert_eq!(mac.ask(pin(side, place, true)).await, error(Code::InvalidValue));
            }

            let relay = |n: u32| json!({"id": format!("relay-{n}")});
            assert_eq!(mac.ask(pin("entry", relay(2), true)).await, DONE);
            for _ in 0..2 {
                assert_eq!(mac.ask(pin("entry", relay(1), true)).await, DONE);
                assert_eq!(mac.ask(pin("entry", relay(2), true)).await, DONE);
            }
            assert_eq!(
                (mac.stored().pinned_relays, mac.state().settings.pinned_relays.len()),
                (vec!["relay-2".into(), "relay-1".into()], 2)
            );
            mac.core.borrow_mut().lists = Default::default();
            assert_eq!(mac.ask(pin("entry", relay(3), true)).await, error(Code::InvalidValue), "no list, no relay");
            assert_eq!(mac.ask(pin("entry", relay(2), false)).await, DONE);
            assert_eq!(mac.stored().pinned_relays, ["relay-1"]);
            assert_eq!(mac.core_calls(), [], "only the daemon has these pins");

            let one = lists().1.remove(0);
            mac.core.borrow_mut().lists.1 = (1..=70).map(|n| Relay { id: format!("relay-{n}"), ..one.clone() }).collect();
            for n in 2..=64 {
                assert_eq!(mac.ask(pin("entry", relay(n), true)).await, DONE);
            }
            assert_eq!(mac.ask(pin("entry", relay(65), true)).await, error(Code::InvalidValue));
            assert_eq!(mac.stored().pinned_relays.len(), 64);
        });
    }

    // ---- The account (DESIGN §5.10, §6.15, §6.16, §7.3). ----

    /// A Mac without an account.
    async fn logged_out() -> Mac {
        let mac = Mac::in_mode(false).await;
        fs::remove_file(mac.temp.file("login-user")).unwrap();
        mac.core.borrow_mut().view.logged_in = false;
        let mac = mac.crash().await;
        assert!(!mac.state().account.unwrap().logged_in);
        assert!(mac.started(any).is_empty(), "without an account nobody asks for it");
        mac.forget();
        mac
    }

    #[test]
    fn a_login_stores_its_user_pushes_the_settings_and_asks_for_the_account_and_the_lists() {
        script(async {
            let mac = logged_out().await;
            let reply = mac.request(json!({"cmd": "login", "account": NUMBER}));
            mac.settle().await;
            let calls = mac.core_calls();
            assert!(matches!(&calls[..], [CoreCall::Start(1, Call::Login(number))] if number.as_str() == NUMBER));
            // One request of this kind at a time.
            assert_eq!(mac.ask(json!({"cmd": "login", "account": NUMBER})).await, error(Code::Other));
            assert_eq!(mac.ask(json!({"cmd": "createAccount", "referral": false})).await, error(Code::Other));
            assert_eq!(mac.core_calls(), []);

            mac.core.borrow_mut().view.logged_in = true;
            mac.finish(1, Ok(Outcome::Done)).await;
            assert_eq!(get(reply), Some(DONE));
            let settings = Settings::default();
            let target = CoreCall::Target(Some(args(Place::Any, &settings)), Some(false));
            let asks = [CoreCall::Start(2, Call::Account), CoreCall::Start(3, Call::Lists)];
            assert_eq!(mac.core_calls(), [&[CoreCall::Settings(settings), target][..], &asks].concat());
            assert_eq!(fs::read_to_string(mac.temp.file("login-user")).unwrap(), "501\n");
            assert!(mac.state().account.unwrap().mine);
        });
    }

    #[test]
    fn an_error_of_a_login_also_pushes_the_settings_and_stores_no_user() {
        for (code, logged_in) in [(Code::InvalidAccount, false), (Code::ApiUnreachable, false), (Code::SaveFailed, true)] {
            script(async {
                let mac = logged_out().await;
                let reply = mac.request(json!({"cmd": "login", "account": NUMBER}));
                mac.settle().await;
                mac.core.borrow_mut().view.logged_in = logged_in;
                mac.finish(1, Err(code)).await;
                assert_eq!(get(reply), Some(error(code)));
                assert!(matches!(&mac.core_calls()[1..3], [CoreCall::Settings(_), CoreCall::Target(Some(_), Some(false))]));
                assert_eq!((mac.temp.file("login-user").exists(), mac.state().account.unwrap().mine), (logged_in, logged_in));
            });
        }
    }

    #[test]
    fn a_login_while_the_wish_is_on_keeps_the_lock_and_the_core_connects() {
        script(async {
            let mac = logged_out().await;
            mac.seconds(60).await;
            fs::write(mac.temp.file("wanted"), "always\n").unwrap();
            let mac = mac.crash().await;
            mac.change(|view| view.tunnel = connecting(Some(Code::NotLoggedIn))).await;
            assert_eq!(mac.words(), (Phase::Connecting, Some(Code::NotLoggedIn), Lock::Ok));
            mac.forget();
            mac.request(json!({"cmd": "login", "account": NUMBER}));
            mac.settle().await;
            mac.core.borrow_mut().view.logged_in = true;
            mac.finish(1, Ok(Outcome::Done)).await;
            assert!(matches!(&mac.core_calls()[2], CoreCall::Target(Some(_), Some(true))));
            assert_eq!((mac.count(is_clear), mac.fake.model().guard()), (0, Guard::Closed));
        });
    }

    /// `Control` never waits for the core (CI-5).
    #[test]
    fn a_login_that_never_ends_stops_no_other_command_and_ends_after_65_seconds() {
        script(async {
            let mac = logged_out().await;
            let reply = mac.request(json!({"cmd": "login", "account": NUMBER}));
            assert_eq!(mac.run("disconnect").await, DONE);
            assert!(matches!(mac.run("hello").await, Reply::Hello { .. }));
            mac.seconds(64).await;
            assert_eq!(mac.core_calls()[1..], [CoreCall::Target(None, Some(false))]);
            mac.seconds(1).await;
            assert_eq!(get(reply), Some(error(Code::Timeout)));
            assert_eq!(mac.core_calls()[0], CoreCall::Stop(1));
            // An answer that was in the queue already does not count, and a new try works.
            mac.finish(1, Ok(Outcome::Done)).await;
            assert_eq!(mac.core_calls(), []);
            // The core stored the account in the moment of the limit: the settings and the user come without a `Done`.
            mac.change(|view| view.logged_in = true).await;
            assert!(matches!(&mac.core_calls()[..2], [CoreCall::Settings(_), CoreCall::Target(Some(_), Some(false))]));
            assert!(mac.state().account.unwrap().mine);
        });
    }

    #[test]
    fn a_log_out_ends_a_login_and_is_possible_in_each_phase() {
        script(async {
            let mac = logged_out().await;
            let login = mac.request(json!({"cmd": "login", "account": NUMBER}));
            let logout = mac.request(json!({"cmd": "logout"}));
            mac.settle().await;
            let calls = mac.core_calls();
            assert_eq!(calls[1..], [CoreCall::Stop(1), CoreCall::Target(None, Some(false)), CoreCall::Start(2, Call::Logout)]);
            // The drop of the answer is `other`.
            assert!(get(login).is_none());
            assert_eq!(mac.run("logout").await, error(Code::Other), "one at a time");
            mac.finish(2, Ok(Outcome::Done)).await;
            assert_eq!(get(logout), Some(DONE));
        });
        for strict in MODES {
            script(async {
                let change = Settings { strict, lan: false, kill_switch: true, padding: false, key_age: 0, ..Settings::default() };
                let mut mac = Mac::new(change).await;
                mac.connect().await;
                let reply = mac.request(json!({"cmd": "logout"}));
                mac.settle().await;
                // The lock opens at once, and the answer comes at the end.
                mac.assert_open();
                assert!(get(reply).is_none());
                // Nothing turns the VPN on again in this time.
                assert_eq!(mac.run("connect").await, error(Code::Other));
            });
            script(async {
                let change = Settings { strict, lan: false, kill_switch: true, padding: false, key_age: 0, ..Settings::default() };
                let mac = Mac::new(change).await;
                let reply = mac.request(json!({"cmd": "logout"}));
                mac.settle().await;
                let id = mac.started(any)[0];
                mac.forget();
                mac.core.borrow_mut().view.logged_in = false;
                // Also after an error: the core has no account in memory, and a second log out tries the file again (CI-4).
                mac.finish(id, Err(Code::SaveFailed)).await;
                assert_eq!(get(reply), Some(error(Code::SaveFailed)));
                // Only the two protections stay (EX-125).
                let settings = Settings { strict, lan: false, ..Settings::default() };
                assert_eq!((mac.stored(), mac.state().settings), (settings.clone(), settings.clone()));
                let target = CoreCall::Target(Some(args(Place::Any, &settings)), Some(false));
                assert_eq!(mac.core_calls(), [CoreCall::Settings(settings), target]);
                assert_eq!((mac.temp.file("login-user").exists(), mac.state().account.unwrap().logged_in), (false, false));
                let again = mac.request(json!({"cmd": "logout"}));
                mac.settle().await;
                mac.finish(id + 1, Ok(Outcome::Done)).await;
                assert_eq!(get(again), Some(DONE));
            });
        }
    }

    #[test]
    fn a_file_that_stays_at_a_log_out_is_save_failed() {
        script(async {
            let mac = Mac::in_mode(false).await;
            let reply = mac.request(json!({"cmd": "logout"}));
            mac.settle().await;
            mac.permit_writes(false);
            mac.core.borrow_mut().view.logged_in = false;
            mac.finish(mac.started(any)[0], Ok(Outcome::Done)).await;
            mac.permit_writes(true);
            assert_eq!(get(reply), Some(error(Code::SaveFailed)));
            assert!(!mac.state().account.unwrap().mine);
        });
    }

    #[test]
    fn a_command_for_the_wrong_moment_gets_an_error_and_no_core_call() {
        script(async {
            // With an account (PI-9).
            let mac = Mac::in_mode(false).await;
            for request in
                [json!({"cmd": "login", "account": NUMBER}), json!({"cmd": "createAccount", "referral": true}), json!({"cmd": "trial"})]
            {
                assert_eq!(mac.ask(request).await, error(Code::Other));
            }
            assert_eq!(mac.core_calls(), []);
            // Without one.
            let mac = logged_out().await;
            let refresh = ["account", "lists"].map(|what| json!({"cmd": "refresh", "what": what}));
            let others = ["connect", "accountNumber", "deleteAccount", "rotateKey"].map(|cmd| json!({"cmd": cmd}));
            for request in refresh.into_iter().chain(others) {
                assert_eq!(mac.ask(request).await, error(Code::NotLoggedIn));
            }
            assert_eq!(mac.core_calls(), []);
        });
    }

    #[test]
    fn a_new_account_whose_file_failed_keeps_its_page_and_shows_its_number() {
        script(async {
            let mac = logged_out().await;
            let reply = mac.request(json!({"cmd": "createAccount", "referral": true}));
            mac.settle().await;
            assert_eq!(mac.core_calls(), [CoreCall::Start(1, Call::Create { referral: true })]);
            // A full disk: the core has the account only in memory, and so has the daemon its user.
            mac.permit_writes(false);
            (mac.core.borrow_mut().view.logged_in, mac.core.borrow_mut().view.new_account) = (true, true);
            mac.finish(1, Err(Code::SaveFailed)).await;
            assert_eq!(get(reply), Some(error(Code::SaveFailed)));
            let account = mac.state().account.unwrap();
            assert!(account.logged_in && account.new_account && account.mine);
            assert!(matches!(mac.run("accountNumber").await, Reply::Number { number } if number.as_str() == NUMBER));
            mac.permit_writes(true);

            // The account is asked each minute until the flow ends (EX-117).
            mac.forget();
            mac.seconds(180).await;
            assert_eq!(mac.started(is_account).len(), 3);
            assert_eq!(mac.run("endNewAccount").await, DONE);
            assert!(mac.core_calls().contains(&CoreCall::Act(Act::NewAccount(false))));
            mac.change(|view| view.new_account = false).await;
            mac.seconds(3600).await;
            assert_eq!(mac.started(is_account).len(), 1);
        });
    }

    #[test]
    fn only_the_user_who_logged_in_gets_the_number_or_deletes_the_account() {
        script(async {
            let mac = Mac::in_mode(false).await;
            for cmd in ["accountNumber", "deleteAccount"] {
                assert_eq!(mac.ask_as(OTHER_USER, json!({"cmd": cmd})).await, error(Code::Other));
            }
            assert_eq!(mac.core_calls(), []);
            assert!(!mac.state().account.unwrap().mine, "the user at the screen is another one");
            mac.run("hello").await;
            assert!(mac.state().account.unwrap().mine);
            assert!(matches!(mac.run("accountNumber").await, Reply::Number { number } if number.as_str() == NUMBER));
            // The other user can do all else.
            assert_eq!(mac.ask_as(OTHER_USER, json!({"cmd": "connect"})).await, DONE);
            assert_eq!(mac.ask_as(OTHER_USER, json!({"cmd": "disconnect"})).await, DONE);

            // Nobody is stored, or the file is damaged: nobody gets it.
            for text in [None, Some("+501\n")] {
                let mac = Mac::in_mode(false).await;
                match text {
                    Some(text) => fs::write(mac.temp.file("login-user"), text).unwrap(),
                    None => fs::remove_file(mac.temp.file("login-user")).unwrap(),
                }
                let mac = mac.crash().await;
                mac.forget();
                assert_eq!(mac.run("accountNumber").await, error(Code::Other));
                assert_eq!(mac.run("deleteAccount").await, error(Code::Other));
                assert_eq!(mac.core_calls(), []);
            }
        });
    }

    /// The two commands that give the core an account.
    fn logins() -> [Value; 2] {
        [json!({"cmd": "login", "account": NUMBER}), json!({"cmd": "createAccount", "referral": false})]
    }

    /// A new start that is not the third short one.
    async fn new_start(mac: Mac) -> Mac {
        mac.temp.open().unwrap().clear_starts().unwrap();
        mac.crash().await
    }

    /// Nobody gets the number and nobody can delete the account.
    async fn assert_no_owner(mac: &Mac) {
        for user in [USER, OTHER_USER] {
            for cmd in ["accountNumber", "deleteAccount"] {
                assert_eq!(mac.ask_as(user, json!({"cmd": cmd})).await, error(Code::Other), "{user} {cmd}");
            }
        }
    }

    /// The core stores the account and the daemon its user, so there are two writes. After a stop or an error between them, the account has
    /// no owner. It must never have the one before (AN-2).
    #[test]
    fn an_old_user_never_owns_the_account_of_a_new_login() {
        for login in logins() {
            script(async {
                // The core lost its account, and the file of its user is still there.
                let mac = logged_out().await;
                let file = mac.temp.file("login-user");
                fs::write(&file, "501\n").unwrap();
                let mac = new_start(mac).await;
                assert!(!file.exists(), "a start without an account deletes it");

                // The same, if that delete failed. The new user asks, and the daemon ends after the write of the core.
                fs::write(&file, "501\n").unwrap();
                let reply = mac.request_as(OTHER_USER, login.clone());
                mac.settle().await;
                assert!(!file.exists() && mac.started(any).len() == 1);
                mac.core.borrow_mut().view.logged_in = true;
                assert_no_owner(&mac).await;
                assert_eq!(get(reply), None);
                assert_no_owner(&new_start(mac).await).await;
            });
            script(async {
                // The core loses its account while the daemon runs, so the old user is also in memory.
                let mac = Mac::in_mode(false).await;
                mac.change(|view| view.logged_in = false).await;
                mac.request_as(OTHER_USER, login.clone());
                mac.settle().await;
                mac.core.borrow_mut().view.logged_in = true;
                assert_no_owner(&mac).await;
            });
            script(async {
                // The write of the new user fails.
                let mac = logged_out().await;
                fs::write(mac.temp.file("login-user"), "501\n").unwrap();
                let reply = mac.request_as(OTHER_USER, login.clone());
                mac.settle().await;
                mac.permit_writes(false);
                mac.core.borrow_mut().view.logged_in = true;
                mac.finish(1, Ok(Outcome::Done)).await;
                assert_eq!(get(reply), Some(error(Code::SaveFailed)));
                // Until the end of this process, the daemon knows the user (SE-16).
                assert!(matches!(mac.ask_as(OTHER_USER, json!({"cmd": "accountNumber"})).await, Reply::Number { .. }));
                assert_eq!(mac.run("accountNumber").await, error(Code::Other));
                mac.permit_writes(true);
                assert_no_owner(&new_start(mac).await).await;
            });
            script(async {
                // The old file cannot go away: then there is no login.
                let mac = logged_out().await;
                fs::write(mac.temp.file("login-user"), "501\n").unwrap();
                mac.permit_writes(false);
                assert_eq!(mac.ask_as(OTHER_USER, login).await, error(Code::SaveFailed));
                assert_eq!(mac.core_calls(), []);
                mac.permit_writes(true);
            });
        }
    }

    /// A login takes up to 65 s, and in this time another user can come to the screen. The account belongs to the user who sent the
    /// command, and not to the one of the last request (AN-5).
    #[test]
    fn a_change_of_the_user_during_a_login_does_not_change_the_owner() {
        for login in logins() {
            script(async {
                let mac = logged_out().await;
                let reply = mac.request(login);
                mac.settle().await;
                assert!(matches!(mac.ask_as(OTHER_USER, json!({"cmd": "hello"})).await, Reply::Hello { .. }));
                mac.core.borrow_mut().view.logged_in = true;
                mac.finish(1, Ok(Outcome::Done)).await;
                assert_eq!((get(reply), mac.state().account.unwrap().mine), (Some(DONE), false));
                assert_eq!(fs::read_to_string(mac.temp.file("login-user")).unwrap(), "501\n");
                let mac = new_start(mac).await;
                assert_eq!(mac.ask_as(OTHER_USER, json!({"cmd": "accountNumber"})).await, error(Code::Other));
                assert!(matches!(mac.run("accountNumber").await, Reply::Number { .. }));
            });
        }
    }

    /// The number is then still in `core/config.json`. The daemon must take a second log out, without an account in the core and also after
    /// a new start, when the account is back and belongs to nobody (AN-3, CI-4). `engine.rs` has the test of the file.
    #[test]
    fn after_a_log_out_that_failed_each_user_can_log_out_again_also_after_a_new_start() {
        script(async {
            let mac = Mac::in_mode(false).await;
            let log_out = async |mac: &Mac, user, saved: Result<Outcome, Code>| {
                mac.forget();
                let reply = mac.request_as(user, json!({"cmd": "logout"}));
                mac.settle().await;
                let ids = mac.started(|call| *call == Call::Logout);
                assert_eq!(ids.len(), 1);
                // Also after an error, the core has no account in memory.
                mac.core.borrow_mut().view.logged_in = false;
                mac.finish(ids[0], saved).await;
                assert_eq!(get(reply), Some(saved.map(|_| ()).into()));
                assert!(!mac.state().account.unwrap().logged_in && !mac.temp.file("login-user").exists());
            };
            for saved in [Err(Code::SaveFailed), Err(Code::SaveFailed), Ok(Outcome::Done)] {
                log_out(&mac, USER, saved).await;
            }

            let mac = Mac::in_mode(false).await;
            log_out(&mac, USER, Err(Code::SaveFailed)).await;
            // The core reads its old file again.
            mac.core.borrow_mut().view.logged_in = true;
            let mac = new_start(mac).await;
            assert!(mac.state().account.unwrap().logged_in);
            assert_no_owner(&mac).await;
            log_out(&mac, OTHER_USER, Ok(Outcome::Done)).await;
        });
    }

    #[test]
    fn a_delete_logs_out_only_after_the_service_agreed() {
        script(async {
            let mut mac = Mac::in_mode(false).await;
            mac.connect().await;
            let reply = mac.request(json!({"cmd": "deleteAccount"}));
            mac.settle().await;
            assert_eq!(mac.run("logout").await, error(Code::Other));
            let id = mac.started(any)[0];
            mac.finish(id, Err(Code::ApiUnreachable)).await;
            assert_eq!(get(reply), Some(error(Code::ApiUnreachable)));
            let state = mac.state();
            assert_eq!((state.phase, state.account.unwrap().mine, mac.wanted()), (Phase::Connected, true, Some(false)));

            mac.forget();
            let reply = mac.request(json!({"cmd": "deleteAccount"}));
            mac.settle().await;
            mac.finish(mac.started(any)[0], Ok(Outcome::Done)).await;
            mac.assert_open();
            assert_eq!(mac.core_calls().last(), Some(&CoreCall::Start(id + 2, Call::Logout)));
            mac.core.borrow_mut().view.logged_in = false;
            mac.finish(id + 2, Ok(Outcome::Done)).await;
            assert_eq!(get(reply), Some(DONE));
            assert!(!mac.temp.file("login-user").exists());
        });
    }

    #[test]
    fn the_account_is_asked_at_the_start_each_12_hours_at_its_end_and_one_time_when_it_expired() {
        const HOUR: u64 = 60 * 60;
        script(async {
            let mac = Mac::in_mode(false).await;
            // `new` forgot the calls of the start.
            let mac = mac.crash().await;
            assert_eq!((mac.started(is_account).len(), mac.started(is_lists).len()), (1, 0));
            mac.forget();
            mac.seconds(12 * HOUR - 10).await;
            assert!(mac.started(any).is_empty());
            mac.seconds(60).await;
            assert_eq!((mac.started(is_account).len(), mac.started(is_lists).len()), (1, 1));

            // The end of its time. The clock of the account is the one of the Mac, and it stands still in this test.
            let end = |seconds| Some(Account { until: Some(i64::try_from(unix_time() + seconds).unwrap()), ..Account::default() });
            mac.forget();
            mac.change(|view| view.account = end(HOUR)).await;
            mac.seconds(HOUR - 60).await;
            assert!(mac.started(any).is_empty());
            mac.seconds(120).await;
            assert_eq!(mac.started(is_account).len(), 1);
            // It ended during a sleep, when no timer runs: the wake finds it.
            mac.change(|view| view.account = end(6 * HOUR)).await;
            mac.forget();
            mac.core.borrow_mut().view.account = end(1);
            mac.send(Event::Wake);
            mac.seconds(3).await;
            assert_eq!(mac.started(is_account).len(), 1);
            mac.change(|view| view.account = None).await;

            // One time for one error, whatever changes in the core.
            mac.run("connect").await;
            mac.forget();
            for _ in 0..3 {
                mac.change(|view| view.tunnel = connecting(Some(Code::AccountExpired))).await;
            }
            assert_eq!(mac.started(is_account).len(), 1);
        });
    }

    /// At a boot the daemon starts before the network. The next question would come after 12 hours.
    #[test]
    fn an_account_that_could_not_be_asked_is_asked_again_with_the_next_network() {
        script(async {
            let mut mac = Mac::in_mode(false).await;
            mac.look = Look::default();
            let mut mac = mac.crash().await;
            let id = mac.started(is_account)[0];
            mac.finish(id, Err(Code::ApiUnreachable)).await;
            mac.forget();
            mac.seconds(3600).await;
            assert!(mac.started(any).is_empty());
            mac.look(|look| look.phys = Some(phys(1))).await;
            let ids = mac.started(is_account);
            assert_eq!(ids.len(), 1);
            mac.finish(ids[0], Ok(Outcome::Done)).await;
            mac.look(|look| look.phys = Some(phys(2))).await;
            assert_eq!(mac.started(is_account).len(), 1, "it is known now");
        });
    }

    #[test]
    fn a_refresh_a_trial_and_the_traffic_answer_with_their_own_values() {
        script(async {
            let mac = Mac::in_mode(false).await;
            let replies = ["account", "lists"].map(|what| mac.request(json!({"cmd": "refresh", "what": what})));
            mac.settle().await;
            assert_eq!(mac.core_calls(), [CoreCall::Start(2, Call::Account), CoreCall::Start(3, Call::Lists)]);
            mac.finish(3, Err(Code::RateLimited)).await;
            mac.finish(2, Ok(Outcome::Done)).await;
            assert_eq!(replies.map(get), [Some(DONE), Some(error(Code::RateLimited))]);
            assert_eq!(mac.run("rotateKey").await, DONE);
            assert_eq!(mac.core_calls(), [CoreCall::Act(Act::RotateKey)]);
            assert!(matches!(mac.run("traffic").await, Reply::Traffic(Traffic { ms: 7, latency_ms: Some(28), .. })));

            let mac = logged_out().await;
            for (result, expected) in
                [(Ok(Outcome::Trial(true)), Reply::Trial { available: true }), (Err(Code::TooOld), error(Code::TooOld))]
            {
                mac.forget();
                let reply = mac.request(json!({"cmd": "trial"}));
                mac.settle().await;
                mac.finish(mac.started(any)[0], result).await;
                assert_eq!(get(reply), Some(expected));
            }
        });
    }

    // ---- What the app and the log get. ----

    #[test]
    fn hello_works_without_lists_and_each_new_list_gives_its_own_push() {
        script(async {
            let mac = Mac::in_mode(false).await;
            mac.core.borrow_mut().lists = Default::default();
            mac.send(Event::ListsChanged);
            let Reply::Hello { ok, version, exits, relays, .. } = mac.run("hello").await else { panic!() };
            assert_eq!((ok, version.as_str(), exits.len(), relays.len()), (true, env!("CARGO_PKG_VERSION"), 0, 0));
            let pushed = |mac: &Mac| {
                let pushes = mem::take(&mut *mac.pushes.borrow_mut());
                pushes.iter().map(to_json).filter(|text| !text.starts_with(r#"{"state""#)).collect::<Vec<_>>()
            };
            assert_eq!(pushed(&mac), [r#"{"exits":[]}"#, r#"{"relays":[]}"#], "a log out empties both");
            let (exits, relays) = lists();
            mac.core.borrow_mut().lists.0 = exits.clone();
            mac.send(Event::ListsChanged);
            mac.settle().await;
            assert_eq!(pushed(&mac), [to_json(&Push::Exits { exits: exits.clone() })]);
            mac.core.borrow_mut().lists.1 = relays.clone();
            mac.send(Event::ListsChanged);
            mac.settle().await;
            assert_eq!(pushed(&mac), [to_json(&Push::Relays { relays: relays.clone() })]);
            let Reply::Hello { exits: all, relays: entries, .. } = mac.run("hello").await else { panic!() };
            assert_eq!((all, entries), (exits, relays));
        });
    }

    #[test]
    fn the_app_gets_a_state_only_after_a_change() {
        script(async {
            let mut mac = Mac::in_mode(false).await;
            mac.connect().await;
            mac.pushes.borrow_mut().clear();
            mac.look(|_| ()).await;
            mac.change(|_| ()).await;
            mac.seconds(300).await;
            assert_eq!(mac.pushes.borrow().len(), 0);
            mac.change(|view| view.pins = vec![city("SE", "got")]).await;
            assert_eq!((mac.pushes.borrow().len(), mac.state().pins.len()), (1, 1));
        });
    }

    #[test]
    fn the_text_of_the_log_starts_with_the_state_and_works_without_an_account() {
        script(async {
            let mac = logged_out().await;
            let Reply::Log { text } = mac.ask(json!({"cmd": "log", "detailed": true})).await else { panic!() };
            assert!(text.starts_with(&format!("ombrad {}\nphase off\nlock off\nproblem null\n", env!("CARGO_PKG_VERSION"))), "{text}");
        });
    }

    fn state_lines(lines: &[Line]) -> Vec<&str> {
        lines.iter().filter_map(|line| line.text.strip_prefix("state ")).collect()
    }

    #[test]
    fn each_change_of_phase_problem_or_lock_gives_one_line() {
        let ((), lines) = log_of(|| {
            script(async {
                let mut mac = Mac::in_mode(false).await;
                mac.connect().await;
                mac.seconds(60).await;
                mac.change(|view| view.tunnel = connecting(Some(Code::NoRelay))).await;
                mac.run("disconnect").await;
            });
        });
        assert_eq!(
            state_lines(&lines),
            [
                "phase=Off problem=None lock=Off",
                "phase=Connecting problem=None lock=Ok",
                "phase=Connected problem=None lock=Ok",
                "phase=Connecting problem=Some(NoRelay) lock=Ok",
                "phase=Off problem=None lock=Off",
            ]
        );
    }

    /// DESIGN §9.2: only the reply to `accountNumber` has it. The recorder shows each field of each event, also those that the log hides.
    #[test]
    fn the_account_number_is_in_no_push_no_other_reply_and_no_line_of_the_log() {
        let (texts, lines) = log_of(|| {
            script(async {
                let fixture: Value = serde_json::from_str(include_str!("../../fixtures/ipc.json")).unwrap();
                let mut texts = Vec::new();
                for mac in [Mac::in_mode(false).await, logged_out().await] {
                    for (name, request) in fixture["requests"].as_object().unwrap() {
                        let reply = mac.request(request.clone());
                        mac.settle().await;
                        for id in mac.started(any) {
                            mac.finish(id, Err(Code::ApiError)).await;
                        }
                        mac.core.borrow_mut().calls.clear();
                        if let Some(reply) = get(reply).filter(|_| name != "accountNumber") {
                            texts.push(to_json(&reply));
                        }
                    }
                    texts.extend(mac.pushes.borrow().iter().map(to_json));
                }
                texts
            })
        });
        assert!(texts.len() > 60);
        assert!(texts.iter().chain(lines.iter().map(|line| &line.text)).all(|text| !text.contains(&NUMBER[..10])));
    }

    #[test]
    fn the_dns_servers_of_a_config_follow_the_mode() {
        let config = real(1);
        let servers: Vec<IpAddr> = vec!["9.9.9.9".parse().unwrap(), "::ffff:149.112.112.112".parse().unwrap()];
        let of = |mode| tun_config(&config, &Dns { mode, servers: servers.clone(), block: BlockLists::default() });
        let own = of(DnsMode::Obscura);
        assert_eq!((own.v4, own.v6, own.v6_prefix, own.mtu, &own.dns), (config.ipv4, config.ipv6.ip(), 128, 1280, &config.dns));
        // A route to the mapped form does not exist.
        assert_eq!(of(DnsMode::Custom).dns, [IpAddr::from([9, 9, 9, 9]), [149, 112, 112, 112].into()]);
        assert_eq!(of(DnsMode::System), TunConfig { dns: Vec::new(), ..own });
        // The placeholder stays one in each mode.
        assert!(tun_config(&placeholder(), &Dns { mode: DnsMode::Custom, servers, block: BlockLists::default() }).is_placeholder());
        assert_eq!(tun_config(&placeholder(), &Dns::default()), TunConfig::placeholder());
    }

    /// It reads the live store and changes nothing. Another VPN can be on.
    #[test]
    fn the_look_at_this_mac_is_not_ours() {
        let look = look(&monitor::read(&crate::sys::cf::Store::open().unwrap()).unwrap());
        assert!(!look.ours && look.phys.is_none_or(|phys| phys.index > 0));
    }

    /// CI-5: the loop waits only for its queue, its timers and the last reply.
    #[test]
    fn the_loop_waits_for_nothing_else() {
        let source = include_str!("control.rs").split("#[cfg(test)]").next().unwrap();
        let waits: Vec<_> = source.lines().map(str::trim).filter(|line| !line.starts_with("//") && line.contains(".await")).collect();
        assert_eq!(waits, ["time::sleep(LAST_REPLY).await;"]);
        assert_eq!(source.matches("tokio::select!").count(), 1);
        assert!(!source.contains("block_on"));
    }

    /// `FilterState` with an absent value: no word "protected" (OR-10).
    #[test]
    fn a_kernel_value_that_is_absent_is_no_fault_but_the_old_flows_are_not_known() {
        script(async {
            let mut mac = Mac::in_mode(false).await;
            mac.fake.model().filter = Some(FilterState { nexus_flows: None, pf: Some(true), netagent_off: Some(true) });
            mac.connect().await;
            assert_eq!((mac.words(), mac.state().old_flows), ((Phase::Connected, None, Lock::Ok), true));
        });
    }
}
