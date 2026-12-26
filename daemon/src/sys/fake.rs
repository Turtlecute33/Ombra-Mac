//! The test double of `System` and of `Link`, and a recorder of the log (DESIGN §14.1). Only a build for the tests has it.

use super::{Anchor, Counter, Destination, Error, Family, FilterState, Probe, RuleSet, System, TunConfig, UtunName};
use crate::machine::Link;
use std::{
    collections::BTreeMap,
    fmt, io,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    os::{fd::OwnedFd, unix::net::UnixDatagram},
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, TryLockError},
    thread,
    time::{Duration, Instant},
};
use tracing::{
    Dispatch, Event, Level, Metadata, Subscriber,
    field::{Field, Visit},
    span,
};

/// One recorded call. `pf_begin`, `now`, `sleep`, `other_tunnels` and `Link::alive` change nothing, cannot fail and are not recorded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Call {
    PfLoad(RuleSet),
    PfEnable,
    PfFlushStates,
    PfMainAnchor,
    PfHasBypass,
    PfReloadMain,
    PfClear,
    PfEmpty,
    PfCounters,
    FilterState,
    Probe(Family, u32),
    ProbeOwn(u32),
    UtunOpen(TunConfig),
    UtunClose,
    UtunCloseOld,
    UtunSwap,
    RouteAdd(Destination),
    RouteDelete(Destination),
    RouteIsOurs(Destination),
    DnsPublish(TunConfig),
    DnsWithdraw,
    DnsIntact(TunConfig),
    LinkAttach(u32),
    LinkSender(Option<u32>),
    LinkDetach,
}

impl Call {
    /// The step in the log for a planned fault of this call. `None`: the call has no result, so it cannot fail.
    pub fn step(&self) -> Option<&'static str> {
        Some(match self {
            Self::PfLoad(_) => "pf_load",
            Self::PfEnable => "pf_enable",
            Self::PfFlushStates => "pf_flush_states",
            Self::PfMainAnchor => "pf_main_anchor",
            Self::PfHasBypass => "pf_has_bypass",
            Self::PfReloadMain => "pf_reload_main",
            Self::PfClear => "pf_clear",
            Self::PfEmpty => "pf_empty",
            Self::PfCounters => "pf_counters",
            // These three have no `Error`. `Machine` names the step.
            Self::FilterState => "a sysctl is absent",
            Self::Probe(Family::V4, _) => "self-test of IPv4",
            Self::Probe(Family::V6, _) => "self-test of IPv6",
            Self::ProbeOwn(_) => "probe_own",
            Self::UtunOpen(_) => "utun_open",
            Self::RouteAdd(_) => "route_add",
            Self::RouteDelete(_) => "route_delete",
            Self::RouteIsOurs(_) => "route_is_ours",
            Self::DnsPublish(_) => "dns_publish",
            Self::DnsWithdraw => "dns_withdraw",
            Self::DnsIntact(_) => "dns_intact",
            // The error of the `Link` is an `io::Error`, and `Machine` names it too.
            Self::LinkAttach(_) => "start of the reader",
            Self::UtunClose | Self::UtunCloseOld | Self::UtunSwap | Self::LinkSender(_) | Self::LinkDetach => return None,
        })
    }

    /// A call of `pfctl`, a sysctl or a test packet: a fault of the lock, never of the tunnel.
    pub fn is_pf(&self) -> bool {
        matches!(
            self,
            Self::PfLoad(_)
                | Self::PfEnable
                | Self::PfFlushStates
                | Self::PfMainAnchor
                | Self::PfHasBypass
                | Self::PfReloadMain
                | Self::PfClear
                | Self::PfEmpty
                | Self::PfCounters
                | Self::FilterState
                | Self::Probe(..)
                | Self::ProbeOwn(_)
        )
    }
}

/// Tells if a planned fault is for this call.
pub type Kind = fn(&Call) -> bool;

