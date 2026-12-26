# Review: security of the new scope

2026-12-24. Checked: `docs/DESIGN.md` (revision of 2026-12-24) §2, §4 to §10, the two concept files, and the fixes of `leaks`, `privilege-ipc`, `core-integration`, `ops-recovery` and `m0-code`, against the M0 code in `daemon/` and the core at `9e89bd8`.
How: by reading, plus `sysctl` reads and one `pfctl -nf` as a normal user. Nothing ran as root, and no app was started. "D:n" is a line of `DESIGN.md`, "UI:n" is a line of `ui-concept.md`, "core:" is `core/rust/obscura-core/src/`, "A/" is the folder `app/ombra/` of Ombra Android. Behaviour of macOS that nobody ran has the words "not tested".

### SE-1 [high] [fixed] A hostile network can remove the leak lock in about 15 s, for the full session
PROBLEM: §5.7.6 test 2 removes all rules in default mode after three looks in a row with 20 or more packets out and none in (D:655, D:658). It reads "no answers" as "`pf` blocks the answers". But the relay, the network and a normal dead spot give the same picture.
- The test runs "while the real config is applied", not "while connected". When a tunnel breaks, the core keeps its device and its config, and drops the packets (`core:tunnel_state.rs:214-220`, `:289`, `:343`). The core sees a dead tunnel after 5 lost probes, 1 s apart (`core:liveness.rs:10-21`). After that, the apps still send into the device, and nothing comes in.
- Attack: a Wi-Fi gives DHCP option 121 routes at the join. `pf` blocks what they catch. The Wi-Fi lets the tunnel come up, drops all relay packets for 15 s, then lets them pass. The rules are now gone. The foreign routes win over our `/1` routes (MT-12), so the chosen destinations leave in clear text.
- The attacker can repeat this at each time: a dropped tunnel gives a new connect, a new address gives a new device, and the look starts again for a new device (D:655).
- "There is no new try until the next connect, start of the daemon, or change of `strict`" (D:658). So one short event opens the Mac for hours, also on the next network. The same is true for test 1, if one lookup problem or a firewall app stops three packets.
- §9.1 names only a malicious exit (D:1193). It does not name the network (D:1186) or the relay (D:1192).

FIX:
1. §5.7.6 test 2 needs a proof that answers arrived: `Link` counts the packets that it wrote into the device since the config was applied. The fault is: phase `connected`, `Link` wrote 20 or more packets, and `ombra-tun` has none in. If `Link` wrote nothing, the lock stays, and the log has one line.
2. An exit can still send false packets. So count only packets whose addresses and ports are the reverse of a packet that the reader saw (a ring of 64 entries is sufficient). If this is too much code, keep the exit row of §9.1.
3. After a removal, do the full lock again at each network change and at each new device, and else after 1, 5 and 30 minutes. Delete "no new try until the next connect".
4. §9.1: correct the rows of the network and the relay.

VERIFY: Scripts of `Control`: (a) connected, then no packet in for 60 s: `pf_clear` is never called. (b) `Link` wrote 20 packets and the counter is 0: `pf_clear` one time, and a lock at the next `set_interface`. Owner: T7, plus a router that drops the relay address for 30 s directly after a connect. The lock line stays "Leak lock on".
RESOLUTION: §5.7.6 test 2 now needs proof from `pf` itself: 20 blocked packets of `ombra-tun-in` and no accepted answer. This is point 1 of the fix without a counter in the data path. No ring for forged packets: the exit row of §9.1 stays, as the entry permits. The lock comes back at each network change, each new device, and after 1, 5 and 30 minutes.

### SE-2 [high] [fixed] Each other user at the screen can read the account number and delete the account
PROBLEM: before, the number was write-only (F6). Now `accountNumber` and `deleteAccount` answer the pinned app of the owner of `/dev/console` (D:908, `daemon/csrc/xpc_shim.c:100-103`). This can be any user of the Mac.
- `Ombra.app` is for all users (D:1360). A second user logs in, opens Ombra, and clicks "Show". Touch ID or the password is the one of **this** user, not of the person who logged in to Obscura.
- A user without a password, for example the guest user, gets no prompt at all by the rule of UI:604 (not tested).
- The number is the only key of the account: whoever has it can use it, pay with it or delete it (UI:593).
- §9.1 says only "the user at the screen can disconnect and log out for all users" (D:1188), and point 1 of the list in §9.2 (D:1223) calls the reply bounded.

