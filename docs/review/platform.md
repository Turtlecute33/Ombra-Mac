# Review: platform truth and the root probe (PL)

Checked: each platform statement of `docs/DESIGN.md` against its research finding, the 27.3 SDK headers, the man pages, public Apple source (`xnu-12377.121.6`, `configd-1405.120.5`, `bootp` main), Homebrew on this Mac, and the M0 probe of §15.
How: read-only commands, the system log of the last start of this Mac, and small programs without root. Nothing ran as root. No network state changed. Kernel source is for macOS 26, so it is likely and not proven for macOS 27.

### PL-1 [high] [fixed] The watchdog and the clean-up do not survive Ctrl-C, a closed window or a crash
PROBLEM: §15.2 starts "a separate `/bin/sh`" as watchdog and lets the zsh script clean up "at Ctrl-C".
- A background `/bin/sh` is in the process group of the probe. Test here in a pseudo-terminal: Ctrl-C ended the background shell together with its parent. Closing the terminal ended it too. The same shell after `setsid()` survived both. macOS has no `setsid` command, so a zsh script cannot do this alone.
- The script is not root. Its clean-up needs a second `sudo`. The `sudo` ticket ends after 5 minutes (`man sudoers`, `timestamp_timeout`), and the probe runs longer. After a closed window there is no terminal for the password.
- The watchdog removes only the anchor and the token. If the parent dies in P6, P8 or P9, a child keeps the `utun`, the `/1` routes and the DNS keys. The Mac then has no network, also with an empty anchor.
- One fixed limit of 15 minutes is too short for P7 and P9, which wait for the owner. If it ends in a step, the rules go away and the step reports `FAIL`. For P6 this reads "the design is not possible".

FIX: Replace the second and third rule of §15.2 with this text:
"The script calls `sudo` one time. All steps and the clean-up run in this one root program. Before the first change, the program forks a guard. The guard calls `setsid`, ignores INT, HUP and TERM, and holds the read end of a pipe. Only the main program holds the write end. Each child closes it. When the pipe closes, or when the deadline of the step ends, the guard does the full clean-up: stop the children, flush the anchor, release the token (from a root-only file, written directly after `pfctl -E`), remove the test job and the test files. Each step sets its own deadline: 2 minutes, and 10 minutes for P7 and P9. An ended deadline gives `SKIP`, never `FAIL`."
VERIFY: a test without root with a pseudo-terminal and a fake clean-up that writes a file. Four cases: Ctrl-C, closed terminal, `kill -9` of the main program, ended deadline. The file must exist after each case. In M0, the owner presses Ctrl-C one time in P2 and sees `CLEAN`.

RESOLUTION: §15.2, "The guard", and one `sudo` in §15.1.

### PL-2 [high] [fixed] With FileVault on, the lock at boot starts only after the password. The open window is not short
PROBLEM: §6.2 says that launchd starts the daemon, locks and connects "before the login of the user", and that "a short time" stays open. §6.11 and §1.1 build on "the lock at boot". The README tells users to turn FileVault on (§9.1). MP-20 has the limit in one sentence, but the design does not use it.
- The daemon, its plist and `wanted` are on the data volume (`df` shows this for `/Library/LaunchDaemons`, `/Library/PrivilegedHelperTools` and `/Library/Application Support`). FileVault is on here (`fdesetup status`).
- The system log of the last start shows two system starts. Times are seconds after the kernel start, from one start (estimate):

| Time | Event |
|---|---|
| +12 s | Wi-Fi is up, and DHCP is bound 1 s later, in the system before the password |
| +15 s | `mDNSResponder` has open TCP connections on `en0`. `apsd`, `timed` and `trustd` also run |
| +62 s | After the password: launchd starts again ("mount-phase-2") |
| +63 s | `configd` and the system daemons start again |
| +75 s | The first programs of the user start |
| +79 s | `en0` is up again. DHCP is bound at +80 s |

- So Apple services use the real address for as long as the Mac waits for the password. No daemon in `/Library` can stop this. T3 ("Locked each time", capture at the router) shows this traffic and has no rule for it.
- The good part: the second window can be zero, because `en0` came back about 15 s after the daemons started.