/// What new traffic can do in the model (DESIGN §4.4.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guard {
    /// Our rules are in the anchor, `pf` is on, and our anchor call is the first rule. No new flow goes around the tunnel,
    /// except what the parts O and L of these rules permit. This is the only state that `Lock::Ok` may name.
    Closed,
    /// Not closed, but each `/1` route leads to an open device of ours: normal traffic goes into the tunnel or is dropped. A
    /// program that binds to Wi-Fi, or a longer route of the network, goes around it.
    RoutingOnly,
    /// All else: normal traffic goes direct.
    Open,
}

/// An open device of the model.
pub struct Device {
    pub name: UtunName,
    pub config: TunConfig,
    /// The other end of the packet descriptor: what a test writes here comes out of the device.
    pub peer: UnixDatagram,
}

/// The small model of the Mac. A test can read and change each field between two steps.
pub struct Model {
    pub calls: Vec<Call>,
    /// The places in `calls` that a planned fault hit.
    pub failed: Vec<usize>,
    /// For each call: how many `/1` routes lead to an open device of ours before it. So it has each moment between two calls.
    pub halves: Vec<usize>,
    /// For each call: `now` at it.
    pub times: Vec<Instant>,
    /// The place in `calls` and the result of each `probe` for IPv4.
    pub tested: Vec<(usize, Probe)>,
    /// The rules in our anchor. `None`: the anchor is empty.
    pub rules: Option<RuleSet>,
    pub pf_enabled: bool,
    /// `anchor "com.apple/*"` is the first rule of the main ruleset.
    pub main_first: bool,
    /// The same for `/etc/pf.conf`: what `pf_reload_main` loads. False: another program changed the file.
    pub conf_first: bool,
    /// A translation rule of the main ruleset with `pass`: its packets go around our rules, and the test packets do not (LO-10).
    pub bypass: bool,
    /// The place in `calls` of the last `pf_begin`.
    pub begun: Option<usize>,
    /// States that our rules did not permit exist. Set it to see that a flush comes. A flush of an open Mac does not end it:
    /// new states can come after it.
    pub old_states: bool,
    /// The counters that are not 0. A load of the rules empties it. Without rules there is no counter.
    pub counters: Vec<Counter>,
    /// A self-test passed since the last full lock. The test sets it back at a network change.
    pub passed: bool,
    pub nexus_flows: u64,
    /// In place of the values that follow from the model.
    pub filter: Option<FilterState>,
    /// In place of the result that follows from the model.
    pub probe: Option<Probe>,
    /// The same for the test of the own packets. `Some(Broken)`: `pf` does not know the group of the daemon.
    pub own: Option<Probe>,
    /// The physical interface has a global IPv6 address.
    pub has_v6: bool,
    /// The `utun` devices of other programs.
    pub others: Vec<UtunName>,
    pub device: Option<Device>,
    /// The device before `device`, only during Replace.
    pub old: Option<Device>,
    /// The device of each route, or `None` for a route of another program.
    pub routes: BTreeMap<Destination, Option<UtunName>>,
    pub dns: Option<(UtunName, TunConfig)>,
    /// The device whose descriptor the `Link` has.
    pub attached: Option<UtunName>,
    /// The reader of the `Link` runs. Set it to false for a dead reader.
    pub reader: bool,
    /// The packet sender of the `Link`. A sender is a number in the tests.
    pub sender: Option<u32>,
    pub now: Instant,
    /// A planned fault comes after the work, with `ETIMEDOUT`: `pfctl` at its time limit can have changed the kernel. Only for
    /// `pf_load`, `pf_enable`, `pf_clear` and `route_add`.
    pub late: bool,
    /// `pf_empty`, `pf_main_anchor` or `pf_has_bypass` had a planned fault. The test sets it back.
    pub look_failed: bool,
    /// The next device gets the number 9 again, as from the kernel if no other device has it. Else each one gets a new number.
    pub same_name: bool,
    opened: u32,
    fail_at: Option<usize>,
    faults: Vec<(Kind, usize)>,
}

impl Model {
    pub fn guard(&self) -> Guard {
        if self.rules.is_some() && self.pf_enabled && self.main_first {
            Guard::Closed
        } else if self.our_halves() == Destination::HALVES.len() {
            Guard::RoutingOnly
        } else {
            Guard::Open
        }
    }