FIX: the daemon stores the user ID of the peer that sent the `login` or `createAccount` that worked (a file `owner` with one number, deleted at a log out). `accountNumber` and `deleteAccount` from another user ID get `other`, and `account` gets the field `mine: bool`, so that the app hides both controls and the page G5. Disconnect and log out stay open for each user at the screen. The shim must give the user ID to `on_message` (one more argument, so "the new commands change nothing in the shim", D:879, is no longer true). Change §9.1, §9.2 and the README.
VERIFY: C test of the shim: the user ID arrives. Script of `Control`: login as user 501, then `accountNumber` and `deleteAccount` as 502 give `other` and no core call. T16 with a second user and with the guest user.
RESOLUTION: N14: the file `login-user`, the user ID in the shim and in `Event::Request`, `other` for another user, `account.mine` for the app (DESIGN §7.2, §7.3, §5.9, UI 2.4, 7.1). T16 has the second user and the guest.

### SE-3 [high] [fixed] Without a lock, names can go to the local resolver in clear text, and the app says "The tunnel works"
PROBLEM: N3 changed a DNS error from a failed device to a notice (D:127). With a working lock this is safe, because ports 53 and 853 are blocked. With `lock = broken` or `off`, nothing stops the queries.
- A failed publish, or a service that does not become primary (O-4, not proven), leaves the resolver of the Wi-Fi as the resolver of the Mac. It is usually on the local subnet, so its queries never enter the `/1` routes.
- The state is then `connected`. The headline is "Connected to {place}", the second line is "Traffic uses the VPN." (UI:206), and the notice says "The tunnel works, but Ombra could not set the DNS of this Mac." (UI:374). No text says that the network can read each name.
- The lock (O-1, O-2) and the DNS service (O-4) are both not proven, so the first install can have both faults. §9.4 point 2 (D:1249) calls the state "as in the official default". This is not correct for DNS.
- The mode `system` has the same gap: D:507 says only what happens "while the lock works", and nobody knows who answers without a profile (O-13). N4 refuses a private custom server for exactly this reason (D:128), but the mode `system` has no such rule.
- Also with a good lock: a DNS profile with a server in a private range uses port 443. Part L passes it to the local network (D:587-590). The text says "Its queries go through the VPN." (UI:634).

FIX:
1. `dnsFailed` with `lock` not `ok` gets its own text: "Ombra could not set the DNS of this Mac, and the leak lock does not work. Your network can see the names that you look up. Ombra tries again." The second line is empty in place of "Traffic uses the VPN.". It shows at once, not after 5 s.
2. Mode `system` with `lock` not `ok`: the same warning in the notice of the lock.
3. UI 8.2, second choice: "through the VPN, except to a server on your local network".
4. §9.4 point 2 and the README name DNS.

VERIFY: `Wording` test: no combination of (`dnsFailed` or mode `system`) and `lock` not `ok` gives "Traffic uses the VPN." or "The tunnel works" alone. T25 and T6 each one time with the lock removed by hand (`pfctl -a com.apple/000.ombra -F all`, look before the next 5 s tick), port 53 at the router.
RESOLUTION: `dnsFailed` without a proven lock has its own text, at once (UI 4.4), the second line never says "Traffic uses the VPN." then (UI 3.2, honesty rule 4), and the mode `system` has the warning in notice 5. DESIGN §5.6, §9.4 item 2 and the README name DNS.

### SE-4 [medium] [fixed] A damaged `settings.json` turns strict mode off and opens the local network without a word
PROBLEM: `ops-recovery` ("Checked and sound") accepted a damaged file because the settings fell back to the **safest** values. Now the defaults are the open ones: `lan` true, `strict` false (D:986, D:987).
- §5.2 says that an error of this file "only gives the closed rules for step 4" (D:328). §5.9 says that it "gives the defaults and a log line" (D:699). So the closed rules live until the first `reconcile` with the defaults. Then strict mode is gone, and the next `set` stores this for ever.
- "The daemon validates each value again when it reads the file" (D:699) does not say what one bad value does. If one refused DNS address or relay ID makes the full file damaged, an upgrade with a stricter check turns strict mode off while the user is connected.
- "The state shows them" (D:699) is not a notice. The user must open Settings to see it.

