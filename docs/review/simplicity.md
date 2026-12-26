# Review: simplicity (SM)

Checked: `docs/DESIGN.md` (1140 lines) against the research documents, the Ombra core, the public kernel source `xnu-12377.121.6` (macOS 26), Homebrew 7.0.22 and the `libc` crate 0.2.191.
How: by reading, plus three tests without root on this Mac: `pfctl -n` with a changed rule, a compile test of the header constants, and a build of a package with one component. No root command ran. Line counts are estimates.

Paths: `O:` = `~/Documents/Github/android/Ombra/rust/obscura-core/src/`. `XNU:` = the kernel source above. The fixed decisions F1 to F15 stay as they are. Where an entry touches the text of one, the entry says so.

## Budget

The design gives 2800 lines of Rust and 150 lines of C for the daemon, and 900 lines for the app. The total does not include the tests (§14.1, §14.2) and the probe (§15). Both are large, and neither has a number.

| Area | Design | Budget | Entries |
|---|---|---|---|
| `main`, `control`, `state`, `machine`, `cleanup` | 850 | 490 | SM-3, SM-4, SM-5, SM-6 |
| `bridge`, `engine` | 400 | 350 | SM-1, SM-5 |
| `protocol`, `ipc`, `files`, `log`, `sandbox` | 530 | 410 | SM-4, SM-8, SM-9 |
| `sys/` | 1050 | 900 | SM-1, SM-4, SM-7, SM-16 |
| **Daemon, Rust** | **2830** | **2150** | |
| C | 150 | 120 | SM-16 |
| Rust tests | not given | 900 | SM-3 |
| Swift app | 900 | 620 | SM-8, SM-10, SM-11, SM-12 |
| Probe | not given | 250 Rust, 80 zsh | SM-2 |
| Scripts | 14 | 7 | SM-14 |

Rule for the design: a file that goes more than 25 % above its budget needs a reason in the commit text.

---

### SM-1 [high] [fixed] Replace the utun for a new address. Do not change the address of a live utun

**PROBLEM.** §5.3 has a compare step for each part of the config, and §5.4 changes the address of a live device ("Add the new address, then remove the old one"). This is the largest special case in `machine.rs` and `utun.rs`. It is also too thin to work.

1. Each first connect uses it. The core sends the placeholder address 10.75.76.77 first, then the real address (CB-6, §6.3 steps 5 and 6).
2. The `/1` routes are made while the placeholder is the only address. A route keeps a pointer to the address of its interface (`rt_ifa`). For a socket without a source address, the kernel takes the source from this pointer (`XNU:bsd/netinet/in_pcb.c:1685`, `in_pcbladdr`). A cloned route copies the pointer of its parent (`XNU:bsd/net/route.c:2215`).
3. `SIOCDIFADDR` removes the address and only its own host route (`XNU:bsd/netinet/in.c:701-750`). I found no code that updates `rt_ifa` of a static route after that.
4. §5.3 step 4 does not repair it. It adds the routes again when a DNS server changed, but `EEXIST` counts as success (§5.5), and the old route stays.

Result, likely on macOS 27: after the first connect, new IPv4 connections use 10.75.76.77 as the source. The rule `ombra-src` resets TCP, and the reader filter drops the rest. The app shows "Protected", and IPv4 does not work. Nothing leaks. No probe step covers this: P1 sets one address and never changes it.

A second gap is in the same rule. "An equal config does only step 6" has no check that the reader still runs. Android has this check (`O:android/os_impl.rs:51`, `tun.is_alive()`). If the reader stops after a read error, each later equal config keeps the dead device.

**FIX.** One rule in §5.3 in place of the six compare steps:
- **Keep:** the config is equal and the reader runs, or the config is the placeholder and a device is up. Change only the packet sender.
- **Replace:** all other cases. Load the rules without part U. Close the device (the kernel removes addresses and routes, MT-5). Open a new device with its address and MTU. Load the rules with part U. Add the routes. Publish the DNS service. Set the sender.
- The local-network switch only loads the rules again.
- When the reader ends, it sends an event to `Control`, and `Control` replaces the device.

