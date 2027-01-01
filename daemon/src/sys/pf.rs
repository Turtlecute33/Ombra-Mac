//! The packet filter: rule text, `/sbin/pfctl`, sysctls and the self-test (DESIGN §5.7).
//!
//! The outputs of `pfctl` need root. Apple does not publish its source, so the formats here are from the code of
//! `/sbin/pfctl` of macOS 27.3.1 (disassembled) and from the XNU source. The mark `[P2]` is on each of them: only a run as
//! root can prove it. A parser refuses each text that it does not know: a new format can give a wrong `broken`, never a wrong
//! `ok`.

use super::{
    ANCHOR, Anchor, Counter, Error, Family, FilterState, Probe, RuleSet, TEST_PORT, TEST_V4, TEST_V6, Tunnel, UtunName, check, size,
    sockaddr, socket, sysctl,
};
use std::{
    cell::Cell,
    collections::BTreeMap,
    ffi::{CStr, c_int},
    fs::File,
    io::{self, Read, Write},
    net::{IpAddr, Ipv6Addr, SocketAddr, TcpStream, UdpSocket},
    os::{
        fd::{AsRawFd, OwnedFd},
        unix::process::CommandExt,
    },
    process::{Child, Command, Stdio},
    ptr,
    sync::{Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

const PFCTL: &str = "/sbin/pfctl";
/// For one run of `pfctl` (PI-5).
const LIMIT: Duration = Duration::from_secs(5);
/// For all runs of one call of `Machine` together. The main thread waits so long, and Disconnect waits for the main thread. So a
/// `pfctl` that hangs cannot hold it for a minute, and one that is only slow can work (LO-6).
const BUDGET: Duration = Duration::from_secs(10);
/// Each run gets this at least, because a lock and an unlock have up to ten runs, and each one must be tried (LK-3, OR-12).
const LEAST: Duration = Duration::from_millis(500);
/// The extra time for a child after `SIGKILL`.
const KILL_LIMIT: Duration = Duration::from_secs(1);
/// For each of the two outputs. A main ruleset with 10000 rules has about this size.
const MAX_OUTPUT: usize = 1 << 20;

const START: &str = r#"# Put fragments together, in both directions: the group test does not see fragments.
scrub all fragment reassemble
# Loopback is always open.
pass quick on lo0 all no state
"#;

/// The user and the group are numbers. For a name, `pfctl` asks the directory service, and without an answer it loads no rule.
const BASE: &str = r#"# Only the self-test sends to these documentation addresses. So each counter is exact for its family.
block return out quick inet proto tcp from any to 192.0.2.1 port 9 label "ombra-test4"
block return out quick inet6 proto tcp from any to 2001:db8::1 port 9 label "ombra-test6"
# Only a socket of the daemon matches, so this counter shows that pf knows the daemon by its group.
block return out quick inet proto udp from any to 192.0.2.1 port 9 group 28514 label "ombra-own"
# The daemon, found by its group. 900 s: longer than the idle ping (MT-42).
pass out quick inet proto { udp tcp } from any to any group 28514 keep state (if-bound, udp.multiple 900)
# DHCP and DHCPv6, only for root and only to the local network: a normal program can also bind port 68 on macOS.
pass out quick inet proto udp from any port 68 to { 255.255.255.255 10.0.0.0/8 172.16.0.0/12 192.168.0.0/16 169.254.0.0/16 100.64.0.0/10 } port 67 user 0 no state label "ombra-dhcp-out"
pass in quick inet proto udp from any port 67 to any port 68 user 0 no state label "ombra-dhcp-in"
pass out quick inet6 proto udp from fe80::/10 port 546 to { ff02::1:2 ff05::1:3 } port 547 user 0 no state
pass in quick inet6 proto udp from fe80::/10 port 547 to fe80::/10 port 546 user 0 no state
# IPv6 neighbour discovery keeps the link alive.
pass out quick inet6 proto icmp6 from any to ff02::2 icmp6-type routersol no state
pass out quick inet6 proto icmp6 from any to { ff02::1:ff00:0/104 fe80::/10 } icmp6-type neighbrsol no state
pass out quick inet6 proto icmp6 from any to fe80::/10 icmp6-type neighbradv no state
pass in quick inet6 proto icmp6 from fe80::/10 to any icmp6-type { routeradv neighbrsol } no state
pass in quick inet6 proto icmp6 all icmp6-type neighbradv no state
# No redirect changes a route, also with local network access: part L would accept it from fe80::/10.
block drop in quick inet proto icmp all icmp-type redir
block drop in quick inet6 proto icmp6 all icmp6-type redir
"#;

const LAN: &str = r#"# --- L: only in default mode with local network access ---
# A group membership report has an IP option, and pf drops such packets without allow-opts (man pf.conf). Before the address rules (LO-7).
pass quick inet proto igmp from any to 224.0.0.0/4 no state allow-opts
# No DNS to a local resolver, also with local network access. The daemon rule is before this one: a relay can use port 53.
block return out quick proto { udp tcp } from any to any port { 53 853 } label "ombra-dns"
# Private and link-local ranges only. A public address that a hostile network calls "local" stays blocked.
# No state: both directions pass, and a flush of the lock does not cut an open local connection.
pass out quick inet from any to { 10.0.0.0/8 172.16.0.0/12 192.168.0.0/16 169.254.0.0/16 224.0.0.0/24 239.0.0.0/8 255.255.255.255 } no state
pass in quick inet from { 10.0.0.0/8 172.16.0.0/12 192.168.0.0/16 169.254.0.0/16 } to any no state
pass out quick inet6 from any to { fe80::/10 fc00::/7 ff01::/16 ff02::/16 ff03::/16 ff04::/16 ff05::/16 } no state
pass in quick inet6 from { fe80::/10 fc00::/7 } to any no state
# --- end of L ---
"#;

const END: &str = r#"# All other traffic. A reset out, so that apps fail fast. No answer in.
block return out quick all label "ombra-out"
block drop in quick all label "ombra-in"
"#;

fn tunnel_rules(Tunnel { name, v4, v6 }: Tunnel) -> String {
    format!(
        r#"# --- U: only when the utun exists ---
# No packet from another interface to the tunnel addresses (CVE-2019-14899).
block drop in quick on ! {name} inet from any to {v4}
block drop in quick on ! {name} inet6 from any to {v6}
# A socket of the daemon never enters its own tunnel (MT-41).
block return out quick on {name} proto {{ udp tcp }} group 28514 label "ombra-loop"
# Apps use the tunnel, only with the tunnel address. if-bound: the state is not valid on en0.
# max: two times 4500 leave room for the daemon in the table of 10000 states.
pass out quick on {name} inet from {v4} to any keep state (max 4500, if-bound, udp.multiple 300) label "ombra-tun"
pass out quick on {name} inet6 from {v6} to any keep state (max 4500, if-bound, udp.multiple 300)
# Another source address belongs to a flow from before the lock. A reset makes the app connect again.
block return out quick on {name} all label "ombra-src"
# The exit cannot start a flow to this Mac.
block drop in quick on {name} all label "ombra-tun-in"
# --- end of U ---
"#
    )
}

/// Part O, or nothing if there is no other device: `pfctl` refuses an empty list.
fn other_rules(others: &[UtunName]) -> String {
    if others.is_empty() {
        return String::new();
    }
    let names = others.iter().map(UtunName::to_string).collect::<Vec<_>>().join(" ");
    format!(
        r#"# --- O: only in default mode, the other tunnel devices at this moment ---
pass quick on {{ {names} }} all no state
# --- end of O ---
"#
    )
}

/// The rule text of DESIGN §5.7.3 with its comments. `fixtures/pf` has five forms of it.
pub fn rules(rules: &RuleSet) -> String {
    let (tunnel, lan) = (rules.tunnel.map(tunnel_rules).unwrap_or_default(), if rules.lan { LAN } else { "" });
    [START, &tunnel, BASE, &other_rules(&rules.others), lan, END].concat()
}

/// Each label of the rules above, for the counters.
const LABELS: [&str; 12] = [
    "ombra-loop",
    "ombra-tun",
    "ombra-src",
    "ombra-tun-in",
    "ombra-test4",
    "ombra-test6",
    "ombra-own",
    "ombra-dhcp-out",
    "ombra-dhcp-in",
    "ombra-dns",
    "ombra-out",
    "ombra-in",
];

// The commands. `trait System` tells what each one does.

pub fn load(rules: &RuleSet) -> Result<(), Error> {
    pfctl("pfctl -f", &["-o", "none", "-a", ANCHOR, "-f", "-"], &self::rules(rules)).map(drop)
}

/// Gives the token.
pub fn enable() -> Result<u64, Error> {
    let output = pfctl("pfctl -E", &["-E"], "")?;
    token(&output.stderr).inspect_err(|error| log_text("pfctl -E", error.code, &output.stderr))
}

pub fn release(token: u64) -> Result<(), Error> {
    pfctl("pfctl -X", &["-X", &token.to_string()], "").map(drop)
}

pub fn flush_states() -> Result<(), Error> {
    pfctl("pfctl -F states", &["-F", "states"], "").map(drop)
}

pub fn main_anchor() -> Result<Anchor, Error> {
    first_filter_rule(&shown(pfctl("pfctl -s rules", &["-s", "rules"], "")?)?)
}

/// A translation rule of the main ruleset goes around the lock (LO-10).
pub fn has_bypass() -> Result<bool, Error> {
    translation_with_pass(&shown(pfctl("pfctl -s nat", &["-s", "nat"], "")?)?)
}

pub fn reload_main() -> Result<(), Error> {
    pfctl("pfctl -f pf.conf", &["-f", "/etc/pf.conf"], "").map(drop)
}

/// With an anchor, `-F all` flushes only its rules and tables, not the states.
pub fn clear() -> Result<(), Error> {
    pfctl("pfctl -F all", &["-a", ANCHOR, "-F", "all"], "").map(drop)
}

pub fn is_empty() -> Result<bool, Error> {
    Ok(shown(pfctl("pfctl -a -s rules", &["-a", ANCHOR, "-s", "rules"], "")?)?.is_empty())
}

fn labels() -> Result<String, Error> {
    shown(pfctl("pfctl -s labels", &["-a", ANCHOR, "-s", "labels"], "")?)
}

/// The sum for each label: a rule with a list in it is more than one rule for the kernel.
pub fn counters() -> Result<Vec<Counter>, Error> {
    let mut sums: Vec<Counter> = Vec::new();
    for rule in labelled_rules(&labels()?)? {
        if let Some(sum) = sums.iter_mut().find(|sum| sum.label == rule.label) {
            sum.packets_in = sum.packets_in.saturating_add(rule.packets_in);
            sum.packets_out = sum.packets_out.saturating_add(rule.packets_out);
        } else {
            sums.push(rule);
        }
    }
    Ok(sums)
}

/// `pfctl` ended with 0, but its output has a format that this file does not know.
const FORMAT: Error = Error::new("format of pfctl", 0);

/// All lines. A text without a line end is not complete: `Token : 12` can be the start of a longer number.
fn lines(text: &str) -> Result<std::str::Lines<'_>, Error> {
    if text.is_empty() || text.ends_with('\n') { Ok(text.lines()) } else { Err(FORMAT) }
}

/// The text of a `-s` command. **After a read that failed, `pfctl` only writes a warning to stderr and ends with 0.** So
/// each line that is not known is an error. `Invalid argument` means that the anchor does not exist. The kernel deletes an
/// anchor with its last rule, so this is the normal answer after `-F all`. [P2]
fn shown(output: Output) -> Result<String, Error> {
    for line in lines(&output.stderr)? {
        match line {
            "No ALTQ support in kernel" | "ALTQ related functions disabled" => {}
            "pfctl: DIOCGETRULES: Invalid argument" if output.stdout.is_empty() => {}
            _ => return Err(FORMAT),
        }
    }
    Ok(output.stdout)
}

/// `-E` writes `pf enabled` and `Token : %llu` to stderr. [P2]
fn token(stderr: &str) -> Result<u64, Error> {
    let mut tokens = lines(stderr)?.filter_map(|line| line.strip_prefix("Token : "));
    match (tokens.next(), tokens.next()) {
        (Some(token), None) => number(token),
        _ => Err(FORMAT),
    }
}

/// Only digits: `parse` alone also accepts a plus sign.
fn number(text: &str) -> Result<u64, Error> {
    text.parse().ok().filter(|_| !text.starts_with('+')).ok_or(FORMAT)
}

/// `-s rules` writes the scrub rules first, then the filter rules. An anchor call with an interface, a direction or an
/// address is not the call that we need. So only the exact line is `First`. The same is true for the scrub call. Without it,
/// or after a `no scrub`, the kernel does not put fragments together, and our group test does not see them. [P2]
fn first_filter_rule(text: &str) -> Result<Anchor, Error> {
    let mut scrub = None;
    for line in lines(text)? {
        match line.split(' ').next() {
            _ if line == r#"scrub-anchor "com.apple/*" all fragment reassemble"# => scrub = scrub.or(Some(Anchor::First)),
            _ if line.starts_with("no scrub ") => scrub = scrub.or(Some(Anchor::NotFirst)),
            Some("scrub" | "scrub-anchor") => {}
            _ if line == r#"anchor "com.apple/*" all"# => return Ok(scrub.unwrap_or(Anchor::NotFirst)),
            Some("anchor" | "block" | "pass") => return Ok(Anchor::NotFirst),
            _ => return Err(FORMAT),
        }
    }
    Ok(Anchor::NotFirst)
}

/// `-s nat` writes the translation rules. After a match of one with the word `pass`, the kernel does not look at the filter rules, so
/// also not at ours (man pf.conf, XNU `pf.c`). On lo0 it changes nothing, because our rules let loopback pass. The rules in other anchors
/// are not in this text. [P2]
fn translation_with_pass(text: &str) -> Result<bool, Error> {
    let mut found = false;
    for line in lines(text)? {
        match line.strip_prefix("no ").unwrap_or(line).split_once(' ') {
            Some(("nat" | "rdr" | "binat", rule)) => found |= rule.starts_with("pass ") && !rule.starts_with("pass on lo0 "),
            Some(("nat-anchor" | "rdr-anchor" | "binat-anchor", _)) => {}
            _ => return Err(FORMAT),
        }
    }
    Ok(found)
}

/// The packets of each rule with a label. `-s labels` writes one line for each of them: the label, evaluations, packets, bytes,
/// packets in, bytes in, packets out, bytes out. An evaluation is not a match. A label that is not ours is an error. [P2]
fn labelled_rules(text: &str) -> Result<Vec<Counter>, Error> {
    let rule = |line: &str| {
        let (name, values) = line.split_once(' ').ok_or(FORMAT)?;
        let label = LABELS.into_iter().find(|label| *label == name).ok_or(FORMAT)?;
        match values.split(' ').map(number).collect::<Result<Vec<_>, _>>()?[..] {
            [_, all, _, packets_in, _, packets_out, _] if all == packets_in.wrapping_add(packets_out) => {
                Ok(Counter { label, packets_in, packets_out })
            }
            _ => Err(FORMAT),
        }
    };
    lines(text)?.map(rule).collect()
}

/// All packets that matched the rule with this label. Exactly one rule must have it.
fn packets(text: &str, label: &str) -> Result<u64, Error> {
    let rules = labelled_rules(text)?;
    let mut found = rules.iter().filter(|rule| rule.label == label);
    match (found.next(), found.next()) {
        (Some(rule), None) => Ok(rule.packets_in.wrapping_add(rule.packets_out)),
        _ => Err(FORMAT),
    }
}

struct Output {
    stdout: String,
    stderr: String,
}

thread_local! {
    /// The end of the time of `BUDGET`. Only the main thread runs `pfctl`.
    static BUDGET_END: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Starts the time of `BUDGET` for the runs that follow.
pub fn begin() {
    BUDGET_END.set(Some(Instant::now() + BUDGET));
}

/// Runs `/sbin/pfctl` (DESIGN §5.7.1).
fn pfctl(step: &'static str, args: &[&str], input: &str) -> Result<Output, Error> {
    #[cfg(test)]
    if let Some(answer) = script::answer(step, args, input) {
        return answer;
    }
    run_in_budget(PFCTL, args, input, step)
}

/// `run` with the rest of the budget as its limit.
fn run_in_budget(program: &str, args: &[&str], input: &str, step: &'static str) -> Result<Output, Error> {
    run(program, args, input, limit(BUDGET_END.get(), Instant::now()), step)
}

fn limit(end: Option<Instant>, now: Instant) -> Duration {
    end.map_or(LIMIT, |end| end.saturating_duration_since(now).clamp(LEAST, LIMIT))
}

/// A program with an empty environment and three pipes: `/dev/null` is not open in the profile. With a `pre_exec`, `Command` uses `fork`
/// and `execve`. The profile denies `posix_spawn`, because its flags let a child leave the process group (DESIGN §9.3,
/// code-pre-sandbox PS-2).
pub fn child(program: &str, args: &[&str]) -> Command {
    let mut command = Command::new(program);
    command.args(args).env_clear().stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // SAFETY: the closure does nothing, so it makes no call that a child must not make after a `fork`.
    unsafe { command.pre_exec(|| Ok(())) };
    command
}

/// Runs a program (`child`). `Ok` only for exit 0. After `limit` the child gets `SIGKILL`. A child that does not end then is an error,
/// not a longer wait (PI-5).
fn run(program: &str, args: &[&str], input: &str, limit: Duration, step: &'static str) -> Result<Output, Error> {
    let mut child = child(program, args).spawn().map_err(|error| Error::io(step, &error))?;
    let deadline = Instant::now() + limit;
    match exchange(&mut child, input.as_bytes(), deadline).and_then(|output| Ok((output, reap(&mut child, deadline)?))) {
        Ok((output, Some(0))) => Ok(output),
        Ok((output, code)) => {
            let code = code.unwrap_or(-1);
            // The text of a failed `-s` command can show rules of other programs.
            if !args.contains(&"-s") {
                log_text(step, code, &output.stderr);
            }
            Err(Error::new(step, code))
        }
        Err(error) => {
            let _ = child.kill().and_then(|()| reap(&mut child, Instant::now() + KILL_LIMIT));
            Err(Error::io(step, &error))
        }
    }
}

/// Writes the start of an error text of `pfctl` to the log, one time for each new text of this step (DESIGN §5.11).
fn log_text(step: &'static str, code: i32, text: &str) {
    static LAST: Mutex<BTreeMap<&str, String>> = Mutex::new(BTreeMap::new());
    let text: String = text.chars().map(|c| if c.is_ascii_graphic() { c } else { ' ' }).take(200).collect();
    let last = LAST.lock().unwrap_or_else(PoisonError::into_inner).insert(step, text.clone());
    if last.as_ref() != Some(&text) {
        tracing::warn!(step, code, text, "error text of pfctl");
    }
}

/// Writes the input and reads both outputs to their ends, at the same time: a full pipe never stops the two sides. It is an
/// error if the child does not read the full input.
fn exchange(child: &mut Child, mut input: &[u8], deadline: Instant) -> io::Result<Output> {
    let pipes = [child.stdin.take().map(OwnedFd::from), child.stdout.take().map(OwnedFd::from), child.stderr.take().map(OwnedFd::from)];
    let mut pipes = pipes.map(|pipe| pipe.map(File::from));
    if let Some(stdin) = &pipes[0] {
        // SAFETY: the call has no pointer, and the descriptor is open. A write to it can now not block.
        check(unsafe { libc::fcntl(stdin.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK) })?;
    }
    let mut texts = [Vec::new(), Vec::new()];
    loop {
        if input.is_empty() {
            pipes[0] = None; // The child sees the end of its input.
        }
        if pipes.iter().all(Option::is_none) {
            let [stdout, stderr] = texts.map(|text| String::from_utf8(text).map_err(|_| errno(libc::EILSEQ)));
            return Ok(Output { stdout: stdout?, stderr: stderr? });
        }
        // `poll` does not see the end of the time while the child always has new output.
        if Instant::now() >= deadline {
            return Err(errno(libc::ETIMEDOUT));
        }
        // `poll` ignores the descriptor -1.
        let mut ready = [libc::POLLOUT, libc::POLLIN, libc::POLLIN].map(|events| libc::pollfd { fd: -1, events, revents: 0 });
        for (ready, pipe) in ready.iter_mut().zip(&pipes) {
            ready.fd = pipe.as_ref().map_or(-1, AsRawFd::as_raw_fd);
        }
        if !poll(&mut ready, deadline)? {
            return Err(errno(libc::ETIMEDOUT));
        }
        for (place, slot) in pipes.iter_mut().enumerate().filter(|(place, _)| ready[*place].revents != 0) {
            let Some(pipe) = slot else { continue };
            if place == 0 {
                input = &input[pipe.write(input)?..];
                continue;
            }
            let mut part = [0; 4096];
            let count = pipe.read(&mut part)?;
            let text = &mut texts[place - 1];
            text.extend_from_slice(&part[..count]);
            if text.len() > MAX_OUTPUT {
                return Err(errno(libc::EFBIG));
            }
            if count == 0 {
                *slot = None;
            }
        }
    }
}

/// The exit status, or `None` after a signal.
fn reap(child: &mut Child, deadline: Instant) -> io::Result<Option<i32>> {
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status.code());
        }
        if Instant::now() >= deadline {
            return Err(errno(libc::ETIMEDOUT));
        }
        // The child closed its pipes and ends in about 0.1 ms. A lock and a device change have about 15 runs.
        thread::sleep(Duration::from_micros(100));
    }
}