    pub fn is_closed(&self) -> bool {
        self.guard() == Guard::Closed
    }

    /// The name of the current device.
    pub fn name(&self) -> Option<UtunName> {
        self.device.as_ref().map(|device| device.name)
    }

    /// The counters of the tunnel rules: the accepted answers, the packets out, the blocked answers (DESIGN §5.7.6).
    pub fn set_answers(&mut self, accepted: u64, sent: u64, refused: u64) {
        let counter = |label, packets_in, packets_out| Counter { label, packets_in, packets_out };
        self.counters = vec![counter("ombra-tun", accepted, sent), counter("ombra-tun-in", refused, 0)];
    }

    /// The calls that a planned fault hit, since the last `take_calls`.
    pub fn failed_calls(&self) -> impl Iterator<Item = &Call> {
        self.failed.iter().map(|place| &self.calls[*place])
    }

    fn our_halves(&self) -> usize {
        Destination::HALVES.iter().filter(|to| self.routes.get(to).is_some_and(Option::is_some)).count()
    }
}

/// All clones share one model. So a test keeps one clone, and gives one to `Machine` as the `System` and one as the `Link`.
/// The calls of both are then in one list.
#[derive(Clone)]
pub struct FakeSystem(Arc<Mutex<Model>>);

impl Default for FakeSystem {
    /// A Mac without Ombra: no rules, `pf` off, the main ruleset of macOS, no device.
    fn default() -> Self {
        Self(Arc::new(Mutex::new(Model {
            calls: Vec::new(),
            failed: Vec::new(),
            halves: Vec::new(),
            times: Vec::new(),
            tested: Vec::new(),
            rules: None,
            pf_enabled: false,
            main_first: true,
            conf_first: true,
            bypass: false,
            begun: None,
            old_states: true,
            counters: Vec::new(),
            passed: false,
            nexus_flows: 0,
            filter: None,
            probe: None,
            own: None,
            has_v6: true,
            others: Vec::new(),
            device: None,
            old: None,
            routes: BTreeMap::new(),
            dns: None,
            attached: None,
            reader: false,
            sender: None,
            now: Instant::now(),
            late: false,
            look_failed: false,
            same_name: false,
            opened: 0,
            fail_at: None,
            faults: Vec::new(),
        })))
    }
}