FIX: Change §6.2: "With FileVault on, the daemon starts only after the user types the password. Before that, macOS runs a small system with its own network. Ombra cannot block it. Programs of the user do not run in it. After the password, the daemon locks before or shortly after the network comes back [owner T3]."
Change §9.4 item 3 and the row "Lock after a daemon crash and after a restart" in §1.1: "not before the password at a cold start". Change T3: "Two numbers. (a) Before the password: list what the router sees. This is no failure. (b) After the password: time from the first packet to `locked`, and no packet of a user program in it." Correct MT-27, row "Boot", in the same way.
VERIFY: T3 with FileVault on. Compare the lock time in `ombrad.log` with `log show --predicate 'subsystem == "com.apple.IPConfiguration"'` for each of the 5 starts.

RESOLUTION: §6.2, §9.4 item 3, §1.1 and T3 with two numbers. The research file MT-27 is not changed: this revision may write only the design and the reviews.

### PL-3 [high] [fixed] No probe step tests the state in which the product runs
PROBLEM: The probe tests the parts alone. The release needs all parts at the same time. These points have no step:
1. **The daemon socket while our service is primary.** P2 (b) and (c) test the group rule before the `utun` exists. P4 tests the scoped route before P5 moves the default route. After P5, `configd` changes the default route of `en0` to a scoped one (MT-8). If a bound socket has no route in that state, Ombra never connects. CB-16 asks for this check.
2. **The write path.** P1 checks only the header of read packets. No step writes a packet into the `utun`. `writev` with the header, the `pf` state for the reply and the rule `ombra-tun-in` stay unproven until M1.
3. **The DNS answer.** P5 counts queries, but nobody answers them. A query that arrives does not prove that `mDNSResponder` accepts our answer.
4. **The rules `ombra-loop` and `ombra-src`.** No step sends a packet that must hit them.

FIX: Add to P5: "The lock has the full rules with part U. (a) The probe answers each A query in the `utun` with `192.0.2.7`. (b) A program without root calls `getaddrinfo` and must get `192.0.2.7`. (c) A TCP connect with group 28514 and `IP_BOUND_IF` to `1.1.1.1:443` must work. (d) The same socket without `IP_BOUND_IF` must fail, and `ombra-loop` must count. (e) A UDP packet from a socket that is bound to the address of the physical interface and to the `utun` with `IP_BOUND_IF` must be blocked, and `ombra-src` must count."
P8 repeats all of this in the sandbox. If (c) fails: use the fallback of P4 (own scoped default route). If (a) or (b) fails while the queries arrive: check the write path with a UDP echo before the DNS variants.
VERIFY: P5 (a) to (e) pass in the probe result.

RESOLUTION: §15.3 P5 is now the full state with (a) to (e). P8 runs all of it in the sandbox. §4.3 has the marks.

### PL-4 [high] [fixed] P9 can leave a root job that a restart does not remove
PROBLEM: §15.1 says: if the last line is not `CLEAN`, restart the Mac, because "`pf` rules do not survive a restart". P9 installs a root job "with the plist keys of §13.2". These include `RunAtLoad` and `KeepAlive`. §15.3 does not name the folder of the plist. launchd loads each plist of `/Library/LaunchDaemons` at each start (`man launchd`). So after a crash in P9 with the plist there, the restart starts the test daemon again, and it stays. A plist there can also add a "background item" to Login Items. In case (d) the daemon ends with status 1, so `KeepAlive` starts it again every 10 s.

FIX: Add to §15.2: "The plist, the test daemon and the token file are in one folder with a fixed name, `/Library/Application Support/Ombra-Probe` (root, 0700). The probe loads the job with `launchctl bootstrap system <path>`. It never writes to `/Library/LaunchDaemons` or `/etc`. Only P10 writes to `/Applications` and `/Library/PrivilegedHelperTools`, with `app.ombra.mac.probe` in each name. Case (d) has no `KeepAlive`. P0 stops if this folder or the job label exists, and tells the owner to run `ombra-probe cleanup`." Change §15.1: "After a restart, run `sudo ombra-probe cleanup` one more time. It removes the folder, the test app and the package receipt."
VERIFY: `kill -9` the probe in P9. The guard (PL-1) removes the job. `launchctl print system/app.ombra.mac.probe` gives an error, also after a restart.