FIX: §5.9: read each field by itself. A bad field gets its default and a log line, and the others stay. Exception: if `strict` or `lan` cannot be read, or the text is no JSON, use `strict = true` and `lan = false`. Then the switch shows on, printers stop, and the user sees that something changed. An **absent** file or field keeps the normal default.
VERIFY: Unit test in `files`: garbage, a cut file, a wrong type in each field, a refused DNS server together with `strict: true`. Strict stays on in each case. Property test: a start with a damaged file never loads part L or O.
RESOLUTION: N18 and §5.9: each field by itself, and an unreadable `strict` or `lan` counts as closed. Tests in §14.1.

### SE-5 [medium] [fixed] "Routing only" says less than the truth, and §9.1 claims a protection that does not exist
PROBLEM: §9.1 says for a hostile Wi-Fi without a lock: "the route repair of §5.5" (D:1186). This repair looks only at our four `/1` routes by their exact netmask and at the DNS host routes (D:487). A DHCP server that sends `/2` to `/32` routes does not touch them, and its routes win. Our own research says it: "DHCP option 121 routes (TunnelVision) are more specific than `/1`" and "routes are for function, `pf` is for security" (`macos-tunnel.md`, MT-12).
- The notice and the lock popover name only "A program that binds to Wi-Fi" (UI:343, UI:322). In this case each normal program leaks, and the headline says "Traffic uses the VPN." (UI:206).
- Normal BSD connections from before the connect also stay on `en0` (MT-12), because the flush is a part of the lock. `oldFlows` counts only user-space flows (D:818), so nothing shows them.
- T22, the only test of hostile routes, is "Record" and not "Must" (D:1524), although §9.1 and §9.2 use it as the proof.

FIX:
1. §9.1: "Without it: nothing. The network can take single destinations out of the tunnel with its routes, as with the official default." §9.4 point 2 the same, and also the old connections.
2. Notice 5 and the popover: "Routing only: the leak lock does not work. This network, or a program that binds to Wi-Fi, can take traffic out of the VPN. Ombra tries again."
3. Second line of row 19 of UI 3.1 with `lock` `broken`: "The VPN is on, but nothing stops leaks." in place of "Traffic uses the VPN.".
4. T22 becomes "Must" with the lock on: the router sees only the relay, DHCP and local traffic.

VERIFY: `Wording` test for all rows with `broken`. T22 a second time without the lock, as "Record", so that the README text is a measured fact.
RESOLUTION: §9.1 says "Without the lock: nothing". Notice 5, the popover and the second line of UI 3.2 say it too. T22 (a) is "Must", (b) without the lock is "Record".

### SE-6 [medium] [fixed] Without a lock, each connect and each exit change opens a gap, while the text says that traffic waits
PROBLEM: §4.4.1 says for a device change without rules "The routes hold the traffic" (D:240), and §6.4 says "Internet traffic waits in both cases, because the routes stay" (D:777). Both are false for the case Replace: it closes the device first, "the kernel removes its addresses and routes", and only then it opens the new one and adds routes (D:427).
- With a lock, `pf` blocks this gap. In default mode without a lock, all traffic goes to `en0` until the new routes are there, and new connections start there and stay there.
- Replace runs at **each** connect (placeholder, then the real config, D:770), and at each new address. If the second half fails, the gap lasts until the next try after 5 s.
- The screen shows "Internet traffic waits until the VPN is up." or "… until the new exit works." (UI:200-202). The exception of UI 3.2 needs the problem `setupFailed` (UI:215), so it does not cover this.
- §1.1 says "Without a working lock: the same" as the official app (D:35). NetworkExtension changes the settings of one device. It is not known to have this gap.

