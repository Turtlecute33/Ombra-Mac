//! The only door to root calls (DESIGN §5.1): `trait System`, its real type and the values that cross it.
//!
//! Threads (DESIGN §4.2). Only the main thread uses `System`, `machine`, `files`, `sandbox::enter`, `ipc::listen`, and
//! `monitor` and `power`. Their methods can block (`pfctl` up to 6 s, and all runs of one call of `Machine` about 15 s), so no
//! callback calls them. The callbacks of `ipc::listen`, `monitor::watch` and `power::watch` run on the one `cf::Queue`: they copy
//! data and send one message to the main thread. Each thread can use `ipc::push`, an `ipc::Answer` and the packet helpers of
//! `utun`.
//!
//! `engine.rs`, `account.rs` and `bridge.rs` never use this module, because the later split into two processes cuts there
//! (F10). The only exception is `sys::utun::{keep, read, write, Read}` for the packets. A test searches these files for it.
//!
//! `[Pn]` in a comment marks an assumption that only a run as root can prove (DESIGN §15).

pub mod cf;
pub mod dns;
#[cfg(test)]
pub mod fake;
pub mod monitor;
pub mod pf;
pub mod power;
pub mod route;
pub mod utun;

use std::{
    ffi::{CStr, c_int},
    fmt, io,
    mem::offset_of,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    os::fd::{FromRawFd, OwnedFd},
    ptr, thread,
    time::{Duration, Instant},
};

/// The effective group of the daemon. The `pf` rules find the sockets of the daemon by it (DESIGN §5.2, §5.7.3).
pub const GROUP: libc::gid_t = 28514;
/// The `pf` anchor. The name puts our rules first, and the kernel counts it as custom (DESIGN §5.7.2).
pub const ANCHOR: &str = "com.apple/000.ombra";
/// The ID of our service in the dynamic store (DESIGN §5.6).
pub const DNS_SERVICE: &str = "6F6D6272-616D-4163-8A6E-6F6D62726164";
/// The documentation addresses and the port of the self-test (DESIGN §5.7.5).
pub const TEST_V4: Ipv4Addr = Ipv4Addr::new(192, 0, 2, 1);
pub const TEST_V6: Ipv6Addr = Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1);
pub const TEST_PORT: u16 = 9;

/// The one error type of the root part. It has only a fixed text and a number, so it can go to the log (DESIGN §5.11).
/// A caller can compare the number, for example `ENOENT` for the wish in `files.rs` and `EEXIST` of `route_add`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Error {
    /// The call or the step that failed, for example "pfctl -f". Never a text from outside, never an address.
    pub step: &'static str,
    /// An `errno`, the exit status of a child or an `SCError()`. 0: there is no number.
    pub code: i32,
}

impl Error {
    pub const fn new(step: &'static str, code: i32) -> Self {
        Self { step, code }
    }

    /// The `errno` of this thread. Call it directly after the system call that failed.
    pub fn last(step: &'static str) -> Self {
        Self::io(step, &io::Error::last_os_error())
    }

    pub fn io(step: &'static str, error: &io::Error) -> Self {
        Self::new(step, error.raw_os_error().unwrap_or(0))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.step, self.code)
    }
}

/// The name of a `utun` device. It holds only the number, so no other text can come into the rules (DESIGN §5.7.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct UtunName(u32);

impl UtunName {
    /// `None` for each text that is not `utun` and a decimal number.
    pub fn parse(name: &str) -> Option<Self> {
        let parsed = Self(name.strip_prefix("utun")?.parse().ok()?);
        // Refuses the other forms that `parse` accepts: "utun+9" and "utun09".
        (parsed.to_string() == name).then_some(parsed)
    }
}

impl fmt::Display for UtunName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "utun{}", self.0)
    }
}

/// What the daemon applies to the Mac for one tunnel. `control::tun_config` makes it from the `OsNetworkConfig` of the core
/// (`ipv4`, `ipv6.ip()`, `ipv6.prefix()`, `mtu`) and the DNS setting (DESIGN §5.6). It holds the tunnel addresses: never log
/// it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TunConfig {
    pub v4: Ipv4Addr,
    pub v6: Ipv6Addr,
    /// 0 to 128. The core checks it in its `Ipv6Network`.
    pub v6_prefix: u8,
    /// Empty: no DNS server, the mode `system`.
    pub dns: Vec<IpAddr>,
    pub mtu: u16,
}