Remove `SIOCDIFADDR` and `SIOCDIFADDR_IN6` from §5.4. This removes about 80 lines, two private ioctls and five ordering cases.
Lost: the apps see one more network change when the tunnel address changes. Their connections end in this case also without it. `pf` stays closed during the change.

**VERIFY.** Unit test with `FakeSystem`: placeholder, real config, equal config, placeholder again, other address, dead reader. Compare the exact calls. Root probe P4: close the first utun, open a second one with another address, add the routes, and read `RTA_IFA` with `RTM_GET` for `192.0.2.1`. It must be the new address. If the lead keeps the change on a live device, P4 must test that sequence in the same way.

RESOLUTION: §5.3 (Keep, Hold, Replace) and §5.4 (no ioctl that removes an address). P4 reads `RTA_IFA` after a replacement.

### SM-2 [high] [fixed] The root probe is a second root layer that is then deleted

**PROBLEM.** F15 asks for a small probe. §15 describes 12 steps (P0 to P11) with "first versions of the calls of §5.4 to §5.8", the XPC shim, a sandbox, a test client, a client with a wrong signature, an `exec` race, a package and a watchdog. There is no line count. From the table in §5.1, I estimate 1000 lines or more. It is the first code that the owner runs as root, and it has the least review.

- "A call that passes moves to `daemon/src/sys/`" means that the tested code is not the code that ships.
- P8 repeats P1, P2, P4 and P5. P6 repeats them a third time.
- P9 installs a test job by hand, and P10 installs a package without a job. The product installs its job with the package, and no step tests that.
- Some parts change no decision for 0.1. MP-8 already tested the `exec` race with two processes. The 1 ms timer only decides `LegacyTimers` (§11.2). The quarantined plist "only confirms the here-document method" (§15.3). P11 is optional.

**FIX.** Write `daemon/src/sys/`, `sandbox.rs` and the shim first, and test them without root. The probe is `daemon/examples/probe.rs`. It uses these files with `#[path]`. There is no `probe/` folder and no move. Three runs:
1. **One process, sandbox on from the start:** utun, lock, reload of `/etc/pf.conf`, routes, DNS. Then the parent kills it and looks at what stays. This covers P1 to P6 and P8. Only if a call fails with `EPERM`, run again with `--no-sandbox` to find the cause.
2. **Open flows:** P7, with the help of the owner.
3. **One test package:** made by the real package script, with the probe as the daemon. This covers P9 and P10: launchd job, pin with the right and the wrong client, file modes, quarantine, memory tag, wake message.

Remove the `exec` race, the timer test, the quarantined plist and P11. Keep the watchdog, `cleanup` and the `CLEAN` comparison.
Keep the example in the repo and never ship it. It is then also the scripted form of T1, T2, T5, T6, T10 and T17 after a macOS update. F15 says "throwaway", so the lead must agree to this point.
Lost: with one sandboxed run, a failure can need a second run.

**VERIFY.** `probe.rs` has 250 lines or less and no `extern "C"` of its own. A search finds each root call only in `daemon/src/sys/`.

RESOLUTION: §15.1. The probe uses the real `sys` files, in three runs. The `exec` race, the timer test, the quarantined plist and P11 are removed. The probe program itself is deleted at the end of M2, because F15 says "throwaway". It has about 350 lines and not 250: the guard and the measurements of the platform review (PL-1, PL-3, PL-8) need them.

### SM-3 [medium] [fixed] Three layers for one stored bit: merge `state.rs` into `control.rs`

**PROBLEM.** §5.1 has `state.rs` (220 lines, `State::on(Event) -> Vec<Action>`), `control.rs` (240 lines, runs the actions) and `machine.rs` (220 lines, compares the wanted system with the applied one). §4.4 shows that the phase is not a state. It follows from `wanted` and the status of the core. `Machine` already makes each step safe to repeat. So the action list between them only translates.
§14 then tests the same behaviour three times: all events in all phases, `Machine` with `FakeSystem`, and scripts for `Control` with `FakeSystem`.
Start, connect, disconnect, wake, network change, the 60 s check and `--cleanup` have their own sequences, but all ask the same thing: make the system agree with what is wanted.

