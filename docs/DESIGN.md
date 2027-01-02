# Ombra Mac: design

This document is the single source of truth for Ombra Mac. Code comments cite it as "DESIGN §x.y".
It was revised on 2026-12-24, because the owner changed the direction (§2.1), and after three reviews (`docs/review/v2-*.md`). On 2026-12-25 it got each change of the build round and of the four code reviews (§16). On 2026-12-27 it got the changes of four more reviews (§16.7), and on 2027-01-01 the icon without arrows (§16.8). It describes the code of version 0.1.2 as it is. No part of it ran as root yet.

Contents: 1 Purpose. 2 Decisions. 3 Goals. 4 Architecture. 5 The daemon. 6 Sequences. 7 IPC. 8 The app. 9 Security. 10 Privacy.
11 Performance. 12 Dependencies. 13 Build and release. 14 Tests. 15 Platform assumptions. 16 Build record. 17 Open for the owner. 18 Open risks.

How to read it:
- Two files belong to this design. **`docs/research/experience-spec.md`** says what the app does: rows `EX-n`, open points `O-n`, parts `C.n`. **`docs/research/ui-concept.md`** says how it looks and has each text: "UI n.m" is its part n.m. If they differ from this document, this document wins for the daemon, the IPC and security. The concept wins for screens and texts. The spec is not edited any more: §2.5 lists its corrections.
- Finding IDs point to `docs/research/`: CB `core-boundary`, LS `linux-service`, UA `upstream-apple`, UD `upstream-delta`, OP `ombra-product`, MC `mac-conventions`, MT `macos-tunnel`, MP `macos-privilege`, PF `m5-performance`, BH `official-behaviour`, OF `ombra-android-features`, OV `other-vpn-apps`.
- Review IDs point to `docs/review/`: LK `leaks`, PI `privilege-ipc`, CI `core-integration`, SM `simplicity`, PL `platform`, OR `ops-recovery`, UX `ux-mac`. The IDs AB, LG, IP, IN, TQ, SC, CK and the lead decisions L1 to L10 are in `m0-code`. The IDs PS, PV, SP, AP-1 to AP-13 and FC are in `m0-probe-app`. XP is in `v2-experience`, SE in `v2-security`, BP in `v2-build-plan`. The code reviews: LO is in `code-lock`, AN in `code-account-number`, AP-14 to AP-29 in `code-app`. "code-pre-sandbox PS-n" is in that file, because PS is used two times.
- **[Pn]** marks an assumption about macOS that is not proven. Row Pn of §15 has the test that shows a fault, and the change of the design. The numbers are those of the root probe of M0, which is deleted (N11). A P with a number in round brackets, for example (P33), is a patch of the Ombra core (`core/rust/UPSTREAM.md`). **[install]** marks a statement that the first install proves. **[owner Tn]** marks an owner test (§14.4). §6.17 has the behaviour at run time for each one that the VPN needs.
- **[checked]** marks a fact that was tested on this Mac without root.
- "Default mode" means: strict mode is off.
- Line counts are those of 2026-12-25. All speed numbers and sizes are estimates.

## 1. Purpose
Ombra Mac is a macOS client for the Obscura VPN service. It is the Mac sibling of the Android app Ombra.
A user of the official Obscura Mac app must feel at home in it: the same sections, words, defaults and network behaviour. Ombra's own features come on top.
It has two parts: a root daemon with the Ombra Rust core, and a SwiftUI app with one window and a status menu.
Obscura does not make it and does not support it.

### 1.1 Is it worse than the official Obscura app?
In some points yes. The table is the honest answer, against the official Mac app v1.189. The README uses the same words.

| Point | Result | Reason |
|---|---|---|
| Relays, exits, tunnel protocol, WireGuard encryption | Same | Same service, same core protocol (UA-27) |
| Daily tasks: connect, change the location, pins, status menu, account, settings | Same steps, another look | Spec part A and B |
| Default network behaviour: routes, DNS, open local network, VPN off after a restart | Same by design. The local network: only after T9 | E4 |
| More features | Better | Entry relay, country and single server, another server in the city, rules for hosting providers, Speed mode, custom DNS, local network switch, key age, errors with a fix button (OF) |
| Features that are not there | Worse | Post-quantum exit tunnel, debug bundle with network tests, update check, phone QR codes, links that control the app (§3) |
| Post-quantum handshake with the relay | Same by design, only after T13 | Core patch C1: the same offer as official 1.189 (UD-3), and X25519 for a relay without it |
| New connections outside the tunnel, default mode | Better, only after T1, T2 and T5 to T7 pass. Without a working lock: as the official default ("routing only"), also for DNS and for routes that the network sends | The official default has no packet filter (UA-2). Ombra adds a `pf` lock |
| Connections from before the connect | Not known until T4 | `pf` does not see open user-space flows (MT-39) |
| Strict mode against the official strict mode | Not better | The official one uses NECP, which also stops open user-space flows. `pf` does not (MT-36) |
| After a daemon crash | Better, only after T5 passes | The `pf` rules stay in the kernel (MT-25) |
| With "On demand kill switch", after a restart | Better, only after T3 passes. With FileVault, not before the first password | The rules load before the tunnel. The daemon is on the encrypted disk (§6.2) |
| Logs, command surface | Better by design | The official code writes the account number to the system log (UA-14, read, not measured). 16 typed commands against more than 30 raw ones (MP-12) |
| Update check, web view, background requests | Better for privacy | None, none, and fewer (UA-28, UA-29, UA-32) |
| Privilege of the network process | Worse | Our root process can change `pf`, routes and DNS. The official one cannot (MP-14) |
| Trust, install, speed of security fixes | Worse | No Developer ID, no notarization, an administrator password, no external audit, only `brew upgrade` (MC-20, OP-25) |
| PPPoE, and networks with only IPv6 | Worse | Ombra shows "Offline" there (§5.8) |
| Networks with a sign-in page, other VPN apps, VPN entry in System Settings | Worse | The user must disconnect first (§6.12). The user turns the other VPN off by hand (§6.13). No entry |
| Virtual machines, containers, Internet Sharing | Not tested until T23 | The lock can stop them (MT-26) |
| `pf` as a base | Worse | Apple says that `pf` is not API (UA-25). A macOS update can break it. Then Ombra is "routing only", as the official app is always |
| Test coverage by users | Worse | One user |
| Speed, ping, battery, IPv6 in the tunnel | Unknown | T6 and T11 |

Rule: no text of the project says "better protection" or "faster" before the named test passes.

## 2. Decisions
### 2.1 Direction of the owner and decisions of the lead
**Direction, 2026-12-24.** The owner: "create the most similar possible experience to the actual obscura app" and "(we have more features and if needed reimagine the UI/UX)". The lead reads it as E1 to E9. They are closed. They win over each older decision below.

| ID | Decision |
|---|---|
| E1 | Goal order: security of the internals, the experience of the official Mac app v1.189, Ombra's own features, minimal code for this scope, performance. A standing owner rule wins over all: no telemetry, no crash reporter, no update check, no web view, own name, icon and palette, GPL-3.0-only, no Apple Developer account. The README says where such a rule makes a difference |
| E2 | The UI is one native macOS design, not a copy of the official screens and not a port of Android. Quiet and functional |
| E3 | Scope: each user-visible feature of the official Mac app, and each feature of Ombra Android that makes sense on a Mac. A feature leaves the scope only by a rule of §3 |
| E4 | Default network behaviour as the official app: tunnel, routes, DNS, open local network. The `pf` lock is on while the user wants the VPN, when it works. It is not a condition to connect. Only strict mode blocks the local network and refuses a connect without a proven lock |
| E5 | Official words for the state. The lock is a second line. No text claims leak protection unless the self-test passed |
| E6 | The app can show and copy the account number after an explicit action. The daemon gives it only to the pinned app, on its own command, never in a state and never in a log |
| E7 | One unsigned `.pkg` (Homebrew cask, or `sudo installer`) |
| E8 | The core is the git submodule `core/` (the Ombra repo at `1fd722f`). The daemon turns on its patch C1 (owner, 2026-12-26). C2 is in the core, but off (PF-32), and so is P64 (PF-36) |
| E9 | The root probe is no gate. The first install is the first root test. So each platform assumption that is not proven has a defined behaviour at run time that leaves the Mac usable and tells the truth (§6.17) |
| E10 | **Direction, 2026-12-25, after the first install.** The owner: the UI "still looks a bit chaotic and too crowded, too much sub text, informations", "reorganize everything and give to the UI a more minimal and original modern approach". The first answer of the lead was a small window with four tabs, a route in one line and an info button for each text. Of this, only the tabs stay (E11) |
| E11 | **Direction, 2026-12-25, about that answer.** The owner: "super empty and small", "Take more inspo from ombra app, the only thing i really like is the menu on top with the 4 tab", "remove speed in up and down when clicking on the icon in the navbar, i want just essential htings in the UI". The lead reads it as the Ombra style (UI part 0): the four tabs, a larger window, and each page after its screen of Ombra Android: the state in large words, one large round connect control, the route card and the card of the live numbers, cards with a title and one line for each row, and an overview of Settings with a page behind each row. The status menu has no "Live Usage". It changes the choice of UI part 1 (a sidebar with the six official sections, each control with its text on one page). The words of the states, the honesty rules of §8.4 and the rules of the account number (§8.9) do not change |
| E12 | **Direction, 2026-12-25, after the install of that style.** The owner: "reorganize the main page to fit in the default window size, if needed rearrange elememnts and optimize it for pc screen. also group the vpn relay page for country not for city and let people pin if needed". What the lead found on his Mac: macOS had a frame of 640 x 652 below the name `window`, which was the smallest size. So his window opened there, and Connection was one column that he must scroll. How the frame came there is not known. The lead reads the direction as: Connection has only the layout of two columns, the smallest window has the space for it (860 x 600), and the stored frame has a new name. Location has one row for each country, as in Ombra Android, with its cities below it, and a row that can have a pin shows it always. The pin contract of §7.3 does not change: an exit pin is a city, an entry pin is one relay (UI 0.2 to 0.4) |
| E13 | **Direction, 2027-01-01, about the icon in the menu bar.** The owner: "i like it now but i hate arrows, i want it clean and minimal and use only full moon, empty or other states to communicate things or with vry minimal ways, no arrows". The lead reads it as: the shape of the moon is the state, and the one other sign is a small dot for a problem, in place of the !. The icon shows no traffic (UI 5.1) |

**Older decisions of the lead.**

| ID | Decision | State |
|---|---|---|
| F1 | Two parts: `ombrad` (Rust, root LaunchDaemon, uses the core as a library) and `Ombra.app` (SwiftUI, SwiftPM, no Swift packages). No C FFI to the core, no crypto in the app (CB-1, CB-27, LS-1) | Valid. Changed: the app holds the account number for the time of one action (E6) |
| F2 | No NetworkExtension, no `SMAppService` daemon. A classic LaunchDaemon with root-owned files outside the `.app` (MP-1, MP-2, MP-5, MC-9) | Valid |
| F3 | arm64, macOS 27.0 or later, SDK 27.3, Command Line Tools. No CPU flag, no PGO, no other allocator, no private system call (PF-8 to PF-10) | Valid |
| F4 | Own small modules for `utun`, routes, DNS, `pf`, network and power events (MT-32, MT-35) | Valid |
| F5 | Kill switch with `pf`, fail closed. The wish is on the disk | **Changed** by E4: fail closed only in strict mode (§4.4). A restart ends the wish unless the kill switch is on (§5.9) |
| F6 | The daemon owns all settings and sends them to the core again after login and logout. Small typed command set (OP-12, CB-15, OP-16) | Valid. **Changed** by E3 and E6: 16 commands, and the number is readable on its own command |
| F7 | XPC Mach service, code requirement on each peer, fails closed. The peer must own the console session (MP-8, MP-9, MP-24) | Valid |
| F8 | Secrets are in one 0600 file in a 0700 root folder. No extra encryption. Time Machine exclusion (MP-17 to MP-19) | Valid |
| F9 | `ProcessType` Interactive, one tokio worker, own `utun` reader and writer, memory tagging on (PF-6, PF-16, PF-17, PF-29) | Valid |
| F10 | One root process with a deny-default Seatbelt profile, hardened runtime, no dylibs. All root calls are in one module (MP-13 to MP-15) | Valid |
| F11 | Small scope 0.1, padding always on | **Replaced** by E3 |
| F12 | C1 is not in the Android build. The source-address filter and the local-network switch are in the daemon (UD-3, UD-5, CB-32) | Valid. C1 is a cargo feature that only the daemon turns on (E8) |
| F13 | Name Ombra, moon icon, orange palette, GPL-3.0-only, system fonts, Liquid Glass, texts in ASD-STE100 (OP-1 to OP-4) | Valid |
| F14 | Research, then this file, then reviews | Done |
| F15 | The root probe comes before the rest of the code | **Replaced** by E9 |

Older owner questions: D1 (local network blocked) is replaced by E4. D2 is done (E8). D3 is E7. D5 is §6.12. D7 (lock at each boot) is replaced by EX-170. D8 (lock during an upgrade) is closed: §6.9. D9 (more features) is E3. D4 is answered: C1 is done, not for Android (E8, F12). D10 is done: the repo is public, and 0.1.0 (build 8) is the first release, on 2026-12-26. D11 is done: the identity was made on the same day. D6: §17.

### 2.2 Where the research does not agree, and the decision
| Question | Decision | Reason |
|---|---|---|
| `pfctl` process (MT-20) or `/dev/pf` ioctls (MP-15) | `pfctl`, see §5.7.1 | A wrong private struct is a silent failure |
| Tunnel state at start: from the core (CB-2) or from the daemon | The daemon. Always `force_init_inactive = true` | One owner of the wish (F6) |
| Wait 5 s before "no network" (MT-29) or no wait (CB-11) | No wait. Only a 100 ms debounce | The core already waits 5 s (P50) |
| Encrypt `config.json` (CB-13, LS-24, OP-14) or not (MP-19) | Not | F8 |
| Pin the client by certificate (MC-8) or by `cdhash` (MP-24) | `cdhash` | No old version passes, and it needs no extra sandbox rule |
| `recvmsg_x` on `utun` (MT-3) or `read` (PF-14) | `read` and `writev` | F3 |
| Writer thread (CB-38, LS-13) or write in the core thread (PF-16) | Write in the core thread | `utun` input goes to a kernel queue. T11 measures it |
| Host routes for the DNS servers: yes (LS-16) or no (MT-8) | Yes | A network with 10.0.0.0/8 on `en0` would take the tunnel DNS address |
| LAN flag in the core (CB-28 M1) or in the daemon | In the daemon | F12. `pf` alone decides |
| `KeepAlive` true (LS-5) or only after a failure (MP-20) | True | One rule, no meaning in exit codes. Idle exit is not in 0.1 |
| `ThrottleInterval` 1 (LS-5) or the default 10 s | Default | The time counts from the last start. A daemon that ran longer starts again at once [owner T5] |
| `logging::init` of the core (CB-23) or an own subscriber | Own subscriber, §5.11 | The core filter keeps INFO on, and event fields can hold addresses |
| Time Machine: `tmutil -p` (OP-17) or the attribute (MP-19) | The attribute, written by the daemon | `-p` needs Full Disk Access |

### 2.3 Where the reviews do not agree, and the decision
| Question | Decision | Reason |
|---|---|---|
| Lock during `brew upgrade`: open for some seconds (PI-3, OR-9) or closed (LK-5) | Closed | Some open seconds are sufficient for user-space flows that `pf` does not see later (MT-39). It is also less code |
| A connection from before the lock: hint only (SM-11) or no word "protected" (LK-1) | No word "protected". The value comes from one sysctl, with no stored flag | The app must not show a false state |
| Self-test result `untested`: keep (OR-10, UX-1) or remove (SM-7) | `off` until the first result | "Traffic is protected." needs a real `ok` |
| `pf` token: file, check of the token list (LK-8), or only in memory (SM-4) | In memory, and a new token at each check | A lost token only keeps `pf` on. No second parser |
| Placeholder config before the first tunnel: with a device, or without (CI-1) | With a device | The `/1` routes hold the traffic during a connect, also when the lock does not work. The official app does the same (BH-51) |
| A start that fails: end and restart, a timer (CI-2), or recovery mode (OR-1) | Recovery mode, no timer | Disconnect must always work |
| Fix button that needs the internet: combined with Disconnect (OR-3, OR-8) or not (UX-2) | "Disconnect to Sign In" opens no page. "Disconnect and Open" is the button of a dialog (EX-75) | One click must not open the lock and a browser at the same time |
| Limits for peers and messages (PI-8) or none (SM-9) | No counters. A peer that does not own the console is closed | Only the pinned app reaches the limits |
| Probe code: throwaway (F15) or kept (SM-2) | Deleted (N11). The first install runs the real daemon, and its log names the step | One set of root code, and no second program that must follow it |

### 2.4 Decisions of this revision
Each one closes a conflict between the new scope and an older rule, or a question that the spec left open. N20 to N22 are from the fix phase.

| ID | Decision | Reason |
|---|---|---|
| N1 | In default mode the pass rules for the local network and for other tunnel devices keep no state | An official user keeps open connections to a file server or a printer at a connect. With `keep state`, the flush of each lock would cut them. Both directions pass anyway, so nothing more is open |
| N2 | In default mode the daemon removes its own rules if this Mac itself shows that they stop the VPN, and it tries the lock again later (§5.7.6) | E4: a broken lock must not refuse the VPN. A silent network is no proof: else it could remove the lock (SE-1) |
| N3 | An error of the DNS service does not close the tunnel. The state is "connected" with `dnsFailed` | EX-167. Without a proven lock the network can then read each name, and the text says it at once (SE-3) |
| N4 | A custom DNS server must be a public address. A private or link-local one gets `invalidValue` | Security: its query would leave on Wi-Fi when the lock does not work. Through the tunnel it can never answer (EX-136). "Private" means the local ranges of part L in §5.7.3. The field says why (UI 8.2) |
| N5 | The DNS mode exists only in the daemon. The core never gets `set_use_system_dns` | The daemon makes the DNS service, so one owner is sufficient |
| N6 | Strict mode counts "no test result" as a failure at a connect | "Proven" means `ok` (E4) |
| N7 | The file `wanted` holds the ID of the boot, or the word `always` | The wish must end at a restart (EX-170), and the start must know it without the settings file |
| N8 | `connect` while the Mac is offline gets `noInternet` and stores no wish, also in strict mode | EX-63, and N6: offline, nothing can prove the lock. A network that goes away later does not end the wish, and at boot the kill switch does not wait for a network. The cost is in §9.4 item 14 |
| N9 | One code more than the spec: `timeout`, for a request that ends after 65 s | The app has a text for it (UI 11.6, `reqTimeout`), and only the daemon knows it |
| N10 | The state has `creditUntil` (a time) in place of the number `extraMonths` of the spec | The calendar math then runs in the app and not in the root process |
| N11 | The root probe of M0 is deleted, all three runs | E9: it is no gate. It has 5,575 lines and the daemon about 3,300, each change of `Machine` changes it too, and T1 to T7 and T22 test the same assumptions on the real daemon (BP-10). §15 keeps what a fault means |
| N12 | The daemon calculates the account plan and gives no raw account data to the app | One rule set, and less data leaves the root process (C.5) |
| N13 | A new tunnel device opens before the old one closes | Closing first removes the routes for some milliseconds at each connect and each exit change. Without a lock, traffic goes direct in this gap (SE-6) |
| N14 | The account belongs to the macOS user who logged in. Only this user can read the number, delete the account, read the detailed log or change its setting (§5.11). Each user at the screen can disconnect and log out | The app is for all users of the Mac, and Touch ID only proves the user at the screen (SE-2) |
| N15 | "Keep detailed logs" (EX-160) is in the scope, off by default. The debug bundle of the core (EX-193) is dropped | The daemon has its own log subscriber, so no change of the Ombra repo is necessary (XP-9). The first install needs it most. The bundle contacts other hosts and writes outside our sandbox |
| N16 | One type `Place` for the choice of an exit and of an entry relay | The core has the same shape for both. One check, one coder, one tree, one row view (BP-13) |
| N17 | No field of `set` is null. `sniHost` = `""` means the default | An absent field means "no change", and neither `serde` nor `Codable` can tell null from absent (BP-7) |
| N18 | In a damaged `settings.json`, an unreadable `strict` counts as on, an unreadable `lan` as off, and an unreadable kill switch as on, if `wanted` does not say the opposite (§5.9) | The other direction would open the local network, or the Mac after a restart, without a word (SE-4, code-pre-sandbox PS-9) |
| N19 | All texts and tooltips are in the kit, and no view has a text of its own. A test checks it. No test against the concept file | The tests and a person who compares the texts then have one place to look. This replaces BP-12 (AP-25) |
| N20 | A broken lock never stops the tunnel at a start of the daemon, in both modes. Only a `connect` of the user in strict mode is refused without a proven lock | At a start with an empty anchor, a refused device leaves the Mac open, and a device holds the traffic (LO-1) |
| N21 | The daemon ends by itself, one time, if only a new start can remove its rules (§5.12) | A start runs `pfctl` before the sandbox. A `pfctl` that does not work in the profile must not keep the Mac without internet (LO-3) |
| N22 | A `core/config.json` that the start refuses gets another name, and the core starts without an account (§5.9) | Else one file of a wrong size stops the VPN for ever, and only a person with root can help (code-pre-sandbox PS-3) |

### 2.5 Corrections of the spec
The file `experience-spec.md` stays as it was reviewed. These rows are different:

| Row | Correct |
|---|---|
| Part 1.7 step 2, EX-111, EX-113, task 20 | After a payment that Ombra opened, the creation page ends by itself when the account becomes active. "Done" is necessary only without a payment (XP-11) |
| EX-28, task 21, part B point 8 | The account number cannot be selected. A copy stays on this Mac and goes away after a minute. For another device: show the number, then type it there (XP-17, SE-8) |
| EX-34, EX-47 | An account that is not active always gets "expired", also without an end date or with a renewal date (XP-12) |
| EX-37 | `dropped`: no arrows in the icon (E13) |
| EX-41 | "Connect to {country}" is adapted, not new: the official menu has "Connect to {CC}" (XP-23) |
| EX-45, EX-94 | "Another Server" also shows while Ombra connects to one chosen server, as on Android (XP-7) |
| EX-49, task 22 | "Save Diagnostics…" is also in the status menu, at the official place (XP-16) |
| EX-58 | One word more: "Cannot connect", for a fault that a retry cannot fix. "Another VPN is on" is the state while another VPN has the traffic (XP-1, XP-3) |
| EX-63, table 2.3 `noInternet` | The answer to a refused connect says "Connect again when the network is back." (XP-4) |
| EX-75 | The question comes before each web page, not only before the two account pages (XP-2) |
| EX-80 | The error of a connect ends as in UI 4.3 (XP-5) |
| EX-109 | A copy counts as "saved" only until the clipboard clears, or until the payment page opened (XP-6) |
| EX-122 | One prompt for each visit, and a visit ends as in UI 7.4. "Delete Account" always asks (SE-9) |
| EX-136 | Private addresses are refused too (N4, XP-15) |
| EX-139 | The text also says that the relay cannot check the sender (XP-21) |
| EX-160 | `ombra-extra`, daemon code only (N15) |
| EX-174, part B point 10 | Stealth keeps its connection and its address "as a rule": the core connects again when the new network needs another packet size (XP-23) |
| EX-193 | `dropped`: our sandbox, and the contact with other hosts (N15) |
| EX-199 | The date moves by 90 days when the notice shows (XP-18) |
| **EX-203**, new | "Hosting Providers": rules for the companies that host the entry relay and the exit, the core patch (P53). `ombra-extra`, UI 8.8. Different from Android: the daemon also checks each new rule (§7.4.4), and `noAllowedServer` gives no notification |
| C.1, C.2 | `ExitChoice` and `EntryChoice` are one type `Place`, with `id` in place of `server` and `relay`. `pin` has `side` and `place`. `log` has `detailed` (N16) |
| C.4 | `sniHost` is a text (N17). New: `detailedLog` |
| C.5 | New: `mine` (N14). `extraMonths` is `creditUntil` (N10) |

## 3. Goals and non-goals
Goals, in this order (E1):
1. **Security of the internals.** Small root code, typed values, one pinned client, no secret in a log, a state that never says more than the daemon knows.
2. **The experience of the official Mac app v1.189.** Same flows, words, defaults and network behaviour. Nothing that its users rely on is missing.
3. **Ombra's own features.** The reference is the Android app.
4. **Minimal code for this scope.** No new dependency without a reason.
5. **Performance on this Mac.** Low CPU for each GB, low delay under load, almost no work when idle.

Non-goals are only the rows of the spec with the verdict "later" or "dropped":

| Rule | Rows |
|---|---|
| **Later: needs a change in the Ombra repo** | Post-quantum exit tunnel (EX-145), ICMP errors in Speed mode (EX-140), a proof of work above 10 s at account creation (EX-201). §5.3.6 names each change |
| Dropped: standing owner rule | Update check and update button (EX-7), error page of a web view (EX-30) |
| Dropped: needs an Apple entitlement | System extension steps (EX-2), VPN configuration entry (EX-3), split tunnelling by app (EX-154) |
| Dropped: serves only the vendor | "lock-in" promotion (EX-81), store purchase (EX-127), support channels of the vendor (EX-191), "Apps" with QR codes (EX-200) |
| Dropped: exists only because of Android | Wallpaper colours (EX-25), VPN settings rows (EX-155), screenshot block (EX-157), overlay windows (EX-158), battery and consent texts (EX-159), permanent notification (EX-189) |
| Dropped: security (E1 goal 1) | URL scheme (EX-29), developer view (EX-31), core console (EX-32), backup API host (EX-153). Each one lets another program command the app, or sends the account number to another host. Debug bundle with network tests (EX-193): it needs a larger sandbox and contacts hosts of other companies |

Also outside the scope, by F3 and F4: Intel Macs, macOS before 27, a local DNS resolver, a filter for bridged virtual machines, App Sandbox for the app (§8.7).

## 4. Architecture
### 4.1 Processes and trust boundaries
```
 user session                          system domain (root)                      network
+---------------------+   XPC Mach   +--------------------------------+
| Ombra.app           |   service    | ombrad (app.ombra.mac.daemon)  |
| window, status menu |<============>| control, core, sys             |==QUIC, TLS or UDP==> relay ==> exit
| no network code     |  cdhash pin  | Seatbelt, hardened runtime     |--HTTPS-------------> Obscura API
+---------------------+  boundary A  +--------------------------------+   boundary C
                                       | exec, rules on stdin   | utun, PF_ROUTE, configd, IOKit
                                       v                        v
                          /sbin/pfctl (same profile)          kernel, configd      boundary B
```

| Boundary | Who is on the other side | Control |
|---|---|---|
| A: XPC | Processes of the user | `cdhash` pin by the kernel token, console-user check, 16 typed commands, two of them only for the user who logged in (§7) |
| B: system | Kernel and `configd` | Typed values only in rule text, routes and dictionaries (§5) |
| C: network | Network, relay, exit, API | Core TLS with pinned relay certificates, WireGuard, Seatbelt, memory tagging (§9) |

The daemon holds the account number, the API token and the WireGuard key. The app sees the number when the user types it, and when the user asks for it (E6).

### 4.2 Threads of the daemon
| Thread | Work | Rule |
|---|---|---|
| main | `Control`: commands, events, timers, all calls that need root | Can block: some milliseconds as a rule, up to about 2 s in a lock, and up to about 15 s if `pfctl` hangs (§5.7.1). It never runs packet code |
| tokio worker (1) | The core, the `utun` reader, the `utun` writes, API calls | Must not block. No `pfctl`, no route call. It has the class `USER_INITIATED` (priority 37), all other threads stay at 31 (PF-19) |
| `app.ombra.mac.events` (serial dispatch queue) | Callbacks of XPC, SystemConfiguration, IOKit | Only copies data and sends one message to main. One exception: the end of the XPC listener ends the process there (§5.2 step 5) |
| core threads | Config writer, name lookups | Owned by the core |

The main thread runs `runtime.block_on(control.run())`. So all system changes are in one sequence and need no lock.

Rule: **`Control` never awaits a core call.** Each call that waits for the network or the disk (`login`, `logout`, `delete_account`, `get_account_info`, the lists, the service status) runs as a task on the runtime and comes back as an event (CI-5). So Disconnect works at each time.

Timers: one tick each 5 s and one check each 60 s while the wish is on, the retries of the lock (§5.7.4, §5.7.6; `Machine::tick` counts the second ones), the account and the lists each 12 h, the account at its end time and each 60 s during account creation (EX-117), the 65 s limit of a request, and one time after 60 s the delete of `starts` (§5.9). With the wish off, no timer of the lock runs. An event always comes before a timer: many network changes give one check, and a Disconnect behind them does not wait.

### 4.3 Data flow of a packet
Out (app to internet):
1. An app sends a packet. The `/1` routes give it to `utunN`. `pf` accepts it only with the tunnel source address.
2. The reader task gets up to 100 packets in one batch, each with a 4-byte family header.
3. The reader drops each packet whose source is not the current tunnel address (§5.4).
4. The core encrypts the batch (WireGuard, then QUIC, TLS or plain UDP) and sends it on a socket that is bound to the physical interface. The bound socket keeps its route while our service is primary. [P5]
5. `pf` accepts the socket by the group 28514. The packet goes to the relay.

In (internet to app):
1. A datagram comes to the bound socket. `pf` accepts it because the daemon opened that flow.
2. The core decrypts a batch and calls `packets_for_os`.
3. `Bridge` writes each packet with `writev` (header, packet) in the same thread, in order. [P5]
4. `pf` on `utunN` accepts only replies to flows that this Mac started.

Without a working lock, only the `pf` steps are absent. The routes, the reader filter and the encryption do not change.

### 4.4 State of the daemon
There is no table of transitions. The daemon stores what is wanted, and one function makes the system agree with it (SM-3):

```rust
struct Want<T> { on: bool, strict: bool, lan: bool, tunnel: Option<(TunConfig, T)> }   // T: the packet sender
fn reconcile(&mut self, want: &Want<T>) -> Result<(), Fault>    // Machine: idempotent
fn view(on: bool, core: Option<CoreView>, sys: &Sys, net: &Net, own: Own) -> State   // engine: pure, makes the IPC state
```

`TunConfig` has five fields: both addresses, the IPv6 prefix, the DNS servers, the MTU. `Control` makes it from the `OsNetworkConfig` of the core and the DNS setting (§5.6). An empty server list means "no DNS server" (system DNS mode).
A result has only one `Fault`, in the order `Device`, `Lock`, `Dns`. The core gets `Err` exactly for `Fault::Device`, because only then its config is not applied (LG-13). So `Control` looks at `status()` after each call.