RESOLUTION: §15.2 and §15.1 ("After"). P9 (c) has no `KeepAlive`. P0 stops if something is left.

### PL-5 [medium] [fixed] P9 cannot pass with the sandbox text of the product
PROBLEM: P8 loads the text of `daemon/sandbox.sb`, and P9 uses "the sandbox". The profile permits `mach-register` only for `app.ombra.mac.daemon` (§9.3). The test service is `app.ombra.mac.probe`. With `(deny default)` the job cannot check in its name (from the profile text, a run needs a launchd job). P9 then fails for a reason that says nothing about the pin, and §7.3 selects the wrong fallback. Apple's own profiles name each service in the same way (`com.apple.nehelper.sb`), so the rule matters.
FIX: Use a second parameter in §9.3: `(allow mach-register (global-name (param "SERVICE")))`. The daemon gives its label, the probe gives its own. The text stays the same for both. Tested here: the profile compiles with the parameter, and it returns an error if the parameter is absent.
VERIFY: P9 (a) gets a reply with the unchanged file. A unit test loads the profile without `SERVICE` and expects an error.

RESOLUTION: §9.3: parameter `SERVICE`. Tested again: a missing parameter gives an error.

### PL-6 [medium] [fixed] P2 has no control measurement, so a normal network can look like a `pf` failure
PROBLEM: P2 (c) sends UDP with group 28514 to `1.1.1.1:53`. Some routers and providers block or redirect port 53 to other servers. If there is no answer, the text of P2 says: replace the group rule. This is a large design change for a fault of the network. P2 (a) has the opposite problem: "blocked" is also the result of a network without internet.
FIX: Add to P0: "Do (a), (b), (c) and (e) one time without rules. (a), (b) and (c) must work. If one does not work, that case is `SKIP` in P2, and the probe asks for another address." Print both results.
VERIFY: run the probe one time with an address that does not answer. P2 must report `SKIP`, not `FAIL`.

RESOLUTION: §15.3 P0, control measurement.

### PL-7 [medium] [fixed] P5 cannot count the queries that try to leave outside the tunnel
PROBLEM: The pass rule is "all queries are in the utun", and the text says that a query on the physical interface "goes to the counter". The rule set of §5.7.3 without part L has no port 53 rule outside the `utun`. Such a query goes to `ombra-out`, together with each other blocked packet of the Mac. While the Mac is locked, that counter always grows. So the pass rule has no measurement.
FIX: The probe adds one rule before `ombra-out`: `block return out quick on ! utunN proto { udp tcp } from any to any port { 53 853 } label "probe-dns"`. Pass: `probe-dns` stays 0 for the lookups of the random name, or its number is printed and explained (scoped resolvers of `en0` can also ask). The syntax passes `pfctl -o none -nf -` here.
VERIFY: P5 prints `probe-dns` as its own number.

RESOLUTION: §15.3 P5, rule `probe-dns`. Its syntax was tested again.

### PL-8 [medium] [fixed] P7 measures the wrong thing and has no number for "about 0"
PROBLEM: P7 decides the largest known gap (MT-39), the hint text and owner decision D6. But:
- It counts all bytes of the physical interface. Broadcasts, retransmissions and the servers that still send are in this number. "About 0" is not defined.
- It locks without a `utun`. In the product, the apps also see a new primary interface and new DNS. Apple's network code can move or end a flow at that moment. So P7 can say "leak" for a case that the product does not have.
- "One in another app" is not defined. `curl` uses BSD sockets, which `pf` sees, so it proves nothing.

FIX: "Lock with part U, routes and DNS, as in P5. Client 1 is a small Swift program that downloads with `URLSession` (HTTP/3 permitted) and prints its own byte count each second. Client 2 is Safari. Read its bytes with `nettop -P -L 1 -t wifi -t wired -J bytes_in,bytes_out`, one time each second. Pass: in seconds 30 to 60 after the lock, each client gets less than 1 % of its rate before the lock. Print the open flows of `skywalkctl flow` as a number."
VERIFY: the result has two rates for each client. `nettop` runs here without root and gives numbers per process.

RESOLUTION: §15.3 P7: two named clients, full state, the 1 % rule.