/// Waits until one descriptor is ready. False: the time is over.
fn poll(ready: &mut [libc::pollfd], deadline: Instant) -> io::Result<bool> {
    loop {
        // One more, because the number is rounded down.
        let left = deadline.saturating_duration_since(Instant::now()).as_millis() + 1;
        let (count, left) = (libc::nfds_t::try_from(ready.len()).unwrap_or(0), c_int::try_from(left).unwrap_or(c_int::MAX));
        // SAFETY: the pointer and the count are of one valid slice, which only this call uses.
        match check(unsafe { libc::poll(ready.as_mut_ptr(), count, left) }) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            result => return Ok(result? > 0),
        }
    }
}

fn errno(code: c_int) -> io::Error {
    io::Error::from_raw_os_error(code)
}

/// The three sysctls. An absent one is `None`, and also one with a format that we do not know. The formats, read on macOS
/// 27.3.1: a C string of words with one space between them (without a filter only the NUL), and two numbers of 4 bytes.
pub fn filter_state() -> FilterState {
    state_from(sysctl)
}

fn state_from(sysctl: impl Fn(&CStr) -> io::Result<Vec<u8>>) -> FilterState {
    let number = |name| Some(i32::from_ne_bytes(sysctl(name).ok()?.try_into().ok()?));
    FilterState {
        pf: sysctl(c"net.filter_state").ok().and_then(|value| has_pf(&value)),
        netagent_off: number(c"net.link.generic.system.enable_netagent").map(|on| on == 0),
        nexus_flows: number(c"net.necp.nexus_flow_count").and_then(|count| count.try_into().ok()),
    }
}