impl TunConfig {
    /// The config that the core sends before it has a tunnel (DESIGN §5.3.5), with the values of `TunnelNetworkConfig::dummy`
    /// in `network_config.rs` of the core. `Control` also applies it if no device is open.
    pub fn placeholder() -> Self {
        Self {
            v4: Ipv4Addr::new(10, 75, 76, 77),
            v6: Ipv6Addr::new(0xfc00, 0xbbbb, 0xbbbb, 0xbb01, 0, 0, 0xc, 0x4c4d),
            v6_prefix: 128,
            dns: vec![IpAddr::V4(Ipv4Addr::new(10, 64, 0, 99))],
            mtu: 1280,
        }
    }

    /// Only the two addresses count. With a block list on, the placeholder of the core has another DNS server.
    pub fn is_placeholder(&self) -> bool {
        let Self { v4, v6, .. } = Self::placeholder();
        (self.v4, self.v6) == (v4, v6)
    }
}

/// All values of the rule text (DESIGN §5.7.3). There is no text in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleSet {
    /// Part U. `None` while no device exists.
    pub tunnel: Option<Tunnel>,
    /// Part O: the devices of other programs that pass. Empty in strict mode.
    pub others: Vec<UtunName>,
    /// Part L: local network access. False in strict mode.
    pub lan: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tunnel {
    pub name: UtunName,
    pub v4: Ipv4Addr,
    pub v6: Ipv6Addr,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    V4,
    V6,
}

/// The self-test of one family (DESIGN §5.7.5), or the test of the own packets (§5.7.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Probe {
    /// The counter of the label went up: `pf` blocked our packet.
    Ok,
    /// The counter did not go up, or a step of the test failed.
    Broken,
    /// No packet could leave. The last result stays.
    NoResult,
    /// IPv6 on an interface without a global IPv6 address: the family does not count, and its last result goes away.
    NoAddress,
}

/// Three kernel values (DESIGN §5.7.4 step 5, §6.11). `None`: this macOS does not have the value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FilterState {
    /// `net.filter_state` has the word `pf`: custom rules are loaded. **It is also there while `pf` is off** (XNU
    /// `pf_ioctl.c`), and while our anchor is empty but the main ruleset is not the one of macOS.
    pub pf: Option<bool>,
    /// `net.link.generic.system.enable_netagent` is 0: apps get no new user-space flows.
    pub netagent_off: Option<bool>,
    /// `net.necp.nexus_flow_count`: open user-space flows, which `pf` does not see.
    pub nexus_flows: Option<u64>,
}

impl FilterState {
    /// An absent value is not a fault: the packet test decides (OR-10).
    pub fn is_good(self) -> bool {
        self.pf != Some(false) && self.netagent_off != Some(false)
    }

    /// The field `oldFlows` of the state. It is also true if a value is absent, because then nobody knows (OR-10).
    pub fn old_flows(self) -> bool {
        self.nexus_flows != Some(0) || self.pf.is_none() || self.netagent_off.is_none()
    }
}

/// The packets that matched our rules with one label (DESIGN §5.7.6). It starts at 0 with each load of the rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counter {
    pub label: &'static str,
    pub packets_in: u64,
    pub packets_out: u64,
}

/// The first filter rule of the main ruleset (DESIGN §5.7.4 step 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    /// It is `anchor "com.apple/*"`, so our rules run first.
    First,
    /// It is another rule, or there is none.
    NotFirst,
}

/// The destination of a route: a network and its prefix. Only the routes of DESIGN §5.5 can be made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Destination {
    addr: IpAddr,
    prefix: u8,
}

impl Destination {
    /// The four `/1` routes. They win over each default route.
    pub const HALVES: [Self; 4] = [
        Self { addr: IpAddr::V4(Ipv4Addr::UNSPECIFIED), prefix: 1 },
        Self { addr: IpAddr::V4(Ipv4Addr::new(128, 0, 0, 0)), prefix: 1 },
        Self { addr: IpAddr::V6(Ipv6Addr::UNSPECIFIED), prefix: 1 },
        Self { addr: IpAddr::V6(Ipv6Addr::new(0x8000, 0, 0, 0, 0, 0, 0, 0)), prefix: 1 },
    ];