| Phase | When | `pf` | utun, routes, DNS |
|---|---|---|---|
| `off` | wish off | no Ombra rules, token released | none, the system has its own |
| `connecting` | wish on, and the core has no tunnel, or no device with a running reader exists, or in strict mode the rules stop the VPN itself (§5.7.6) | the lock, with part U when a device exists | none before the first config of the core. Then the device of the last config. Its packets are dropped |
| `connected` | wish on, the core reports `Connected`, and the reader of the device runs | the lock with part U | device, `/1` routes and DNS service of the tunnel |

The system state follows the last config that was applied, not the phase. A reconnect keeps all of it.

#### 4.4.1 The lock in the two modes
In both modes the lock goes on before the first packet of a connect, stays on while the wish is on, and is tested and repaired (§5.7.4, §5.7.5). `lock` in the state is `ok` (the last test passed), `off` (no result yet, or not wanted) or `broken`.

| Event | Default mode | Strict mode |
|---|---|---|
| At a `connect`, a step of the lock or the self-test fails | The connect goes on. Tunnel, routes and DNS come up. `lock = broken`. The reply is `ok` | `unlock`, the wish goes away, the reply is `lockFailed` |
| At a `connect`, there is no test result | The connect goes on, `lock = off` until a result exists. After 60 s online without one: `broken` | The same as a failure (N6) |
| The lock breaks later, or at a start of the daemon with the wish on | The tunnel stays or comes up. `lock = broken` | The same: a tunnel is better than no tunnel. Only old rules in the anchor can refuse a device (LO-1) |
| Repair | The full lock again after 0.1, 0.2, 0.5, 1 and 2 s, then at each 5 s tick, until it is `ok`. Two exceptions with an own rule: no test result (§5.7.5) and rules that stop the VPN (§5.7.6) | The same |
| `pfctl` loads no rules while a device is replaced | The device is replaced, `lock = broken`. If this stays, the old rules go away after 3.8 s (§5.7.6) | If a look shows an empty anchor, the device is replaced, `lock = broken` (LO-1). Else the new device closes, the old one stays open without a sender, the new config is refused, and `setupFailed` shows (MT-26) |
| The rules stop the daemon or the tunnel itself (§5.7.6) | The daemon removes its rules, goes on with routes only (N2), and tries the lock again later | The rules stay. The phase is `connecting` with `problem = lockFailed` |
| Local network | The setting `lan`, on by default | Blocked, and `lan` has no effect |
| Other tunnel devices (Tailscale, WireGuard) | Pass | Blocked |

`set {"strict":true}` while the wish is on does the full lock with the closed rules. If the result is not `ok`, the daemon goes back to the old rules, stores nothing and replies `lockFailed`. While the wish is off, it only stores the value: the next connect tests it.

#### 4.4.2 The wish
`on` is the wish of the user. It is on the disk as the file `wanted` (§5.9).

| Event | Wish |
|---|---|
| `connect` that is accepted | on |
| `disconnect`, `logout`, a `deleteAccount` that the service accepted, `--cleanup`, a strict `connect` whose lock failed | off |
| The app closes its window, quits in another way, or crashes. Log out of macOS, change of the user, sleep, another network | no change |
| The daemon crashes, or an upgrade replaces it, in the same boot | no change: the lock stays closed, the tunnel comes back |
| Restart of the Mac, "On demand kill switch" off (default) | off |
| Restart of the Mac, kill switch on | no change: lock and tunnel come at boot, before the login. If the user disconnected before, it stays off |

This matches the official app: its VPN is off after a restart, except with its on-demand switch, and a disconnect turns on-demand off (BH-56, BH-58). "Automatically connect at launch" is no part of the wish: the app sends one `connect` at its start (UI 10.1).

Rules that a test checks after each step:
1. The wish goes off only by the events of this table.
2. In strict mode, while the wish is on, a core error, an API answer, a lost client, a signal or a timer never opens the lock. In default mode only §5.7.6 opens it, and a start with the mark `open-start` (§5.2 step 4).
3. `Control` accepts a config from the core only while the wish is on. Else it answers `Err` at once.
4. `lock` is never `ok` without a self-test that passed since the last lock or change of the network.

## 5. The daemon
### 5.1 Files
The crate is `daemon/`, the binary name is `ombrad`. Line counts are without tests, with comments and empty lines. The crate has no library: in a library each `pub` item counts as used, and the compiler does not find root code that nobody calls (SC-2).

| File | Purpose | Main functions | Lines |
|---|---|---|---|
| `src/main.rs` | Start-up order, arguments, choice of recovery mode | `main` | 267 |
| `src/control.rs` | Event loop on the main thread: commands, events, timers | `Control::run`, `tun_config`, `look`, `Event` | 961 |
| `src/machine.rs` | Makes the system agree with `Want` | `Machine::{reconcile, lock, start_open, unlock, tick, check, check_dns, publish_dns, check_others, set_interface, is_stuck, status}` | 926 |
| `src/engine.rs` | The core behind `trait Core`, the task for each slow call, the IPC state | `Engine`, `view` | 721 |
| `src/account.rs` | `AccountInfo` to the fields of C.5 | `account` | 129 |
| `src/bridge.rs` | `Os` for the core, and the data path | `Bridge`, `Tun` | 333 |
| `src/protocol.rs` | IPC types, JSON, and the checks of each value | `Request`, `Reply`, `Push`, `State`, `Settings`, `Change`, `Place`, `Code` | 884 |
| `src/ipc.rs` | Rust side of the XPC shim | `listen`, `push`, `app_cdhash` | 160 |
| `src/files.rs` | State folder, wish, settings, `starts`, safe open, atomic write, log text | see below | 523 |
| `src/log.rs` | Log subscriber, detailed log, panic hook | `init`, `Log`, `head` | 285 |
| `src/sandbox.rs`, `sandbox.sb` | Loads the Seatbelt profile | `enter(state_dir, service)` | 63 + 55 |
| `src/cleanup.rs` | The recovery command. Finds and ends another daemon | `run`, `program`, `end` | 172 |
| `src/sys/mod.rs` | `trait System`, the only door to root calls, its real type and the values that cross it | see below | 565 |
| `src/sys/fake.rs` | `FakeSystem`: a small model of the Mac with planned faults. Only in a test build | | 644 |
| `src/sys/utun.rs` | Device, address, MTU, and the packet helpers of the bridge | `open`, `configure`, `list`, `keep`, `read`, `write`, `set_pending`, `would_block`, `MAX_PENDING` | 288 |
| `src/sys/route.rs` | `PF_ROUTE` messages | `add`, `delete`, `owner` | 183 |
| `src/sys/dns.rs` | DNS service in the dynamic store | `keys`, `publish`, `withdraw`, `intact` | 80 |
| `src/sys/cf.rs` | All calls of CoreFoundation and of the dynamic store | `Store`, `watch`, `Queue`, `Value`, `plist_from_xml` | 455 |
| `src/sys/pf.rs` | Rule text, `pfctl`, token, self-test, counters, sysctls | `rules`, `load`, `enable`, `self_test`, `own_test`, `counters`, `has_bypass`, `filter_state` | 604 |
| `src/sys/monitor.rs` | Best network service, network generation, other tunnels | `read`, `watch`, `choose`, `other_vpn`, `is_ours`, `Generation` | 139 |
| `src/sys/power.rs` | Sleep and wake | `watch` | 77 |
| `csrc/xpc_shim.c` | XPC listener with blocks (§7.2), `_Static_assert` lines | `ombra_xpc_listen`, `_reply`, `_push` | 223 |

**The interfaces of the daemon.** A name or a type here changes only together with this text. The comments of the code have the caller, the thread and the limits of each one.

```rust
// ---- protocol.rs ---- The JSON is §7.4. It uses no other module of the daemon, and of the core only the predicate of Hosting.
pub enum Place { Any, Country(String), City(City), One(String) }        // {} | {"country"} | {"country","city"} | {"id"}
pub struct City { pub country: String, pub city: String }
pub struct Server { pub id, country, city, name, server, provider, page, home: String, pub site: u32, pub tier: u8, pub hosting: Option<String> }
pub struct Relay { pub id, country, city, name: String, pub address: IpAddr, pub ports: Vec<u16>, pub hosting: Option<String> }
pub trait Host { fn id(&self) -> &str; fn country(&self) -> &str; fn city(&self) -> &str; }      // Server, Relay and OneExit
impl Place { pub fn is_in<H: Host>(&self, list: &[H]) -> bool; }                        // Any: always true. The caller decides about an empty list
pub enum Side { Exit, Entry }        pub enum What { Account, Lists }        pub enum Transport { Stealth, Speed, TcpTls }
pub enum Request { Hello {}, Connect { exit: Option<Place> }, Disconnect {}, Login { account: AccountNumber }, Logout {},
    CreateAccount { referral: bool }, EndNewAccount {}, AccountNumber {}, DeleteAccount {}, Set(Change),
    Pin { side: Side, place: Place, on: bool }, Refresh { what: What }, RotateKey {}, Traffic {}, Trial {}, Log { detailed: bool } }
impl Request { pub fn decode(json: &str) -> Result<Self, Code>; }                       // the only way to read a message
pub enum Reply { Hello { ok, version, state: Box<State>, exits, relays }, Number { number: AccountNumber }, Traffic(Traffic),
    Trial { available: bool }, Log { text: String }, Done { ok: bool }, Error { error: Code } }         // From<Result<(), Code>>: Done or Error
impl Reply { pub fn hello(state: State, exits: Vec<Server>, relays: Vec<Relay>) -> Self; }
pub fn to_json(message: &impl Serialize) -> String;
pub enum Push { State { state: State }, Exits { exits: Vec<Server> }, Relays { relays: Vec<Relay> } }
pub struct Settings { /* §7.4.4 */ }        pub struct Change { /* each field of Settings except pinned_relays, as Option */ }
pub struct Dns { pub mode: DnsMode, pub servers: Vec<IpAddr>, pub block: BlockLists }            pub enum DnsMode { Obscura, Custom, System }
pub struct BlockLists { pub ads, trackers, malware, adult, gambling, social: bool }              pub const MAX_PINNED_RELAYS: usize = 64;
pub struct Hosting { pub different: bool, pub excluded_entry: BTreeSet<String>, pub excluded_exit: BTreeSet<String> }
impl Hosting { pub fn rules(&self) -> HostingRules; }                                   // the type of the core with its predicate
impl Settings {
    pub fn with(&self, change: &Change, exits: &[Server], relays: &[Relay]) -> Result<Self, Code>;      // invalidValue. The stored entry is not checked again
    pub fn read(json: &[u8]) -> (Self, Vec<&'static str>);                              // §5.9. The names of the bad fields
    pub fn after_logout(&self) -> Self;                                                 // keeps strict, lan and hosting
}
impl AccountNumber { pub fn random() -> Option<Self>; pub fn as_str(&self) -> &str; }
pub struct Traffic { pub connection: Option<String>, pub ms: u64, pub up: u64, pub down: u64, pub latency_ms: Option<u16> }
pub struct State { /* §7.4.3 */ }   pub struct Tunnel { pub exit: Server, pub relay: Relay, pub transport, pub exit_key, own_key: String }
pub enum Phase { Off, Connecting, Connected }   pub enum Lock { Off, Ok, Broken }
pub struct Account { /* §7.4.6 */ }   pub enum Plan   pub enum Store   pub enum Funding   pub enum Code /* §7.5, Ord: the smallest is the most important */

// ---- engine.rs ---- No method waits. Each slow call answers later with Event::Done, so the trait has no future.
pub trait Core {
    type Sender: Clone + Send + 'static;
    fn view(&self) -> CoreView;                                    // typed values, never the account number
    fn lists(&self) -> (Vec<Server>, Vec<Relay>);
    fn knows_exit(&self, place: &Place) -> bool;                  // true without a list
    fn has_relay(&self, id: &str) -> bool;                         // false without a list
    fn settings(&self, settings: &Settings);                       // the push of §5.3.3 without the target
    fn target(&self, args: Option<&Args>, on: Option<bool>);       // always the last call of a push
    fn pin(&self, city: &City, on: bool);
    fn act(&self, act: Act);
    fn number(&self) -> Option<AccountNumber>;
    fn traffic(&self) -> Traffic;
    fn start(&self, id: u64, call: Call);
    fn stop(&self, id: u64);                                       // drops the task: the 65 s limit, a logout during a login
}
pub struct Args { pub exit: Place, pub entry: Place, pub transport: Transport, pub speed_mtu: u16, pub hosting: Hosting }
pub enum Act { RetryNow, ApplyConfigAgain, RotateKey, Wake, NewAccount(bool) }
pub enum Call { Login(AccountNumber), Create { referral: bool }, Logout, Delete, Account, Lists, Trial }
pub enum Outcome { Done, Trial(bool) }
pub struct CoreView { pub tunnel: CoreTunnel, pub logged_in: bool, pub new_account: bool, pub account: Option<Account>,
    pub pins: Vec<City>, pub last: Place, pub last_chosen: Option<Place>, pub exit: Place }      // exit: the stored target
pub enum CoreTunnel { Off, Connecting { error: Option<Code>, reconnecting: bool }, Connected(Box<Tunnel>) }
pub struct Net { pub online: bool, pub other_vpn: bool, pub dns_late: bool }      // dns_late: 5 s after a publish, not primary
pub struct Own { pub settings: Settings, pub exit: Place, pub mine: bool }        // what only Control knows
pub fn view(on: bool, core: Option<CoreView>, sys: &Sys, net: &Net, own: Own) -> State;        // core None: recovery mode
impl Engine { pub fn new(dir: &Path, bridge: Arc<Bridge>, network: watch::Receiver<Option<NetworkInterface>>, events: Events)
    -> Result<Self, Code>; }                                       // the real type of Core, Sender = QuicWgConnPacketSender

// ---- control.rs ----
pub enum Event<T> { Request(u32, Request, ipc::Answer), Done(u64, Result<Outcome, Code>), CoreChanged, ListsChanged,
    Config(OsNetworkConfig, T, oneshot::Sender<Result<(), ()>>), ReaderEnded, Network(Look), Wake }      // u32: the user ID
pub type Events = mpsc::UnboundedSender<Event<QuicWgConnPacketSender>>;
pub struct Look { pub phys: Option<Phys>, pub other_vpn: bool, pub ours: bool }        // plain values, so a test can make them
pub fn look(snapshot: &Snapshot) -> Look;
pub fn tun_config(config: &OsNetworkConfig, dns: &Dns) -> TunConfig;
pub fn keep_details(files: &Files, log: &Log, on: bool) -> Result<(), Error>;            // detailed.log, as the setting says
pub fn warn(error: Error);                                         // the line of a fault that does not stop its caller
pub struct Parts<S: System, L: Link, C> { pub machine: Machine<S, L>, pub core: Option<C>, pub files: Option<Files>, pub settings: Settings,
    pub on: bool, pub look: Look, pub network: watch::Sender<Option<NetworkInterface>>, pub push: Box<dyn Fn(&Push)>, pub log: &'static Log }
impl<S: System, L: Link<Sender: Clone>, C: Core<Sender = L::Sender>> Control<S, L, C> {
    pub fn new(parts: Parts<S, L, C>) -> Self;                     // core None: recovery mode
    pub async fn run(self, events: mpsc::UnboundedReceiver<Event<L::Sender>>);      // returns when the process must end
}

// ---- machine.rs ----
pub const FAST_REPAIRS: Duration;                                  // 3.8 s: the five fast repairs of §4.4.1
pub enum Fault { Lock(Error), Unlock(Error), Device(Error), Dns(Error) }
pub struct Sys { pub lock: Lock, pub old_flows: bool, pub unlock_failed: bool, pub device: bool, pub setup_failed: bool,
    pub dns_failed: bool, pub blocked: bool }      // device: with a running reader. blocked: strict mode, the rules stop the VPN
impl<S: System, L: Link> Machine<S, L> {
    pub fn new(sys: S, link: L) -> Self;
    pub fn reconcile(&mut self, want: &Want<L::Sender>) -> Result<(), Fault>;
    pub fn lock(&mut self, strict: bool, lan: bool) -> Result<(), Fault>;
    pub fn start_open(&mut self, lan: bool) -> Result<(), Fault>;        // in place of lock, with the mark open-start (§5.2 step 4)
    pub fn is_stuck(&self) -> bool;                                      // only a new start can remove the rules (§5.7.6)
    pub fn unlock(&mut self) -> Result<(), Fault>;
    pub fn tick(&mut self, connected: bool) -> Result<(), Fault>;        // each 5 s. connected: the core says so (§5.7.6)
    pub fn check(&mut self) -> Result<(), Fault>;                        // §5.7.5
    pub fn check_dns(&mut self) -> Result<(), Fault>;                    // after each store notification
    pub fn publish_dns(&mut self) -> Result<(), Fault>;                  // writes the keys again, also if they are intact (§5.6)
    pub fn check_others(&mut self) -> Result<(), Fault>;                 // after each store notification: part O
    pub fn set_interface(&mut self, index: Option<u32>);                 // at each network change, then check
    pub fn status(&self) -> Sys;
}
pub trait Link { type Sender; fn alive(&self) -> bool; fn attach(&mut self, device: OwnedFd, v4: Ipv4Addr, v6: Ipv6Addr,
    sender: &Self::Sender) -> io::Result<()>; fn set_sender(&mut self, sender: Option<&Self::Sender>); fn detach(&mut self); }

// ---- bridge.rs ----
pub trait Packets: Clone + Send + 'static { fn send<'a>(&self, packets: impl Iterator<Item = &'a [u8]>); }
pub struct Bridge<T = QuicWgConnPacketSender>   pub struct Tun<T = QuicWgConnPacketSender>       // T: a test has its own sender
impl<T: Packets> Bridge<T> { pub fn new(events: mpsc::UnboundedSender<Event<T>>) -> (Arc<Self>, Tun<T>); }      // Bridge: Os of the core. Tun: the real Link

// ---- files.rs ----
pub const STATE_DIR: &str;         pub const NO_FOLDER: &str;          // the step of the one error of open that means: the wish is off
pub enum Wish { Off, ThisBoot, Always }                                impl Wish { pub fn on(kill_switch: bool) -> Self; }
impl Files {
    pub fn open(path: &Path, owner: uid_t) -> Result<Self, Error>;     pub fn lock(&mut self) -> Result<Option<pid_t>, Error>;
    pub fn wish(&self) -> bool;                                        pub fn set_wish(&self, wish: Wish) -> Result<(), Error>;
    pub fn load_settings(&self) -> (Settings, Vec<&'static str>);      pub fn save_settings(&self, s: &Settings) -> Result<(), Error>;
    pub fn login_user(&self) -> Option<uid_t>;                         pub fn set_login_user(&self, user: Option<uid_t>) -> Result<(), Error>;
    pub fn count_start(&self) -> Result<u32, Error>;                   pub fn clear_starts(&self) -> Result<(), Error>;
    pub fn mark_open_start(&self) -> Result<(), Error>;                pub fn starts_open(&self) -> bool;       // the mark open-start (§5.9)
    pub fn open_log(&self) -> Result<File, Error>;                     pub fn open_detailed(&self) -> Result<File, Error>;
    pub fn delete_detailed(&self) -> Result<(), Error>;                pub fn read_log(&self, detailed: bool) -> String;
    pub fn check_core(&self) -> Result<(), Error>;                     pub fn lock_owner(&self) -> Result<Option<pid_t>, Error>;       // only for --cleanup
}

// ---- log.rs, cleanup.rs, ipc.rs ----
pub fn init() -> &'static Log;                                         // subscriber and panic hook. Early lines stay in memory
impl Log { pub fn open(&self, file: File); pub fn set_detailed(&self, file: Option<File>); pub fn unsaved(&self) -> String; }
pub const LIMIT: u64;   pub const DETAILED_LIMIT: u64;   pub fn head(state: &State) -> String;       // head: the first lines of the command `log`
pub fn run() -> ExitCode;   pub fn program(process: pid_t) -> Option<PathBuf>;                       // cleanup.rs
pub fn end(processes: Vec<pid_t>) -> Result<(), Error>;   pub fn own_id() -> pid_t;
pub const SERVICE: &CStr;   pub type Answer = Box<dyn FnOnce(&Reply) + Send>;                        // ipc.rs. A drop without a call answers `other`
pub const fn app_cdhash() -> Option<[u8; 20]>;   pub fn push(message: &Push);
pub fn listen(service: &CStr, app_cdhash: &[u8; 20], queue: Queue, on_request: impl Fn(u32, Request, Answer) + Send + Sync + 'static,
    on_invalid: impl Fn() + Send + Sync + 'static) -> Result<(), Error>;        // u32: the user ID of the peer
```

**`trait System`** has the real type `MacSystem` and the test type `FakeSystem`, which can fail at each call. Some calls can also fail after their work, as `pfctl` at its time limit. Each method takes `&mut self`:
- `pf`: `pf_begin` (starts the time budget of §5.7.1), `pf_load(&RuleSet)`, `pf_enable`, `pf_flush_states`, `pf_main_anchor() -> Anchor`, `pf_has_bypass() -> bool` (§5.7.4 step 4), `pf_reload_main`, `pf_clear`, `pf_empty() -> bool`, `pf_counters() -> Vec<Counter>` with `Counter { label: &'static str, packets_in: u64, packets_out: u64 }` for all our labels, `filter_state() -> FilterState`, `probe(family, interface) -> Probe`, `probe_own(interface) -> Probe` (§5.7.6).
- Device: `utun_open(&TunConfig) -> (UtunName, OwnedFd)`, `utun_close`, `utun_close_old`, `utun_swap`, `other_tunnels() -> Vec<UtunName>` (§5.7.3).
- Routes and DNS: `route_add(Destination)`, `route_delete(Destination)`, `route_is_ours(Destination) -> bool`, `dns_publish(&TunConfig)`, `dns_withdraw`, `dns_intact(&TunConfig) -> bool`.
- `now` and `sleep`, so that no test waits.

For N13, `MacSystem` holds two devices for a short time. `utun_open` makes the open device the old one; a second old one is an error. `utun_close_old` closes the old one. `utun_close` closes the current one, and an old one is then the current one again. `utun_swap` exchanges the two: after an error of Replace, the old device first takes its routes back, and then the new one closes. The route and DNS calls always mean the current one.
`RuleSet` is `{ tunnel: Option<Tunnel>, others: Vec<UtunName>, lan: bool }`. In strict mode `Machine` gives an empty list and `lan: false`.
All except `pf_begin`, `utun_close`, `utun_close_old`, `utun_swap`, `filter_state`, `probe`, `probe_own`, `other_tunnels`, `now` and `sleep` give a `Result`. `Probe` is `Ok`, `Broken`, `NoResult` or `NoAddress`. After an error of `pf_load`, nobody knows if the old or the new rules are loaded, but it is always one complete rule set (LG-12).

**Cut for a later split into two processes (F10).** The cut is between `Control` and the core, not at `trait System` (PI-11). The root part keeps `Control`, `Machine`, `Files`, `ipc` and `sys`. The part without root gets `Engine`, `Bridge` and the core. Only the settings, the status, the network config with its reply, and the `utun` descriptor cross the cut. So `engine.rs`, `account.rs` and `bridge.rs` never use the module `sys`. A test searches these files for it. The only exception is `sys::utun::{MAX_PENDING, Read, keep, read, set_pending, would_block, write}` for the packets (SC-5).
A second test searches all files of `src/` for `ManagerCmd`, `set_api_url`, `set_api_host_alternate`, `debug_bundle` and `terminate`: these ways of the core can send the account number to another host, or run programs (CB-21).

**Struct layouts.** The daemon uses the types and constants of the `libc` crate [checked]. Absent there are `in6_aliasreq`, `SIOCSIFMTU`, `SIOCAIFADDR`, `SIOCAIFADDR_IN6` and `UTUN_OPT_MAX_PENDING_PACKETS`. The daemon declares these by hand, with a size check in Rust (`const _: () = assert!(...)`). Each `ioctl` number has the type of its argument, so a number with another struct does not compile (AB-1). `xpc_shim.c` has the same numbers as `_Static_assert` lines against the SDK headers, so a wrong number stops the build (SM-16).

### 5.2 Start-up order
Rule: **no check may end the daemon before the lock decision** (LK-2, PI-7, OR-7). This is also true if another live process holds the record lock at the start (IN-2). `fcntl(F_GETLK)` gives the process ID of the holder.
- If the ID is above 1 and the program path of the holder (`proc_pidpath`) is the path of our own binary: send `SIGKILL` to this ID, wait at most 2 s until the process is gone, take the record lock if it is free, and go on.
- In each other case: send no signal, and go on without the record lock.

1. Accept no argument, or only `--cleanup` (§5.13). Any other argument: exit 64. Stop with status 77 if the effective user is not root. Set `umask(077)`.
2. `setgid(28514)`. This is before the first socket and the first thread, because `pf` reads the group that a socket got when it was made (MT-21).
3. Read the wish, then the settings:

| State folder | Wish | Then |
|---|---|---|
| Absent | off | make it, 0700 |
| Absent, and `mkdir` fails, for example on a full disk | off | fault. The next start tries again (SC-V1) |
| Real folder of root, mode 0700 | the table of `wanted` in §5.9 | open `ombrad.lock` and take a record lock (`fcntl(F_SETLK)`) |
| Real folder of root, other mode or an access list | the same | set 0700, delete the list, the same. A list that stays is a fault (code-pre-sandbox PS-5) |
| A link, another owner, not a folder, or another error | on | fault. No file in it is read or written |

In a good folder, this step also sets the backup attribute (§5.9) and makes the folder `core`, 0700. After step 6 the profile permits none of these changes. If `ombrad.lock` cannot be made or locked, for example on a full disk, the start also continues without the lock.
The settings come before the lock, because the lock must not cut the local connections of the user at each restart of the daemon. The daemon itself wrote this file, and it has a size limit. If `strict` or `lan` cannot be read, the closed value counts, now and later (N18, §5.9).

4. Wish on: `Machine::lock` at once, with `strict` and `lan` of the settings. The rules have no tunnel part (§5.7.4). Exception: in default mode with the mark `open-start` of this boot (§5.9), `Machine::start_open` only empties the anchor. The first check in the sandbox then does the full lock (LO-3). After the lock, the right line goes into `wanted`. Wish off: flush the anchor (about 4 ms). An error does not stop the start. If rules are left, the state has `problem = unlockFailed`.
5. Start the XPC listener (§7.2). Three faults end the process with status 1: an error of the pin call (MP-25), a build without the hash of the app, and a listener that launchd or libxpc ends later (L5). A Mac that gives no thread for the runtime of step 9 has the same end. Before such an end, the daemon opens the log and writes the reason. Then the lock stays as it is, and Disconnect does not work: only the ways 2 and 3 of §5.13 help. In default mode, a restart of the Mac also helps, because it ends the wish. Messages wait in the queue until step 10.
6. Call `Files::check_core` (§5.9): the core reads `core/config.json` by its path, and a pipe or a very large file would stop the start (IN-V2). An error is a fault. This comes before the sandbox, because the profile permits no rename of a link, a pipe or a folder (code-pre-sandbox PS-3). Then enter the sandbox (§9.3).
7. Open the log and write the early lines from memory. With `detailedLog` on, open the second one too, else delete it. An error here never stops the start.
8. Add 1 to the count in `starts` (§5.9). An error is ignored.
9. Make the tokio runtime with 1 worker and enter it for the rest of `main`, because `Manager::new` calls `tokio::spawn`. Install the rustls provider `aws_lc_rs` (UD-11). Start the network and power monitors, and read the network of this moment. Without a fault in the steps 2, 3, 6 and 8, make the core.
10. Run `Control`. It sends all settings to the core (§5.3.3), does the first full check, and answers the messages and the first config of the core. When it returns, the process ends with status 0 (§5.12).

The lock comes before the sandbox on purpose: if a macOS update breaks the sandbox call, a Mac with the wish on stays locked. The listener also comes before the sandbox. Then Disconnect works also with a broken profile. [install] A test of `main.rs` holds the order of the steps in its source.

#### 5.2.1 Recovery mode
A fault in step 2, 3 or 6, an error of `Manager::new`, or a count of 3 in `starts` does not end the process (OR-1, CI-2). The daemon goes to recovery mode:
- No core. The only network sockets are those of the self-test (§5.7.5), which read no data. So no code that reads network data runs without the sandbox (F10). The monitors and the lock checks run.
- The lock stays as the wish says, in both modes. After a restart of the Mac in default mode the wish is off, so the Mac is open.
- The state has `problem = serviceFault`, and `account` is null, because no core knows it.
- It answers `hello`, `disconnect`, `connect` and `log`. All other commands get `serviceFault`.
- `disconnect` deletes `wanted` and opens the lock, as always.
- `connect` means "Try again": delete `starts`, reply, end after 200 ms with status 0. launchd starts the daemon again.
- There is no timer that tries again. A `config.json` of a wrong size, owner or kind is no reason for recovery mode: the start renames it and goes on without an account (§5.9).

If the state folder itself is wrong, the wish cannot be stored. The lock then comes back at the next start of the daemon, until the user installs again (`postinstall` moves the wrong folder away, §6.1) or runs `--cleanup`.
If the folder, or the folder `core` in it, is absent and cannot be made, only a new start can make it, because the profile permits no new folder: "Try again" does this (IN-8, code-pre-sandbox PS-8). Without the state folder the wish is off, and the Mac stays open.

### 5.3 Core glue
#### 5.3.1 Start of the core
**`Manager::new` arguments** (CB-1, `core/rust/obscura-core/src/manager.rs`):

| Argument | Value |
|---|---|
| `config_dir` | `/Library/Application Support/Ombra/core` |
| `wg_key_store` | `WgKeyStore::Plaintext` |
| `config_key` | `None` |
| `user_agent` | `Ombra-Mac/<version>` |
| `os_impl` | `Arc<Bridge>` |
| `network_interface` | receiver of the monitor (§5.8) |
| `log_persistence` | `None` |
| `force_init_inactive` | `true`: only the daemon owns the wish |

The daemon does not call the core `logging::init`, does not use its `apple` module, and never decodes a raw core command.
Below, `cs` means a function of `ClientStateHandle` through `Manager::run_on_client_state`. All calls are public, and a crate outside the core compiles with each of them [checked, BP].

**Two watches.** `Manager::subscribe()` gives each change of the status. It does **not** report a new exit or relay list, because `Status` has no list. So the engine also watches the client state: it takes the receiver one time with `cs.subscribe()` and compares both cached lists by `version_bytes()`. Both watches send one event, and `Control` reads the newest values. The daemon does not call `get_exit_list`, because that call waits until a list exists.

