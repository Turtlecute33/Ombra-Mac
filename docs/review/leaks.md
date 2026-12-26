# Review: leaks and the kill switch

2026-12-23. Checked: each state, transition and sequence of `docs/DESIGN.md`, and the `pf` text line by line, against `macos-tunnel.md`, the Ombra core, Mullvad (`firewall/macos.rs`), Homebrew 7.0.22 and the public kernel source `xnu-12377.121.6` (macOS 26, written "XNU" below).
How: by reading, and with `pfctl -o none -nf` as a normal user (the 4 rule variants and each rule proposed here: exit 0). Nothing ran as root. Kernel findings are not proven on macOS 27.

### LK-1 [high] [fixed] The app says "Protected" while old connections can still leave on `en0`
PROBLEM:
- §6.11 calls open user-space flows "the largest known gap". `pf` does not see them, and the kernel source does not stop them (MT-39).
- §7.4 defines "Protected" as `phase == connected` and `lock == ok`. It ignores `restartApps`. The self-test cannot see these flows either (§5.7.5).
- So the first Connect of each new user has this result: a Safari download can continue with the real IP address, and the menu shows the green "Protected" with a hint that the user can close. This breaks the checklist row "The lock tells the truth" (§9.2).
- T4 passes with "no old flow on `en0`, **or the hint text is correct**" (§14.4). So T4 passes also with a leak. §1.1 then permits the text "Better" for leak blocking "after T1 to T7 pass".
- `restartApps` is set only at a lock with a logged-in user. After `pfctl -d` and a repair, user-space networking was on again for up to 60 s, but the hint does not come back.

FIX:
- §7.4: "Protected" needs `phase == connected`, `lock == ok` **and** `restartApps == false`. Else the headline is "Connected" and the detail is "Apps that were open can still use your real address." To close the hint does not change the headline.
- §6.11: set `restartApps` after each lock or repair that finds `net.necp.nexus_flow_count` above 0. A count of 0 proves that no old flow exists. A higher count is only a hint (MT-38).
- §15.3 P7: add a step before the Wi-Fi step. The probe clears `IFF_UP` on the physical interface with `SIOCSIFFLAGS` (public, `sys/sockio.h:83`), waits 2 s, sets it again and counts the bytes. If the bytes go to 0, `Machine::lock` does this itself at each new lock with a count above 0. This needs no private call, so F3 stays. It is not proven that this works for Wi-Fi.
- T4: remove "or the hint text is correct". If T4 fails, §1.1 row "official default mode" becomes "Better for new connections only".

VERIFY: unit test: no state with `restartApps == true` gives "Protected". P7 with the new step. T4 with a byte count on `en0` that excludes the relay address.

RESOLUTION: §7.4, §6.11, §5.7.5, §1.1, T4. "Protected" needs `oldFlows == false`. The value comes live from `net.necp.nexus_flow_count`, so no flag is stored. P7 (b) tests the interface restart. D6 decides if it becomes automatic.

### LK-2 [high] [fixed] Five errors before the lock leave the Mac open at boot
PROBLEM:
- §5.2 loads the lock in step 6. Steps 3 to 5 can stop the daemon first: `setgid`, "Stop if it is a link, or if owner or mode are not `root` and 0700", the record lock, and the start of the log.
- After a restart no `pf` rule exists (MT-25). So with `wanted` on, a changed folder mode, a full disk or a file error gives this result: the daemon stops, launchd starts it again each 10 s, and the Mac stays open without a time limit.
- §5.9 says "`wanted` cannot be read: treat it as on", but the check of the folder stops the process before this rule applies. This breaks F5 (fail closed).

FIX: new order in §5.2:
1. Arguments, root check, `umask`, `setgid` (an error is remembered, not fatal here).
2. Read the wish with `lstat` and without following links. The result is "off" only if the folder is absent, or if the folder is correct and `wanted` is absent. Each other result is "on".
3. If "on": `Machine::lock`. A token that cannot be written is not an error: it only keeps `pf` on.
4. Only then the folder checks, the log and all other steps. An error there ends the process, and the lock stays.