    /// One address: the route to a DNS server, or a question to `route_is_ours`.
    pub const fn host(addr: IpAddr) -> Self {
        Self { addr, prefix: if addr.is_ipv4() { 32 } else { 128 } }
    }

    pub const fn addr(self) -> IpAddr {
        self.addr
    }

    pub const fn prefix(self) -> u8 {
        self.prefix
    }

    pub const fn is_host(self) -> bool {
        self.prefix == Self::host(self.addr).prefix
    }
}

/// Each change of the system and each look at it. `MacSystem` is the real type, `fake::FakeSystem` the test type.
///
/// Rules for all methods: the main thread calls them. A method does one thing and does not try again. The order, the repairs,
/// the retries and the log belong to `Machine`; only `pf.rs` writes the error text of `pfctl` itself (DESIGN §5.11). An `Err`
/// tells that the step failed or that nobody knows.
pub trait System {
    /// Starts the time limit of 10 s for all runs of `pfctl` that follow (DESIGN §5.7.1, LO-6). `Machine` calls it at the start of each of
    /// its calls that run `pfctl`. After this time, each run still has 500 ms.
    fn pf_begin(&mut self);

    /// Replaces all rules of the anchor in one transaction: `pfctl -o none -a com.apple/000.ombra -f -` (DESIGN §5.7.1).
    /// After an `Err` nobody knows if the old or the new rules are loaded: the time limit can come after the change in the
    /// kernel. It is always one complete rule set. It never touches another ruleset, and it does not flush states.
    fn pf_load(&mut self, rules: &RuleSet) -> Result<(), Error>;

    /// Turns `pf` on with a new token, then releases the token from before (DESIGN §5.7.4 step 2). An error of the
    /// release is ignored. Never `pfctl -e`: without a token, another program can turn `pf` off.
    fn pf_enable(&mut self) -> Result<(), Error>;

    /// Ends all states of the Mac: `pfctl -F states` (DESIGN §5.7.4 step 3). It cuts the flows in the tunnel. So `Machine`
    /// calls it only at a new lock and one time after another program changed the rules, never for a switch (N1).
    fn pf_flush_states(&mut self) -> Result<(), Error>;

    /// Looks at the first filter rule of the main ruleset: `pfctl -s rules` (DESIGN §5.7.4 step 4).
    fn pf_main_anchor(&mut self) -> Result<Anchor, Error>;

    /// True if a translation rule of the main ruleset has the word `pass` and is not on lo0: `pfctl -s nat` (DESIGN §5.7.4 step 4). Its
    /// packets go around all filter rules, also ours (LO-10).
    fn pf_has_bypass(&mut self) -> Result<bool, Error>;

    /// Loads the main ruleset of macOS again: `pfctl -f /etc/pf.conf` (DESIGN §5.7.4 step 4). Never another file.
    fn pf_reload_main(&mut self) -> Result<(), Error>;

    /// Opens the lock: `pfctl -a com.apple/000.ombra -F all`, then the release of our token (DESIGN §5.7.4). The release
    /// also runs after an error of the flush. The result is the one of the flush. `Machine` calls it for an unlock, and in
    /// default mode for rules that stop the VPN (§5.7.6). Never `pfctl -d`: this deletes the tokens of other programs.
    fn pf_clear(&mut self) -> Result<(), Error>;

    /// True if the anchor has no rule: `pfctl -a com.apple/000.ombra -s rules`. The proof of an unlock (DESIGN §5.7.4).
    fn pf_empty(&mut self) -> Result<bool, Error>;

    /// Reads the three sysctls of `FilterState`, without a process. They do not show that `pf` is off: this needs `probe`.
    fn filter_state(&mut self) -> FilterState;

    /// Sends one real packet of the self-test on the physical interface with this index, and compares the counter of the
    /// label of this family (DESIGN §5.7.5). It starts `pfctl` two times and takes up to 200 ms. With no interface, do not
    /// call it.
    fn probe(&mut self, family: Family, interface: u32) -> Probe;

    /// Sends one real UDP packet as the core does, and compares the counter of `ombra-own` (DESIGN §5.7.6). `Broken` once is
    /// no proof, because a single lookup of the kernel can fail. It costs the same as `probe`.
    fn probe_own(&mut self, interface: u32) -> Probe;

    /// The counters of all our labels, in the order of the rules: `pfctl -a com.apple/000.ombra -s labels`.
    fn pf_counters(&mut self) -> Result<Vec<Counter>, Error>;