#### 5.3.2 Each command and its core calls
| Command (§7.4) | Core calls | The daemon itself |
|---|---|---|
| `hello` | none | the last state and both lists |
| `connect` | From the phase `off`: `cs.forget_api_connections()` (§6.3). Then `cs.set_tunnel_target_state(Some(args), Some(true))`, then `cs.refresh_os_network_config()`. The same target again: `tunnel_state::retry_connect_now()` | §6.3 |
| `disconnect` | `cs.set_tunnel_target_state(None, Some(false))` | §6.7 |
| `login` | `Manager::login(AccountId::from_string_unchecked(number), true)`, then as `refresh` for both | 65 s limit, the user of the account (§5.9), settings push |
| `logout` | `Manager::logout()` in a blocking thread, because it writes the disk before it returns, then `cs.set_in_new_account_flow(false)` | disconnect first, reset of the settings and of the user (§5.9), settings push |
| `createAccount` | `cs.set_in_new_account_flow(true)`, `Manager::login(…, true)`. After an error, and only if the core then has no account: `set_in_new_account_flow(false)`. With `referral`: `Manager::use_referral_code(code)` in the background, an error goes only to the log | makes the number (§5.3.4), 65 s limit, the user of the account |
| `endNewAccount` | `cs.set_in_new_account_flow(false)` | |
| `accountNumber` | `cs.borrow().config().account_id`, then `as_str()` | only for the user of the account (§7.3), the reply only (§5.10) |
| `deleteAccount` | `Manager::delete_account()`, then the steps of `logout` | only for the user of the account |
| `set` `padding` | `cs.set_feature_flag("quicFramePadding", …)` | |
| `set` `smallMtu` | `cs.set_feature_flag("forceSmallMtu", …)` | |
| `set` `entry`, `transport`, `speedMtu`, `hosting` | `cs.set_tunnel_target_state(Some(args), None)` | the checks of §7.4.4 |
| `set` `dns` | `cs.set_dns_content_block(value)`, the value from JSON with the keys `ad`, `tracker`, `malware`, `adult`, `gambling`, `socialMedia`: its fields are private. It is all false in the modes `custom` and `system` | mode and servers (§5.6) |
| `set` `sniHost` | `cs.set_sni_relay(Option<String>)`, `None` for the empty text | host name check |
| `set` `keyAge` | `cs.set_wg_key_max_age(secs)`: 2592000, 86400 or 0 | |
| `set` `lan`, `strict`, `killSwitch`, `connectAtLaunch`, `detailedLog` | none. The switches of the core for the local network and "auto connect" have no effect on macOS | rules, file `wanted`, file `settings.json`, log |
| `pin` | `side` = `exit`: `cs.set_pinned_exits(Vec<PinnedLocation>)`, the full list. `entry`: none | `pinnedRelays` in `settings.json` |
| `refresh` `account` | `Manager::get_account_info()` | |
| `refresh` `lists` | `Manager::maybe_update_exits(60 s)`, `maybe_update_relays(60 s)`. Without a list the core asks at once | |
| `rotateKey` | `cs.rotate_wg_key()` | |
| `traffic` | `Manager::traffic_stats()` | null while not connected |
| `trial` | `Manager::get_service_status()`, `free_trial.available` | |
| `log` | none | §5.11 |

After each accepted `set`, the engine makes all calls of its part (`Core::settings`, then `Core::target(args, None)`). An equal value changes nothing in the tunnel, because the core compares its target state.
`args` is `TunnelArgs { exit, relay, mode, udp_mtu, hosting }`. `exit` and `relay` come from `Place`: `{}` is `Any`, then `Country`, `City`, and `Exit` or `Relay` with the ID. `mode` is `Quic` for Stealth, `WireguardUdp` for Speed, `TcpTls` for TCP/TLS. `udp_mtu` is `speedMtu` only in Speed mode, so that a change of it does not reconnect another tunnel.
A change of `args`, padding, small MTU or SNI reconnects at once: these are in the target state of the core (`RelayTransport`). A block list, a DNS server or `keyAge` does not reconnect.
**The hosting rules** (EX-203, patch (P53)). `hosting` in `args` is `HostingRules`, field by field. The core enforces it also without the app: a relay without an allowed exit gets no packet, and a last check uses the servers of the API answer. A server whose company is not known does not pass a rule of its hop. When only `hosting` changes, a tunnel that obeys the new rules stays, and one that breaks them connects again. Without a route the core reports `noAllowedServer`. The companies come from the table in the core (`hosting::of_exit`, `hosting::of_relay`), so the daemon makes no request for them. The table is as old as the pinned commit.

#### 5.3.3 Settings push and periodic work
**Settings push**, at the start and after each `login`, `logout`, `createAccount` and `deleteAccount`, **also after an error**: the core resets its settings at an account change, and it can change the account and then report a failed disk write (CI-4, OP-12). The order: padding, small MTU, block lists, SNI, key age, and always last `set_tunnel_target_state(Some(args), Some(on))`.
At the start, the exit in `args` is the one that the core stored: `cs.borrow().config().tunnel_args.exit`. So after a crash, or at boot with the kill switch, the tunnel goes to the same place. If the core has no account after its start, the daemon calls `config::delete_backups`: a config that the core or `check_core` moved away can hold the account number (CI-11). It also deletes `login-user` (AN-2).

**Periodic work** (CB-15). The account: at the start, after a login, each 12 h, at `refresh`, at the time `until`, one time when the core reports `accountExpired`, each 60 s while `newAccount` is true, and in step 4 of §6.7. If the service could not be reached, the daemon asks again at the next network change. The lists: after a login, at `refresh`, each 12 h. The core also asks for both lists by itself at each connect, if they are older than 60 s.

#### 5.3.4 A new account number
19 random digits and the Verhoeff check digit, as in `A/core/AccountNumber.kt`. `libc::getentropy` gives 8 bytes, and a value of 10^19 or more is drawn again, so that each number has the same chance (`AccountNumber::random`). The service makes the account at the first token request (BH-33). The referral code is the constant `REFERRAL_CODE` of `CoreController.kt` in the Ombra repo.
If the core is logged in but could not write its file, the reply is `saveFailed`, and the flow stays open (SE-16): the state shows the new account, the page with the number opens, and the user can write it down. The user of the account is then in memory, also if its file could not be written.

#### 5.3.5 How a config is applied
**`Bridge` implements `Os`:**
- `set_os_network_config` sends `{config, sender, reply}` to `Control` and waits for the reply. After `Err(())` with a network, the core tries again after 0, 1, 3, 7, 15, then 29 s. Without a network it waits for the next change (CI-12).
- `unset_os_network_config` returns `Ok` and does nothing. So the core cannot open the lock.
- `packets_for_os` writes to the device at once (§5.4). `packet_for_os` is the same with one packet.
- `forget_os_network_config` keeps the default. `Control` compares the config by itself.

The core sends a config at each connect try (CB-4, LS-14): first a placeholder, then the real config. **The placeholder is a config with the two addresses of `OsNetworkConfig::dummy`** (10.75.76.77 and the fc00 address). Its DNS server does not count: with a block list on, it is 100.64.0.n and not 10.64.0.99 (`network_config.rs:179-198`), so a comparison of the full config would miss it. `Machine::reconcile` has four cases (SM-1, CI-1):

| Case | When | Action |
|---|---|---|
| Keep | The config is equal, and the reader runs | Set the new sender |
| Hold | The config is the placeholder, or there is none, and a device exists | Set an empty sender. The device, the rules, the routes and the DNS service stay |
| DNS | Only the DNS servers are different, and the reader runs | Set the new sender. Delete the host routes that are not in the new list, add the new ones, publish the DNS service. No connection in the tunnel ends |
| Replace | All other cases | The steps below |

**Replace.** A new device opens before the old one closes (N13), so the routes always lead to a device of ours, also when the lock does not work:
1. Look at the anchor: if it is empty or if nobody knows, do the full lock first, because only this lock flushes (CK-1).
2. If the open device has one of the two addresses of the new config (its reader died, or only the MTU changed), load the rules without part U, end the reader and close it. Nobody knows if macOS permits one address on two devices. Without a lock, this rare case leaves the gap that is in §9.4 item 2.
3. Else empty the sender: the packets of the old device are dropped from now on.
4. Open the new device with MTU and addresses (`utun_open`). Load the rules with part U for it.
5. Move each route: delete the one of the old device and add ours (§5.5). Each route is absent only between two calls of the kernel.
6. Publish the DNS service. End the old reader and close the old device: the kernel removes its addresses and the routes that are left (MT-5).
7. Start the reader with the sender, always last.

- The daemon never changes an address of a live device. A static route keeps a pointer to the address that it got first, so new IPv4 connections would use the old source address (SM-1). [P4]
- **What is an error of Replace:** the device, a route, the reader, and in strict mode a load of the rules that failed, if no look shows an empty anchor (LO-1). In default mode an error of a load is only a fault of the lock. An error of the DNS service is `Fault::Dns` in both modes: the config counts as applied (N3).
- **After an error of Replace** the new device closes. If an old one exists, it stays open without a sender, and first its routes and rules are set again: the traffic waits (MT-26). If there is none, the rules are loaded without part U and the DNS service is withdrawn (L4, L10). The result is `Err`.
- After `Fault::Device` and with no device open, `Control` applies the placeholder at the next 5 s tick. As soon as a device is open, it ends the wait of the core one time with `retry_connect_now()`. If the real config fails again and again, the wait of the core stays, because each of its tries makes a tunnel at the API.
- When the reader ends, `Control` gets an event and does Replace with the config and the sender that it has (CI-3). A second end less than 5 s after such a Replace does nothing: the next tick repairs a tunnel without a device (§5.7.4), so a device that always fails gives about two new devices each 5 s and not a loop without an end. An old event, for a device that has a reader, does nothing.
- The core does not see a dead device and stays `Connected`. So `view` looks at the device too: without a running reader the phase is `connecting` with `problem = setupFailed`.

**Network generation.** `NetworkInterface.network_handle` is a counter. It goes up when the network changes on the same interface (CB-10). See §5.8. Since the core patch P74 the QUIC socket has the address of the interface. The core also asks the kernel for that address one time each second and moves to a new socket by itself if it changed, so a new address that gives no new generation stops the tunnel for 1 s at most.

#### 5.3.6 What is not possible at the pinned commit
The core is not edited in this repo (E8). Each row needs a change in the Ombra repo first, with a row in its `rust/UPSTREAM.md`.

| Row | Change | Until then |
|---|---|---|
| C1, EX-146 | **Done** (P61). Cargo feature `relay-pq`, off by default in the core and on in the daemon: `quicwg.rs` uses `rustls::crypto::aws_lc_rs::default_provider()`, else `ring`. A loopback test connects to a server that knows only `X25519MLKEM768` (UD-3) | T13 shows if the relays take it |
| EX-145 | Port upstream `51a4a42` (`mullvad_ephemeral_peer/`, `userspace_tcp*`, `switch_peer`) (UD-4) | No option in the app |
| EX-140 | A macOS list in `ICMP_ERRNOS`, `quicwg.rs:1141-1142` | Such an error in Speed mode gives a short reconnect |
| EX-201 | `obscuravpn-api` at `f7578b5` (60 s for the proof of work), with its new error kinds (UD-6) | `rateLimited` can show at account creation. A new try helps |
| C2 | In the core (P62), but **off**. Cargo feature `connected-udp`: a connected QUIC socket with the protections of §11.2 | The ping during an upload must not get worse (PF-32) |

### 5.4 utun (`sys/utun.rs`, `bridge.rs`)
**Open** (MT-1), in this order:
1. `socket(AF_SYSTEM=32, SOCK_DGRAM=2, SYSPROTO_CONTROL=2)`, then `FD_CLOEXEC` and `O_NONBLOCK`.
2. `ioctl(CTLIOCGINFO=0xc0644e03)` with `"com.apple.net.utun_control"`.
3. `connect` with unit 0. The kernel gives a free number.
4. `getsockopt(SYSPROTO_CONTROL, UTUN_OPT_IFNAME=2)` gives the name. Never assume a number.
5. `setsockopt(SYSPROTO_CONTROL, UTUN_OPT_MAX_PENDING_PACKETS=16, 64)`. This is after `connect`, because the bind sets it to 1 (PF-13). The reader changes the value while the tunnel is full (PF-34). [P1]

**Configure** on two helper sockets (`AF_INET`, `AF_INET6`, datagram), one time for each device:

| Call | Number | Content |
|---|---|---|
| `SIOCSIFMTU` | `0x80206934` | MTU of the config |
| `SIOCAIFADDR` | `0x8040691a` | IPv4, destination = own address, mask /32 |
| `SIOCAIFADDR_IN6` | `0x8080691a` | IPv6 with the prefix of the config, flag `IN6_IFF_NODAD`, both lifetimes `0xffffffff` |

**Reader.** One tokio task with `AsyncFd`. It is the logic of `android/tunnel.rs` in the core (P4, P24):
- One batch has 100 reads at most, as many as the `PacketBuffer` of the core holds. It ends sooner if the device is empty. The limit counts reads and not packets, so that a flood of foreign packets cannot hold the one worker. Each read includes the 4-byte header.
- Take the slice from byte 4. Drop the packet if its source is not the tunnel address: `keep(packet, v4, v6)` reads bytes 12 to 16 for IPv4 and 8 to 24 for IPv6. A short packet or another version is dropped.
- Before each batch, ask `QuicWgConnPacketSender::room`. While the send queue of the tunnel holds 4 ms of data (at least 4 and at most 145 full-size packets), do not read, and look again each millisecond, with the sender of that time. After 8 looks in a row without room the wait is 4 ms, until the first room: a tunnel can have no room for seconds (a dead path, no network, an uplink below about 1.3 Mbit/s), and 1000 wakeups each second would only use energy. A batch ends when it fills the room. The packets then wait in the queue of the interface (FQ-CoDel of macOS), where each flow has its own queue, a quiet flow goes first, and TCP slows down with no lost packet. Handshakes, keepalives and liveness probes go directly to the core and never wait here (core patches P60 and P63).
- A batch can take all the room with the last packet. Then the reader did not see an empty socket. Before the first 4 ms wait it checks once with `recv(MSG_PEEK)` for one byte. Only `WouldBlock` clears the read event and stops the timer until a new event. A packet stays in the socket. On any other result the 4 ms waits continue.
- Give the batch to `QuicWgConnPacketSender::send` one time. If the device is not empty then, yield.
- The kernel has a queue for each flow only in front of the socket of the device. In the socket all packets are one line, so a ping waits there behind the packets of an upload: 64 full-size packets are 66 ms at 10 Mbit/s. So the reader sets the limit of that line with `set_pending` (PF-34). While the tunnel has room, the line is empty, and the limit is 64, which gives the reader the most packets for each wakeup. While the tunnel is full, the limit is the number of packets that the tunnel takes in 2 ms, at least 1 and at most 64: 2 at 10 Mbit/s, and 64 from about 330 Mbit/s. The reader counts its packets in periods of 100 to 200 ms. A period is "full" if a look found no room or a batch took all the room. After a longer time without an end, a new period starts and the limit stays. A device that refuses a value keeps its last one: the log gets one line, and the reader does not ask again.
- The sender is behind a mutex, which the reader takes two times for each batch: for the room and for the send. The two addresses are values of the reader, because a live device never changes them (§5.3.5).
- The MTU of the device is the one of the config: 1280, or up to 1420 in Speed mode.
- `EAGAIN`, `EINTR` and `ENOBUFS` do not end the reader. After the last two it gives its batch and yields, and then reads again. Each other error and a read of 0 bytes end it and send `ReaderEnded` to `Control`.

**Writer.** `writev([family, packet])` in the calling thread. The family is `00 00 00 02` or `00 00 00 1e`, from the first 4 bits of the packet. An error drops only its packet. There is no writer thread and no queue in version 1 (PF-16). [owner T11]

The log gets one line for the first write error of a device, and one line with both counts of dropped packets when the device closes.

The kernel removes the device, its addresses and its routes when the descriptor closes or the process ends (MT-5). [P4, P6]

### 5.5 Routes (`sys/route.rs`)
- Messages on `socket(PF_ROUTE, SOCK_RAW, 0)`: a header of 92 bytes and four addresses (destination, gateway as `sockaddr_dl` with the utun index, netmask, interface). 164 bytes for IPv4, 188 bytes for IPv6 (MT-10).
- Flags `RTF_UP | RTF_STATIC | RTF_CLONING` for a `/1`, and `RTF_UP | RTF_STATIC | RTF_HOST` for the host route of a DNS server. Addresses `RTA_DST | RTA_GATEWAY | RTA_NETMASK | RTA_IFP`. Without `RTF_HOST`, a `/32` of a hostile DHCP server and ours are two different routes: there is no `EEXIST`, and the hostile route wins (from the source of macOS 26). [P4]
- Routes to `utunN`: `0.0.0.0/1`, `128.0.0.0/1`, `::/1`, `8000::/1`, and one host route for each DNS server.
- **`EEXIST` is not success.** A hostile DHCP server can send the same prefix for `en0` (LK-11). After `EEXIST`, ask with `RTM_GET`. If the owner is not our utun, delete that route and add ours. After three rounds of such repairs in 60 s, stop to repair for 60 s and write a log line. A round is one check, also if it repairs all four `/1` routes (L3). A Replace moves the routes of the old device in the same way, and it does not count. A working lock blocks the traffic in all cases.
- A change of only the DNS servers deletes our own host routes that are not in the new list (§5.3.5). These are the only three uses of a delete.
- **The repair is for the function, not for security.** A network can send routes with a longer prefix than `/1` for single destinations, and they win (MT-12). Only the lock stops this traffic (SE-5).
- The daemon never changes the default route (MT-8). `configd` moves it when our DNS service becomes primary, and puts it back later. [P5]
- There is no host route to the relay. The core binds its sockets with `IP_BOUND_IF`, and other programs that contact the relay address stay in the tunnel (MT-11).
- `owner(to)` sends `RTM_GET`. It needs no root and sends no packet. `Machine::check` asks for each of the four `/1` routes by its exact netmask, and for the address of each DNS server (L2). If one answer is not our utun, it adds all routes again. If this fails, the next 5 s look tries again (LG-V1).

A program can bind to `en0` and go around these routes (MT-12), as in the official app. Only the lock stops it.

### 5.6 DNS (`sys/dns.rs`)
One SystemConfiguration service in one session with `kSCDynamicStoreUseSessionKeys`. `configd` removes the keys when the session ends (MT-13). Each session of the daemon has this option, also one that only reads, so nobody can forget it (AB-2).
The service ID is the constant `6F6D6272-616D-4163-8A6E-6F6D62726164`. The daemon never changes a key of another service.

| Key | Content |
|---|---|
| `State:/Network/Service/<ID>/IPv4` | `Addresses` [v4], `InterfaceName` utunN, `Router` v4, `OverridePrimary` 1. No `SubnetMasks`: a mask makes `configd` add a gateway route |
| `State:/Network/Service/<ID>/IPv6` | `Addresses` [v6], `PrefixLength` [from the config], `InterfaceName` utunN, `Router` v6, `OverridePrimary` 1 |
| `State:/Network/Service/<ID>/DNS` | `ServerAddresses` [servers], `SupplementalMatchDomains` [""], `ConfirmedServiceID` <ID>, `InterfaceName` utunN |

**The three DNS modes** (setting `dns.mode`). `control::tun_config` puts the servers into `TunConfig`:

| Mode | Servers | Block lists |
|---|---|---|
| `obscura` (default) | those of the core: the servers of the API, or 100.64.0.n when a block list is on and the exit is run by Mullvad | sent to the core |
| `custom` | the list of the user, 1 to 8 public addresses (N4). Each one gets a host route into the tunnel. An IPv4-mapped address becomes its IPv4 address | off, the stored values stay |
| `system` | none. The daemon writes only the first two keys. So this service gives no DNS server for all names, and an installed DNS profile can answer. Its queries go through the tunnel, except to a server in a local range, which part L of the rules lets pass. Without a profile, names do not resolve while the lock works (EX-135), and without the lock the resolver of the network can answer | off, the stored values stay |

- The dictionaries are XML text that `dns_xml()` makes from typed addresses. `CFPropertyListCreateWithData` reads it.
- `ConfirmedServiceID` is a private key name. With it, `configd` binds the queries to the utun. [P5]
- `dns_intact()` compares the keys, also that the third one is absent in the mode `system`. It runs at each store notification, also an empty one, at wake, and at the 60 s check. A missing key is published again (MT-43).
- **The keys are no proof that macOS uses them.** So `Control` also looks at `State:/Network/Global/IPv4`: 5 s after a publish, `PrimaryService` must be our ID (`monitor::is_ours`). If it is not, or if a publish failed, the problem is `dnsFailed`, or `otherVpn` if another tunnel is primary. The daemon publishes again at each 5 s tick until our service is primary. The tunnel stays (N3). This look needs a network, and it does not run in the mode `system`.
- **DNS without a proven lock** (SE-3). The resolver of the network is usually on the local network, so its queries do not enter the `/1` routes. With `dnsFailed`, or in the mode `system`, and a `lock` that is not `ok`, the network can read each name. The state has both values, and the app says it at once (UI 3.2, 4.4).
- There is no local resolver. The core does not need DNS to connect: it has a cached API address (MT-17, LS-23).
- If old answers stay in the cache of `mDNSResponder` after a connect: `SIGHUP` to it ends them (LK-15). [P5] The profile of §9.3 denies this signal, and only `(allow signal)` without a filter permits it [checked]. Such a rule lets an attacker in the daemon stop each process, so add it only if T6 shows the need.

### 5.7 pf (`sys/pf.rs`)
#### 5.7.1 How rules are loaded: `/sbin/pfctl`
The daemon starts `/sbin/pfctl` with an absolute path, an empty environment, three pipes, and the rule text on stdin. It uses `fork` and `execve`, because the profile denies `posix_spawn` (§9.3). Limit: 5 s, then `SIGKILL`, then at most 1 s more. All runs of one call of `Machine` have 10 s together, and each run has at least 500 ms (LO-6). A child that does not end is an error in the log, not a longer wait (PI-5). Three pipes, because `/dev/null` is not open in the profile.

Reasons:
1. `net/pfvar.h` is not in the SDK. Hand-written structs have no check. A wrong field can give a kill switch that loads and does nothing. An ABI change of macOS already broke the `pf` code of Mullvad one time (MT-20).
2. Apple ships `pfctl` and the kernel together, so they always agree.
3. The rule text is the review object. `pfctl -n` checks it in a unit test, without root [checked].
4. One call replaces the full anchor in one transaction.

Costs, compared with ioctls:
1. The sandbox permits one child program, and `pfctl` **inherits the profile**. `pfctl` without a sandbox would be a way to read files: `pfctl -vnf <file>` prints each line `name = value` of any file (PI-1). In the profile it reads only `/dev/pf`, `pf.conf`, `pf.os`, `pf.anchors` and `/etc/protocols`. Without the last file, `pfctl` does not know `udp` and refuses the rules [checked]. As root: [P8]
2. An attacker inside the daemon can open the firewall through `pfctl`. With `/dev/pf` ioctls this is the same.
3. About 4 ms for each call (estimate). The calls: lock, device change, a switch of the local network or of strict mode, the 60 s check (one more run for `-s nat`), two at each 5 s look (§5.7.5), and one more there until the first answer came through the tunnel (§5.7.6).

What ioctls would cost: 500 or more lines (LS-25), a private ABI, and a manual check at each macOS version.

#### 5.7.2 The anchor: `com.apple/000.ombra`
- `/etc/pf.conf` has `anchor "com.apple/*"`. The kernel runs the children in name order, and `quick` ends the evaluation. So our rules run first (MT-19).
- An own anchor call in the main ruleset is not safe: `com.apple.pfctl` loads `/etc/pf.conf` at each boot and removes it without an error.
- The name must not start with `com.apple/250.ApplicationFirewall`, `com.apple/200.AirDrop` or `com.apple.internet-sharing`. For those names the kernel does not turn off user-space networking (MT-18).
- We use a name space of Apple. This is not clean, but it is the most robust choice. [P2, P3]

#### 5.7.3 The rule set
`pf::rules(&RuleSet) -> String` makes this text. `RuleSet` has only typed values: the utun name (`utun` and digits), two addresses, one bool, and the names of other `utun` devices.
`utun9`, `utun3` and the two addresses are examples. Part U is present only when our utun exists. The parts O and L are present only in default mode: O when there are other `utun` devices, L when the setting `lan` is on.
The text below is `fixtures/pf/default.conf`, letter by letter. A test compares the output of `pf::rules` with this file and with its four other forms (§13.1), and each form passes `pfctl -o none -nf -` with exit 0 [checked]. `-o none` is necessary: the optimizer moves rules.

```pf
# Put fragments together, in both directions: the group test does not see fragments.
scrub all fragment reassemble
# Loopback is always open.
pass quick on lo0 all no state
# --- U: only when the utun exists ---
# No packet from another interface to the tunnel addresses (CVE-2019-14899).
block drop in quick on ! utun9 inet from any to 10.75.76.77
block drop in quick on ! utun9 inet6 from any to fc00:bbbb:bbbb:bb01::c:4c4d
# A socket of the daemon never enters its own tunnel (MT-41).
block return out quick on utun9 proto { udp tcp } group 28514 label "ombra-loop"
# Apps use the tunnel, only with the tunnel address. if-bound: the state is not valid on en0.
# max: two times 4500 leave room for the daemon in the table of 10000 states.
pass out quick on utun9 inet from 10.75.76.77 to any keep state (max 4500, if-bound, udp.multiple 300) label "ombra-tun"
pass out quick on utun9 inet6 from fc00:bbbb:bbbb:bb01::c:4c4d to any keep state (max 4500, if-bound, udp.multiple 300)
# Another source address belongs to a flow from before the lock. A reset makes the app connect again.
block return out quick on utun9 all label "ombra-src"
# The exit cannot start a flow to this Mac.
block drop in quick on utun9 all label "ombra-tun-in"
# --- end of U ---
# Only the self-test sends to these documentation addresses. So each counter is exact for its family.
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
# --- O: only in default mode, the other tunnel devices at this moment ---
pass quick on { utun3 } all no state
# --- end of O ---
# --- L: only in default mode with local network access ---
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
# All other traffic. A reset out, so that apps fail fast. No answer in.
block return out quick all label "ombra-out"
block drop in quick all label "ombra-in"
```

Why it has this form:
- The utun rules name the source address (F12). The reader filter is the second layer, and the only one without a lock.
- The DHCP rules have `user 0`. A normal user process can bind `0.0.0.0:99` on this Mac [checked], so without it each program could send data out from port 68 (LK-9). [owner T18]
- Each user and each group is a number. For a name, `pfctl` asks the directory service, and without an answer it loads no rule at all (LG-5, IN-7).
- `udp.multiple 300` on the utun: 60 s is shorter than the 2 minutes that RFC 4787 asks (MT-42).
- `max 4500`: a file-sharing program cannot fill the table and stop the reconnect (LK-14). `pfctl` also makes the state times shorter from 2700 states on.
- **Part O names each device**, because nobody knows if the kernel of macOS matches a group of interfaces (O-14). `System::other_tunnels()` gives each `utun` except ours, 32 at most. macOS itself has some. At each store notification `Control` calls `Machine::check_others`, which loads the rules again without a flush if this list is another one. The 60 s check does the same, because no notification is certain to come (LO-12). A new device of another program is blocked for this short time. Their own encrypted packets are normal traffic and go through our tunnel (EX-178).
- **The parts O and L keep no state** (N1). So a switch to strict mode or `lan` off works at once and needs no flush. This replaces the flush of LK-6.
- **Part L is open in both directions**, as in the official app: each device of the network can also reach the services of this Mac. The text of the switch says it (SE-14).
- **The IGMP rule is the first one of part L.** A report has an IP option, and `pf` drops it if an address rule without `allow-opts` matches first (LO-7).
- Known limit: a local device that has only a public IPv6 address is blocked. Apps fall back to IPv4, because the reset comes at once. [owner T9]

The LAN ranges must stay equal to `LAN_V4` and `LAN_V6` of the core module `local_network`. A unit test compares them (CB-7).

#### 5.7.4 Lock, reload, unlock
`Machine::lock(strict, lan)`. While the wish is on, **an error in one step does not skip the later steps** (LK-3):

1. `pfctl -o none -a com.apple/000.ombra -f -` with the rules. If no flush is planned, first look if the anchor is empty: then another program emptied it, and step 3 flushes (LG-4).
2. Enable: `pfctl -E`, parse the line `Token : <digits>`, keep the token in memory. Then release the token from before with `pfctl -X`, but only if its number is different: after `pfctl -d` of another program the kernel can give the same number again (LG-2). An error of `-X` is ignored.
3. `pfctl -F states`, at **each** lock that starts from the phase `off`, and at the first lock of the process. A rule change does not end old states (MT-23), and rules of other programs can make states while the lock is open. The flush stays planned until it worked behind closed rules: the load and the flush had no error, and the enable had none or the self-test is `ok`. A fault of a later step does not repeat it, because each flush cuts the flows in the tunnel (LG-3). After the second failed load in a row, the flush waits for a load that works: in front of an open anchor it only cuts the states of other programs (LO-11).
4. Read `pfctl -s rules`. The first filter rule must be `anchor "com.apple/*" all`, and before it the line `scrub-anchor "com.apple/*" all fragment reassemble` with no `no scrub` in front of it (LG-9). If not, run `pfctl -f /etc/pf.conf` one time and read again. After a look that was wrong or failed, do `pfctl -F states` one time, as soon as the ruleset is good. Then read `pfctl -s nat`. A line with `nat pass`, `rdr pass` or `binat pass` that is not `on lo0` goes around our rules and is a fault of the lock. `/etc/pf.conf` is not loaded again for it. When the rule is gone, the states are flushed one time (LO-10). [P2]
5. Wait up to 1 s until `net.filter_state` has `pf` and `net.link.generic.system.enable_netagent` is 0 (MT-18). After a fault of an earlier step, only look one time.
6. Self-test (§5.7.5), then the test of the own packets (§5.7.6).

A full lock forgets a good test result and keeps a bad one, so there is no `ok` without a test since the last lock. An error in one of the steps 1 to 5, or a failed self-test, gives `lock = broken`. What follows is in §4.4.1. `Control` runs the retries, so neither the start-up nor a connect waits for them. At a boot, `com.apple.pfctl` can load `/etc/pf.conf` at the same moment, so a short error is normal.

Replace of the device does only step 1, one time (§5.3.5), and no flush. One exception: the anchor is empty, or nobody knows. A change of `strict` or `lan` is a full lock without a planned flush (SC-1).