FIX: §5.3.5, Replace, when `lock` is not `ok`: open the new device first, set its addresses, move the four `/1` routes to it (`RTM_CHANGE`, or delete and add one after the other), and close the old device last. If the new device fails, the old one stays open without a sender, so the traffic waits. With a working lock the present order stays. Until this is built, UI 3.2 must use its second text for each `lock` that is not `ok`, not only with `setupFailed`.
VERIFY: `FakeSystem` test: with `broken`, no moment between two calls has a wish that is on and no `/1` route. First install: `route -n monitor` during an exit change with the anchor emptied by hand.
RESOLUTION: N13: the new device opens first, in both modes, then the routes move, then the old one closes (§5.3.5). So there is one order and not two. The one case left, the same address on both devices, is in §9.4 item 2. With a broken lock the text never says that traffic waits (UI 3.2).

### SE-7 [medium] [fixed] The texts of strict mode and of the kill switch promise what the design does not do
PROBLEM: E5 permits no claim of leak protection without a self-test. These texts are fixed:
- Kill switch: "The VPN comes back after a restart of this Mac, before you log in. Until it is up, this Mac has no internet." (UI:660). With FileVault, the daemon starts only **after** the first password, and macOS uses the network before (D:759). This undoes a part of the fix of LK-4. If the lock fails at boot, the Mac is open until the tunnel is up (D:761).
- Strict mode: "Blocks all traffic outside the VPN, also the local network" and "Ombra connects only if the leak lock passes its test." (UI:661). At a start of the daemon (crash, upgrade, boot with the kill switch) the tunnel comes up also with a broken lock (D:238). After a restart without the kill switch, the Mac is open (D:256). No text says either.
- Strict mode on and the lock broken: "Allow local network access" is grey with "Strict Leak Prevention turns this off." (UI:669). But the local network is open then. Notice 5 adds "The local network is not blocked." only "with `lan` off" (UI:343), and strict mode does not change `lan`. So a failed lock is shown as active for the local network.

FIX:
1. Kill switch: "The VPN comes back after a restart of this Mac. With FileVault, this is after you enter your password: before that, macOS can use the network." The sentence about the internet only as "can be without internet".
2. Strict mode: add "It works only while the VPN is on. After a restart, turn the VPN on again, or use the kill switch." Replace "Ombra connects only if" by "A connect needs".
3. The rows of UI 8.4 and 8.5 and notice 5 use "strict or `lan` off" for "The local network is not blocked.", and this text wins over "turns this off". In strict mode, notice 5 starts with "Strict mode does not hold now:".

VERIFY: `Wording` test: with `lock = broken`, no text says that the local network is blocked, for the four combinations of `strict` and `lan`. A text review against §6.2 and §4.4.1.
RESOLUTION: The texts of both switches are new, together with XP-10 (UI 8.4). "The local network is not blocked" uses "strict or lan off" and wins over "turns this off" (UI 8.5). Notice 5 starts with "Strict mode does not hold now." in strict mode.

### SE-8 [medium] [fixed] The new account number can be selected, so a normal copy goes around all clipboard rules
PROBLEM: on the page G5 the number "can be selected" (UI:784). The Edit menu has the standard items, and the app menu has "Services" (UI:1349-1351).
- Command-C on the selected number writes it to the clipboard without `.currentHostOnly`, without the two marks, and without the 60 s limit of §8.9 (D:1163). It can go to other devices with Universal Clipboard, stays in clipboard managers, and is never cleared. The page says that the rules of 7.4 apply (UI:785).
- The context menu and "Services" can give the selected text to other programs. This is the moment when the user must save the number, so the key is likely.

FIX: G5 and the section Account: the number is a `Text` without `.textSelection`. Only the button copies. Command-C while the page G5 is in front does the same as "Copy Account Number". `CLAUDE.md`: "never `.textSelection` on a secret". The log-in field keeps normal editing.
VERIFY: A source test: no `.textSelection` in `NewAccountView.swift` and `AccountView.swift`. T28: Command-A, Command-C on G5, then `osascript -e 'clipboard info'` shows the marks, and the clipboard is empty after 60 s.
RESOLUTION: No `.textSelection` on the number in G5 and Account, Command-C on G5 is the copy button (UI 7.2, G5, DESIGN §8.9). `CLAUDE.md` gets the rule, and a test searches the two files.