    /// Each `utun` of this moment that is not ours, sorted, 32 at most (DESIGN §5.7.3, part O). An error gives an empty
    /// list: then the rules block these devices.
    fn other_tunnels(&mut self) -> Vec<UtunName>;

    /// Opens a new device with the MTU and the addresses of the config (DESIGN §5.4). It gives the name and a second
    /// descriptor for the packets. A device that is open becomes the old one (N13), and a second old one is an error. After
    /// an `Err` the new device is gone, and nothing else changed. The address of a live device never changes (SM-1).
    fn utun_open(&mut self, config: &TunConfig) -> Result<(UtunName, OwnedFd), Error>;

    /// Closes the own descriptor of the current device. An old one is then the current one again. The kernel removes the
    /// device, its addresses and its routes when the last descriptor closes. So call `Link::detach` first, if the `Link` has
    /// this device (MT-5). Without a device it does nothing.
    fn utun_close(&mut self);

    /// The same for the old device. The current one stays.
    fn utun_close_old(&mut self);

    /// The old device is the current one again, and the current one is the old one. So the old one can take its routes back
    /// before the other one closes: a Replace that fails leaves no gap (N13).
    fn utun_swap(&mut self);

    /// Adds a route to the current device (DESIGN §5.5). `code == EEXIST`: somebody has this prefix. This is not a success:
    /// ask `route_is_ours`. It never writes the default route.
    fn route_add(&mut self, to: Destination) -> Result<(), Error>;

    /// Deletes the route with exactly this destination, whoever has it (DESIGN §5.5). `Machine` calls it after `EEXIST` with
    /// another owner, also our old device, and for the DNS servers that a new config does not have.
    fn route_delete(&mut self, to: Destination) -> Result<(), Error>;

    /// True if this route goes to our current device. It asks the routing table with `RTM_GET` and sends no packet (DESIGN
    /// §5.5). For a host: the route that a packet to this address takes. For a `/1`: only the route with exactly this prefix.
    fn route_is_ours(&mut self, to: Destination) -> Result<bool, Error>;

    /// Writes the keys of our DNS service for the current device (DESIGN §5.6). Without a DNS server there is no third key. It
    /// never writes a key of another service. After an `Err` none of our keys is left.
    fn dns_publish(&mut self, config: &TunConfig) -> Result<(), Error>;

    /// Removes our keys and ends the session. Without a session it does nothing. After an `Err` the end of the
    /// session removes the keys (MT-13).
    fn dns_withdraw(&mut self) -> Result<(), Error>;

    /// True if the store has exactly our keys with the content for the current device and this config (DESIGN §5.6, MT-43).
    fn dns_intact(&mut self, config: &TunConfig) -> Result<bool, Error>;

    /// The clock of `Machine`. In the trait, so that a test does not wait.
    fn now(&mut self) -> Instant;

    /// Waits between two looks at `filter_state` (DESIGN §5.7.4 step 5). In the trait for the same reason.
    fn sleep(&mut self, time: Duration);
}

// The address families as one byte, as they are in a socket address and in the header of a utun packet.
const INET: u8 = 2;
const INET6: u8 = 30;

// The numbers that `sockaddr` writes. `xpc_shim.c` checks them too (DESIGN §5.1).
const _: () = {
    assert!(INET as c_int == libc::AF_INET && INET6 as c_int == libc::AF_INET6);
    assert!(size_of::<libc::sockaddr_in>() == 16 && offset_of!(libc::sockaddr_in, sin_family) == 1);
    assert!(offset_of!(libc::sockaddr_in, sin_port) == 2 && offset_of!(libc::sockaddr_in, sin_addr) == 4);
    assert!(size_of::<libc::sockaddr_in6>() == 28 && offset_of!(libc::sockaddr_in6, sin6_family) == 1);
    assert!(offset_of!(libc::sockaddr_in6, sin6_port) == 2 && offset_of!(libc::sockaddr_in6, sin6_addr) == 8);
};

/// The bytes of a `sockaddr_in` or a `sockaddr_in6`.
fn sockaddr(ip: IpAddr, port: u16) -> Vec<u8> {
    let [high, low] = port.to_be_bytes();
    match ip {
        IpAddr::V4(ip) => [&[16, INET, high, low][..], &ip.octets(), &[0; 8]].concat(),
        IpAddr::V6(ip) => [&[28, INET6, high, low, 0, 0, 0, 0][..], &ip.octets(), &[0; 4]].concat(),
    }
}