Only one reason may stop the daemon before the lock: another live process holds the record lock.

VERIFY: unit test with `FakeSystem`: wrong mode, link, no space, no log file, `setgid` error. In each case `pf_load` is the first system call. Owner: `chmod 0755` on the folder, restart, then T1.

RESOLUTION: §5.2. No check ends the daemon before the lock decision, except a live process with the record lock. A bad folder counts as "wish on" and gives recovery mode (§5.2.1). T3 has the `chmod` case.

### LK-3 [high] [fixed] A failed lock step at boot loads no rules, and the next try comes after 60 s
PROBLEM:
- §5.7.4 step 1 checks the main ruleset before step 2 loads our rules. If the anchor call is not first, `Machine::lock` returns `LockError::Anchor` and our rules are **not loaded**. But a loaded anchor blocks most or all traffic also in second place.
- Step 1 can fail for a short time at boot. The daemon runs `pfctl -f /etc/pf.conf` while `com.apple.pfctl` does the same. The second start of a transaction makes the ticket of the first one invalid, and the first commit gets `EBUSY` (XNU `pf_ioctl.c:964-985`, `4322-4330`). The design has no text for an error of this command.
- §6.2: "tries the lock again each 60 s". So a short error at boot opens the Mac for 60 s, exactly when system programs and login items connect.

FIX:
- §5.7.4: new order for `lock`: (a) load our anchor, (b) enable `pf`, (c) flush states, (d) check the anchor call and repair the main ruleset, (e) wait for the sysctls, (f) self-test. With `wanted` on, an error in one step does not skip the later steps.
- §6.2: after an error, try again after 0.1, 0.2, 0.5, 1 and 2 s, then each 5 s until the self-test is not `Broken`.
- A user `connect` keeps the rule of §6.3: an error gives `unlock` and `lockFailed`.

VERIFY: scripted test: the first `pfctl -f /etc/pf.conf` fails, the second works. The rules are loaded before the error is handled, and the lock is `ok` in less than 1 s of test time. P3: run `pfctl -f /etc/pf.conf` in a loop during the lock.

RESOLUTION: §5.7.4. The rules load first, an error does not skip later steps, and the retries come after 0.1, 0.2, 0.5, 1 and 2 s, then each 5 s. P3 runs the reload in a loop.

### LK-4 [high] [fixed] "Complete from boot" is not correct: flows from the boot window stay open
PROBLEM:
- §6.11, §15.3 P7 and §18 risk 2 say that a lock from boot is complete. But §6.2 accepts an open window at boot, and MT-39 says that a user-space flow that is open at the lock can continue. A system program that connects in this window (for example the push service) can then use `en0` for the full session. No user is logged in at that time, so `restartApps` is false and nobody sees it.
- §6.2 says that the daemon locks and connects "before the login of the user". With FileVault this is false. `apple_ssh_and_filevault(7)` on this Mac: "When FileVault is enabled, the data volume is locked and unavailable during and after booting, until an account has been authenticated." The daemon and its plist are on the data volume. With Remote Login on, the network is up in that time. So after a restart, for example a power failure, the open window can last for hours. §9.1 tells the user to turn FileVault on.

FIX:
- §6.2: "With FileVault, the daemon starts only after the first unlock of the disk. Until then no lock exists." Add this to §9.4 and to the README.
- At the boot lock, read `net.necp.nexus_flow_count` before and after the lock. Set `restartApps` if it is not 0 (LK-1). If the interface step of P7 passes, do it at boot also.
- Change the claim in §6.11, P7 and §18 to "no user program has an old connection after a lock at boot. System programs can have one until T3 shows the opposite."

VERIFY: T3 in two forms: FileVault on with 5 minutes at the unlock screen, and automatic restart. Capture at the router. After login: `sudo skywalkctl flow` shows no flow on `en0` that is older than the lock.

RESOLUTION: §6.2, §6.11, §9.4 items 2 and 3, §18 item 2, T3. The claim is now only for programs of the user. `oldFlows` also covers system programs after a lock at boot.