`Machine::unlock` runs all its steps, also after an error (OR-12): empty the sender, withdraw DNS, close the utun, `pfctl -a com.apple/000.ombra -F all`, `pfctl -X <token>`. The daemon never runs `pfctl -d`, because this deletes the tokens of other programs. Then it reads `pfctl -a com.apple/000.ombra -s rules`. An empty anchor is success, whatever the token call returned. If rules are left, it tries one more time. If they stay: `problem = unlockFailed`, and if the wish is deleted, the daemon replies and ends. The next start empties the anchor before the sandbox. If the start already failed to do this, the daemon does not end (LO-3).

There is no token file. After a daemon crash one token stays until the next restart of the Mac. This only keeps `pf` on, without Ombra rules after an unlock (MT-23, SM-4).

#### 5.7.5 Checks and self-test
**Each 5 s while the wish is on:** read the two sysctls of step 5 and `net.necp.nexus_flow_count`, then do the self-test for IPv4. A wrong value of the first two sysctls or a failed test starts `lock` at once. A count above 0 gives `oldFlows = true` (§6.11). The sysctls start no process, but they are not sufficient: the word `pf` in `net.filter_state` stays while `pf` is off (LG-1). IPv4 is sufficient, because `pf` is on or off for both families, and `choose` takes no network without IPv4. The look repairs routes and DNS only if the last repair failed (LG-V1).
**At the start of `Control`, 5 s after it, after a wake, after a network change, for a fast repair of the lock, and each 60 s:** steps 2, 4, 5 and 6 of the lock, a look for other tunnel devices (part O, LO-12), and the checks of routes and DNS.

The self-test sends one real packet for each family:
1. Read the counter of the label (`pfctl -a com.apple/000.ombra -s labels`): `ombra-test4` for IPv4, `ombra-test6` for IPv6.
2. Open a TCP socket, set `IP_BOUND_IF` to the physical interface, connect to `192.0.2.1:9`, wait up to 200 ms. If the interface has a global IPv6 address, do the same with `2001:db8::1`.
3. Read the counter again. It must be higher, for each family by itself. Then the result is `ok`, whatever the connect returned.
4. The counter is the same. If there is no interface, or the error is `ENETUNREACH`, `EHOSTUNREACH`, `EADDRNOTAVAIL` or `ENXIO`, there is no result: the last result stays, and the log has a line. Each other case is `broken`, also a list of counters that cannot be read.

`lock` in the state (L1): `broken` if a step of the lock or the last test of one family failed, or if §5.7.6 removed the rules. Else `ok` if one family is `ok`. Else `off`. While the Mac is online and wants the VPN, `off` for 60 s counts as `broken`, with its own log line and without a new lock: a test that never gives a result proves nothing (SE-11). A network change resets both results and the 60 s. IPv6 on an interface without a global IPv6 address does not count, and its old result goes away.

- The counters belong to rules that only this packet matches (LK-7, SM-7, PL-14). All rules load in one transaction, so these rules are present only with all others.
- `Control` calls `Machine::set_interface` and then `check` only if the interface of the core (name, index, generation of §5.8) is another one than before. Else each store notification would set `lock` to `off`. A signature that comes some 100 ms after the address is the same network: the results of the lock stay, and about 10 runs of `pfctl` do not start a second time.
- For IPv6, an error of the look at the addresses is `broken` and not "no address": a test that cannot run must not go away without a word (LO-13).
- An `ECONNREFUSED` without a higher counter is no proof: a router on the way can also send a reset (LG-1).
- A sysctl that is absent after a macOS update does not give `broken`: the packet test decides. But then `oldFlows` is true, because user-space networking is not known (OR-10).
- An application firewall that holds the test packet also gives `broken`. The README names this cause.
- Limit: this test uses a BSD socket. It cannot see user-space flows that were open before the lock (MT-24, MT-39).

#### 5.7.6 A lock that stops the VPN itself
Two assumptions of the rules have no proof on macOS 27: the match by group (O-2), and the states of the tunnel device. If one is wrong, the lock is closed, its self-test is `ok`, and the VPN can never work. So the daemon tests both. **For these two, only a counter of `pf` is a proof.** A tunnel without answers is none: a dead relay, a weak network and a hostile Wi-Fi look the same, and a hostile Wi-Fi could remove the lock in this way (SE-1).

1. **Own packets.** `probe_own` sends one UDP packet from a socket of the daemon, bound to the physical interface, not connected, to `192.0.2.1` port 9. This is the same kind of socket as the QUIC socket of the core: since the core patch P74 both have the local address that the kernel selects on the interface, or none if the kernel tells none (§16.9). The counter of `ombra-own` must go up. If it does not, `pf` does not know the daemon by its group. The packet leaves the Mac in no case while the rules are loaded: the last rule blocks it. The result follows the points 3 and 4 of §5.7.5, and it is a failure only after three packets, because a single lookup of the kernel can fail (MT-21). It needs an IPv4 self-test that passed, and after three packets that were not counted this test must pass again: so `pf` that is off, or counters that nobody can read, are no proof. It runs in step 6 of each lock and in the 60 s check.
2. **Answers in the tunnel.** While the core says "connected", each 5 s tick reads two counters, which start at 0 with each load of the rules: the packets in of `ombra-tun` (accepted answers) and the packets in of `ombra-tun-in` (blocked packets that came out of the tunnel). The fault: 20 or more blocked packets, 20 or more packets out of `ombra-tun`, and no accepted answer. So packets did arrive, and `pf` refused each one. After the first accepted answer the daemon does not look again for this device. If nothing arrives, nothing happens.
3. **No proof at all** (default mode, LO-5). The self-test for IPv4 is broken for 3.8 s, the core has no tunnel in this time, a device is open, and the anchor is not certainly empty. This counts as a failed test. No network can cause it: a packet without a route gives no result.
4. **Loads that fail** (default mode, LO-2). If no load works for 3.8 s, a device is open, and it is not certain that the anchor has part U of this device (name and both addresses), the rules go away, and each tick tries the lock again. Rules that have this device stay: they only miss the device of another program, or have an old value of `lan`. If the rules cannot be removed and can be in the anchor, the daemon writes `open-start` and ends, one time in each boot (LO-3).

The 3.8 s are the time of the five fast repairs (§4.4.1).

If test 1, 2 or 3 fails:
- **Default mode:** `pf_clear` removes the rules and releases the token, `lock = broken`, and the tunnel goes on with routes only. The full lock comes back at the next `connect`, at each network change, at each new device, and else 1, 5 and 30 minutes after the last removal each. If the test fails again, the rules go away again. After the third try only an event starts the next one, because each try with rules that stop the VPN costs some seconds without internet.
- **Strict mode:** the rules stay, and `blocked` is true. The phase is `connecting` with `problem = lockFailed`, also if the core is connected, because nothing works. At a `connect` that fails test 1, the reply is `lockFailed`. The app offers "Open Settings" (UI 4.4).

An exit could send 20 packets that nobody asked for before it answers one time. Then this Mac has the protection of the official default until the next try. §9.1 says so. A filter for such packets would need a table of open flows in the data path, and the exit gains nothing without a second attacker on the local network.

### 5.8 Network and power monitor (`sys/monitor.rs`, `sys/power.rs`)
- One `SCDynamicStore` with `SCDynamicStoreSetDispatchQueue` watches `State:/Network/Service/[^/]+/IPv4`, `State:/Network/Global/IPv4`, `Setup:/Network/Global/IPv4`, our three DNS keys, and `State:/Network/Interface`, whose list changes when a `utun` comes or goes. Debounce: 100 ms after the first key. macOS stores the keys of one change some milliseconds apart (65 ms in one wake), and the tunnel moves only after the debounce.
- `choose(snapshot) -> Option<Phys>` uses only the snapshot and the index of the interface at this moment. It takes the first service of `ServiceOrder` that has `Addresses`, `Router` and an interface that does not start with `utun`, `ipsec` or `ppp`. It never uses `PrimaryInterface`: after the connect this is our utun (MT-28). `online` in the state means that `choose` gives a result. So PPPoE and a network with only IPv6 count as offline: the relay sockets are IPv4, and a `ppp` device can be another VPN. The text names IPv4 (XP-20).
- `Phys` is the name, the index from `if_nametoindex`, and a key: service ID, first address, router, `NetworkSignature`.
- Generation: a counter. It goes up when the key is different from the last key that was not empty. A signature that comes after the address does not count: else one change moves the tunnel two times and tests the lock two times (§5.7.5). The value goes to `network_handle`, `mtu_hint` is `None`. No service gives `None` at once: the core itself waits 5 s before it gives up the tunnel (EX-175).
- `other_vpn(snapshot) -> bool`: in `State:/Network/Global/IPv4`, `PrimaryInterface` is a tunnel interface, and `PrimaryService` is not the ID of our DNS service (§5.6). The name of our device does not count: after our disconnect another VPN can get the same number (L7).
- `is_ours(snapshot) -> bool`: `PrimaryService` is our ID.
- Power: `IORegisterForSystemPower` with `IONotificationPortSetDispatchQueue`. For `kIOMessageCanSystemSleep` and `kIOMessageSystemWillSleep` the callback calls `IOAllowPowerChange` at once. `kIOMessageSystemHasPoweredOn` (`0xe0000300`) sends `Event::Wake`. [owner T7]

`control::look` makes the plain values of `Look` from a snapshot in the callback, so that a test of `Control` needs no store. `Event::Network` also comes with the same value: each one is the reason to look at our DNS keys and at the other tunnels.
The network key holds addresses. It never goes to the log or to the app.

### 5.9 State folder and settings (`files.rs`)
`/Library/Application Support/Ombra/`, `root:wheel`, mode 0700. Each file has mode 0600.

| File | Content | Written by |
|---|---|---|
| `wanted` | One line: the boot session UUID (`kern.bootsessionuuid`), or `always` with the kill switch on | `connect`, `disconnect`, `logout`, `set`, the start (the right line), `--cleanup`, `postinstall` |
| `settings.json` | The settings of §7.4.4 with their defaults | commands `set`, `pin`, `logout`, and `postinstall` (§6.1) |
| `starts` | One line: boot session UUID (or `unknown`, if the boot ID cannot be read) and a count. A damaged line or a wrong file with this name counts as 0 and is replaced (IN-V1). Deleted after 60 s of run time, at "Try again", before an end for rules that are left (§5.7.4, §5.7.6), by `--cleanup` and by `postinstall` | start |
| `open-start` | One line: boot session UUID. In this boot, a start in default mode loads no rules before the sandbox. A damaged line or another boot is no mark | before an end of §5.7.6 point 4 |
| `ombrad.lock` | Empty. The daemon holds a record lock on it | start |
| `login-user` | One line: the user ID of the macOS user who logged in to the account (N14). Absent or damaged: nobody | commands `login`, `createAccount`, `logout`, `deleteAccount`. Deleted at a start without an account and before each login (AN-2) |
| `ombrad.log` | Log, at most 512 KiB | log |
| `detailed.log` | Only with "Keep detailed logs": at most 2 MiB (§5.11) | log |
| `ombrad.new` | The new file of a write. It is there only during the write, or after a crash in it. The next write deletes it | each write |
| `core/config.json` | Account number, token, WireGuard key, pins, last places, cached lists | the core |
| `core/config-backup-*.json`, temporary files | A damaged or half-written config, with the same secrets. The core deletes temporary files at its start, the daemon deletes backups (§5.3.3) | the core, and `check_core` for `config-backup-refused.json` |

**The wish at a start** (N7):

| `wanted` | Wish |
|---|---|
| Absent | off |
| The UUID of this boot | on |
| A UUID of another boot | off, and the file is deleted: the Mac was restarted |
| `always` | on |
| Empty, damaged, a link, or not readable | on, because nobody knows. The daemon then writes the right line |
| Any line, and the boot ID cannot be read | on. `connect` then writes `always`, and the log has a line (SE-15) |

- `wanted` is not a JSON field, so that a damaged settings file cannot change the wish and `--cleanup` needs no parser. To delete it also works on a full disk [checked].
- `set {"killSwitch":…}` writes `wanted` again if the wish is on. **The order:** to turn the switch on, first `wanted`, then `settings.json`. To turn it off, the other order. So a stop between the two writes always leaves `always`, the closed side. At a start with `always` and the switch off, the daemon writes the UUID of this boot, so the difference lasts one restart at most.
- **`settings.json`.** The daemon reads each field by itself and checks its value again. An absent file or field gives the default, so that a new version reads the file of an old one. An unknown field is ignored in the file (but refused in a command). Inside `entry`, `hosting` or `dns`, an unknown field makes this one field bad. A bad field gives its default and a log line with its name, and all others stay. So a bad `hosting` is no rule. **Exception (N18):** if the text is no JSON, or `strict` or `lan` has a bad value, `strict` is on and `lan` is off. The user then sees the switch on. If the text is no JSON or `killSwitch` has a bad value, the kill switch is off only if `wanted` has the UUID of a boot. In each other case it is on, also without a `wanted`. The wish does not change (code-pre-sandbox PS-9). The limit is 16 KiB.
- **What a log out resets** (EX-125): `entry`, `transport`, `padding`, `smallMtu`, `speedMtu`, `dns`, `sniHost`, `keyAge`, `pinnedRelays`, `killSwitch`, `connectAtLaunch`, `detailedLog` (its file is deleted), and `login-user`. The core resets the pins, the last places and its lists. **Kept:** `strict`, `lan` and `hosting`, because a log out must not weaken a protection. (Android keeps the hosting rules too. After the reset of `entry` and of the exit, each rule still has its route.)
- **Safe open.** Each file is opened relative to the descriptor of the folder with `openat`, `O_NOFOLLOW` and `O_CLOEXEC`. A temporary file also gets `O_EXCL`. After the open, `fstat` must show a normal file, owner root, one link. Else it is an error, and the target is not touched. A wrong `ombrad.lock`, `ombrad.log` or `detailed.log` loses its name, and the daemon opens it one more time. A folder with such a name stays an error (code-pre-sandbox PS-3). Reason: code in the sandbox could put a link in the folder, and the next start or `--cleanup` opens files outside the sandbox (PI-6). The profile also permits only normal files in the folder (IN-3).
- The daemon makes the folder `core` before the sandbox. `check_core` opens `core/config.json` in the same way before the core reads it. The limit is 16 MiB, and an absent file is good (IN-V2). A file of a wrong size, owner or kind gets the name `config-backup-refused.json` with one log line, and the core starts without an account (code-pre-sandbox PS-3). An absent folder is an error: only a new start can make it (code-pre-sandbox PS-8).
- Write: a new file in the same folder, `fsync`, `rename`, `fsync` of the folder. After an error the new file can be there and not be safe on the disk. So `Control` then writes the old settings, or deletes the wish, again. The `fsync` is `F_FULLFSYNC`, which also empties the cache of the drive. One exception: a change of `wanted` whose old and new line both end with the boot (a boot ID, or no file) uses `F_BARRIERFSYNC`, which only keeps the order "content before name". A power failure ends the boot and with it such a wish, and a crash of the daemon loses no write. The main thread waits for this write in each Connect and each Disconnect: about 1.7 ms in place of 7.8 ms for a Connect, and 0.9 ms in place of 3.5 ms for a Disconnect (medians of 30 calls, debug build, this Mac, estimates). A line that is on after a restart (`always`, a damaged line, a line that cannot be read) keeps the full flush in both directions, and so does each other file. If the call fails, the full flush runs.
- The lock never depends on a write. A write error of the log or of `starts` is only a warning (OR-19). `connect` on a full disk replies `saveFailed` and changes nothing.
- Each time the daemon opens the folder and the attribute `com.apple.metadata:com_apple_backup_excludeItem` is absent, it sets it with `fsetxattr`. The value is a fixed property list of 61 bytes with the string `com.apple.backupd` [checked]. So the exclusion comes back after a restore (OR-17). This works only before the sandbox (L6).

### 5.10 Secrets
- The core writes the only secret file. The daemon never copies a secret into its own files.
- The number is in the memory of the daemon while a login exists. There is no `zeroize`: the core keeps the number as plain text in its config (SM-17, CI-18). The protections are the hardened runtime, no core dumps and the 0700 folder. `Core` 0 in the plist stops only a core file: after a crash, macOS still writes a report (`.ips`) with the registers and the stacks of each thread to `/Library/Logs/DiagnosticReports`, and sends it to Apple if "Share Mac Analytics" is on (§9.4). No test shows if a part of the number can be in such a report.
- **The one way out of the number is the reply to `accountNumber`** (E6). Its type `AccountNumber` has no `Display`, its `Debug` text is hidden, and only this one reply can serialize it. No state, push or log line can hold it: `Status` of the core contains it, so `Status` never leaves `engine.rs`, and `view` builds the IPC state field by field (OP-22). The daemon cannot check Touch ID; the app does it (§8.9).
- It gives this reply only to the user who logged in (N14, §7.3). A change of the user during a login does not change the owner: it is the user of the command (AN-5). Touch ID proves only the user at the screen, and each user of the Mac can open the app.
- `logout` calls the core logout. It deletes the number, the token and the key from memory and from disk (`change_sync`), and the core deletes its backups. If the disk write fails, the reply is `saveFailed`, the number is still on the disk, and Log out can be used again: a second call writes the file again (CI-4). The core has no account in memory then, so the app shows it on the page Log In, with "Log out". After a new start of the daemon the account is back and belongs to nobody, because each log out deletes `login-user`. Each user can log out again (AN-3).
- After an uninstall without `--zap` the folder stays, so that a new install finds the login. The README, the `caveats` and `install.zsh --uninstall` say it (PI-16).

### 5.11 Logging (`log.rs`)
One own `tracing::Subscriber`. It writes to `ombrad.log`. Not to the unified log: each administrator can read that log.

- Events of the daemon: time, level, fixed text, and fields. A field shows a number or a bool. A text shows only in a field of the list `WORDS`: `code`, `field`, `label`, `lock`, `phase`, `problem`, `reason`, `step`, `text`, `version`. Each other text shows as "(hidden)". Only `pf.rs` can use the field `text` (AN-7). A test reads the source for both rules.
- Events of the core and its crates: only WARN and ERROR, and only the level, the target and the `message_id`. No other field and no message text, because they can hold addresses. The `message_id` is a unique string in the core source. An event without one gives `metadata.name()`, which has the source file and line.
- Never logged: account number, token, keys, IP addresses, network names, interface signature, exit, relay or city, DNS names and servers, SNI host, packet data, IPC text.
- **Who writes a line** (BP-1): the place that sees the error, with `tracing::warn!` and only `step` and `code`. In `Machine` this is one helper around each call of `System`, also where the result does not matter: `seen(call, result)`, and `seen_at(call, destination, result)` for a route. It writes only if the result of this call is different from the last one: INFO "works" for the first success and for the end of a fault, WARN "failed" for a fault. So a fault that stays gives one line and not one each 5 s. `pf.rs` writes the text of `pfctl` itself.
- **The first install is the first root test (E9), so each failed step has a line** with its fixed name and its number (`sys::Error { step, code }`): each system call, each `pfctl` run, the sandbox, the pin, each step of the lock, each route, the DNS service. Also logged: each lock and unlock with its reason, each change of phase, problem and `lock`, self-test results, both tests of §5.7.6, the memory-tagging check, dropped-packet counters. At the 60 s check, a counter of `pf_counters` gets a line only with two times the packets of its last line, or with less. A line for each change would fill the file in half a day, and the first lines of a fault would be lost.
- After a failed `pfctl -f`, `-E`, `-F` or `-X`, the log also has the first 200 printable characters of its error text, one time for each new text. These commands get only our own text, so the error has no address of the user. The text of a failed `-s` command is never logged: it can show rules of other programs.
- At 512 KiB the file is made empty and starts again. There is no second file of this kind. A line has 8 KiB at most. Before the file is open, the early lines are in memory, 64 KiB at most, and the first ones win. In both files, a run of 20 or more digits becomes "(number)", and a control character becomes a space.
- **"Keep detailed logs"** (EX-160, N15). With `detailedLog` on, `detailed.log` gets each event of the daemon and of the core from INFO on, with its text and all fields: addresses, relays, places. It has the mode 0600 in the root folder, a limit of 2 MiB and the same rule at the limit. Off, a log out and a delete of the account delete it at once. Its lines are those of the user who logged in (N14): only this user gets them and changes `detailedLog`. While no account is logged in and no user is stored, each user can, because the first install and the page Log In can need it. In recovery mode the file `login-user` decides. A start that finds no account but a stored user (the core lost its account without a log out) deletes the file before each user can read it again, and the log goes on in a new file. No line of the core writes the account number or the token. The debug text of its type for the number shows only the first three digits [checked]. The replacement of 20 digits is the second net.
- **The command `log`** gives the text of `ombrad.log`, with some lines before it: version of the daemon, `phase`, `lock`, `problem`, `oldFlows`, `online`, `strict`, `transport`, and for `entry`, `dns` and `sniHost` only the word `default` or `changed`. The app adds its version and the macOS version and lets the user choose the place of the file (EX-192). No account number, address or place is in it. It works in recovery mode and without a login. With a wrong state folder, it gives the early lines from memory. `{"detailed":true}` adds the text of `detailed.log`; the app sends it only after the user set the check box of the save panel (UI 9.2). Another user than the owner gets the plain log and one fixed line that says who can read the detailed log, so the diagnostics can still be saved. The app shows no check box to that user, and its switch is off with this reason.

### 5.12 Exit and crash recovery
**The daemon has no clean exit. Each end is a crash, and each start repairs** (SM-6). The daemon ends by itself only for "Try again" (§5.2.1), without its listener or its runtime (§5.2 step 5), and for rules that only a start can remove (§5.7.4, §5.7.6). There is no signal handler: `SIGTERM` (launchd stop, upgrade, shutdown) ends the process with the default action. The core writes its config with a temporary file and a rename, so no write is lost in the middle.

An end for rules that are left deletes `starts` first, because it is no crash. It waits until a change of the account is done, and an accepted `connect` from the phase `off` cancels it.

- After each end: the kernel removes the utun and the routes, `configd` removes the DNS keys, `pf` stays. If the lock was closed, the Mac stays locked: internet traffic waits, and in default mode the local network still works. launchd starts the daemon again (`KeepAlive`). Without a working lock, traffic goes direct in these seconds, as in the official app, and the page G2 says that the VPN can be down (UI part 10).
- After a restart with the wish on: step 4 of §5.2 replaces the old rules. This is important, because an old rule `on utun9` stays valid for another program that gets the number 9 (MT-26).
- `panic = "abort"`. The panic hook writes only file and line. A crash report can go to Apple if the user shares Mac analytics (MP-16). The README says it.

### 5.13 Recovery command
`sudo /Library/PrivilegedHelperTools/app.ombra.mac.daemon --cleanup`

It needs no launchd job, no XPC, no settings file and no core. It runs before the sandbox code and only as root (MP-29).

1. Delete `wanted` and `starts`. So the kill switch has nothing to bring back. If the folder is absent, continue. If the daemon would refuse it (§5.2 step 3), rename it to `Ombra.damaged` (delete an older one with this name first).
2. Find the daemon in two ways: the owner of the record lock (`fcntl(F_GETLK)` on `ombrad.lock`), and each other process with the program path of this file (`proc_listallpids`, `proc_pidpath`). The second way is necessary: with a wrong state folder the daemon holds no lock, and it would load the rules again after 5 s. Send `SIGKILL`. Wait until the processes are gone, at most 2 s. Then delete `wanted` and `starts` one more time, because the daemon can store the wish until its end (code-pre-sandbox PS-7). launchd can start the daemon again. It then finds no wish and stays unlocked. This command only asks for the owner of the record lock and never takes the lock: else the new daemon would end it.
3. The same `unlock` as in §5.7.4, with its check that the anchor is empty.
4. Print one line for each step, `done` or the error. After a good unlock, also print "pf can stay on, without Ombra rules, until the next restart." Exit 0 only if the anchor is empty and both deletes of the wish worked.

**Ways out of a Mac without internet.** The app, the README, the `caveats` and the package scripts use the same words:
1. Disconnect in the menu.
2. The command above in Terminal. If the program file is gone: `sudo pfctl -a com.apple/000.ombra -F all`.
3. Without Terminal: "Turn off Ombra in System Settings > General > Login Items, then restart this Mac." Without the daemon no rule loads after a restart (MT-25: likely). [owner T14] In default mode the restart alone is sufficient (§4.4.2).

## 6. Sequences
### 6.1 First install
1. The user runs `brew install turtlecute33/tap/ombra`, or the owner runs `scripts/install.zsh` (§13.3).
2. `preinstall` does **all checks first** (PI-13, OR-13): arm64 and macOS 27; no folder `/Applications/Ombra.localized` (MP-5); `/Library/Application Support`, `/Library/LaunchDaemons`, and `/Library/PrivilegedHelperTools` if it exists, are real folders, owned by root, not writable for group or others, and without an access list (IN-6, IN-9). The message names the repair command. An error stops here, and an old daemon still runs. The last check: make `/Library/PrivilegedHelperTools` (0755) if it is absent, write the new daemon with `cat` to `app.ombra.mac.daemon.new` in it, and set owner and mode. So a full disk stops the install while the old app, the old daemon and its job are complete (code-pre-sandbox PS-10). The last step: `launchctl bootout system/app.ombra.mac.daemon`, errors ignored, then wait until `launchctl print` fails. If the job is still there after 15 s, the script ends with status 1 before Installer writes a file (L9).
3. Installer writes the app, `root:wheel`.
4. `postinstall`: first rename the new daemon to its name, because an old daemon refuses the new app. If the state folder is a link, not a folder, or not owned by root: rename it to `Ombra.damaged` (delete an older one with this name first). If there is then no state folder and the anchor still has rules, make a new folder (0700) with `wanted` and with a `settings.json` that has `strict` on and `lan` off, so that the install does not open the lock or a part of it (code-pre-sandbox PS-1). `wanted` gets the boot session UUID (`sysctl -n kern.bootsessionuuid`), so that a restart after a failed install opens the Mac. `pfctl` ends with 0 also after a read that failed, so an empty list counts only if its messages are the three known lines. Else the install stops (IN-4). Delete `starts`. Write the plist from a here-document into a new file and rename it. New files have no quarantine attribute (MP-22). Then `launchctl enable`, because a disabled state survives a removal (PL-15), `launchctl bootstrap system <plist>`, one more try after 2 s, and `launchctl print`. [install]
5. A script that ends with an error prints the ways out of §5.13. It never opens the lock by itself.
6. macOS shows a "background item" notification. The user opens Ombra. The first run is UI part 10: service check, "Open at Login" one time, log in or create an account.

### 6.2 Boot
- **Default: the VPN is off** after a restart (EX-170). The daemon starts, deletes the old `wanted`, flushes the empty anchor and waits for the app. If "Automatically connect at launch" is on, the app connects after the login.
- **Kill switch on, and the user did not disconnect before:** the daemon loads the lock first (§5.2), then connects, before the login. The full check runs at once and again after 5 s, because `com.apple.pfctl` can load `/etc/pf.conf` in that time.
- **With FileVault, the daemon starts only after the first password.** The daemon, its plist and `wanted` are on the encrypted disk. Before that, macOS runs a small system with its own network (PL-2). Ombra cannot block this. Programs of the user do not run in it.
- After the password, the network came back about 15 s after the daemons started (one start, estimate). So the second open window can be zero. [owner T3] Without FileVault a short window stays (MT-27).
- If the lock fails at boot, the daemon still connects in both modes, reports `lock = broken` and tries the lock again (§4.4.1, N20).

### 6.3 Connect
From the phase `off`:
1. The app sends `connect`. Checks, in this order, each with no change after a failure: a login exists (`notLoggedIn`), no log out runs (`other`), the Mac is online (`noInternet`), `other_vpn` is false (`otherVpn`), the exit is in the list if a list exists (`unknownExit`). Without `exit` the daemon uses the last used choice.
   The app shows such an answer as a notice that ends at the next event (UI 4.3).
2. Write `wanted`. On an error: reply `saveFailed`.
3. `Machine::lock`. Strict mode without `ok`: the steps 1 to 3 of §6.7, reply `lockFailed`. Default mode: go on in each case.
4. Tell the core to forget its connections to the service (P54): the flush of step 3 makes `pf` refuse them, and the first request would fail and cost 1 s. Set the tunnel active in the core and call `refresh_os_network_config`. Reply `ok`. Push the state.
5. The core sends the placeholder config. `reconcile` makes the first device. Its packets are dropped, so internet traffic waits. Without a working lock, this starts here and not at step 3.
6. The core runs the relay race, makes the tunnel and sends the real config. `reconcile` opens the device of the tunnel, then closes the first one, and sets the sender. Phase `connected`. The core stores the last used choice (BH-27).

While the wish is on, `connect` works in each phase, and it checks only the login and the list, not the network and not another VPN. With another `exit` it is step 4 for the new place. With the same `exit`, or without one, it means "try now": it does the full lock if `lock` is not `ok`, runs `Machine::check`, which also repairs `dnsFailed`, and ends the wait of the core.

### 6.4 Reconnect and exit change
- The tunnel breaks: the core keeps the config of the last tunnel (P33) and connects again. The system state does not change. `reconnecting` is true.
- Another exit, entry relay or protocol: the core sends the placeholder, which changes nothing (Hold, §5.3.5), then the config of the new tunnel. If its address is different, the device is replaced one time.
- Internet traffic waits in both cases, because the routes always lead to a device of ours (N13), also without a lock. The lock is not opened.

### 6.5 Network change
1. The monitor sees a new best service. It sends the new `NetworkInterface` with a new generation.
2. The core moves a Stealth or Speed tunnel to a new socket (P4), or connects again for TCP/TLS. The exit address stays the same after a move. The core sends no config for it (P56), so the tunnel does not wait for the checks of step 3.
3. `Control` calls `Machine::set_interface`, which resets the test results, and runs the checks of §5.7.5. The rules name no physical interface, so they do not change. If §5.7.6 removed the rules on the network before, the full lock comes back here.

- Wi-Fi to Wi-Fi: same `en0`, another key, so the generation goes up. Wi-Fi to Ethernet: another name and index.
- No network: `None`. The core keeps the tunnel for 5 s, then goes to `connecting` with `noInternet`. The device and the lock stay.

### 6.6 Sleep and wake
- Before sleep: permit the sleep at once. Change nothing. During sleep and dark wake: `pf` stays in the kernel (MT-25). [owner T7]
- After wake: `Manager::wake()` on the runtime, then the checks of §5.7.5. The core sends a probe each 250 ms until one has an answer, and finds a dead tunnel after 2 s (P55). A wait between tries ends at once.

### 6.7 Disconnect
1. Delete `wanted`. An error does not stop the next steps. The reply is then `saveFailed`, if `unlockFailed` is not true too.
2. Set the tunnel inactive in the core and forget the stored config. From now on each config of the core gets `Err` at once. The daemon does not wait for the core (SM-5).
3. `reconcile` runs `unlock`. Reply `ok`, or `unlockFailed` if rules are left. Push the state. With rules left and the wish deleted, the daemon then ends, and the next start empties the anchor (LO-3).
4. If the last problem was `apiUnreachable`: call `get_account_info` one time. This looks up the API names on the open network and stores them, so that the next connect works (OR-11).