/// A new socket that no child process gets.
fn socket(domain: c_int, kind: c_int, protocol: c_int) -> io::Result<OwnedFd> {
    // SAFETY: the call takes only numbers.
    let raw = check(unsafe { libc::socket(domain, kind, protocol) })?;
    // SAFETY: the descriptor is new, so nobody else owns it.
    let fd = unsafe { OwnedFd::from_raw_fd(raw) };
    // SAFETY: the call takes only numbers.
    check(unsafe { libc::fcntl(raw, libc::F_SETFD, libc::FD_CLOEXEC) })?;
    Ok(fd)
}

/// The size of a value for a system call. The kernel refuses the size 0, but no type here is so large.
fn size<T>(_: &T) -> libc::socklen_t {
    size_of::<T>().try_into().unwrap_or(0)
}

/// Call it directly after the system call, because it reads `errno`.
fn check(result: c_int) -> io::Result<c_int> {
    if result < 0 { Err(io::Error::last_os_error()) } else { Ok(result) }
}

/// The value of a sysctl. A value of more than 256 bytes is an error.
pub fn sysctl(name: &CStr) -> io::Result<Vec<u8>> {
    let mut value = vec![0; 256];
    let mut size = value.len();
    // SAFETY: `name` is a C string. The kernel writes at most `size` bytes, the size of the buffer. There is no new value.
    check(unsafe { libc::sysctlbyname(name.as_ptr(), value.as_mut_ptr().cast(), &raw mut size, ptr::null_mut(), 0) })?;
    value.truncate(size);
    Ok(value)
}

/// The real system. It holds only what the kernel or `configd` cannot tell again.
#[derive(Default)]
pub struct MacSystem {
    /// Only in memory: a token that a crash loses keeps `pf` on, and this is not a leak (DESIGN §5.7.4, SM-4).
    token: Option<u64>,
    device: Option<utun::Device>,
    /// The device before `device`, only while `Machine` replaces it (N13).
    old: Option<utun::Device>,
    /// The session that owns our keys. `configd` removes them when it ends.
    store: Option<cf::Store>,
}

const NO_DEVICE: Error = Error::new("no device is open", 0);
/// The limit of part O (DESIGN §5.7.3).
const MAX_OTHERS: usize = 32;

/// The devices of part O: all but ours, `MAX_OTHERS` at most.
fn without(all: Vec<UtunName>, ours: [Option<UtunName>; 2]) -> Vec<UtunName> {
    all.into_iter().filter(|name| !ours.contains(&Some(*name))).take(MAX_OTHERS).collect()
}

impl MacSystem {
    /// `utun_open`. The two functions are parameters for the test (LO-9). Before both worked, nothing changes here.
    fn adopt(
        &mut self,
        open: impl FnOnce() -> Result<utun::Device, Error>,
        configure: impl FnOnce(&utun::Device) -> Result<(), Error>,
    ) -> Result<(UtunName, OwnedFd), Error> {
        if self.old.is_some() {
            return Err(Error::new("an old device is open", 0));
        }
        let device = open()?;
        configure(&device)?;
        let packets = device.fd.try_clone().map_err(|error| Error::io("dup of the utun", &error))?;
        let name = device.name;
        self.old = self.device.replace(device);
        Ok((name, packets))
    }
}

impl System for MacSystem {
    fn pf_begin(&mut self) {
        pf::begin();
    }

    fn pf_load(&mut self, rules: &RuleSet) -> Result<(), Error> {
        pf::load(rules)
    }

    fn pf_enable(&mut self) -> Result<(), Error> {
        let new = pf::enable()?;
        // `pfctl -d` of another program frees all tokens, and the kernel can then give the same number again. The release of
        // this number would turn `pf` off.
        if let Some(old) = self.token.replace(new).filter(|old| *old != new) {
            let _ = pf::release(old);
        }
        Ok(())
    }

    fn pf_flush_states(&mut self) -> Result<(), Error> {
        pf::flush_states()
    }

    fn pf_main_anchor(&mut self) -> Result<Anchor, Error> {
        pf::main_anchor()
    }

    fn pf_has_bypass(&mut self) -> Result<bool, Error> {
        pf::has_bypass()
    }

    fn pf_reload_main(&mut self) -> Result<(), Error> {
        pf::reload_main()
    }