### PL-9 [medium] [fixed] P1 cannot send its packets, and its batch count does not show the effect of the option
PROBLEM: P1 sends 200 UDP packets into the `utun` before P4 adds a route. A socket that is bound to a `utun` without a route cannot connect: on this Mac, `utun0` to `utun4` give `ENETUNREACH`. Packets to the own /32 address go to `lo0`.
The pass rule "the batch is larger than 1" does not prove the option. Each read turns the output queue on again (`if_utun.c:2903`, `utun_ctl_rcvd`), so a fast loop can also read more than 1 packet with the value 1.
FIX: P1 adds one host route to `192.0.2.1` through the `utun`. It sends 200 packets, waits 50 ms, and reads the number of waiting packets with `getsockopt(SO_NUMRCVPKT)` before the first read. It does this with the value 1 and with the value 64. Pass: 1 and 64. `SO_NUMRCVPKT` is in the public header `sys/socket.h` and works here on a local datagram socket. If it does not work on the control socket, use `FIONREAD`.
VERIFY: P1 prints both numbers.

RESOLUTION: §15.3 P1: host route, and the number of waiting packets for the values 1 and 64.

### PL-10 [medium] [fixed] Two fallbacks are not real
PROBLEM:
1. **P2 (b) and (c).** If the group rule does not match, the design changes to `user root` and an address table. The kernel gets the user and the group from the same lookup (`pf.c:4136`, `pf_socket_lookup`, fills `lookup.uid` and `lookup.gid` together). If the lookup fails, `user root` fails in the same way. The new counter `net.pf.socket_lookup_contended` (MT-21) points at exactly this lookup.
2. **P3.** If the reload of `/etc/pf.conf` removes our rules, the design changes to an own `anchor "ombra"` line in the loaded main ruleset. MT-19 says that this reload deletes such a line, and `com.apple.pfctl` does the reload at each boot. So this fallback has the fault that it must repair. The Mac is then open for up to 10 s at each boot.

FIX: P2: "Print the label counters and `net.pf.socket_lookup_contended`. If the lookup is the cause: use only the table of relay and API addresses, without an owner. Record the cost: each program can then reach the relay addresses outside the tunnel (MT-11)." P3: "If the rules go away: stop and ask the lead. The two options are an own line in `/etc/pf.conf`, which a macOS update can replace, or the detection every second for the first minute after a boot."
VERIFY: the probe result names the cause of a failed (b) or (c): lookup, state or network.

RESOLUTION: §15.3 P2 and P3: the two false fallbacks are removed.

### PL-11 [medium] [fixed] P2 (f) does not test the DHCP renewal and changes the network service of the Mac
PROBLEM: The question of P2 (f) is the rule with `user root` for the renewal (§5.7.3).
- `ipconfig set <interface> DHCP` starts DHCP from the beginning. The start sends broadcasts. IPConfiguration sends broadcasts through `/dev/bpf`, which `pf` does not see (`bootplib/udp_transmit.c`: broadcast uses bpf, else the socket). Only the renewal to the server uses the socket on port 68 (`dhcp.c`, RENEW). So the outgoing rule can be wrong and (f) still passes.
- `man ipconfig`: the command is only for "a test and debug context". It removes the existing services of the interface and makes "a new temporary network service". The clean-up of §15.2 does not put the old service back, and P0 does not compare it.

FIX: Remove (f) from the probe. Add the labels `ombra-dhcp-out` and `ombra-dhcp-in` to the two IPv4 DHCP rules. T18 is the test: the lock is on for more than half of the lease time, the address stays, and both labels count. Remove "[probe P2]" from the DHCP line in §5.7.3 and write "[owner T18]".
VERIFY: T18 with the two counters. `ipconfig getpacket <interface>` shows the lease time.

RESOLUTION: §15.3 P2 has no DHCP step. T18 tests the renewal with the two labels of §5.7.3.