**FIX.** One struct and one function:

```rust
struct Want { on: bool, lan: bool, config: Option<OsNetworkConfig> }
fn reconcile(&mut self, want: &Want) -> Result<(), Fault>   // Machine, idempotent
fn view(want: &Want, core: &Status, lock: Lock) -> State    // pure
```

Each event changes `Want` or asks for a check, then `Control` calls `reconcile`. `--cleanup` is `reconcile` with `on: false` plus the end of the other process. Delete `state.rs`. Put `view` in `engine.rs`. Test `view` with a table, and `reconcile` with `FakeSystem` that can fail at each call. Keep the scripts of §14.2 as the only test of sequences.
This removes about 300 lines of code and one test layer.
Lost: the list of allowed transitions as data. The two rules that matter stay as tests: only `disconnect`, `--cleanup` and a failed first lock set `on` to false, and no error opens the lock.

**VERIFY.** Property test: random events and random faults. After each step, the rules in `FakeSystem` are closed if `on` is true.

RESOLUTION: §4.4 and §5.1. `state.rs` is gone, `reconcile` and `view` replace it. §14.1 has the property test.

### SM-4 [medium] [fixed] Remove the file `pf-token`

**PROBLEM.** §5.7.4, §5.9, §5.2 step 6 and §5.13 use a file with the boot session UUID, the token and a third field. It needs a sysctl, a parser for `pfctl -s info`, a branch for "same boot", a branch for "`wanted` off but the file exists", and a rule "flush states only for a new lock, not after a crash".
MT-23 says what a lost token does: "one token stays until reboot. This only keeps `pf` on." That is no leak and no fault.

**FIX.**
- At each `lock`, run `pfctl -E`. Keep the token only in memory. Release it at `unlock`.
- At a start with `wanted` off, always flush the anchor (about 4 ms). No marker is necessary.
- Always flush the states in `lock`. After a crash the utun is gone, so the old states on it have no use (`if-bound`). A reload still does not flush.
- `--cleanup` flushes the anchor and says: "`pf` can stay on, without Ombra rules, until the next restart."

This removes about 60 lines, one file and one sysctl from the start-up path, which is the most sensitive one.
Lost: after a daemon crash or a `--cleanup`, `pf` stays on without our rules until a restart.

**VERIFY.** Unit test: `lock`, a new process, `lock`, `unlock` leaves an empty anchor in `FakeSystem`. Root probe, run 1: after `kill -9` and `cleanup`, `pfctl -a com.apple/000.ombra -s rules` is empty and the network works.

RESOLUTION: §5.7.4 and §5.9. No token file. The sysctl for the boot session stays, because `starts` needs it (OR-1).

### SM-5 [medium] [fixed] Disconnect waits up to 3 s for a message that has no use, and can block itself

**PROBLEM.** §6.7 step 3: "Wait up to 3 s for a new 'the core let go'." `Control` is one loop (§4.2). If the core is in `set_os_network_config` at this moment, it waits for a reply from `Control` (§5.3), and `Control` waits for `unset`. The core cannot call `unset` before the first call returns (`O:tunnel_state.rs`, one task). So Disconnect takes the full 3 s in this case. The design does not say who answers the open request.
The wait protects nothing. "`Control` accepts a config only while `wanted` is on" (§4.4) already stops a late config, and `Link` drops packets when the device is closed.

**FIX.** Remove step 3. New sequence: delete `wanted`, set the tunnel inactive in the core, `unlock`, reply. `Control` answers each config request with `Err` while `wanted` is off. `unset_os_network_config` returns `Ok` and sends no message. This removes one event, one timer and one failure test.
Lost: nothing. The core can send some last packets to the relay after the lock is open. The user asked for this state.

**VERIFY.** Scripted test: a config request is in the queue when `disconnect` comes. The reply `ok` comes without a timer, and the request gets `Err`.

RESOLUTION: §6.7 step 2 and rule 3 of §4.4.