### SE-9 [medium] [fixed] One Touch ID prompt opens the account for as long as the window is open, and its fallback is too wide
PROBLEM:
- "One time for each visit" (D:1161) ends only when the section or the window closes. A Mac window stays open for days. The reference ends the visit when the app leaves the screen (`A/ui/settings/AccountScreen.kt:77`, `AccountViewModel.kt:66-71`), and "an answer that comes after the visit ended is dropped". So the Mac is weaker than the rule that it copies.
- In this time the number can stay on the screen, and "Delete Account", which nobody can undo, needs no new prompt (UI:604).
- "If macOS cannot ask: a normal dialog" (D:1161, UI:604) does not say which errors count. If each error of `LAContext` leads to a dialog, one click is sufficient. §9.1 says "Touch ID stops the click on the number" for a program with Accessibility rights (D:1187). Android runs nothing after a cancel or an error (`A/ui/ScreenLock.kt:11-14`).

FIX: §8.9 and UI 7.4: a visit also ends when the app is no longer the active one, when the display sleeps or the session is locked, and after 2 minutes. Then the number hides, and a late answer is dropped. "Delete Account" always asks again. The normal dialog comes only if `canEvaluatePolicy` fails before a prompt, for example with `LAError.passcodeNotSet`. After a cancel or an error of the prompt itself, nothing happens. The log of the first install shows if a self-signed app gets the prompt (O-17).
VERIFY: Swift tests with a fake context: cancel, lockout and not interactive give no number. App not active, then active: the number is nil and a new prompt comes. T27.
RESOLUTION: A visit ends as in the fix, "Delete Account" always asks, and the normal dialog is only for a Mac that cannot ask (UI 7.4, DESIGN §8.9). The time of the prompt itself does not end the visit.

### SE-10 [medium] [fixed] When the service is down and the lock does not work, the app warns about "no internet", but the Mac is open
PROBLEM: G1, G2 and Help have only sentences for a closed Mac: "This Mac can be without internet until the service answers." (UI:733), "This Mac can be without internet, because the lock is still on." (UI:740).
- In default mode without a lock, a dead daemon leaves no device, no route and no rule. Traffic goes direct (D:728). After three short runs, recovery mode makes this permanent, because it has no core (D:342). The user turned the VPN on, and no text says that it is off.
- In recovery mode the menu line can say "Routing only: the leak lock does not work" (UI:434). There is no routing at that time. The same line shows during a connect before the first device exists.
- G2 reads the word `pf` in `net.filter_state`. LG-1 found that this word stays while `pf` is off, so "the lock is still on" is not proven either.

FIX:
1. G2 with `serviceFault`, `phase` not `off` and `lock` not `ok`: "The VPN is not up. This Mac uses the internet without it."
2. G2 without an answer, last wish on, and no `pf` in the sysctl: "The VPN can be down. This Mac can use the internet without it." With `pf`: keep the text with "can be".
3. "Routing only" shows only while `phase` is `connected`. In each other phase with `broken`: "Leak lock does not work".

VERIFY: `Wording` and `ServiceText` tests for `serviceFault`, `silent` and `connecting`, each with the three lock values. T5 with the anchor emptied by hand: read the page in the seconds without a daemon.
RESOLUTION: G2 has one line for each of the three cases, G1 says "can be down", and "Routing only" shows only while connected (UI G1, G2, 3.2, 4.2).

### SE-11 [low] [fixed] Two faults stay quiet
PROBLEM: E9 wants the truth, not only a log line.
- Strict mode, test 2 of §5.7.6: `pf` lets no answer in. The result is "connected, no traffic, a log line" (D:660, D:856). The screen is green with "Traffic is protected.", and nothing works.
- `lock = off` has no time limit. If each self-test ends without a result (D:640), the app says "Leak lock not tested yet" for ever, with no notice and no repair (UI:319).

FIX: with the exact test of SE-1, strict mode can show `lockFailed` while connected, with the text "The leak lock blocks the VPN itself. Turn strict mode off, or save diagnostics.", and keep the rules. `off` for 60 s while `connected` and `online` becomes `broken`, with its own log line.
VERIFY: Scripts of `Control` for both cases. `FakeSystem` with `NoResult` for 60 s.
RESOLUTION: Strict mode gives `blocked`: phase `connecting` with `lockFailed` and its own text, and the rules stay (§5.7.6, UI 4.4). `off` for 60 s counts as `broken` (§5.7.5).