impl FakeSystem {
    /// Only one guard can exist, also in one statement: read two fields through one guard, and drop it before a call of
    /// `Machine`. A second guard stops the test after 2 s. Without this limit the test would hang.
    pub fn model(&self) -> MutexGuard<'_, Model> {
        for _ in 0..2000 {
            match self.0.try_lock() {
                Ok(model) => return model,
                Err(TryLockError::Poisoned(model)) => return model.into_inner(),
                Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(1)),
            }
        }
        panic!("a second guard of the model is alive");
    }

    /// The calls since the last `take_calls`.
    pub fn take_calls(&self) -> Vec<Call> {
        let mut model = self.model();
        model.failed.clear();
        model.halves.clear();
        model.times.clear();
        model.tested.clear();
        model.begun = None;
        std::mem::take(&mut model.calls)
    }

    /// The n-th call from now fails one time. 0 is the next call.
    pub fn fail_at(&self, n: usize) {
        self.model().fail_at = Some(n);
    }

    /// The next `times` calls of one kind fail: `fail(|call| matches!(call, Call::PfLoad(_)), usize::MAX)`.
    pub fn fail(&self, kind: Kind, times: usize) {
        self.model().faults.push((kind, times));
    }

    /// Ends all planned faults.
    pub fn repair(&self) {
        let mut model = self.model();
        model.fail_at = None;
        model.faults.clear();
    }

    /// Records the call. A planned fault leaves the model as it is. A call without a result cannot fail, but it counts for
    /// `fail_at`.
    fn call(&self, call: Call) -> Result<MutexGuard<'_, Model>, Error> {
        let mut model = self.model();
        let planned = model.fail_at == Some(0);
        model.fail_at = model.fail_at.and_then(|n| n.checked_sub(1));
        let fault = model.faults.iter_mut().find(|(kind, left)| *left > 0 && kind(&call));
        let failed = fault.map(|(_, left)| *left -= 1).is_some() || planned;
        // Only a full lock has a load directly before the enable.
        model.passed &= !(call == Call::PfClear || (call == Call::PfEnable && matches!(model.calls.last(), Some(Call::PfLoad(_)))));
        let step = call.step().filter(|_| failed);
        let halves = model.our_halves();
        model.halves.push(halves);
        let now = model.now;
        model.times.push(now);
        let place = model.calls.len();
        model.failed.extend(step.map(|_| place));
        model.calls.push(call);
        step.map_or(Ok(model), |step| Err(Error::new(step, libc::EIO)))
    }

    /// The same for a call whose fault can also come after the work: the model to change, and the result to report.
    fn call_late(&self, call: Call) -> Result<(MutexGuard<'_, Model>, Result<(), Error>), Error> {
        match self.call(call) {
            Ok(model) => Ok((model, Ok(()))),
            Err(error) => {
                let late = Err(Error { code: libc::ETIMEDOUT, ..error });
                Some(self.model()).filter(|model| model.late).map(|model| (model, late)).ok_or(error)
            }
        }
    }

    /// The same for a look at the rules, with a note of the fault.
    fn look(&self, call: Call) -> Result<MutexGuard<'_, Model>, Error> {
        self.call(call).inspect_err(|_| self.model().look_failed = true)
    }

    /// The same for a call that cannot fail.
    fn record(&self, call: Call) -> MutexGuard<'_, Model> {
        self.call(call).unwrap_or_else(|_| self.model())
    }
}

const NO_DEVICE: Error = Error::new("fake: no device is open", 0);

fn covers(route: Destination, addr: IpAddr) -> bool {
    let bits = |addr: IpAddr| match addr {
        IpAddr::V4(addr) => u128::from(addr.to_bits()) << 96,
        IpAddr::V6(addr) => addr.to_bits(),
    };
    route.addr().is_ipv4() == addr.is_ipv4() && (bits(route.addr()) ^ bits(addr)) >> (128 - u32::from(route.prefix())) == 0
}

impl System for FakeSystem {
    fn pf_begin(&mut self) {
        let mut model = self.model();
        model.begun = Some(model.calls.len());
    }

    fn pf_load(&mut self, rules: &RuleSet) -> Result<(), Error> {
        let (mut model, result) = self.call_late(Call::PfLoad(rules.clone()))?;
        model.rules = Some(rules.clone());
        model.counters.clear();
        result
    }

    fn pf_enable(&mut self) -> Result<(), Error> {
        let (mut model, result) = self.call_late(Call::PfEnable)?;
        model.pf_enabled = true;
        result
    }

    fn pf_flush_states(&mut self) -> Result<(), Error> {
        let mut model = self.call(Call::PfFlushStates)?;
        model.old_states = !model.is_closed();
        Ok(())
    }

    fn pf_main_anchor(&mut self) -> Result<Anchor, Error> {
        let model = self.look(Call::PfMainAnchor)?;
        Ok(if model.main_first { Anchor::First } else { Anchor::NotFirst })
    }

    fn pf_has_bypass(&mut self) -> Result<bool, Error> {
        Ok(self.look(Call::PfHasBypass)?.bypass)
    }

    fn pf_reload_main(&mut self) -> Result<(), Error> {
        let mut model = self.call(Call::PfReloadMain)?;
        model.main_first = model.conf_first;
        Ok(())
    }

    /// After a fault, `pf` stays on: in `MacSystem` the release of the token is one more run of `pfctl`, and it can fail too (LO-4).
    fn pf_clear(&mut self) -> Result<(), Error> {
        let (mut model, result) = self.call_late(Call::PfClear)?;
        model.rules = None;
        model.pf_enabled &= result.is_err();
        result
    }