### LK-5 [high] [fixed] `brew upgrade` opens the Mac and deletes the wish of the user
PROBLEM:
- F5 and the rules of §4.4: only `disconnect` or the recovery command of root opens the lock. But the cask (§13.6) runs `--cleanup` in `uninstall`, and Homebrew runs these steps at each upgrade (`abstract_uninstall.rb:67-82`). The script gets no sign that it is an upgrade (`uninstall_script`, line 649, drops the value).
- Failure: the user runs `brew upgrade` for all programs. Ombra upgrades too. The tunnel stops, `wanted` is deleted, and all programs continue on the real address until the user looks at the menu bar icon. Homebrew gives no warning. If the new package does not install, the Mac also stays open.
- D8 lists this as an owner decision, but its default breaks goal 1.

FIX: change the default of D8.
- Remove `script:` from `uninstall` in the cask. The steps stay: `launchctl`, `quit`, `pkgutil`. `pf` and `wanted` stay, and the new daemon continues, as in the package path of §6.9.
- Add `caveats`: "Disconnect before you uninstall. If you did not: `sudo pfctl -a com.apple/000.ombra -F all`, or restart the Mac."
- `scripts/uninstall.zsh` keeps `--cleanup`, because it is never an upgrade.

VERIFY: T15 with `brew upgrade` from a local tap while connected: T1 fails to connect during the full upgrade, and the tunnel is back without a click. Also stop the installer in the middle: still blocked.

RESOLUTION: §6.9, §13.6, D8, T19. The cask runs no `--cleanup`, so the lock stays closed at an upgrade. The `caveats` name the ways out.

### LK-6 [medium] [fixed] "Allow local network" off does not end open local connections
PROBLEM: §5.7.4: a LAN switch change is "only step 2. States are not flushed". A rule change does not end old states (MT-23, `macos.rs:97-101`). So after the switch goes off, each TCP and UDP flow to and from the local network continues, for TCP for hours. The user turns the switch off on a hostile network, and an open inbound connection to the Mac stays.
FIX: §5.7.4: "When `lan` goes from on to off: load the rules, then `pfctl -F states`." The tunnel flows of apps get a reset, and the core connects again if the transport is TCP/TLS. This is a rare user action, so one line is better than a filter for each interface.
VERIFY: unit test with `FakeSystem`: LAN off gives `pf_load`, then `pf_flush_states`. LAN on and an address change do not flush. Owner: open `ssh` to a local host, turn the switch off, the session stops.

RESOLUTION: §5.7.4, Reload. LAN from on to off also flushes the states. T9 tests an open `ssh`.

### LK-7 [medium] [fixed] The self-test can say `ok` for the packet of another program
PROBLEM:
- §5.7.5 uses the counter of `ombra-out`. All blocked traffic of the Mac adds to this counter, on each interface, for example Apple services that try `en0` or `awdl0`. In the wait of 200 ms one such packet is sufficient for `Ok`, also when the test packet itself left the Mac. Cases: `set skip on en0` in a foreign ruleset, or a `pass` rule before our anchor.
- The design does not say what `Broken` does at a user `connect`. §6.3 step 3 speaks only of "an error". MT-34 says: do not connect.
- `pf` turned off by another program is found only after up to 60 s (T10). In that time each bound socket leaves on `en0`.

FIX:
- §5.7.3: two rules directly before `ombra-out` (syntax checked), and the self-test reads only this counter:
  ```pf
  # Only the self-test sends to these documentation addresses. So this counter is exact.
  block return out quick inet from any to 192.0.2.0/24 label "ombra-test"
  block return out quick inet6 from any to 2001:db8::/32 label "ombra-test"
  ```
- §5.7.4 step 6: "`Broken` at a user `connect` is an error. `Untested` is not."
- §5.7.5: read `net.filter_state` and `enable_netagent` each 5 s while `wanted` is on. This starts no process. A wrong value starts `lock` at once. The packet test stays at 60 s.

VERIFY: unit test: `ombra-out` goes up and `ombra-test` does not: `Broken`. P2 (d) while another program sends blocked packets on the interface. T10: repaired in less than 10 s.