### SE-12 [low] [fixed] The user can no longer lock the Mac before the first network comes
PROBLEM: `connect` while offline gets `noInternet` and stores no wish (N8, D:132). So a user in a hotel must join the network first, and all programs send before the connect. "Automatically connect at launch" also waits for the network first (UI:804). The core has the opposite rule on purpose: a connect without a network captures traffic, "so apps do not send outside the tunnel when the network comes" (`core:tunnel_state.rs:553-554`). The old design had this property. N8 follows the official app, but §9.2 and §9.4 do not name the cost.
FIX: minimum: a line in §9.4 and in the README: "To be covered from the first packet, connect before you leave a good network, and keep the VPN on." Better, and small: in strict mode, `connect` while offline stores the wish and loads the closed rules, `problem = noInternet`, and the first test result on the new network decides as in §4.4.1.
VERIFY: For the second form: script `connect` offline, network comes, test `Broken`: `unlock`, wish off, `lockFailed`.
RESOLUTION: The minimum of the fix: §9.4 item 14 and the README. The second form is not built: strict mode refuses a connect without a proven lock (E4, N6), offline nothing can prove it, and the official app also refuses an offline connect.

### SE-13 [low] [fixed] Another program of the user can give a menu key to "Quit and Disconnect"
PROBLEM: §8.8 says that no value in `UserDefaults` can disconnect (D:1157). But macOS reads `NSUserKeyEquivalents` from the same domain. It gives a menu item of this name another key. "Quit and Disconnect" and "Disconnect" are now real menu items (UI:1349, UI:1353). A program can write the pair "Quit and Disconnect" and Command-Q. Then the key that the user knows as "Close Window" ends the VPN. The same domain has the visibility of the status item. (Known behaviour of AppKit, not tested with this app.)
FIX: `NSMenuItem.usesUserKeyEquivalents = false` before the first menu is made (`AppKit/NSMenuItem.h:38`). Correct the sentence in §8.8: "can hide the icon".
VERIFY: `defaults write app.ombra.mac NSUserKeyEquivalents -dict "Quit and Disconnect" "@q"`, start the app with the fake daemon, press Command-Q: the window closes, and no `disconnect` goes out.
RESOLUTION: `NSMenuItem.usesUserKeyEquivalents = false` before the first menu (UI 12.3, DESIGN §8.3). §8.8 and T24 are corrected.

### SE-14 [low] [fixed] The open local network has no text about its cost, and one comment in the rules is not true
PROBLEM: with `lan` on, `pass in … from { private ranges } to any` lets each device of the network reach each service of the Mac (D:591, D:593). This is E4 and equal to the official app. But the switch says only "Printers, shares and AirPlay work while the VPN is on." (UI:669). A user on a hotel network sees "Traffic is protected." and cannot know it.
The comment "Redirects are not accepted" (D:576) is false in default mode: the rule at D:593 accepts each ICMPv6 type from `fe80::/10`, and this Mac has `net.inet6.icmp6.rediraccept = 1`. The effect is small, because `pf` still blocks public addresses on `en0`.
FIX: the switch text gets: "Devices on this network can also reach this Mac. Turn it off on a network that you do not trust." Add two rules before part L: `block drop in quick inet proto icmp all icmp-type redir` and `block drop in quick inet6 proto icmp6 all icmp6-type redir` (syntax checked with `pfctl -nf -`, exit 0).
VERIFY: `fixtures/pf`. T9 after the change: printer, AirPlay and a file server still work.
RESOLUTION: The switch text names the cost (UI 8.5). Two redirect rules stand before the parts O and L, and the full text passes `pfctl -nf` (DESIGN §5.7.3).