/// The words are `pf`, `socket`, `interface`, `ip`, `application-firewall` and `parental-controls` (XNU `net_filter_event.c`).
fn has_pf(value: &[u8]) -> Option<bool> {
    Some(CStr::from_bytes_with_nul(value).ok()?.to_str().ok()?.split(' ').any(|word| word == "pf"))
}

/// The self-test of one family on one physical interface (DESIGN §5.7.5). It is also `Broken` if `pfctl` or a socket call
/// fails. `NoResult` is only for the errors of step 4.
pub fn self_test(family: Family, interface: u32) -> Probe {
    test_family(family, interface, |interface| has_v6(interface, is_global))
}

/// `has_v6` is a parameter for the test (LO-13).
fn test_family(family: Family, interface: u32, has_v6: impl FnOnce(u32) -> io::Result<bool>) -> Probe {
    if family == Family::V6 {
        match has_v6(interface) {
            Ok(true) => {}
            Ok(false) => return Probe::NoAddress,
            Err(_) => return Probe::Broken,
        }
    }
    let (label, to) = target(family);
    test_packet(label, to, interface, connect)
}

/// One packet of the test "own packets" (DESIGN §5.7.6). Only a socket of the group of the daemon matches the rule with this
/// label.
pub fn own_test(interface: u32) -> Probe {
    test_packet("ombra-own", (TEST_V4, TEST_PORT).into(), interface, send)
}

/// Steps 1 to 4. `send` is a parameter for the test.
fn test_packet(label: &str, to: SocketAddr, interface: u32, send: impl FnOnce(SocketAddr, u32) -> io::Result<()>) -> Probe {
    let Ok(before) = labels() else { return Probe::Broken };
    let sent = send(to, interface);
    let Ok(after) = labels() else { return Probe::Broken };
    judge(label, &before, sent, &after)
}

/// The label of the rule that only the test packet of this family matches, and the address of this packet.
fn target(family: Family) -> (&'static str, SocketAddr) {
    match family {
        Family::V4 => ("ombra-test4", (TEST_V4, TEST_PORT).into()),
        Family::V6 => ("ombra-test6", (TEST_V6, TEST_PORT).into()),
    }
}

/// Steps 3 and 4 of DESIGN §5.7.5. `ombra-out` does not count, because it grows with the packets of all programs (LK-7).
/// `ENXIO`: the interface is gone.
fn judge(label: &str, before: &str, sent: io::Result<()>, after: &str) -> Probe {
    let (Ok(before), Ok(after)) = (packets(before, label), packets(after, label)) else { return Probe::Broken };
    match sent.err().and_then(|error| error.raw_os_error()) {
        _ if after > before => Probe::Ok,
        Some(libc::ENETUNREACH | libc::EHOSTUNREACH | libc::EADDRNOTAVAIL | libc::ENXIO) if after == before => Probe::NoResult,
        _ => Probe::Broken,
    }
}

/// A new socket that can send only on this interface.
fn bound(to: SocketAddr, kind: c_int, interface: u32) -> io::Result<OwnedFd> {
    if interface == 0 {
        return Err(errno(libc::ENXIO)); // The kernel takes 0 as "no binding", and the packet would go into the tunnel.
    }
    let (family, level, option) = match to {
        SocketAddr::V4(_) => (libc::AF_INET, libc::IPPROTO_IP, libc::IP_BOUND_IF),
        SocketAddr::V6(_) => (libc::AF_INET6, libc::IPPROTO_IPV6, libc::IPV6_BOUND_IF),
    };
    let socket = socket(family, kind, 0)?;
    // SAFETY: the pointer and the size are of one valid `u32`, the type of both options.
    check(unsafe { libc::setsockopt(socket.as_raw_fd(), level, option, (&raw const interface).cast(), size(&interface)) })?;
    Ok(socket)
}

/// One empty datagram. The socket is as the QUIC socket of the core since its patch P74: no peer, and the local address that the
/// kernel selects on this interface. The kernel then finds its group in the same way. If the kernel tells no such address, or
/// refuses it, the socket has none: that is the other kind of socket of the core.
fn send(to: SocketAddr, interface: u32) -> io::Result<()> {
    let socket = UdpSocket::from(bound(to, libc::SOCK_DGRAM, interface)?);
    if let Some(local) = source(to, interface) {
        let address = sockaddr(local, 0);
        let length = address.len().try_into().unwrap_or(0);
        // SAFETY: the pointer and the length are of one valid address, which the kernel only reads.
        let _ = check(unsafe { libc::bind(socket.as_raw_fd(), address.as_ptr().cast(), length) });
    }
    socket.set_nonblocking(true)?;
    socket.send_to(&[], to).map(drop)
}

/// The local address that the kernel selects for a packet to `to` on this interface. A second UDP socket is connected for a
/// moment, which sends nothing (`net.rs` `source_address` of the core asks in the same way).
fn source(to: SocketAddr, interface: u32) -> Option<IpAddr> {
    let probe = UdpSocket::from(bound(to, libc::SOCK_DGRAM, interface).ok()?);
    probe.connect(to).ok()?;
    let local = probe.local_addr().ok()?.ip();
    (!local.is_unspecified()).then_some(local)
}