    fn pf_clear(&mut self) -> Result<(), Error> {
        let cleared = pf::clear();
        if let Some(token) = self.token.take() {
            let _ = pf::release(token);
        }
        cleared
    }

    fn pf_empty(&mut self) -> Result<bool, Error> {
        pf::is_empty()
    }

    fn filter_state(&mut self) -> FilterState {
        pf::filter_state()
    }

    fn probe(&mut self, family: Family, interface: u32) -> Probe {
        pf::self_test(family, interface)
    }

    fn probe_own(&mut self, interface: u32) -> Probe {
        pf::own_test(interface)
    }

    fn pf_counters(&mut self) -> Result<Vec<Counter>, Error> {
        pf::counters()
    }

    fn other_tunnels(&mut self) -> Vec<UtunName> {
        without(utun::list(), [&self.device, &self.old].map(|device| device.as_ref().map(|device| device.name)))
    }

    fn utun_open(&mut self, config: &TunConfig) -> Result<(UtunName, OwnedFd), Error> {
        self.adopt(utun::open, |device| utun::configure(device, config))
    }

    fn utun_close(&mut self) {
        self.device = self.old.take();
    }

    fn utun_close_old(&mut self) {
        self.old = None;
    }

    fn utun_swap(&mut self) {
        std::mem::swap(&mut self.device, &mut self.old);
    }

    fn route_add(&mut self, to: Destination) -> Result<(), Error> {
        route::add(to, self.device.as_ref().ok_or(NO_DEVICE)?.index)
    }

    fn route_delete(&mut self, to: Destination) -> Result<(), Error> {
        route::delete(to)
    }

    fn route_is_ours(&mut self, to: Destination) -> Result<bool, Error> {
        let ours = self.device.as_ref().map(|device| device.index);
        Ok(route::owner(to)?.is_some_and(|index| Some(index) == ours))
    }

    fn dns_publish(&mut self, config: &TunConfig) -> Result<(), Error> {
        let name = self.device.as_ref().ok_or(NO_DEVICE)?.name;
        // An error drops the session, and this removes the keys. The next try starts a new one.
        let store = self.store.take().map_or_else(cf::Store::open, Ok)?;
        dns::publish(&store, name, config)?;
        self.store = Some(store);
        Ok(())
    }

    fn dns_withdraw(&mut self) -> Result<(), Error> {
        self.store.take().map_or(Ok(()), |store| dns::withdraw(&store))
    }

    fn dns_intact(&mut self, config: &TunConfig) -> Result<bool, Error> {
        match (&self.store, &self.device) {
            (Some(store), Some(device)) => dns::intact(store, device.name, config),
            _ => Ok(false),
        }
    }

    fn now(&mut self) -> Instant {
        Instant::now()
    }