### SM-6 [medium] [fixed] The SIGTERM handler, `ExitTimeOut` and the 5 s wait do the same as no code

**PROBLEM.** §5.12 says that `SIGTERM` changes nothing in `pf`, `wanted` or the settings, and that `kill -9` gives "the same end state". §2.2 says that exit codes have no meaning (`KeepAlive` true). The core writes its config with a temporary file and a rename (`O:config/persistence.rs:235,269`). So the default action of the signal is sufficient.
`--cleanup` also sends `SIGTERM`, waits up to 5 s and then sends `SIGKILL` (§5.13), although the handler has no work to do.

**FIX.** No signal handler. §5.12: "The daemon has no clean exit. Each end is a crash, and each start repairs." Remove `ExitTimeOut` from the plist. `--cleanup` sends `SIGKILL` at once and waits until the record lock is free (limit 2 s).
This also makes the crash path the only path, so each upgrade tests it.
Lost: nothing.

**VERIFY.** Owner test T5 with `kill -9` and with `launchctl kill SIGTERM`: the same result.

RESOLUTION: §5.12, §5.13 step 2, plist of §13.2.

### SM-7 [medium] [fixed] Give the self-test its own rule, and remove the result `Untested`

**PROBLEM.** §5.7.5 proves the lock with the counter `ombra-out`. This counter counts each blocked packet of the Mac. While the Mac is locked, other programs increase it at any time (mDNS, open apps). So "the counter is higher" does not show that the test packet was blocked. A test that sent nothing can report `Ok`.
The test also needs an exception in the most important rule (`to ! 192.0.2.0/24` for the group 28514), a table of three error numbers, and a third result. `Untested` then goes through the IPC into a second headline, "Connected" next to "Protected" (§7.4, §8.4). It only occurs when no packet can leave the physical interface. In this case the tunnel cannot be connected.

**FIX.** Put one rule directly before the rule of the daemon, and remove the exception there:

```pf
block return out quick proto tcp from any to { 192.0.2.1 2001:db8::1 } port 9 label "ombra-test"
```

`pfctl -o none -vnf -` accepts it as two rules, exit 0 [checked]. The test reads only this label. The rules load in one transaction (MT-20), so this rule is present only with all others.
Results: `ok` (the counter went up) and `broken`. If there is no interface or no route, keep the last result and write a log line. Remove `untested`, the headline "Connected" and the text "The lock is not tested yet". Before the first result, `lock` is `off`, and "Protected" needs `ok`. A network change starts the test (§5.7.5), so a result exists before the tunnel is up.
Lost: the user does not see the difference between "not tested now" and the last result. The test does not count packets of the last block rule itself.

**VERIFY.** Unit test: a higher `ombra-out` with the same `ombra-test` gives `broken`. Root probe P2 (d).

RESOLUTION: §5.7.3 and §5.7.5. There are two labels, one for each family, so that a fault of only IPv6 shows (PL-14).

### SM-8 [medium] [fixed] The IPC state has fields that repeat each other, and 24 codes

**PROBLEM.** §7.4 and §7.5:
- `wanted` is always equal to `phase != unlocked` (§4.4).
- `locked` lasts from the lock to the first call of the core. §8.4 has no headline for it.
- `reconnecting` has the same system state as `connected` with a dead tunnel. It changes one word in the menu.
- `since` and the session time are not in the scope F11.
- `restartApps`: see SM-11. `untested`: see SM-7.
- There are 16 command errors and 14 problems, 24 different codes in all. Six are in both lists. For most of them the user does the same thing: try again. `apiError`, `apiRateLimit`, `saveFailed`, `internal`, `system`, `busy` and `other` have no action of their own in §8.4.

Each value needs a case in Rust, in Swift, in `Wording` and in the fixture.

**FIX.**
- `phase`: `off`, `connecting`, `connected`. `lock`: `off`, `ok`, `broken`.
- `state`: `phase`, `lock`, `problem`, `exit`, `settings`, `account`.
- One enum for errors and problems: `notLoggedIn`, `invalidAccount`, `accountExpired`, `noSlotsLeft`, `noInternet`, `noRelay`, `apiUnreachable`, `tooOld`, `otherVpn`, `lockFailed`, `other`. The log has the exact cause.
- `mustDisconnect` and `unknownExit` become `other`: the app turns these controls off.