### PL-12 [medium] [fixed] P0 does not see a VPN that is connected but not primary, or that starts later
PROBLEM: P0 looks one time, and only at the primary interface. The official app is installed and connected on this Mac now, and it starts with the login. Other VPN profiles are installed too. A VPN that connects in P7 (Wi-Fi off and on) or P9 (sleep) changes the DNS and the default route. P5 then gives a wrong result. The compare at the end also shows a difference.
Good news: a normal user can read all this. `scutil --nc list` shows each VPN with its state, and `scutil --nc show <id>` shows `OnDemandEnabled`. On this Mac it is `FALSE` for each profile.
FIX: Add to §15.2: "P0 stops if a service of `scutil --nc list` is `Connected`, `Connecting` or `Disconnecting`, or if one has `OnDemandEnabled : TRUE`. The probe repeats this check before each step. A new connection gives `SKIP` and the clean-up." §15.3 needs an entry for P0 with these rules, because P0 has no pass rule now.
VERIFY: start the probe while the official app is connected. It must stop before the first change.

RESOLUTION: §15.3 P0, and the check before each step.

### PL-13 [medium] [fixed] The package step of §13.5 does not work, and the nearest repair changes `/Applications`
PROBLEM: Step 3 uses `pkgbuild --component Ombra.app` with `BundleIsVersionChecked` false.
- `pkgbuild` refuses this: "--component-plist can be used only when a --root is specified" (tested, exit 1; also in the man page).
- With `--component` alone, the version check stays on (`<bundle-version>` names the app in `PackageInfo`). At a return to an older release, Installer keeps the newer app and writes the older daemon. The pin then refuses the app. If `wanted` is on, the Mac is locked and has no working app.
- With `--root` and a component list, the bill of materials has the entry `.` with mode `40755 0/0`, and `PackageInfo` has `overwrite-permissions="true"`. `/Applications` is `root:admin 0775`. The install can change it to `root:wheel 0755`, and then no administrator can add an app without a password. §13.5 says that two packages prevent this. That is true only for `--component`, where the entry `.` has the mode 0.
- The daemon package has a similar trap: a stage folder from `mktemp -d` puts `.` with mode `40700` in the package (tested).

FIX: Write in §13.5: "3. `pkgbuild --component` as before. Then `pkgutil --expand`, make `<bundle-version/>` empty in `PackageInfo`, and `pkgutil --flatten`. 4. The stage folder has the mode 0755. The build stops if `lsbom` shows another mode than 0 for `.` in the app package, or another mode than 40755 in the daemon package." All steps work here without root, and `productbuild` accepts the result.
VERIFY: the `lsbom` check in `build-pkg.zsh`. P10 installs version 2 and then version 1 of the test app, and expects version 1.

RESOLUTION: §13.5 steps 3 to 5. The second package is gone, so only the empty `<bundle-version/>` and the `lsbom` check stay. P10 installs version 2, then version 1.

### PL-14 [medium] [fixed] The self-test uses a counter that all blocked programs change
PROBLEM: §5.7.5 calls the counter of `ombra-out` "the proof". Each blocked packet of the Mac adds to this counter. While the Mac is locked, programs try all the time. A growth during the 200 ms does not say that our test packet was blocked. The IPv4 and the IPv6 test also share the counter. If `pf` stops to filter IPv6, blocked IPv4 packets still give `Ok`. The app then shows "Protected" for a broken lock. MT-24 names two past cases in which macOS did not obey `pf` rules, so a partial fault is a real case.
FIX: Add two rules directly before `ombra-out`, always loaded:
`block return out quick inet proto tcp from any to 192.0.2.1 port 9 label "ombra-test4"`
`block return out quick inet6 proto tcp from any to 2001:db8::1 port 9 label "ombra-test6"`
Step 4 of §5.7.5 then reads the label of its own family. `Ok` needs one more packet in that label. Both rules pass `pfctl -o none -nf -` here. With this, P2 (d) and T10 get an exact number.
VERIFY: a unit test of `self_test` with a fake counter: `ombra-out` grows, `ombra-test6` does not, the result is `Broken`.

RESOLUTION: §5.7.3 and §5.7.5: `ombra-test4` and `ombra-test6`.