If the daemon dies between steps 1 and 3, the next start flushes the anchor (§5.2 step 4). "Quit and Disconnect" is this sequence, then the app ends (UI 2.3).

### 6.8 Daemon crash
`pf` stays. utun, routes and DNS keys go away. With a working lock, internet traffic waits. launchd starts the daemon, which locks again without part U, makes a new utun and connects. Apps see a reset and connect again. Three short runs in one boot lead to recovery mode (§5.2.1). [owner T5]

### 6.9 Upgrade
The wish and the rules stay, the new daemon continues, and the tunnel comes back without a click.

- With the package directly: `preinstall` stops the daemon, `postinstall` starts the new one.
- With `brew upgrade`: Homebrew runs the uninstall steps of the old version first, also at an upgrade, and gives them no sign of it (MP-21 [checked]). So the cask does **not** run `--cleanup` (LK-5). Homebrew stops the job, quits the app and deletes the files. It downloads the new package before that. If the upgrade fails in the middle, a restart of the Mac opens it: then no daemon and no rule loads. [owner T19]
- An old app that still runs is refused by the new daemon. The app then shows "Ombra was updated." (UI G2).

### 6.10 Uninstall
- `brew uninstall --cask ombra`: stop the job, delete the plist, quit the app, forget the package, delete the files. With the lock on, the rules stay until a restart. The `caveats` say: disconnect first, or restart the Mac.
- `brew uninstall --zap --cask ombra` also flushes the anchor with `/sbin/pfctl`, and deletes the state folder, `Ombra.damaged` (it can hold the account number) and the app preferences.
- A direct install: `scripts/install.zsh --uninstall` does `bootout`, `--cleanup` and the deletes. It stops while the app runs. The README has the same commands as text, because a person with only the package does not have the script (UX-14).

### 6.11 Connections from before the connect
Connections that use the user-space network stack of Apple (Safari, `URLSession`) can continue on `en0` after the lock. `pf` does not see them (MT-39). This is the largest known gap of the lock. The official default has it too, in a larger form.

- The kernel gives no **new** user-space flows while custom rules are loaded (MT-18). So the number of old flows only goes down.
- `net.necp.nexus_flow_count` counts the user-space flows on all interfaces. While it is above 0, the state has `oldFlows = true`. It is live, with no stored flag (LK-1, LK-4). [P7]
- In default mode this is a detail of the lock popover, and "Traffic is protected." does not show. In strict mode a notice asks the user to restart these apps (EX-166, UI 4.3).
- If T4 shows that the count never goes to 0 on a Mac without old flows, the daemon sets `oldFlows` at each connect, and only a disconnect ends it.
- A short restart of the physical interface with `SIOCSIFFLAGS` could end the old flows. It is not in the design (D6). The daemon does not use `pid_shutdown_sockets`: it is a private call (F3).
- Without a working lock, normal BSD connections from before the connect also stay on `en0` (MT-12), because the flush is a part of the lock. No value shows them. The words "nothing stops leaks" cover them (UI 3.2).

### 6.12 Networks with a sign-in page
No special action: the user disconnects, signs in to the network, and connects again. The app shows the hint after 10 s of `connecting` (EX-176, UI 4.3 and 4.4). Reason: a timed opening is more code in the most sensitive part. It comes only if O-12 has the answer "yes", and it is then a new command. [owner T20]

### 6.13 Another VPN
- **At `connect`:** if the primary interface is a tunnel and the primary service is not ours, reply `otherVpn`. No change. The service ID decides, not the name of the device (§5.8). The official Obscura app is installed on this Mac, so this is a normal case.
- **While connected**, another VPN becomes primary: `problem = otherVpn`. The traffic then uses the other VPN, so the app says "Another VPN is on" in place of "Connected to…" (UI 3.1 row 16), and shows a notification (UI 10.1). The daemon does not turn itself off, and its wish stays: when the other VPN goes off, our service is primary again. [owner T21]
- **A tunnel that is not primary** (Tailscale, a WireGuard device for one network): in default mode its traffic passes by part O of the rules, and its own packets go through our tunnel. In strict mode it is blocked (EX-178).
- The official app and Ombra on one Mac use two device slots of the account.
- Mullvad can turn `pf` off for all programs (MT-26). The packet test of the 5 s look finds it, and the lock starts again at once (LG-1).

### 6.14 The app is deleted while the VPN is on
The daemon, its plist and the wish are outside the app. The VPN stays until a restart, or longer with the kill switch. The daemon must not disconnect by itself: a process of an administrator user can rename the bundle, and this would be a disconnect command without the pin (OR-5).
Ways out, none needs the internet: a restart (default mode), the app back from the Trash (a copy passes the pin, MP-26), the ways 2 and 3 of §5.13, or `brew uninstall --cask ombra` and a restart.

### 6.15 Log in and log out
- **Log in**, also while the wish is on. Length and check digit first, without a network call. Then the daemon deletes `login-user`. If this fails, the reply is `saveFailed` and nothing starts. So a stop before the last step leaves an account without an owner, and never with a wrong one (AN-2). Then `Manager::login` in a task with a limit of 65 s: at the limit the daemon drops the task and replies `timeout`. The core writes the account only at the end, so nothing is half done. Then the daemon stores the user ID of the app that sent the command (`login-user`), pushes the settings, and asks for the account and the lists. If the wish is on, the core keeps its target and connects.
- **Log out**, in each phase: the steps 1 to 3 of §6.7, `Manager::logout`, end of the new-account flow, reset of the settings (§5.9), settings push. The reply comes at the end. There is no limit of 65 s: it only writes the disk, and nobody can end it. A log out while a login runs drops the login first.
- **Delete:** only for the user who logged in, else `other`. `Manager::delete_account`. After success, the steps of a log out. After an error nothing changes.
- **Another user of the Mac** sees the state, can disconnect, connect, change settings and log out. The number, the two account pages, the page G5 and "Delete Account" are absent there (`account.mine`).
- A login over an existing account gets `other`: it would stop the tunnel and forget the account without a question (PI-9, CI-8). To change the account: log out, then log in.

### 6.16 A new account
`createAccount` makes the number, sets the flow flag in the core and logs in (§5.3.4). The state then has `loggedIn` and `newAccount`, and the app shows the page with the number (UI G5), also after a restart of the app or the Mac, until `endNewAccount` or `logout`. The daemon reads the account each 60 s in this time. After a payment that this page opened, the app itself sends `endNewAccount` when the account becomes active (UI G5, XP-11).

### 6.17 What happens when an assumption is wrong (E9)
Each assumption that the VPN needs has a row here. The log names the failed step in each case. If the app gets no answer, it cannot read the log. Then the owner uses `sudo cat "/Library/Application Support/Ombra/ombrad.log"`.

| Assumption | How the daemon finds the fault | What it does | What the user sees |
|---|---|---|---|
| The package installs and launchd starts the daemon (O-6) | `postinstall` ends with an error, or no answer for 15 s in the app | Nothing: no rule, no route | Text of Installer or Homebrew. UI G2 with the cause and how to install again |
| The pin accepts the app (O-6) | An error of the pin call: the daemon ends with status 1. A refused app: no answer | The wish is off at the first start, so the Mac stays open | UI G2 "The Ombra service does not start." |
| The sandbox loads and permits all root steps (O-5) | The proof of `sandbox.rs`, or `EPERM` of a later step | No profile: recovery mode. A later step: the row of this step | G2 "Service fault" with "Try Again", "Disconnect", "Save Diagnostics…" |
| macOS evaluates our anchor (O-1), and no translation rule goes around it | Self-test, `pfctl -s nat`. No result for 60 s counts as a failure | Default: routes only, retries. Strict: refuses the connect | "Routing only", "nothing stops leaks", notice 5. Strict: `lockFailed` |
| `pf` knows the daemon by its group (O-2) | `probe_own`. Without a self-test that passes: no tunnel for 3.8 s | §5.7.6 | Default: "Routing only". Strict: `lockFailed`, "Open Settings" |
| The states of the tunnel let answers in | The counters of `ombra-tun` and `ombra-tun-in` | §5.7.6 | The same |
| `pfctl` works in the profile | Its exit status and output | As a failed lock. Default mode replaces devices without rules. For rules from before the sandbox: one new start (§5.7.6) | "Routing only" |
| Device, address, routes work, two devices at the same time work, and foreign `/1` routes lose (O-3) | `Fault::Device` | Close the new device, keep an old one without a sender, else withdraw DNS. `Err` to the core, a new try each 5 s | "Connecting…", `setupFailed`, "Try Again". If the lock is not `ok`: the line that traffic can go direct |
| The reader ends while connected | `ReaderEnded` | Replace with the last config. A second end in 5 s waits for the tick | `connecting`, `setupFailed` if it does not work again, and until the tick after a second end |
| Our DNS service becomes the one of the Mac (O-4) | `dns_intact`, `is_ours` after 5 s | Publish again each 5 s. The tunnel stays | "Connected", `dnsFailed`, "Try Again". Without a proven lock, at once: "Your network can see the names that you look up." |
| The bound relay socket keeps its route (O-4) | The core loses the tunnel or finds no relay | The core tries again | `noRelay`, "Use TCP/TLS" |
| The monitor sees each network (O-8) | No proof. The checks run at each wake and each 60 s | | "Offline", or "Reconnecting…" until the next event |
| The sysctls of user-space networking exist | An absent value | `oldFlows = true`, the packet test decides alone | No word "protected" |
| An unlock removes all rules | A look at the anchor | Two tries, then one new start (§5.7.4) | `unlockFailed`, the ways out |
| Speed mode works on macOS (O-15) | The handshake does not end in 5 s | The core tries again | `udpBlocked`, "Switch to Stealth" |
| Touch ID, notifications, login item with a self-signed app (O-17) | An error of the framework | On a Mac without a password: a normal dialog. Each other error: nothing opens, and the error shows (AN-1). The event shows in the window, the switch shows its real state | UI 7.4, 8.1, 10.1 |

After Disconnect (and one new start of the daemon, if rules are left), or after a restart in default mode, the Mac works without the VPN in each row.

## 7. IPC
### 7.1 Service
- Mach service and launchd label: `app.ombra.mac.daemon`. App bundle ID: `app.ombra.mac`.
- The app opens `XPCSession(machService: "app.ombra.mac.daemon", options: .privileged)`. With `.privileged`, only a root plist can publish the name (MP-8). A Swift client against a C listener works in one process [checked]. With a real launchd job: [install]
- One session for the life of the app. The daemon pushes the state and the lists on the same session. The app polls only `traffic` (§7.4.5).

### 7.2 Listener: a small C shim
Decision: `csrc/xpc_shim.c`, compiled with the `cc` crate. `cc` is already in the build tree of the core (ring, aws-lc-sys).

Reasons: the XPC handlers are blocks that must capture the peer. Clang makes correct blocks and checks each call against the SDK header. Hand-written block literals work for a handler without captures (MP-8), but a fault in the layout or the reference count is memory corruption in the root process, at its only local entry. The cost is about 225 lines of C in the review scope. 51 of them only compare numbers with the SDK. The shim gives the user ID of the peer to `on_message` (SE-2).

```c
typedef void (*ombra_message_fn)(void *ctx, uid_t user, const char *json, size_t length, xpc_object_t reply);
                                              /* user: xpc_connection_get_euid of the peer. json: only during the call */
typedef void (*ombra_invalid_fn)(void *ctx);  /* launchd or libxpc ended the active listener. No app can come in after this call */

/* Returns 0, or the error of the pin call. The listener is not active after an error. A second call returns EALREADY.
   console: the path whose owner may talk to us, "/dev/console". A test gives another path. */
int  ombra_xpc_listen(const char *name, const uint8_t cdhash[20], const char *console, dispatch_queue_t queue,
                      ombra_message_fn on_message, ombra_invalid_fn on_invalid, void *ctx);
void ombra_xpc_reply(xpc_object_t reply, const char *json);   /* sends and releases, exactly one time, from any thread */
void ombra_xpc_push(const char *json);                        /* to each peer that got a reply and still owns the console */
/* The part of ombra_xpc_listen that does not need launchd. The tests give it an anonymous listener. */
int  ombra_xpc_serve(xpc_connection_t listener, const uint8_t cdhash[20], const char *console, dispatch_queue_t queue,
                     ombra_message_fn on_message, ombra_invalid_fn on_invalid, void *ctx);
```

In Rust: `ipc::listen(service, &app_cdhash, queue, on_request, on_invalid)`. The console path is a constant there.

The contract (PI-10). Each point has a C test in one process, without root:
1. Only `XPC_TYPE_DICTIONARY` is handled. Each other type closes the peer.
2. `xpc_dictionary_create_reply` can return NULL, when the sender asked for no reply. Then the shim drops the message. Without this check, one wrong message stops the daemon.
3. `m` is not a string, is empty, or has more than 4096 bytes: the shim replies `{"error":"other"}` itself. The length comes from `xpc_string_get_length`.
4. `XPC_ERROR_CONNECTION_INVALID` on the active listener calls `on_invalid` (L5). The caller ends the process with status 1: the daemon never runs without its Mach service.

### 7.3 Peer check
1. The requirement is the dictionary `{"cdhash": <20 bytes>}` for `xpc_connection_set_peer_lightweight_code_requirement` (public, macOS 14.4). The shim sets it on the listener before `activate`, and on each peer connection before `resume` (MP-8, MP-24).
2. A result other than 0 on the listener ends the daemon with status 1, as the end of an active listener does (§7.2). A result other than 0 on a peer cancels that peer (MP-25).
3. The hash is in the binary: `option_env!("OMBRA_APP_CDHASH")`. Without the value, the listener does not start and the process ends with status 1. A value that is not 40 hexadecimal digits stops the build (IP-4).
4. `xpc_connection_get_euid` must be equal to the owner of `/dev/console`. The shim checks it for a new peer, for each message and before each push. If it is not equal, the shim cancels the peer (PI-8). So a second user gets no state and takes no place.
5. **The user of the account** (N14, SE-2). `Control` compares the user ID of the message with `login-user`. If they are different, or if no user is stored, `accountNumber` and `deleteAccount` get `other`, and the core gets no call. The same user owns the detailed log (§5.11): a `set` that changes `detailedLog` from another user gets `other` and changes nothing, and `log` gives that user no line of `detailed.log`. In the state, `account.mine` compares it with the user of the last request: pushes go only to the user at the screen, and each app sends `hello` when its user comes back.

A peer that fails the pin never reaches the JSON decoder. The pin with a real launchd job is not proven. [install]
If the first install shows that it does not work, use the string form `cdhash H"…"` and add its two Mach lookups to the sandbox (MP-15). A Unix socket is not a fallback.

### 7.4 Messages
One XPC dictionary with one string, key `m`, that holds JSON. Rust uses `serde`, Swift uses `Codable`. `Codable` over XPC is not used, because its coding is not documented (MP-8). Both test suites read `fixtures/ipc.json`. This file has an example of each message, and it is the source of their text (§13.1).
Rules for all messages: an absent field of a command means "no change" or "no value". No field of a command is null (N17). In a state each field is always there, with null for nothing.

#### 7.4.1 Values
```
Place    {} | {"country":"xx"} | {"country":"xx","city":"yyy"} | {"id":"<server or relay>"}
         as an exit: {} = Quick Connect, id = one server. As an entry relay: {} = Fastest, id = one relay
City     {"country":"xx","city":"yyy"}
Server   {"id","country","city","name","server","provider","page","home","site","tier","hosting"}
         name = city name, server = name at the provider, page and home = links, site = data centre (number), tier (number)
Relay    {"id","country","city","name","address","ports":[…],"hosting"}
         hosting = the company that hosts the server, or null when it is not known
```
`Place` is one type for both lists: its position in the message says which one it means (N16). Each other combination of fields is refused. Country and city codes are opaque: the daemon compares them as they come, and the app makes them upper case only for display.

`Server` comes from `OneExit`: `id`, `city_code.country_code`, `city_code.city_code`, `city_name`, `provider_id`, `provider_name`, `provider_url`, `provider_homepage_url`, `datacenter_id`, `tier`. `Relay` comes from `OneRelay`: `id`, the two codes, `city_name`, `ip_v4`, `ports`. `hosting` of both comes from the table of the core (§5.3.2). The certificate and `preferred_exits` stay in the daemon.

#### 7.4.2 Commands
Each command answers `{"ok":true}` or `{"error":"<code>"}`, if the table gives no other result.

| Command | Fields | Result and errors | Effect |
|---|---|---|---|
| `hello` | | `{"ok":true,"version":"0.1.0","state":{…},"exits":[Server],"relays":[Relay]}`. A list can be empty | Register for pushes |
| `connect` | `exit?: Place` | `notLoggedIn`, `noInternet`, `otherVpn`, `unknownExit`, `saveFailed`, `lockFailed` (strict) | §6.3. In recovery mode: try again (§5.2.1) |
| `disconnect` | | `unlockFailed`, `saveFailed` | §6.7. Accepted in each phase |
| `login` | `account: "<20 digits>"` | `invalidAccount`, the codes of the API, `timeout`, `saveFailed` | §6.15. Only without an account |
| `logout` | | `saveFailed` | §6.15. In each phase, also without an account |
| `createAccount` | `referral: bool` | `signupLimit`, the codes of the API, `timeout`, `saveFailed` | §6.16. Only without an account |
| `endNewAccount` | | | The flow ends |
| `accountNumber` | | `{"number":"<20 digits>"}`, `notLoggedIn`, `other` for another user | §5.10. Only the user who logged in (§7.3) |
| `deleteAccount` | | the codes of the API, `timeout`, `saveFailed`, `other` for another user | §6.15. Only the user who logged in |
| `set` | any subset of §7.4.4 without `pinnedRelays`, at least one field | `invalidValue`, `lockFailed` (only for `strict`), `saveFailed` | Check all fields, store all, then apply all. `strict: true` while the wish is on: test it before the store (§4.4.1). After an error nothing changes |
| `pin` | `side: "exit" \| "entry"`, `place: Place`, `on: bool` | `unknownExit`, `invalidValue`, `saveFailed` | Pin or unpin. An exit pin is a city, an entry pin is one relay, all else is `invalidValue`. It never connects |
| `refresh` | `what: "account" \| "lists"` | the codes of the API, `timeout`, `notLoggedIn` | The reply comes after the request |
| `rotateKey` | | `notLoggedIn` | The next tunnel uses the new key |
| `traffic` | | `{"connection":"<id>"\|null,"ms":n,"up":n,"down":n,"latencyMs":n\|null}` | §7.4.5 |
| `trial` | | `{"available":bool}`, the codes of the API | One request to the API. Only without an account |
| `log` | `detailed: bool` | `{"text":"…"}` | §5.11 |

"Codes of the API": `invalidAccount`, `tooOld`, `rateLimited`, `apiUnreachable`, `apiError`, `other`.
A command that is not permitted at this moment gets `other`:
- `connect` and a second `logout` while a log out runs, and `logout` while a delete runs.
- `login` and `createAccount` with an account, or while a login, a log out or a delete runs. `deleteAccount` while one of these runs.
- `trial` with an account.

More rules:
- `login` and `createAccount` give `saveFailed` also if only `login-user` could not be deleted or written. After an error of the write, the user is in memory.
- `pin` with `on: true`: a city that is not in the list gives `unknownExit`. An unknown relay, no list of relays, a wrong kind of place or relay number 65 give `invalidValue`. An unpin works also for a place that is not in the list.
- In recovery mode, all commands except `hello`, `disconnect`, `connect` and `log` give `serviceFault` (§5.2.1).

There is no command for: the API address, the backup API host, raw core commands, the debug bundle of the core, the end of the process.

#### 7.4.3 Pushes and the state
Pushes: `{"state":{…}}` after each change, `{"exits":[Server]}` and `{"relays":[Relay]}` when a list changes. `exits` has one entry for each server.

| Field of `state` | Type | Meaning | Source |
|---|---|---|---|
| `phase` | `off`, `connecting`, `connected` | §4.4 | `Want`, `VpnStatus`, the device |
| `reconnecting` | bool | A working tunnel broke | `VpnStatus::Connecting.reconnecting` |
| `online` | bool | The Mac has a network | `monitor::choose` |
| `lock` | `off`, `ok`, `broken` | Last self-test | `Machine::status` |
| `oldFlows` | bool | §6.11 | the same |
| `problem` | a code of §7.5 or null | The most important one | `view` |
| `target` | Place or null | The choice of the running connect or tunnel. Null while `off` and in recovery mode | The exit of the last `Args` |
| `tunnel` | null or `{exit: Server, relay: Relay, transport, exitKey, ownKey}` | Only while connected. Keys in base64 | `VpnStatus::Connected` |
| `last` | Place | The last used choice that worked | The config of the core, `last_exit_selector` |
| `lastChosen` | Place or null | The last one that was not Quick Connect | The same, `last_chosen_exit_selector` |
| `pins` | `[City]` | In the order of pinning | The same, `pinned_locations` |
| `settings` | §7.4.4 | | `settings.json` |
| `account` | §7.4.6, or null in recovery mode | | The same, `cached_account_status` |

"Changing location" and "disconnecting" have no field: the app knows its own command (UI 3.1).
In the phase `off`, the daemon sends only `serviceFault`, `unlockFailed` or null as `problem`: the other codes name a connection that does not exist then (AP-8).

#### 7.4.4 `settings`
The daemon is the only owner of these values. The types and defaults are also those of `settings.json`.

| Field | Type, default | Check |
|---|---|---|
| `entry` | Place, `{}` | A country, city or relay of the list, if a list exists. Only an `entry` of the change is checked: the service can remove the stored relay, and another switch must still work |
| `transport` | `"stealth"`, `"speed"`, `"tcpTls"`; `stealth` | |
| `padding` | bool, true | |
| `smallMtu` | bool, false | |
| `speedMtu` | number, 1280 | 1280 to 1420 |
| `hosting` | `{"different","excludedEntry","excludedExit"}`: a bool, false, and two lists of company names, empty. Always the full value | No blank name. A stricter rule needs both lists and one allowed pair: a relay of `entry` (each relay, if `entry` is not in the list) and any exit. So nobody can exclude all companies of a hop. A looser rule is always good |
| `lan` | bool, **true** | |
| `strict` | bool, false | §4.4.1 |
| `killSwitch` | bool, false | |
| `connectAtLaunch` | bool, false. The app reads it | |
| `dns` | `{"mode","servers","block"}`. `mode`: `"obscura"`, `"custom"`, `"system"`; `obscura`. `servers`: IP addresses, empty. `block`: `{"ads","trackers","malware","adult","gambling","social"}`, all false | 8 servers at most. `custom` needs one or more. No duplicate, no loopback, unspecified, multicast, private, link-local or broadcast address, also in the IPv4-mapped form (N4) |
| `detailedLog` | bool, false | |
| `sniHost` | host name, `""` = the default of the core | Empty, or the rules of `isHostName` in `A/ui/settings/Addresses.kt` |
| `keyAge` | 30, 1 or 0 (days; 0 = at each connect); 30 | One of the three |
| `pinnedRelays` | `["<relay id>"]`, empty. Changed only by `pin` | 64 at most, each in the list when it is pinned |

#### 7.4.5 Traffic
`traffic` gives the counters of the core: bytes since the start of the session, connected time and the last latency. `connection` is the ID of the session and stays the same over reconnects. Null means "not connected".
**The app computes the rates**: the difference of the bytes divided by the difference of `ms`, only for the same `connection`, else 0 (BH-49). One loop in `AppModel` asks each second, and only while the phase is `connected`, the window is open, the display is awake and the user is at the screen. Only the card of the numbers in Connection shows them: the icon and the menu have no traffic (E11, E13). In each other time nobody asks, and the daemon has no timer for it.

#### 7.4.6 `account`
| Field | Type | Meaning |
|---|---|---|
| `loggedIn` | bool | |
| `mine` | bool | The user of this app logged in to the account (§7.3) |
| `newAccount` | bool | The creation flow is open |
| `checked` | Unix seconds or null | The last answer of the API (`last_updated_sec`) |
| `active` | bool, true while nobody knows | `AccountInfo.active` |
| `plan` | `"notStarted"`, `"expired"`, `"paymentFailed"`, `"freeTrial"`, `"renewing"`, `"cancelled"`, `"subscriptionAfterTopUp"`, `"expires"`, `"active"` or null | The rules of `UI/common/accountPaymentState.ts:35-159`, with the table of BH-38 |
| `store` | `"apple"`, `"google"`, `"stripe"` or null | Only for `paymentFailed` |
| `until` | Unix seconds or null | End of the time, end of the credit, or next payment |
| `renews` | bool | `auto_renews` is set |
| `funding` | `"freeTrial"`, `"topUp"`, `"stripe"`, `"apple"`, `"google"` or null | `primary_funding` |
| `creditUntil` | Unix seconds or null | Only for `renewing`: the end of the top-up credit, if it is after `until`. The app calculates the full months from it (N10) |
| `freeMonth` | bool | `free_month_on_next_payment` |
| `hasCredit`, `appleActive` | bool | For the two warnings of the delete dialog: top-up credit in the future, an active Apple subscription |

No account number and no part of it.

### 7.5 Codes
One list for command errors and problems (SM-8), in the order of importance (`Ord` in Rust: the smallest one shows). When more than one problem is true, the first one of the list shows. The texts, the buttons and the time to show them are UI 4.4 and 11.6. The log has the exact cause.

| Code | Comes from | As |
|---|---|---|
| `serviceFault` | recovery mode (§5.2.1) | problem, error |
| `unlockFailed` | §5.7.4 | problem, error |
| `lockFailed` | strict mode. As an error: the lock is not proven (§4.4.1). As a problem: the rules stop the VPN itself (§5.7.6). In default mode never: `lock = broken` says it | problem, error |
| `otherVpn` | `monitor::other_vpn` | problem, error |
| `setupFailed` | `Fault::Device`, or a dead device while the core is connected | problem |
| `notLoggedIn` | core, and each command that needs an account | problem, error |
| `invalidAccount` | check digit, core (`InvalidAccountId`) | problem, error |
| `accountExpired` | core | problem |
| `noSlotsLeft` | core | problem |
| `tooOld` | core (`NoLongerSupported`) | problem, error |
| `unknownExit` | The chosen place is not in the list. As a problem: a try of the core failed, and the target is not in the current list | problem, error |
| `noAllowedServer` | core (`NoAllowedServer`): no pair of servers fits the hosting rules, or the API answered with a server that breaks them | problem |
| `udpBlocked` | core (`UdpHandshakeFailed`) | problem |
| `noInternet` | core, and `connect` while offline | problem, error |
| `noRelay` | core | problem |
| `apiUnreachable` | core | problem, error |
| `apiError` | core (`ApiError`), and an answer that nobody can read | problem, error |
| `rateLimited` | core (`ApiRateLimitExceeded`), and a proof of work that did not end in time | problem, error |
| `dnsFailed` | `Fault::Dns`, §5.6 | problem |
| `signupLimit` | core (`ApiSignupLimitExceeded`) | error |
| `timeout` (N9) | 65 s | error |
| `invalidValue` | a check of §7.4.4 | error |
| `saveFailed` | the disk | error |
| `other` | all other cases | problem, error |

The daemon does not change the exit, the protocol or the entry relay by itself: these are choices of the user (EX-141).

### 7.6 Limits and versions
- A message to the daemon has at most 4096 bytes. `deny_unknown_fields`. The text must be one JSON object: `serde` also reads a command from a list, and there it finds no unknown field (IP-3). The text of a wrong message is not logged.
- One request of the kinds `login`, `createAccount`, `logout`, `deleteAccount` at a time. `logout` ends a running login. There is no rate limit and no peer limit: only the pinned app of the console user can send (SM-9). The core limits the lists to one request in 60 s.
- A closed connection changes nothing. A test checks this for each phase (MT-44).
- Versions: the pin is the version check. The daemon accepts only the app from the same package, so there is no protocol version and no compatibility code.

## 8. The Swift app
**The concept file `docs/research/ui-concept.md` is the specification of each screen, text, key, colour and accessibility rule.** This section has only the structure: targets, model, scenes, and what the app stores.

### 8.1 Targets and files
`Package.swift`: tools 6.2, `.macOS("27.0")`, no packages, the three Swift settings of the Mac rules on each target.

| Target | Folder and files | Lines |
|---|---|---|
| `OmbraKit` (library, no view) | `Protocol.swift` the types of §7.4 | 336 |
| | `DaemonClient.swift` `XPCClient`, `DaemonLink` | 189 |
| | `AppModel.swift` state, commands, timers | 550 |
| | `Navigator.swift` places, fixes, web pages, dialogs; `Preferences.swift` | 322 |
| | `MainMenu.swift` the own items of the main menu UI 12.3 | 114 |
| | `Question.swift` the words of the dialogs that belong to one page | 42 |
| | `Wording.swift` the state table UI 3.1 to 3.5, the line above the gate pages, the words of the lock and of strict mode | 264 |
| | `Notice.swift` notices and fixes UI 4.3 and 4.4, texts of the codes | 276 |
| | `Menu.swift` the rows of the status menu UI 5.2 to 5.4 | 102 |
| | `Locations.swift` the location menu UI 4.1, the pins, the place in use | 76 |
| | `ServiceText.swift` page G2, `WaysOut`, `{update}`, the login item | 109 |
| | `AccountText.swift` the account states, the badge, the account row of the menu | 127 |
| | `Places.swift` countries, continents, tree, search, next server, names of a choice | 135 |
| | `Hosting.swift` the hosting rules: the predicate, what a choice or a rule does, the part of Settings, the texts UI 4.2, 6.2 and 8.8 | 267 |
| | `Checks.swift` account number while typing, DNS address, host name | 104 |
| | `Traffic.swift` rates, units, session time | 40 |
| | `Texts.swift` all labels and tooltips | 487 |
| | `BundleCheck.swift`, `Palette.swift` | 74 |
| `Ombra` (executable) | `App/`: `OmbraApp.swift` (`main`, `BundleCheck`, scene), `AppDelegate.swift` (life, Dock icon, login start, notifications, connect at launch), `Commands.swift` | 371 |
| | `StatusItem/`: `StatusItem.swift` (icon, timer), `StatusMenu.swift` (`NSMenu` from `[MenuRow]`), `MenuRowViews.swift` (the hosted rows) | 382 |
| | `Views/Root/`: `RootView.swift`, `SectionTabs.swift` (the tabs, the badge line), `GatePages.swift` (G1, G3, the line above the gate pages), `ServiceView.swift` (G2), `LoginView.swift` (G4), `NewAccountView.swift` (G5) | 790 |
| | `Views/Connection/`: `ConnectionView.swift`, `ConnectControl.swift` (the large round button), `RouteCard.swift` (the route and the live numbers), `NoticeView.swift` | 560 |
| | `Views/Location/`: `LocationView.swift`, `LocationRows.swift`, `ServerInfo.swift` | 573 |
| | `Views/Account/`: `AccountView.swift`, `AccountAccess.swift` (Touch ID, the visit, clipboard) | 461 |
| | `Views/Settings/`: `SettingsView.swift` (the overview and the pages), `FormParts.swift`, `DnsSettings.swift`, `HostingSettings.swift` | 660 |
| | `Views/About/`: `HelpView.swift`, `AboutView.swift`, `LicencesView.swift`, `Diagnostics.swift` | 277 |
| | `UI/`: `Theme.swift`, `Cards.swift` (cards, rows, group titles: the Ombra style), `MoonIcon.swift` | 450 |
| `ombra-shots` (tool, not in the package) | `Sources/OmbraShots`. Its folders `UI` and `Views` are links to `Sources/Ombra`. Pictures of the real pages with made-up data, as JPEG files, and `docs/banner.png` | 568 |
| `OmbraKitTests` | Swift Testing. It also depends on `Ombra` | 5,250 |