### SE-15 [low] [fixed] The wish file has two gaps
PROBLEM:
- The table of §5.9 has no row for a boot ID that cannot be read. `files.rs:259-264` gives an error when the sysctl is absent or has another form. At a start, nobody knows then if the UUID is of this boot. At a `connect`, nobody knows what to write.
- `set {"killSwitch":true}` while the wish is on writes two files (D:698, D:942). If the Mac loses power between them, `settings.json` says "on" and `wanted` has the old UUID. After the restart the wish is off, the file is deleted, and the switch shows on.

FIX: a row in §5.9: "The boot ID cannot be read: on." `connect` then writes `always`, and the log has a line. Order: to turn the switch on, write `wanted` first and `settings.json` second. To turn it off, the opposite order. At a start with another boot ID and `killSwitch` true, the wish is on.
VERIFY: Unit tests: sysctl error at the start and at a `connect`. A stop after the first of the two writes, in both directions, then a start with another boot ID.
RESOLUTION: A row for an unreadable boot ID, and the order of the two writes (§5.9). With this order a stop always leaves `always`, so the third rule of the fix has no case and is not necessary.

### SE-16 [low] [fixed] After a full disk at account creation, two rules disagree, and the number can be lost
PROBLEM: §5.3.2 says "After an error: `set_in_new_account_flow(false)`" (D:381). §5.3.4 says that after `saveFailed` the page with the number opens, so that the user can write it down (D:411). With the first rule the flow is closed: the user is in the main view with an account whose number is only in memory. After a payment and a restart of the daemon, nobody can use the account.
FIX: §5.3.2: "After an error, and only if no account exists, …". So `saveFailed` keeps the flow open.
VERIFY: The script "account creation with a failed disk write" of §14.2 asks for `newAccount = true` and a good answer to `accountNumber`.
RESOLUTION: §5.3.2: the flow closes only if the core has no account. §5.3.4 and the script of §14.2 agree.

## Checked and sound
- Strict mode: the order lock, self-test, then connect. `lockFailed` opens the lock and deletes the wish. No timer, error or lost client opens it. `strict` and `lan` stay after a log out. A failed `set {"strict":true}` goes back and stores nothing.
- `lock` is never `ok` without a counter that only the test packet moves, and it goes back to `off` at a network change. The faults above are about words and about N2, not about a false `ok`.
- N1: with `no state` in part L, a switch to strict mode works without a flush. No other rule makes a state for the local ranges, because the daemon group is the only one. So the replacement of LK-6 has a reason and is correct.
- Part O: only existing `utun` names. Part U is before it, so our own device never uses the open rule. The outer packets of other tunnels do not get a pass on `en0`.
- Restart: a UUID of another boot opens the Mac, `always`, an empty and a damaged file keep it closed. This is E4, and row 10 of UI 3.1 says that the VPN is off.
- Speed mode: the socket is bound by the interface index (`core:net.rs:66-67`), belongs to the daemon group, and `pf` keeps its state on that interface. Forged ICMP errors cost a reconnect (`ICMP_ERRNOS` is empty here, `core:quicwg.rs:1068`, EX-140). Nothing changes the protocol by itself.
- MTU: the core limits it to 1280 to 1420 a second time (`core:udp_tunnel.rs`, `tunnel_mtu`). Key age: a new key is made before each new tunnel, also without a disconnect (`core:client_state.rs:490`, `:1087-1095`).
- SNI host: the certificate of the relay is compared byte for byte, and the name does not count (`core:quicwg.rs:1852`).
- API host: no command and no setting reaches it, the search test has the right names (`core:client_state.rs:333`, `:367`), and the core ignores `url_override` (`core:manager.rs:249-250`).
- Custom DNS: typed public addresses, host routes only into the tunnel. Local, loopback and multicast addresses are refused, also in the IPv4-mapped form.
- The number in the daemon: one reply type, no `Debug` text, no state, no log line. A crash report has no heap, and core dumps are off. The entitlements file has no debugger right.
- `log`: no setting value except "is the default". The text of failed `-s` commands stays out.
- App: no URL scheme, no App Intents, no scripting, restoration off, and `BundleCheck` also reads the localized keys. An Apple event "quit" leaves the VPN on.
- Unchanged and still correct: pin, console check for each message and push, safe open, sandbox before the network code, lock before the sandbox, DHCP rules with `user 0`, no `--cleanup` at an upgrade, script rules for root.
