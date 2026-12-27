# code-polish: four reviews before a production build (2026-12-27)

The owner asked for a deep check of speed, stability, hardening and polish, with the new labs. Four reviewers read the code and
changed nothing: the Stealth data path of the core (CR), the data path and the life cycle of the daemon (DR), hardening and privacy
(HP), and the app (UP). The lead checked each finding in the code or in a picture before a change. This file has each finding and
what was done. Numbers are estimates for one Mac (Apple M5) and one Wi-Fi.

IDs: CR, DR, HP and UP are only in this file. UP is the app review: the ID UX is already that of `ux-mac.md`.

State words: **fixed** (with its test), **not done** (with the reason), **open** (for the owner).

## 1. Core: the Stealth data path (CR)

The reviewer found no panic, deadlock or lost waker that the network can cause. The Q patches, the coalescer, the liveness check and
the parsers of data from the network were read and are sound.

| ID | Severity | Finding | State |
|---|---|---|---|
| CR-1 | high | `bbr/delay_cap.rs`: a short dip of the rate of the link looks as "a delay that is not our queue". The RTT with our queue becomes the base, and the limit is off for 2 to 16 s. Wi-Fi has such dips all the time, and no link of the lab had one | fixed behind a cargo feature that is off (`delay-cap-dips`): core patch P64, `lab_dips`, 2 model tests. In the lab the ping with dips is 30 ms in place of 41 to 185 ms, but a link with much jitter loses 24 % of its rate, so the default stays as it was. PF-36 has the numbers |
| CR-2 | high | The same file: while the connection receives more than it sends, there is no step down, and a full window grows without an end. An upload beside a download has no limit | open. The fix must not slow a download through its ACKs, and it needs its own comparison (`lab_upload_with_download`, `lab_download`) |
| CR-3 | high, only C2 | `relay_socket.rs`: a stop of the kernel (`ENOBUFS`) reaches quinn, but not the congestion control | open, with C2. PF-37 says what the next test needs |
| CR-4 | medium | A step down while the apps send little leaves a window of 16 packets, which grows only by a quarter each 50 ms | not done. A rule for it needs a rate that is not old. The cost is about 0.7 s at the start of the next upload (calculated) |
| CR-5 | medium to low | quinn-proto: without the MTU floor (the second relay race), a loss probe had no padding: 36 bytes on the wire | fixed: quinn-proto patch Q5, test `pad_to_mtu_pads_a_small_loss_probe_to_the_min_mtu` (314 tests of the copy pass) |
| CR-6 | medium to low, only C2 | A move can send a waiting transmit with the old connection ID from the new address | open, with C2 |
| CR-7 | medium to low | With the MTU floor, the Initial packets have 1350 bytes. The official client sends 1200. One packet tells the two clients apart | not done. The floor makes a path that cannot carry 1350 bytes fail in the handshake and not in a live tunnel (B1). The observer already knows the relay address, so the gain is small |
| CR-8 | low to medium | An ECN mark of a router has no effect on the window | open. No lab has a link that marks |
| CR-9 | CPU, hypothesis | A socket that is bound to the address of the interface needs about 0.7 µs less for each packet (PF-3) | open. The owner test of C2 comes first: C2 gives more |
| CR-10 | latency, hypothesis | The allowed queue of 0.75 RTT is long for a far relay | open. Only after CR-1 is in use |
| CR-11 | low | Packets that waited for a handshake are not split at MTU 1200, so they are lost, and TCP sends them again | not done |
| CR-12 | measurement | The far end of the LAN lab has the default receive buffer of Linux (about 90 full-size packets) | open: PF-37. It needs a new deploy with the key of the owner |

## 2. Daemon: data path and life cycle (DR)

The reviewer found no race, lost wakeup, descriptor leak, use after close or reachable panic in the code of builds 6 to 9.

| ID | Severity | Finding | State |
|---|---|---|---|
| DR-1 | medium | After each wake, 2 s of probes also for a tunnel that the relay closed hours ago (QUIC idle timeout 600 s) | fixed: core patch P65, test `after_a_sleep_of_two_idle_timeouts_the_tunnel_is_dead_at_the_wake`. The limit is two timeouts (PF-38) |
| DR-2 | medium | Connect and Disconnect wait for `F_FULLFSYNC` of `wanted` on the main thread | fixed: `Flush` in `files.rs` (DESIGN §5.9). Connect 7.8 to 1.7 ms, Disconnect 3.5 to 0.9 ms |
| DR-3 | medium, TCP/TLS and Speed | `room()` works only in Stealth | open. It needs a core change and `lab_utun` with the two other transports |
| DR-4 | low to medium | Each network move waits 100 ms (the debounce has only a trailing edge) | open for the owner: DESIGN §2.2 names the debounce |
| DR-5 | low | `ReaderEnded` replaces the device with no limit | fixed: not two times in 5 s (DESIGN §5.3.5) |
| DR-6 | low | `Tun::detach` waits for the worker with no time limit | not done. It would be a new way for the daemon to end itself (§5.12), and no cause is known |
| DR-7 | low | A signature that comes after the address tests the lock a second time: about 10 runs of `pfctl` | fixed (DESIGN §5.7.5) |
| DR-8 | low | While the tunnel has no room, the reader wakes each millisecond | fixed: 4 ms after 8 looks (DESIGN §5.4) |
| DR-9 | low | "Each 12 h" counts only the time that the Mac is awake | not done. The core asks for the lists at each connect |