Lost: the word "Reconnecting", the session time, and seven texts that say "try again" in different ways.

**VERIFY.** `fixtures/ipc.json` has one example for each value. A Swift test fails if two codes have the same text.

RESOLUTION: §7.4 and §7.5. Three phases, seven fields, one list of 15 codes. More than the 11 of this entry: `serviceFault`, `unlockFailed`, `unknownExit`, `saveFailed` and `apiUnreachable` each need a different action of the user. `oldFlows` stays for LK-1.

### SM-9 [medium] [fixed] The rate limit and the peer limit protect the daemon only from our own app

**PROBLEM.** §7.6 has "at most 4 peers", "at most 20 messages in 10 s for each peer" and the codes `rateLimited` and `busy`. §7.3 says that a peer that fails the pin never reaches the JSON decoder. So only the pinned app can hit these limits. If the pin fails, the attacker sends `disconnect` one time (MT-44). A rate limit does not help against that.

**FIX.** Remove both limits and both codes. Keep the limit of 4096 bytes and `deny_unknown_fields`: they cost two lines. Keep "one login at a time" as a bool that answers `other`.
Lost: a fault in our own app that sends commands in a loop is not stopped. The app has no poll and no timer that sends commands.

**VERIFY.** Codec tests for size and unknown fields. A search of the app finds commands only in button actions and in the connect code of `DaemonClient`.

RESOLUTION: §7.6. No rate limit and no peer limit. The console check of PI-8 closes foreign peers.

### SM-10 [medium] [fixed] The app has more surface than its eight controls need

**PROBLEM.** §8.4 has a menu with six parts and a `Settings` window with four tabs. The four tabs hold two switches, one transport choice, one padding switch, the account and the version. OP-11 says: "No settings window with tabs is necessary."
§8.6 has five service states and four screens. The user does one of three things for all of them: open the app again, look at Login Items, or install again.
The first-run card needs a stored preference (`introSeen`), and the user sees the warning only one time.

**FIX.**
- One `Settings` form without tabs: Open at login, Allow local network, Transport, Account (state, expiry, Check now, Log out), and a footer with version, licence, limits and the recovery command.
- Service states: `starting`, `running`, `silent`. The `silent` screen has one text with the three actions. It reads `statusForLegacyPlist` one time, only to show the button for Login Items and the sentence "After a restart, the lock is off too."
- Replace the card by one line below the Connect button while the phase is `off`: "After you connect, this Mac has no internet outside the tunnel until you disconnect. This is also true after a restart."
- With SM-11, the app stores no preference at all. Remove `~/Library/Preferences/app.ombra.mac.plist` from §10.2 and from `zap`. The risk of MP-26 for stored values then goes away.

Budget: 620 lines, not 900.
Lost: a separate text for "not installed" and "updated".

**VERIFY.** The app has no `UserDefaults` or `@AppStorage`. Owner look at screenshots in M3.

RESOLUTION: §8.2 to §8.6. One form without tabs, three service states, no stored preference, one line in place of the first-run card. `ServiceView` has four sentences and not one, because the actions are different (OR-2). The preference file stays in `zap`: macOS itself writes window positions there. The app has about 900 lines, with the recovery and keyboard work of OR and UX.

### SM-11 [medium] [rejected] The hint "restart your apps" goes through four parts for one local fact

**PROBLEM.** §6.11, §5.9, §7.4 and §8.2: the daemon finds out if a user is logged in at the lock, stores it as the third field of `pf-token`, sends `restartApps`, and the app stores `hintClosed`. The design does not say when `hintClosed` goes back. If it never does, the user closes the only text about the largest known gap one time, and never sees it again.
The case is simple. A lock while a user is logged in occurs when this app sends `connect` from `off`. A start at boot never sends this command.