    fn sleep(&mut self, time: Duration) {
        thread::sleep(time);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_utun_and_a_number_makes_a_name() {
        for good in ["utun0", "utun9", "utun4294967295"] {
            assert_eq!(UtunName::parse(good).unwrap().to_string(), good);
        }
        for bad in [
            "",
            "utun",
            "en0",
            "utun-1",
            "utun+9",
            "utun09",
            "utun 9",
            "utun9 ",
            "UTUN9",
            "utun9\n",
            "utun4294967296",
            "utun9 to any",
            "utun٩",
        ] {
            assert_eq!(UtunName::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_config_is_the_placeholder_if_both_addresses_are_equal() {
        let block_list = vec![IpAddr::V4(Ipv4Addr::new(100, 64, 0, 3))];
        for dns in [TunConfig::placeholder().dns, block_list, vec![]] {
            assert!(TunConfig { dns, ..TunConfig::placeholder() }.is_placeholder());
        }
        assert!(!TunConfig { v4: Ipv4Addr::new(10, 75, 76, 78), ..TunConfig::placeholder() }.is_placeholder());
        assert!(!TunConfig { v6: TEST_V6, ..TunConfig::placeholder() }.is_placeholder());
    }

    /// The core is a submodule, so its source is the value to compare with.
    #[test]
    fn the_placeholder_has_the_values_of_the_core() {
        let core = include_str!("../../../core/rust/obscura-core/src/network_config.rs");
        let dummy = core.split_once("fn dummy() -> Self {").unwrap().1.split_once("\n    }").unwrap().0;
        let TunConfig { v4, v6, v6_prefix, dns, mtu } = TunConfig::placeholder();
        let [v4, server] = [IpAddr::V4(v4), dns[0]].map(|addr| addr.to_string().replace('.', ", "));
        let v6 = v6.segments().map(|part| if part == 0 { "0".to_owned() } else { format!("{part:#x}") }).join(", ");
        for value in [
            format!("dns: vec![IpAddr::V4(Ipv4Addr::new({server}))]"),
            format!("ipv4: Ipv4Addr::new({v4})"),
            format!("ipv6: Ipv6Network::new(Ipv6Addr::new({v6}), {v6_prefix})"),
            format!("mtu: {mtu}"),
        ] {
            assert!(dummy.contains(&value), "{value}");
        }
    }

    #[test]
    fn an_absent_kernel_value_is_no_fault_but_the_old_flows_are_not_known() {
        let good = FilterState { pf: Some(true), netagent_off: Some(true), nexus_flows: Some(0) };
        assert!(good.is_good() && !good.old_flows());
        assert!(FilterState { nexus_flows: Some(3), ..good }.old_flows());
        for bad in [FilterState { pf: Some(false), ..good }, FilterState { netagent_off: Some(false), ..good }] {
            assert!(!bad.is_good());
        }
        for unknown in
            [FilterState { pf: None, ..good }, FilterState { netagent_off: None, ..good }, FilterState { nexus_flows: None, ..good }]
        {
            assert!(unknown.is_good() && unknown.old_flows());
        }
    }

    #[test]
    fn a_host_has_the_full_prefix_of_its_family() {
        assert_eq!(Destination::host(IpAddr::V4(TEST_V4)).prefix(), 32);
        assert_eq!(Destination::host(IpAddr::V6(TEST_V6)).prefix(), 128);
        assert!(Destination::HALVES.iter().all(|half| !half.is_host()));
    }

    /// The calls here only read, or end before their first system call.
    #[test]
    fn the_real_system_without_a_device_makes_no_route_and_no_dns_service() {
        let (mut system, config) = (MacSystem::default(), TunConfig::placeholder());
        system.utun_close();
        assert_eq!(system.route_add(Destination::HALVES[0]), Err(NO_DEVICE));
        assert_eq!(system.dns_publish(&config), Err(NO_DEVICE));
        assert_eq!(system.dns_intact(&config), Ok(false));
        assert_eq!(system.dns_withdraw(), Ok(()));
        // The table has a route to the loopback address, but it is not ours.
        assert_eq!(system.route_is_ours(Destination::host(Ipv4Addr::LOCALHOST.into())), Ok(false));
        assert!(system.token.is_none() && system.device.is_none() && system.store.is_none());
    }

    #[test]
    fn a_new_token_releases_only_another_token_and_a_clear_releases_the_last_one() {
        const DONE: Result<(&str, &str), i32> = Ok(("", ""));
        const SEVEN: Result<(&str, &str), i32> = Ok(("", "Token : 7\n"));
        const CLEAR: &str = "-a com.apple/000.ombra -F all";
        let mut system = MacSystem::default();
        // After `pfctl -d` of another program, the kernel can give the same number again. To release it turns `pf` off.
        let (_, calls) = pf::script::with(&[SEVEN, SEVEN], || {
            assert_eq!((system.pf_enable(), system.pf_enable(), system.token), (Ok(()), Ok(()), Some(7)));
        });
        assert_eq!(calls, ["-E", "-E"]);
        // An error of the release does not matter. An error of the enable keeps the token.
        let (_, calls) = pf::script::with(&[Ok(("", "Token : 8\n")), Err(1), Err(1)], || {
            assert_eq!((system.pf_enable(), system.pf_enable().is_err(), system.token), (Ok(()), true, Some(8)));
        });
        assert_eq!(calls, ["-E", "-X 7", "-E"]);
        // The release runs also after an error of the flush, one time.
        let (_, calls) = pf::script::with(&[Err(1), DONE, DONE], || {
            assert!(system.pf_clear().is_err() && system.pf_clear().is_ok() && system.token.is_none());
        });
        assert_eq!(calls, [CLEAR, "-X 8", CLEAR]);
    }

    /// `Machine` waits up to 1 s for the filter with it (DESIGN §5.7.4 step 5).
    #[test]
    fn the_sleep_waits() {
        let start = Instant::now();
        MacSystem::default().sleep(Duration::from_millis(20));
        assert!(start.elapsed() >= Duration::from_millis(20));
    }

    /// lo0 has the index 1. A socket stands for the device, so nothing here needs root.
    #[test]
    fn a_route_is_ours_only_if_it_goes_to_the_current_device() {
        let (socket, _peer) = std::os::unix::net::UnixDatagram::pair().unwrap();
        let device = |index| Some(utun::Device { name: UtunName(9), index, fd: socket.try_clone().unwrap().into() });
        let loopback = Destination::host(Ipv4Addr::LOCALHOST.into());
        let mut system = MacSystem { device: device(1), ..Default::default() };
        assert_eq!(system.route_is_ours(loopback), Ok(true));
        // No route has exactly this network.
        assert_eq!(system.route_is_ours(Destination { addr: TEST_V6.into(), prefix: 33 }), Ok(false));
        // During Replace, only the new device is the current one. Without it, the old one is the current one again.
        (system.old, system.device) = (device(1), device(2));
        assert_eq!(system.route_is_ours(loopback), Ok(false));
        assert_eq!(system.utun_open(&TunConfig::placeholder()).unwrap_err(), Error::new("an old device is open", 0));
        system.utun_close();
        assert_eq!((system.route_is_ours(loopback), system.old.is_none()), (Ok(true), true));
        system.old = device(2);
        system.utun_swap();
        assert_eq!(system.route_is_ours(loopback), Ok(false));
        system.utun_swap();
        system.utun_close_old();
        assert_eq!((system.route_is_ours(loopback), system.old.is_none()), (Ok(true), true));
        system.utun_close();
        assert!(system.device.is_none());
    }

    /// N13: at a new device, the routes of the old one must stay until `utun_close_old` (LO-9).
    #[test]
    fn a_new_device_keeps_the_old_one_and_an_error_changes_nothing() {
        let (socket, _peer) = std::os::unix::net::UnixDatagram::pair().unwrap();
        let open = |name| Ok(utun::Device { name: UtunName(name), index: name, fd: socket.try_clone().unwrap().into() });
        let names = |system: &MacSystem| [&system.device, &system.old].map(|device| device.as_ref().map(|device| device.name.0));
        let fault = Error::new("test", 1);
        let mut system = MacSystem::default();
        for first in [None, Some(9)] {
            assert_eq!(system.adopt(|| Err(fault), |_| Ok(())).unwrap_err(), fault);
            assert_eq!(system.adopt(|| open(10), |_| Err(fault)).unwrap_err(), fault);
            assert_eq!(names(&system), [first, None]);
            let name = first.map_or(9, |name| name + 1);
            let opened = system.adopt(|| open(name), |device| if device.name.0 == name { Ok(()) } else { Err(fault) });
            assert_eq!(opened.unwrap().0, UtunName(name));
            assert_eq!(names(&system), [Some(name), first]);
        }
        assert_eq!(system.adopt(|| open(11), |_| Ok(())).unwrap_err(), Error::new("an old device is open", 0));
        assert_eq!(names(&system), [Some(10), Some(9)]);
    }

    /// It reads the live list of interfaces. macOS makes some `utun` devices, and the test does not need one.
    #[test]
    fn the_other_tunnels_are_all_utun_devices_but_our_two() {
        let (socket, _peer) = std::os::unix::net::UnixDatagram::pair().unwrap();
        let device = |name| Some(utun::Device { name, index: 1, fd: socket.try_clone().unwrap().into() });
        let many: Vec<_> = (0..50).map(UtunName).collect();
        let others = without(many, [Some(UtunName(3)), Some(UtunName(4))]);
        assert_eq!(others, (0..3).chain(5..34).map(UtunName).collect::<Vec<_>>());
        let all = MacSystem::default().other_tunnels();
        for name in &all {
            let mut system = MacSystem { device: device(*name), ..Default::default() };
            assert!(!system.other_tunnels().contains(name));
            (system.old, system.device) = (system.device, None);
            assert!(!system.other_tunnels().contains(name));
        }
    }

    #[test]
    fn an_error_shows_the_step_and_the_number() {
        assert_eq!(Error::io("open", &io::Error::from_raw_os_error(libc::EPERM)).to_string(), "open (1)");
        assert_eq!(Error::io("open", &io::Error::other("a text from outside")), Error::new("open", 0));
    }
}
