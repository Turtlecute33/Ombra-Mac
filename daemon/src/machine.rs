//! Makes the system agree with `Want` (DESIGN §4.4, §5.3.5, §5.7.4 to §5.7.6). It is the only user of `System`, and it holds
//! the order of all steps. It runs on the main thread, writes no file and knows no core.
//!
//! In strict mode the lock is a condition: old rules that cannot be replaced refuse a new device, and only `unlock` opens the
//! lock. In default mode it is a help: no fault of `pf` stops the device, the routes or DNS, and rules that stop the VPN itself go
//! away.
//! In both modes `Sys::lock` is `Ok` only after a packet test that passed.

use crate::{
    protocol::Lock,
    sys::{Anchor, Counter, Destination, Error, Family, Probe, RuleSet, System, TunConfig, Tunnel, UtunName},
};
use std::{
    collections::BTreeMap,
    io,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    os::fd::OwnedFd,
    time::{Duration, Instant},
};

/// After three rounds of route repairs in this time, no repair for this time (DESIGN §5.5).
const REPAIR_TIME: Duration = Duration::from_secs(60);
const REPAIR_LIMIT: usize = 3;
/// Step 5 of the lock waits up to 1 s: ten times this.
const FILTER_WAIT: Duration = Duration::from_millis(100);
/// The Mac is online, and the self-test gives no result for this time: the lock counts as broken (DESIGN §5.7.5).
const TEST_LIMIT: Duration = Duration::from_secs(60);
/// The own packets that must all fail before the group rule counts as wrong (DESIGN §5.7.6).
const OWN_PACKETS: usize = 3;
/// The time of the five fast repairs of `Control` (DESIGN §4.4.1). After it, a fault of the lock is no short one (LO-2, LO-5).
pub const FAST_REPAIRS: Duration = Duration::from_millis(3800);
/// The packets out and the blocked answers that prove that `pf` lets no answer in (DESIGN §5.7.6).
const TUNNEL_PACKETS: u64 = 20;
/// The waits before the lock comes back without an event, after rules that stopped the VPN (DESIGN §5.7.6).
const RETRIES: [Duration; 3] = [Duration::from_secs(60), Duration::from_secs(5 * 60), Duration::from_secs(30 * 60)];

const STOPPED: Error = Error::new("the rules stop the VPN", 0);
const NO_RESULT: Error = Error::new("no test result for 60 s", 0);

/// What is wanted (DESIGN §4.4). `T` is the packet sender: the one of the core in the daemon, a number in the tests.
#[derive(Clone, Debug)]
pub struct Want<T> {
    /// The wish of the user, the file `wanted`.
    pub on: bool,
    /// Strict Leak Prevention: no part O or L, and `lan` has no effect.
    pub strict: bool,
    pub lan: bool,
    /// The last config of the core with its sender. `None` before the first one and after a disconnect.
    pub tunnel: Option<(TunConfig, T)>,
}

/// The data path, as `Machine` sees it. The owner is `bridge.rs`. It has no value of `sys`, so that `bridge.rs` can go to
/// another process later (DESIGN §5.1). It has at most one device, also while `Machine` replaces it.
pub trait Link {
    type Sender;

    /// True while the reader of the attached device runs: the input "the reader runs" of DESIGN §5.3.5. At the end of the
    /// reader, the owner tells `Control`, which calls `reconcile` with the same `Want`: this is then Replace (CI-3).
    fn alive(&self) -> bool;

    /// Starts the reader with this sender. `Machine` calls it as the last step of Replace, so the sender is always set last.
    /// `v4` and `v6` are for the source filter (DESIGN §5.4). After an `Err` no copy of the descriptor is left.
    fn attach(&mut self, device: OwnedFd, v4: Ipv4Addr, v6: Ipv6Addr, sender: &Self::Sender) -> io::Result<()>;

    /// Keep and DNS: the new sender. Hold and Replace: `None`, and all packets of the device are dropped.
    fn set_sender(&mut self, sender: Option<&Self::Sender>);

    /// Empties the sender, ends the reader and closes the descriptor. It returns only when no copy of the descriptor is
    /// open: before that, `System` does not remove the device. It works also without a device.
    fn detach(&mut self);
}

/// Why the system does not agree with `Want`. It is only one fault, the first of `Device`, `Lock`, `Dns`. So look at
/// `status()` after each call: it has all of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// `Sys::lock` is `Broken`, or `Sys::blocked` is true. At a `connect` in strict mode, `Control` then unlocks and replies
    /// `lockFailed`. In each other case it calls `check` after 0.1, 0.2, 0.5, 1 and 2 s. After that, `tick` is sufficient:
    /// it does the full lock again by itself. `check` and `tick` know the two cases with an own rule (DESIGN §4.4.1).
    Lock(Error),
    /// Rules are left after two tries: the problem `unlockFailed`.
    Unlock(Error),
    /// From `reconcile`: the config is not applied, and the reply to the core is `Err`. An old device stays open without a
    /// sender, so the traffic waits. `Control` calls `reconcile` again at the next tick. From `check` and `tick`: a route is
    /// not repaired, the device stays, and the next `tick` tries again.
    Device(Error),
    /// The DNS service is not published. The config counts as applied (N3), and the next `tick` tries again.
    Dns(Error),
}

/// What `view` needs to know about the system (DESIGN §4.4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sys {
    /// `Ok` only after a self-test that passed since the last full lock, the last removal and the last network change.
    pub lock: Lock,
    pub old_flows: bool,
    pub unlock_failed: bool,
    /// A device exists and its reader runs. Without it the phase is never `connected`.
    pub device: bool,
    /// The last config is not applied, or a route is not ours.
    pub setup_failed: bool,
    pub dns_failed: bool,
    /// Strict mode: the rules stop the VPN itself, and they stay (DESIGN §5.7.6). `lock` can be `Ok` at the same time.
    pub blocked: bool,
}

/// Test 2 of DESIGN §5.7.6 for the open device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answers {
    Unknown,
    /// `pf` let an answer in, so nobody looks again for this device.
    Accepted,
    /// `pf` blocked each answer.
    Refused,
}