**FIX.** `AppModel` sets `showRestartHint = true` in memory after its own `connect` returns `ok`. The close button and `disconnect` set it to false. Remove `restartApps`, the third field and `hintClosed`.
Lost: the hint does not come back after the user quits and opens the app again.

**VERIFY.** Swift test: the hint shows after each `connect` from `off`, and not when the app starts with the phase `connected`.

RESOLUTION: Security wins over minimalism: a flag only in the app is lost at a restart of the app, and "Protected" would then be false (LK-1). The point about four parts is right: the third token field, the stored `hintClosed` and the login check are gone. One sysctl gives the state (§6.11).

### SM-12 [medium] [fixed] Remove the padding switch. Padding is always on for Stealth

**PROBLEM.** The switch is in F11 only as "on by default". It costs a field in `settings.json`, a field in `set`, a field in `state`, a control with an honest sentence, and one more combination for each test. It gives a user one way to be less private.
The reason to turn it off is weak on a Mac. Padding costs less than 200 ns for each small packet (PF-12), and the core patches Q1 to Q3 fixed the uplink cost.

**FIX.** `push_settings` always sends `set_feature_flag("quicFramePadding", true)`. No setting, no control. `settings.json` is then `exit`, `transport`, `lan`. Add the row to §17 (D9): the switch is a small addition later.
Lost: a user with a small data limit cannot save the extra bytes in Stealth. TCP/TLS stays as a choice.

**VERIFY.** Unit test: the flag goes to the core at start, after a login and after a logout.

RESOLUTION: F11, §5.3, §7.4. Padding is always on. D9 names the switch as a later option.

### SM-13 [medium] [open-probe] One component package is sufficient

**PROBLEM.** §13.5 makes two component packages, a `distribution.xml` and a `productbuild` step. This design depends on an order that is not proven ("The daemon package is first in the distribution, so that its `preinstall` checks run before the app is written", P10). The two packages exist because a payload can change the mode of `/Applications` (MP-4).

**FIX.** One package: `pkgbuild --component Ombra.app --install-location /Applications --scripts packaging/scripts --identifier app.ombra.mac`. The daemon binary is a file in `packaging/scripts`. `postinstall` writes it to `/Library/PrivilegedHelperTools` with `cat` into a new root-owned file, as it already writes the plist. The new file has no quarantine attribute (MP-22), so the `xattr` step for the binary goes away.
I built such a package here [checked]. Its bill of materials has only `./Ombra.app` and a root entry without a mode. No system folder is in it. The binary is in `Scripts/`. In one package, `preinstall` runs before the payload by definition.
Remove `distribution.xml`. The cask already asks for arm64 and macOS 27. `preinstall` stops on another system.
Lost: the receipt does not list the daemon file. The cask needs `delete: "/Library/PrivilegedHelperTools/app.ombra.mac.daemon"`, and `uninstall.zsh` already deletes by path.

**VERIFY.** Root probe, run 3 (P10): owner and mode of the unpacked `Scripts` folder during the install, owner, mode and attributes of the daemon file, and the modes of the three system folders before and after. If a normal user can write to the unpacked folder, keep the two packages.

RESOLUTION: §13.5: one component package, the daemon binary in the scripts folder. Built again here with a test app. P10 prints the owner and mode of the unpacked folder. Fallback: a second component package.

### SM-14 [low] [fixed] Fourteen scripts for one build

**PROBLEM.** §13.3 has 14 scripts and 2 package scripts. `build-app`, `build-daemon` and `build-pkg` cannot run alone in a useful way: the daemon needs the `cdhash` of the app, and the package compares both. MegaGlass has 9 files (598 lines) with a harder native build.

**FIX.** Seven: `build.zsh` (app, daemon, package), `test.zsh` (also the lock check and `audit-rust`), `install.zsh` (with `--uninstall`), `release.zsh` (also notices and the tap), `root-probe.zsh`, `make-icon.swift`, `make-signing-identity.zsh`.
Lost: nothing. `build.zsh --app` can keep the short loop for UI work.

**VERIFY.** A new clone builds the package with one command.

RESOLUTION: §13.3: seven scripts and two package scripts.