About 7,700 lines in the app, the kit has 3,600 of them. `ombra-shots` sees only the kit, `UI` and `Views`. So a page uses nothing from `App/` or `StatusItem/`, and what two of them need is in the kit (BP-5). The tool puts one titled window beside all screens, and the window server gives its pixels: only the window server draws glass and the sidebar. So a user must be logged in at the screen.
**Texts** (N19): all texts and tooltips are in the kit, and no view has a text of its own. A text that depends on a state is in the file that makes the state. A test reads the source of the views for both rules. No test reads the concept file.
**No macros:** SDK 27.3 of Command Line Tools has no macro plugin (MC-4). Use `@ViewState` of `Theme.swift`, never `@State`, `@Entry`, `@Animatable`, `@Previewable` or `#Preview`. `@Observable` and Swift Testing work [checked].

### 8.2 `AppModel` and `DaemonClient`
`@Observable final class AppModel` and `@Observable final class Navigator`, made by `AppDelegate`, given to each view with `.environment`. The views never see `DaemonClient`. This block is the contract between the kit and the views. All types are `public` and, except the three classes and `Navigator.Actions`, `nonisolated`, `Equatable` and `Sendable`. Lists with commas are a short form, not Swift:

```swift
// ---- Protocol.swift ---- The JSON is §7.4
enum Command: String, Codable, CaseIterable                    // the 16 commands
struct AccountNumber: Codable                                  // a secret: no text and no mirror of it shows the digits (AN-9)
enum Transport: String, Codable { case stealth, speed, tcpTls }
enum Place: Codable, Hashable { case any, country(String), city(City), one(String) }
struct City: Codable, Hashable { var country, city: String }
enum Side: String, Codable { case exit, entry }                enum Refresh: String, Codable { case account, lists }
protocol Host: Identifiable, Hashable, Sendable where ID == String { var country, city, name: String { get }; var hosting: String? { get } }
struct Server: Codable, Host { var id, country, city, name, server, provider, page, home: String; var site, tier: Int; var hosting: String? }
struct Relay: Codable, Host { var id, country, city, name, address: String; var ports: [Int]; var hosting: String? }
struct Change: Codable { /* each field of DaemonState.Settings except pinnedRelays, optional */ init(/* all nil by default */) }
struct Request: Codable { let cmd: Command
    static let hello, disconnect, logout, endNewAccount, accountNumber, deleteAccount, rotateKey, traffic, trial: Request
    static func connect(_ exit: Place?) -> Request             static func login(account: String) -> Request
    static func createAccount(referral: Bool) -> Request       static func set(_ change: Change) -> Request
    static func pin(_ place: Place, side: Side, on: Bool) -> Request
    static func refresh(_ what: Refresh) -> Request            static func log(detailed: Bool) -> Request }
struct DaemonState: Codable { /* §7.4.3, with Phase, Lock, Tunnel, Settings, Hosting, DNS, Block, Account, Plan, Store, Funding */ }
struct DaemonMessage: Codable { /* each field of each reply and push of §7.4.2, optional */ }

// ---- AppModel.swift ----
@Observable final class AppModel {
    init(client: any DaemonClient = XPCClient(), preferences: Preferences = Preferences(), hasHomebrew: Bool = ServiceText.hasHomebrew(),
         sleep: @escaping (Duration) async throws -> Void = …, now: @escaping () -> Date = { .now })
    // What the daemon said. All of it is nil or empty without a session, except lastWanted
    var service: Service { get }                 // checking, running, silent
    var state: DaemonState? { get }, exits: [Server] { get }, relays: [Relay] { get }, version: String? { get }, lastWanted: Bool { get }
    // What the app knows by itself
    var pending: Command? { get }                // the most important command without an answer
    var isChanging: Bool { get }                 // an own connect while connected, until the new place works (UI 3.1 row 13)
    var target: Place? { get }                   // the place of the running connect. An own connect counts at once: use it, not state.target
    var connectError: Code? { get }              // of the last connect or disconnect. For the notification of the connect at launch
    var hasFailedLogout: Bool { get }            // the number can still be on the disk (§5.10). Log In shows it
    var traffic: Traffic? { get }                // rates, latency, session time (§7.4.5)
    // Results of the kit
    var wording: Wording { get }, notice: Notice? { get }, menu: [MenuRow] { get }, account: AccountText { get }
    var gateBar: GateBar? { get }, serviceError: String? { get }      // the line above G3 to G5, and below the buttons of G2
    var canConnect: Bool { get }                 // the exits of Location and of both location menus are on
    var isLoadingLists: Bool { get }             // else an empty list says "No exit servers found"
    var update: String { get }                   // {update} of UI 11.6
    var nextServer: Server? { get }              // for "Another Server" (UI 4.2). nil: no button
    var last: Place? { get }                     // the last used choice, or the nearest place that the hosting rules allow
    var isHostingBlocked: Bool { get }           // the warning in the overview of Settings, for all places
    var hosting: HostingPage? { get }            // the part of Settings (UI 8.8)
    // Locations.swift: what Connection and Location show of the lists
    var inUse: InUseText? { get }, tunnel: DaemonState.Tunnel? { get }, pins: [Place] { get }, lastChosen: Place? { get }
    var locationMenu: [LocationMenuRow] { get };  func isCurrent(_ place: Place) -> Bool           // the server in use, or its city
    func permits(on side: Side) -> (String?) -> Bool,  isExcluded(_ exit: Place) -> Bool          // the rows that the rules refuse
    // Life. AppDelegate calls them
    func open(), sessionChanged(isActive: Bool), displayChanged(isAwake: Bool), becameActive()
    func windowChanged(isOpen: Bool), locationsShown()     // the donation notice, and one refresh of an empty list
    // Commands without a result: `notice` shows it
    func connect(_ exit: Place? = nil), disconnect(), tryAgain(), disconnectToSignIn(), dismiss()
    func disconnect(within limit: Duration) async -> DisconnectResult       // for "Quit and Disconnect" and "Disconnect and Open"
    enum DisconnectResult { case off, locked, late, unknown }
    // Commands with the error for the place next to the control. nil: success
    func set(_ change: Change) async -> Code?,  pin(_ place: Place, side: Side, on: Bool) async -> Code?
    func login(_ number: String) async -> Code?,  createAccount(referral: Bool) async -> Code?,  endNewAccount() async -> Code?
    func logout() async -> Code?,  deleteAccount() async -> Code?,  refresh(_ what: Refresh) async -> Code?,  rotateKey() async -> Code?
    func accountNumber() async -> String?,  isTrialAvailable() async -> Bool,  diagnostics(detailed: Bool) async -> String?
    func paymentOpened()                         // then an account that becomes active ends the creation page (UI G5)
}

// ---- Navigator.swift ---- Each fix, each web page and each dialog goes through it
@Observable final class Navigator {
    enum Section: CaseIterable { case connection, location, account, settings, help, about; var title: String { get } }
    enum AccountAction { case payments, configurations }
    enum SettingsPart { case general, dns, protocol, hosting, leakPrevention, network, appearance, advanced }
    enum Dialog { case explainServer, disconnectToOpen(WebPage), move(RouteMove); var title: String { get }, text: String? { get }, button: String { get } }
    struct Actions { var openWindow: () -> Void; var openURL: (URL) -> Void; var openVPNSettings: () -> Void
        var copy: (String) -> Void; var saveDiagnostics: () -> Void }         // AppDelegate sets them. Tests set recorders
    var section: Section, side: Side, selection: Place?, isSearching: Bool, settingsPart: SettingsPart?, accountAction: AccountAction?
    var dialog: Dialog?, actions: Actions
    var moveError: Code? { get }                 // after the button of `move`. Location and Settings show it
    init(app: AppModel, preferences: Preferences, actions: Actions)
    func show(_ section: Section)                // opens the window too
    func perform(_ fix: Fix)                     // the only way of a fix, for the page, the status menu and the main menu
    func connect(_ exit: Place),  useEntry(_ entry: Place) async -> Code?      // each choice of a list: `move` first if the rules need it.
                                                 // connect does nothing for the place in use and for an excluded place
    func isFree(_ request: RouteRequest) -> Bool // the choice can go out as it is. Else the dialog asks
    func open(_ page: WebPage)                   // while connecting: the dialog first (UI 7.4)
    func confirm(_ dialog: Dialog)               // the button of a dialog
    func openAccountPage(_ action: AccountAction, number: String)      // after Touch ID, or from G5. Nothing keeps the number
    func main(), toggle(), anotherServer()       // the main button UI 3.5, the switch row UI 5.3, "Another Server"
    func mainMenu(isSystemDark: Bool) -> MainMenu,  perform(menu: MainMenu.Action)               // MainMenu.swift
}
enum WebPage { case check, dnsHelp, releases, issues, terms, obscura, source, core, donate, x, nostr, link(URL), account(AccountAction)
    var url: URL? { get } }                      // nil for a link without https://, and for account: `open` then goes to Account,
                                                 // which asks for Touch ID and the number and calls openAccountPage
@Observable final class Preferences { init(defaults: UserDefaults = .standard, now: @escaping () -> Date = { .now })
    var theme: Theme?, loginAsked: Bool, exitChangeExplained: Bool, donateAfter: Date }        enum Theme: String { case light, dark }

// ---- Results ----
struct Wording { var headline: String, second: String?, short: String, moon: Moon, hasMark: Bool, tone: Tone, button: MainButton?, page: Page }
enum Moon { case ring, crescent, waxing, waning, full }        enum Tone { case normal, orange, green, yellow, red }      // yellow: only AccountText
enum Page { case loading, service, askLogin, login, newAccount, main }        // UI 2.4
struct MainButton { enum Kind { case quickConnect, cancel, disconnect, disconnecting, manageAccount }; var kind: Kind, label: String, isEnabled: Bool }
struct GateBar { let text: String, button: MainButton?, hasWaysOut: Bool }
struct LockText { static let what, whenOff: String; var symbol, text, detail: String, isBroken: Bool; init?(_ state: DaemonState?) }        // nil while off
extension DaemonState { var macNote, lanNote: String?, strictNote: String }                                      // UI 4.2, 8.4 and 8.5
struct Notice { enum Kind { case stuck, problem(Code), signIn, signInNow, lock, oldFlows, donate }
    var kind: Kind, text: String, isProblem: Bool, fixes: [Fix] }             // at most two
enum Fix { case connect(Place), set(Change), anotherServer, allowedLocation, tryAgain, disconnectToSignIn, account(Navigator.AccountAction?), settings(Navigator.SettingsPart),
    lockSettings, help, vpnSettings, saveDiagnostics, copy(String), open(WebPage), dismiss, donate, donateLater
    var label: String { get }, menuLabel: String { get }, needsWindow: Bool { get } }
extension Code { func text(update: String) -> String, requestText(update: String) -> String }                      // below a control
enum MenuRow { case toggle(line: String, hint: String?, isOn: Bool, isEnabled: Bool), lock(String, isBroken: Bool), problem(String), fix(Fix)
    case connectVia([ViaRow], isEnabled: Bool), anotherServer, separator, open, account(title: String, subtitle: String, badge: String?, isExpired: Bool)
    case usage(up: String, down: String), saveDiagnostics(isEnabled: Bool), version(String), quit }
enum ViaRow { case place(Place, title: String, isUsed: Bool, isExcluded: Bool), header(String), note(String), separator, more }
struct MainMenu { let about, settings: Item, end: [Item], file, edit: Item, sections: [Item], theme: Item, vpn: [[Item]], help: [Item] }
struct Question { let title: String, text: String?, button: String, isDestructive: Bool }                         // logOut, deleteAccount, payment, …
struct InUseText { let header: String, exit, entry: String?, isGreen: Bool }                                      // Location: "Connected", "In use"
enum LocationMenuRow { case part(String, [Item]), continent(String, [Item]), note(String) }
struct AccountText { var heading: String, text: String?, symbol: String, tone: Tone, funding: String?, checked: String?, badge: Badge?, isPaymentUrgent: Bool }
struct Badge { var text: String, tone: BadgeTone }             enum BadgeTone { case yellow, red }
struct Traffic { var up, down: String?, latency: String?, session: String }

// ---- Pure functions ----
enum Places { static func flag(_ country: String) -> String;                    static func country(_ code: String) -> String
    static func tree<H: Host>(_ hosts: [H], search: String = "") -> [Continent<H>]
    static func next(after id: String, in servers: [Server]) -> Server?
    static func name<H: Host>(_ place: Place, in hosts: [H]) -> String          // {place}: "Gothenburg"
    static func choice<H: Host>(_ place: Place, in hosts: [H]) -> String }      // {choice}: "Gothenburg, se-got-wg-002"
enum RouteRequest { case place(Place, Side), rules(DaemonState.Hosting) }       struct RouteMove { /* the question of the dialog */ }
enum RouteEffect { case free, moves(RouteMove), locked }                        // what a choice or a new rule does
struct HostingPage { var hasLists, isBlocked: Bool, different: Switch, hops: [Hop] }                  // UI 8.8
struct Continent<H: Host> { var name: String, countries: [Country<H>] }
struct Country<H: Host> { var code, name: String, cities: [CityHosts<H>] }      struct CityHosts<H: Host> { var city: City, name: String, hosts: [H] }
enum Checks { static func number(_ text: String) -> NumberProblem?;             static func grouped(_ digits: String) -> String
    static func dns(_ text: String, in current: [String]) -> DNSProblem?;       static func isHostName(_ text: String) -> Bool }
enum NumberProblem { case tooShort, tooLong, mistyped; var text: String { get } }
enum DNSProblem { case notAnAddress, loopback, unspecified, multicast, duplicate, `private`; var text: String { get } }
struct ServiceText { init(state: DaemonState?, lastWanted: Bool, installed: String?, running: String?, status: SMAppService.Status,
    filterState: String?, hasHomebrew: Bool); static func hasHomebrew() -> Bool
    let lock: String?, sentence: String, button: ServiceButton?, reinstall: String }
enum ServiceButton { case tryAgain, openAgain, openLoginItems; var label: String { get } }
struct LoginItemText { init(_ status: SMAppService.Status, hasFailed: Bool); let isOn: Bool, error: String? }     // UI 8.1
enum WaysOut { static let title, menu, terminal, command, gone, flush, settings: String }                         // §5.13
```
`Fix` is a value, not a closure, so the window, the status menu and the main menu use the same code (BP-11). After an error of its command, the cause stays, and so does the notice. A test gives each code of UI 4.4 and reads the fix, and performs each fix with a recorder.

The model also has the three times of the texts: 5 s of errors, 10 s of `connecting`, 15 s without an answer (UI 4.3, 4.4). `AppDelegate` sends the one `connect` of "Automatically connect at launch" (UI 10.1).

**The error of the last `connect` or `disconnect`** is a value of the model. It ends at the next accepted `connect`, `disconnect` or `set`, when `phase` changes to another one than `off`, when `online` or the login changes, or with `dismiss` (UI 4.3, XP-5). A change to `off` does not end it: the error can be the reason, for example `lockFailed` in strict mode.

Rules of the session:
- After the answer to `disconnect`, or to a `connect` without an error, the command stays pending until the state agrees (for a place: `state.target` is this place): at least 0.5 s, at most 5 s (AP-1, AP-2). A `connect` or `disconnect` without an answer for 15 s sets the notice 1 of UI 4.3. Nothing is sent again (AP-11).
- The words follow the state, not the command: "Disconnecting" shows only until the state says `off` (UI 3.1 row 4: "no result yet"). The command still stays its 0.5 s, and a click on Connect in that time sends nothing, so a double click is one command.
- A click on another place while an own `connect` waits is not a double click. The model keeps this place, shows it as the target at once, and sends its `connect` when the first one has its answer. "Cancel Connecting" ends such a choice.
- A command that the daemon answers at once (`set`, `pin`, `log`, `accountNumber`, `rotateKey`, `endNewAccount`) has no answer after 15 s if the daemon hangs. The model then gives nil, as for a lost session: the control shows its error and works again. A late answer does nothing. The commands that ask the service keep the 65 s of the daemon.
- `disconnect(within:)` waits for a `connect` that has no answer yet, and then disconnects (AP-18). A page opens only after the result `off`, never if the lock did not open (AP-17).
- A lost session sets `state`, `version`, the lists and `pending` to nil at once. So the app never shows an old state.
- `DaemonClient` is a protocol (`open`, `send`, `close`) with a real type `XPCClient` and a fake type in the tests. Handlers run on a background queue and only decode. Each `open` makes a new `XPCSession`.
- XPC gives no order between a reply and a push [checked]. So `DaemonLink` gives the pushes to the app only after the answer to `hello`. For all other commands, the app must not expect the reply before the push.
- `cancel` of a session waits until the daemon has answered each open request [checked]. So `close` ends the stream and each waiting `send` itself.
- `DaemonLink` connects at once after a loss, then after 1, 2, 4 and 10 s, then it stops (UX-13). It tries one more time when the window, the section Connection or the menu opens, when the app becomes active, when the Mac wakes and when the session of the user becomes active. No reply for 15 s gives `silent`: this is longer than the restart wait of launchd. A `hello` that waits for an answer stays open. [install]
- The client closes the session at `sessionDidResignActiveNotification` and opens a new one at `sessionDidBecomeActiveNotification` (OR-14).

The answer to `accountNumber` goes only to the view that asked. The model does not keep it.

**`BundleCheck`** runs first in `main`, before SwiftUI and the XPC session. It compares the key names of `Bundle.main.infoDictionary` with a fixed list in the code: the keys of `Resources/Info.plist` and the keys that macOS adds. With an unknown key the app makes no XPC session, shows one alert with the ways 2 and 3 of §5.13, and ends. Reason: a copy of the app with a changed `Info.plist` passes the pin, and with a scripting definition it accepts selectors from Apple events (PI-4 [checked]). The check is part of the pinned code. The list has no key that names a class, a nib, a storyboard, a script file or a URL scheme.

### 8.3 Scenes and the life of the app
UI part 2 has each event. The structure:
- One `Window("Ombra", id: "main")`. The first size is 920 x 700, the smallest 860 x 600: the two columns of Connection need this width (E12, UI 0.2). The size and the place are kept between starts: SwiftUI does not do this without the restoration of windows, so `AppDelegate` sets the autosave name of the frame (`main-920x700`), after SwiftUI set its default size (AP-20). A layout with another first size gets a new name, so that a frame of an older layout is not used (E12). The root view shows a gate page, or one of six sections in a `NavigationStack` with four tabs in the toolbar (UI 2.4, 0.2). Help and About have no tab. The toolbar has only the tabs and the main action: a test reads the source for it, because one more item moves the tabs or takes them out of the toolbar. Settings is a section, not a `Settings` scene. This is a difference from the Mac rules, and `CLAUDE.md` says it: the official app has it there.
- The status item is AppKit (`NSStatusItem`, `NSMenu`), because the official app has a real menu. It lives from the start to the end of the app. `NSMenu` items change while the menu is open. Only the switch row and the usage rows are hosted SwiftUI views.
- `LSUIElement` is true. `AppDelegate` sets `.regular` before the window opens and `.accessory` after it closes.
- A start as a login item (`keyAELaunchedAsLogInItem`) opens no window. Each other start, and an open of the running app, opens it. So a user who hid the menu bar icon can always reach Disconnect (OR-6, UX-8). A second process opens the first one and ends (EX-19).
- **Each page has Disconnect while the VPN is wanted** (AP-14): the sections in the toolbar (one round button) or on the page, G2 next to "Try Again" when the service has a fault, and G3 to G5 in one line above the page (`GateBar`). This line also has the problems, because these pages have no notice (AP-16).
- `Navigator` (§8.2) holds the place in the window. Menu commands, status menu and views use it. The kit makes the main menu as a list of values (`MainMenu`), and `Commands.swift` only draws it. The place in use does nothing at a click, in the window and in both menus. `NSMenuItem.usesUserKeyEquivalents` is false before the first menu is made (SE-13).
- No URL scheme, no App Intents, no AppleScript, no other window.

### 8.4 Views
The table of UI 3.1 is the specification of `Wording`, UI 4.3 and 4.4 of `Notice`, and UI 5.2 of `[MenuRow]`. The kit makes all three, so tests read each case without a view. A view has no condition on `phase`: it shows what the kit gives. A test checks it.

Five honesty rules are in the kit, with a test for all combinations (E5):
1. "Traffic is protected." only for `connected`, `lock == ok`, no `oldFlows` and no `problem`.
2. "Internet traffic waits…" never with `lock == broken`, and never with `setupFailed` and a `lock` that is not `ok`.
3. "Connected to…", "Traffic uses the VPN.", and "Connected" and "In use" of Location never with `otherVpn` (XP-1, AP-15). The green of these two words is the green of the headline: only with `lock == ok` and without a `problem`.
4. "Traffic uses the VPN." and "The tunnel works" never with a `lock` that is not `ok` and `dnsFailed` or the DNS mode `system` (SE-3).
5. No text says that the local network is blocked, or that strict mode holds, with `lock == broken` (SE-7). The text of the strict switch then starts with "Strict mode does not hold now." (AP-19).

### 8.5 Look
Palette, glass and accessibility: UI part 12. The numbers are in `Palette.swift`. `check` is the fill of check boxes and radio buttons (`#C9502A` in dark mode): the system draws their mark in white, and white has 4.5:1 on it (AP-22). A test calculates each pair, limit 4.5:1. One helper `glassPanel(cornerRadius:fill:)` with a solid fill below the glass, because glass loses its tint in an inactive window (AP-6).

### 8.6 A service that does not answer (`ServiceView`)
The page G2 (UI part 10) shows for `silent` and for `serviceFault`. It reads three values when it appears and each time the window becomes active (AP-3): the version in `Contents/Info.plist` on the disk, `SMAppService.statusForLegacyPlist(at:)` (works for a normal user, MP-2), and the sysctl `net.filter_state` (readable for a normal user [checked]). `ServiceText` in the kit makes the sentence, the button and the line about the internet from them, the last wish and the state (UI G2). Below its buttons it shows why the last one did not work, and "Disconnect" stays after an unlock that failed (AP-16). It says "still on" only as a possibility, because the word `pf` in the sysctl stays while `pf` is off (LG-1). The command to install again is last, because it needs the internet, and it has no full stop after it (AP-7).

### 8.7 No App Sandbox for the app
A sandboxed app needs a temporary-exception entitlement to find the Mach service. The app has no network code and writes only the diagnostics file that the user asked for, so the gain is small. The README says it.

### 8.8 What the app stores
`UserDefaults`, through `Preferences.swift`: `theme`, `loginAsked`, `exitChangeExplained`, `donateAfter`, and what macOS stores for the window (UI part 13).

**Why this is safe:** another program of the user can write these values (MP-26). None of them can connect, disconnect, open the lock or change a setting of the daemon. The worst case is a wrong theme, a dialog that shows again, or a hidden menu bar icon, which macOS keeps in the same place. macOS also reads own keys for menu items there: the app turns them off (§8.3). Each value with an effect on the VPN is in the daemon, also `connectAtLaunch`. The app stores no place, no list and no part of the account.

### 8.9 The account number in the app (E6)
UI 7.4 has the flow. The security rules:
- Only two places ask for the number, and only for the user who logged in (`account.mine`). The section Account asks after a click. The page G5 shows it by itself, because the user made this account a moment ago and must write the number down.
- **Touch ID or the password** (`LAContext`, `.deviceOwnerAuthentication`) before each use in Account, one time for each visit. "Delete Account" always asks. A visit ends when the section or the window closes, when the app is not active any more, when the display sleeps or the session is locked, and after 2 minutes. An answer that comes later is dropped (SE-9). The time of the prompt itself does not end the visit (UI 7.4).
- **The normal dialog comes only for `passcodeNotSet`.** After each other error of `canEvaluatePolicy` nothing opens and nothing is deleted, and the error shows its text: a program without rights can cause such an error with a sandbox around the app (AN-1). The same is true for an error of the prompt. A cancel shows nothing.
- **The number is never selectable** (SE-8): `NumberText` has `.textSelection(.disabled)`, because the setting of a view around it would count too (AN-6). Only the button and, on G5, Command-C copy it, with the rules below.
- In Account, the number is a value of `AccountAccess`, which the page has in one `@ViewState` value. Only "Show" keeps it there, until the end of the visit. On G5 it is one `@ViewState` value of the page, until the page goes. Swift cannot set the bytes of a `String` to zero, so this is not a guarantee.
- `AccountAccess` watches the events that end a visit, so a test can send each of them (AN-4). The app writes no log at all (AN-9).
- Clipboard: `.currentHostOnly`, the types `org.nspasteboard.ConcealedType` and `TransientType`, cleared after 60 s and at the end of the app if `changeCount` is the same.
- The two web pages have the number in the fragment of the link, which the browser does not send to the server but keeps in its history. The host is a constant in the code. `NSWorkspace.open` gives the link to the default browser. The text next to the button says it.

## 9. Security
### 9.1 Threat model
| Attacker | What we protect | What we do not protect |
|---|---|---|
| Network attacker on the path | Content and destinations: QUIC or TLS to a relay with a pinned certificate, WireGuard to the exit. No spin bit | They see the relay address, the time and the volume. They can block the tunnel. In Speed mode they see that it is WireGuard, and which exit server it is for. The relay handshake is post-quantum if the relay takes it (C1, T13) |
| Hostile Wi-Fi (DHCP option 121, false routers, false "local" ranges) | With the lock: `pf` blocks each packet that is not in the tunnel, and public ranges are never "local". A network that drops all relay packets cannot remove the lock (§5.7.6). [owner T22] | Without the lock: nothing. The network can take single destinations out of the tunnel with its routes, and it can answer the names, as with the official default. Denial of service. In default mode the private ranges are open, as in the official app: the network can reach the Mac and see its local traffic. Strict mode closes them |
| Local process of the same user, no root | Cannot send its own messages (pin), cannot read the state folder, cannot change rules. So it cannot get the account number from the daemon | Can quit or imitate the app, read the clipboard in the 60 s after a copy, read the browser history, or click in the app if the user gave it Accessibility rights (MP-26). Touch ID stops the click on the number, except on a Mac without a password (§8.9) |
| Other local user | Gets no connection while another user is at the screen (console check). At the screen: never gets the account number, and cannot delete the account (N14) | Uses the same tunnel. At the screen, this user can disconnect, change settings and log out for all users |
| Local administrator or root | Nothing | They can do all |
| A hostile process of the user during an install with `sudo` or Homebrew | Nothing | It can change files before root reads them, so it can get root (MP-28) |
| Thief of a powered-off Mac | FileVault protects the file. The README tells the user to turn it on | Without FileVault the account number is readable |
| Malicious relay | Does not see destinations or content. Parsers run in the sandbox with memory tagging. A relay that sends nothing cannot remove the lock | Sees the real IP address, time and volume |
| Malicious exit | Does not see the real IP address. Cannot start a flow to the Mac | Sees destinations and all traffic that is not encrypted. With 20 packets that nobody asked for, and no answer before them, it can make the daemon drop the lock in default mode until the next try (§5.7.6). It gains something only together with the local network |
| Attacker who controls the daemon through a parser bug | Cannot read files of the user, the arguments of other processes, the NVRAM or the serial number of the Mac. Cannot start a program except `pfctl`, which is in the same profile. Cannot leave a link, a pipe or a file that nobody can delete in the state folder | Can open the firewall, change routes and DNS, and read the account number (MP-14) |

### 9.2 Checklist
| Item | How it is met | How it is tested |
|---|---|---|
| No new traffic outside the tunnel while the lock is `ok` | Rules §5.7.3, routes §5.5 | T1, T2, T5 to T7, T22, T23 |
| The state never claims more than the last test | `lock`, `oldFlows`, the five rules of §8.4 | Unit tests for all combinations, T4, T10 |
| Only a proof of §5.7.6 removes the lock: a counter of `pf`, no self-test and no tunnel, or loads that fail with rules that do not fit the device | §5.7.6 | Scripts of `Control`: 60 s without a packet never calls `pf_clear`. The property test of `Machine` names the proof of each removal. T7 with a blocked relay |
| No gap without a route while a device is replaced | N13 | `FakeSystem`: with a broken lock, no moment between two calls has the wish on, a device and no `/1` route |
| Strict mode: no connect without a proven lock, and no opening except by the user | §4.4.1 | Property test of `Machine`, scripts of `Control`, T1 |
| Default mode: a broken lock never stops the VPN | §4.4.1, §5.7.6, and one new start if `pfctl` does not work in the profile (§5.12) | The same, with a fault at each call of `System`. No rule of ours stops the present device for longer than 3.8 s, if `pfctl` can remove it |
| Disconnect works after each fault, except a fault of the pin call (§9.4 item 10) | Recovery mode, listener before sandbox and core | Scripted tests, T14 |
| The wish ends at a restart, except with the kill switch | §5.9 | Unit test with another boot ID, T3 |
| No DNS to a local resolver while the lock is on | Ports 53 and 853 are blocked before the local ranges. Custom servers are public addresses (N4) | Unit test, T6 |
| No packet with a foreign source in the tunnel | The kernel refuses it from a normal socket (PV-2). For raw sockets of root: reader filter, rule `ombra-src` | Unit test, T6 |
| Daemon traffic cannot loop | Rule `ombra-loop` | The counter stays 0 in T7 |
| No program shares the exception | Numeric group 28514 without members. No `SO_REUSEPORT` in core and daemon | A test searches the source |
| Only our app gives commands | `cdhash` pin, console user, `BundleCheck`, fail closed. No URL scheme, no scripting | T16, unit test for a pin error |
| The account number leaves the daemon only in one reply, and only to the user who logged in | §5.10, §7.3 | Each state, push and log line with a test number, for each command. The commands with another user ID. T16 |
| No normal copy of the number | §8.9 | A test searches all of `Sources/Ombra` for `.textSelection`: only three files can have it. T28 |
| A damaged settings file does not open anything | §5.9 | Unit test with each kind of damage. Property test: no part L or O |
| Nothing sends the account to another host | No command for it. The search of §5.1. The core refuses `url_override` (P17) | That search, a test that no field of `set` reaches the API address |
| Small command set, typed values | §7.4, `deny_unknown_fields`, size limit | Codec tests, C test of the shim |
| Files | 0700 folder, 0600 files, safe open without links, atomic writes | Unit test |
| No root code in `/Applications`, no user file in a root script | Layout §13.2, script rules §13.3 | `lsbom` and script checks in the build |
| Sandbox | §9.3, status and effect checked, fail closed | Profile tests with the exact list of open operations, the first install |
| Hardened runtime, no dylibs | `codesign --options runtime`. `otool -L` lists only system libraries | Build check |
| Memory tagging | Entitlements `com.apple.security.hardened-process` and `.checked-allocations` on both binaries (MP-27) | The daemon logs if a `malloc` pointer has a tag |
| No core dumps | `HardResourceLimits` Core 0 | plist check |
| No secret in logs | §5.11 | Unit test with a test account number in each event type, and a search for the field `text` in the source |
| Crates without advisories | `cargo deny` for `aarch64-apple-darwin` in `test.zsh` | Before each release |