RESOLUTION: §5.7.3 and §5.7.5. Exact test rules, `broken` at a user `connect` is an error, and the two sysctls are read each 5 s. The rules are before the daemon rule and not before `ombra-out`, so that the daemon rule needs no exception (SM-7).

### LK-8 [medium] [fixed] The daemon can keep a `pf` token that does not exist any more
PROBLEM: §5.7.4 step 3 keeps the token if it is from this boot and `pfctl -s info` says "Enabled". But `pfctl -d` deletes **all** tokens (XNU `pf_ioctl.c:391-404`). Sequence: another program turns `pf` off, then a program turns it on again with its own reference before our next test. The status is "Enabled", our rules are still there, and the self-test is `ok`. When that program releases its reference, `pf` stops, and the lock is open until the next test. Mullvad does this at reset (`macos.rs:966-972`).
FIX: step 3: "Keep the token only if `pfctl -s References` lists it. Else run `pfctl -E`." The self-test checks it too.
VERIFY: unit test for the parser and for the case "enabled, token absent". Probe P2: print the raw `-s References` text. Owner: `pfctl -d`, `pfctl -E`, wait 70 s, release this second token: `pf` stays enabled.

RESOLUTION: §5.7.4 step 2 and §5.7.5. In place of a parser for `-s References`, each lock and each 60 s check take a new token and release the old one. The end state is the same, with less code. T10 has the test of this entry.

### LK-9 [medium] [fixed] The fallback for DHCP opens a way out to the internet
PROBLEM: §5.7.3 and P2 (f): "If DHCP renewal fails with it, remove `user root` and record the gap." The rule then is `pass out ... from any port 68 to any port 67`. The design itself shows that a normal program can bind such a port. So each program can send data with the real address to **each host on the internet**. Mullvad permits only the broadcast address (`macos.rs:798-805`).
FIX: also with `user root`, name the destination. This text passes `pfctl -n`:
```pf
pass out quick inet proto udp from any port 68 to { 255.255.255.255 10.0.0.0/8 172.16.0.0/12 192.168.0.0/16 169.254.0.0/16 100.64.0.0/10 } port 67 user root no state
```
If (f) fails, remove only `user root`. The gap is then "the local network", not "the internet". With a DHCP server on a public address, the direct renewal fails, and the client uses broadcast later (the rebind time of DHCP).
VERIFY: P2 (e) with a public destination address, with and without `user root`: blocked in both. P2 (f) for the renewal.

RESOLUTION: §5.7.3. The outgoing DHCP rule names the local ranges. P2 (e) uses a public address. T18 tests the renewal.

### LK-10 [medium] [fixed] No test covers IPv6 on `en0`, hostile routes, or traffic during sleep
PROBLEM:
- T1, T2 and P2 (a) use only `1.1.1.1`. T6 uses `curl -6` only through the tunnel. So no test proves that IPv6 cannot leave on the physical interface.
- §9.1 and MT-27 say "closed" for DHCP option 121 and router advertisements. No probe step and no owner test does this.
- T7 says "no leak" after sleep, but it names no capture. The Mac cannot capture itself while it sleeps. T5 to T7 do not say that the relay address must be excluded (MT-38).

FIX: §14.4 and §15.3:
- P2 (a) and T1: also `curl -6 --interface en0 'https://[2606:4700:4700::1111]'` on a network with global IPv6. Without such a network the result is `SKIP`, and §1.1 says so.
- New T19: a test router gives option 121 routes (`0.0.0.0/1`, `128.0.0.0/1`, `1.1.1.1/32`) and a router advertisement with a default route and a DNS server. Pass: the router sees only packets to the relay and DHCP.
- T3, T5 and T7: capture at the router, filter "not the relay, not DHCP, not neighbour discovery".

VERIFY: the tests themselves.

RESOLUTION: §14.4: IPv6 in T1 and P2 (a), new T22 for hostile routes, capture at the router for T3 and T7.