### PL-15 [medium] [fixed] The installer steps miss two launchd cases, and P10 never starts an installed daemon
PROBLEM:
- `launchctl bootstrap` fails for a disabled service (`launchctl error 119`, "Service is disabled"). The disabled state stays across restarts and across a removal of the plist (`man launchctl`, `enable`). `launchctl print-disabled system` on this Mac has such entries of other products. `postinstall` (§6.1) does not call `enable`.
- `bootout` can return before the job is gone (errors 36 and 37 are "in progress"). A `bootstrap` that comes too early fails. The package then ends with an error, and with `wanted` on the Mac stays locked without a daemon.
- P10 installs a text file and a dummy app. It does not test what `postinstall` does: a plist from a here-document, `bootstrap` inside Installer, and a self-signed binary that came from a quarantined package. MP-22 asks for this test. §18 item 5 says that P10 settles it.

FIX: `preinstall`: "`bootout`, then wait until `launchctl print` fails, at most 15 s." `postinstall`: "`launchctl enable system/app.ombra.mac.daemon`, then `bootstrap`, then `print`." P10: "The payload is the test daemon of P9. `postinstall` writes its plist to the probe folder (PL-4), enables it and starts it. Pass: the client gets a reply from the installed daemon. Then run `launchctl disable`, install again, and expect a reply."
VERIFY: P10 as above. T15 for the real package.

RESOLUTION: §6.1 steps 2 and 4. P10 installs a real daemon and repeats it after `launchctl disable`.

### PL-16 [medium] [fixed] Some platform statements have no proof and no mark
PROBLEM: The design promises a mark for each statement that is not proven. These have none, or have a mark that does not test them:

| Statement | Section | Basis | What settles it |
|---|---|---|---|
| A bound socket keeps its route while our service is primary | 4.3, 5.5 | MT-11, CB-16, live only with the official app | PL-3 (c) |
| `writev` into the `utun`, reply through the `pf` state | 4.3, 5.4 | Source only | PL-3 (a), (b) |
| The lock at boot comes before the login | 6.2 | MP-20 says the opposite for FileVault | PL-2, T3 |
| `XPCSession` with `.privileged` against our C listener | 7.1 | MP-8: "VERIFY". P9 has a client of the probe, not a Swift client | P9: write the client in Swift with `XPCSession`, one push included |
| `requiresApproval` when the user turns the service off, and "after a restart, the lock is off too" | 8.6 | Header text; MT-25, last row, "likely, not tested" | T14: read the status and restart one time |
| The rules block the outer packets of another VPN | 6.13 | MT-26, by reading | T7: connect the official app one time while locked |
| `bootstrap` in `postinstall`, start of the installed binary | 6.1 | MP-22, "VERIFY" | PL-15 |
| The core works in the sandbox | 9.3 | Only a Perl program and the probe, no core | PL-18 |

FIX: Add the mark of the last column to each statement. Extend P9, T7 and T14 as the table says.
VERIFY: a search of the design for each row shows a mark.

RESOLUTION: Marks added in §4.3, §6.1, §6.2, §6.13, §7.1 and §8.6. P9 has a Swift client. T14 and T21 have the two owner tests. §9.3 says that the core was not run in the profile yet.

### PL-17 [medium] [fixed] `CLEAN` compares a number that changes by itself and leaves out what can stay behind
PROBLEM: §15.2 compares the "number of anchors and routes". The number of routes changes without the probe: here `netstat -rn` had 107 lines, and 116 lines one minute later, with no change by a person. So the probe reports a difference on a clean Mac, and §15.1 then tells the owner to restart. The list also has no entry for things that the probe can leave: the test job, the enable token, the test app, the receipt, the test folder, `net.filter_state`, `enable_netagent`, and the `utun` devices.
FIX: Replace the list in §15.2: "The summary has: the `pf` state and the number of tokens (`pfctl -s References`), the text of the probe anchor (empty), the two sysctls of MT-18, the names of the `utun` devices, the interface of the default route and of `192.0.2.1`, the resolver list, the job label, the probe folder, the receipt, the test app, and the owner and mode of the three folders of P10. It has no counters." For each difference, the last lines print the one command that removes it.
VERIFY: run `ombra-probe` with only P0 and the end compare, two times with 10 minutes between. Both runs print `CLEAN`.

RESOLUTION: §15.2, "`CLEAN` compares values that do not change by themselves".