**What the new scope opens, and the limit of each point:**
1. `accountNumber`: a reply only to the pinned app of the user who logged in, while this user is at the screen (§5.10, §7.3, §8.9).
2. Open local network by default (E4): the DNS rule stays in front, and public ranges stay blocked.
3. Other tunnel devices pass in default mode: only `utun` devices that exist, by name. Only root makes such a device.
4. Custom DNS: the server of the user sees the names. Typed public addresses, host routes only into the tunnel.
5. SNI host: it changes only the name in the handshake. The relay certificate is pinned, so it cannot send the tunnel to another server.
6. Plain WireGuard in Speed mode: a new parser path of the core with network data, in the same sandbox.
7. More text from the API reaches the app (names, links). The app shows it with `Text(verbatim:)` and opens a link only if it starts with `https://`.
8. `log` gives the log to the user. §5.11 says what is never in it.
9. The detailed log has addresses and places (N15). It is off by default, only root can read it, and it leaves the daemon only after the user set a check box, and only to the user who logged in (§5.11).

### 9.3 Seatbelt profile (`daemon/sandbox.sb`)
**The file is the source of its text**, with a comment at each rule. This document has no copy of it, so there is no second text that can differ: `sandbox.rs` takes the bytes of the file with `include_str!`, and the profile tests and `test.zsh` use the same file.

`sandbox.rs` finds `sandbox_init_with_parameters` with `dlsym`, gives the text and the parameters `STATE` and `SERVICE`, and checks the result. The result 0 is no proof, because the function is not public. So it then opens `/sbin/pfctl`, which each user can read and only the profile denies: the answer must be `EPERM` (IN-V3). A missing symbol, a result other than 0 or another answer is a fault (§5.2.1).

- `(deny default)` of version 1 leaves many operations open. The second rule of the file closes those that help an attacker (IN-1, IN-V4). A test compares all open operations with an exact list of names, so a macOS update that adds one makes it fail (code-pre-sandbox PS-6).
- `pfctl` inherits the profile (§5.7.1). A child cannot leave the process group, because `setsid`, `setpgid` and `posix_spawn` are denied: with its flags, `posix_spawn` makes a new group without the other two (IN-2, code-pre-sandbox PS-2).
- In `STATE`, all except normal files is denied, also each change of mode, owner, access list, flags and attributes, and a delete or rename of `STATE` and `core` (IN-3, L6). `open_extended` and `umask_extended` are denied too, because they set the group and the access list of a new file (code-pre-sandbox PS-4).

Tested here as a normal user [checked]: the rules and `/etc/pf.conf` pass `pfctl -n` as a child in this profile. The denials above work, also for `/etc/hosts`, `/sbin/route`, other processes, the NVRAM, the serial number, a TCP listener, a signal to another process and other Mach services. Both system sockets, file writes, the record lock, name lookup, power messages and the check-in of our service work.
Not proven: the `utun` connect, address and route writes, dynamic-store writes, `/dev/pf` in the child, which the daemon starts with `fork` and `execve`, a real wake message, and the pin of another process with a real launchd job, all as root. [P8] [install]
Fallback, if `/dev/pf` does not work in the child: `(allow process-exec (with no-sandbox) (literal "/sbin/pfctl"))`. Then §9.1 and §9.4 must say that an attacker in the daemon can read settings files of the user.
The core works in the profile without a new line [checked, BP]: its start, changes of the settings, a log out, the write of `core/config.json`, and its 27 tunnel tests over loopback (QUIC, UDP and TCP/TLS). `test.zsh` repeats the tunnel tests (§13.3). The part as root is open (PL-18).

### 9.4 Residual risks
The README has the same list.
1. One root process reads network data. A bug there can open the lock. The official app has less privilege in its network process.
2. In default mode the lock is a best effort. If it does not work: a program that binds to Wi-Fi, and routes that the network sends, can go around the VPN; connections from before the connect stay outside it; the resolver of the network sees the names if our DNS service does not become primary or in the DNS mode `system`; and if a device is replaced by one with the same address, traffic goes direct for some milliseconds. The app says "Routing only" and "nothing stops leaks".
3. Open user-space flows can continue after a connect, also in strict mode (§6.11).
4. After a restart the VPN is off by default. With the kill switch and FileVault, macOS uses the network before the first password (§6.2).
5. `pf` is not API. macOS ignored `pf` rules after a system update in the past (MT-24). The self-test finds this, but cannot repair each case. One case: another root program sets `set skip` on the physical interface. The lock then stays `broken` until `sudo pfctl -f /etc/pf.conf` (LG-8).
6. `pf` does not see bridged virtual machines, programs with access to `/dev/bpf*`, and Apple programs with a private network channel (MT-40). A translation rule with `pass` in another anchor also goes around the lock (LO-10, T23). The kernel always permits co-processor and management interfaces (MT-27).
7. The Wi-Fi chip can send keep-alive packets for a connection from before the connect, also during sleep (MT-27, not proven).
8. The daemon turned off in Login Items, or safe mode: no VPN and no lock after the next restart (MT-25, likely).
9. iCloud Private Relay is a special case in the kernel (MT-16). Until T4 is done, the README tells the user to turn it off.
10. The sandbox call is deprecated. If Apple removes it, the daemon goes to recovery mode. If a macOS update breaks the pin call, the daemon ends at each start, and Disconnect does not work: a restart opens the Mac in default mode, the ways 2 and 3 of §5.13 in each case.
11. On a Mac with a hostile process of the user, no install with `sudo` or Homebrew is safe (MP-28).
12. The self-test, the pin and the count of old flows depend on code of Apple that is not public.
13. If a relay does not take the post-quantum key exchange (C1, T13), its handshake uses X25519. A recorded handshake could then be opened in the future.
14. Ombra cannot lock the Mac before the first network comes, because a connect needs a network (N8), as in the official app. To be covered from the first packet of a new network, connect before you leave a good one and keep the VPN on, or use the kill switch.
15. After a crash of the daemon, macOS writes a report with the registers and the stacks of each thread, and sends it to Apple if "Share Mac Analytics" is on (§5.10). The daemon holds the account number, the token and the key in its memory. The README tells the user to turn that setting off. No test shows what such a report of the daemon holds.

## 10. Privacy
### 10.1 Hosts
| Who | Host | When |
|---|---|---|
| Daemon | `v1.api.prod.obscura.net` (built-in address `66.42.95.12`) | Login, account creation, trial question, account info, lists, tunnel setup, key registration |
| Daemon | `crimsonlance.net`, the backup API host of Obscura | Only if the first host fails |
| Daemon | Entry relays from the API list, UDP and TCP. TLS name `example.com`, or the SNI host of the user | Relay race and tunnel. In Speed mode also the endpoint that the API gives |
| Daemon | `192.0.2.1`, `2001:db8::1` (documentation addresses) | Self-test. `pf` blocks them. If `pf` is broken, one empty packet leaves |
| macOS (`mDNSResponder`) | Lookup of the API names | Disconnected: at the local resolver. Connected: in the tunnel. Connecting with the lock on: blocked |
| App | none | |
| Browser | `obscura.com` (check, payment, configurations, DNS help, terms), the page of an exit server, the pages of the Ombra project and its donation links | Only after a click. The payment and configuration links hold the account number |

API calls go outside the tunnel, also while connected. Obscura sees the real IP address with the account, as with the official app (UA-11). The User-Agent is `Ombra-Mac/<version>`.
The switch "Use the referral of the Ombra developer" is on by default at account creation (EX-108). It links the new account to the account of the developer at Obscura. The README says it.

### 10.2 Data at rest
The state folder (§5.9) holds the account number, token, key, lists, pins, settings and log. Only root can read it. The app stores the values of §8.8. A log out deletes the account data, the pins, the last places and the detailed log.
The names of the hosting companies (EX-203) are a table in the core. Neither the daemon nor the app makes a request for them.
There are no analytics, no crash reporter, no update check and no log upload. A diagnostics file goes only to the place that the user chooses.

## 11. Performance
### 11.1 In version 1
The choices of F9, plus: short `pf` rules with `quick`, and `keep state` for the tunnel and the relay sockets, because `pf` runs two times for each tunnel packet (PF-28).
No system change for an equal config (§5.3.5). The state comes by push. The release profile of the core (PF-10).

- `ProcessType` Interactive is necessary: without it, launchd holds the job at utility priority (PF-17).
- The data thread has the class `USER_INITIATED`. Without it, programs that use all cores delay the packets by some milliseconds, and by some 100 ms if they have this class themselves (PF-19). The line `data thread` of `ombrad.log` must have `priority=37`.
- One thread carries about 1.8 Gbit/s up and 1.5 Gbit/s down in the lab, without `utun` and `pf` (PF-1, estimate).
- Idle target, connected and with no window: 1 to 2 wakeups each second (estimate). The app asks for `traffic` only while its window is open (§7.4.5), so a closed window costs the app no poll. The 5 s look adds 0.2 and starts `pfctl` two times (about 8 ms, estimate).
- In default mode, each packet of the local network walks the rules, because they keep no state (N1). T11 measures the cost for a large copy to a file server.
- Memory tagging costs 0 to 4 % CPU (PF-29, estimate).
- The limit of the window by delay (core patch P59) goes off for 2 to 16 s after each short dip of the rate of the link, and Wi-Fi has such dips all the time. Core patch P64 keeps it on: in the lab model the ping during an upload with dips is 30 ms in place of 41 to 185 ms. But on a link with much jitter it costs 24 % of the rate, so it is behind the cargo feature `delay-cap-dips` and off, as C2 (PF-36). The daemon of 0.1.1 has the behaviour of build 9 there.
- After a sleep of more than 20 minutes the tunnel is dead at the wake, with no 2 s of probes (core patch P65, PF-38).
- A Connect waits about 1.7 ms for the file of the wish, not 7.8 ms, and a late signature of a Wi-Fi join starts no second test of the lock (PF-39).
- While the tunnel is full, the socket of the `utun` holds the packets of 2 ms, not 64 packets (§5.4, PF-34). The send queue of the core keeps at least 4 packets, not 20, and its limit of the window by delay works from 0.5 Mbit/s, not from 4 Mbit/s (core patch P63, PF-35). In the lab model, the ping during an upload is about 81 ms in place of 160 ms on an uplink of 10 Mbit/s, 45 ms in place of 56 ms on 50 Mbit/s, and 133 ms in place of 465 ms on 3 Mbit/s, with the same rate (4 flows, 2 or 3 runs in turn, estimates, idle 44, 23 and 66 ms). From about 330 Mbit/s nothing changes. The model has no real `utun`: T11 measures it.

### 11.2 Waits for a measurement
| Change | Expected gain (lab, estimate) | Condition |
|---|---|---|
| C2: a QUIC socket that is connected to the relay (core patch P62, feature `connected-udp`), and up to 10 packets for each send | 44 % less CPU for each GB up, 9 % down (lab). On Wi-Fi 13 % and 11 % | On Wi-Fi the ping during an upload was worse (PF-32). The protections are in the patch: `ENOBUFS` becomes `WouldBlock` (PF-25), no socket error ends the tunnel (PF-26), an address change makes a new socket (PF-27) |
| Writer thread for `utun` | Not known | T11 |
| A largest pending value of 16 in place of 64 (`MAX_PENDING`) | Only above about 85 Mbit/s, where the rule of PF-34 gives more than 16: 64 packets are 1.6 ms at 400 Mbit/s, 16 are 0.4 ms. In the lab model the difference is inside the noise | T11: speed and CPU with 16 and 64. A small value costs more wakeups of the kernel |
| A wakeup of the reader when the tunnel has room again, in place of a look each millisecond. The send queue can then hold 2 ms of data, not 4 ms | About 2 ms of ping during an upload (lab with a queue of 2 ms and the look each millisecond: 2 ms at 50 Mbit/s, inside the noise at 300 Mbit/s) | It needs one more patch of quinn-proto. Only if T11 shows that the wait for room is a large part of the delay |

Rejected with a measurement: CPU flags, private batch calls, PGO, another cipher order, another allocator (PF section 8), `LegacyTimers` and exact timers (PF-30), fewer ACKs of the relay and small packets that wait behind large ones (PF-33).

### 11.3 How to measure
- **Lab** (no root): `scripts/lab.zsh ab <ref> 5 lab::bench::bench_padding` in the Ombra repo. It compares two builds of the core. It has no utun and no `pf`.
- **T11** (owner, root): CPU seconds for each GB and ping at 500 Mbit/s and at full speed, with the lock on. Vary one value for each series. Also the app: memory from `footprint` after the start, with the menu open, and 1 minute after the window closes; wakeups from `powermetrics` in 10 idle minutes, connected and disconnected. Also a large copy to a file server with the VPN on and off.
- **A/B against the official app** (owner): same city, same time, 5 or more runs in turn, one app connected at a time. Record download, upload, ping under load, and the CPU seconds of `ombrad` against the official extension for 1 GB. Quit Ombra and unlock before each official run, because our `pf` rules also change the numbers of the other app.
- Sizes of version 0.1.0, all estimates: app 2.6 MB with the licence texts, stripped daemon 6.8 MB, package 4.5 MB.
- Targets, all estimates: daemon memory below 20 MB, app memory below 60 MB with the window open, 0.5 of one core or less at 500 Mbit/s. The app had about 80 MB of RSS in a short run with its window open. RSS is not the value of `footprint`, so T11 must measure it.

A result goes to `docs/research/device-test.md`. No speed text goes to the README before the A/B.

## 12. Dependencies
**Daemon.** New crates against the lock file of the core: **none**. Direct dependencies, all already in the tree:

| Crate | Reason |
|---|---|
| `obscuravpn-client` (path `../core/rust/obscura-core`, feature `relay-pq`) | The core |
| `obscuravpn-api` (git, the revision `e94483e` of the core) | Types `AccountId`, `AccountInfo`, `OneExit`, `OneRelay`, `ExitList` |
| `tokio`, `bytes` | The `Os` trait uses them |
| `libc` | System calls, most struct layouts, `getentropy` for the account number |
| `rustls` | Installs the process provider, which the API client needs |
| `serde`, `serde_json` | IPC, settings, the value of the block lists |
| `tracing` | The log subscriber |
| `cc` (build only) | `xpc_shim.c` |
| `tokio` with `test-util` (tests only) | The paused clock of §14.2. The core asks for `full`, and `full` does not have it (BP-14) |

System libraries: `libSystem` (XPC, dispatch, `sandbox_init_with_parameters` through `dlsym`), CoreFoundation, SystemConfiguration, IOKit.

**App.** No Swift package. Frameworks: SwiftUI, Observation, XPC, ServiceManagement (login item, service status), AppKit (status item, Dock icon, clipboard, links, save panel), LocalAuthentication (Touch ID, EX-122), UserNotifications (two events, EX-184, EX-185).

Not used, with the reason: `system-configuration`, `pfctl`, `block2`, `objc2` (F4, MT-32), `zeroize` in our code (§5.10), a date crate (N10), Sparkle (UA-28). `tun-rs` is in the tree of the core, and the daemon does not call it.

## 13. Build, signing, packaging, release
### 13.1 Repo
```
Ombra-Mac/
  CLAUDE.md   AGENTS.md -> CLAUDE.md   README.md   LICENSE   .gitignore   .gitmodules
  Package.swift
  Sources/OmbraKit/        Sources/Ombra/{App,StatusItem,Views,UI}/        Sources/OmbraShots/        Tests/OmbraKitTests/
  core/                    git submodule: the Ombra repo at 1fd722f (E8). Used: core/rust/
  daemon/                  Cargo.toml Cargo.lock .cargo/config.toml rust-toolchain.toml rustfmt.toml build.rs sandbox.sb csrc/ src/
  fixtures/                ipc.json (tests of both languages), pf/*.conf (the forms of the rules)
  packaging/               scripts/{preinstall,postinstall} hardening.entitlements ombra.rb.in test/run.sh
  Resources/               Info.plist AppIcon.icns Licences/
  scripts/                 see 13.3
  docs/                    DESIGN.md LIVE-TESTS.md research/ review/ screenshots/ banner.png icon.png
  build/                   not in git
```

**A file is the source of its text** (SM-15). This document keeps the reasons and a link:

| Text | Source |
|---|---|
| Rules of the lock (§5.7.3) | `fixtures/pf/`, five forms. A test compares them with the output of `pf.rs`. §5.7.3 shows the largest one |
| Seatbelt profile (§9.3) | `daemon/sandbox.sb` |
| Messages (§7.4) | `fixtures/ipc.json`, with an example of each one, wrong ones, and the truth table of the hosting rules |
| Package scripts, plist of the daemon (§6.1, §13.2) | `packaging/scripts/preinstall`, `postinstall` |
| Cask (§13.6) | `packaging/ombra.rb.in` |
| Owner tests (§14.4) | `docs/LIVE-TESTS.md` |
| Texts of the app (§8.1) | `Sources/OmbraKit`. UI part 11 has each one with its reason |

`fixtures/pf/`: `base.conf`, `tun.conf` (strict mode, without and with a device), `default.conf` (tunnel, other devices, local network), `default-nolan.conf` (the same with `lan` off), `default-base.conf` (local network, no device).

**The submodule.** It holds the full Ombra repo, but the build reads only `core/rust/`. Nobody changes a file in it. A new core means a new pinned commit, the crate check of `test.zsh`, and all Rust tests. The build script of the core writes no file into its folder as long as two environment variables are absent (`build.rs`), so the submodule stays clean. Cargo writes to `daemon/target`.

### 13.2 Installed files
| Path | Owner, mode |
|---|---|
| `/Applications/Ombra.app` | root:wheel 0755 |
| `/Library/PrivilegedHelperTools/app.ombra.mac.daemon` | root:wheel 0755 |
| `/Library/LaunchDaemons/app.ombra.mac.daemon.plist` | root:wheel 0644 |
| `/Library/Application Support/Ombra/` | root 0700, made by the daemon. Its group is the one of the folder above it (`admin` on this Mac): with the mode 0700 the group has no access, and the daemon checks only the owner and the mode |

During an install, `app.ombra.mac.daemon.new` is next to the daemon (§6.1). Each uninstall also deletes it.

The plist is a here-document of `postinstall`: `Label`, `Program`, `MachServices`, `RunAtLoad` true, `KeepAlive` true, `ProcessType` Interactive, `Umask` 077, `HardResourceLimits` Core 0. No `EnvironmentVariables`, no `StandardErrorPath`, no `EnableTransactions` (MP-20), no `ExitTimeOut` (§5.12).

### 13.3 Scripts
| Script | Work |
|---|---|
| `scripts/build.zsh` | App, daemon, package, in this order (§13.5). `--app` builds only the app. `SIGNED=1` stops without the signing identity, `SIGNED=0` never uses it (agents), another value stops |
| `scripts/test.zsh` | One line for each of its 23 checks. Swift tests, the keys of `Info.plist`, Rust tests with the profile tests, C test of the shim, `cargo fmt`, `cargo clippy`, `packaging/test/run.sh` (package scripts, script rules), the rule for `sudo` in all files of `scripts/`, `install.zsh` with false programs, the syntax of the cask, `pfctl -n` on `fixtures/pf`, `plutil -lint`, no `SO_REUSEPORT`, no personal data, no open work in the text. With the core: equal crate versions in both lock files, the tunnel tests of the core in our profile (below), `cargo deny` with a second check for the `quinn-proto` copy, licence texts equal to a new run, a clean submodule at the end |
| `scripts/licences.zsh` | Makes `Resources/Licences/` from the crates of the Mac build, offline. The format (BP-15): one `.txt` file for each licence text. The file name is the title in the list, the first line is the list of the crates that use it, then an empty line, then the text. The texts of Ombra and the core have the same form (EX-196). A crate with the option Apache-2.0 is only on the Apache page |
| `scripts/install.zsh` | Install or `--uninstall` from the repo |
| `scripts/release.zsh` | Release and cask. Only after the owner says yes |
| `scripts/make-icon.swift` | App icon, and one PNG that shows all menu bar shapes |
| `scripts/make-signing-identity.zsh` | The MegaGlass script with `CN=Ombra`, `O=Ombra`, `~/.config/ombra-mac/`, and two more traps: Ctrl-C must not leave the private key in a temporary folder (D11) |
| `packaging/scripts/preinstall`, `postinstall` | §6.1. `packaging/test/run.sh` runs them in a false root with `PATH=/nowhere`, so a program without its full path fails |

**The tunnel tests of the core in our profile** (BP-9). `test.zsh` builds the test program of the core with `cargo test --manifest-path core/rust/obscura-core/Cargo.toml --lib --no-run --offline --locked` and `CARGO_TARGET_DIR` outside the submodule. It then starts this program with the filter `quicwg::` in `sandbox-exec`, with the text of `daemon/sandbox.sb` and two more lines: `(allow process-exec file-read* file-map-executable (literal "<the program>"))` and `(allow network-inbound (local tcp "localhost:*"))` for the test relay. The two lines are only in `test.zsh`, never in `sandbox.sb`. One test runs without the second line first and must fail: so the profile is on.

Rules for root (PI-2). A `#!/bin/zsh` script reads `~/.zshenv`, so each process of the user could get root at the next `sudo` script:
1. `preinstall` and `postinstall` are `#!/bin/sh`, set `PATH=/usr/bin:/bin:/usr/sbin:/sbin`, and use absolute paths.
2. No zsh script runs as root. Scripts run as the user and call `sudo` only for single programs with absolute paths.
3. `test.zsh` checks both rules.

`install.zsh <package> <sha256>`: the owner gives the hash, copied from the release page or from the output of the build. Without it the script stops. Four `sudo` calls: `/usr/bin/install` to the copy `/private/var/root/Ombra-install.pkg`, which only root can open, `/usr/bin/shasum` and `/usr/sbin/installer` on this copy (PI-12), and `/bin/rm` of it at each end of the script. After an error it prints the ways out of §5.13. `--uninstall` stops while Ombra runs, and asks one time if it must also delete the state folder and the app preferences.

### 13.4 Build settings
- `daemon/Cargo.toml` repeats what Cargo reads only from the root crate (CB-29): `[patch.crates-io] quinn-proto = { path = "../core/rust/quinn-proto" }` and `[profile.release]` with `lto = true`, `codegen-units = 1`, `panic = "abort"`. Without the patch the core does not compile, so the fault is loud.
- The core has the crate types `cdylib`, `lib` and `staticlib`. Cargo makes all three for a dependency, which costs only build time. A crate with the core as its dependency builds and links offline with LTO in about 2 minutes on this Mac (estimate) [checked, BP].
- Each crate of `daemon/Cargo.lock` has the version of the lock file of the core, because that file has the security updates (UD-10). `test.zsh` compares them. Exact versions in `Cargo.toml`.
- `cargo deny --config ../core/rust/obscura-core/deny.toml` uses the exceptions of the core. There is no second list (BP-14). A new exception needs the yes of the owner, in the Ombra repo.
- `daemon/.cargo/config.toml` sets `MACOSX_DEPLOYMENT_TARGET = "27.0"`. Without it the target is macOS 11, and clang treats the pin call as a symbol that can be absent (CI-17).
- `daemon/rust-toolchain.toml` pins 1.100.1. The core builds with it (CB-24), and the lab used it. The scripts set `RUSTUP_AUTO_INSTALL=0`. A person runs `git submodule update --init` and `cargo fetch --locked` one time.
- App: `swift build -c release -Xswiftc -Osize`, SDK 27.3. Do not pin SDK 26.5 (MC-4).
- `Resources/Info.plist`: `LSUIElement` true, `LSMinimumSystemVersion` 27.0, `NSSupportsAutomaticTermination` false, `NSSupportsSuddenTermination` false, no URL types. `test.zsh` compares its keys with the list of `BundleCheck`.

### 13.5 Signing and package
1. Build and sign the app: hardened runtime, `packaging/hardening.entitlements`. Read its `cdhash`.
2. Build the daemon with `OMBRA_APP_CDHASH`. Sign it with `--identifier app.ombra.mac.daemon`, the same options.
3. Put `preinstall`, `postinstall` and the daemon binary in one folder. The binary has the name `app.ombra.mac.daemon` there and is a normal file, not a link. `pkgbuild --component Ombra.app --install-location /Applications --scripts <folder> --identifier app.ombra.mac` makes one component package. There is no `distribution.xml` (SM-13).
4. `pkgutil --expand`, and make `<bundle-version/>` empty in `PackageInfo`. Else Installer keeps a newer app and writes an older daemon, and the pin then refuses the app (PL-13). Write the archive `Scripts` again with `cpio` and the owner 0:0, then pack with `xar --distribution`. Not `pkgutil --flatten`: it puts the account name of this Mac into the package (SP-5, SP-6). [install]
5. Checks that stop the build: the hash in the daemon is equal to `codesign -dvvv` of the app. `lsbom` shows only `./Ombra.app` and an entry `.` with mode 0, so the install changes no system folder. `minos` is 27.0. `$HOME` is not in the binary. The versions agree. Each entry of `Scripts` belongs to 0:0, and the table of the package has no user, group or ID. The daemon is not a stub: the API host of the core, the name of the anchor and the sandbox call are in the program.

The package is not signed. Finder blocks a double click. `brew` and `installer` do not use Finder. The README tells this.

**The signature is not a security control.** The controls are the `cdhash` pin, the root-only paths and the SHA-256 of the package. The self-signed identity gives a stable name in Login Items and perhaps keeps "Launch Ombra at login", Touch ID and notifications across an update (D11, O-17).
An agent can do all of this with ad-hoc signatures: the pin also works for them (MP-24). Only the owner can use the signing keychain, run `sudo`, log in to the service, and publish.

### 13.6 Version and release
- Semver `0.x.y` in `Resources/Info.plist`. `CFBundleVersion` goes up by 1. `daemon/Cargo.toml` must have the same version. Tag `v<version>`.
- Release: clean tree and submodule, `test.zsh`, signed package, `SHA256SUMS`, GitHub release, cask. Ask the owner before the tag, the push and the tap.

**The cask** is `packaging/ombra.rb.in`. `release.zsh` fills in the version and the hash of the published file, and writes the full file into the tap. Reasons:
- `uninstall` stops the job, quits the app, forgets the package and deletes the daemon. It has **no** `--cleanup`: Homebrew runs these steps also at an upgrade, and the lock must stay closed (§6.9).
- `zap` also flushes the anchor with `/sbin/pfctl`, because the daemon is gone then, and deletes the state folder and the app preferences.
- `caveats` has the ways out of §5.13, and says: before an uninstall, disconnect, then log out.
- It needs arm64 and macOS 27 (`:golden_gate`).

### 13.7 README and CLAUDE.md
The README has these points, in the order of the Mac rules:
1. What it is: the features against the official app (§1.1, same words), with "independent, not made by Obscura".
2. Known limitations: the rows "Worse", "Not known", "Not tested" and "Unknown" of §1.1 (also PPPoE and networks with only IPv6), and §9.4. **There is no post-quantum exit tunnel, and no test shows yet that the relays take the post-quantum handshake.** Also: application firewalls ("permit `app.ombra.mac.daemon` for all connections"), iCloud Private Relay off, other VPN apps, virtual machines and containers, "after a macOS update, connect one time and look at the lock line".
3. Where an owner rule makes a difference to the official app: no update check (`brew upgrade ombra`), no web view, no URL scheme, no support by Obscura.
4. Network behaviour in short: what default mode and strict mode do, VPN off after a restart, the kill switch, padding on by default.
5. Install: only `brew install turtlecute33/tap/ombra` (the full name, because of tap trust, MP-21) or `sudo installer -pkg … -target /` after a check of the SHA-256. A double click does not work.
6. Uninstall in `<details>`: Homebrew, the commands for a direct install with `--cleanup` first, how to delete the account number, the ways out of §5.13.
7. Privacy: §10, the hosts, API calls outside the tunnel, the links with the account number, the referral switch, "a copy of the number stays on this Mac", the detailed log.
8. New Mac: "On the new Mac, log out, then log in again. This makes a new device key." Several users on one Mac: only the user who logged in can see the number, delete the account or use the detailed log. Each user at the screen can disconnect and log out.
9. App size, memory use, the reason for no App Sandbox.

`CLAUDE.md`: the Mac rules by reference, then the differences: macOS 27, arm64, the `ViewState` alias with SDK 27.3, `.pkg` and not DMG, no Keychain, no App Sandbox, Settings as a section of the window, an AppKit status item, no root by agents, no zsh as root, the submodule. One rule more: "never `.textSelection` on a secret".
The release has a check list: each "the README says" of this document is in the README.

## 14. Tests
### 14.1 Rust unit tests (no root, no network)
443 tests. The name of each test is a sentence that says what it proves.