### LK-11 [medium] [fixed] A hostile or old route is counted as our route
PROBLEM:
- §5.5: "`EEXIST` is success". The kernel gives `EEXIST` when a route with the same destination and mask exists, also when it points to another interface (XNU `route.c:2417`). A DHCP server can send `0.0.0.0/1`, `128.0.0.0/1` or the /32 of the tunnel DNS server with option 121. Then our add "succeeds", the traffic goes to `en0`, and `pf` blocks it. This is no leak, but the VPN never works.
- `Machine::check` "adds the routes again" and gets `EEXIST` again. So the repair never ends.
- The check asks only for `192.0.2.1` and `2001:db8::1`. A lost `0.0.0.0/1` is not seen.

FIX: §5.5: "After `EEXIST`, ask with `RTM_GET`. If the owner is not our utun, delete that route and add ours. At the third time in 60 s, report `problem = system`." The check asks also for `1.1.1.1` and for each DNS server.
VERIFY: P4: first add `0.0.0.0/1` to the physical gateway, then run our add. The owner must be our utun. Unit test with `FakeSystem` for the loop limit. T19 of LK-10.

RESOLUTION: §5.5. `EEXIST` leads to a look at the owner, then delete and add, with a limit. The check asks for one address in each IPv4 half and for each DNS server. P4 starts with a foreign `0.0.0.0/1`.

### LK-12 [medium] [fixed] Shared-network virtual machines and Internet Sharing are "blocked" without a test
PROBLEM:
- §1.1 says that guest machines are blocked while locked. MT-26 gives this without a run, and no test in §14.4 names a guest.
- A translation rule with `pass` ends the check before the filter rules (XNU `pf.c:5255`). `/etc/pf.conf` has `nat-anchor` and `rdr-anchor` for `com.apple/*`, and Apple services add their own anchors. `Machine::lock` checks only the filter rules. If one service uses `nat pass`, its guests leave on `en0` with the lock on, and no counter shows it.
- With local network access on, `pass in ... from 192.168.0.0/16 to any` also accepts packets of guests for the internet. Then only the two outgoing block rules stop them.

FIX: new T20: a guest with shared network (`vmnet`), a container tool, and Internet Sharing, each with LAN off and on. The guest runs `curl https://1.1.1.1`. Pass: it fails, or it shows the exit address. P2 prints whether `pfctl -s nat` or an Apple anchor has a rule with `pass`. If a guest leaks: `lock` step (d) refuses a translation rule with `pass` on another interface than `lo0`. Until T20 passes, §1.1 says "not tested".
VERIFY: T20 with a capture at the router.

RESOLUTION: T23 (guests, containers, Internet Sharing), P2 prints translation rules with `pass`, §1.1 says "not tested until T23". The refusal in `lock` step 4 comes only if a guest leaks.

### LK-13 [low] [fixed] `scrub in` lets outgoing fragments pass the group rule
PROBLEM: MT-22 has `scrub all`. The design has `scrub in all` and does not list this change. A fragment that is not put together goes to `pf_test_fragment`, which checks interface, protocol and address, but **not the group** (XNU `pf.c:6497-6557`). So an outgoing UDP fragment of any program matches the daemon rule `pass out ... group 28514`. The kernel splits normal packets after `pf` (`ip_output.c:1131`, `1802`), so today only a root program with a raw socket can do this. Mullvad scrubs both directions (`macos.rs:264-271`).
FIX: line 1 of the rules: `scrub all fragment reassemble` (syntax checked). The comment says: "In both directions: the group test does not see fragments."
VERIFY: rule file test. Probe P2: a raw UDP fragment from a process without the group to a public address: `ombra-out` counts it.

RESOLUTION: §5.7.3, first rule: `scrub all fragment reassemble`. P2 (f) sends a fragment.

### LK-14 [low] [fixed] Many app flows can fill the state table and block the reconnect
PROBLEM: the table has 10000 entries for all rules (XNU `pfvar.h:859`). A file-sharing program can fill it. The design makes this easier: UDP states on the utun live for 300 s, not 60 s. Then the new relay socket of the daemon gets no state. Nothing leaks, but the tunnel cannot come back until states end, and the user is pushed to Disconnect. The design does not name the limit.
FIX: add `max 4500` to the two utun `pass` rules: `keep state (max 4500, if-bound, udp.multiple 300)` (syntax checked). Then the daemon always has room. Name the limit in §5.7.3.
VERIFY: rule file test. Owner: a script opens 12000 UDP flows, then an exit change works.