/// A TCP connect. `Ok` also without an answer in 200 ms.
fn connect(to: SocketAddr, interface: u32) -> io::Result<()> {
    let socket = TcpStream::from(bound(to, libc::SOCK_STREAM, interface)?);
    socket.set_nonblocking(true)?;
    let address = sockaddr(to.ip(), to.port());
    let length = address.len().try_into().unwrap_or(0);
    // SAFETY: the pointer and the length are of one valid address, which the kernel only reads.
    if let Err(error) = check(unsafe { libc::connect(socket.as_raw_fd(), address.as_ptr().cast(), length) })
        && error.raw_os_error() != Some(libc::EINPROGRESS)
    {
        return Err(error);
    }
    let mut ready = [libc::pollfd { fd: socket.as_raw_fd(), events: libc::POLLOUT, revents: 0 }];
    poll(&mut ready, Instant::now() + Duration::from_millis(200))?;
    socket.take_error()?.map_or(Ok(()), Err)
}

/// The global unicast range `2000::/3`.
fn is_global(address: Ipv6Addr) -> bool {
    address.segments()[0] >> 13 == 1
}

/// Has the interface an address of the wanted type? False also if the interface is gone.
fn has_v6(interface: u32, wanted: fn(Ipv6Addr) -> bool) -> io::Result<bool> {
    let (mut name, mut list) = ([0; libc::IF_NAMESIZE], ptr::null_mut());
    // SAFETY: the buffer has `IF_NAMESIZE` bytes, the number that the function needs.
    if unsafe { libc::if_indextoname(interface, name.as_mut_ptr()) }.is_null() {
        let error = io::Error::last_os_error();
        return if error.raw_os_error() == Some(libc::ENXIO) { Ok(false) } else { Err(error) };
    }
    // SAFETY: the function writes one pointer to `list`.
    check(unsafe { libc::getifaddrs(&raw mut list) })?;
    let (mut found, mut next) = (false, list);
    // SAFETY: `next` is null or an entry of the list, which stays valid until `freeifaddrs`.
    while let Some(entry) = unsafe { next.as_ref() } {
        // SAFETY: both names are C strings. An address is null or valid, and its family names its struct.
        found |= unsafe {
            libc::strcmp(entry.ifa_name, name.as_ptr()) == 0
                && entry.ifa_addr.as_ref().is_some_and(|address| c_int::from(address.sa_family) == libc::AF_INET6)
                && wanted(entry.ifa_addr.cast::<libc::sockaddr_in6>().read_unaligned().sin6_addr.s6_addr.into())
        };
        next = entry.ifa_next;
    }
    // SAFETY: the list is from `getifaddrs`, and nobody uses it after this line.
    unsafe { libc::freeifaddrs(list) };
    Ok(found)
}

/// Stands for `/sbin/pfctl` in the tests of this thread: it records each call and gives a planned answer.
#[cfg(test)]
pub(super) mod script {
    use super::{Error, Output};
    use std::{cell::RefCell, collections::VecDeque};

    /// The text of stdout and of stderr, or an exit status.
    type Answers<'a> = &'a [Result<(&'static str, &'static str), i32>];
    type Script = (Vec<String>, VecDeque<Result<(&'static str, &'static str), i32>>);

    thread_local!(static SCRIPT: RefCell<Option<Script>> = const { RefCell::new(None) });

    /// Gives the result of `body`, and the arguments of each call with its input after `<`. Each answer must have its call.
    pub fn with<T>(answers: Answers<'_>, body: impl FnOnce() -> T) -> (T, Vec<String>) {
        SCRIPT.set(Some((Vec::new(), answers.iter().copied().collect())));
        let result = body();
        let (calls, left) = SCRIPT.take().unwrap();
        assert!(left.is_empty(), "calls: {calls:?}");
        (result, calls)
    }