    fn pf_empty(&mut self) -> Result<bool, Error> {
        Ok(self.look(Call::PfEmpty)?.rules.is_none())
    }

    fn pf_counters(&mut self) -> Result<Vec<Counter>, Error> {
        let model = self.call(Call::PfCounters)?;
        Ok(if model.rules.is_some() { model.counters.clone() } else { Vec::new() })
    }

    /// The kernel looks only at the presence of custom rules, not at `pf_enabled` (XNU `pf_ioctl.c`). A planned fault gives
    /// three unknown values.
    fn filter_state(&mut self) -> FilterState {
        let Ok(model) = self.call(Call::FilterState) else {
            return FilterState::default();
        };
        let custom = Some(model.rules.is_some() || !model.main_first);
        model.filter.unwrap_or(FilterState { pf: custom, netagent_off: custom, nexus_flows: Some(model.nexus_flows) })
    }

    /// A planned fault gives `Broken`.
    fn probe(&mut self, family: Family, interface: u32) -> Probe {
        let failed = self.call(Call::Probe(family, interface)).is_err();
        let mut model = self.model();
        let result = match family {
            _ if failed => Probe::Broken,
            Family::V6 if !model.has_v6 => Probe::NoAddress,
            _ => model.probe.unwrap_or(if model.is_closed() { Probe::Ok } else { Probe::Broken }),
        };
        model.passed |= result == Probe::Ok;
        if family == Family::V4 {
            let place = model.calls.len() - 1;
            model.tested.push((place, result));
        }
        result
    }

    fn probe_own(&mut self, interface: u32) -> Probe {
        let Ok(model) = self.call(Call::ProbeOwn(interface)) else {
            return Probe::Broken;
        };
        model.own.unwrap_or(if model.is_closed() { Probe::Ok } else { Probe::Broken })
    }

    fn other_tunnels(&mut self) -> Vec<UtunName> {
        self.model().others.clone()
    }

    /// Each device gets a new number, so that a test finds an old name. It stops the test if one address would be on two
    /// devices.
    fn utun_open(&mut self, config: &TunConfig) -> Result<(UtunName, OwnedFd), Error> {
        let mut model = self.call(Call::UtunOpen(config.clone()))?;
        if model.old.is_some() {
            return Err(Error::new("fake: an old device is open", 0));
        }
        let shared = |open: &Device| open.config.v4 == config.v4 || open.config.v6 == config.v6;
        assert!(!model.device.as_ref().is_some_and(shared), "one address on two devices");
        let (peer, packets) = UnixDatagram::pair().map_err(|error| Error::io("socketpair", &error))?;
        packets.set_nonblocking(true).map_err(|error| Error::io("fcntl", &error))?;
        let name = UtunName(if model.same_name { 9 } else { 9 + model.opened });
        model.opened += 1;
        model.old = model.device.replace(Device { name, config: config.clone(), peer });
        Ok((name, packets.into()))
    }

    fn utun_close(&mut self) {
        let mut model = self.record(Call::UtunClose);
        let old = model.old.take();
        let closed = std::mem::replace(&mut model.device, old);
        close(&mut model, closed);
    }

    fn utun_close_old(&mut self) {
        let mut model = self.record(Call::UtunCloseOld);
        let closed = model.old.take();
        close(&mut model, closed);
    }

    fn utun_swap(&mut self) {
        let model = &mut *self.record(Call::UtunSwap);
        std::mem::swap(&mut model.device, &mut model.old);
    }

    fn route_add(&mut self, to: Destination) -> Result<(), Error> {
        let (mut model, result) = self.call_late(Call::RouteAdd(to))?;
        let name = model.name().ok_or(NO_DEVICE)?;
        if model.routes.contains_key(&to) {
            return result.and(Err(Error::new("fake: route_add", libc::EEXIST)));
        }
        model.routes.insert(to, Some(name));
        result
    }

    fn route_delete(&mut self, to: Destination) -> Result<(), Error> {
        let removed = self.call(Call::RouteDelete(to))?.routes.remove(&to);
        removed.map(|_| ()).ok_or(Error::new("fake: route_delete", libc::ESRCH))
    }