## 3. Hardening and privacy (HP)

Checked and found correct: the wire fingerprint against the official client 1.189 (only the user agent is different), the IPC checks,
the rule text of all five forms, the sandbox profile, the file code, the log filter, the binaries and the root scripts.

| ID | Severity | Finding | State |
|---|---|---|---|
| HP-1 | high | `log {"detailed":true}` and `set {"detailedLog":…}` had no owner check: a second macOS user could turn the detailed log on and read exits, relay addresses and DNS servers of the user who logged in | fixed: `Control::may_use_details` (DESIGN §5.11, §7.3). Also: recovery mode now reads `login-user`, and a start that finds no account deletes the lines of the account of before. 4 tests in `control.rs`, 1 in the app |
| HP-2 | medium | `Core` 0 stops a core file, but not the crash report of macOS, which can go to Apple | documented: DESIGN §5.10 and §9.4 item 15, README. Open for the owner: one crash test that shows what such a report holds |
| HP-3 | medium | The entitlements have only the two basic ones. Apple's own daemons also have `hardened-heap`, `dyld-ro` and the enforced pointer arithmetic check | open for the owner. New evidence: the test program of the daemon, ad-hoc signed with the three more entitlements, starts and passes the same 91 tests (`files`, `bridge`, `protocol`) as with the two of today. Not tested: the app, the daemon under launchd, and the CPU cost (PF-29 measured only the two) |
| HP-4 | medium | `net.necp.nexus_flow_count` counts all flows of the system. It was 4 on this Mac without an Ombra tunnel, so `oldFlows` is true almost always, and "Traffic is protected." almost never shows | open for the owner: this is assumption P7 and test T4 (D6). The evidence is new: one read, no test |
| HP-5 | low | The API client of the core does not turn off proxies of the environment | not done. launchd gives the daemon no environment, and no user can set one |
| HP-6 | low | The state folder has the group `admin`, not `wheel` | documented: DESIGN §13.2. With the mode 0700 the group has no access |

## 4. The app (UP)

| ID | Severity | Finding | State |
|---|---|---|---|
| UP-1 | high | Light mode: the title and the spinner of a clicked location were white on the pale fill of the selection (1.58:1) | fixed: the title has the label colour by name, and the spinner is a symbol in the tint. Picture `location-selected-light` |
| UP-2 | high | The first section title of Location had a square white band with a line, and each title got it when it reached the top | fixed: the title is a row, not the header of the section. Picture `location-search-light` |
| UP-3 | medium | The ring of the connect control jumped by 90 degrees each 1.6 s | fixed: one full turn |
| UP-4 | medium | A notice moved the round control up by 57 pt, some seconds after a click, when the pointer goes to "Cancel Connecting" | fixed: the notice has its space below the control (`ConnectionView.noticeSpace`). The control is at the same place in `10-off` and `15-connecting-no-relay`. The page is about 49 pt higher in the window than before |
| UP-5 | medium | "Disconnecting" stayed 0.5 s after the state said that the VPN is off | fixed in `Wording`: the words follow the state. The command still stays against a double click |
| UP-6 | medium | Location made all words of the state again for each row | fixed: `AppModel.currentTest` |
| UP-7 | medium | Only `connect` and `disconnect` had a time limit. With a daemon that hangs, a switch stayed at a value that the daemon never took, and "Save Diagnostics…" did nothing | fixed: 15 s for the commands that the daemon answers at once |
| UP-8 | medium | The round toolbar button was almost invisible for 0.5 to 5 s after a click on a location | fixed: it follows `ConnectControl.look` |
| UP-9 | medium | Increase Contrast changed nothing on the surfaces of the app | fixed: `contrastEdge`. No picture shows it: the tool cannot set this mode |
| UP-10 | low to medium | Each change of a setting made its group dim for a moment | fixed: the group takes no click in that time, and keeps its look |
| UP-11 | low to medium | "Relay SNI host" did not say that it needs Return | fixed: the text below the field |
| UP-12 | low | A click on a second location while the first connect waited was lost, but its row had the mark | fixed: the last choice goes out after the first answer |
| UP-13 | low | "Leak lock on" and four other controls have no pointer feedback | not done |
| UP-14 | low | VoiceOver got less than the eye in Location (no server count, no country of a city, no word for the spinner) | fixed |
| UP-15 | low | Location was 8 pt out of line with the other pages | fixed |
| UP-16 | low | "Fastest" had two signs | fixed: the gauge |
| UP-17 | low | The tabs move by 2 pt between Connection and the other sections | not done. It needs a hidden toolbar item, which the toolbar rule does not permit without a test of the real window |
| UP-18 | low | Help had no title | fixed |
| UP-19 | low | Two of the three rescue commands had no Copy button | fixed: each command has one |
| UP-20 | low | The error of a refused location change could not be closed while connected | fixed |

## 5. Not tested by an agent

- Each change with root, a real `utun`, a real relay, a real sleep, a real second macOS user, VoiceOver and Increase Contrast on a
  screen, the keys of the list of Location with its titles as rows, and the real status menu.
- The core changes are in the daemon since the core `4209ff7` (version 0.1.1): P65 and Q5 are on, and P64 is off until its feature
  is in `daemon/Cargo.toml`.