RESOLUTION: §5.7.3: `max 4500` on both utun rules, with the reason.

### LK-15 [low] [open-probe] Answers of the local DNS server can stay in the cache after the lock
PROBLEM: MT-15 asks to check that the DNS cache is empty after the lock, and to send `SIGHUP` to `mDNSResponder` if it is not. The design dropped this without a reason. A hostile local resolver can give a false address with a long lifetime before the lock. Apps then use it inside the tunnel.
FIX: P5: look up a name before the publish, publish the keys, look it up again. If no query comes into the utun, `dns_publish` ends with `SIGHUP` to `mDNSResponder` (check that the sandbox permits it), at the first publish after a lock.
VERIFY: the new P5 line. T6: the same with a real name.

RESOLUTION: P5 (e) looks up a name before and after the publish. Fallback in §5.6: `SIGHUP` to `mDNSResponder` at the first publish after a lock.

### LK-16 [low] [fixed] §9.4 does not name all traffic that `pf` cannot stop
PROBLEM: the README says "honest limits", but these cases are only in the research or nowhere:
- Interfaces of a co-processor and management interfaces: the kernel always permits them (XNU `pf_ioctl.c:4621-4626`, MT-27).
- Apple programs with a private network channel stay outside the filter (MT-40). §9.4 names only bridged guests and `/dev/bpf*`.
- The Wi-Fi chip can send TCP keep-alive packets for a socket from before the lock, also during sleep (MT-27, not proven).
- The daemon turned off in Login Items: after a restart the Mac is open (MT-25). The text is only in the app (§8.6).
- A start in safe mode. It is likely that macOS then does not start the daemon. Nobody tested it.

FIX: add one line for each case to §9.4 and to the README, with "not proven" where it applies.
VERIFY: T3 one time in safe mode. A text review for the others.

RESOLUTION: §9.4 items 5 to 9. The README copies the list (§13.7).

## Checked and sound
- Rule syntax: with and without part U and part L, `pfctl -o none -nf -` gives exit 0. `quick` on each rule, order loopback, tunnel, daemon, DHCP, NDP, LAN, block: correct.
- DNS: the block of ports 53 and 853 is after the daemon rule and before the LAN rules, as in Mullvad. The scoped resolver of `en0` cannot send with LAN off or on.
- BSD connections from before the lock: the state flush, `flags S/SA` (the parser adds it) and `block return` end them.
- State policy: `if-bound` on each stateful rule. A tunnel state is not valid on `en0`. No relay address and no physical interface is in the rules, so a network change needs no reload.
- Group rule: a normal user cannot share the port of the daemon. `in_pcbbind` refuses it for another user, also with `SO_REUSEADDR` (XNU `in_pcb.c:1017-1049`, read for IPv4 sockets only). The core sets no port-sharing option.
- Loop guard: a daemon socket without an interface goes to the utun and gets a reset. It cannot enter the tunnel.
- Neighbour discovery: the kernel sends its own solicitations around `pf` (XNU `nd6_nbr.c:899`, `1633`), so the strict rules do not break IPv6 on the link. Refused redirects are correct.
- Reconnect and exit change: utun, routes, DNS and rules stay. `unset_os_network_config` changes nothing. Rules load before the new address.
- Crash and `kill -9`: rules and token stay. The first action of the new daemon replaces the rules, so an old utun number has no effect.
- Package upgrade (not Homebrew): `SIGTERM` does not touch `pf` or `wanted`.
- Hostile DHCP routes and router advertisements: `pf` blocks what the routes send to `en0` (no service, no leak). T19 must prove it.
- Bridged guests and `/dev/bpf*`: not possible to stop with `pf`. The design says it.
- iCloud Private Relay: the README text "turn it off" is correct until T4 passes.