### SM-15 [low] [fixed] The document holds copies of files, and the owner tests are in three places

**PROBLEM.** §5.7.3 (rules), §9.3 (sandbox profile), §13.2 (plist) and §13.6 (cask) contain the full text of files that will also be in the repo. §14.1 compares the rules with "stored files", so the rule text exists three times. After M1, a change needs an edit in each place, and "single source of truth" is then wrong.
The owner tests are in MT-38, in §14.4 and in `docs/LIVE-TESTS.md`.
T12 is "T1 after each macOS update" and §18 calls it "a permanent duty of the owner". The self-test already does this: a BSD socket, bound to the physical interface, each 60 s (§5.7.5). `curl --interface` in T1 is the same type of socket.

**FIX.**
- In M1, move the four texts to their files. DESIGN keeps the reasons and a link. The unit test uses the same files.
- `docs/LIVE-TESTS.md` is the only list of owner tests. §14.4 has the link and the pass rule for a release.
- Remove T12. New text in the README: "After a macOS update, connect one time and look for 'Protected'."
- §17: remove D5, D6, D7 and D9. The design has already decided them, and F5 fixes D7. Keep the rows that the owner must answer before M1: D1, D2, D3, D4, D8, D10.

Lost: the design does not read as one complete text after M1.

**VERIFY.** A search for `ombra-tun-in` finds one rule file, its generator and no copy in `docs/DESIGN.md`.

RESOLUTION: §13.1: from M1 on, a file is the source of its text. §14.4: T12 is removed. §17: D5 and D7 are closed. D6 stays, because P7 changes it. D9 stays as one row.

### SM-16 [low] [fixed] `abi.c` and most of the hand-written structs are not necessary

**PROBLEM.** §5.1 has `csrc/abi.c` (40 lines), an exported table, a unit test, and a statement that the linker removes the table. The `libc` crate 0.2.191, which is in the lock file of the core, already has `sockaddr_ctl`, `ctl_info`, `rt_msghdr`, `rt_metrics`, `sockaddr_dl`, `ifreq`, `ifaliasreq`, `in6_addrlifetime`, `CTLIOCGINFO`, `SYSPROTO_CONTROL`, `AF_SYS_CONTROL` and `UTUN_OPT_IFNAME` (`src/unix/bsd/apple/mod.rs`). Only one struct is absent (`in6_aliasreq`), and about five constants.

**FIX.** Use the `libc` types. Declare only what is absent, with a size check in Rust (`const _: () = assert!(size_of::<In6Aliasreq>() == 128);`). Put the same values as `_Static_assert` lines in `xpc_shim.c`, which compiles against the SDK in each build. I compiled five such lines for §5.4 with the 27.3 SDK, exit 0 [checked]. Delete `abi.c` and its test.
Lost: nothing. The check moves from a test to the build.

**VERIFY.** A wrong number in one line stops the build.

RESOLUTION: §5.1 "Struct layouts". `abi.c` is removed. The `libc` types were checked again.

### SM-17 [low] [fixed] `zeroize` has no effect here

**PROBLEM.** §5.10 and §12 use the crate to clear the account number after a login. `AccountId` is a plain `String` (`obscuravpn-api/src/types.rs:55`). The core keeps it in its config in memory for the life of the process and writes it to `config.json` in clear text (F8). The text is also in the XPC message, which the shim does not clear. So a memory reader finds the number in all cases.

**FIX.** Remove the direct dependency and the sentence. The real protections are the hardened runtime, no core dumps and the 0700 folder. §5.10 says it: "The number stays in the memory of the daemon while a login exists."
Lost: nothing that protects the user.

**VERIFY.** `cargo tree -e normal --depth 1` in `daemon/` has no `zeroize`.

RESOLUTION: §5.10 and §12.

### SM-18 [low] [fixed] The check digit is tested in two languages

**PROBLEM.** §7.4 tests length and check digit in the daemon. §8.4 and §8.1 do the same in `AccountNumber.swift`, with its own tests. The daemon must do it, because it does not trust its input. An answer comes in less than 1 ms (MP-8), so the second copy gives no better feedback.