### PL-18 [low] [fixed] The profile makes false alarms, and no test runs the core in it
PROBLEM: P8 passes if there are "the same results as before" and prints the denied operations from the system log. With the profile of §9.3, each `if_nametoindex`, `getifaddrs` and name lookup gives denials here: `system-info net.link.addr` (about 98 reports for each call) and one kernel control, `com.apple.netsrc`. The calls still work. But the owner sees a long list of denials, and a real one is hard to find. P8 also has no core. So a file or a service that `aws-lc-rs`, `tokio` or the API client needs shows only in M1, on the owner's Mac. Note: `/dev/null` and `/dev/urandom` cannot be opened in the profile. `Stdio::null()` for the `pfctl` child fails for this reason. The three pipes of §5.7.1 are correct, so write the reason there.
FIX: Add `(allow system-info (info-type "net.link.addr"))` and `(control-name "com.apple.netsrc")` for `network-outbound`. Apple's profiles have both (`racoon.sb`, `system.sb`). With them, a lookup gave no denial here. Add a unit test in §14.1: a child process loads the profile and runs the tunnel lab of the core on the loopback interface.
VERIFY: P8 prints an empty list, except for the two planned denials. The lab test passes in the profile without root.

RESOLUTION: §9.3 has both rules. The lab of the core is test code, so another crate cannot call it: `test.zsh` runs its test binary in the profile.

### PL-19 [low] [fixed] The rule `ombra-loop` names a group but no protocol
PROBLEM: `block return out quick on utun9 group 28514` has no `proto`. `man pf.conf` says that for other protocols than TCP and UDP "these parameters are ignored". If this text is right on macOS 27, the rule blocks all ICMP of all programs in the tunnel. The public kernel does something else: the lookup gives no group, and the rule does not match (`pf.c:4136` and `pf.c:5335`). The man page and the source do not agree, and the macOS 27 source is not public.
FIX: Write `block return out quick on utun9 proto { udp tcp } group 28514 label "ombra-loop"`.
VERIFY: `ping` to a public address in T6 while connected. The stored rule text in the unit test has the protocol.

RESOLUTION: §5.7.3, rule `ombra-loop` with `proto { udp tcp }`. T6 has `ping`.

## Checked and sound
- All call numbers and sizes of §5.4 and §5.5 agree with a C program on the 27.3 SDK, also `SIOCDIFADDR_IN6`, the power messages and `UTUN_OPT_MAX_PENDING_PACKETS`.
- The rule text of §5.7.3 passes `pfctl -o none -nf -` with and without the parts U and L.
- §9.3 as a normal user, with hardened runtime and both memory-tagging entitlements: control and route sockets, `IP_BOUND_IF`, dynamic-store notifications on a queue, record lock, atomic write, `IORegisterForSystemPower`, `pfctl` as a child, `/sbin/route` denied. The `RootDomainUserClient` rule is necessary.
- The sandbox gives no denial for the `utun` connect with the rule of §9.3, and gives one without the rule. Only the root right is missing in the test.
- `configd` permits store writes for effective user 0 and only logs `Setup:` writes (`session.c`, `checkWriteAccess`).
- `com.apple/000.ombra` counts as a custom anchor. The three excluded names are as in §5.7.2 (`pf.c`, `compatible_anchors`).
- `UTUN_OPT_MAX_PENDING_PACKETS` is reset at bind, can be set after `connect`, and can be read back (`if_utun.c`).
- A push from a plain C listener reaches an `XPCSession` in Swift, on the same session as the replies. After a cancel the session is dead, so the reconnect rule of §8.2 is necessary.
- `ViewState = SwiftUI.State` updates the view at run time on macOS 27.3.1. `@State` does not build. The open VERIFY note of MC-4 is answered.
- `statusForLegacyPlist` works for a normal user: 1 for an installed daemon, 0 for a missing plist. Both agree with §8.6.
- The plist of §13.2 passes `plutil -lint`. `Umask` as the text `077` is octal (`man launchd.plist`). `KeepAlive` true and `ProcessType` are as the man page says.
- `depends_on macos: :golden_gate` means macOS 27 or later in Homebrew. The order of the uninstall steps and the error for an absent script are as in §13.6.
- `RTM_GET` for `en0` finds a gateway while another VPN is primary. This supports P4, but it is not our service.
- A normal user can bind UDP port 99 on `0.0.0.0`, so the `user root` rules for DHCP are useful.