| Module | Tests |
|---|---|
| `protocol` | Each command, reply, push and state of the fixture, each wrong request and each wrong value. An unknown field in each command. Each check of §7.4.4 with good and bad values. `Place` in its four forms, the same table for exits and relays. The truth table of the hosting rules in the fixture against the predicate of the core, and `with` for each pair of an old and a new rule. `Settings::read` with garbage, a cut file, a wrong type in each field, and a refused DNS server together with `strict: true`: strict stays on. The account number has no `Debug` text, and only `accountNumber` serializes it. `random`: 20 digits, right check digit |
| `ipc`, C test of the shim | The contract of §7.2, the user ID of the peer, the pin with the real code requirement, requests, replies and pushes through one process |
| `pf` | The five forms against `fixtures/pf`, each passes `pfctl -o none -nf -`. The parts O and L are absent in strict mode, no redirect passes in any form, and the IGMP rule is the first one of part L. The exact arguments of each command. The parsers: token, first rule, translation rules with `pass`, labels, and an error for each other text. The self-test and the test of the own packets with each result. A child that hangs, that writes without an end, that needs too long: the time limit of one run and of a sequence |
| `machine` | Each row of §4.4.1 in both modes: the exact calls. The four cases of §5.3.5, also a placeholder with a block-list address. Replace: the new device opens first, one address on two devices never happens, an error keeps the old device without a sender and with its routes. With a broken lock, no moment between two calls has the wish on, a device and no `/1` route. With an empty anchor, a load that fails refuses no device. A switch of `strict` or `lan` does not flush, and a fault that stays does not flush again. A wrong kernel value starts the lock at once. A translation rule is a broken lock. A failed DNS publish keeps the device and gives `Fault::Dns`. In default mode, an error at each `pf` call still gives a device, routes and a reader. §5.7.6: each of the four points, with the rules that must go and those that must stay, and the lock comes back at `set_interface`, at a new device, at a connect and after 1, 5 and 30 minutes. A new `utun` of another program loads the rules again, also without a notification |
| `machine`, log | For a fault at each call of `FakeSystem`, a subscriber gets one line with this step. The same fault in ten ticks gives one line |
| `machine`, property test | Random events, modes and faults, 16 walks of 5000 steps. After each step: rule 2 and rule 4 of §4.4.2, no old state is open while the lock is `ok`, no DNS key names a closed device, each flush had a reason, each removal of rules had a proof of §5.7.6, and in default mode a tunnel exists if only `pf` fails, and no rule of ours stops it for longer than the fast repairs. A start with a damaged settings file never loads part O or L |
| `files` | The table of `wanted` in §5.9, with another boot ID and with a boot ID that cannot be read. A stop after the first of the two writes of the kill switch, in both directions, then a start with another boot ID. A damaged `killSwitch`, also without a wish. `login-user` and `open-start`: stored, damaged, absent. An access list on the folder. A refused config, lock file and log. A link, a pipe, a folder, two links and another owner in place of each file. What a log out resets, deletes and keeps |
| `main` | Start order for each kind of folder and wish: with the wish on, `pf_load` is the first system call, with the stored `lan`. With `open-start` in default mode, only the anchor is emptied. The folder of `postinstall` locks with the closed values. A second daemon with our path gets `SIGKILL`, another holder no signal. A fault of the group, of the config or of the sandbox, and three short runs, give recovery mode. Status 1 for a pin error, a build without the hash, and the end of the listener. The order of the steps in the source. The real core behind the real `Control` in the profile |
| `engine`, `account` | `view` as a table: status samples to the IPC state, the order of the problems, only the permitted problems in the phase `off`, `unknownExit`, a dead reader. The real core against a false service: login, new account, referral, a disk that does not write. The settings push after a login. A new list gives a push. Each case of `accountPaymentState.ts`. `mine` for the same, another and no user. `blocked` gives `connecting` and `lockFailed` |
| `bridge` | With a pair of sockets: filter, batches, order, end of the reader, no copy of the descriptor after `detach`. The limit of waiting packets for each rate, and a call for it only after a full tunnel |
| `log` | An event with an address or a number in a field gives a line without it. An event without `message_id`. The size limits. The first lines of `log` have no setting value. The detailed log: all fields, and the test account number in no line of it. A panic gives only its place. Each message of the daemon is a fixed text, and only `pf.rs` uses the field `text` |
| `cleanup` | Order of the steps, a wish that the daemon stores before its end, missing folder, wrong folder, no running daemon, a running daemon that holds no record lock, no signal to a group or to launchd |
| source search | The words of §5.1 are in no file of `src/`. `engine.rs`, `account.rs` and `bridge.rs` do not use `sys` |
| `sandbox` | In a child in the profile: what must work, what must be denied, the exact list of open operations and values, `posix_spawn` with each flag, `openx_np` with an access list. The tunnel tests of the core in the profile are a check of `test.zsh` (§13.3) |
| `sys/*`, others | The bytes of each routing message and of each `ioctl` against the structs of the SDK, the DNS dictionaries, `choose` and `other_vpn` for many snapshots, the real `utun_open` with a socket in the place of the device, sleep and wake messages |
| `packaging/test/run.sh` | 32 tests of the package scripts in a false root: each failed check and a full disk leave the old daemon running, `wanted` gets the boot ID, `settings.json` has the closed values, the plist, two tries of the start, the ways out in each error |

### 14.2 Scripted tests of `Control`
`Control` runs with the real `Machine`, `Files` in a temporary folder, `FakeSystem`, a scripted `Core` (a list of calls, because the trait has no future) and a paused tokio clock. The scripts, in both modes where it matters:
- **Connect:** connect and disconnect; each refusal of §6.3 changes nothing; with another exit, with the same exit and without one, also offline; `disconnect` and a fast `connect`; a config of the core that waits when `disconnect` comes.
- **Lock:** it fails at a connect, at the start, for a short time and for ever; no test result for 60 s; strict on while connected, with a good and a bad lock; no rule loads at a boot: the tunnel comes up in both modes; loads that fail keep rules that do not stop the VPN, and remove rules of an old device after 4 s; rules without a proof; rules that `pfctl` cannot remove end the daemon one time, with the wish on and after a disconnect, and the next start removes them; 60 s without a packet in: `pf_clear` never comes; 20 blocked answers, then a network change.
- **Mac:** 100 fast network changes; a wake; a new tunnel device; the reader ends; a device that fails; the DNS service is not primary after 5 s; another VPN and its end.
- **Start:** each stored state; a restart with and without the kill switch; a damaged file; each command in recovery mode, and "Try again"; a wrong state folder.
- **Settings and pins:** a `set` that is refused changes nothing; a full disk; a hosting rule goes to the core, and the rule that takes the last company gets `invalidValue`; the detailed log.
- **Account:** login, an error, a login that never ends, the 65 s; a new account with a failed disk write: the flow stays open and `accountNumber` answers; the commands of another user give `other` and no core call; an old `login-user` never owns a new login; a change of the user during a login; a log out that failed, also after a new start; delete with an error of the service; `apiUnreachable`, `disconnect`, then exactly one account call.
- **Privacy:** the account number is in no push, no other reply and no line of the log, for each request of the fixture.
- **Random walk:** 8 walks of 400 steps with random requests, events and faults: only the user ends the wish, strict mode never opens the lock, and with the wish on the daemon ends one time in each boot at most.

### 14.3 Swift Testing (`OmbraKitTests`)
270 tests.
- **Protocol:** `fixtures/ipc.json` in both directions. The DNS check of the app agrees with the one of the daemon. The account number is in no text of a message.
- **Words:** `Wording`, `Notice`, `GateBar`, `InUseText` and `[MenuRow]` for all combinations of service, phase, lock, `oldFlows`, `online`, strict, `lan`, DNS mode and problem: each gives one row, the five honesty rules of §8.4 hold, and the menu rows are those of UI 5.2. Each code has a text and the buttons of UI 4.4, for Homebrew and for a package. The dialogs have their words. `AccountText`: 17 states, badge and menu row with fixed dates. `ServiceText` for `silent` and `serviceFault` with each lock value and both kinds of install. `LoginItemText`.
- **Main menu:** its items and keys are those of UI 12.3 for off, connecting, connected and a gate page, and each item does its work. Command-Q and Command-W only close the window.
- **Navigation:** each fix with a recorder in `Navigator.perform`. While `connecting`, each web page gives the dialog, and a page opens only after the lock opened. A click on the place in use does nothing.
- **Places, checks, traffic:** order, search without accents, the vectors of Android for the next server, `{place}` and `{choice}` for the four kinds. `Hosting`: the truth table of the fixture, and in a small world each rule, place and change: none takes the last route away, and a change of two sides asks first. Number while typing, DNS, host name. Units, a new `connection`, a zero time.
- **`AppModel`** with the fake client: lost session, five tries and then none, session of the user inactive and active, Disconnect works while a login is pending, the traffic loop runs only in its four conditions, the number is not in the model, an empty list sends one `refresh`, a payment that activates the account sends one `endNewAccount`, a failed log out stays until one works, the donation date moves when the notice shows.
- **App delegate:** a login start opens no window, a second start opens the first app and ends, the Dock icon is there only with the window, the window has the frame of the last time, a normal end sends no `disconnect`, "Quit and Disconnect", the two notifications, connect at launch.
- **The visit of Account** with a fake owner: cancel, error, lockout, no password (`passcodeNotSet` only), an error before the prompt, app not active, sleep, locked screen, 2 minutes. The clipboard with its marks and its clear.
- **Diagnostics:** the text of the file, and a file that cannot be saved. **Look:** contrast of each colour pair.
- **Source tests:** `.textSelection` in three files only, no password field for the number, no log of the app, no text of its own and no condition on `phase` in a view, no link that does not go through `Navigator.open`, each page deletes the number, the line above each gate page, the fill of each check mark, the size of the window.

`docs/review/ui-proof-table.md` has the proof for each row of UI part 15: a picture or a test. No agent can run the real status menu, dialogs, notifications and keys: T24 and T27 do it.

### 14.4 Owner tests (`docs/LIVE-TESTS.md`)
That file is the source: the first install, then T1 to T29 (there is no T12), each with its commands, its pass condition and "Must" or "Record". A release needs a pass of each "Must" test. The results go to `docs/research/device-test.md`.

| Part | Tests |
|---|---|
| First install, about 20 minutes, the first root test | The steps of the user, then the text of `pfctl -s nat`, a new start of the daemon with the VPN on, and a disconnect after it |
| Lock and leaks | T1, T2 (reload of `pf`), T3 (restart), T4 (old connections), T5 (crash), T10 (`pfctl -d`), T18 (DHCP), T22 (hostile routes), T23 (guests, containers) |
| DNS | T6, T17 (`configd`), T25 (DNS profiles) |
| Networks and other programs | T7, T8, T9 (local devices), T20 (sign-in page), T21 (other VPN apps) |
| Speed and protocol | T11, T13 (handshake), T26 (Speed mode), T29 (hosting rules) |
| Install, app, account | T14 (ways out), T15 (upgrade), T16 (copies, other users), T19 (Homebrew), T24 (app), T27 (Touch ID, notifications, login item), T28 (account) |

### 14.5 Not tested by agents
Each action with root, each real relay, login, account creation, speed on a real link, sleep, network change, the installed package, Touch ID, notifications, and the look of the signed app on the owner's screen. A report must name these parts as not tested.

## 15. Platform assumptions
The first install is the test (E9). M0 had a root probe with the steps P1 to P10. It is deleted (N11). There is no copy of it. This table keeps what a wrong assumption means for the design. §6.17 has the behaviour at run time. If the log and the owner tests do not explain a fault, write a small root test for the one step that is necessary.

| ID | Assumption | A fault shows in | Change of the design |
|---|---|---|---|
| P1 | `utun`: unit 0, MTU, addresses, header, 1 to 64 waiting packets, and a new value at each time | Log: `connect of the utun`, `UTUN_OPT_MAX_PENDING_PACKETS`, `SIOCAIFADDR` | Only the option fails: remove it, one packet for each wakeup. Else there is no VPN |
| P2 | The kernel evaluates our anchor. The group rule matches TCP and UDP. The texts of `-E`, `-s rules`, `-s nat` and `-s labels` and both sysctls are as in the parsers. DHCP rules, fragments | T1, T2, T18. Log: `self-test`, `format of pfctl`, `filter state`, `probe_own` | Group: use a table of relay and API addresses, loaded before the tunnel becomes active (`get_cached_relay_list`, `config().dns_cache`, CI-14). Then each program can reach these addresses outside the tunnel (MT-11), and §9.4 must say it. A text is different: correct the parser. Sysctls do not change: the lock cannot stop new user-space flows, so "protected" goes away from all texts |
| P3 | `pfctl -f /etc/pf.conf` keeps our rules | T2, T3 | An own line in `/etc/pf.conf`, or a check each second in the first minute after a boot |
| P4 | The four `/1` routes and the host route win over foreign ones with the same prefix. The scoped route stays. Two devices at one time work, and no old address stays after Replace | T5, T7, T22. Log: `route_add`, `limit of route repairs` | Scoped lookup: add a scoped default route and keep it current, as Mullvad does (about 80 lines). Two devices fail: close the old one first, and §9.4 item 2 names the gap for each connect |
| P5 | Our DNS service answers first, the bound socket keeps its route, `ombra-loop` and `ombra-src` count, keys are repaired without a loop | T6, T17. `dnsFailed`, `noRelay` | DNS: the variants without `InterfaceName`, with `PrefixLength` 125, with `SupplementalMatchOrders`. If each fails: the Mullvad method, which changes the DNS of each service and needs a backup file (about 250 lines). Old names answer: §5.6, last point |
| P6 | After `kill -9`: device, routes and keys are gone, the rules stay | T5 | Keys stay: remove them at the start (15 lines). Rules go away: §1.1 loses its row about a crash |
| P7 | The number of old user-space flows goes down to 0 | T4, with `sysctl net.necp.nexus_flow_count` before and after the connect | §6.11 and D6 |
| P8 | All root calls work in the sandbox profile, also `/dev/pf` in the child, which the daemon starts with `fork` and `execve` | Log: `EPERM` (code 1) at a step, `pfctl` lines after the start, or recovery mode | Add the narrowest rule. `/dev/pf` does not work in the child: the fallback of §9.3 |

## 16. Build record
### 16.1 What was built
On 2026-12-24 and 2026-12-25 one build round wrote the full scope of this document: the daemon, the app, the package, the tests and the texts. The root probe of M0 is deleted (N11), and so are its screens.
The core moved from `9e89bd8` to `18c931a`. This closed two RustSec advisories of the crate `etherparse` and one yanked crate, and it brought the patch (P53) for the hosting rules (EX-203).

| Result | Count |
|---|---|
| `scripts/test.zsh` | 23 checks, all pass |
| Rust tests | 425, and 27 tunnel tests of the core in our profile |
| Swift tests | 257 |
| Tests of the package scripts | 32 |
| `SIGNED=0 scripts/build.zsh` | `build/Ombra-0.1.0.pkg`, 4.5 MB (estimate). The checks of §13.5 pass |

**No part ran as root, with a real relay or with a real account.** §14.5 names all parts that no agent tested.

### 16.2 Reviews
Four code reviews found 48 defects. All are fixed, and each entry names its test.

| File in `docs/review/` | What | Entries |
|---|---|---|
| `code-lock.md` | The lock in both modes: `machine`, `pf`, `control` | LO-1 to LO-13. 1 critical, 3 high |
| `code-account-number.md` | Each way of the account number | AN-1 to AN-9. 2 high |
| `code-app.md` | The app against its concept | AP-14 to AP-29. 2 high |
| `code-pre-sandbox.md` | All code before the sandbox, and the root scripts | PS-1 to PS-10. 2 high |

### 16.3 Proofs of the UI
`docs/review/ui-proof-table.md`: 178 of the 179 rows of UI part 15 have a picture or a test. EX-187, the permission for notifications, is open: only an installed app can ask (T27). A script compared the 576 text rows of UI part 11 with the code: 532 are equal, and the code puts 44 together from parts.

### 16.4 Revision of the UI, 2026-12-25
After the first install, the owner asked for a new UI two times on one day (E10, E11). The result is the Ombra style of UI part 0, after Ombra Android. The first try of that day, a small window with a route in one line, is gone: the owner refused it, and only its four tabs stay.

The kit changed only in small parts: the texts, `Summary.swift` (the lines of the overview of Settings), `strictWarning`, `HostingPage.Switch.isReason`, four colours of Ombra Android in `Palette`, and the status menu without its usage rows. The daemon did not change.

| What | Before | After |
|---|---|---|
| Navigation | A sidebar with six rows | Four tabs in the toolbar. Help and About behind rows of Settings and the main menu |
| Toolbar | Title, state, a text button, and on two pages one more item | The tabs and one round button, the same in each section |
| Connection | A small moon, a button, a location menu, a card with four rows and five numbers | Large words, one round control of 168 pt, the route card and the card of the numbers, in two columns |
| Location | Small rows with one line | Cards with rows of two lines, the two sides and the search as wide as the column |
| Settings | One page with each control and its text, about 2,000 pt high (estimate from the pictures) | An overview of two cards, and a page behind each row |
| Account | Five groups, three footers | A status card, one large button, the number, three rows |
| Status menu | With "Live Usage" | Without it |
| First size of the window | 800 x 700 | 920 x 700 |

- No agent could run the new app with the installed daemon: the daemon has the hash of the app that came with it (§13.5). The proof is the pictures of `ombra-shots` in `docs/screenshots` and the tests. The owner sees the app after he installs the new package.
- `docs/review/code-ui-quiet.md` has the review of the first try, and `docs/review/code-ui-ombra.md` has the review of this state.
- After the second review (15 entries, 3 high, all fixed): 266 Swift tests, 214 pictures of 107 scenes, and `scripts/test.zsh` passes its 23 checks. The package of this state has `CFBundleVersion` 3.

### 16.5 Connection and Location, 2026-12-25
The owner installed the package of 16.4 and asked for two changes (E12). The kit changed only in its texts (`showCities`, `hideCities`, and `anyCityIn` is gone). The daemon did not change.

| What | Before | After |
|---|---|---|
| Connection | Two columns from 800 pt, one column that scrolls below it | Two columns in each window, in one page that scrolls only for a long notice in a small window |
| Smallest window | 640 x 600 | 860 x 600 |
| Stored frame | The name `window`. The Mac of the owner had 640 x 652 there | The name `main-920x700` |
| Location | One row for each city, and "Any city in {country}" above the cities of a country with two or more | One row for each country, with an arrow that shows its cities. A closed row has the check mark and the spinner of the place below it |
| City below its country | | No flag and no country in its line: "2 servers" |
| Pin | An empty pin only with the pointer or the selection | Always, on each row that can have one |

- The real window, with a copy of the app that had another bundle identifier (so that it did not use the preferences of the installed app, and the daemon refused it): without a stored frame it opened with 920 x 700. One run, on the Mac of the owner.
- The windows of `ombra-shots` have a pointer position that is far away. Before, the pointer of the user made a tab or a row of a picture lighter.
- The owner sees the pages with the service after he installs the new package. The package of this state has `CFBundleVersion` 4.
- `scripts/test.zsh` does not run three Rust tests while the VPN of an installed Ombra is on: they read the network of this Mac and need one that is not ours. Its line says so.

### 16.6 The line behind the queues of the kernel, 2026-12-26
After the release of build 8, a review of the performance asked which queue makes the ping long during an upload. The daemon changed in `bridge.rs` and `sys/utun.rs` (§5.4, PF-34), and the core moved from `874c5a1` to `f6c742e` (patch P63). The app did not change. The package of this state has `CFBundleVersion` 9.

- While the tunnel is full, the reader sets the limit of waiting `utun` packets to the number that the tunnel takes in 2 ms. Before, it was 64 at each rate.
- Proofs: 4 new tests (3 in `bridge`, 1 in `sys/utun`), and `scripts/test.zsh` passes its 23 checks with 430 Rust tests. The numbers are from the link model of the core (PF-34), which has no real `utun`.
- No agent tested the call on a real `utun`, which needs root, or a number on a real link: T11.
- Core patch P63: the send queue of §5.4 keeps at least 4 full-size packets, not 20 (PF-34), and the limit of the window by delay works from 0.5 Mbit/s (PF-35). The core has 1 new test for it.

### 16.7 Four reviews before a production build, 2026-12-27
The owner asked for a deep check of speed, stability, hardening and polish, with the labs of the Ombra repo. Four reviewers read the core, the daemon, the security parts and the app, and changed nothing. `docs/review/code-polish.md` has each finding and its state. The package of this state has the version 0.1.1 and `CFBundleVersion` 10. The owner ordered its release on the same day, before the "Must" tests, as for 0.1.0: the release notes say that these tests have no results.

| Part | What changed |
|---|---|
| Daemon, privacy | The detailed log and its setting are only for the user who logged in (§5.11, §7.3). Before, a second macOS user could turn it on and read it |
| Daemon, speed | A wish for this boot does not wait for the drive (§5.9). A late signature does not test the lock again (§5.7.5). A tunnel without room is looked at each 4 ms after 8 looks (§5.4) |
| Daemon, stability | A reader that ends two times in 5 s waits for the tick (§5.3.5) |
| App | 17 of 20 findings: the unreadable title of a clicked location, the band behind a title of Location, a connect control that moved when a notice came, words that follow the state, a time limit for the commands that the daemon answers at once, the last chosen place counts, Increase Contrast, VoiceOver labels of Location, a title for Help, a Copy button for each rescue command (§8.2, UI 0.3) |
| Core, from `f6c742e` to `4209ff7` | P65: no probes at a wake after 20 minutes without a packet (PF-38). Q5: a loss probe is padded also without the MTU floor. P64: the limit of the window by delay stays on a link whose rate changes, behind the cargo feature `delay-cap-dips`, which is off (PF-36). Also the lab tools of the day before (T3, T4) |

- Proofs: `scripts/test.zsh` passes its 23 checks with 443 Rust tests (3 of them do not run while the VPN of an installed Ombra is on) and 270 Swift tests. The pictures of `docs/screenshots` are new.
- The core: the 314 tests of the quinn-proto copy, the tests of `bbr` and `liveness`, and the link lab. PF-36 has the comparison, and PF-37 has the first comparison of C2 on a real interface. C2 stays off.
- No agent tested a change with root, a real `utun`, a real relay, a real sleep, a second macOS user, VoiceOver or Increase Contrast on a screen (§14.5). `docs/LIVE-TESTS.md` has a new part for each one in T4, T7, T11, T16 and T24.

### 16.8 The icon without arrows, 2027-01-01
The owner asked for an icon in the menu bar without arrows (E13). Only the app changed. The package of this state has the version 0.1.2 and `CFBundleVersion` 11. The owner ordered its release on the same day, again before the "Must" tests.

| What | Before | After |
|---|---|---|
| Traffic | Arrows up and down in the full moon, from 10 kB/s | Nothing: a full moon is "connected" |
| A problem | A ! in the moon | A small dot at the top right of the moon. The moons of the pages G2 to G5 have it too |
| Question for `traffic` each second | While connected | Only while the window is open also (§7.4.5) |

- Proofs: `scripts/test.zsh` passes its 23 checks with 270 Swift tests. `docs/screenshots/icons.png` has all shapes, and the 20 pictures of the pages G2 to G4 with a mark are new.
- The owner also asked for a look at the official app and at four other VPN apps: `docs/research/other-vpn-apps.md`. The owner took none of its ideas (OV-3 to OV-8) for this version.
- No agent saw the new icon in a real menu bar, and no agent measured the wakeups (T11).

### 16.9 A fixed address for the QUIC socket, and less work in the app and the daemon, 2027-01-02
The owner asked two agent sessions for a performance pass (2027-01-01), and then for a release of its results. The package of this state has the version 0.1.3 and `CFBundleVersion` 12.

| What | Before | After |
|---|---|---|
| Local address of the QUIC socket (core patch P74) | 0.0.0.0: macOS does the work for the source address again for each packet | The address that the kernel selects on the interface. If the kernel tells none: 0.0.0.0, as before |
| A new address that the daemon does not tell | The kernel took the new address by itself | The core asks the kernel each second and moves to a new socket (line `Hn4dQs7V` of the core, only in the detailed log) |
| The packet of the test "own packets" (§5.7.6) | A socket with 0.0.0.0 | The same kind of socket as the core has now (`sys/pf.rs` `send`, `source`) |
| The reader while the tunnel has no room and the device is empty (§5.4) | A look for room each 4 ms | One check with `recv(MSG_PEEK)` (`would_block`), then it waits for the next packet |
| The check of one place at a connect and at a pin | A copy of both lists (`Core::lists`) | `Core::knows_exit` and `Core::has_relay` read the lists of the core in place |
| `engine::view` | Copies of the strings and lists of its parts | It moves them |
| Lists in the app (`Places.tree`, `Places.next`, `Hosting`, `Notice`, `Wording`) | Each look scanned the lists, also for values that no text used | Fewer scans, and a value is made only when a text uses it. What the user sees is the same |

| Core, from `4209ff7` to `1fd722f` | P74. Also the core changes of Ombra 0.2.24 for Android, of which these work on a Mac too: P71 (the relay race prefers an answer with the MTU floor), P72 (the time of the session counts a sleep), P73 (a new API client after 60 s without a request), Q6 and Q7 (a switch for the ECN marks, which stay on for a Mac, and drop counters) |
|---|---|

- Measured for P74, in the labs of the Ombra repo (`docs/research/lab-2027-01.md` there, estimates, one M5, Wi-Fi to the far end of the LAN lab, 5 rounds in turn, all "clear"): the client thread needs 43 % fewer instructions for each byte of an upload at 10 Mbit/s, 30 % for a download at 25 Mbit/s, 43 % at idle with 100 pings each second, and about 40 % less energy at the upload. The rate and the ping are the same. The labs have no `utun` and no `pf`: the owner test is T11.
- Not measured: the other rows. They remove work, and two reviews found no change of behaviour, but no number shows a gain.
- `pf` and the fixed address: the rules match the daemon by its group and `from any`. XNU finds the socket of a packet also when the socket has a fixed local address and no peer (`in_pcblookup_hash_exists`, read in the source of macOS 26). The test "own packets" now proves it on each lock.
- Proofs: `scripts/test.zsh` passes its 23 checks. Reviews of the core patch and of the daemon and app changes by a second model found no defect that blocks.
- No agent ran a part as root, through a real relay, or at a real change of the address. T7 and T8 have the checks for it.
- After the owner installed 0.1.3 (2027-01-02, `brew upgrade ombra`), a look without root showed the socket of the running daemon with a fixed local address and no peer (`netstat -anv -p udp`), and a tunnel that carries traffic.

## 17. Open for the owner

| ID | Question | Default until an answer |
|---|---|---|
| First install | It needs the administrator password and the owner's account. It is the first root test: `docs/LIVE-TESTS.md`, about 20 minutes | The package waits in `build/` |
| D6 | After T4: restart Wi-Fi for some seconds at a connect to end old connections? | No. The lock popover tells it |
| P64 on or off | With the feature `delay-cap-dips` the ping during an upload is much shorter on a link whose rate changes, and the rate is 24 % lower on a link with much jitter (lab model, PF-36). T11 has the test on the real Wi-Fi | Off |
| C2 | The LAN lab shows the CPU gain on a real interface, but not the fault that turned C2 off (PF-37). The far end needs a larger receive buffer and a new deploy with the key of the owner, then T11 | Off |
| `oldFlows` | A reviewer read `net.necp.nexus_flow_count` = 4 on this Mac without an Ombra tunnel (HP-4). If the count is never 0, "Traffic is protected." never shows. T4 has the reads to record | No change: the value comes from the one sysctl (§2.3) |
| The 100 ms before a network move | Each move waits for the debounce of §2.2. A call at the first key and one more after 100 ms would save about that time (DR-4) | No change |
| More hardening entitlements | `hardened-heap`, `dyld-ro` and the enforced pointer arithmetic check, as Apple's own daemons have (HP-3). The test program of the daemon starts and passes 91 tests with them, ad-hoc signed. Not tested: the app, the daemon under launchd, the CPU cost | No change |

## 18. Open risks
**Not proven, sorted by effect.** Only root, a real relay or a real window can prove these points. §6.17 has the behaviour, §14.4 the test, §15 the change of the design.
1. The root calls, the pin and the package on macOS 27 (O-3, O-5, O-6). Without them there is no VPN. Two tunnel devices at the same time (N13) are a part of this. Installer must run both scripts with the daemon next to `preinstall`, and keep `app.ombra.mac.daemon.new` between them.
2. `pfctl` in the profile, started with `fork` and `execve`, with `/dev/pf` open (P8). The first connect shows if it works: else the app says "Routing only". Only a new start of the daemon with the VPN on shows what happens with rules from before the sandbox, so the first install also does this (LO-3). If rules are left, launchd must start the daemon again after its end with status 0.
3. Our DNS service wins over the one of Wi-Fi, and the relay socket keeps its route (O-4).
4. The kernel evaluates our anchor and knows the daemon by its group (O-1, O-2), and the texts of `pfctl` are those of the parsers, also of `-s nat`. Without them Ombra is "routing only", and strict mode refuses each connect.
5. Local devices, AirDrop, virtual machines and other tunnels with the lock on (O-9, O-14). This is where a user of the official app would notice our lock first.
6. The system DNS mode without a profile, and a profile against our service (O-13).
7. Speed mode on macOS (O-15), IPv6 (O-16), the lists and the errors of the real service (O-18), and if the table of the core knows the companies of its relays and of its Speed endpoints (EX-203). An address that it does not know passes no rule.
8. Window, Dock icon, status menu, notifications and Touch ID with a self-signed app (O-17, O-23), what VoiceOver says, and the memory of the app. The hard line below the first header of Location had a cause: a plain list keeps the header of a section at the top and draws a band with a line behind it. The titles are rows now (`docs/review/code-polish.md`, UP-2), and T24 looks at the list while it moves. An AppKit warning about its table in two early runs has no known cause.
9. launchd ends the full process group of the daemon. The start renames a config of another owner and deletes an access list on the real folder. Agents tested these two as a normal user.
10. A user of a new guest session can have the same user ID as the one before, so this user would own its account (T16). The clipboard history of macOS can ignore the marks of a copied number (T28).

**Risks that stay,** in addition to §9.4:
- All kernel findings come from the public source of macOS 26. The kernel source of macOS 27 is not public (MT header).
- Each macOS update can change `pf`, the private DNS key `ConfirmedServiceID`, a sysctl or the sandbox language, or add an `Info.plist` key that `BundleCheck` does not know (§8.2).
- A `pfctl` that changes the kernel and then always comes to its time limit: in default mode the lock then opens and closes at each tick. A `pfctl` that does not end after `SIGKILL` stays until the daemon ends.
- After an error at the start of the reader, no device holds the routes until the next tick, 5 s at most. Without a lock, traffic goes direct in this time.
- An app that crashes in the 60 s after a copy leaves the number in the clipboard. A minimized window does not end the visit of Account while Ombra is the active app.
- The service can stop support for the vendored client. The core then reports `noLongerSupported`, and the app shows `tooOld`.
- The API backup host has no built-in address. If the cached address of the main host stops to work while the lock is on, the client cannot find the API (MT-17). The user must disconnect, wait for the check of §6.7, and connect again (O-22).
- PPPoE and a network with only IPv6 count as offline (§5.8, CB-17).
- After a migration to a new Mac, two Macs can have the same WireGuard key (OR-17). The README tells the user to log out and log in.
- The core and the profile work together as a normal user (§9.3), but never as root before the first install.