    fn route_is_ours(&mut self, to: Destination) -> Result<bool, Error> {
        let model = self.call(Call::RouteIsOurs(to))?;
        let best = model.routes.iter().filter(|(route, _)| if to.is_host() { covers(**route, to.addr()) } else { **route == to });
        Ok(best.max_by_key(|(route, _)| route.prefix()).is_some_and(|(_, owner)| owner.is_some() && *owner == model.name()))
    }

    fn dns_publish(&mut self, config: &TunConfig) -> Result<(), Error> {
        let mut model = match self.call(Call::DnsPublish(config.clone())) {
            Ok(model) => model,
            Err(error) => {
                self.model().dns = None;
                return Err(error);
            }
        };
        let name = model.name().ok_or(NO_DEVICE)?;
        model.dns = Some((name, config.clone()));
        Ok(())
    }

    /// The keys go away also after a fault, because the session ends.
    fn dns_withdraw(&mut self) -> Result<(), Error> {
        let withdrawn = self.call(Call::DnsWithdraw).map(|_| ());
        self.model().dns = None;
        withdrawn
    }

    fn dns_intact(&mut self, config: &TunConfig) -> Result<bool, Error> {
        let model = self.call(Call::DnsIntact(config.clone()))?;
        Ok(model.device.is_some() && model.dns == model.name().map(|name| (name, config.clone())))
    }

    fn now(&mut self) -> Instant {
        self.model().now
    }

    fn sleep(&mut self, time: Duration) {
        self.model().now += time;
    }
}

/// The kernel removes a device with its routes. It stops the test if the `Link` still has the descriptor: then the real device
/// would stay.
fn close(model: &mut Model, device: Option<Device>) {
    let Some(Device { name, .. }) = device else { return };
    assert_ne!(model.attached, Some(name), "Link::detach must come before the close");
    model.routes.retain(|_, owner| *owner != Some(name));
}

impl Link for FakeSystem {
    type Sender = u32;

    fn alive(&self) -> bool {
        self.model().reader
    }

    fn attach(&mut self, _device: OwnedFd, _v4: Ipv4Addr, _v6: Ipv6Addr, sender: &u32) -> io::Result<()> {
        let mut model = self.call(Call::LinkAttach(*sender)).map_err(|error| io::Error::from_raw_os_error(error.code))?;
        assert_eq!(model.attached, None, "Link::detach must come before a new device");
        (model.attached, model.reader, model.sender) = (model.name(), true, Some(*sender));
        Ok(())
    }

    fn set_sender(&mut self, sender: Option<&u32>) {
        self.record(Call::LinkSender(sender.copied())).sender = sender.copied();
    }

    fn detach(&mut self) {
        let mut model = self.record(Call::LinkDetach);
        (model.attached, model.reader, model.sender) = (None, false, None);
    }
}

/// One event of the log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub level: Level,
    /// The field `step`.
    pub step: Option<String>,
    /// The message, then each field as ` name=value`.
    pub text: String,
}

impl Visit for Line {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.text += &if field.name() == "message" { format!("{value:?}") } else { format!(" {field}={value:?}") };
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.text += &format!(" {field}={value}");
        if field.name() == "step" {
            self.step = Some(value.to_owned());
        }
    }
}

#[derive(Clone, Default)]
struct Recorder(Arc<Mutex<Vec<Line>>>);

impl Subscriber for Recorder {
    fn enabled(&self, _: &Metadata<'_>) -> bool {
        true
    }

    fn event(&self, event: &Event<'_>) {
        let mut line = Line { level: *event.metadata().level(), step: None, text: String::new() };
        event.record(&mut line);
        self.0.lock().unwrap_or_else(PoisonError::into_inner).push(line);
    }

    // The daemon has no span.
    fn new_span(&self, _: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }

    fn record(&self, _: &span::Id, _: &span::Record<'_>) {}
    fn record_follows_from(&self, _: &span::Id, _: &span::Id) {}
    fn enter(&self, _: &span::Id) {}
    fn exit(&self, _: &span::Id) {}
}

/// Runs `body`, and gives its result and all events of this thread in this time.
pub fn log_of<T>(body: impl FnOnce() -> T) -> (T, Vec<Line>) {
    /// While only one recorder exists, `tracing` asks only the thread that comes to an event first, and turns the event off for
    /// all threads if this one has no recorder. So a second one, which nobody uses, always exists.
    static SECOND: OnceLock<Dispatch> = OnceLock::new();
    SECOND.get_or_init(|| Dispatch::new(Recorder::default()));
    let recorder = Recorder::default();
    let result = tracing::subscriber::with_default(recorder.clone(), body);
    let lines = std::mem::take(&mut *recorder.0.lock().unwrap_or_else(PoisonError::into_inner));
    (result, lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::TEST_V4;

    const RULES: RuleSet = RuleSet { tunnel: None, others: Vec::new(), lan: false };

    /// A config that shares no address with the placeholder.
    fn other() -> TunConfig {
        TunConfig { v4: Ipv4Addr::new(10, 75, 76, 101), v6: Ipv6Addr::new(0x2001, 0xdb8, 1, 0, 0, 0, 0, 1), ..TunConfig::placeholder() }
    }

    #[test]
    fn the_fake_records_each_call_in_order_and_keeps_the_model() {
        let (mut fake, config) = (FakeSystem::default(), TunConfig::placeholder());
        let mut link = fake.clone();
        fake.pf_load(&RULES).unwrap();
        fake.pf_enable().unwrap();
        assert!(fake.model().is_closed());
        assert_eq!((fake.probe(Family::V4, 4), fake.probe_own(4)), (Probe::Ok, Probe::Ok));
        let (name, device) = fake.utun_open(&config).unwrap();
        fake.dns_publish(&config).unwrap();
        link.attach(device, config.v4, config.v6, &7).unwrap();
        assert!(link.alive() && fake.dns_intact(&config).unwrap());
        let (device, sender) = {
            let model = fake.model();
            (model.name(), model.sender)
        };
        assert_eq!((device, sender), (Some(name), Some(7)));
        let expected = [
            Call::PfLoad(RULES),
            Call::PfEnable,
            Call::Probe(Family::V4, 4),
            Call::ProbeOwn(4),
            Call::UtunOpen(config.clone()),
            Call::DnsPublish(config.clone()),
            Call::LinkAttach(7),
            Call::DnsIntact(config),
        ];
        assert_eq!(fake.take_calls(), expected);
        assert_eq!(fake.take_calls(), []);
    }

    #[test]
    fn a_planned_fault_hits_the_nth_call_or_a_kind_of_call() {
        let mut fake = FakeSystem::default();
        fake.fail_at(1);
        assert!(fake.pf_load(&RULES).is_ok() && fake.pf_enable().is_err() && fake.pf_enable().is_ok());
        assert!(fake.model().failed_calls().eq([&Call::PfEnable]));
        fake.fail(|call| matches!(call, Call::PfClear), 2);
        assert!(fake.pf_clear().is_err() && fake.pf_clear().is_err());
        // The closed rules stay in force: `pf` goes off only with a clear that works (LO-4).
        assert!(!fake.pf_empty().unwrap() && fake.model().is_closed());
        assert!(fake.pf_clear().is_ok() && fake.pf_empty().unwrap() && !fake.model().pf_enabled);
        fake.pf_enable().unwrap();
        fake.model().late = true;
        fake.fail(|call| matches!(call, Call::PfClear), 1);
        assert_eq!(fake.pf_clear().unwrap_err().code, libc::ETIMEDOUT);
        assert!(fake.model().pf_enabled);
        fake.model().late = false;
        fake.fail(|call| matches!(call, Call::PfLoad(_)), usize::MAX);
        assert!((0..5).all(|_| fake.pf_load(&RULES).is_err()) && fake.model().rules.is_none());
        fake.repair();
        assert!(fake.pf_load(&RULES).is_ok());
    }

    #[test]
    fn a_foreign_route_gives_eexist_and_a_longer_prefix_wins() {
        let (mut fake, half) = (FakeSystem::default(), Destination::HALVES[1]);
        let test = Destination::host(IpAddr::V4(TEST_V4));
        assert_eq!(fake.route_add(half), Err(NO_DEVICE));
        fake.utun_open(&TunConfig::placeholder()).unwrap();
        fake.model().routes.insert(half, None);
        assert_eq!(fake.route_add(half).unwrap_err().code, libc::EEXIST);
        assert_eq!(fake.route_is_ours(half), Ok(false));
        fake.route_delete(half).unwrap();
        fake.route_add(half).unwrap();
        assert_eq!(fake.route_is_ours(test), Ok(true));
        fake.model().routes.insert(test, None);
        assert_eq!(fake.route_is_ours(test), Ok(false));
        assert_eq!(fake.route_is_ours(Destination::HALVES[0]), Ok(false));
        fake.utun_close();
        assert_eq!(fake.model().routes.len(), 1);
    }

    #[test]
    fn the_guard_is_closed_routing_only_or_open() {
        let mut fake = FakeSystem::default();
        let seen = |fake: &FakeSystem| {
            let model = fake.model();
            (model.guard(), model.name())
        };
        assert_eq!(fake.model().guard(), Guard::Open);
        let (old, _) = fake.utun_open(&TunConfig::placeholder()).unwrap();
        for half in Destination::HALVES {
            assert_eq!(fake.model().guard(), Guard::Open);
            fake.route_add(half).unwrap();
        }
        assert_eq!(fake.model().guard(), Guard::RoutingOnly);
        // The routes of the old device hold the traffic too, until it closes.
        let (new, _) = fake.utun_open(&other()).unwrap();
        assert_eq!(seen(&fake), (Guard::RoutingOnly, Some(new)));
        assert_eq!(fake.route_is_ours(Destination::HALVES[0]), Ok(false));
        fake.utun_swap();
        assert_eq!((fake.route_is_ours(Destination::HALVES[0]), fake.model().name()), (Ok(true), Some(old)));
        fake.utun_swap();
        fake.utun_close();
        assert_eq!(seen(&fake), (Guard::RoutingOnly, Some(old)));
        fake.utun_open(&other()).unwrap();
        fake.utun_close_old();
        assert_eq!(fake.model().guard(), Guard::Open);
        fake.pf_load(&RULES).unwrap();
        fake.pf_enable().unwrap();
        assert_eq!(fake.model().guard(), Guard::Closed);
        fake.model().main_first = false;
        assert_eq!(fake.model().guard(), Guard::Open);
    }

    #[test]
    #[should_panic(expected = "Link::detach must come before the close")]
    fn a_device_that_the_link_still_holds_cannot_close() {
        let (mut fake, config) = (FakeSystem::default(), TunConfig::placeholder());
        let (_, device) = fake.utun_open(&config).unwrap();
        fake.clone().attach(device, config.v4, config.v6, &1).unwrap();
        fake.utun_open(&other()).unwrap();
        fake.utun_close_old();
    }

    #[test]
    #[should_panic(expected = "one address on two devices")]
    fn two_devices_cannot_have_one_address() {
        let mut fake = FakeSystem::default();
        fake.utun_open(&TunConfig::placeholder()).unwrap();
        let _ = fake.utun_open(&TunConfig { v6: other().v6, ..TunConfig::placeholder() });
    }

    #[test]
    fn the_recorder_gives_the_level_the_step_and_all_fields() {
        let ((), lines) = log_of(|| {
            tracing::warn!(step = "pf_load", code = 5, "failed");
            tracing::info!("unlock");
        });
        let line = |level, step: Option<&str>, text: &str| Line { level, step: step.map(str::to_owned), text: text.to_owned() };
        assert_eq!(lines, [line(Level::WARN, Some("pf_load"), "failed step=pf_load code=5"), line(Level::INFO, None, "unlock")]);
    }
}