/// The last result of each call, so that only a change gives a line (DESIGN §5.11). The address of a route is only a part of
/// the key: it never goes to the log.
#[derive(Default)]
struct Log(BTreeMap<(&'static str, Option<Destination>), Option<Error>>);

impl Log {
    /// The one way around each call of `System`, also if the result does not matter to the caller.
    fn seen<R>(&mut self, call: &'static str, result: Result<R, Error>) -> Result<R, Error> {
        self.seen_at(call, None, result)
    }

    fn seen_at<R>(&mut self, call: &'static str, to: Option<Destination>, result: Result<R, Error>) -> Result<R, Error> {
        let error = result.as_ref().err().copied();
        if self.0.insert((call, to), error) != Some(error) {
            match error {
                Some(Error { step, code }) => tracing::warn!(step, code, "failed"),
                None => tracing::info!(step = call, "works"),
            }
        }
        result
    }

    /// The same for a test with a packet. `names`: the test, and the text for no result.
    fn tested(&mut self, names: [&'static str; 2], result: Probe) -> Probe {
        let _ = self.seen(
            names[0],
            match result {
                Probe::Ok | Probe::NoAddress => Ok(()),
                Probe::Broken => Err(Error::new(names[0], 0)),
                Probe::NoResult => Err(Error::new(names[1], 0)),
            },
        );
        result
    }
}

pub struct Machine<S, L> {
    sys: S,
    link: L,
    log: Log,
    /// `None`: not known, at the start and after an unlock that failed. `Some(false)`: the anchor is empty. `Some(true)`: the
    /// lock is wanted. It does not tell that the lock works.
    locked: Option<bool>,
    /// The last wanted mode. `lan` is false in strict mode.
    strict: bool,
    lan: bool,
    /// Why the last full lock ran, while it is not good.
    reason: &'static str,
    /// The last `pf_load` worked, and nothing removed the rules after it.
    loaded: bool,
    /// The loads in a row that failed, and the time of the first one.
    failed_loads: usize,
    failing: Option<Instant>,
    /// Part U of the rules in the anchor, if this is certain. After an error of a load with another one, nobody knows it (LG-12).
    named: Option<Option<Tunnel>>,
    /// The last look at the anchor found no rule, and after it no load worked or came to its time limit.
    empty: bool,
    /// Default mode: rules that can stop the device are in the anchor, and they could not be removed.
    stuck: bool,
    /// Part O of the last load.
    others: Vec<UtunName>,
    /// States from before the lock can exist. It stays true until a flush behind closed rules worked.
    flush: bool,
    /// The main ruleset was not known to be good, so other rules can have made states. It stays true until a flush worked
    /// after a look that was good.
    foreign: bool,
    /// The first fault in the steps 1 to 5 of the lock. Without loaded rules there is always one.
    steps: Option<Error>,
    /// The last result for IPv4 and for IPv6. `NoResult`: there was none since the lock or the last network change.
    tests: [Probe; 2],
    /// The self-test ran and gave no result yet, since this moment.
    untested: Option<Instant>,
    /// It did so for `TEST_LIMIT`.
    late: bool,
    /// Since this moment, each self-test for IPv4 was broken, and no `tick` had a connected core.
    unproven: Option<Instant>,
    /// The last result of test 1 of DESIGN §5.7.6: `pf` does not know the daemon by its group.
    own_failed: bool,
    answers: Answers,
    /// When default mode removed rules that stop the VPN. `Some`: no rules are wanted until the next try.
    removed: Option<Instant>,
    /// The tries of `RETRIES` since the last event.
    tries: usize,
    /// The open device and its config. It exists longer than its reader.
    device: Option<(UtunName, TunConfig)>,
    /// The last `reconcile` could not apply its config.
    refused: bool,
    /// The last look at routes or DNS ended with this error, so the next tick looks again.
    routes: Option<Error>,
    dns: Option<Error>,
    interface: Option<u32>,
    old_flows: bool,
    unlock_failed: bool,
    /// The times of the last rounds of route repairs, at most `REPAIR_LIMIT`.
    repairs: Vec<Instant>,
    /// The counters of their last lines in the log.
    counters: Vec<Counter>,
}

impl<S: System, L: Link> Machine<S, L> {
    /// No call to the system. The state is "not known": the first `reconcile`, `lock` or `unlock` runs all its steps.
    pub fn new(sys: S, link: L) -> Self {
        Self {
            sys,
            link,
            log: Log::default(),
            locked: None,
            strict: false,
            lan: false,
            reason: "",
            loaded: false,
            failed_loads: 0,
            failing: None,
            named: None,
            empty: false,
            stuck: false,
            others: Vec::new(),
            flush: true,
            foreign: false,
            steps: None,
            tests: [Probe::NoResult; 2],
            untested: None,
            late: false,
            unproven: None,
            own_failed: false,
            answers: Answers::Unknown,
            removed: None,
            tries: 0,
            device: None,
            refused: false,
            routes: None,
            dns: None,
            interface: None,
            old_flows: false,
            unlock_failed: false,
            repairs: Vec::new(),
            counters: Vec::new(),
        }
    }

    /// Makes the system agree with `want`. A wish that is off is `unlock`, and does nothing if the Mac is already open. A
    /// second call with an equal `want` changes only the sender (Keep). It does the full lock if no rules are loaded, or if
    /// `strict` or `lan` changes. It goes on with the device also after a fault of the lock: a tunnel is better than no tunnel
    /// (DESIGN §4.4.1). Only `Fault::Device` tells that the config is not applied.
    pub fn reconcile(&mut self, want: &Want<L::Sender>) -> Result<(), Fault> {
        self.sys.pf_begin();
        if !want.on {
            return if self.locked == Some(false) { Ok(()) } else { self.unlock() };
        }
        // Rules that stopped the VPN come back by the rule of DESIGN §5.7.6, and not here.
        let other = (self.strict, self.lan) != (want.strict, want.lan && !want.strict);
        let full = other || !(self.loaded || self.removed.is_some());
        if full {
            let _ = self.lock(want.strict, want.lan);
        }
        let device = match &want.tunnel {
            Some((config, sender)) => self.apply(config, sender, full),
            None => {
                self.hold();
                Ok(())
            }
        };
        self.refused = device.is_err();
        device.map_err(Fault::Device).and(self.lock_result()).and(self.dns_result())
    }

    /// The full lock of DESIGN §5.7.4, with part U if a device is open. An error in one step does not skip the later steps.
    /// Only for a start of the daemon, a `connect` and a change of the mode: it also starts the tries of §5.7.6 again. For a
    /// repair, call `check`. In strict mode the lock is proven only with `Ok` here **and** `status().lock == Ok`: without a
    /// test result there is no fault. In default mode the result does not matter to a `connect`.
    pub fn lock(&mut self, strict: bool, lan: bool) -> Result<(), Fault> {
        self.sys.pf_begin();
        (self.strict, self.lan, self.tries) = (strict, lan && !strict, 0);
        self.full_lock("start, connect or mode");
        self.lock_result()
    }

    /// In place of `lock` at a start in default mode, if the run before could not remove rules that stopped the VPN (`is_stuck`):
    /// empties the anchor and loads no rules. Call it before the sandbox, where `pfctl` works for certain. The first `check` then does
    /// the full lock (DESIGN §5.2 step 4, LO-3).
    pub fn start_open(&mut self, lan: bool) -> Result<(), Fault> {
        self.sys.pf_begin();
        tracing::info!(reason = "the run before could not remove its rules", "start without rules");
        (self.strict, self.lan, self.locked) = (false, lan, Some(true));
        self.remove_rules();
        self.lock_result()
    }

    /// Default mode: `pfctl` loads nothing, the rules in the anchor can stop the device, and `pfctl` cannot remove them. Only a new
    /// start of the daemon can help, because it runs `pfctl` before the sandbox (DESIGN §5.7.6, LO-3).
    pub fn is_stuck(&self) -> bool {
        self.stuck
    }

    /// Opens the lock with all its steps, also after an error (DESIGN §5.7.4). Only for a wish that is off.
    pub fn unlock(&mut self) -> Result<(), Fault> {
        self.sys.pf_begin();
        tracing::info!(reason = "the wish is off", "unlock");
        self.link.detach();
        // An error does not matter: the end of the session removes the keys (MT-13).
        let _ = self.log.seen("dns_withdraw", self.sys.dns_withdraw());
        self.sys.utun_close();
        let result = self.clear().or_else(|_| self.clear());
        self.locked = result.is_ok().then_some(false);
        self.unlock_failed = result.is_err();
        (self.failed_loads, self.failing, self.named, self.stuck) = (0, None, None, false);
        // The next lock starts from the phase `off`, so it flushes the states.
        (self.loaded, self.flush, self.steps, self.removed, self.tries) = (false, true, None, None, 0);
        (self.own_failed, self.answers, self.old_flows) = (false, Answers::Unknown, false);
        (self.device, self.refused, self.routes, self.dns) = (None, false, None, None);
        self.forget_tests();
        result.map_err(Fault::Unlock)
    }

    /// The look each 5 s while the wish is on. `connected`: the core says so. After a fault, a wrong kernel value or a failed
    /// self-test it does the full lock at once. It repairs routes and DNS only if the last look at them failed. IPv4 is
    /// sufficient for the test: `pf` is on or off for both families, and `monitor::choose` takes no network without IPv4.
    /// Before the first lock and after an unlock, this and `check` do nothing.
    pub fn tick(&mut self, connected: bool) -> Result<(), Fault> {
        if self.locked != Some(true) {
            return Ok(());
        }
        self.sys.pf_begin();
        let filter = self.filter_is_good();
        if let Some(at) = self.removed {
            let gone = self.sys.now().saturating_duration_since(at);
            if RETRIES.get(self.tries).is_some_and(|wait| gone >= *wait) {
                self.tries += 1;
                self.full_lock("a new try of rules that stopped the VPN");
            }
        } else if !self.repair() {
            if filter {
                self.self_test(&[Family::V4]);
                self.repair();
            } else {
                self.full_lock("filter state");
            }
        }
        if connected {
            self.unproven = None;
            self.test_answers();
        } else {
            self.test_without_proof();
        }
        if self.routes.is_some() {
            self.check_routes();
        }
        if self.dns.is_some() {
            let _ = self.check_dns();
        }
        self.result()
    }

    /// The full check of DESIGN §5.7.5: 5 s after the start, after a wake, after a network change, each 60 s, at a `connect`
    /// while the wish is on, and for the fast repairs of the lock. It repairs the lock, the routes and DNS.
    pub fn check(&mut self) -> Result<(), Fault> {
        if self.locked != Some(true) {
            return Ok(());
        }
        self.sys.pf_begin();
        if self.removed.is_none() {
            if !self.repair() {
                self.enforce(Ok(()));
            }
            self.log_counters();
        }
        // No notification is certain to come (LO-12).
        self.load_others();
        self.check_routes();
        let _ = self.check_dns();
        self.result()
    }

    /// Only our DNS keys, after each store notification (DESIGN §5.6, MT-43). It starts no process.
    pub fn check_dns(&mut self) -> Result<(), Fault> {
        match &self.device {
            Some((_, config)) if self.log.seen("dns_intact", self.sys.dns_intact(config)) != Ok(true) => self.publish_dns(),
            _ => {
                self.dns = None;
                Ok(())
            }
        }
    }

    /// Writes our DNS keys again, also if they are intact. `Control` calls it at a tick while the keys are there and our
    /// service is not the primary one (DESIGN §5.6). Without a device it does nothing.
    pub fn publish_dns(&mut self) -> Result<(), Fault> {
        if let Some((_, config)) = &self.device {
            self.dns = self.log.seen("dns_publish", self.sys.dns_publish(config)).err();
        }
        self.dns_result()
    }

    /// Part O of the rules, after each store notification: loads the rules again if another `utun` came or went (DESIGN
    /// §5.7.3). There is no flush, because part O has no states.
    pub fn check_others(&mut self) -> Result<(), Fault> {
        self.sys.pf_begin();
        self.load_others();
        self.lock_result()
    }

    fn load_others(&mut self) {
        if self.loaded && !self.strict && self.sys.other_tunnels() != self.others {
            let _ = self.reload();
        }
    }

    /// The index of the physical interface, for the tests. `None`: no network. Call it at each network change, also if the
    /// index is the same, and then `check`. The results of the network before do not count any more, and rules that stopped
    /// the VPN there come back in this `check`.
    pub fn set_interface(&mut self, index: Option<u32>) {
        (self.interface, self.own_failed, self.removed, self.tries) = (index, false, None, 0);
        self.forget_tests();
    }

    pub fn status(&self) -> Sys {
        let lock = if self.broken().is_some() {
            Lock::Broken
        } else if self.tests.contains(&Probe::Ok) {
            Lock::Ok
        } else {
            Lock::Off
        };
        Sys {
            lock,
            old_flows: self.old_flows,
            unlock_failed: self.unlock_failed,
            device: self.device.is_some() && self.link.alive(),
            setup_failed: self.refused || self.routes.is_some(),
            dns_failed: self.dns.is_some(),
            blocked: self.is_blocked(),
        }
    }

    /// Why `lock` in the state is `broken` (DESIGN §5.7.5).
    fn broken(&self) -> Option<Error> {
        let test = self.tests.contains(&Probe::Broken).then_some(Error::new("self-test", 0));
        self.steps.or(test).or(self.late.then_some(NO_RESULT))
    }

    fn is_blocked(&self) -> bool {
        self.strict && (self.own_failed || self.answers == Answers::Refused)
    }

    fn lock_result(&self) -> Result<(), Fault> {
        self.broken().or(self.is_blocked().then_some(STOPPED)).map_or(Ok(()), |error| Err(Fault::Lock(error)))
    }

    fn dns_result(&self) -> Result<(), Fault> {
        self.dns.map_or(Ok(()), |error| Err(Fault::Dns(error)))
    }

    fn result(&self) -> Result<(), Fault> {
        self.routes.map_or(Ok(()), |error| Err(Fault::Device(error))).and(self.lock_result()).and(self.dns_result())
    }

    fn forget_tests(&mut self) {
        (self.tests, self.untested, self.late, self.unproven) = ([Probe::NoResult; 2], None, false, None);
    }

    /// The full lock, if the last one or the last self-test failed. False: there is no such fault.
    fn repair(&mut self) -> bool {
        let reason = if self.steps.is_some() { "repair" } else { "self-test" };
        let broken = self.steps.is_some() || self.tests.contains(&Probe::Broken);
        if broken {
            self.full_lock(reason);
        }
        broken
    }

    fn full_lock(&mut self, reason: &'static str) {
        // A lock that does not work comes back each 5 s, and this must not fill the log.
        if self.reason != reason {
            tracing::info!(reason, strict = self.strict, lan = self.lan, "lock");
        }
        (self.reason, self.locked, self.removed, self.unlock_failed) = (reason, Some(true), None, false);
        // A good result is from before this lock. A bad one stays until a new result.
        self.tests = self.tests.map(|test| if test == Probe::Ok { Probe::NoResult } else { test });
        // If another program emptied our anchor, the rules after it can have made states (LG-4).
        if !self.flush {
            match self.is_empty() {
                Ok(empty) => self.flush = empty,
                Err(_) => self.foreign = true,
            }
        }
        let loaded = self.load();
        self.enforce(loaded);
        if self.lock_result().is_ok() {
            self.reason = "";
        }
    }

    /// Step 1 of the lock, with part U if a device is open. Rules without this device stop the VPN for as long as `pfctl` loads
    /// nothing. So default mode removes them after the time of the five fast repairs, and goes on with routes only (E4). Rules that
    /// have this device for certain stay: they only miss the device of another program, or have an old `lan` (DESIGN §5.7.6, LO-2).
    fn load(&mut self) -> Result<(), Error> {
        self.others = if self.strict { Vec::new() } else { self.sys.other_tunnels() };
        let tunnel = self.device.as_ref().map(|(name, config)| Tunnel { name: *name, v4: config.v4, v6: config.v6 });
        let rules = RuleSet { tunnel, others: self.others.clone(), lan: self.lan };
        let result = self.log.seen("pf_load", self.sys.pf_load(&rules));
        self.loaded = result.is_ok();
        self.empty &= result.is_err_and(|error| error.code != libc::ETIMEDOUT);
        if self.loaded {
            (self.failed_loads, self.failing, self.named, self.stuck) = (0, None, Some(tunnel), false);
            return result;
        }
        self.failed_loads += 1;
        // After an error, the old or the new rules are there.
        self.named = self.named.filter(|named| *named == tunnel);
        let now = self.sys.now();
        let is_long = now.saturating_duration_since(*self.failing.get_or_insert(now)) >= FAST_REPAIRS;
        let must_go = is_long && !self.strict && tunnel.is_some() && self.named.is_none();
        self.stuck = must_go && self.clear().or_else(|_| self.clear()).is_err() && !self.empty;
        result
    }

    /// Step 1 alone, for a change of the devices. Nothing if default mode wants no rules. Only strict mode gives an error: in
    /// default mode it is a fault of the lock and does not stop the device.
    fn reload(&mut self) -> Result<(), Error> {
        if self.removed.is_some() {
            return Ok(());
        }
        let result = self.load();
        self.steps = result.err().or(self.steps);
        if self.strict { result } else { Ok(()) }
    }

    /// The same for Replace. Strict mode refuses the device only if rules that can stop it may be in the anchor. With an empty one, for
    /// example at a boot, a tunnel is better than no tunnel (DESIGN §4.4.1, LO-1).
    fn reload_or_refuse(&mut self) -> Result<(), Error> {
        self.reload().or_else(|error| if self.is_empty() == Ok(true) { Ok(()) } else { Err(error) })
    }

    fn is_empty(&mut self) -> Result<bool, Error> {
        let result = self.log.seen("pf_empty", self.sys.pf_empty());
        self.empty = result.unwrap_or(self.empty);
        result
    }

    /// Steps 2 to 6 of the lock, with the result of step 1. Each step runs, and the first error is the one of the state.
    fn enforce(&mut self, loaded: Result<(), Error>) {
        let enabled = self.log.seen("pf_enable", self.sys.pf_enable());
        // In front of rules that did not load it has no use, and it cuts the states of other programs. So only the first try has all steps
        // (LK-3, LO-11).
        let flushed = if self.flush && self.failed_loads < 2 { self.flush_states() } else { Ok(()) };
        let mut rules = loaded.and(enabled).and(flushed).and(self.check_main());
        if rules.is_ok() && self.foreign {
            rules = self.flush_states();
            self.foreign = rules.is_err();
        }
        // After another fault, a wait of 1 s at each repair has no use. The look is for the old flows.
        self.steps = match rules {
            Ok(()) => self.wait_for_filter().err(),
            Err(error) => {
                self.filter_is_good();
                Some(error)
            }
        };
        let proof = self.self_test(&[Family::V4, Family::V6]);
        // A flush in front of open rules does not count: new states can come after it. A fault of another step does not repeat
        // the flush, because each flush cuts the flows in the tunnel (LG-3).
        self.flush &= loaded.and(flushed).is_err() || (enabled.is_err() && !proof);
        self.test_own_packets();
    }

    fn flush_states(&mut self) -> Result<(), Error> {
        self.log.seen("pf_flush_states", self.sys.pf_flush_states())
    }

    /// Step 4: our anchor call is first in the main ruleset, and no translation rule goes around it (LO-10). The other ruleset can have
    /// made states until the look that shows a good one. `enforce` then flushes one time.
    fn check_main(&mut self) -> Result<(), Error> {
        let anchor = self.log.seen("pf_main_anchor", self.sys.pf_main_anchor());
        self.foreign |= anchor != Ok(Anchor::First);
        if anchor? != Anchor::First {
            let reloaded = self.log.seen("pf_reload_main", self.sys.pf_reload_main());
            let anchor = self.log.seen("pf_main_anchor", self.sys.pf_main_anchor());
            reloaded?;
            if anchor? != Anchor::First {
                return self.log.seen("main ruleset", Err(Error::new("another main ruleset", 0)));
            }
        }
        self.log.seen("main ruleset", Ok(()))?;
        // It is a rule of the user, so a reload of `/etc/pf.conf` does not help. Its states end with it, as those of another ruleset.
        let bypass = self.log.seen("pf_has_bypass", self.sys.pf_has_bypass());
        self.foreign |= bypass != Ok(false);
        let result = if bypass? { Err(Error::new("a translation rule goes around the lock", 0)) } else { Ok(()) };
        self.log.seen("translation rules", result)
    }

    /// Step 5: the kernel gives no new user-space flows while it sees our rules (MT-18).
    fn wait_for_filter(&mut self) -> Result<(), Error> {
        let mut waits = 10;
        while !self.filter_is_good() {
            if waits == 0 {
                return self.log.seen("wait for the filter", Err(Error::new("filter state", 0)));
            }
            waits -= 1;
            self.sys.sleep(FILTER_WAIT);
        }
        self.log.seen("wait for the filter", Ok(()))
    }

    fn filter_is_good(&mut self) -> bool {
        let state = self.sys.filter_state();
        let known = state.pf.is_some() && state.netagent_off.is_some() && state.nexus_flows.is_some();
        // An absent value is no fault of the lock, but nobody then knows the old flows (OR-10).
        let _ = self.log.seen("filter_state", if known { Ok(()) } else { Err(Error::new("a sysctl is absent", 0)) });
        self.old_flows = state.old_flows();
        state.is_good()
    }

    /// Step 6. Each family has its own result, and "no result" keeps the last one (DESIGN §5.7.5). True: this call saw that
    /// `pf` blocks a packet, and no family is broken.
    fn self_test(&mut self, families: &[Family]) -> bool {
        const NAMES: [[&str; 2]; 2] =
            [["self-test of IPv4", "self-test of IPv4, no result"], ["self-test of IPv6", "self-test of IPv6, no result"]];
        let Some(interface) = self.interface else { return false };
        let mut proof = false;
        for family in families {
            let place = *family as usize;
            let result = self.log.tested(NAMES[place], self.sys.probe(*family, interface));
            proof |= result == Probe::Ok;
            if *family == Family::V4 {
                self.unproven = (result == Probe::Broken).then(|| self.unproven.unwrap_or_else(|| self.sys.now()));
            }
            if result != Probe::NoResult {
                self.tests[place] = result;
            }
        }
        // A test that never gives a result proves nothing (SE-11).
        if self.tests.contains(&Probe::Ok) || self.tests.contains(&Probe::Broken) {
            (self.untested, self.late) = (None, false);
        } else {
            let now = self.sys.now();
            if now.saturating_duration_since(*self.untested.get_or_insert(now)) >= TEST_LIMIT && !self.late {
                self.late = true;
                tracing::warn!(step = NO_RESULT.step, code = NO_RESULT.code, "failed");
            }
        }
        proof && !self.tests.contains(&Probe::Broken)
    }

    /// Test 1 of DESIGN §5.7.6. It needs a self-test that passed: without it, a packet that is not counted tells nothing about
    /// the group. The last self-test shows that `pf` was still there.
    fn test_own_packets(&mut self) {
        const NAMES: [&str; 2] = ["probe_own", "probe_own, no result"];
        let Some(interface) = self.interface.filter(|_| self.tests[0] == Probe::Ok) else { return };
        let mut result = Probe::Broken;
        for _ in 0..OWN_PACKETS {
            result = self.log.tested(NAMES, self.sys.probe_own(interface));
            if result != Probe::Broken {
                break;
            }
        }
        if result == Probe::Ok {
            self.own_failed = false;
        } else if result == Probe::Broken && self.self_test(&[Family::V4]) {
            let known = std::mem::replace(&mut self.own_failed, true);
            self.vpn_is_stopped("own packets", known);
        }
    }

    /// Test 2 of DESIGN §5.7.6. Only packets that did arrive and that `pf` refused are a proof: a tunnel without answers is
    /// none (SE-1).
    fn test_answers(&mut self) {
        if !self.loaded || self.device.is_none() || self.answers == Answers::Accepted {
            return;
        }
        let Ok(counters) = self.log.seen("pf_counters", self.sys.pf_counters()) else { return };
        let packets = |label| counters.iter().find(|counter| counter.label == label).map_or((0, 0), |c| (c.packets_in, c.packets_out));
        let ((accepted, sent), (refused, _)) = (packets("ombra-tun"), packets("ombra-tun-in"));
        if accepted > 0 {
            self.answers = Answers::Accepted;
        } else if refused >= TUNNEL_PACKETS && sent >= TUNNEL_PACKETS {
            let known = std::mem::replace(&mut self.answers, Answers::Refused) == Answers::Refused;
            self.vpn_is_stopped("answers in the tunnel", known);
        }
    }

    /// Without a self-test that passes, the own packets cannot be tested. So if the core also has no tunnel for the time of the fast
    /// repairs, default mode takes the rules as the reason (DESIGN §5.7.6, LO-5). No network can cause this: a packet without a route
    /// gives no result, and `Broken` comes only from `pf` or `pfctl` of this Mac. Without a device there is no VPN to stop, and in an
    /// empty anchor no rule that stops it.
    fn test_without_proof(&mut self) {
        let now = self.sys.now();
        let is_long = self.unproven.is_some_and(|since| now.saturating_duration_since(since) >= FAST_REPAIRS);
        if is_long && !self.strict && self.device.is_some() && !self.empty {
            self.vpn_is_stopped("self-test", false);
        }
    }

    /// A counter of `pf` proved that our rules stop the VPN itself. Strict mode keeps them. Default mode goes on with routes
    /// only, and the lock comes back later. `known`: the last look found the same.
    fn vpn_is_stopped(&mut self, step: &'static str, known: bool) {
        if !(self.strict && known) {
            tracing::warn!(step, code = 0, strict = self.strict, "the rules stop the VPN");
        }
        if !self.strict {
            self.remove_rules();
        }
    }

    /// Default mode: no rules until the next try of DESIGN §5.7.6.
    fn remove_rules(&mut self) {
        let cleared = self.clear().or_else(|_| self.clear());
        // The next full lock finds the empty anchor, and so it flushes the states of the open time.
        (self.loaded, self.answers) = (false, Answers::Unknown);
        self.forget_tests();
        // If rules are left, the next tick starts again with a full lock.
        self.steps = Some(cleared.err().unwrap_or(STOPPED));
        self.removed = cleared.is_ok().then(|| self.sys.now());
    }

    /// Each counter with two times the packets of its last line, or with less, after a load of the rules (DESIGN §5.11). A line
    /// for each change would fill the log in half a day, and the first lines of a fault would be lost.
    fn log_counters(&mut self) {
        if !self.loaded {
            return;
        }
        let Ok(counters) = self.log.seen("pf_counters", self.sys.pf_counters()) else { return };
        let changed = |new: u64, old: u64| new < old || new > old && new / 2 >= old;
        for counter in counters {
            let Counter { label, packets_in, packets_out } = counter;
            let place = self.counters.iter().position(|last| last.label == label);
            let last = place.map_or(Counter { label, packets_in: 0, packets_out: 0 }, |place| self.counters.swap_remove(place));
            let much = changed(packets_in, last.packets_in) || changed(packets_out, last.packets_out);
            if much && (packets_in, packets_out) != (0, 0) {
                tracing::info!(label, packets_in, packets_out, "counter");
            }
            self.counters.push(if much { counter } else { last });
        }
    }

    /// Empties the anchor. Only a look at the anchor is a proof, whatever `pf_clear` returned (OR-12).
    fn clear(&mut self) -> Result<(), Error> {
        let cleared = self.log.seen("pf_clear", self.sys.pf_clear());
        let empty = self.is_empty()?;
        let left = self.log.seen("anchor", if empty { Ok(()) } else { Err(Error::new("rules are left", 0)) });
        if empty { Ok(()) } else { cleared.and(left) }
    }

    /// Hold: the device, the rules, the routes and the DNS service stay, and all packets are dropped (CI-1).
    fn hold(&mut self) {
        if self.device.is_some() {
            self.link.set_sender(None);
        }
    }

    /// The four cases of DESIGN §5.3.5. `locked`: this call did the full lock already.
    fn apply(&mut self, config: &TunConfig, sender: &L::Sender, locked: bool) -> Result<(), Error> {
        let alive = self.link.alive();
        match &self.device {
            // Keep.
            Some((_, open)) if alive && open == config => {
                self.link.set_sender(Some(sender));
                Ok(())
            }
            Some(_) if config.is_placeholder() => {
                self.hold();
                Ok(())
            }
            Some((_, open)) if alive && *config == (TunConfig { dns: config.dns.clone(), ..open.clone() }) => {
                let old = open.dns.clone();
                self.change_dns(&old, config, sender)
            }
            _ => self.replace(config, sender, locked),
        }
    }

    /// DNS: only the servers are different, so no connection in the tunnel ends.
    fn change_dns(&mut self, old: &[IpAddr], config: &TunConfig, sender: &L::Sender) -> Result<(), Error> {
        self.link.set_sender(Some(sender));
        for server in old.iter().filter(|server| !config.dns.contains(server)) {
            let to = Destination::host(*server);
            // Without our route, the packets to this server still go into the tunnel by a `/1` route.
            let _ = self.log.seen_at("route_delete", Some(to), self.sys.route_delete(to));
        }
        let new: Vec<_> = config.dns.iter().filter(|server| !old.contains(server)).map(|server| Destination::host(*server)).collect();
        let added = self.add_routes(&new, false);
        self.routes = added.err().or(self.routes);
        if let Some((_, open)) = &mut self.device {
            open.dns.clone_from(&config.dns);
        }
        let _ = self.publish_dns();
        added
    }

    /// Replace. A live device never gets another address (SM-1). The new device opens before the old one closes, so the routes
    /// always lead to a device of ours, also without a lock (N13).
    fn replace(&mut self, config: &TunConfig, sender: &L::Sender, locked: bool) -> Result<(), Error> {
        // Rules that stopped the VPN come back for each new device (§5.7.6). If another program emptied our anchor after the
        // last look, only the full lock ends the states from that time (CK-1).
        if !locked && self.is_empty() != Ok(false) {
            self.tries = 0;
            self.full_lock("empty anchor at a new device");
        }
        // From here on, the packets of the old device are dropped.
        self.hold();
        let mut old = self.device.take();
        let result = self.open_device(&mut old, config, sender);
        if result.is_err() {
            self.go_back(old);
        }
        result
    }

    /// Steps 2 and 4 to 7 of Replace. It takes `old` when the old device closes. After an error, `self.device` is the new
    /// device, if it is open. The first error is the result.
    fn open_device(&mut self, old: &mut Option<(UtunName, TunConfig)>, config: &TunConfig, sender: &L::Sender) -> Result<(), Error> {
        // Nobody knows if macOS permits one address on two devices. The rules without part U come first: after the close,
        // another program can get this number and the open rules (MT-26).
        if old.as_ref().is_some_and(|(_, open)| open.v4 == config.v4 || open.v6 == config.v6) {
            self.reload_or_refuse()?;
            self.link.detach();
            self.sys.utun_close();
            *old = None;
        }
        let (name, packets) = self.log.seen("utun_open", self.sys.utun_open(config))?;
        (self.device, self.answers) = (Some((name, config.clone())), Answers::Unknown);
        self.reload_or_refuse()?;
        self.routes = None;
        self.add_routes(&destinations(config), old.is_some())?;
        // An error does not stop the device: the tunnel works, and the state says that DNS does not (N3).
        let _ = self.publish_dns();
        if old.take().is_some() {
            self.link.detach();
            self.sys.utun_close_old();
        }
        let attached = self.link.attach(packets, config.v4, config.v6, sender);
        self.log.seen("attach", attached.map_err(|error| Error::io("start of the reader", &error)))
    }

    /// After an error of Replace: the new device closes. The old one, if there is one, first takes its routes and rules back. It
    /// has no sender, so the traffic waits. Without a device, no key may name a closed one (L4).
    fn go_back(&mut self, old: Option<(UtunName, TunConfig)>) {
        let new = std::mem::replace(&mut self.device, old);
        self.routes = None;
        // An error of `reload` is in the state, and the next tick loads again.
        if let Some((_, config)) = self.device.clone() {
            if new.is_some() {
                self.sys.utun_swap();
            }
            self.routes = self.add_routes(&destinations(&config), true).err();
            let _ = self.reload();
            if new.is_some() {
                self.sys.utun_close_old();
            }
        } else {
            let _ = self.reload();
            if new.is_some() {
                self.sys.utun_close();
            }
            let _ = self.log.seen("dns_withdraw", self.sys.dns_withdraw());
            (self.dns, self.answers) = (None, Answers::Unknown);
        }
    }

    /// Looks at each of our routes. If one is not ours, it adds all of them.
    fn check_routes(&mut self) {
        let Some((_, config)) = &self.device else { return };
        let all = destinations(config);
        let ours = |to: &Destination| self.log.seen_at("route_is_ours", Some(*to), self.sys.route_is_ours(*to)) == Ok(true);
        self.routes = if all.iter().all(ours) { None } else { self.add_routes(&all, false).err() };
    }

    /// An error does not skip the next route. All repairs of one call are one round for the limit. `moves`: the routes come
    /// from our old device, and this is no repair.
    fn add_routes(&mut self, routes: &[Destination], moves: bool) -> Result<(), Error> {
        let (mut result, mut may_repair) = (Ok(()), moves.then_some(true));
        for to in routes {
            result = result.and(self.add_route(*to, &mut may_repair));
        }
        result
    }

    /// `EEXIST` is not success: a hostile network can send the same prefix (LK-11).
    fn add_route(&mut self, to: Destination, may_repair: &mut Option<bool>) -> Result<(), Error> {
        match self.sys.route_add(to) {
            Err(error) if error.code == libc::EEXIST => {}
            result => return self.log.seen_at("route_add", Some(to), result),
        }
        if self.log.seen_at("route_is_ours", Some(to), self.sys.route_is_ours(to))? {
            return Ok(());
        }
        let permitted = *may_repair.get_or_insert_with(|| self.may_repair());
        self.log.seen("route repair", if permitted { Ok(()) } else { Err(Error::new("limit of route repairs", 0)) })?;
        // The second `route_add` tells if the delete worked.
        let _ = self.log.seen_at("route_delete", Some(to), self.sys.route_delete(to));
        self.log.seen_at("route_add", Some(to), self.sys.route_add(to))
    }

    /// Counts a round. After the third one in 60 s it says no, until 60 s after the third one.
    fn may_repair(&mut self) -> bool {
        let now = self.sys.now();
        let recent = |at: &Instant| now.saturating_duration_since(*at) < REPAIR_TIME;
        if self.repairs.len() == REPAIR_LIMIT && self.repairs.last().is_some_and(recent) {
            return false;
        }
        self.repairs.retain(recent);
        self.repairs.push(now);
        true
    }
}

/// The four `/1` routes and one route for each DNS server (DESIGN §5.5).
fn destinations(config: &TunConfig) -> Vec<Destination> {
    Destination::HALVES.into_iter().chain(config.dns.iter().map(|addr| Destination::host(*addr))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::{
        FilterState,
        fake::{Call, Device, FakeSystem, Guard, Kind, Line, Model, log_of},
    };
    use tracing::Level;

    type Fake = Machine<FakeSystem, FakeSystem>;

    const INTERFACE: u32 = 4;

    /// The error of a planned fault.
    fn failed(step: &'static str) -> Error {
        Error::new(step, libc::EIO)
    }

    /// The error of a load that fails before its work, or after it.
    fn failed_load(late: bool) -> Error {
        Error::new("pf_load", if late { libc::ETIMEDOUT } else { libc::EIO })
    }

    /// A Mac without Ombra and a new daemon.
    fn start() -> (FakeSystem, Fake) {
        let fake = FakeSystem::default();
        let machine = restart(&fake);
        (fake, machine)
    }

    fn restart(fake: &FakeSystem) -> Fake {
        let mut machine = Machine::new(fake.clone(), fake.clone());
        machine.set_interface(Some(INTERFACE));
        machine
    }

    fn server(n: u8) -> IpAddr {
        IpAddr::V4(Ipv4Addr::new(198, 51, 100, n))
    }

    fn real(n: u8) -> TunConfig {
        TunConfig {
            v4: Ipv4Addr::new(10, 75, 76, 100 + n),
            v6: Ipv6Addr::new(0x2001, 0xdb8, 1, 0, 0, 0, 0, n.into()),
            dns: vec![server(53)],
            ..TunConfig::placeholder()
        }
    }

    /// The placeholder of the core while a block list is on (DESIGN §5.3.5).
    fn placeholder_with_block_list() -> TunConfig {
        TunConfig { dns: vec![IpAddr::V4(Ipv4Addr::new(100, 64, 0, 3))], ..TunConfig::placeholder() }
    }

    /// Strict mode: only the rules that each mode has.
    fn on(config: &TunConfig, sender: u32) -> Want<u32> {
        Want { on: true, strict: true, lan: false, tunnel: Some((config.clone(), sender)) }
    }

    /// Default mode, as it is after the install.
    fn on_default(config: &TunConfig, sender: u32) -> Want<u32> {
        Want { strict: false, lan: true, ..on(config, sender) }
    }

    const NO_TUNNEL: Want<u32> = Want { on: true, strict: true, lan: false, tunnel: None };
    const OFF: Want<u32> = Want { on: false, strict: true, lan: false, tunnel: None };
    const LOCKED: RuleSet = RuleSet { tunnel: None, others: Vec::new(), lan: false };
    const OPEN_LAN: RuleSet = RuleSet { tunnel: None, others: Vec::new(), lan: true };

    fn utun(n: u8) -> UtunName {
        UtunName::parse(&format!("utun{n}")).unwrap()
    }

    /// The rules for the current device of the fake, or for no device.
    fn rules(fake: &FakeSystem, strict: bool, lan: bool) -> RuleSet {
        let model = fake.model();
        let tunnel = model.device.as_ref().map(|open| Tunnel { name: open.name, v4: open.config.v4, v6: open.config.v6 });
        RuleSet { tunnel, others: if strict { vec![] } else { model.others.clone() }, lan: lan && !strict }
    }

    /// The rules in the anchor of the fake.
    fn loaded(fake: &FakeSystem) -> Option<RuleSet> {
        fake.model().rules.clone()
    }

    fn guard(fake: &FakeSystem) -> Guard {
        fake.model().guard()
    }

    /// The calls of Replace, in the order of DESIGN §5.3.5. `old`: the config of the old device, which has other addresses.
    fn replace_calls(fake: &FakeSystem, old: Option<&TunConfig>, want: &Want<u32>) -> Vec<Call> {
        let (config, sender) = want.tunnel.as_ref().unwrap();
        let mut calls = vec![Call::PfEmpty];
        calls.extend(old.map(|_| Call::LinkSender(None)));
        calls.extend([Call::UtunOpen(config.clone()), Call::PfLoad(rules(fake, want.strict, want.lan))]);
        let moved = old.map(destinations).unwrap_or_default();
        for to in destinations(config) {
            calls.push(Call::RouteAdd(to));
            if moved.contains(&to) {
                calls.extend([Call::RouteIsOurs(to), Call::RouteDelete(to), Call::RouteAdd(to)]);
            }
        }
        calls.push(Call::DnsPublish(config.clone()));
        if old.is_some() {
            calls.extend([Call::LinkDetach, Call::UtunCloseOld]);
        }
        calls.push(Call::LinkAttach(*sender));
        calls
    }

    /// Step 6 of the lock.
    const TESTS: [Call; 3] = [Call::Probe(Family::V4, INTERFACE), Call::Probe(Family::V6, INTERFACE), OWN];
    const OWN: Call = Call::ProbeOwn(INTERFACE);

    fn count(calls: &[Call], kind: Kind) -> usize {
        calls.iter().filter(|call| kind(call)).count()
    }

    fn is_flush(call: &Call) -> bool {
        matches!(call, Call::PfFlushStates)
    }

    fn is_load(call: &Call) -> bool {
        matches!(call, Call::PfLoad(_))
    }

    fn is_clear(call: &Call) -> bool {
        matches!(call, Call::PfClear)
    }

    fn is_open(call: &Call) -> bool {
        matches!(call, Call::UtunOpen(_))
    }

    /// The Mac agrees with a wish that is on, and the lock works. The model is the only source: rules, device, routes and DNS
    /// belong together.
    fn assert_agrees(fake: &FakeSystem, machine: &Fake, want: &Want<u32>) {
        assert_eq!(machine.status(), Sys { lock: Lock::Ok, device: want.tunnel.is_some(), ..Sys::default() });
        assert_eq!(loaded(fake), Some(rules(fake, want.strict, want.lan)));
        assert_eq!(guard(fake), Guard::Closed);
        assert!(!fake.model().old_states);
        assert_tunnel(fake, want);
    }

    /// The device, the routes, the DNS service and the reader agree with the wish, whatever the lock does.
    fn assert_tunnel(fake: &FakeSystem, want: &Want<u32>) {
        let model = fake.model();
        assert!(model.old.is_none());
        let Some((config, sender)) = &want.tunnel else {
            assert!(model.device.is_none());
            return;
        };
        let (name, applied) = (model.name(), &model.dns.as_ref().unwrap().1);
        assert!(applied == config || config.is_placeholder());
        assert_eq!(model.dns.as_ref().map(|(name, _)| *name), name);
        // The device keeps the servers of its first config, and nobody asks it for them.
        let open = &model.device.as_ref().unwrap().config;
        assert_eq!(*applied, TunConfig { dns: applied.dns.clone(), ..open.clone() });
        assert!(Destination::HALVES.iter().all(|to| model.routes.get(to) == Some(&name)));
        // For a host, the check asks where a packet goes. So a lost host route counts only if another program has the address.
        assert!(applied.dns.iter().all(|addr| model.routes.get(&Destination::host(*addr)) != Some(&None)));
        assert_eq!(model.sender, (applied == config).then_some(*sender));
        assert!(model.reader && model.attached == name);
    }

    #[test]
    fn the_first_lock_runs_its_six_steps_in_order() {
        for (strict, lan, first) in [(true, false, LOCKED), (true, true, LOCKED), (false, false, LOCKED), (false, true, OPEN_LAN)] {
            let (fake, mut machine) = start();
            assert_eq!(machine.lock(strict, lan), Ok(()));
            // LO-10 added the look at the translation rules to step 4.
            let steps =
                [Call::PfLoad(first), Call::PfEnable, Call::PfFlushStates, Call::PfMainAnchor, Call::PfHasBypass, Call::FilterState];
            assert_eq!(fake.take_calls(), [&steps[..], &TESTS].concat());
            assert_agrees(&fake, &machine, &Want { strict, lan, ..NO_TUNNEL });
        }
    }

    // ---- The four cases of DESIGN §5.3.5 ----

    #[test]
    fn the_four_cases_make_exactly_these_calls_in_both_modes() {
        for strict in [true, false] {
            let (fake, mut machine) = start();
            fake.model().others = vec![utun(3)];
            let want = |config: &TunConfig, sender| Want { strict, ..on_default(config, sender) };
            let (placeholder, a, b) = (TunConfig::placeholder(), real(1), real(2));
            let c = TunConfig { dns: vec![server(54), server(55)], ..b.clone() };
            machine.reconcile(&Want { strict, lan: true, ..NO_TUNNEL }).unwrap();
            fake.take_calls();
            let mut apply = |config: &TunConfig, sender| {
                let want = want(config, sender);
                machine.reconcile(&want).unwrap();
                assert_agrees(&fake, &machine, &want);
                fake.take_calls()
            };
            let replace = |old: Option<&TunConfig>, config: &TunConfig, sender| replace_calls(&fake, old, &want(config, sender));
            // Replace: the first device.
            assert_eq!(apply(&placeholder, 1), replace(None, &placeholder, 1));
            // Keep.
            assert_eq!(apply(&placeholder, 2), [Call::LinkSender(Some(2))]);
            // Replace: the new device opens before the old one closes.
            assert_eq!(apply(&a, 3), replace(Some(&placeholder), &a, 3));
            assert_eq!(apply(&a, 4), [Call::LinkSender(Some(4))]);
            // Hold, also with the DNS server of a block list.
            assert_eq!(apply(&placeholder, 5), [Call::LinkSender(None)]);
            assert_eq!(apply(&placeholder_with_block_list(), 6), [Call::LinkSender(None)]);
            assert_eq!(apply(&a, 7), [Call::LinkSender(Some(7))]);
            assert_eq!(apply(&b, 8), replace(Some(&a), &b, 8));
            // DNS: another server, then the mode `system` without one.
            let [old, second, third] = [53, 54, 55].map(|n| Destination::host(server(n)));
            let expected = [
                Call::LinkSender(Some(9)),
                Call::RouteDelete(old),
                Call::RouteAdd(second),
                Call::RouteAdd(third),
                Call::DnsPublish(c.clone()),
            ];
            assert_eq!(apply(&c, 9), expected);
            let none = TunConfig { dns: vec![], ..b.clone() };
            let expected =
                [Call::LinkSender(Some(10)), Call::RouteDelete(second), Call::RouteDelete(third), Call::DnsPublish(none.clone())];
            assert_eq!(apply(&none, 10), expected);
            assert_eq!(fake.model().routes.len(), 4);
        }
    }

    /// Nobody knows if macOS permits one address on two devices. The fake stops the test if it happens.
    #[test]
    fn a_device_with_an_address_of_the_new_config_closes_first() {
        let same_v6 = TunConfig { v6: real(1).v6, ..real(2) };
        for (config, dead) in [(real(1), true), (TunConfig { mtu: 1400, ..real(1) }, false), (same_v6, false)] {
            for want in [on(&config, 2), on_default(&config, 2)] {
                let (fake, mut machine) = start();
                machine.reconcile(&Want { tunnel: on(&real(1), 1).tunnel, ..want.clone() }).unwrap();
                fake.model().reader = !dead;
                fake.take_calls();
                machine.reconcile(&want).unwrap();
                assert_agrees(&fake, &machine, &want);
                let first = [
                    Call::PfEmpty,
                    Call::LinkSender(None),
                    Call::PfLoad(RuleSet { tunnel: None, ..rules(&fake, want.strict, want.lan) }),
                    Call::LinkDetach,
                    Call::UtunClose,
                ];
                assert_eq!(fake.take_calls(), [&first[..], &replace_calls(&fake, None, &want)[1..]].concat());
            }
        }
    }

    #[test]
    fn a_dead_reader_is_no_device_and_a_placeholder_does_not_start_it_again() {
        let (fake, mut machine) = start();
        machine.reconcile(&on(&real(1), 1)).unwrap();
        fake.model().reader = false;
        assert!(!machine.status().device);
        fake.take_calls();
        machine.reconcile(&on(&TunConfig::placeholder(), 2)).unwrap();
        machine.reconcile(&NO_TUNNEL).unwrap();
        assert_eq!(fake.take_calls(), [Call::LinkSender(None), Call::LinkSender(None)]);
        assert!(!machine.status().device);
        // A config with only other DNS servers needs a new reader too.
        machine.reconcile(&on(&TunConfig { dns: vec![], ..real(1) }, 3)).unwrap();
        assert_eq!(count(&fake.take_calls(), is_open), 1);
        assert!(machine.status().device);
    }

    /// The routes of a device that is gone would be a gap in default mode, because nothing else holds the traffic (N13, SE-6).
    #[test]
    fn with_a_broken_lock_the_routes_never_lead_away_from_our_devices() {
        let broken: [fn(&mut Model); 2] = [|model| model.probe = Some(Probe::Broken), |model| model.own = Some(Probe::Broken)];
        for broken in broken {
            let (fake, mut machine) = start();
            broken(&mut fake.model());
            let mut want = on_default(&TunConfig::placeholder(), 1);
            let _ = machine.reconcile(&want);
            fake.take_calls();
            // A fault at each call but the last one, and then a round without a fault.
            let faults = (0..60).map(Some).chain([None]);
            let mut refused = 0;
            for (n, fault) in faults.enumerate() {
                want.tunnel = Some((real(u8::try_from(n).unwrap()), 2));
                if let Some(place) = fault {
                    fake.fail_at(place);
                }
                let result = machine.reconcile(&want);
                fake.repair();
                // Without a reader no device is left, and without a device nothing can hold the traffic.
                if fake.model().failed_calls().any(|call| matches!(call, Call::LinkAttach(_))) {
                    let _ = machine.reconcile(&want);
                    fake.take_calls();
                    continue;
                }
                assert_eq!(machine.status().lock, Lock::Broken);
                assert_ne!(guard(&fake), Guard::Open);
                let refuses = matches!(result, Err(Fault::Device(_)));
                refused += usize::from(refuses);
                let halves = std::mem::take(&mut fake.model().halves);
                let calls = fake.take_calls();
                for (n, halves) in halves.into_iter().enumerate() {
                    // One route is absent, and only between the two calls that move it. If the second one fails, it is absent until
                    // the old device takes its routes back.
                    let moves = n > 0 && matches!(calls[n - 1], Call::RouteDelete(to) if !to.is_host());
                    assert!(halves == if moves { 3 } else { 4 } || (refuses && halves >= 2), "{halves} before {:?}", calls[n]);
                }
            }
            assert!(refused >= 10, "{refused}");
        }
    }

    /// The device with its state in the model, to compare it before and after.
    fn tunnel_of(fake: &FakeSystem) -> (Option<UtunName>, usize, Option<UtunName>, bool, Option<u32>) {
        let model = fake.model();
        let ours = model.routes.values().filter(|owner| **owner == model.name()).count();
        (model.name(), ours, model.dns.as_ref().map(|(name, _)| *name), model.reader, model.sender)
    }

    #[test]
    fn after_an_error_of_replace_the_old_device_waits_without_a_sender_and_with_its_routes() {
        let kinds: [(Kind, &str); 3] = [
            (is_open, "utun_open"),
            (|call| matches!(call, Call::RouteAdd(to) if *to == Destination::HALVES[2]), "route_add"),
            (is_load, "pf_load"),
        ];
        for (n, (kind, step)) in kinds.into_iter().enumerate() {
            // In default mode, an error of `pf_load` does not refuse the device. The next test has it.
            for want in [on(&real(2), 2), on_default(&real(2), 2)].into_iter().filter(|want| want.strict || n < 2) {
                let (fake, mut machine) = start();
                machine.reconcile(&Want { tunnel: on(&real(1), 1).tunnel, ..want.clone() }).unwrap();
                let name = fake.model().name();
                for _ in 0..2 {
                    // The second one hits the way back for a route, or the look at the anchor.
                    fake.fail(kind, 1);
                    assert_eq!(machine.reconcile(&want), Err(Fault::Device(failed(step))), "{step}");
                    assert_eq!(tunnel_of(&fake), (name, 5, name, true, None), "{step}");
                    assert_eq!(loaded(&fake), Some(rules(&fake, want.strict, want.lan)), "{step}");
                    let status = machine.status();
                    assert!(status.device && status.setup_failed && !status.dns_failed && fake.model().old.is_none());
                    assert!(fake.model().is_closed());
                    let _ = machine.check();
                }
                // The fault stays in the state until a config is applied.
                assert!(machine.status().setup_failed);
                machine.reconcile(&want).unwrap();
                machine.check().unwrap();
                assert_agrees(&fake, &machine, &want);
            }
        }
    }

    #[test]
    fn after_an_error_of_the_first_device_or_of_the_reader_no_device_and_no_dns_key_is_left() {
        let reader: Kind = |call| matches!(call, Call::LinkAttach(_));
        let add: Kind = |call| matches!(call, Call::RouteAdd(_));
        for want in [on(&real(2), 2), on_default(&real(2), 2)] {
            for (kind, step, old) in [
                (is_open as Kind, "utun_open", false),
                (add, "route_add", false),
                (reader, "start of the reader", false),
                (reader, "start of the reader", true),
            ] {
                let (fake, mut machine) = start();
                machine.reconcile(&Want { tunnel: old.then(|| (real(1), 1)), ..want.clone() }).unwrap();
                fake.fail(kind, 1);
                assert_eq!(machine.reconcile(&want), Err(Fault::Device(failed(step))));
                assert_eq!(tunnel_of(&fake), (None, 0, None, false, None), "{step}");
                // First the rules without part U: another program can get the number of a device that is closed (MT-26, LO-13).
                let calls = fake.take_calls();
                assert_eq!(calls.windows(2).any(|pair| is_load(&pair[0]) && pair[1] == Call::UtunClose), step != "utun_open", "{calls:?}");
                assert_eq!(loaded(&fake), Some(rules(&fake, want.strict, want.lan)));
                assert_eq!(machine.status(), Sys { lock: Lock::Ok, setup_failed: true, ..Sys::default() });
                // What `Control` does at the next tick.
                machine.reconcile(&Want { tunnel: Some((TunConfig::placeholder(), 3)), ..want.clone() }).unwrap();
                assert_eq!(machine.status(), Sys { lock: Lock::Ok, device: true, ..Sys::default() });
                machine.reconcile(&want).unwrap();
                assert_agrees(&fake, &machine, &want);
            }
        }
    }

    // ---- The lock in the two modes, DESIGN §4.4.1 ----

    const PF: [Kind; 10] = [
        is_load,
        |call| matches!(call, Call::PfEnable),
        is_flush,
        |call| matches!(call, Call::PfMainAnchor),
        |call| matches!(call, Call::PfReloadMain),
        |call| matches!(call, Call::PfEmpty),
        |call| matches!(call, Call::Probe(Family::V4, _)),
        |call| matches!(call, Call::Probe(..)),
        |call| matches!(call, Call::ProbeOwn(_)),
        |call| matches!(call, Call::PfHasBypass),
    ];

    #[test]
    fn in_default_mode_no_fault_of_pf_stops_the_tunnel_the_routes_or_dns() {
        for (n, kind) in PF.into_iter().enumerate() {
            for late in [false, true] {
                let (fake, mut machine) = start();
                fake.model().late = late;
                fake.model().main_first = n != 4;
                fake.fail(kind, usize::MAX);
                // A connect: the lock, the first device, the real one, another exit, other DNS servers.
                let _ = machine.lock(false, true);
                let configs = [TunConfig::placeholder(), real(1), real(2), TunConfig { dns: vec![server(54)], ..real(2) }];
                for (config, sender) in configs.iter().zip(1..) {
                    let want = on_default(config, sender);
                    let result = machine.reconcile(&want);
                    assert!(!matches!(result, Err(Fault::Device(_) | Fault::Dns(_))), "kind {n}: {result:?}");
                    assert_tunnel(&fake, &want);
                    let _ = machine.tick(true);
                    let _ = machine.check();
                    assert_tunnel(&fake, &want);
                    let status = machine.status();
                    assert!(status.device && !status.setup_failed && !status.dns_failed && !status.blocked);
                    // The state never says more than the Mac does.
                    assert!(status.lock != Lock::Ok || fake.model().is_closed(), "kind {n}");
                    assert_ne!(guard(&fake), Guard::Open);
                }
                // No rule of ours stops the tunnel: there is none, or it names the device.
                let named = loaded(&fake).map(|rules| rules.tunnel.map(|tunnel| tunnel.name));
                assert!(named.is_none() || named == Some(fake.model().name()), "kind {n}");
                // Only a look at the anchor that fails is no fault of the lock.
                assert_eq!(machine.status().lock, if n == 5 { Lock::Ok } else { Lock::Broken }, "kind {n}");
                // The repair needs no new connect.
                fake.repair();
                fake.model().main_first = true;
                machine.set_interface(Some(INTERFACE));
                machine.check().unwrap();
                assert_agrees(&fake, &machine, &on_default(&configs[3], 4));
            }
        }
    }

    /// The other side of the test above: at a `connect`, `Control` then unlocks and replies `lockFailed`.
    #[test]
    fn in_strict_mode_each_fault_of_a_step_or_of_a_test_is_a_fault_of_the_connect() {
        for (n, kind) in PF.into_iter().enumerate().filter(|(n, _)| *n != 5) {
            let (fake, mut machine) = start();
            fake.model().main_first = n != 4;
            fake.fail(kind, usize::MAX);
            assert!(matches!(machine.lock(true, true), Err(Fault::Lock(_))), "kind {n}");
            let status = machine.status();
            assert_eq!((status.lock == Lock::Broken, status.blocked), (n != 8, n == 8), "kind {n}");
            // Nothing opened the lock: this is for `unlock`.
            assert_eq!(count(&fake.take_calls(), is_clear), 0);
            machine.unlock().unwrap();
            assert_eq!((machine.status(), guard(&fake)), (Sys::default(), Guard::Open));
        }
        // No test result: no fault, but also no proof (N6).
        let (fake, mut machine) = start();
        fake.model().probe = Some(Probe::NoResult);
        assert_eq!((machine.lock(true, false), machine.status().lock), (Ok(()), Lock::Off));
    }

    #[test]
    fn a_load_that_fails_refuses_a_new_device_in_strict_mode_and_is_a_broken_lock_in_default_mode() {
        for late in [false, true] {
            let (fake, mut machine) = start();
            machine.reconcile(&on(&real(1), 1)).unwrap();
            let (old, name) = (rules(&fake, true, false), fake.model().name());
            fake.model().late = late;
            fake.fail(is_load, usize::MAX);
            for _ in 0..2 {
                assert_eq!(machine.reconcile(&on(&real(2), 2)), Err(Fault::Device(failed_load(late))));
                assert_eq!(tunnel_of(&fake), (name, 5, name, true, None));
                assert!(late || loaded(&fake) == Some(old.clone()));
                assert_eq!(machine.status(), Sys { lock: Lock::Broken, device: true, setup_failed: true, ..Sys::default() });
                assert!(fake.model().is_closed());
            }
            fake.repair();
            machine.reconcile(&on(&real(2), 2)).unwrap();
            assert_agrees(&fake, &machine, &on(&real(2), 2));

            let (fake, mut machine) = start();
            machine.reconcile(&on_default(&real(1), 1)).unwrap();
            fake.model().late = late;
            fake.fail(is_load, usize::MAX);
            assert_eq!(machine.reconcile(&on_default(&real(2), 2)), Err(Fault::Lock(failed_load(late))));
            assert_tunnel(&fake, &on_default(&real(2), 2));
            assert_eq!(machine.status(), Sys { lock: Lock::Broken, device: true, ..Sys::default() });
        }
    }

    /// At a boot no rule is there, and `pfctl` loads none. Then no rule stops a device, and only a device holds the traffic (LO-1).
    #[test]
    fn with_an_empty_anchor_a_load_that_fails_refuses_no_device_in_any_mode() {
        for want in [on(&real(1), 1), on_default(&real(1), 1)] {
            let (fake, mut machine) = start();
            fake.fail(is_load, usize::MAX);
            let _ = machine.lock(want.strict, want.lan);
            // The first device, the one of the tunnel, another exit, and one with the same address.
            for config in [TunConfig::placeholder(), real(1), real(2), TunConfig { mtu: 1400, ..real(2) }] {
                let want = Want { tunnel: Some((config, 1)), ..want.clone() };
                assert_eq!(machine.reconcile(&want), Err(Fault::Lock(failed("pf_load"))));
                assert_tunnel(&fake, &want);
                assert_eq!(machine.status(), Sys { lock: Lock::Broken, device: true, ..Sys::default() });
                assert_eq!((loaded(&fake), guard(&fake)), (None, Guard::RoutingOnly));
            }
            // There is no rule to remove, so each tick tries again, also while the core has no tunnel.
            fake.take_calls();
            for _ in 0..12 {
                wait(&fake, 5);
                machine.tick(false).unwrap_err();
            }
            assert_eq!(count(&fake.take_calls(), is_load), 12);
            // Nobody knows if the anchor is empty: strict mode refuses.
            fake.fail(PF[5], usize::MAX);
            let want = Want { tunnel: Some((real(3), 2)), ..want };
            assert_eq!(matches!(machine.reconcile(&want), Err(Fault::Device(_))), want.strict);
            fake.repair();
            machine.reconcile(&want).unwrap();
            assert_agrees(&fake, &machine, &want);
        }
    }

    #[test]
    fn a_switch_of_the_mode_or_of_the_local_network_is_a_full_lock_without_a_flush() {
        let (fake, mut machine) = start();
        fake.model().others = vec![utun(0), utun(3)];
        let mut want = on_default(&real(1), 1);
        machine.reconcile(&want).unwrap();
        assert_agrees(&fake, &machine, &want);
        fake.take_calls();
        for (strict, lan) in [(false, false), (false, true), (true, true), (false, true), (false, false), (true, false), (false, false)] {
            (want.strict, want.lan) = (strict, lan);
            machine.reconcile(&want).unwrap();
            let calls = fake.take_calls();
            let rules = rules(&fake, strict, lan);
            assert_eq!((rules.others.len(), rules.lan), if strict { (0, false) } else { (2, lan) });
            let steps = [Call::PfEmpty, Call::PfLoad(rules), Call::PfEnable, Call::PfMainAnchor, Call::PfHasBypass, Call::FilterState];
            assert_eq!(calls, [&steps[..], &TESTS, &[Call::LinkSender(Some(1))]].concat());
            assert_agrees(&fake, &machine, &want);
        }
        // In strict mode, `lan` has no effect.
        for lan in [false, true, false] {
            (want.strict, want.lan) = (true, lan);
            machine.reconcile(&want).unwrap();
        }
        assert_eq!(count(&fake.take_calls(), is_load), 1);
    }

    /// `Control` goes back to the old rules after a `set` that turns strict mode on without a proof.
    #[test]
    fn a_strict_mode_that_is_not_proven_goes_back_to_the_rules_of_default_mode() {
        let (fake, mut machine) = start();
        let want = on_default(&real(1), 1);
        machine.reconcile(&want).unwrap();
        fake.fail(|call| matches!(call, Call::Probe(..)), 2);
        assert!(machine.reconcile(&Want { strict: true, ..want.clone() }).is_err());
        assert_eq!(machine.status().lock, Lock::Broken);
        machine.reconcile(&want).unwrap();
        assert_agrees(&fake, &machine, &want);
    }

    #[test]
    fn an_error_in_a_step_of_the_lock_does_not_skip_the_later_steps() {
        let steps: [(Kind, &str); 4] = [(PF[0], "pf_load"), (PF[1], "pf_enable"), (PF[2], "pf_flush_states"), (PF[3], "pf_main_anchor")];
        for (strict, (step, name)) in [true, false].into_iter().flat_map(|strict| steps.map(|step| (strict, step))) {
            let (fake, mut machine) = start();
            fake.model().nexus_flows = 2;
            fake.fail(step, 1);
            assert_eq!(machine.lock(strict, false), Err(Fault::Lock(failed(name))));
            assert_eq!(machine.status(), Sys { lock: Lock::Broken, old_flows: true, ..Sys::default() });
            fake.model().nexus_flows = 0;
            let calls = fake.take_calls();
            assert!(steps.iter().all(|(step, _)| count(&calls, *step) == 1));
            // Without rules nobody asks for the group.
            assert_eq!(count(&calls, |call| matches!(call, Call::ProbeOwn(_))), usize::from(name != "pf_load" && name != "pf_enable"));
            // States can come after a flush in front of open rules, so the next try flushes again.
            fake.model().old_states = true;
            assert_eq!(machine.check(), Ok(()));
            assert_eq!(count(&fake.take_calls(), is_flush), 1);
            assert_agrees(&fake, &machine, &Want { strict, ..NO_TUNNEL });
        }
    }

    #[test]
    fn connect_disconnect_and_connect_flush_the_states_two_times() {
        for strict in [true, false] {
            let (fake, mut machine) = start();
            let want = |n| Want { strict, ..on(&real(n), 1) };
            machine.lock(strict, false).unwrap();
            machine.reconcile(&want(1)).unwrap();
            machine.reconcile(&OFF).unwrap();
            fake.model().old_states = true;
            machine.lock(strict, false).unwrap();
            // A lock while the Mac is locked, a check and a new device do not flush.
            machine.lock(strict, false).unwrap();
            machine.check().unwrap();
            machine.reconcile(&want(2)).unwrap();
            assert_eq!(count(&fake.take_calls(), is_flush), 2);
            assert!(!fake.model().old_states);
        }
    }

    #[test]
    fn a_wish_after_an_unlock_locks_again_with_all_steps() {
        let (fake, mut machine) = start();
        for want in [on(&real(1), 1), on_default(&real(1), 1)] {
            machine.reconcile(&want).unwrap();
            machine.reconcile(&OFF).unwrap();
            machine.reconcile(&want).unwrap();
            assert_agrees(&fake, &machine, &want);
        }
    }

    /// `Control` between two network changes: the look each 5 s, a repair while the lock is broken, and the last config.
    fn five_seconds(machine: &mut Fake, want: &Want<u32>) {
        let _ = machine.tick(false);
        if machine.status().lock == Lock::Broken {
            let _ = machine.check();
        }
        let _ = machine.reconcile(want);
    }

    #[test]
    fn a_fault_that_stays_does_not_cut_the_tunnel_at_each_tick() {
        let looks: Kind = |call| matches!(call, Call::PfMainAnchor | Call::PfEmpty);
        // The fault, and how many flushes its end needs: a new format of `pfctl -s rules`, an own first rule in `/etc/pf.conf`, a
        // reload that fails, a new format of the token, and rules that do not load (LO-11).
        for (fault, main_first, flushes_after) in
            [(Some(looks), true, 1), (None, false, 1), (Some(PF[4]), false, 1), (Some(PF[1]), true, 0), (Some(is_load), true, 1)]
        {
            for want in [on(&real(1), 1), on_default(&real(1), 1)] {
                let (fake, mut machine) = start();
                let mut model = fake.model();
                // `pf` is on, also after a fault of the enable, and the packet tests prove it.
                (model.main_first, model.conf_first, model.late) = (main_first, main_first, flushes_after == 0);
                (model.probe, model.own) = (Some(Probe::Ok), Some(Probe::Ok));
                drop(model);
                if let Some(kind) = fault {
                    fake.fail(kind, usize::MAX);
                }
                machine.lock(want.strict, want.lan).unwrap_err();
                for _ in 0..12 {
                    five_seconds(&mut machine, &want);
                }
                assert_eq!(count(&fake.take_calls(), is_flush), 1);
                assert_eq!(machine.status(), Sys { lock: Lock::Broken, device: true, ..Sys::default() });
                // Rules of the other ruleset can have made states until this moment.
                fake.repair();
                let mut model = fake.model();
                (model.main_first, model.probe, model.own, model.old_states) = (true, None, None, flushes_after == 1);
                drop(model);
                for _ in 0..3 {
                    five_seconds(&mut machine, &want);
                }
                assert_eq!(count(&fake.take_calls(), is_flush), flushes_after);
                assert_agrees(&fake, &machine, &want);
            }
        }
    }

    #[test]
    fn an_anchor_that_another_program_emptied_gets_its_rules_and_one_flush() {
        // A new config can come before the next tick. Its rules would hide that the anchor was empty.
        for (main_first, n) in [(true, 1), (false, 1), (true, 2), (false, 2)] {
            let (fake, mut machine) = start();
            let want = on_default(&real(n), 1);
            machine.reconcile(&on_default(&real(1), 1)).unwrap();
            let mut model = fake.model();
            // With another main ruleset the word `pf` stays, and only the packet test finds it.
            (model.rules, model.main_first, model.old_states) = (None, main_first, true);
            drop(model);
            machine.reconcile(&want).unwrap();
            machine.tick(false).unwrap();
            assert_agrees(&fake, &machine, &want);
            fake.take_calls();
            for _ in 0..3 {
                five_seconds(&mut machine, &want);
            }
            assert_eq!(count(&fake.take_calls(), is_flush), 0);
        }
    }

    #[test]
    fn a_repair_of_the_main_ruleset_flushes_the_states_and_a_check_without_a_repair_does_not() {
        let (fake, mut machine) = start();
        machine.lock(true, false).unwrap();
        fake.take_calls();
        machine.check().unwrap();
        let good = [&[Call::PfEnable, Call::PfMainAnchor, Call::PfHasBypass, Call::FilterState], &TESTS[..], &[Call::PfCounters]].concat();
        assert_eq!(fake.take_calls(), good);
        {
            let mut model = fake.model();
            (model.main_first, model.old_states) = (false, true);
        }
        machine.check().unwrap();
        let main = [Call::PfMainAnchor, Call::PfReloadMain, Call::PfMainAnchor, Call::PfHasBypass, Call::PfFlushStates];
        assert_eq!(fake.take_calls(), [&good[..1], &main, &good[3..]].concat());
        assert_agrees(&fake, &machine, &NO_TUNNEL);
    }

    #[test]
    fn a_reload_of_the_main_ruleset_that_fails_one_time_gives_a_lock_that_is_ok_at_the_next_try() {
        let (fake, mut machine) = start();
        fake.model().main_first = false;
        let begin = fake.model().now;
        fake.fail(PF[4], 1);
        assert_eq!(machine.lock(true, false), Err(Fault::Lock(failed("pf_reload_main"))));
        // The rules were loaded before the error, and the lock did not wait.
        assert_eq!(fake.take_calls()[0], Call::PfLoad(LOCKED));
        assert_eq!((loaded(&fake), machine.status().lock), (Some(LOCKED), Lock::Broken));
        machine.check().unwrap();
        assert_eq!(fake.model().now, begin);
        assert_agrees(&fake, &machine, &NO_TUNNEL);
    }

    #[test]
    fn a_main_ruleset_that_stays_wrong_is_a_broken_lock() {
        let (mut fake, mut machine) = start();
        fake.model().main_first = false;
        fake.fail(PF[4], usize::MAX);
        machine.lock(true, false).unwrap_err();
        for _ in 0..3 {
            fake.take_calls();
            assert!(machine.tick(false).is_err());
            // One repair for each try, and the flush stays necessary.
            assert_eq!(count(&fake.take_calls(), PF[4]), 1);
        }
        fake.repair();
        fake.pf_reload_main().unwrap();
        fake.model().old_states = true;
        machine.tick(false).unwrap();
        assert!(!fake.model().old_states);
    }

    #[test]
    fn a_reload_that_gives_the_wrong_main_ruleset_again_is_a_broken_lock() {
        let (fake, mut machine) = start();
        {
            let mut model = fake.model();
            (model.main_first, model.conf_first) = (false, false);
        }
        assert_eq!(machine.lock(true, false), Err(Fault::Lock(Error::new("another main ruleset", 0))));
        assert_eq!(machine.status().lock, Lock::Broken);
        let mut model = fake.model();
        (model.conf_first, model.old_states) = (true, true);
        drop(model);
        machine.check().unwrap();
        assert_agrees(&fake, &machine, &NO_TUNNEL);
    }

    /// `rdr pass on en0` in `/etc/pf.conf`: its packets never come to our rules, and each test packet still does (LO-10). It is a rule
    /// of the user, so the daemon does not load the file again.
    #[test]
    fn a_translation_rule_that_goes_around_the_lock_is_a_broken_lock_and_nobody_loads_the_main_ruleset_again() {
        for want in [on(&real(1), 1), on_default(&real(1), 1)] {
            let (fake, mut machine) = start();
            fake.model().bypass = true;
            let fault = Err(Fault::Lock(Error::new("a translation rule goes around the lock", 0)));
            assert_eq!(machine.lock(want.strict, want.lan), fault);
            for _ in 0..12 {
                wait(&fake, 5);
                let _ = machine.reconcile(&want);
                assert_eq!((machine.tick(false), machine.check(), machine.status().lock), (fault, fault, Lock::Broken));
            }
            assert_tunnel(&fake, &want);
            let calls = fake.take_calls();
            assert_eq!([count(&calls, PF[4]), count(&calls, is_flush), count(&calls, is_clear)], [0, 1, 0]);
            // The rule made states until this moment (step 4 of DESIGN §5.7.4).
            fake.model().bypass = false;
            fake.model().old_states = true;
            machine.check().unwrap();
            machine.check().unwrap();
            assert_eq!(count(&fake.take_calls(), is_flush), 1);
            assert_agrees(&fake, &machine, &want);
            // The check of each minute finds a new one.
            fake.model().bypass = true;
            assert_eq!(machine.check(), fault);
        }
    }

    /// Without it, the time of an old sequence would be over, and a slow `pfctl` could not work (LO-6).
    #[test]
    fn each_call_that_runs_pfctl_first_starts_its_time_limit() {
        type Look = fn(&mut Fake) -> Result<(), Fault>;
        let looks: [Look; 8] = [
            |machine| machine.start_open(true),
            |machine| machine.lock(false, true),
            |machine| machine.reconcile(&on_default(&real(1), 1)),
            |machine| machine.reconcile(&on_default(&real(2), 1)),
            |machine| machine.tick(true),
            Machine::check,
            Machine::check_others,
            Machine::unlock,
        ];
        let (fake, mut machine) = start();
        for (n, look) in looks.into_iter().enumerate() {
            fake.model().others = vec![utun(u8::try_from(n).unwrap())];
            fake.take_calls();
            let _ = look(&mut machine);
            // Each one runs `pfctl`, and there is no second time in one call.
            let begun = fake.model().begun;
            assert_eq!((begun, fake.take_calls().iter().any(Call::is_pf)), (Some(0), true), "{n}");
        }
    }

    #[test]
    fn the_lock_waits_one_second_for_the_filter_state() {
        let (fake, mut machine) = start();
        let begin = fake.model().now;
        fake.model().filter = Some(FilterState { pf: Some(true), netagent_off: Some(false), nexus_flows: Some(2) });
        assert_eq!(machine.lock(true, false), Err(Fault::Lock(Error::new("filter state", 0))));
        assert_eq!(fake.model().now - begin, Duration::from_secs(1));
        assert_eq!(count(&fake.take_calls(), |call| matches!(call, Call::FilterState)), 11);
        assert_eq!(machine.status(), Sys { lock: Lock::Broken, old_flows: true, ..Sys::default() });
        // The rules were closed at the flush, so the next try does not cut the flows in the tunnel.
        machine.check().unwrap_err();
        assert_eq!(count(&fake.take_calls(), is_flush), 0);
    }

    // ---- Checks and self-test, DESIGN §5.7.5 ----

    const TEST_OF_V6: Kind = |call| matches!(call, Call::Probe(Family::V6, _));

    #[test]
    fn no_test_result_keeps_the_last_result_of_the_same_family() {
        let (fake, mut machine) = start();
        machine.set_interface(None);
        // No network is not an error, but it is also no proof.
        assert_eq!((machine.lock(true, false), machine.status().lock), (Ok(()), Lock::Off));
        machine.set_interface(Some(INTERFACE));
        fake.model().probe = Some(Probe::NoResult);
        assert_eq!((machine.check(), machine.status().lock), (Ok(()), Lock::Off));
        fake.model().probe = None;
        assert_eq!((machine.check(), machine.status().lock), (Ok(()), Lock::Ok));
        fake.model().probe = Some(Probe::NoResult);
        assert_eq!((machine.check(), machine.status().lock), (Ok(()), Lock::Ok));
        // IPv6 alone is broken: a good IPv4 does not hide it, and no result does not repair it.
        fake.model().probe = None;
        fake.fail(TEST_OF_V6, 1);
        let broken = Err(Fault::Lock(Error::new("self-test", 0)));
        assert_eq!((machine.check(), machine.status().lock), (broken, Lock::Broken));
        fake.model().probe = Some(Probe::NoResult);
        assert_eq!((machine.check(), machine.status().lock), (broken, Lock::Broken));
        fake.model().probe = None;
        assert_eq!((machine.check(), machine.status().lock), (Ok(()), Lock::Ok));
        // An unlock forgets all results, but not the interface.
        machine.unlock().unwrap();
        assert_eq!(machine.status(), Sys::default());
        machine.lock(true, false).unwrap();
        assert_eq!(machine.status().lock, Lock::Ok);
    }

    /// Rule 4 of DESIGN §4.4.2.
    #[test]
    fn a_good_result_from_before_a_full_lock_does_not_count() {
        for strict in [true, false] {
            let (fake, mut machine) = start();
            machine.lock(strict, true).unwrap();
            assert_eq!(machine.status().lock, Lock::Ok);
            fake.model().probe = Some(Probe::NoResult);
            machine.lock(strict, true).unwrap();
            assert_eq!(machine.status().lock, Lock::Off);
        }
    }

    #[test]
    fn a_result_counts_only_on_its_network_and_only_with_an_address() {
        let (fake, mut machine) = start();
        machine.lock(true, false).unwrap();
        let break_v6 = |machine: &mut Fake| {
            fake.model().has_v6 = true;
            fake.fail(TEST_OF_V6, 1);
            machine.check().unwrap_err();
            assert_eq!(machine.status().lock, Lock::Broken);
        };
        // Another network on the same interface, without IPv6.
        break_v6(&mut machine);
        fake.model().has_v6 = false;
        machine.set_interface(Some(INTERFACE));
        assert_eq!(machine.status().lock, Lock::Off);
        assert_eq!((machine.check(), machine.status().lock), (Ok(()), Lock::Ok));
        // The address goes away, and the network stays.
        break_v6(&mut machine);
        fake.model().has_v6 = false;
        assert_eq!((machine.check(), machine.status().lock), (Ok(()), Lock::Ok));
        // No lock at each tick.
        fake.take_calls();
        machine.tick(false).unwrap();
        machine.tick(false).unwrap();
        assert_eq!(count(&fake.take_calls(), is_load), 0);
        // No network.
        break_v6(&mut machine);
        machine.set_interface(None);
        assert_eq!((machine.check(), machine.status().lock), (Ok(()), Lock::Off));
    }

    /// Moves the clock. `Control` calls `tick` each 5 s.
    fn wait(fake: &FakeSystem, seconds: u64) {
        fake.model().now += Duration::from_secs(seconds);
    }

    #[test]
    fn no_test_result_for_60_s_is_a_broken_lock_without_a_new_lock() {
        for strict in [true, false] {
            let (fake, mut machine) = start();
            fake.model().probe = Some(Probe::NoResult);
            let want = Want { strict, ..on(&real(1), 1) };
            machine.reconcile(&want).unwrap();
            fake.take_calls();
            let ticks = |machine: &mut Fake, n| {
                for _ in 0..n {
                    wait(&fake, 5);
                    let _ = machine.tick(false);
                }
                machine.status().lock
            };
            assert_eq!([ticks(&mut machine, 11), ticks(&mut machine, 1), ticks(&mut machine, 5)], [Lock::Off, Lock::Broken, Lock::Broken]);
            assert!(machine.status().device);
            assert_eq!(count(&fake.take_calls(), is_load), 0);
            // Another network starts the time again, and without a network no time runs.
            machine.set_interface(None);
            assert_eq!(ticks(&mut machine, 20), Lock::Off);
            machine.set_interface(Some(INTERFACE));
            assert_eq!([ticks(&mut machine, 12), ticks(&mut machine, 1)], [Lock::Off, Lock::Broken]);
            // The first result ends it.
            fake.model().probe = None;
            machine.tick(false).unwrap();
            assert_agrees(&fake, &machine, &want);
        }
    }

    #[test]
    fn a_tick_finds_that_pf_is_off_and_starts_the_lock_at_once() {
        for want in [on(&real(1), 1), on_default(&real(1), 1)] {
            let (fake, mut machine) = start();
            machine.reconcile(&want).unwrap();
            fake.take_calls();
            fake.model().nexus_flows = 3;
            machine.tick(false).unwrap();
            assert!(machine.status().old_flows);
            // One family is sufficient: `pf` is on or off for both.
            let v4 = TESTS[0].clone();
            assert_eq!(fake.take_calls(), [Call::FilterState, v4.clone()]);
            // Another program ran `pfctl -d`. The kernel values stay the same.
            {
                let mut model = fake.model();
                (model.pf_enabled, model.nexus_flows) = (false, 0);
            }
            machine.tick(false).unwrap();
            let calls = fake.take_calls();
            let load = Call::PfLoad(rules(&fake, want.strict, want.lan));
            assert_eq!(calls[..5], [Call::FilterState, v4, Call::PfEmpty, load, Call::PfEnable]);
            assert_eq!(count(&calls, is_flush), 0);
            assert_agrees(&fake, &machine, &want);
        }
    }

    /// New user-space flows leave the Mac, and the packet test still passes (LO-8).
    #[test]
    fn a_tick_finds_that_the_kernel_gives_user_space_flows_and_starts_the_lock_at_once() {
        for want in [on(&real(1), 1), on_default(&real(1), 1)] {
            let (fake, mut machine) = start();
            machine.reconcile(&want).unwrap();
            fake.take_calls();
            fake.model().filter = Some(FilterState { pf: Some(true), netagent_off: Some(false), nexus_flows: Some(0) });
            assert_eq!(machine.tick(false), Err(Fault::Lock(Error::new("filter state", 0))));
            assert_eq!((machine.status().lock, count(&fake.take_calls(), is_load)), (Lock::Broken, 1));
            fake.model().filter = None;
            machine.tick(false).unwrap();
            assert_agrees(&fake, &machine, &want);
        }
    }

    #[test]
    fn a_look_or_a_check_on_an_open_mac_does_nothing() {
        let (fake, mut machine) = start();
        fake.model().others = vec![utun(3)];
        for _ in 0..2 {
            for look in [Fake::check, Fake::check_dns, Fake::publish_dns, Fake::check_others, |machine: &mut Fake| machine.tick(true)] {
                assert_eq!(look(&mut machine), Ok(()));
            }
            assert_eq!(fake.take_calls(), []);
            machine.lock(false, false).unwrap();
            machine.unlock().unwrap();
            fake.take_calls();
        }
    }

    // ---- Part O, DESIGN §5.7.3 ----

    #[test]
    fn a_new_utun_of_another_program_loads_the_rules_again_only_in_default_mode() {
        let (fake, mut machine) = start();
        let mut want = on_default(&real(1), 1);
        machine.reconcile(&want).unwrap();
        fake.take_calls();
        for others in [vec![utun(3)], vec![utun(3), utun(4)], vec![utun(4)], vec![]] {
            fake.model().others = others.clone();
            machine.check_others().unwrap();
            let rules = rules(&fake, false, true);
            assert_eq!((&rules.others, fake.take_calls()), (&others, vec![Call::PfLoad(rules.clone())]));
            assert_agrees(&fake, &machine, &want);
            // The next notification, with the same list.
            machine.check_others().unwrap();
            assert_eq!(fake.take_calls(), []);
        }
        // Rules that do not load are a broken lock, and the next look repairs them.
        fake.model().others = vec![utun(5)];
        fake.fail(is_load, 1);
        assert_eq!(machine.check_others(), Err(Fault::Lock(failed("pf_load"))));
        assert_eq!(machine.status(), Sys { lock: Lock::Broken, device: true, ..Sys::default() });
        machine.tick(false).unwrap();
        assert_agrees(&fake, &machine, &want);
        want.strict = true;
        machine.reconcile(&want).unwrap();
        fake.take_calls();
        fake.model().others = vec![utun(6)];
        machine.check_others().unwrap();
        assert_eq!(fake.take_calls(), []);
        assert_eq!(loaded(&fake), Some(rules(&fake, true, true)));
    }

    /// Without it, the other tunnel is blocked until the next notification comes (LO-12).
    #[test]
    fn a_check_finds_a_new_utun_of_another_program_without_a_notification() {
        let (fake, mut machine) = start();
        let want = on_default(&real(1), 1);
        machine.reconcile(&want).unwrap();
        fake.model().others = vec![utun(3)];
        fake.take_calls();
        machine.check().unwrap();
        assert_eq!(count(&fake.take_calls(), is_load), 1);
        assert_agrees(&fake, &machine, &want);
        // An error is not lost, and it does not stop the look at the routes.
        fake.model().others = vec![utun(4)];
        fake.model().routes.clear();
        fake.fail(is_load, 1);
        assert_eq!(machine.check(), Err(Fault::Lock(failed("pf_load"))));
        assert_eq!(fake.model().routes.len(), 5);
        machine.tick(false).unwrap();
        assert_agrees(&fake, &machine, &want);
    }

    // ---- Routes and DNS, DESIGN §5.5 and §5.6 ----

    #[test]
    fn a_check_repairs_lost_routes_and_lost_dns_keys() {
        let (fake, mut machine) = start();
        let want = on(&real(1), 1);
        machine.reconcile(&want).unwrap();
        fake.take_calls();
        machine.check().unwrap();
        let looks: Vec<_> = fake.take_calls().into_iter().filter(|call| matches!(call, Call::RouteIsOurs(_))).collect();
        let all = destinations(&real(1));
        assert_eq!(looks, all.iter().map(|to| Call::RouteIsOurs(*to)).collect::<Vec<_>>());
        let ours = fake.model().name();
        let foreign = |to| BTreeMap::from([(to, None)]);
        let lost = Destination::HALVES.iter().map(|to| all.iter().filter(|other| *other != to).map(|to| (*to, ours)).collect());
        for routes in lost.chain([BTreeMap::new(), foreign(all[1]), foreign(all[4])]) {
            fake.model().routes = routes;
            machine.check().unwrap();
            assert_eq!(fake.model().routes, all.iter().map(|to| (*to, ours)).collect());
        }
        // A look that fails starts the repair too: nobody knows who has the route.
        fake.take_calls();
        fake.fail(|call| matches!(call, Call::RouteIsOurs(_)), 1);
        machine.check().unwrap();
        assert_eq!(count(&fake.take_calls(), |call| matches!(call, Call::RouteAdd(_))), 5);
        // An error at one route does not skip the next one.
        fake.model().routes.clear();
        fake.fail(|call| matches!(call, Call::RouteAdd(_)), 1);
        assert_eq!(machine.check(), Err(Fault::Device(failed("route_add"))));
        assert!(fake.model().routes.len() == 4 && machine.status().setup_failed);
        machine.check().unwrap();
        // Keys that are lost, and a look that fails.
        for times in [0, 1] {
            fake.take_calls();
            fake.model().dns = None;
            fake.fail(|call| matches!(call, Call::DnsIntact(_)), times);
            machine.check_dns().unwrap();
            assert_eq!(fake.take_calls(), [Call::DnsIntact(real(1)), Call::DnsPublish(real(1))]);
        }
        // Keys that are there, but another service is the primary one.
        machine.publish_dns().unwrap();
        assert_eq!(fake.take_calls(), [Call::DnsPublish(real(1))]);
        assert_agrees(&fake, &machine, &want);
    }

    const PUBLISH: Kind = |call| matches!(call, Call::DnsPublish(_));

    #[test]
    fn a_failed_dns_publish_keeps_the_device_and_the_next_tick_tries_again() {
        for want in [on(&real(1), 1), on_default(&real(1), 1)] {
            let (fake, mut machine) = start();
            // At the first device, at another device, and at a change of only the servers.
            let configs = [real(2), real(1), TunConfig { dns: vec![server(54)], ..real(1) }];
            for (config, sender) in configs.into_iter().zip(5..) {
                let want = Want { tunnel: Some((config, sender)), ..want.clone() };
                fake.fail(PUBLISH, 2);
                assert_eq!(machine.reconcile(&want), Err(Fault::Dns(failed("dns_publish"))));
                let failing = Sys { lock: Lock::Ok, device: true, dns_failed: true, ..Sys::default() };
                assert_eq!(machine.status(), failing);
                // The config counts as applied, and no key is left that names an old device.
                assert_eq!(tunnel_of(&fake), (fake.model().name(), 5, None, true, Some(sender)));
                assert_eq!(machine.reconcile(&want), Err(Fault::Dns(failed("dns_publish"))));
                assert_eq!((machine.tick(true), machine.status()), (Err(Fault::Dns(failed("dns_publish"))), failing));
                assert_eq!(machine.tick(true), Ok(()));
                assert_agrees(&fake, &machine, &want);
            }
        }
    }

    #[test]
    fn a_change_of_the_dns_servers_with_a_route_that_fails_is_not_applied_and_the_next_tick_repairs_it() {
        let (fake, mut machine) = start();
        machine.reconcile(&on(&real(1), 1)).unwrap();
        let want = on(&TunConfig { dns: vec![server(54), server(55)], ..real(1) }, 2);
        // A hostile network has a route to one of the servers, and it does not go away.
        fake.model().routes.insert(Destination::host(server(54)), None);
        fake.fail(|call| matches!(call, Call::RouteDelete(to) if to.addr() == server(54)), 1);
        assert!(matches!(machine.reconcile(&want), Err(Fault::Device(_))));
        assert!(machine.status().setup_failed && fake.model().routes[&Destination::host(server(54))].is_none());
        // The core tries again before the tick. The state still has the fault.
        machine.reconcile(&want).unwrap();
        assert!(machine.status().setup_failed);
        machine.tick(true).unwrap();
        assert_agrees(&fake, &machine, &want);
    }

    #[test]
    fn an_error_at_one_repair_does_not_stop_the_others_and_the_next_tick_tries_again() {
        let (fake, mut machine) = start();
        let want = on(&real(1), 1);
        let lose_all = || {
            let mut model = fake.model();
            (model.routes, model.dns) = (BTreeMap::new(), None);
        };
        let repaired = || {
            let model = fake.model();
            (model.routes.len(), model.dns.is_some())
        };
        machine.reconcile(&want).unwrap();
        // No route works, but DNS does.
        lose_all();
        fake.fail(|call| matches!(call, Call::RouteAdd(_)), 5);
        assert_eq!(machine.check(), Err(Fault::Device(failed("route_add"))));
        assert_eq!(repaired(), (0, true));
        machine.tick(false).unwrap();
        assert_agrees(&fake, &machine, &want);
        // The keys, from a check and from a store notification.
        for look in [Fake::check, Fake::check_dns] {
            fake.model().dns = None;
            fake.fail(PUBLISH, 1);
            assert_eq!(look(&mut machine), Err(Fault::Dns(failed("dns_publish"))));
            machine.tick(false).unwrap();
            assert_agrees(&fake, &machine, &want);
        }
        // After a repair, a tick does not look again.
        fake.take_calls();
        machine.tick(false).unwrap();
        assert_eq!(count(&fake.take_calls(), |call| matches!(call, Call::RouteIsOurs(_) | Call::DnsIntact(_))), 0);
        // A step of the lock that stays broken does not stop the repair.
        lose_all();
        fake.fail(PF[3], usize::MAX);
        assert_eq!(machine.check(), Err(Fault::Lock(failed("pf_main_anchor"))));
        assert_eq!(repaired(), (5, true));
        // The same for the second try of the tick.
        fake.model().dns = None;
        fake.fail(PUBLISH, 1);
        machine.check_dns().unwrap_err();
        fake.model().pf_enabled = false;
        assert_eq!(machine.tick(false), Err(Fault::Lock(failed("pf_main_anchor"))));
        assert!(fake.model().dns.is_some());
    }

    #[test]
    fn each_dns_server_has_its_route_and_its_look() {
        let (fake, mut machine) = start();
        let config = TunConfig { dns: vec![server(53), server(54)], ..real(1) };
        machine.reconcile(&on(&config, 1)).unwrap();
        assert_eq!(fake.model().routes.len(), 6);
        fake.model().routes.insert(Destination::host(server(54)), None);
        machine.check().unwrap();
        assert!(fake.model().routes[&Destination::host(server(54))].is_some());
    }

    #[test]
    fn a_broken_lock_does_not_stop_the_tunnel_or_its_repair() {
        for want in [on(&real(1), 1), on_default(&real(1), 1)] {
            let (fake, mut machine) = start();
            fake.model().probe = Some(Probe::Broken);
            let broken = Err(Fault::Lock(Error::new("self-test", 0)));
            assert_eq!(machine.reconcile(&want), broken);
            assert_eq!(machine.status(), Sys { lock: Lock::Broken, device: true, ..Sys::default() });
            {
                let mut model = fake.model();
                (model.routes, model.dns) = (BTreeMap::new(), None);
            }
            assert_eq!(machine.check(), broken);
            assert_tunnel(&fake, &want);
            // The same for the lock before Replace, after another program emptied the anchor.
            fake.model().rules = None;
            let want = Want { tunnel: Some((real(2), 2)), ..want };
            assert_eq!(machine.reconcile(&want), broken);
            fake.model().probe = None;
            machine.check().unwrap();
            assert_agrees(&fake, &machine, &want);
        }
    }

    #[test]
    fn a_foreign_route_is_deleted_and_our_own_route_is_kept() {
        let (fake, mut machine) = start();
        let half = Destination::HALVES[0];
        fake.model().routes.insert(half, None);
        // The same DNS server two times: the second `EEXIST` is our own route.
        let config = TunConfig { dns: vec![server(53), server(53)], ..real(1) };
        machine.reconcile(&on(&config, 1)).unwrap();
        assert_agrees(&fake, &machine, &on(&config, 1));
        let calls = fake.take_calls();
        let repair = [Call::RouteAdd(half), Call::RouteIsOurs(half), Call::RouteDelete(half), Call::RouteAdd(half)];
        assert!(calls.windows(4).any(|calls| calls == repair));
        assert_eq!(count(&calls, |call| matches!(call, Call::RouteDelete(_))), 1);
    }

    const LIMIT: Error = Error::new("limit of route repairs", 0);

    #[test]
    fn after_three_route_repairs_in_60_s_there_is_no_repair_for_60_s() {
        let (fake, mut machine) = start();
        machine.reconcile(&on(&real(1), 1)).unwrap();
        let mut steal_and_check = |seconds| {
            let half = Destination::HALVES[0];
            let mut model = fake.model();
            model.now += Duration::from_secs(seconds);
            model.routes.insert(half, None);
            drop(model);
            let result = machine.check();
            assert!(fake.model().is_closed() && machine.status().device);
            assert_eq!((result.is_ok(), machine.status().setup_failed), (fake.model().routes[&half].is_some(), result.is_err()));
            result
        };
        let limit = Err(Fault::Device(LIMIT));
        // Three repairs in more than 60 s are not too many: 0, 50, 70. The fourth at 90 is the third since 50.
        assert_eq!([0, 50, 20, 20].map(&mut steal_and_check), [Ok(()); 4]);
        // 60 s from the last repair, also if the first one is older.
        assert_eq!([1, 58].map(&mut steal_and_check), [limit; 2]);
        assert_eq!([1, 0, 0, 0].map(&mut steal_and_check), [Ok(()), Ok(()), Ok(()), limit]);
    }

    #[test]
    fn four_foreign_routes_are_one_repair_and_the_fourth_one_in_60_s_closes_a_first_device() {
        let (fake, mut machine) = start();
        let steal = || fake.model().routes.extend(Destination::HALVES.map(|half| (half, None)));
        // Only a device without an old one counts: in Replace, the routes of the old device move in the same way.
        for n in 1..=3 {
            steal();
            machine.reconcile(&on(&real(n), 1)).unwrap();
            assert_agrees(&fake, &machine, &on(&real(n), 1));
            for n in 4..=6 {
                steal();
                machine.reconcile(&on(&real(n), 1)).unwrap();
                assert_agrees(&fake, &machine, &on(&real(n), 1));
            }
            machine.unlock().unwrap();
        }
        steal();
        let want = on(&real(4), 1);
        assert_eq!(machine.reconcile(&want), Err(Fault::Device(LIMIT)));
        assert_eq!(tunnel_of(&fake), (None, 4, None, false, None));
        assert_eq!(fake.model().rules, Some(LOCKED));
        wait(&fake, 60);
        machine.reconcile(&want).unwrap();
        assert_agrees(&fake, &machine, &want);
    }

    // ---- Unlock and a new daemon ----

    #[test]
    fn unlock_runs_all_steps_and_an_unlock_of_an_open_mac_does_nothing() {
        let (fake, mut machine) = start();
        let steps = [Call::LinkDetach, Call::DnsWithdraw, Call::UtunClose, Call::PfClear, Call::PfEmpty];
        // At the start nobody knows if rules are left from before.
        machine.reconcile(&OFF).unwrap();
        assert_eq!(fake.take_calls(), steps);
        machine.reconcile(&OFF).unwrap();
        assert_eq!(fake.take_calls(), []);
        machine.reconcile(&on(&real(1), 1)).unwrap();
        fake.take_calls();
        fake.fail(|call| matches!(call, Call::DnsWithdraw), 1);
        machine.reconcile(&OFF).unwrap();
        assert_eq!(fake.take_calls(), steps);
        assert_eq!(machine.status(), Sys::default());
        let model = fake.model();
        assert!(model.rules.is_none() && model.device.is_none() && model.dns.is_none() && model.routes.is_empty());
    }

    #[test]
    fn unlock_tries_two_times_and_then_reports_the_rules_that_are_left() {
        let empty: Kind = |call| matches!(call, Call::PfEmpty);
        // `pfctl` fails, or is too slow, one time and always.
        for (kind, step, times, works) in [
            (is_clear as Kind, "pf_clear", 1, true),
            (is_clear, "pf_clear", 9, false),
            (empty, "pf_empty", 1, true),
            (empty, "pf_empty", 9, false),
        ] {
            let (fake, mut machine) = start();
            machine.lock(true, false).unwrap();
            fake.take_calls();
            fake.fail(kind, times);
            let result = machine.unlock();
            assert_eq!(result, if works { Ok(()) } else { Err(Fault::Unlock(failed(step))) });
            assert_eq!(machine.status(), Sys { unlock_failed: !works, ..Sys::default() });
            let calls = fake.take_calls();
            assert_eq!([count(&calls, is_clear), count(&calls, empty)], [2, 2]);
            // The next `reconcile` tries again.
            fake.repair();
            machine.reconcile(&OFF).unwrap();
            assert_eq!((loaded(&fake), machine.status()), (None, Sys::default()));
        }
    }

    #[test]
    fn an_empty_anchor_is_an_open_lock_whatever_the_clear_returned() {
        let (fake, mut machine) = start();
        fake.fail(is_clear, usize::MAX);
        assert_eq!(machine.unlock(), Ok(()));
        assert_eq!(count(&fake.take_calls(), is_clear), 1);
    }

    /// Ends the daemon: the kernel and `configd` remove all but `pf` (DESIGN §5.12).
    fn crash(model: &mut Model) {
        (model.device, model.old, model.dns) = (None, None, None);
        (model.attached, model.reader, model.sender) = (None, false, None);
        model.routes.retain(|_, owner| owner.is_none());
    }

    #[test]
    fn a_new_daemon_replaces_the_rules_of_the_old_one() {
        let (fake, mut machine) = start();
        machine.reconcile(&on(&real(1), 1)).unwrap();
        crash(&mut fake.model());
        assert!(fake.model().rules.as_ref().unwrap().tunnel.is_some());
        fake.model().old_states = true;
        machine = restart(&fake);
        machine.lock(true, false).unwrap();
        assert_agrees(&fake, &machine, &NO_TUNNEL);
    }

    // ---- A lock that stops the VPN itself, DESIGN §5.7.6 ----

    fn set_answers(fake: &FakeSystem, accepted: u64, sent: u64, refused: u64) {
        fake.model().set_answers(accepted, sent, refused);
    }

    /// The proof of test 1: three own packets that `pf` did not count, and then a test packet that it counted.
    const NO_GROUP: [Call; 4] = [OWN, OWN, OWN, Call::Probe(Family::V4, INTERFACE)];

    #[test]
    fn without_packets_that_pf_refused_the_rules_stay_whatever_the_tunnel_does() {
        for want in [on(&real(1), 1), on_default(&real(1), 1)] {
            // No packet in, then blocked packets without packets out, then one too few, then a counter that nobody can read.
            for (sent, refused) in [(0, 0), (900, 0), (0, 900), (19, 900), (900, 19)] {
                let (fake, mut machine) = start();
                machine.reconcile(&want).unwrap();
                set_answers(&fake, 0, sent, refused);
                fake.take_calls();
                for _ in 0..12 {
                    wait(&fake, 5);
                    machine.tick(true).unwrap();
                }
                machine.check().unwrap();
                assert_eq!(count(&fake.take_calls(), is_clear), 0, "{sent} {refused}");
                assert_agrees(&fake, &machine, &want);
            }
            let (fake, mut machine) = start();
            machine.reconcile(&want).unwrap();
            fake.fail(|call| matches!(call, Call::PfCounters), usize::MAX);
            machine.tick(true).unwrap();
            assert_agrees(&fake, &machine, &want);
        }
    }

    #[test]
    fn blocked_answers_and_no_accepted_one_remove_the_rules_one_time_in_default_mode() {
        let (fake, mut machine) = start();
        let want = on_default(&real(1), 1);
        machine.reconcile(&want).unwrap();
        set_answers(&fake, 0, 20, 20);
        // Only a connected tunnel has answers.
        machine.tick(false).unwrap();
        assert_agrees(&fake, &machine, &want);
        fake.take_calls();
        let stopped = Err(Fault::Lock(STOPPED));
        assert_eq!(machine.tick(true), stopped);
        assert_eq!(fake.take_calls(), [Call::FilterState, TESTS[0].clone(), Call::PfCounters, Call::PfClear, Call::PfEmpty]);
        assert_eq!(machine.status(), Sys { lock: Lock::Broken, device: true, ..Sys::default() });
        assert_eq!(guard(&fake), Guard::RoutingOnly);
        assert!(!fake.model().pf_enabled);
        // The tunnel goes on. Nothing brings the rules back before the next try, and nothing tests what is not there.
        for _ in 0..11 {
            wait(&fake, 5);
            assert_eq!((machine.tick(true), machine.check(), machine.check_others()), (stopped, stopped, stopped));
            assert_eq!(machine.reconcile(&want), stopped);
            assert_tunnel(&fake, &want);
        }
        assert_eq!(count(&fake.take_calls(), |call| call.is_pf() && *call != Call::FilterState), 0);
    }

    #[test]
    fn after_the_first_accepted_answer_nobody_looks_again_for_this_device() {
        for want in [on(&real(1), 1), on_default(&real(1), 1)] {
            let (fake, mut machine) = start();
            machine.reconcile(&want).unwrap();
            set_answers(&fake, 1, 900, 900);
            machine.tick(true).unwrap();
            fake.take_calls();
            set_answers(&fake, 0, 900, 900);
            machine.tick(true).unwrap();
            assert_eq!(count(&fake.take_calls(), |call| matches!(call, Call::PfCounters)), 0);
            assert_agrees(&fake, &machine, &want);
            // A new device starts again.
            let want = Want { tunnel: Some((real(2), 2)), ..want };
            machine.reconcile(&want).unwrap();
            set_answers(&fake, 0, 900, 900);
            assert_eq!(machine.tick(true), Err(Fault::Lock(STOPPED)));
        }
    }

    #[test]
    fn own_packets_that_pf_does_not_count_remove_the_rules_in_default_mode() {
        let (fake, mut machine) = start();
        fake.model().own = Some(Probe::Broken);
        // At a connect: it goes on with routes only.
        assert_eq!(machine.lock(false, true), Err(Fault::Lock(STOPPED)));
        let calls = fake.take_calls();
        assert!(calls.ends_with(&[&NO_GROUP[..], &[Call::PfClear, Call::PfEmpty]].concat()), "{calls:?}");
        assert_eq!((machine.status().lock, loaded(&fake)), (Lock::Broken, None));
        // Each new device tries it one time more.
        let want = on_default(&real(1), 1);
        assert_eq!(machine.reconcile(&want), Err(Fault::Lock(STOPPED)));
        let calls = fake.take_calls();
        assert_eq!([count(&calls, is_load), count(&calls, is_clear)], [1, 1]);
        assert_tunnel(&fake, &want);
        // The 60 s check finds it too, if it starts later.
        fake.model().own = None;
        machine.set_interface(Some(INTERFACE));
        machine.check().unwrap();
        assert_agrees(&fake, &machine, &want);
        fake.model().own = Some(Probe::Broken);
        assert_eq!(machine.check(), Err(Fault::Lock(STOPPED)));
        assert_eq!(guard(&fake), Guard::RoutingOnly);
    }

    #[test]
    fn one_or_two_lost_own_packets_or_no_result_or_a_broken_self_test_are_no_proof() {
        for strict in [true, false] {
            let want = Want { strict, ..on(&real(1), 1) };
            for lost in 1..=2 {
                let (fake, mut machine) = start();
                fake.fail(PF[8], lost);
                machine.reconcile(&want).unwrap();
                assert_agrees(&fake, &machine, &want);
            }
            let (fake, mut machine) = start();
            fake.model().own = Some(Probe::NoResult);
            machine.reconcile(&want).unwrap();
            assert_agrees(&fake, &machine, &want);
            // `pf` went off, or its counters cannot be read, during the test: this is a broken lock, and the tick repairs it.
            fake.fail(PF[8], 3);
            fake.model().own = None;
            fake.take_calls();
            let v4: Kind = PF[6];
            // The self-test after the three own packets. LO-10 added one call before it.
            fake.fail_at(9);
            assert_eq!(machine.check(), Err(Fault::Lock(Error::new("self-test", 0))));
            let calls = fake.take_calls();
            assert_eq!([count(&calls, PF[8]), count(&calls, v4), count(&calls, is_clear)], [3, 2, 0], "{calls:?}");
            assert!(!machine.status().blocked);
            machine.tick(false).unwrap();
            assert_agrees(&fake, &machine, &want);
        }
    }

    #[test]
    fn the_lock_comes_back_at_a_network_change_at_a_new_device_at_a_connect_and_after_1_5_and_30_minutes() {
        let stop = |fake: &FakeSystem, machine: &mut Fake| {
            set_answers(fake, 0, 20, 20);
            assert_eq!(machine.tick(true), Err(Fault::Lock(STOPPED)));
            fake.model().old_states = true;
            fake.take_calls();
        };
        let want = on_default(&real(1), 1);
        type Event = fn(&mut Fake) -> Result<(), Fault>;
        let events: [Event; 3] = [
            |machine| {
                machine.set_interface(Some(INTERFACE));
                machine.check()
            },
            |machine| machine.reconcile(&on_default(&real(2), 2)),
            |machine| machine.lock(false, true),
        ];
        for (n, event) in events.into_iter().enumerate() {
            let (fake, mut machine) = start();
            machine.reconcile(&want).unwrap();
            // The tries start again at each event.
            for _ in 0..5 {
                stop(&fake, &mut machine);
                event(&mut machine).unwrap();
                // States of the open time end.
                assert_eq!(count(&fake.take_calls(), is_flush), 1);
                assert_agrees(&fake, &machine, &if n == 1 { on_default(&real(2), 2) } else { want.clone() });
                machine.reconcile(&want).unwrap();
            }
        }
        // The time, in steps of 5 s: the first tick at or after the wait.
        let (fake, mut machine) = start();
        machine.reconcile(&want).unwrap();
        for minutes in [1, 5, 30] {
            stop(&fake, &mut machine);
            for _ in 1..minutes * 12 {
                wait(&fake, 5);
                machine.tick(true).unwrap_err();
            }
            assert_eq!((count(&fake.take_calls(), is_load), machine.status().lock), (0, Lock::Broken), "{minutes}");
            wait(&fake, 5);
            machine.tick(true).unwrap();
            assert_agrees(&fake, &machine, &want);
        }
        // After the third try, only an event starts the next one, and then the time starts again with 1 minute.
        for event in events {
            stop(&fake, &mut machine);
            for _ in 0..1000 {
                wait(&fake, 300);
                machine.tick(true).unwrap_err();
            }
            assert_eq!(count(&fake.take_calls(), is_load), 0);
            event(&mut machine).unwrap();
            for minutes in [1, 5, 30] {
                stop(&fake, &mut machine);
                wait(&fake, 60 * minutes);
                machine.tick(true).unwrap();
                assert_eq!(machine.status().lock, Lock::Ok);
            }
            machine.reconcile(&want).unwrap();
        }
    }

    /// These rules only miss the device of another program, or have an old value of `lan`. They hold the internet traffic, and they stop
    /// nothing (LO-2).
    #[test]
    fn rules_that_name_the_device_stay_for_as_long_as_no_load_works() {
        for late in [false, true] {
            let (fake, mut machine) = start();
            let want = on_default(&real(1), 1);
            machine.reconcile(&want).unwrap();
            fake.model().late = late;
            fake.fail(is_load, usize::MAX);
            fake.model().others = vec![utun(3)];
            machine.check_others().unwrap_err();
            for _ in 0..12 {
                let _ = machine.reconcile(&Want { strict: true, ..want.clone() });
                let _ = machine.reconcile(&Want { lan: false, ..want.clone() });
                let _ = machine.reconcile(&want);
                wait(&fake, 5);
                let _ = (machine.tick(true), machine.check());
                assert_eq!((guard(&fake), machine.status().lock), (Guard::Closed, Lock::Broken));
                assert_tunnel(&fake, &want);
            }
            assert_eq!(count(&fake.take_calls(), is_clear), 0);
            fake.repair();
            machine.check().unwrap();
            assert_agrees(&fake, &machine, &want);
        }
    }

    /// The rules name the number of the device, and block its address: the kernel can give the same number again (LO-2).
    #[test]
    fn rules_with_the_number_of_the_device_and_another_address_go_away_too() {
        let (fake, mut machine) = start();
        fake.model().same_name = true;
        machine.reconcile(&on_default(&real(1), 1)).unwrap();
        fake.fail(is_load, usize::MAX);
        // Because of one equal address, the old device closes first.
        let want = on_default(&TunConfig { v6: real(1).v6, ..real(2) }, 2);
        machine.reconcile(&want).unwrap_err();
        assert_eq!(loaded(&fake).and_then(|rules| rules.tunnel).map(|tunnel| tunnel.name), fake.model().name());
        for guard_after in [Guard::Closed, Guard::RoutingOnly] {
            assert_eq!(guard(&fake), guard_after);
            wait(&fake, 5);
            machine.tick(true).unwrap_err();
        }
        assert_tunnel(&fake, &want);
    }

    /// A new connect is a new start: its first load that fails removes nothing, and its first lock has all steps (LO-2, LO-11).
    #[test]
    fn the_time_of_failed_loads_starts_again_after_an_unlock() {
        let (fake, mut machine) = start();
        let want = on_default(&real(1), 1);
        fake.fail(is_load, usize::MAX);
        machine.reconcile(&want).unwrap_err();
        wait(&fake, 60);
        machine.tick(true).unwrap_err();
        machine.unlock().unwrap();
        fake.take_calls();
        machine.lock(false, true).unwrap_err();
        machine.reconcile(&want).unwrap_err();
        let calls = fake.take_calls();
        assert_eq!((count(&calls, is_clear), count(&calls, is_flush)), (0, 1), "{calls:?}");
    }

    /// The rules of the old device block all packets of the new one, and `pfctl` loads nothing: E4 needs the tunnel. LO-2 changed the
    /// limit: it was three loads, which are 0.3 s.
    #[test]
    fn old_rules_that_cannot_be_replaced_go_away_only_in_default_mode_and_only_after_the_five_fast_repairs() {
        for late in [false, true] {
            let (fake, mut machine) = start();
            let want = on_default(&real(2), 2);
            machine.reconcile(&on_default(&real(1), 1)).unwrap();
            fake.model().late = late;
            fake.fail(is_load, usize::MAX);
            let fault = Err(Fault::Lock(failed_load(late)));
            let begin = fake.model().now;
            // The new device, and the first four repairs of `Control`: a short fault does not open the Mac.
            assert_eq!(machine.reconcile(&want), fault);
            for pause in [100, 200, 500, 1000, 1999] {
                fake.model().now += Duration::from_millis(pause);
                assert_eq!(machine.check(), fault);
                assert_eq!((guard(&fake), count(&fake.take_calls(), is_clear)), (Guard::Closed, 0));
            }
            fake.model().now += Duration::from_millis(1);
            for _ in 0..4 {
                assert_eq!(machine.check(), fault);
                assert_eq!((machine.status().lock, guard(&fake)), (Lock::Broken, Guard::RoutingOnly));
                assert_tunnel(&fake, &want);
            }
            // No repair waits for a filter that cannot come.
            assert_eq!(fake.model().now, begin + FAST_REPAIRS);
            // Without a device nothing is stopped, and in strict mode the rules are the promise.
            fake.repair();
            machine.check().unwrap();
            assert_agrees(&fake, &machine, &want);
            machine.unlock().unwrap();
            for strict in [true, false] {
                machine.reconcile(&Want { strict, lan: true, ..NO_TUNNEL }).unwrap();
                fake.fail(is_load, 5);
                fake.model().pf_enabled = false;
                fake.take_calls();
                for _ in 0..5 {
                    wait(&fake, 5);
                    let _ = machine.tick(false);
                }
                assert_eq!((guard(&fake), count(&fake.take_calls(), is_clear)), (Guard::Closed, 0));
                machine.unlock().unwrap();
            }
            machine.reconcile(&on(&real(1), 1)).unwrap();
            fake.fail(is_load, usize::MAX);
            for _ in 0..4 {
                wait(&fake, 5);
                assert!(machine.reconcile(&on(&real(2), 2)).is_err() && machine.check().is_err());
            }
            assert_eq!(guard(&fake), Guard::Closed);
        }
    }

    /// The group is wrong, and the self-test cannot pass, for example because `pfctl -s labels` has another format. Then the own packets
    /// are never tested (LO-5).
    #[test]
    fn rules_without_a_proof_go_away_in_default_mode_if_the_core_finds_no_relay() {
        let want = on_default(&real(1), 1);
        let begin = |strict| {
            let (fake, mut machine) = start();
            (fake.model().own, fake.model().probe) = (Some(Probe::Broken), Some(Probe::Broken));
            let want = Want { strict, ..want.clone() };
            let _ = (machine.lock(strict, true), machine.reconcile(&want));
            fake.take_calls();
            (fake, machine)
        };
        let look = |fake: &FakeSystem, machine: &mut Fake, connected| {
            wait(fake, 5);
            let _ = machine.tick(connected);
            (guard_of_rules(fake), machine.status().lock)
        };
        let (closed, open) = ((true, Lock::Broken), (false, Lock::Broken));
        let (fake, mut machine) = begin(false);
        // A tunnel shows that the rules do not stop the VPN. After it, the time starts again.
        assert_eq!([true, true, false].map(|connected| look(&fake, &mut machine, connected)), [closed; 3]);
        assert_eq!(look(&fake, &mut machine, false), open);
        assert_eq!(count(&fake.take_calls(), PF[8]), 0);
        assert_tunnel(&fake, &want);
        // The waits of DESIGN §5.7.6: the lock comes back after 1 minute, and goes away again.
        assert_eq!([(); 11].map(|()| look(&fake, &mut machine, false)), [open; 11]);
        assert_eq!([(); 2].map(|()| look(&fake, &mut machine, false)), [closed, open]);
        // With a test that works, it stays.
        (fake.model().own, fake.model().probe) = (None, None);
        machine.set_interface(Some(INTERFACE));
        machine.check().unwrap();
        assert_agrees(&fake, &machine, &want);

        // Strict mode keeps its rules, and so does a tunnel that works.
        for (strict, connected) in [(true, false), (true, true), (false, true)] {
            let (fake, mut machine) = begin(strict);
            assert_eq!([(); 60].map(|()| look(&fake, &mut machine, connected)), [closed; 60]);
        }
        // A network without an answer is no proof.
        let (fake, mut machine) = begin(false);
        machine.set_interface(Some(INTERFACE));
        fake.model().probe = Some(Probe::NoResult);
        for _ in 0..60 {
            assert!(look(&fake, &mut machine, false).0);
        }
        // Without a device there is no VPN to stop, for example in recovery mode.
        let (fake, mut machine) = start();
        fake.model().probe = Some(Probe::Broken);
        machine.lock(false, true).unwrap_err();
        assert_eq!([(); 60].map(|()| look(&fake, &mut machine, false)), [closed; 60]);
    }

    /// Rules are in the anchor. The other two conditions of `Guard::Closed` do not count.
    fn guard_of_rules(fake: &FakeSystem) -> bool {
        fake.model().rules.is_some()
    }

    #[test]
    fn strict_mode_keeps_rules_that_stop_the_vpn_and_says_blocked() {
        let blocked = Sys { lock: Lock::Ok, device: true, blocked: true, ..Sys::default() };
        let want = on(&real(1), 1);
        // The group, at a connect and at a check.
        let (fake, mut machine) = start();
        fake.model().own = Some(Probe::Broken);
        assert_eq!(machine.lock(true, false), Err(Fault::Lock(STOPPED)));
        assert_eq!(machine.status(), Sys { device: false, ..blocked });
        assert_eq!(machine.reconcile(&want), Err(Fault::Lock(STOPPED)));
        for _ in 0..3 {
            wait(&fake, 60);
            assert_eq!((machine.tick(true), machine.check()), (Err(Fault::Lock(STOPPED)), Err(Fault::Lock(STOPPED))));
            assert_eq!((machine.status(), guard(&fake)), (blocked, Guard::Closed));
        }
        // Another network, which gives no result: the old one does not count (LO-13).
        fake.model().own = Some(Probe::NoResult);
        machine.set_interface(Some(INTERFACE));
        assert_eq!((machine.status().blocked, machine.check(), machine.status().blocked), (false, Ok(()), false));
        fake.model().own = None;
        machine.check().unwrap();
        assert_agrees(&fake, &machine, &want);
        // The answers. A test 1 that passes does not end it, and an accepted answer does.
        set_answers(&fake, 0, 20, 20);
        assert_eq!(machine.tick(true), Err(Fault::Lock(STOPPED)));
        assert_eq!((machine.check(), machine.status()), (Err(Fault::Lock(STOPPED)), blocked));
        assert_eq!((count(&fake.take_calls(), is_clear), guard(&fake)), (0, Guard::Closed));
        set_answers(&fake, 1, 21, 20);
        machine.tick(true).unwrap();
        assert_agrees(&fake, &machine, &want);
        // The user turns strict mode off: the VPN then works without the lock.
        set_answers(&fake, 0, 20, 20);
        machine.unlock().unwrap();
        machine.reconcile(&want).unwrap();
        fake.model().own = Some(Probe::Broken);
        machine.check().unwrap_err();
        assert_eq!(machine.reconcile(&on_default(&real(1), 1)), Err(Fault::Lock(STOPPED)));
        assert_eq!(machine.status(), Sys { lock: Lock::Broken, device: true, ..Sys::default() });
        assert_eq!(guard(&fake), Guard::RoutingOnly);
    }

    #[test]
    fn rules_that_stop_the_vpn_and_do_not_go_away_are_removed_at_the_next_tick() {
        let (fake, mut machine) = start();
        let want = on_default(&real(1), 1);
        machine.reconcile(&want).unwrap();
        fake.model().own = Some(Probe::Broken);
        fake.fail(is_clear, 2);
        assert_eq!(machine.check(), Err(Fault::Lock(failed("pf_clear"))));
        assert!(fake.model().rules.is_some());
        assert_eq!(machine.tick(false), Err(Fault::Lock(STOPPED)));
        assert_eq!((guard(&fake), machine.status().lock), (Guard::RoutingOnly, Lock::Broken));
        assert_tunnel(&fake, &want);
    }

    // ---- A fault at each call, and the log of DESIGN §5.11 ----

    /// One way through `Machine`: the state before it, then the call.
    struct Way {
        name: &'static str,
        before: fn(&FakeSystem, &mut Fake),
        run: fn(&mut Fake) -> Result<(), Fault>,
        want: Want<u32>,
    }

    fn ways() -> Vec<Way> {
        let (a, b, hold) = (on(&real(1), 1), on(&real(2), 2), on(&TunConfig::placeholder(), 3));
        let locked = |_: &FakeSystem, machine: &mut Fake| machine.lock(true, false).unwrap();
        let connected = |_: &FakeSystem, machine: &mut Fake| machine.reconcile(&on(&real(1), 1)).unwrap();
        let connected_default = |_: &FakeSystem, machine: &mut Fake| machine.reconcile(&on_default(&real(1), 1)).unwrap();
        vec![
            Way { name: "lock", before: |_, _| {}, run: |machine| machine.lock(true, false), want: NO_TUNNEL },
            Way {
                name: "lock with another main ruleset",
                before: |fake, _| fake.model().main_first = false,
                run: |machine| machine.lock(true, false),
                want: NO_TUNNEL,
            },
            Way { name: "lock and device", before: |_, _| {}, run: |machine| machine.reconcile(&on(&real(1), 1)), want: a.clone() },
            Way { name: "first device", before: locked, run: |machine| machine.reconcile(&on(&real(1), 1)), want: a.clone() },
            Way { name: "other device", before: connected, run: |machine| machine.reconcile(&on(&real(2), 2)), want: b },
            Way {
                name: "other device, default mode",
                before: connected_default,
                run: |machine| machine.reconcile(&on_default(&real(2), 2)),
                want: on_default(&real(2), 2),
            },
            Way {
                name: "the same address",
                before: connected,
                run: |machine| machine.reconcile(&on(&TunConfig { mtu: 1400, ..real(1) }, 2)),
                want: on(&TunConfig { mtu: 1400, ..real(1) }, 2),
            },
            Way {
                name: "foreign routes",
                before: |fake, machine| {
                    machine.lock(true, false).unwrap();
                    fake.model().routes.insert(Destination::HALVES[1], None);
                },
                run: |machine| machine.reconcile(&on(&real(1), 1)),
                want: a.clone(),
            },
            Way { name: "keep", before: connected, run: |machine| machine.reconcile(&on(&real(1), 1)), want: a.clone() },
            Way { name: "hold", before: connected, run: |machine| machine.reconcile(&on(&TunConfig::placeholder(), 3)), want: hold },
            Way {
                name: "other DNS servers",
                before: connected,
                run: |machine| machine.reconcile(&on(&TunConfig { dns: vec![server(54)], ..real(1) }, 2)),
                want: on(&TunConfig { dns: vec![server(54)], ..real(1) }, 2),
            },
            Way { name: "strict on", before: connected_default, run: |machine| machine.reconcile(&on(&real(1), 1)), want: a.clone() },
            Way {
                name: "strict off",
                before: connected,
                run: |machine| machine.reconcile(&on_default(&real(1), 1)),
                want: on_default(&real(1), 1),
            },
            Way {
                name: "another tunnel",
                before: |fake, machine| {
                    machine.reconcile(&on_default(&real(1), 1)).unwrap();
                    fake.model().others = vec![utun(3)];
                },
                run: Machine::check_others,
                want: on_default(&real(1), 1),
            },
            Way { name: "check", before: connected, run: Machine::check, want: a.clone() },
            Way {
                name: "check that repairs all",
                before: |fake, machine| {
                    machine.reconcile(&on(&real(1), 1)).unwrap();
                    let mut model = fake.model();
                    (model.dns, model.main_first, model.old_states) = (None, false, true);
                    model.routes.clear();
                    model.routes.insert(Destination::HALVES[0], None);
                },
                run: Machine::check,
                want: a.clone(),
            },
            Way {
                name: "tick with pf off",
                before: |fake, machine| {
                    machine.reconcile(&on(&real(1), 1)).unwrap();
                    fake.model().pf_enabled = false;
                },
                run: |machine| machine.tick(true),
                want: a,
            },
            Way { name: "unlock", before: connected, run: |machine| machine.reconcile(&OFF), want: OFF },
        ]
    }

    /// One failure of these calls needs no report: it has no result, its result does not count, or the same call repairs it.
    fn is_silent(call: &Call) -> bool {
        matches!(
            call,
            Call::LinkDetach
                | Call::UtunClose
                | Call::UtunCloseOld
                | Call::UtunSwap
                | Call::LinkSender(_)
                | Call::FilterState
                | Call::ProbeOwn(_)
                | Call::PfCounters
                | Call::DnsIntact(_)
                | Call::DnsWithdraw
                | Call::RouteDelete(_)
                | Call::PfClear
                | Call::PfEmpty
        )
    }

    fn warnings<'a>(lines: &'a [Line], step: &str) -> Vec<&'a Line> {
        lines.iter().filter(|line| line.level == Level::WARN && line.step.as_deref() == Some(step)).collect()
    }

    #[test]
    fn a_fault_at_each_call_of_each_way_has_one_line_is_reported_and_the_next_try_repairs_it() {
        for (way, late) in ways().iter().flat_map(|way| [(way, false), (way, true)]) {
            let mut faults = 0;
            for n in 0.. {
                let (fake, mut machine) = start();
                fake.model().late = late;
                (way.before)(&fake, &mut machine);
                let closed = fake.model().is_closed();
                fake.take_calls();
                fake.fail_at(n);
                let (result, lines) = log_of(|| (way.run)(&mut machine));
                // No line has an address of the tunnel, of a DNS server or of the self-test (DESIGN §5.11).
                assert!(lines.iter().all(|line| {
                    !["10.75.", "198.51.", "192.0.2.", "100.64.", "2001:", "fc00:"].iter().any(|text| line.text.contains(text))
                }));
                let calls = fake.take_calls();
                let Some(call) = calls.get(n) else {
                    // All calls had their fault. This run had none.
                    assert_eq!(result, Ok(()), "{}", way.name);
                    let expected = usize::from(way.name == "tick with pf off");
                    assert_eq!(lines.iter().filter(|line| line.level == Level::WARN).count(), expected, "{lines:?}");
                    break;
                };
                faults += 1;
                let context = format!("{}, fault {n} at {call:?}, late: {late}", way.name);
                if let Some(step) = call.step() {
                    let lines = warnings(&lines, step);
                    assert_eq!(lines.len(), 1, "{context}: {lines:?}");
                }
                // A question of the check or of the tick that fails starts the repair. The question after `EEXIST` is a step.
                let question = match way.name {
                    "tick with pf off" => n < 2,
                    name => name.starts_with("check") && matches!(call, Call::RouteIsOurs(_)),
                };
                assert!(result.is_err() || is_silent(call) || question, "{context}");
                assert!(
                    !matches!(result, Err(Fault::Device(_))) || way.want.strict || !call.is_pf(),
                    "{context}: a fault of pf in default mode"
                );
                let model = fake.model();
                assert!(model.old.is_none(), "{context}");
                if way.want.on {
                    assert!(model.is_closed() || !closed, "{context}: the fault opened a closed Mac");
                    let broken = matches!(result, Err(Fault::Lock(_)));
                    assert!(model.is_closed() || broken, "{context}: an open Mac without a fault of the lock");
                    let named = model.rules.as_ref().and_then(|rules| rules.tunnel).map(|tunnel| tunnel.name);
                    // Only rules that did not load can name a closed device: then the lock is broken.
                    assert!(named.is_none() || named == model.name() || machine.broken().is_some(), "{context}: part U without its device");
                    assert!(
                        model.dns.as_ref().is_none_or(|(name, _)| Some(*name) == model.name()),
                        "{context}: a DNS key names a closed device"
                    );
                    if matches!(result, Err(Fault::Device(_))) && !way.name.starts_with("check") && way.name != "other DNS servers" {
                        assert_eq!(model.sender, None, "{context}");
                    }
                } else {
                    assert!(model.rules.is_none() && model.device.is_none(), "{context}");
                }
                drop(model);
                // What `Control` does next.
                if machine.status().lock == Lock::Broken {
                    let result = machine.check();
                    assert!(matches!(result, Ok(()) | Err(Fault::Device(_))), "{context}: {result:?}");
                }
                // DNS waits for the next look at it.
                let result = machine.reconcile(&way.want);
                assert!(
                    result.is_ok() || (matches!(result, Err(Fault::Dns(_))) && matches!(call, Call::DnsPublish(_))),
                    "{context}: {result:?}"
                );
                if way.want.on {
                    assert_eq!(machine.check(), Ok(()), "{context}");
                    // An unknown filter state means unknown old flows until the next look.
                    machine.tick(false).unwrap();
                    assert_agrees(&fake, &machine, &way.want);
                }
            }
            assert!(faults > 0, "{}", way.name);
        }
    }

    #[test]
    fn the_same_fault_in_ten_ticks_has_one_line_and_its_end_has_one() {
        let kinds: [(Kind, &str); 9] = [
            (PF[0], "pf_load"),
            (PF[1], "pf_enable"),
            (PF[3], "pf_main_anchor"),
            (|call| matches!(call, Call::FilterState), "a sysctl is absent"),
            (PF[6], "self-test of IPv4"),
            (TEST_OF_V6, "self-test of IPv6"),
            (|call| matches!(call, Call::PfCounters), "pf_counters"),
            (|call| matches!(call, Call::RouteAdd(to) if *to == Destination::HALVES[2]), "route_add"),
            (PUBLISH, "dns_publish"),
        ];
        for (kind, step) in kinds {
            for want in [on(&real(1), 1), on_default(&real(1), 1)] {
                let (fake, mut machine) = start();
                machine.reconcile(&want).unwrap();
                let ((), lines) = log_of(|| {
                    let mut model = fake.model();
                    (model.dns, model.pf_enabled, model.routes) = (None, false, BTreeMap::new());
                    drop(model);
                    fake.fail(kind, usize::MAX);
                    for _ in 0..10 {
                        wait(&fake, 5);
                        let _ = machine.tick(true);
                        let _ = machine.check();
                    }
                });
                assert_eq!(warnings(&lines, step).len(), 1, "{step}: {lines:?}");
                // A repair at each tick has one line too.
                assert!(lines.iter().filter(|line| line.text.starts_with("lock ")).count() <= 2, "{step}: {lines:?}");
                let (result, lines) = log_of(|| {
                    fake.repair();
                    let _ = machine.tick(true);
                    machine.check()
                });
                assert_eq!(result, Ok(()), "{step}");
                assert!(
                    warnings(&lines, step).is_empty() && lines.iter().any(|line| line.text.starts_with("works step=")),
                    "{step}: {lines:?}"
                );
            }
        }
    }

    #[test]
    fn a_lock_an_unlock_both_tests_and_the_counters_have_a_line() {
        let (fake, mut machine) = start();
        let texts = |lines: Vec<Line>, start: &str| -> Vec<String> {
            lines.into_iter().map(|line| line.text).filter(|text| text.starts_with(start)).collect()
        };
        let (_, lines) = log_of(|| machine.reconcile(&on_default(&real(1), 1)).unwrap());
        assert!(
            ["pf_load", "self-test of IPv4", "self-test of IPv6", "probe_own", "route_add", "dns_publish", "attach"]
                .iter()
                .all(|step| lines.iter().any(|line| line.text == format!("works step={step}"))),
            "{lines:?}"
        );
        assert_eq!(texts(lines, "lock"), ["lock reason=start, connect or mode strict=false lan=true"]);
        let (_, lines) = log_of(|| restart(&FakeSystem::default()).start_open(true));
        assert_eq!(texts(lines, "start"), ["start without rules reason=the run before could not remove its rules"]);
        // A second one of the same kind has nothing new, only its reason.
        let (_, lines) = log_of(|| machine.lock(false, true).unwrap());
        assert_eq!(texts(lines, ""), ["lock reason=start, connect or mode strict=false lan=true", "works step=pf_empty"]);
        set_answers(&fake, 3, 7, 0);
        let (_, lines) = log_of(|| (machine.check().unwrap(), machine.check().unwrap()));
        assert_eq!(texts(lines, "counter"), ["counter label=ombra-tun packets_in=3 packets_out=7"]);
        // The next line comes at two times the packets, or at less after a load of the rules.
        let (_, lines) = log_of(|| {
            for (accepted, sent) in [(5, 13), (5, 14), (9, 20), (10, 20), (1, 1), (0, 0), (1, 0)] {
                set_answers(&fake, accepted, sent, 0);
                machine.check().unwrap();
            }
        });
        let counter = |accepted, sent| format!("counter label=ombra-tun packets_in={accepted} packets_out={sent}");
        assert_eq!(texts(lines, "counter"), [counter(5, 14), counter(10, 20), counter(1, 1), counter(1, 0)]);
        fake.model().probe = Some(Probe::NoResult);
        let (_, lines) = log_of(|| (machine.check().unwrap(), machine.check().unwrap()));
        assert_eq!(warnings(&lines, "self-test of IPv4, no result").len(), 1);
        fake.model().probe = None;
        machine.reconcile(&on_default(&real(2), 2)).unwrap();
        set_answers(&fake, 0, 20, 20);
        let (_, lines) = log_of(|| machine.tick(true).unwrap_err());
        assert_eq!(texts(lines, "the rules"), ["the rules stop the VPN step=answers in the tunnel code=0 strict=false"]);
        let (_, lines) = log_of(|| {
            wait(&fake, 60);
            machine.tick(false).unwrap();
            fake.model().own = Some(Probe::Broken);
            machine.check().unwrap_err()
        });
        assert_eq!(texts(lines.clone(), "lock"), ["lock reason=a new try of rules that stopped the VPN strict=false lan=true"]);
        assert_eq!(texts(lines, "the rules"), ["the rules stop the VPN step=own packets code=0 strict=false"]);
        let (_, lines) = log_of(|| machine.unlock().unwrap());
        assert_eq!(texts(lines, ""), ["unlock reason=the wish is off", "works step=dns_withdraw"]);
        // Strict mode finds the same at each check, and writes it one time. No result for 60 s has its own line.
        let (_, lines) = log_of(|| {
            machine.lock(true, false).unwrap_err();
            (machine.check().unwrap_err(), machine.check().unwrap_err())
        });
        assert_eq!(texts(lines, "the rules"), ["the rules stop the VPN step=own packets code=0 strict=true"]);
        machine.set_interface(Some(INTERFACE));
        fake.model().probe = Some(Probe::NoResult);
        let (_, lines) = log_of(|| {
            for _ in 0..30 {
                wait(&fake, 5);
                let _ = machine.tick(false);
            }
        });
        assert_eq!(warnings(&lines, "no test result for 60 s").len(), 1);
    }

    // ---- The property test ----

    /// xorshift64: the same steps for the same seed.
    struct Random(u64);

    impl Random {
        fn below(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % u64::try_from(n).unwrap()).try_into().unwrap()
        }

        fn one_in(&mut self, n: usize) -> bool {
            self.below(n) == 0
        }
    }

    const KINDS: [Kind; 20] = [
        is_load,
        |call| matches!(call, Call::PfLoad(rules) if rules.tunnel.is_none()),
        PF[1],
        is_flush,
        PF[3],
        PF[4],
        is_clear,
        PF[5],
        PF[7],
        PF[8],
        PF[9],
        |call| matches!(call, Call::PfCounters),
        Call::is_pf,
        is_open,
        |call| matches!(call, Call::RouteAdd(_)),
        |call| matches!(call, Call::RouteDelete(_)),
        |call| matches!(call, Call::RouteIsOurs(_)),
        PUBLISH,
        |call| matches!(call, Call::DnsIntact(_)),
        |call| matches!(call, Call::LinkAttach(_)),
    ];

    /// What the random walk saw, so that the test cannot pass with an empty walk.
    #[derive(Default, Debug)]
    struct Seen {
        closed: [usize; 2],
        routing_only: usize,
        open: usize,
        broken: usize,
        connected: usize,
        only_pf_failed: usize,
        refused: usize,
        unlock_failed: usize,
        waiting: usize,
        blocked: usize,
        removed: usize,
        no_result: usize,
        stale: usize,
        limit: usize,
        damaged: usize,
        strict_without_rules: usize,
        stopped: usize,
        started_open: usize,
        unproven: usize,
    }

    /// The part of `Control` that calls `Machine`, with a random user, core, network and other programs.
    struct Walk {
        random: Random,
        fake: FakeSystem,
        machine: Fake,
        want: Want<u32>,
        /// Another program or a restart of the Mac opened the Mac, and no lock closed it yet.
        opened: bool,
        /// This step had an explicit disconnect, a first strict lock that failed, or a start with the wish off.
        may_open: bool,
        /// This step has a reason to flush. The wish was off or the lock was broken before it, another program changed the
        /// rules, or the daemon is new.
        may_flush: bool,
        /// Default mode was wanted at a moment of this step, so the parts O and L are permitted.
        may_be_wide: bool,
        /// `pf` refused the answers of this step (test 2 of DESIGN §5.7.6).
        no_answers: bool,
        /// Part U of the rules in the anchor, if it is certain, and since when no load works (LO-2).
        certain: Option<Option<Tunnel>>,
        failing: Option<Instant>,
        /// The last load failed, and the time of the fast repairs was not over.
        is_short: bool,
        /// The mode changed before the call with this place in this step.
        switches: Vec<usize>,
        /// Since when each self-test for IPv4 is broken and no tick had a connected core (LO-5).
        broken_since: Option<Instant>,
        connected: bool,
        /// The mark of `Files::mark_open_start` in this boot (LO-3).
        marked: bool,
        seen: Seen,
    }

    impl Walk {
        fn new(seed: u64, seen: Seen) -> Self {
            let (fake, mut machine) = start();
            machine.unlock().unwrap();
            fake.take_calls();
            let (random, want) = (Random(seed), Want { strict: false, lan: true, ..OFF });
            Self {
                random,
                fake,
                machine,
                want,
                opened: false,
                may_open: false,
                may_flush: false,
                may_be_wide: true,
                no_answers: false,
                certain: None,
                failing: None,
                is_short: false,
                switches: Vec::new(),
                broken_since: None,
                connected: false,
                marked: false,
                seen,
            }
        }

        /// Plans faults for this step. Some stay for the next steps.
        fn plan_faults(&mut self) {
            self.fake.model().late = self.random.one_in(2);
            match self.random.below(8) {
                0..=2 => self.fake.repair(),
                3 | 4 => self.fake.fail_at(self.random.below(30)),
                5 => self.plan_kind(),
                _ => {}
            }
        }

        fn plan_kind(&mut self) {
            let times = [1, 1, 2, 3, usize::MAX][self.random.below(5)];
            self.fake.fail(KINDS[self.random.below(KINDS.len())], times);
        }

        fn set_interface(&mut self, index: Option<u32>) {
            self.machine.set_interface(index);
            self.fake.model().passed = false;
            self.broken_since = None;
        }

        /// After an attack of another program: all faults, but not an unknown filter state. This would hide the attack
        /// until the next check (OR-10).
        fn attack(&mut self, change: fn(&mut Model), look: fn(&mut Fake) -> Result<(), Fault>) {
            self.fake.repair();
            if self.random.one_in(2) {
                self.plan_kind();
            }
            {
                let mut model = self.fake.model();
                change(&mut model);
                model.probe = None;
            }
            // Without a network no packet can leave, and the self-test has no result.
            self.set_interface(Some(INTERFACE));
            self.opened = true;
            self.may_flush = true;
            let _ = look(&mut self.machine);
        }

        fn reconcile(&mut self) {
            let had_device = self.fake.model().device.is_some();
            let result = self.machine.reconcile(&self.want);
            let limit = result == Err(Fault::Device(LIMIT));
            self.seen.limit += usize::from(limit);
            let Some((config, _)) = self.want.tunnel.as_ref().filter(|_| self.want.on) else { return };
            // Only a fault that is not one of `pf` stops the tunnel. Hold does not start a dead reader again.
            if !limit && self.fake.model().failed_calls().all(Call::is_pf) && !(config.is_placeholder() && had_device) {
                let status = self.machine.status();
                let model = self.fake.model();
                // Strict mode also refuses a device that old rules can stop. Without a rule it must not (LO-1).
                if self.want.strict && (model.rules.is_some() || model.failed_calls().any(PF[5])) {
                    return;
                }
                assert!(!matches!(result, Err(Fault::Device(_) | Fault::Dns(_))) || status.dns_failed, "{result:?}");
                assert!(status.device && (self.want.strict || !status.blocked), "no tunnel, and only pf failed");
                let opened = model.calls.iter().any(is_open);
                assert!(!opened || model.guard() != Guard::Open, "the routes do not lead to the new device");
                let count = if self.want.strict { &mut self.seen.strict_without_rules } else { &mut self.seen.only_pf_failed };
                *count += usize::from(!model.failed.is_empty() && opened);
            }
        }

        /// DESIGN §6.3. Strict mode: a lock that is not proven opens the Mac again and takes the wish back.
        fn connect(&mut self) {
            self.want.on = true;
            let result = self.machine.lock(self.want.strict, self.want.lan);
            if self.want.strict && (result.is_err() || self.machine.status().lock != Lock::Ok) {
                self.want.on = false;
                self.may_open = true;
                let _ = self.machine.unlock();
                self.seen.refused += 1;
            }
        }

        fn disconnect(&mut self) {
            (self.want.on, self.want.tunnel) = (false, None);
            self.may_open = true;
            self.reconcile();
        }

        /// The core sends a config only while the wish is on (rule 3 of DESIGN §4.4.2).
        fn config(&mut self) {
            let last = self.want.tunnel.as_ref().map_or(real(1), |(config, _)| config.clone());
            let config = match self.random.below(8) {
                0 | 1 => TunConfig::placeholder(),
                2 => placeholder_with_block_list(),
                3 => last,
                4 => TunConfig { dns: [vec![], vec![server(54)], vec![server(53), server(54)]][self.random.below(3)].clone(), ..last },
                5 => TunConfig { mtu: 1400, ..real(1) },
                6 => real(1),
                _ => real(2),
            };
            let sender = self.want.tunnel.as_ref().map_or(1, |(_, sender)| sender + 1);
            self.want.tunnel = Some((config, sender));
            self.reconcile();
        }

        fn lan(&mut self) {
            self.want.lan = !self.want.lan;
            if self.want.on {
                self.reconcile();
            }
        }

        /// `set` with `strict` (DESIGN §4.4.1): without a proof it goes back to the rules of default mode.
        fn strict(&mut self) {
            let switch = |walk: &mut Self| {
                walk.want.strict = !walk.want.strict;
                let place = walk.fake.model().calls.len();
                walk.switches.push(place);
            };
            switch(self);
            if self.want.on {
                self.reconcile();
                let status = self.machine.status();
                if self.want.strict && (status.lock != Lock::Ok || status.blocked) {
                    switch(self);
                    self.reconcile();
                }
            }
        }

        fn network_change(&mut self) {
            let interface = [None, Some(INTERFACE), Some(INTERFACE), Some(INTERFACE + 1)][self.random.below(4)];
            {
                let mut model = self.fake.model();
                (model.has_v6, model.probe) = (self.random.one_in(2), self.random.one_in(4).then_some(Probe::NoResult));
            }
            self.set_interface(interface);
            let _ = self.machine.check_dns();
            let _ = self.machine.check_others();
            let _ = self.machine.check();
        }

        /// The 5 s tick of `Control` (DESIGN §5.3.5, §5.7.4).
        fn tick(&mut self, connected: bool) {
            self.fake.model().now += Duration::from_secs(5);
            let _ = self.machine.tick(connected);
            if self.want.on {
                if self.machine.status().lock == Lock::Broken {
                    let _ = self.machine.check();
                }
                self.reconcile();
            }
        }

        fn foreign_route(&mut self) {
            let n = self.random.below(5);
            let to = Destination::HALVES.get(n).copied().unwrap_or(Destination::host(server(53)));
            self.fake.model().routes.insert(to, None);
            let _ = self.machine.check();
        }

        /// `pf` forgets the group of the daemon, or knows it again.
        fn group(&mut self) {
            self.fake.model().own = self.random.one_in(3).then_some(Probe::Broken);
            let _ = self.machine.check();
        }

        fn answers(&mut self) {
            let accepted = u64::from(self.random.one_in(4));
            set_answers(&self.fake, accepted, 30, 30);
            (self.no_answers, self.connected) = (accepted == 0, true);
            let _ = self.machine.tick(true);
            if self.want.on && self.want.strict && self.machine.status().blocked && self.random.one_in(2) {
                set_answers(&self.fake, 1, 30, 30);
                let _ = self.machine.tick(true);
            }
        }

        fn others(&mut self) {
            let others = (0..3).filter(|_| self.random.one_in(2)).map(utun).collect();
            self.fake.model().others = others;
            let _ = self.machine.check_others();
        }

        /// The daemon dies, and in one of three cases also the Mac starts again. With a damaged settings file, `strict` counts as
        /// on and `lan` as off (N18).
        fn restart(&mut self) {
            self.may_flush = true;
            {
                let mut model = self.fake.model();
                crash(&mut model);
                (model.old_states, model.passed) = (true, false);
                if self.random.one_in(3) {
                    (model.rules, model.pf_enabled, model.main_first) = (None, false, true);
                    model.routes.clear();
                    (self.opened, self.marked) = (true, false);
                }
            }
            if self.random.one_in(3) {
                (self.want.strict, self.want.lan, self.may_be_wide) = (true, false, false);
                self.seen.damaged += 1;
            }
            self.new_machine();
            if self.want.on {
                let _ = self.machine.lock(self.want.strict, self.want.lan);
            } else {
                self.may_open = true;
                let _ = self.machine.unlock();
            }
        }

        fn new_machine(&mut self) {
            self.machine = restart(&self.fake);
            (self.want.tunnel, self.certain, self.failing, self.is_short, self.broken_since) = (None, None, None, false, None);
        }

        /// The one end of the daemon for rules that do not fit the device and do not go away. The next start is before the sandbox, where
        /// `pfctl` works (DESIGN §5.7.6, LO-3).
        fn start_open(&mut self) {
            self.fake.repair();
            crash(&mut self.fake.model());
            self.new_machine();
            (self.may_open, self.may_flush, self.marked) = (true, true, true);
            let _ = self.machine.start_open(self.want.lan);
            assert_eq!((loaded(&self.fake), count(&self.fake.model().calls, is_load)), (None, 0));
            self.seen.started_open += 1;
        }

        /// A fault of `pf` that stays, a new start in one of two cases, another exit, and some ticks.
        fn long_fault(&mut self) {
            self.fake.fail([is_load, Call::is_pf, PF[6]][self.random.below(3)], usize::MAX);
            if self.random.one_in(2) {
                self.restart();
            }
            self.config();
            for _ in 0..self.random.below(5) {
                self.tick(false);
            }
        }

        fn step(&mut self) {
            let status = self.machine.status();
            (self.may_open, self.no_answers, self.connected, self.may_be_wide) = (false, false, false, !self.want.strict);
            if self.want.on && self.machine.is_stuck() && !self.marked {
                return self.start_open();
            }
            self.may_flush = !self.want.on || status.lock == Lock::Broken;
            {
                // While `pf` runs without our rules in front, other rules can make states.
                let mut model = self.fake.model();
                model.old_states |= !self.want.on || model.bypass || (model.pf_enabled && !model.is_closed());
                model.bypass &= !self.random.one_in(4);
            }
            self.plan_faults();
            let on = self.want.on;
            match self.random.below(42) {
                0..=3 if !on => self.connect(),
                0 => self.disconnect(),
                1..=9 if on => self.config(),
                10 | 11 => {
                    self.fake.model().reader = false;
                    if on {
                        self.reconcile();
                    }
                }
                12 | 13 => self.lan(),
                14 | 15 => self.strict(),
                16 | 17 => self.network_change(),
                18..=20 => self.tick(false),
                21 => {
                    self.fake.model().now += Duration::from_secs(60);
                    let _ = self.machine.check();
                }
                22 => self.attack(|model| model.pf_enabled = false, |machine| machine.tick(false)),
                23 => self.attack(|model| (model.rules, model.old_states) = (None, true), |machine| machine.tick(false)),
                24 => self.attack(|model| (model.main_first, model.old_states) = (false, true), Machine::check),
                // More than one, because the limit of route repairs needs three in 60 s.
                25 | 35..=38 => self.foreign_route(),
                26 => {
                    self.fake.model().dns = None;
                    let _ = self.machine.check_dns();
                }
                27 => self.restart(),
                28 if on => {
                    // A config of the core comes before the look that would find the empty anchor.
                    self.attack(|model| (model.rules, model.old_states) = (None, true), |_| Ok(()));
                    self.config();
                    let _ = self.machine.tick(false);
                }
                29 => self.group(),
                30 | 31 => self.answers(),
                32 => self.others(),
                33 => {
                    // The time of the three tries, and of a test without a result.
                    let minutes = [1, 5, 30][self.random.below(3)];
                    self.fake.model().now += Duration::from_secs(60 * minutes);
                    self.tick(false);
                }
                34 if on => self.long_fault(),
                39 => self.attack(|model| (model.bypass, model.old_states) = (true, true), Machine::check),
                _ => {
                    let mut model = self.fake.model();
                    (model.nexus_flows, model.has_v6) = (u64::from(self.random.one_in(2)), self.random.one_in(2));
                }
            }
            self.may_be_wide |= !self.want.strict;
        }

        /// The rules of DESIGN §4.4.2 after each step. The three words are those of `fake::Guard`.
        ///
        /// - **Strict mode**: the Mac is `Closed`. Only another program or a restart of the Mac can open it, and then the lock says
        ///   `Broken` until a lock without a fault closed it.
        /// - **Default mode**: the Mac is `Closed`, or the lock says `Broken`. The rules go away after a proof of a counter of `pf`
        ///   (LO-5: also without a passed self-test, if the core has no tunnel). Loads that fail remove them exactly if a device is open,
        ///   it is not certain that the anchor has its part U, and the time of the five fast repairs is over (LO-2).
        /// - **Default mode**: no rule of ours stops the present device for longer than this time. The anchor is empty, or `pf` is off, or
        ///   part U names the device. Else `pfctl` could not remove the rules, and `is_stuck` tells it (LO-4).
        /// - In both modes `Ok` means: `Closed`, no old state, and a self-test that passed since the last full lock and the last
        ///   network change.
        fn check(&mut self) {
            let status = self.machine.status();
            let (failed, times, tested) = {
                let mut model = self.fake.model();
                (std::mem::take(&mut model.failed), std::mem::take(&mut model.times), std::mem::take(&mut model.tested))
            };
            let calls = self.fake.take_calls();
            let switches = std::mem::take(&mut self.switches);
            let mut model = self.fake.model();
            let (closed, strict) = (model.is_closed(), self.want.strict);
            // After a look at the rules that failed, nobody knows if other rules made states.
            let may_flush = self.may_flush || std::mem::take(&mut model.look_failed) || calls.iter().any(is_clear);
            assert!(model.old.is_none(), "an old device is open");
            for (n, call) in calls.iter().enumerate() {
                let was_strict = strict != (switches.iter().filter(|place| **place > n).count() % 2 == 1);
                match call {
                    Call::PfLoad(rules) if failed.contains(&n) => {
                        self.certain = self.certain.filter(|part| *part == rules.tunnel);
                        self.is_short = times[n] - *self.failing.get_or_insert(times[n]) < FAST_REPAIRS;
                        let must_go = !was_strict && rules.tunnel.is_some() && self.certain.is_none() && !self.is_short;
                        assert_eq!(calls.get(n + 1).is_some_and(is_clear), must_go, "failed loads and rules: {calls:?}");
                    }
                    Call::PfLoad(rules) => (self.certain, self.failing, self.is_short) = (Some(rules.tunnel), None, false),
                    // An unlock.
                    Call::UtunClose if n > 0 && calls[n - 1] == Call::DnsWithdraw => (self.certain, self.failing) = (None, None),
                    _ => {}
                }
                match tested.iter().find(|(place, _)| *place == n) {
                    Some((_, Probe::Broken)) => _ = self.broken_since.get_or_insert(times[n]),
                    Some(_) => self.broken_since = None,
                    None => {}
                }
                if !is_clear(call) || self.may_open {
                    continue;
                }
                assert!(self.may_be_wide, "strict mode removed the rules");
                let proof = match &calls[..n] {
                    [.., Call::PfClear, Call::PfEmpty] => true,
                    [.., Call::PfCounters] => self.no_answers,
                    // Looked at above.
                    [.., Call::PfLoad(_)] => true,
                    [.., Call::Probe(Family::V6, _)] => {
                        self.seen.unproven += 1;
                        !self.connected && self.broken_since.is_some_and(|since| times[n] - since >= FAST_REPAIRS)
                    }
                    before => before.len() >= 4 && before[before.len() - 4..].iter().map(Call::step).eq(NO_GROUP.iter().map(Call::step)),
                };
                assert!(proof, "no counter removed the rules: {calls:?}");
                self.seen.removed += 1;
            }
            if self.connected {
                self.broken_since = None;
            }
            let is_wide = |call: &Call| matches!(call, Call::PfLoad(rules) if rules.lan || !rules.others.is_empty());
            assert!(self.may_be_wide || !calls.iter().any(is_wide), "part O or L in strict mode");
            if !self.want.on {
                assert_eq!(status, Sys { unlock_failed: status.unlock_failed, ..Sys::default() });
                assert!(model.device.is_none() && model.sender.is_none() && model.dns.is_none());
                assert!(model.rules.is_none() || status.unlock_failed, "the app does not know that rules are left");
                assert!(self.may_open || calls.is_empty(), "a call on an open Mac");
                self.opened = false;
                self.seen.unlock_failed += usize::from(status.unlock_failed);
                return;
            }
            let broken = status.lock == Lock::Broken;
            if strict {
                // Rules that default mode removed are there again after the full lock of the switch, or this lock failed.
                assert!(closed || broken, "the Mac is open");
                assert!(closed || self.opened || calls.iter().any(is_load) || self.may_flush, "strict mode opened the Mac");
            } else {
                assert!(closed || broken, "an open Mac without a word");
            }
            assert!(status.lock != Lock::Ok || (closed && !model.old_states && model.passed && !model.bypass), "ok without a proof");
            assert!(broken || !model.old_states, "states from before the lock");
            assert!(may_flush || !calls.iter().any(is_flush), "a flush that only cuts the tunnel: {calls:?}");
            assert!(model.dns.as_ref().is_none_or(|(name, _)| Some(*name) == model.name()), "a DNS key names a closed device");
            assert!(!status.unlock_failed && (strict || !status.blocked));
            self.opened &= !closed;
            let named = model.rules.as_ref().and_then(|rules| rules.tunnel);
            if named.is_some() && named.map(|tunnel| tunnel.name) != model.name() {
                assert!(broken, "part U names a device that is not open");
                self.seen.stale += 1;
            }
            let present = model.device.as_ref().map(|open| Tunnel { name: open.name, v4: open.config.v4, v6: open.config.v6 });
            if !strict && present.is_some() && model.rules.is_some() && model.pf_enabled && named != present {
                assert!(self.is_short || self.machine.is_stuck(), "our rules stop the tunnel");
                self.seen.stopped += 1;
            }
            if status.device && !broken {
                let Device { name, config, .. } = model.device.as_ref().unwrap();
                assert_eq!(named, Some(Tunnel { name: *name, v4: config.v4, v6: config.v6 }));
                self.seen.connected += 1;
            }
            self.seen.closed[usize::from(strict)] += usize::from(closed);
            self.seen.routing_only += usize::from(model.guard() == Guard::RoutingOnly);
            self.seen.open += usize::from(model.guard() == Guard::Open);
            self.seen.broken += usize::from(broken);
            self.seen.blocked += usize::from(status.blocked);
            self.seen.no_result += usize::from(status.lock == Lock::Off);
            self.seen.waiting += usize::from(status.setup_failed && model.device.is_some());
        }

        /// Without faults, some ticks bring the Mac to exactly what is wanted.
        fn settle(&mut self) {
            self.fake.repair();
            {
                let mut model = self.fake.model();
                (model.nexus_flows, model.probe, model.own, model.bypass) = (0, None, None, false);
            }
            self.set_interface(Some(INTERFACE));
            self.may_open = !self.want.on;
            self.may_flush = true;
            if self.want.tunnel.as_ref().is_some_and(|(config, _)| config.is_placeholder()) && !self.machine.status().device {
                // Hold does not start a dead reader again. The next real config does.
                self.want.tunnel = Some((real(1), 1));
            }
            for _ in 0..3 {
                self.fake.model().now += Duration::from_secs(60);
                self.tick(false);
                let _ = self.machine.check();
                if self.want.on && self.machine.status().blocked {
                    set_answers(&self.fake, 1, 30, 30);
                    let _ = self.machine.tick(true);
                }
            }
            assert_eq!((self.machine.reconcile(&self.want), self.machine.check()), (Ok(()), Ok(())));
            if self.want.on {
                assert_agrees(&self.fake, &self.machine, &self.want);
            } else {
                assert_eq!((loaded(&self.fake), self.machine.status()), (None, Sys::default()));
            }
        }
    }

    #[test]
    fn no_random_event_with_random_faults_breaks_a_rule_of_the_lock_in_any_mode() {
        let mut seen = Seen::default();
        for seed in 1..=16_u64 {
            let mut walk = Walk::new(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15), seen);
            for step in 0..5000 {
                walk.step();
                walk.check();
                if step % 50 == 49 {
                    walk.settle();
                    walk.check();
                }
            }
            seen = walk.seen;
        }
        println!("{seen:?}");
        let rare = [
            seen.refused,
            seen.unlock_failed,
            seen.waiting,
            seen.open,
            seen.stale,
            seen.limit,
            seen.blocked,
            seen.removed,
            seen.no_result,
            seen.only_pf_failed,
            seen.damaged,
            seen.strict_without_rules,
            seen.stopped,
            seen.started_open,
            seen.unproven,
        ];
        assert!(
            seen.closed.iter().all(|n| *n > 10_000) && seen.connected > 15_000 && seen.broken > 2000 && seen.routing_only > 500,
            "{seen:?}"
        );
        assert!(rare.iter().all(|n| *n > 20), "{seen:?}");
    }
}