    /// `None`: there is no script, and the real `pfctl` runs. A test may only parse with it (`-n`), also as root.
    pub(super) fn answer(step: &'static str, args: &[&str], input: &str) -> Option<Result<Output, Error>> {
        SCRIPT.with_borrow_mut(|script| {
            let Some((calls, answers)) = script else {
                assert!(args.iter().any(|arg| arg.starts_with("-n")), "a test runs the real pfctl: {args:?}");
                return None;
            };
            calls.push(if input.is_empty() { args.join(" ") } else { format!("{} <{input}", args.join(" ")) });
            let answer = answers.pop_front().expect("one answer for each call");
            Some(answer.map(|(out, err)| Output { stdout: out.into(), stderr: err.into() }).map_err(|code| Error::new(step, code)))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{
        super::{
            GROUP, MacSystem, System,
            fake::{Line, log_of},
        },
        *,
    };
    use std::{collections::BTreeSet, net::TcpListener};

    /// The five forms of DESIGN §13.1: the name, the text, and if there are a device, another device and local network access.
    const FIXTURES: [(&str, &str, bool, bool, bool); 5] = [
        // Strict mode.
        ("base", include_str!("../../../fixtures/pf/base.conf"), false, false, false),
        ("tun", include_str!("../../../fixtures/pf/tun.conf"), true, false, false),
        // Default mode.
        ("default", include_str!("../../../fixtures/pf/default.conf"), true, true, true),
        ("default-nolan", include_str!("../../../fixtures/pf/default-nolan.conf"), true, true, false),
        ("default-base", include_str!("../../../fixtures/pf/default-base.conf"), false, false, true),
    ];

    fn utun(name: &str) -> UtunName {
        UtunName::parse(name).unwrap()
    }

    /// The example values of DESIGN §5.7.3.
    fn example() -> Tunnel {
        Tunnel { name: utun("utun9"), v4: "10.75.76.77".parse().unwrap(), v6: "fc00:bbbb:bbbb:bb01::c:4c4d".parse().unwrap() }
    }

    #[test]
    fn the_five_forms_are_equal_to_the_fixtures() {
        for (name, text, tunnel, others, lan) in FIXTURES {
            let others = if others { vec![utun("utun3")] } else { vec![] };
            assert_eq!(rules(&RuleSet { tunnel: tunnel.then(example), others, lan }), text, "{name}");
        }
    }

    /// The rules without the comments.
    fn lines_of(text: &str) -> impl Iterator<Item = &str> + Clone {
        text.lines().filter(|line| !line.starts_with('#'))
    }

    /// A strict rule set has no other device and no local network, so nothing of the parts O and L may be in it.
    #[test]
    fn the_strict_forms_open_no_other_device_and_no_local_network() {
        for (name, text, ..) in &FIXTURES[..2] {
            let open: Vec<_> = lines_of(text).filter(|line| line.starts_with("pass ")).collect();
            // Loopback, the tunnel with its own address, the daemon by its group, DHCP by its user, and neighbour discovery.
            let known = [" on lo0 ", " on utun9 inet", " group 28514 ", " user 0 ", " icmp6-type "];
            assert!(open.iter().all(|line| known.iter().any(|word| line.contains(word))), "{name}: {open:?}");
            assert!(!text.contains("--- O") && !text.contains("--- L") && !text.contains("utun3") && !text.contains("igmp"), "{name}");
        }
    }

    /// The rules use `quick`, so the first rule for a packet decides.
    #[test]
    fn no_redirect_passes_in_any_form() {
        for (name, text, ..) in FIXTURES {
            for block in
                ["block drop in quick inet proto icmp all icmp-type redir", "block drop in quick inet6 proto icmp6 all icmp6-type redir"]
            {
                let before = lines_of(text).take_while(|line| *line != block);
                assert!(before.clone().count() < lines_of(text).count(), "{name}: {block}");
                // Before it, a rule for packets in takes only loopback, the daemon, DHCP and four other ICMPv6 types. The answers
                // in the tunnel belong to a state.
                let opens = before.filter(|line| line.starts_with("pass ") && !line.starts_with("pass out "));
                let harmless = [" on lo0 ", " proto udp ", "icmp6-type { routeradv neighbrsol }", "icmp6-type neighbradv"];
                assert!(opens.clone().count() > 0 && opens.clone().all(|line| harmless.iter().any(|word| line.contains(word))), "{name}");
            }
        }
    }

    /// Our own device never gets the open rule of part O, and no DNS query reaches a resolver of the local network.
    #[test]
    fn the_open_parts_come_after_the_rules_that_they_must_not_change() {
        let text = FIXTURES[2].1;
        let place = |part: &str| text.find(part).unwrap_or_else(|| panic!("{part}"));
        let order = [
            "label \"ombra-tun-in\"",
            "group 28514 keep state",
            "icmp6-type redir",
            "pass quick on { utun3 }",
            "port { 53 853 }",
            "pass out quick inet from any to { 10.",
        ];
        assert!(order.map(place).is_sorted());
        assert!(
            lines_of(text)
                .skip_while(|line| !line.contains("{ utun3 }"))
                .filter(|line| line.starts_with("pass "))
                .all(|line| line.contains(" no state"))
        );
    }

    /// The first match decides. A report goes to 224.0.0.22, and a query comes from a private address: without `allow-opts` in the rule
    /// that takes them, `pf` drops both (LO-7).
    #[test]
    fn the_rule_for_group_membership_is_the_first_one_of_the_local_network() {
        for (name, text, .., lan) in FIXTURES {
            let place = |part: &str| lines_of(text).position(|line| line.contains(part));
            assert_eq!(place(" proto igmp ").is_some(), lan, "{name}");
            for part in ["port { 53 853 }", "224.0.0.0/24", "pass in quick inet from { 10."].into_iter().filter(|_| lan) {
                assert!(place(" proto igmp ") < place(part), "{name}: {part}");
            }
        }
    }

    /// `pfctl -n` only parses. It needs no root and loads nothing.
    fn parse(args: &[&str], text: &str) -> Result<Output, Error> {
        pfctl("pfctl -n", args, text)
    }

    #[test]
    fn pfctl_accepts_the_five_fixtures_and_refuses_a_broken_rule() {
        for (name, ..) in FIXTURES {
            let path = format!("{}/../fixtures/pf/{name}.conf", env!("CARGO_MANIFEST_DIR"));
            assert!(parse(&["-o", "none", "-nf", &path], "").is_ok(), "{name}");
        }
        let broken = format!("{START}pass out quick on\n{END}");
        assert_eq!(parse(&["-o", "none", "-nf", "-"], &broken).err(), Some(Error::new("pfctl -n", 1)));
    }

    #[test]
    fn pfctl_accepts_other_values_from_stdin_and_the_text_has_no_example_value() {
        let tunnel = Tunnel { name: utun("utun4294967295"), v4: [198, 51, 100, 7].into(), v6: "2001:db8::7".parse().unwrap() };
        // The limit of part O.
        let others: Vec<_> = (0..32).map(|n| utun(&format!("utun{n}"))).collect();
        let text = rules(&RuleSet { tunnel: Some(tunnel), others, lan: true });
        assert!(!text.contains("on utun9") && !text.contains("10.75.76.77") && !text.contains("fc00:bbbb"));
        assert!(text.contains("pass quick on { utun0 utun1 utun2 ") && text.contains(" utun31 } all no state\n"));
        assert_eq!(text.matches("utun4294967295").count(), 7);
        assert_eq!(text.matches("198.51.100.7").count(), 2);
        assert_eq!(text.matches("2001:db8::7").count(), 2);
        assert!(parse(&["-o", "none", "-a", ANCHOR, "-nf", "-"], &text).is_ok());
    }

    /// An error in these lines runs as root: without the anchor, `-f` and `-F all` change all rules of the Mac. Never `-e` and
    /// never `-d` (DESIGN §5.7.4).
    #[test]
    fn each_command_has_exactly_these_arguments() {
        const DONE: Result<(&str, &str), i32> = Ok(("", ""));
        let set = RuleSet { tunnel: None, others: vec![], lan: false };
        let (_, calls) = script::with(&[DONE, Ok(("", "pf enabled\nToken : 7\n")), DONE, DONE, DONE, DONE], || {
            assert_eq!(load(&set), Ok(()));
            assert_eq!((enable(), release(7)), (Ok(7), Ok(())));
            assert_eq!((flush_states(), reload_main(), clear()), (Ok(()), Ok(()), Ok(())));
        });
        let load = format!("-o none -a com.apple/000.ombra -f - <{}", FIXTURES[0].1);
        let others = ["-E", "-X 7", "-F states", "-f /etc/pf.conf"];
        assert_eq!(calls, [&[load.as_str()], &others[..], &["-a com.apple/000.ombra -F all"]].concat());

        let (_, calls) = script::with(&[DONE, Ok(("rdr pass on en0 all -> 127.0.0.1\n", "")), Err(1)], || {
            assert_eq!((has_bypass(), has_bypass(), has_bypass().is_err()), (Ok(false), Ok(true), true));
        });
        assert_eq!(calls, ["-s nat"; 3]);
        let rules = Ok(("block drop all\n", ""));
        let (_, calls) = script::with(&[Ok((MAIN, "")), rules, DONE, rules, Err(1), DONE], || {
            assert_eq!((main_anchor(), main_anchor()), (Ok(Anchor::First), Ok(Anchor::NotFirst)));
            assert_eq!((is_empty(), is_empty(), is_empty().is_err()), (Ok(true), Ok(false), true));
            assert_eq!(counters(), Ok(vec![]));
        });
        let (main, ours) = ("-s rules", "-a com.apple/000.ombra -s rules");
        assert_eq!(calls, [main, main, ours, ours, ours, "-a com.apple/000.ombra -s labels"]);
    }

    /// `pfctl` asks the directory service for the number of a name. The lock must also load while this service does not answer.
    #[test]
    fn each_user_and_each_group_is_a_number_and_pfctl_needs_no_directory_service() {
        // It denies this service. The tests of `sandbox.rs` ask for it with a real call.
        let profile = include_str!("../../sandbox.sb");
        for (_, text, ..) in FIXTURES {
            for word in [" user ", " group "] {
                let numbers = lines_of(text).filter_map(|line| line.split_once(word));
                assert!(numbers.clone().count() > 0 && numbers.clone().all(|(_, rest)| rest.starts_with(|c: char| c.is_ascii_digit())));
            }
            let args = ["-D", "STATE=/private/tmp", "-D", "SERVICE=app.ombra.mac.test", "-p", profile, PFCTL, "-o", "none", "-nf", "-"];
            assert_eq!(test_run("/usr/bin/sandbox-exec", &args, text, LIMIT).map(drop), Ok(()));
        }
    }

    #[test]
    fn a_text_that_is_not_a_utun_name_cannot_make_a_rule_set() {
        for bad in ["en0", "utun", "utun9 all", "utun9\npass quick all #", "utun9\"", "! utun9", "utun9,en0", "{ utun9 en0 }"] {
            assert_eq!(UtunName::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn the_text_has_the_group_and_the_test_addresses_of_the_constants() {
        for (_, text, tunnel, ..) in FIXTURES {
            let groups: Vec<_> = lines_of(text).filter(|line| line.contains(" group ")).collect();
            assert_eq!(groups.len(), if tunnel { 3 } else { 2 });
            assert!(groups.iter().all(|line| line.contains(&format!(" group {GROUP} "))));
            let own =
                format!("block return out quick inet proto udp from any to {TEST_V4} port {TEST_PORT} group {GROUP} label \"ombra-own\"\n");
            let tests = [("inet", Family::V4), ("inet6", Family::V6)].map(|(protocol, family)| {
                let (label, to) = target(family);
                format!("block return out quick {protocol} proto tcp from any to {} port {} label \"{label}\"\n", to.ip(), to.port())
            });
            for rule in tests.iter().chain([&own]) {
                assert_eq!(text.matches(rule).count(), 1);
            }
        }
    }

    /// `LAN_V4` and `LAN_V6` of the core (CB-7), from the source of the submodule.
    #[test]
    fn the_lan_ranges_are_equal_to_the_ranges_of_the_core() {
        let core = include_str!("../../../core/rust/obscura-core/src/local_network.rs");
        let core_ranges = |start: &str| {
            let list = core.split_once(start).unwrap().1.split_once("];").unwrap().0;
            let range = |line: &str| {
                let (address, prefix) = line.split_once("Addr::new(")?.1.split_once("), ")?;
                Some((address.replace("0x", "").replace(", ", " "), prefix.split_once(')')?.0.to_owned()))
            };
            let ranges = list.lines().filter_map(range).collect::<Vec<_>>();
            assert_eq!(ranges.len(), 7);
            ranges
        };
        let v4 = core_ranges("LAN_V4: [Ipv4Network; 7] = [")
            .into_iter()
            .map(|(address, prefix)| format!("{}/{prefix}", address.replace(' ', ".")));
        let v6 = core_ranges("LAN_V6: [Ipv6Network; 7] = [").into_iter();
        let v6 = v6.map(|(address, prefix)| format!("{}/{prefix}", address.replace(' ', ":").parse::<Ipv6Addr>().unwrap()));
        let ranges = |start: &str| {
            let list = LAN.lines().find_map(|line| line.strip_prefix(start)).unwrap();
            let list = list.split_once(" }").unwrap().0.split(' ');
            list.map(|range| if range.contains('/') { range.to_owned() } else { format!("{range}/32") }).collect::<BTreeSet<_>>()
        };
        let (v4, v6) = (v4.collect::<BTreeSet<_>>(), v6.collect::<BTreeSet<_>>());
        assert_eq!(ranges("pass out quick inet from any to { "), v4);
        assert_eq!(ranges("pass out quick inet6 from any to { "), v6);
        assert!(ranges("pass in quick inet from { ").is_subset(&v4));
        assert!(ranges("pass in quick inet6 from { ").is_subset(&v6));
        // One more is for the reports of the multicast groups.
        assert_eq!(LAN.lines().filter(|line| line.starts_with("pass ")).count(), 5);
    }

    #[test]
    fn the_token_is_the_one_number_after_the_word_token() {
        assert_eq!(token("pf enabled\nToken : 14905738452738461923\n"), Ok(14_905_738_452_738_461_923));
        assert_eq!(token("No ALTQ support in kernel\nALTQ related functions disabled\npf enabled\nToken : 7\n"), Ok(7));
        for bad in [
            "",
            "pf enabled\n",
            "pf enabled\nToken : 1490573845",
            "Token : \n",
            "Token : -1\n",
            "Token : +1\n",
            "Token :  1\n",
            "Token : 1 2\n",
            "Token : 0x1f\n",
            "Token : 18446744073709551616\n",
            "Token: 1\n",
            " Token : 1\n",
            "Token : 1\nToken : 2\n",
        ] {
            assert_eq!(token(bad), Err(FORMAT), "{bad:?}");
        }
    }

    const MAIN: &str = "scrub-anchor \"com.apple/*\" all fragment reassemble\nanchor \"com.apple/*\" all\n";

    #[test]
    fn only_the_exact_apple_anchor_call_is_the_first_filter_rule() {
        for (before, after) in [
            ("", ""),
            ("", "pass all flags S/SA keep state\n"),
            // Other scrub rules of the user are permitted.
            ("scrub-anchor \"other\" all fragment reassemble\nscrub in on en0 all fragment reassemble\n", ""),
        ] {
            assert_eq!(first_filter_rule(&[before, MAIN, after].concat()), Ok(Anchor::First), "{before:?}, {after:?}");
        }
        let scrub = "scrub-anchor \"com.apple/*\" all fragment reassemble\n";
        assert_eq!(first_filter_rule(&MAIN.replace(scrub, &format!("{scrub}no scrub on lo0 all\n"))), Ok(Anchor::First));
        // Without the scrub call, or with `no scrub` before it, our scrub rule never runs, and fragments go around the group test.
        for other in [
            "anchor \"com.apple/*\" all\npass all flags S/SA keep state\n",
            "scrub-anchor \"com.apple/*\" on en0 all fragment reassemble\nanchor \"com.apple/*\" all\n",
            "scrub-anchor \"other\" all fragment reassemble\nanchor \"com.apple/*\" all\n",
        ] {
            assert_eq!(first_filter_rule(other), Ok(Anchor::NotFirst), "{other:?}");
        }
        assert_eq!(first_filter_rule(&format!("no scrub on lo0 all\n{MAIN}")), Ok(Anchor::NotFirst));
        for other in [
            "",
            "scrub-anchor \"com.apple/*\" all fragment reassemble\n",
            "pass quick all flags S/SA keep state\nanchor \"com.apple/*\" all\n",
            "block drop all\nanchor \"com.apple/*\" all\n",
            "anchor \"other\" all\nanchor \"com.apple/*\" all\n",
            "anchor \"com.apple/*\" in all\n",
            "anchor \"com.apple/*\" on en0 all\n",
            "anchor \"com.apple/*\" inet all\n",
            "anchor \"com.apple/250.ApplicationFirewall/*\" all\n",
            "anchor \"com.apple\" all\n",
            "anchor all {\n  pass all\n}\n",
        ] {
            assert_eq!(first_filter_rule(other), Ok(Anchor::NotFirst), "{other:?}");
        }
        for unknown in [
            "\n",
            "anchor \"com.apple/*\" all",
            "FILTER RULES:\nanchor \"com.apple/*\" all\n",
            "@0 anchor \"com.apple/*\" all\n",
            " anchor \"com.apple/*\" all\n",
            "action(15) all\nanchor \"com.apple/*\" all\n",
            "nothing\n",
        ] {
            assert_eq!(first_filter_rule(unknown), Err(FORMAT), "{unknown:?}");
        }
    }

    /// The lines are those of `pfctl -nvf -` (LO-10).
    #[test]
    fn only_a_translation_with_pass_that_is_not_on_loopback_goes_around_the_lock() {
        let stock = "nat-anchor \"com.apple/*\" all\nrdr-anchor \"com.apple/*\" all\n";
        let rules = "nat pass on en0 inet from 10.0.0.0/8 to any -> (en0)\nrdr pass on en0 inet proto tcp from any to any port 80 -> \
            127.0.0.1 port 8080\nrdr pass inet proto tcp from any to any port 81 -> 127.0.0.1 port 8081\n\
            rdr pass on ! lo0 inet proto tcp from any to any port 82 -> 127.0.0.1 port 8081\nbinat pass on en0 inet from 10.0.0.1 to any -> \
            198.51.100.7\n";
        let printed = parse(&["-o", "none", "-nvf", "-"], rules).unwrap().stdout;
        let printed: Vec<_> = printed.lines().filter(|line| !line.is_empty()).collect();
        assert_eq!(printed.len(), 5, "{printed:?}");
        for line in printed {
            for text in [format!("{line}\n"), format!("{stock}{line}\n"), format!("{line}\n{stock}")] {
                assert_eq!(translation_with_pass(&text), Ok(true), "{text}");
            }
        }
        for good in [
            "",
            stock,
            "nat on en0 inet from 10.0.0.0/8 to any -> (en0) round-robin\nno nat on en0 all\nbinat-anchor \"x\" all\n",
            "rdr on en0 inet proto tcp from any to any port = 80 -> 127.0.0.1 port 8080\nno rdr on en0 inet all\n",
            "rdr pass on lo0 inet proto tcp from any to any port = 80 -> 127.0.0.1 port 8080\n",
        ] {
            assert_eq!(translation_with_pass(good), Ok(false), "{good}");
        }
        for unknown in ["nat pass on en0 all", "TRANSLATION RULES:\n", "nat\n", "\n", "pass all\n"] {
            assert_eq!(translation_with_pass(unknown), Err(FORMAT), "{unknown:?}");
        }
    }

    fn output(stdout: &str, stderr: &str) -> Output {
        Output { stdout: stdout.into(), stderr: stderr.into() }
    }

    #[test]
    fn a_read_that_failed_with_exit_0_is_an_error_and_not_an_empty_text() {
        let altq = "No ALTQ support in kernel\nALTQ related functions disabled\n";
        assert_eq!(shown(output("", altq)), Ok(String::new()));
        assert_eq!(shown(output(MAIN, altq)), Ok(MAIN.into()));
        // The anchor is gone after `-F all`.
        let gone = format!("{altq}pfctl: DIOCGETRULES: Invalid argument\n");
        assert_eq!(shown(output("", &gone)), Ok(String::new()));
        assert_eq!(shown(output(MAIN, &gone)), Err(FORMAT));
        for bad in [
            "pfctl: DIOCGETRULES: Permission denied\n",
            "pfctl: DIOCGETRULE: Device busy\n",
            "pfctl: DIOCGETRULES: Invalid argument",
            "a text that nobody knows\n",
        ] {
            assert_eq!(shown(output("", bad)), Err(FORMAT), "{bad:?}");
            // The read stopped in the middle of the list.
            assert_eq!(shown(output(MAIN, bad)), Err(FORMAT), "{bad:?}");
        }
    }

    /// An output of `-s labels` with these packets for `ombra-test4`, `ombra-test6`, `ombra-own` and `ombra-out`.
    fn output_of([test4, test6, own, out]: [u64; 4]) -> String {
        let line = |label: &str, count: u64| format!("{label} 900 {count} {} 0 0 {count} {}\n", count * 64, count * 64);
        // Two lines with one label: `pfctl` makes one rule for each protocol of a list.
        [
            ("ombra-loop", 0),
            ("ombra-loop", 0),
            ("ombra-test4", test4),
            ("ombra-test6", test6),
            ("ombra-own", own),
            ("ombra-out", out),
            ("ombra-in", 3),
        ]
        .map(|(label, count)| line(label, count))
        .concat()
    }

    #[test]
    fn the_counter_is_the_number_of_packets_of_exactly_one_rule() {
        let text = output_of([5, 6, 7, 8]);
        assert_eq!(["ombra-test4", "ombra-test6", "ombra-own"].map(|label| packets(&text, label)), [Ok(5), Ok(6), Ok(7)]);
        assert_eq!(packets("ombra-test4 9 5 320 2 128 3 192\n", "ombra-test4"), Ok(5));
        for bad in [
            "",
            "ombra-test 9 5 320 0 0 5 320\n",
            "ombra-test40 9 5 320 0 0 5 320\n",
            "ombra-test4\n",
            "ombra-test4 9 5 320 0 0 5\n",
            "ombra-test4 9 5 320 0 0 5 320 0\n",
            "ombra-test4 9 5 320 0 0 5 32",
            "ombra-test4 9 5 320 0 0 4 320\n",
            "ombra-test4 9 5 320 0 0 +5 320\n",
            "ombra-test4 9 5 320  0 0 5 320\n",
            "ombra-test4 9 5 320 0 0 5 18446744073709551616\n",
            "ombra-test4 9 5 320 0 0 5 320\nombra-test4 9 5 320 0 0 5 320\n",
            "ombra-test4 9 5 320 0 0 5 320\na new line\n",
            "LABEL COUNTERS:\nombra-test4 9 5 320 0 0 5 320\n",
        ] {
            assert_eq!(packets(bad, "ombra-test4"), Err(FORMAT), "{bad:?}");
        }
    }

    /// `pfctl` writes a line for each rule, and a rule with a list in it is more than one rule.
    #[test]
    fn the_counters_have_the_packets_in_and_out_of_each_label() {
        let line = |label: &str, packets_in: u64, packets_out: u64| {
            format!("{label} 900 {} 1 {packets_in} 1 {packets_out} 1\n", packets_in + packets_out)
        };
        // The labels as they are in the rules: one line for each rule that `pfctl` makes of the full form.
        let parsed = parse(&["-o", "none", "-nvf", "-"], FIXTURES[2].1).unwrap().stdout;
        let labels = parsed.lines().filter_map(|rule| rule.split_once("label \"")?.1.strip_suffix('"')).collect::<Vec<_>>();
        assert_eq!(labels.len(), 21);
        assert_eq!(labels.iter().collect::<BTreeSet<_>>(), LABELS.iter().collect());
        let text = labels.iter().map(|label| line(label, 2, 3)).collect::<String>();
        let (counters, _) = script::with(&[Ok((text.leak(), ""))], counters);
        for (label, rules) in [("ombra-tun", 1), ("ombra-tun-in", 1), ("ombra-loop", 2), ("ombra-dns", 4), ("ombra-dhcp-out", 6)] {
            let expected = Counter { label, packets_in: 2 * rules, packets_out: 3 * rules };
            assert!(counters.as_ref().unwrap().contains(&expected), "{label}");
        }
        assert_eq!(counters.unwrap().len(), 12);
        for bad in ["ombra-new 9 5 1 2 1 3 1\n", "ombra-tun 9 6 1 2 1 3 1\n", "ombra-tun 9 5 1 2 1 3 1"] {
            assert_eq!(labelled_rules(bad), Err(FORMAT), "{bad:?}");
        }
    }

    const TESTS: [&str; 3] = ["ombra-test4", "ombra-test6", "ombra-own"];

    #[test]
    fn only_its_own_label_gives_a_test_the_result_ok() {
        let before = output_of([5; 4]);
        let refused = || Err(errno(libc::ECONNREFUSED));
        let (yes, no) = (Probe::Ok, Probe::Broken);
        for (after, expected) in [
            (output_of([6, 5, 5, 5]), [yes, no, no]),
            (output_of([5, 6, 5, 5]), [no, yes, no]),
            (output_of([5, 5, 6, 5]), [no, no, yes]),
            (output_of([5, 5, 5, 900]), [no, no, no]),
            (output_of([4, 4, 4, 5]), [no, no, no]),
            (String::new(), [no, no, no]),
            ("ombra-test4 9 6".into(), [no, no, no]),
        ] {
            assert_eq!(TESTS.map(|label| judge(label, &before, refused(), &after)), expected, "{after}");
        }
        assert_eq!(judge("ombra-test4", "", refused(), &before), Probe::Broken);
    }

    #[test]
    fn an_equal_counter_has_no_result_only_if_no_packet_could_leave() {
        let (before, higher, lower) = (output_of([5; 4]), output_of([6; 4]), output_of([4; 4]));
        for label in TESTS {
            for code in [libc::ENETUNREACH, libc::EHOSTUNREACH, libc::EADDRNOTAVAIL, libc::ENXIO] {
                assert_eq!(judge(label, &before, Err(errno(code)), &before), Probe::NoResult);
                // `pf` itself can give `EHOSTUNREACH`. The counter comes first.
                assert_eq!(judge(label, &before, Err(errno(code)), &higher), Probe::Ok);
                assert_eq!(judge(label, &before, Err(errno(code)), &lower), Probe::Broken);
            }
            for code in [libc::ECONNREFUSED, libc::ETIMEDOUT, libc::EPERM, libc::EMFILE, libc::ENETDOWN, libc::ENOBUFS] {
                assert_eq!(judge(label, &before, Err(errno(code)), &before), Probe::Broken);
            }
            assert_eq!(judge(label, &before, Ok(()), &before), Probe::Broken);
            assert_eq!(judge(label, &before, Ok(()), &higher), Probe::Ok);
        }
    }

    #[test]
    fn each_test_reads_the_labels_before_and_after_one_packet_to_its_address() {
        const LOW: Result<(&str, &str), i32> = Ok(("ombra-test4 1 1 64 0 0 1 64\nombra-test6 1 1 64 0 0 1 64\n", ""));
        const HIGH: Result<(&str, &str), i32> = Ok(("ombra-test4 2 2 128 0 0 2 128\nombra-test6 2 2 128 0 0 2 128\n", ""));
        for (family, address) in [(Family::V4, "192.0.2.1:9"), (Family::V6, "[2001:db8::1]:9")] {
            for (answers, packets, expected) in [
                (&[LOW, HIGH][..], 1, Probe::Ok),
                (&[LOW, LOW], 1, Probe::Broken),
                (&[HIGH, LOW], 1, Probe::Broken),
                // A counter that cannot be read is never "no result": the last `Ok` would stay for ever.
                (&[Err(1)], 0, Probe::Broken),
                (&[LOW, Err(1)], 1, Probe::Broken),
            ] {
                let (label, to) = target(family);
                let mut sent = vec![];
                let (result, calls) = script::with(answers, || {
                    test_packet(label, to, 14, |to, interface| {
                        sent.push((to.to_string(), interface));
                        Err(errno(libc::ECONNREFUSED))
                    })
                });
                assert_eq!((result, sent), (expected, vec![(address.to_owned(), 14); packets]));
                assert!(calls.iter().all(|call| call == "-a com.apple/000.ombra -s labels"));
            }
        }
        // The real functions with the real packets, on an interface that does not exist: no packet leaves.
        assert_eq!(script::with(&[LOW, LOW], || self_test(Family::V4, 999_999)).0, Probe::NoResult);
        // The test of the own packets looks only at its own label.
        const OWN_LOW: Result<(&str, &str), i32> = Ok(("ombra-test4 1 1 64 0 0 1 64\nombra-own 1 1 28 0 0 1 28\n", ""));
        const OWN_HIGH: Result<(&str, &str), i32> = Ok(("ombra-test4 1 1 64 0 0 1 64\nombra-own 2 2 56 0 0 2 56\n", ""));
        const FAMILY_HIGH: Result<(&str, &str), i32> = Ok(("ombra-test4 9 9 576 0 0 9 576\nombra-own 1 1 28 0 0 1 28\n", ""));
        assert_eq!(script::with(&[OWN_LOW, OWN_HIGH], || own_test(999_999)).0, Probe::Ok);
        assert_eq!(script::with(&[OWN_LOW, FAMILY_HIGH], || own_test(999_999)).0, Probe::NoResult);
        assert_eq!(script::with(&[LOW, HIGH], || own_test(999_999)).0, Probe::Broken);
    }

    /// The text of `pfctl` can only come from our own text, and never from a `-s` command (DESIGN §5.11).
    #[test]
    fn an_error_text_goes_to_the_log_one_time_and_never_for_a_look_at_rules() {
        let fail = |step, text: &str, extra: &[&str]| {
            let script = format!("printf '{text}' >&2; exit 1");
            assert_eq!(run("/bin/sh", &[&["-c", &script], extra].concat(), "", LIMIT, step).err(), Some(Error::new(step, 1)));
        };
        let ((), lines) = log_of(|| {
            for text in ["stdin:3: \\033syntax error\\nrules not loaded\\n", "stdin:3: \\033syntax error\\nrules not loaded\\n", "other"] {
                fail("test -f", text, &[]);
            }
            fail("test -f", &"x".repeat(300), &[]);
            fail("test -s", "pass from 192.0.2.7", &["-s"]);
        });
        let line = |text: &str| Line {
            level: tracing::Level::WARN,
            step: Some("test -f".to_owned()),
            text: format!("error text of pfctl step=test -f code=1 text={text}"),
        };
        assert_eq!(lines, [line("stdin:3:  syntax error rules not loaded "), line("other"), line(&"x".repeat(200))]);
    }

    #[test]
    fn a_token_text_with_another_format_goes_to_the_log() {
        let (_, lines) = log_of(|| script::with(&[Ok(("", "pf enabled\nToken = 7\n"))], || assert_eq!(enable(), Err(FORMAT))));
        assert!(lines.len() == 1 && lines[0].text.contains("pf enabled Token = 7"), "{lines:?}");
    }

    fn test_run(program: &str, args: &[&str], input: &str, limit: Duration) -> Result<Output, Error> {
        run(program, args, input, limit, "test")
    }

    #[test]
    fn a_child_that_sleeps_too_long_is_killed_at_the_limit() {
        let start = Instant::now();
        assert_eq!(test_run("/bin/sleep", &["30"], "", Duration::from_millis(100)).err(), Some(Error::new("test", libc::ETIMEDOUT)));
        assert!(start.elapsed() >= Duration::from_millis(100) && start.elapsed() < KILL_LIMIT);
    }

    /// Disconnect waits for all runs of a lock and of an unlock. LO-6 changed the demand. Before, each run after a hang had 500 ms until
    /// one ended by itself, and a `pfctl` that needs more could never work again.
    #[test]
    fn the_runs_of_one_sequence_have_10_seconds_together_and_each_one_has_half_a_second() {
        let now = Instant::now();
        let at = |time| limit(Some(now + BUDGET), now + Duration::from_millis(time));
        let limits = [(0, 5000), (4900, 5000), (6000, 4000), (9400, 600), (9600, 500), (10_000, 500), (60_000, 500)];
        for (time, expected) in limits {
            assert_eq!(at(time), Duration::from_millis(expected), "{time}");
        }
        // Ten runs that hang.
        let all = (0..10).fold(0, |time, _| time + u64::try_from(at(time).as_millis()).unwrap());
        assert_eq!(all, 14_000);
        assert_eq!(limit(None, now), LIMIT);

        let time = |program, args: &[&str]| {
            let start = Instant::now();
            (run_in_budget(program, args, "", "test").map(drop), start.elapsed())
        };
        let hung = Err(Error::new("test", libc::ETIMEDOUT));
        BUDGET_END.set(Some(Instant::now() + Duration::from_millis(1500)));
        let (first, long) = time("/bin/sleep", &["30"]);
        assert!(first == hung && long >= Duration::from_millis(1400), "{long:?}");
        let (next, short) = time("/bin/sleep", &["30"]);
        assert!(next == hung && short >= LEAST && short < LIMIT / 2, "{short:?}");
        // The next sequence starts again, also directly after a hang.
        MacSystem::default().pf_begin();
        assert_eq!(time("/bin/sleep", &["0.8"]).0, Ok(()));
    }

    #[test]
    fn a_child_that_closes_its_outputs_and_sleeps_is_killed_too() {
        let start = Instant::now();
        let script = "exec /bin/sleep 30 <&- >&- 2>&-";
        assert_eq!(test_run("/bin/sh", &["-c", script], "", Duration::from_millis(300)).err(), Some(Error::new("test", libc::ETIMEDOUT)));
        assert!(start.elapsed() < Duration::from_millis(300) + KILL_LIMIT);
    }

    /// A `pfctl` that lives on after the error could load the old rules later.
    #[test]
    fn after_the_limit_the_child_is_gone_and_no_zombie_is_left() {
        let file = std::env::temp_dir().join(format!("ombra-kill-{}", std::process::id()));
        let script = format!("echo $$ > '{}'; exec /bin/sleep 30", file.display());
        assert_eq!(test_run("/bin/sh", &["-c", &script], "", Duration::from_secs(1)).err(), Some(Error::new("test", libc::ETIMEDOUT)));
        let child: libc::pid_t = std::fs::read_to_string(&file).unwrap().trim().parse().unwrap();
        std::fs::remove_file(&file).unwrap();
        // SAFETY: the signal 0 only asks if the process exists. For a zombie the answer is also 0.
        assert_eq!(unsafe { libc::kill(child, 0) }, -1);
    }

    #[test]
    fn a_child_that_writes_all_the_time_is_killed_at_the_limit() {
        let start = Instant::now();
        let script = "while :; do echo x; done";
        assert_eq!(test_run("/bin/sh", &["-c", script], "", Duration::from_millis(100)).err(), Some(Error::new("test", libc::ETIMEDOUT)));
        assert!(start.elapsed() < Duration::from_millis(100) + KILL_LIMIT);
    }

    #[test]
    fn a_killed_child_leaves_no_zombie() {
        let mut child = Command::new("/bin/sleep").arg("30").spawn().unwrap();
        assert_eq!(reap(&mut child, Instant::now()).unwrap_err().raw_os_error(), Some(libc::ETIMEDOUT));
        child.kill().unwrap();
        assert_eq!(reap(&mut child, Instant::now() + KILL_LIMIT).unwrap(), None);
    }

    #[test]
    fn a_large_input_goes_through_while_the_child_writes() {
        let input = "0123456789abcde\n".repeat(MAX_OUTPUT / 16);
        let output = test_run("/bin/cat", &[], &input, LIMIT).unwrap();
        assert!(output.stdout == input && output.stderr.is_empty());
    }

    #[test]
    fn a_child_that_writes_without_an_end_is_stopped_at_the_size_limit() {
        let start = Instant::now();
        assert_eq!(test_run("/usr/bin/yes", &[], "", LIMIT).err(), Some(Error::new("test", libc::EFBIG)));
        assert!(start.elapsed() < LIMIT);
    }

    #[test]
    fn the_exit_status_a_signal_and_a_missing_program_are_errors() {
        let failed = |program, args: &[&str]| test_run(program, args, "", LIMIT).err().unwrap().code;
        assert_eq!(failed("/bin/sh", &["-c", "exit 3"]), 3);
        assert_eq!(failed("/bin/sh", &["-c", "kill -9 $$"]), -1);
        assert_eq!(failed("/bin/ombra-does-not-exist", &[]), libc::ENOENT);
        // A child that does not read its full input did not see all rules.
        let input = "x".repeat(MAX_OUTPUT);
        assert_eq!(test_run("/usr/bin/true", &[], &input, LIMIT).err(), Some(Error::new("test", libc::EPIPE)));
    }

    #[test]
    fn the_child_gets_no_environment_and_its_two_outputs_stay_apart() {
        assert_eq!(test_run("/usr/bin/env", &[], "", LIMIT).unwrap().stdout, "");
        let output = test_run("/bin/sh", &["-c", "echo out; echo error >&2"], "", LIMIT).unwrap();
        assert_eq!((output.stdout.as_str(), output.stderr.as_str()), ("out\n", "error\n"));
    }

    #[test]
    fn the_filter_state_has_pf_only_as_a_full_word() {
        for (value, expected) in [
            (&b"\0"[..], Some(false)),
            (b"pf\0", Some(true)),
            (b"pf application-firewall\0", Some(true)),
            (b"socket pf\0", Some(true)),
            (b"socket interface ip\0", Some(false)),
            (b"pfx\0", Some(false)),
            (b"PF\0", Some(false)),
            (b"", None),
            (b"pf", None),
            (b"pf\0\0", None),
            (b"\xff pf\0", None),
        ] {
            assert_eq!(has_pf(value), expected, "{value:?}");
        }
    }

    #[test]
    fn each_sysctl_goes_to_its_own_field() {
        let state = |words: &[u8], netagent: i32, flows: i32| {
            state_from(|name| match name.to_str().unwrap() {
                "net.filter_state" => Ok(words.to_vec()),
                "net.link.generic.system.enable_netagent" => Ok(netagent.to_ne_bytes().to_vec()),
                "net.necp.nexus_flow_count" => Ok(flows.to_ne_bytes().to_vec()),
                _ => Err(errno(libc::ENOENT)),
            })
        };
        assert_eq!(state(b"pf\0", 0, 5), FilterState { pf: Some(true), netagent_off: Some(true), nexus_flows: Some(5) });
        assert_eq!(state(b"\0", 1, 0), FilterState { pf: Some(false), netagent_off: Some(false), nexus_flows: Some(0) });
        assert_eq!(state_from(|_| Err(errno(libc::ENOENT))), FilterState::default());
    }

    #[test]
    fn this_macos_has_the_three_sysctls_in_the_known_format() {
        let state = filter_state();
        assert!(state.pf.is_some() && state.netagent_off.is_some() && state.nexus_flows.is_some());
        assert_eq!(sysctl(c"net.ombra_does_not_exist").unwrap_err().raw_os_error(), Some(libc::ENOENT));
    }

    /// The loopback interface has the index 1 on macOS.
    #[test]
    fn both_test_packets_work_on_loopback() {
        for host in ["127.0.0.1", "::1"] {
            let listener = TcpListener::bind((host, 0)).unwrap();
            let address = listener.local_addr().unwrap();
            assert!(connect(address, 1).is_ok(), "{host}");
            // Nobody listens on the port of this client, and no other program can take it now.
            let client = TcpStream::connect(address).unwrap();
            let refused = connect(client.local_addr().unwrap(), 1).unwrap_err();
            assert_eq!(refused.raw_os_error(), Some(libc::ECONNREFUSED), "{host}");
            let receiver = UdpSocket::bind((host, 0)).unwrap();
            receiver.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            send(receiver.local_addr().unwrap(), 1).unwrap();
            assert_eq!(receiver.recv(&mut [0; 9]).unwrap(), 0, "{host}");
            // The socket of the packet has the address that the kernel selects, as the QUIC socket of the core (P74).
            assert_eq!(source(receiver.local_addr().unwrap(), 1), Some(host.parse().unwrap()), "{host}");
        }
    }

    #[test]
    fn a_missing_interface_gives_enxio_and_sends_nothing() {
        for family in [Family::V4, Family::V6] {
            for interface in [0, 999_999] {
                for packet in [connect, send] {
                    assert_eq!(packet(target(family).1, interface).unwrap_err().raw_os_error(), Some(libc::ENXIO));
                }
            }
        }
    }

    #[test]
    fn the_test_connect_ends_after_200_ms_without_an_answer() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        // SAFETY: the call has no pointer, and the descriptor is open. It makes the queue of the listener short.
        check(unsafe { libc::listen(listener.as_raw_fd(), 1) }).unwrap();
        let time = || {
            let start = Instant::now();
            connect(listener.local_addr().unwrap(), 1).unwrap();
            start.elapsed()
        };
        // With a full queue, the kernel does not answer.
        let slow = (0..20).map(|_| time()).find(|time| *time >= Duration::from_millis(200)).unwrap();
        assert!(slow < Duration::from_millis(500), "{slow:?}");
    }

    #[test]
    fn an_interface_without_a_global_ipv6_address_has_no_ipv6_result() {
        assert!(has_v6(1, |address| address.is_loopback()).unwrap());
        // Only lo0 has the loopback address, and each Mac has more interfaces.
        assert!((2..=8).all(|interface| !has_v6(interface, |address| address.is_loopback()).unwrap()));
        for interface in [0, 1, 999_999] {
            assert!(!has_v6(interface, is_global).unwrap());
            assert_eq!(self_test(Family::V6, interface), Probe::NoAddress);
        }
        // Nobody knows if there is an address: a test that cannot run must not go away without a word (LO-13).
        assert_eq!(test_family(Family::V6, 1, |_| Err(errno(libc::EMFILE))), Probe::Broken);
        for global in ["2000::1", "2001:db8::1", "3fff::1"] {
            assert!(is_global(global.parse().unwrap()), "{global}");
        }
        for local in ["::", "::1", "1fff::1", "4000::1", "fe80::1", "fc00::1", "fd00::1", "ff02::1", "::ffff:192.0.2.1"] {
            assert!(!is_global(local.parse().unwrap()), "{local}");
        }
    }
}