**FIX.** The app removes spaces and enables the button at 20 digits. The daemon answers `invalidAccount` before any network call. Delete `AccountNumber.swift` and its test.
Lost: nothing.

**VERIFY.** Rust test: a wrong check digit makes no core call. The fixture has this reply.

RESOLUTION: §8.4 Login. Only the daemon tests the check digit.

### SM-19 [low] [open-owner] The signing identity has no security function in this design. Let the owner decide

**PROBLEM.** §13.3, §13.5 and M5 need an own keychain, a script, an unlock for each release, `SIGNED=1` and a backup of the key. The Mac rules ask for this identity to keep the Gatekeeper approval, the Keychain access and the permissions across updates. This app has no Keychain item and no permission, and a `pkg` cask gets no approval transfer (MP-21: "The stable identity has no function here"). MP-24 says that it is "not necessary for the IPC". Hardened runtime and memory tagging work with an ad-hoc signature (MP-27).
What stays is the name in Login Items, the certificate hash in the README, and perhaps "Open at login" across an update.

**FIX.** Add row D11 to §17: "Self-signed identity or ad-hoc signature for releases". Default: keep the owner's rule. Say in §13.5 that the signature is not a security control, and that the `cdhash` pin and the SHA-256 of the package are. With ad-hoc, an agent can build a complete release, and there is no key to lose.
Lost with ad-hoc: a person cannot see that two releases come from the same key.

**VERIFY.** Owner test with two ad-hoc builds: turn on "Open at login", update, log in again. If the item is off, keep the identity.

RESOLUTION: D11, with the self-signed identity as the default. §13.5 says that the signature is not a security control.

### SM-20 [low] [fixed] Small cuts in the glue

**PROBLEM and FIX.**
- §5.3: `maybe_update_relays` after a login and on `refresh`. The core updates the relay list at each connect (`O:client_state.rs:769`), and the app never shows relays. Remove both calls.
- §7.5 `settingsReset`: the file has an atomic write, and the menu shows the exit and the transport. Write a log line and use the defaults. Remove the code.
- §5.9 `ombrad.log.1`: at the start, empty the log if it is larger than 256 KiB, and stop to write at 512 KiB. There is then no rotation. Only root reads this file.
- §9.2 and §8.6: remove the plan for the App Sandbox in M3 (P11). After SM-10 the app has no preference, no file and no network. Write the reason in the README, as the Mac rules ask.

Lost: old log lines after a restart with a large log.

**VERIFY.** Unit test for the log limit. The login test in M1 shows that the exit list is present before the first connect.

RESOLUTION: §5.3 (no relay list call), §5.9 (log line in place of `settingsReset`), §5.11 (one log file), §8.7 (no App Sandbox). One change: a full log is made empty and starts again, because a log that stops hides the newest fault.

---

## Checked and sound

- `pfctl` with rule text in place of ioctls (§5.7.1). It is the smallest safe form, and a person can review it.
- The C shim for XPC (§7.2). 110 lines of C are cheaper than hand-written blocks with captures in a root process.
- An own log subscriber (§5.11). The `logging::init` of the core always adds INFO (`O:logging.rs:84`), and the trait needs only seven small functions when spans do nothing.
- One worker, one event queue, no writer thread and no local resolver. Each addition waits for a measurement.
- The command `refresh`. After a payment, `update_account_info` ends the 5 minute wait of the core (P36). Without it, the user must open the lock or wait.
- Own `settings.json` next to the config of the core. A login and a logout reset the core settings (`O:client_state.rs:255-285`).
- `wanted` as a file, and the record lock that gives the process ID to `--cleanup`. A daemon that hangs keeps its routes, so the command must end it.
- No action for captive portals, no idle exit, no split into two processes in 0.1.
- The local-network switch. It costs five rules and one bool. Without it, a user must open the full lock to print.
- D8 is honest. Homebrew 7.0.22 skips only `signal` at an upgrade (`cask/artifact/abstract_uninstall.rb:43`), so a cask cannot keep `--cleanup` for the uninstall only.
