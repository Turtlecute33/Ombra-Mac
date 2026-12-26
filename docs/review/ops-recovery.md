# Review: failure and recovery in daily use (OR)

Checked: `docs/DESIGN.md` in full, against 21 failure cases on a Mac that has no second computer near it. For each state: what the daemon does, what the menu bar shows, and if there is a way out without the internet and without a document.
How: by reading the research (MT, MP, CB, UA), the core source (`core:` = `rust/obscura-core/src/` of the Ombra repo), Homebrew 7.0.22 (`brew:` = `Library/Homebrew/`) and the SDK 27.3 headers, plus one test on a full throwaway APFS image. No root command ran. No network state was changed.

### OR-1 [critical] [fixed] A failure after the lock takes away the Disconnect button, also after each restart

PROBLEM: §5.2 loads the lock in step 6 and starts the XPC listener in step 11. Each failure between them ends the process, and the lock stays. launchd starts the daemon again (`KeepAlive`), and it locks and stops again. A restart of the Mac does not help, because `wanted` is on the disk and step 6 runs first. The app has no service to talk to, so Disconnect does nothing. Real causes:
- The sandbox call fails after a macOS update (step 7, §9.4 item 7).
- `Manager::new` returns an error (step 10). The design has no rule for this. The core returns an error when it cannot read `config.json` (`core:config/persistence.rs:123`), when it cannot move a damaged file (`:148-157`), and when it cannot write a new one, for example on a full disk (`:164`).
- A bad update: the new core panics soon after its start. `panic = "abort"` ends the process each time (§5.12).

The only way out is `--cleanup` in Terminal. The owner must know the command while the Mac has no internet.

FIX: Change §5.2 in three points.
1. Start the XPC listener directly after the lock (step 7), before the sandbox and the core. A pin error still ends the process (MP-25).
2. New rule: "After step 7, a failure does not end the process. The daemon goes to **recovery mode**: no core, no tokio runtime, no socket. The lock stays. It answers only `hello`, `disconnect` and `connect`. The state is `phase = locked`, `problem = serviceFault`. `disconnect` runs `Machine::unlock`. `connect` means "try again": the daemon exits, and launchd starts it." This keeps F10: no network code runs without the sandbox, and nothing opens by itself.
3. New file `starts` in §5.9: one line with the boot session UUID and a count. The count goes up before the core starts. The daemon deletes the file after 60 s of run time, at `SIGTERM` and at "try again". A count of 3 in the same boot starts recovery mode. A write error on this file is ignored. Estimate: 30 lines for all three points.

VERIFY: Scripted tests (§14.2): sandbox error, `Manager::new` error, and three short runs. Each one ends in `locked` with `serviceFault`, and `disconnect` gives `unlocked`. Probe P9: the listener works when it starts before the profile, and still answers after it. Owner test: install a test build that panics 5 s after the start, connect, restart the Mac, press Disconnect.

RESOLUTION: §5.2 and §5.2.1. The listener starts before the sandbox and the core. `starts` counts short runs. There is no handler for `SIGTERM` (SM-6), so `postinstall` deletes `starts`: an upgrade is not a short run. P9 tests the order.

### OR-2 [high] [fixed] The app calls each dead daemon "updated", and its advice needs the internet

PROBLEM: §8.6 has four cases. None of them is "the service does not start".
- `mismatch` is "enabled, but no reply to `hello` in 3 s, two times". That is 6 s. launchd waits up to 10 s between starts (`man launchd.plist`, `ThrottleInterval`; §2.2 keeps the default). So a normal crash soon after a start shows "Ombra was updated". A crash loop shows the same wrong text. The button "Open again" cannot help.
- `missing` shows the `brew` command. If the lock is still loaded, `brew` cannot download.
- `disabled` tells what is true after a restart. It does not tell that the Mac has no internet now.
- Only `mismatch` shows the recovery command, and only after the reinstall text.
- §8.3 has no icon for these cases.

FIX:
1. `updated` only if the version in `Info.plist` on the disk is different from the version of the running app. Else the case is `notRunning`: "The Ombra service does not start." Show it after 15 s, not 6 s.
2. The app reads the sysctl `net.filter_state` with each of these cases. A normal user can read it [checked]. If it contains `pf` (MT-18), the first line is: "This Mac has no internet, because the lock is still on."
3. One shared block `RecoveryView` in all cases except `running`, above each text that needs a download:
   - "Open the lock: paste this in Terminal", the command of §5.13, Copy.
   - "Without Terminal: turn off Ombra in System Settings > General > Login Items, then restart the Mac." After that restart no daemon runs, so no rule loads (MT-25, last row: likely, not tested).
4. The icon is "problem" in each case except `checking` and `running`.

VERIFY: Swift tests for each case with the lock flag on and off. P2 prints `net.filter_state` as the normal user. Owner test, new part of T14: turn the daemon off in Login Items while locked, restart, check that the internet works and that the text is correct. Also check the name that Login Items shows (MP-2).

RESOLUTION: §8.6. The version test, the lock line from `net.filter_state`, the ways out before the reinstall text, 15 s.

### OR-3 [high] [fixed] The fix button for an expired account opens a page that the lock blocks

PROBLEM: §8.4 gives the button "Open obscura.com" for `accountExpired`. In this state the phase is `connecting`: the DNS server is a placeholder and `pf` drops all traffic of the browser (§4.4). The page cannot load. The same is true for each problem that needs the web: `noSlotsLeft` (the user must remove a device on the web site), `tooOld` (`brew upgrade`), `invalidAccount`. The owner sees a button that does nothing, on a Mac without internet. There is also no warning before the date: only "23 days left" in the footer. The official app has a warning row (UA-21).

FIX:
1. Rule in §8.4: "While `wanted` is on, a button that needs the internet first disconnects and says so." Text: "Your account has no time left. This Mac has no internet until you disconnect. Add time on another device, or disconnect to do it here." Buttons: "Disconnect and open obscura.com", "Check now".
2. "Check now" sends `refresh`. The core then connects at once when the account is active (`core:client_state.rs:1062-1065`). Without it, the next try can come 5 minutes later (`core:tunnel_state.rs:653`).
3. With 7 days or less, the footer line has the warning colour and a symbol, and is a link to the Account tab.

VERIFY: `Wording` test: for each problem code with `wanted` on, no action is a plain link. Swift test: the button sends `disconnect`, waits for `unlocked`, then opens the URL.

RESOLUTION: §7.5 and §8.4. No button that needs the internet while locked, "Check now" sends `refresh`, and a warning from 7 days on. The combined button "Disconnect and open" is rejected: one click would open the lock and send traffic at the same time (UX-2). After Disconnect the button is there.

### OR-4 [high] [fixed] After a config reset, the Login view replaces the menu, and Disconnect is gone

PROBLEM: The core resets a `config.json` that does not parse to the default and continues (`core:config/persistence.rs:124-166`). The account number is then gone, but `wanted` stays on, so the Mac stays locked with `notLoggedIn`. §8.4 says that Login is "in the menu when no login exists" and lists only the number field and Log in. The owner has no internet, no Disconnect button, and possibly keeps the number in a password manager that needs the internet.

FIX: Add to §8.4: "If `wanted` is on, the Login view also has the headline 'Locked, not logged in', the sentence 'This Mac has no internet until you log in or disconnect', and the Disconnect button." The daemon accepts `login` while locked. The core keeps the wanted tunnel in this case (`core:client_state.rs`, `kept_tunnel`).

VERIFY: Swift test: state `{wanted: true, loggedIn: false}` shows Disconnect. Scripted test: a damaged `config.json` at start gives `locked` or `connecting` with `notLoggedIn`, and both `login` and `disconnect` work.

RESOLUTION: §8.4 Login. `StatusView` with Disconnect stays above the form.

### OR-5 [high] [fixed] The app in the Trash leaves a locked Mac without any control

PROBLEM: The daemon, its plist and `wanted` are outside the app (§13.2). If the user drags `Ombra.app` to the Trash while locked, the daemon continues and locks again after each restart. While the tunnel works, nobody sees this. When the account expires or the relay fails, the Mac has no internet, no icon and no text. The design does not name this case (§6.10 has only `brew` and the script). The recovery command is only in the app and in the README, which is online.
The daemon must not unlock by itself when the app is gone: a process of an admin user can rename the bundle without root (MP-5), so this would be a disconnect command without the pin.

FIX:
1. New §6.14: "The app is deleted while locked. The lock stays. Ways out, none needs the internet: put the app back from the Trash (a copy passes the pin, MP-26), `brew uninstall --cask ombra`, the command of §5.13, or Login Items off and a restart (OR-2)."
2. The first-run card (§8.6) gets one more line: "If Ombra is gone and this Mac has no internet: turn off Ombra in Login Items, then restart." This line is the only one that the user can remember, so use the same words everywhere.
3. The cask gets a `caveats` text with the same line and the command. Homebrew prints it at the install.
4. The certificate has `O=Ombra`, so that the user can find the entry in Login Items (MP-2, not proven).

VERIFY: Owner test: connect, move the app to the Trash, empty it, restart. Then use only System Settings to get the internet back. Second run with `brew uninstall`, with Wi-Fi off.

RESOLUTION: §6.14, §5.13 "Ways out", `caveats` in §13.6, T14.

### OR-6 [high] [fixed] The menu bar icon is the only control, and it can be absent

PROBLEM: §8.3 has a `MenuBarExtra`, no main window and no Dock icon. The icon can be absent in three normal cases:
- The user turned it off. The Mac rules say it: "The user can turn it off" (`macos/CLAUDE.md`, line 73).
- The menu bar is full. On a MacBook with a notch, icons can then be hidden.
- The app does not run after a restart. "Open at login" has no default in §8.4. The lock does come back at each boot (D7).

The design does not say what a second open of the app does. With only a `MenuBarExtra`, a running app shows nothing when the user opens it in Finder or Spotlight. The Mac can thus be locked while the user cannot reach Disconnect. The official app opens its window in this case (`apple/client/macOS/ClientApp.swift:281`).

FIX:
1. §8.3: `applicationShouldHandleReopen` opens the Settings window. The first start does the same if `introSeen` is false.
2. The General tab starts with the same status block as the menu: headline, detail, problem, Connect or Disconnect, and `RecoveryView` (OR-2). It is the same view, so there is no second logic.
3. "Open at login" is on from the first Connect. The first-run card says it. If the user turns it off while `wanted` is on, one line says: "After a restart, this Mac is locked and Ombra does not show."

VERIFY: Owner test: turn off the icon in System Settings, open Ombra from Spotlight, press Disconnect. Swift test: the General tab has the button in each phase.

RESOLUTION: §8.3 (reopen shows Settings with `StatusView`) and §8.4 (login item registered at the first login).

### OR-7 [high] [fixed] A wrong mode on the state folder leaves the Mac open after a restart

PROBLEM: §5.2 step 4 stops the daemon if the folder is a link, or if owner or mode are not `root` and 0700. The lock comes only in step 6. After a restart no rule is loaded (MT-25), so the Mac is open while `wanted` is on, and the daemon stops every 10 s. This is against F5 and against §5.9, which says that a `wanted` that cannot be read counts as on. The app shows "Ombra was updated" (OR-2). Possible causes: a restore, a migration, a repair script, or a `chmod` by hand.

FIX: Change step 4: "If the folder exists but is not correct, treat `wanted` as on. Load the lock (it needs no file), then go to recovery mode (OR-1) with `problem = serviceFault`. If only the mode is wrong and the owner is root, set 0700 and continue." Only an absent folder means "new installation, `wanted` off".

VERIFY: Unit tests in `files` and `state`: wrong mode, wrong owner, link, absent folder. Only the last one gives no lock. Owner test: `sudo chmod 755` on the folder while locked, restart, then T1.

RESOLUTION: §5.2, table of step 3.

### OR-8 [high] [fixed] The captive portal hint comes late or never, and the sign-in page may not open

PROBLEM: §6.12 shows the hint when "the phase is `connecting` for more than 10 s with `noRelay` or `apiUnreachable`".
- The first error of a relay race without an answer comes after 20 s (`core:relay_selection.rs:111`). Before that the core has no error (`core:tunnel_state.rs:112`). Then §8.2 waits 5 s more. So the hint needs about 25 s, not 10 s.
- The hint does not come in the phase `reconnecting`. This is the usual second day in a hotel: the Mac wakes, joins the known network, and QUIC moves to the new socket without an error (`core:quicwg.rs:684-698`). Then the probes fail, and the core reports `reconnecting` (`core:manager.rs:173`) until a tunnel works.
- After Disconnect, macOS possibly does not show its sign-in window again, because the check ran at the join and `pf` blocked it (MT-14, MT-27). Not proven. The owner then has a network without a page.
- No owner test covers a captive portal. T8 only measures time.

FIX: New text for §6.12:
1. "The hint shows in `connecting` or `reconnecting`, as soon as the problem is `noRelay` or `apiUnreachable`, or after 10 s without a tunnel and without an error."
2. "The hint has the button 'Disconnect and open the sign-in page'. After `unlocked` the app opens `http://captive.apple.com` in the default browser. Until the next Connect the menu says: 'Not protected. Sign in to the network, then press Connect.'" Add the host to §10.1 (browser, only after a click).

VERIFY: `Wording` tests for both phases. New owner test T19: join a network with a sign-in page, first by a new join, then by a wake with an expired session. Record the time to the hint and if the page opens. A phone hotspot with a portal page, or a guest network, is sufficient.

RESOLUTION: §6.12 and §7.5. The text comes after 10 s in `connecting`, which now also covers a lost tunnel. The text names `captive.apple.com`. The button is rejected for the reason in OR-3. T20 is the test.

### OR-9 [high] [fixed] `brew upgrade` opens the lock and deletes the wish of the user

PROBLEM: §6.9 accepts that an upgrade runs `--cleanup`. Homebrew skips only `signal` at an upgrade (`brew:cask/artifact/abstract_uninstall.rb:41,75`), so `script:` runs. `--cleanup` deletes `wanted`. A plain `brew upgrade` updates all casks, so the user does not think of the VPN. After it the Mac is open until the user looks at the icon, also after the next restart. F5 says that only the user or a recovery command opens the lock. The README is not a sufficient notice for a daily command. D8 lists only two options and compares them as if no third one exists.

FIX: Add a second fixed argument `--suspend` for the cask, next to `--cleanup`. It does the same steps, but step 1 renames `wanted` to `wanted.suspended`. `postinstall` renames it back if the file is younger than 10 minutes, before it starts the daemon. So the lock is open only between the uninstall step and the install step, and the VPN comes back without a click. A plain uninstall leaves only a small file, which `--zap` deletes. `--cleanup` by hand still deletes the wish. Estimate: 10 lines. Change D8 to this default. Correct §5.2 step 1, §5.13, §6.9 and the cask.

VERIFY: Unit test for both arguments in `cleanup`. Owner test, new part of T15: connect, `brew upgrade` to a new version, look at the state without a click. Measure the open time. Then `brew uninstall`: the internet works and stays.

RESOLUTION: §6.9, D8. See PI-3: the lock stays closed at an upgrade, so no suspended wish is necessary.

### OR-10 [medium] [fixed] "Restart the Mac" is the only advice for a broken lock, and it may never help

PROBLEM: §5.7.5 gives one text for `broken`: "Not protected. Restart the Mac." If a macOS update changed `pf` (UA-25, MT-24), the state is the same after the restart, and the text sends the owner around in a circle. From `unlocked`, §6.3 refuses the connect with `lockFailed`, and no text exists for this code. Two more causes give the same wrong text:
- A sysctl of §5.7.4 step 5 has another name after an update. "A wrong value gives `Broken`", and an absent value is not defined.
- An application firewall (Little Snitch, LuLu) stops or holds the test connection to `192.0.2.1` before `pf` sees it. The counter stays the same and the connect ends with a timeout, so step 4 gives `Broken`. This behaviour is not tested. MT-26 says that the user must permit the daemon, but the design does not name these programs. Before the login nobody can answer their question, so the tunnel cannot start at boot. Each release has a new code hash, so the question can come again.

FIX:
1. An absent sysctl gives `untested`, not `broken`.
2. If `broken` stays in the first 10 minutes after a boot (`kern.boottime`), the text is: "The lock does not work on this Mac now. A macOS update or a firewall app can be the cause. Do not trust Ombra until an update."
3. Text for `lockFailed`: "Ombra could not lock this Mac, so it did not connect."
4. README and About > known limits: "If you use Little Snitch or LuLu, permit `app.ombra.mac.daemon` for all connections, also before login."

VERIFY: Unit test: absent sysctl. `Wording` test: `broken` early after a boot and later. Owner test, only if such a program is installed: deny the daemon, read the state, permit it, restart.

RESOLUTION: §5.7.5 and the row `lock = broken` of §8.4. One text names both causes, so no boot time test is necessary. An absent sysctl does not give `broken`, but it takes "Protected" away. §13.7 has the README line. Text for `lockFailed` in §7.5.

### OR-11 [medium] [fixed] Disconnect does not repair a stale API address, but the design says that it does

PROBLEM: §18 says that with a dead cached API address "the user must disconnect one time". That is not sufficient. The lookup starts only with an API call (`core:dns.rs:26-57`). After Disconnect the daemon makes no API call: the next one is up to 12 hours away (§5.3). At the next Connect, §6.3 loads the lock in step 3 and starts the core in step 5, so the lookup is blocked again. The backup host has no built-in address and has the same problem (MT-17). The owner can press Connect and Disconnect without end and sees `apiUnreachable` each time.

FIX: Add step 5 to §6.7: "If the last problem was `apiUnreachable`, call `get_account_info` one time after the unlock. This looks up the API names on the open network and stores them." Change §18 to: "The user must disconnect, wait for the check, and connect again." The app shows "Checking the Obscura server" while the call runs. A built-in address for the backup host is a better fix in the core, but it must come from the owner's repo (D2).

VERIFY: Scripted test: problem `apiUnreachable`, `disconnect`, then exactly one `get_account_info` call after `unlock`. Core test with a cache that holds a dead address.

RESOLUTION: §6.7 step 4 and §18.

### OR-12 [medium] [fixed] Unlock has no failure path

PROBLEM: §6.7 is "`Machine::unlock`. Reply `ok`. Push `unlocked`." A `pfctl` call can fail or reach its 5 s limit (§5.7.1). `wanted` is already deleted, and the anchor can still hold the rules. The app then shows "Not protected" while `pf` blocks the Mac, and Connect is the only button. §7.5 has no code for this. `pfctl -X` also returns an error when another program ran `pfctl -d`, because that deletes all tokens (MT-23). This must not count as a failure.

FIX: "`unlock` runs all its steps, also after an error. Then it reads `pfctl -a com.apple/000.ombra -s rules`. If the anchor is empty, the unlock is complete, whatever the token call returned. If not, it tries again one time. If the rules are still there: reply `unlockFailed`, stay in `locked`, and show 'The lock did not open. Restart the Mac.'" The restart works, because `wanted` is gone. `--cleanup` uses the same function.

VERIFY: `FakeSystem` tests: flush fails one time, flush always fails, token unknown, `pfctl` timeout.

RESOLUTION: §5.7.4 `unlock`, code `unlockFailed` in §7.5. `--cleanup` uses the same function.

### OR-13 [medium] [fixed] `preinstall` stops the daemon before its own checks

PROBLEM: §6.1 step 2 runs `launchctl bootout` first, and then stops with an error if `/Applications/Ombra.localized` exists. With a direct install over a locked Mac (§6.9), a failed check leaves no daemon, a closed lock and no internet. The same is true if `postinstall` fails after `bootout`. The owner sees an installer error, and the app shows `mismatch`.

FIX: Order in `preinstall`: all checks first (folder name, macOS version, free space), `bootout` last. If `postinstall` cannot start the job, it prints the command of §5.13 as its last line and exits with an error. It never runs `--cleanup` by itself. `install.zsh` prints the same line for each error of `installer`.

VERIFY: Shell test of `preinstall` with a stub `launchctl`: a failed check makes no `bootout` call. Owner test, new part of T15: make the folder `Ombra.localized`, install over a locked Mac, check that the tunnel stays up.

RESOLUTION: §6.1 and §13.3. See PI-13. A test for free space is not there: Installer does it.

### OR-14 [medium] [fixed] With two users, one app stays in a state that has no text

PROBLEM: §7.3 refuses each message of a user who does not own the console, with `notAllowed`. §8.2 has no `service` value for this reply to `hello`, and §8.6 has no text. Case: user A is in the background, the daemon starts again (update, crash), the app of A sends `hello` and gets `notAllowed`. When A comes back, nothing sends `hello` again. The menu of A stays wrong until A quits the app. In the other direction, an old session of A still gets pushes, because the check is only for messages to the daemon. User B has the lock and the tunnel too, because `pf` is for the full Mac, but has no icon and no explanation until B opens the app.

FIX:
1. The app closes its session at `NSWorkspace.sessionDidResignActiveNotification` and opens a new one at `sessionDidBecomeActiveNotification`. This also stops pushes to a background user.
2. `notAllowed` to `hello` shows "Another user of this Mac controls Ombra now", and the app tries again with the normal delays.
3. §9.1, row "Other local user": add "The user at the screen can disconnect and log out for all users".

VERIFY: Swift test with the fake client: `notAllowed`, then an active session, gives `running`. T16 with fast user switching: daemon restart while A is in the background, then back to A.

RESOLUTION: §8.2 (session notifications), §7.3 point 4, §9.1. There is no `notAllowed` text: the app of a background user has no session and no screen.

### OR-15 [medium] [fixed] Another VPN can break name lookups while the app shows "Protected"

PROBLEM: The official app is on this Mac and has an on-demand rule, so it can start by itself (MT-26). Its service has `PrimaryRank: First`, ours has `OverridePrimary` (MT-13). Nobody has tested which one wins. If the other one wins, all lookups go to its tunnel, `pf` blocks its outer packets, and no name resolves. §7.4 shows "Protected" for `connected` and `lock == ok`, whatever `problem` says. §6.13 gives the code `otherVpn` but no text for the user. A VPN that is not primary (a WireGuard tunnel to one network, a mesh VPN) is not found at all: after the lock it stops without a message. No test in §14.4 covers a second VPN.

FIX:
1. §7.4: "Protected" also needs `problem != otherVpn`. With `otherVpn` the headline is "Another VPN is on".
2. Text: "Turn off the other VPN, and its 'connect on demand' switch, in System Settings > VPN. It cannot connect while Ombra is on." Button: "Open VPN settings". This works without the internet. Use the same text for `otherVpnActive`.
3. README: "Other VPN and mesh apps do not work while Ombra is on."

VERIFY: `Wording` test. New owner test T20: connect Ombra, then turn on the official app, and try the other order at a boot. Record the primary interface, the resolver list and the text.

RESOLUTION: §7.4 ("Protected" needs no problem), §7.5 `otherVpn`, §13.7, T21.

### OR-16 [medium] [fixed] An exit that the service removed gives only "Cannot connect"

PROBLEM: The daemon checks the exit against the list only at `set` (§7.6). If the service later removes the city, each connect fails with `NoExit`. The core maps this to `Other` (`core:errors.rs:95`), so the app gets `problem = other`. The Mac is locked, and no text tells that another exit is the fix. This can come after a list update at any time.

FIX: In `engine.rs`: if the core reports `Other` and no entry of the cached list matches `settings.exit`, the problem is `exitGone`. Text: "The city that you chose is not available now." Button: "Use Fastest" (`set` with an empty exit). It is not automatic, because the exit country is a choice of the user.

VERIFY: Unit test of the status mapping with a list that has no such city. Swift test: the button sends `set`.

RESOLUTION: §7.5 `unknownExit` with the button "Use Fastest". See CI-9.

### OR-17 [medium] [fixed] After a restore, Time Machine copies the account number

PROBLEM: Only the package sets the exclusion attribute (§5.10, §6.1 step 4). A Time Machine backup does not contain the state folder, because it is excluded. After a restore to a new Mac the daemon and its plist can be there without the folder. The daemon makes the folder itself (§5.2 step 4), without the attribute. After the next login, each backup contains the account number, the token and the key. Migration Assistant is different: it can copy the folder (MP-19). Then two Macs have the same WireGuard key, and the new Mac locks at its first boot, if `wanted` came too. Not tested.

FIX:
1. §5.2 step 4: the daemon sets `com.apple.metadata:com_apple_backup_excludeItem` with `setxattr` each time it opens the folder and the attribute is absent. Then `postinstall` does not need `tmutil`.
2. README, "New Mac": "On the new Mac, disconnect and log out, then log in again. This makes a new device key."

VERIFY: Unit test: a new temporary folder gets the attribute, and `tmutil isexcluded` prints `[Excluded]` (works as a normal user, MP-19). Owner test only at a real migration.

RESOLUTION: §5.9 (the daemon sets the attribute, the value was read here) and §13.7 "New Mac".

### OR-18 [medium] [fixed] No state says that the lock is the reason for "no internet"

PROBLEM: The one sentence about this is in the first-run card (§8.6), which the user sees one time. In `locked`, `connecting` and `reconnecting` the headlines are "Connecting", "Reconnecting" or "Cannot connect" (§8.4). The phase `locked` has no headline. The Mac looks as if its Wi-Fi is broken. Other people who use the Mac see only a browser error.

FIX: Rule in §8.4: "While `wanted` is on and no tunnel is up for 5 s, the detail is: 'This Mac has no internet until Ombra connects or you press Disconnect.'" Headline for `locked`: "Locked".

VERIFY: `Wording` test over all phases: each state with `wanted` on and no tunnel has this sentence.

RESOLUTION: §8.4, table of `StatusView`. The phase `locked` is part of `connecting`.

### OR-19 [low] [fixed] The lock must not depend on a write to the disk

PROBLEM: On a full APFS volume the creation of an empty file fails with "no space left on device", but a delete works (test on a full 40 MB image). So Disconnect and `--cleanup` work, but `lock` step 3 writes `pf-token` (§5.7.4). If this error counts as a failed lock, a start on a full disk reports `broken` although the rules are loaded. The retry each 60 s (§6.2) then takes a new token each time.

FIX: §5.7.4 step 3: "A write error for `pf-token` is a warning in the log. Keep the token in memory and use it for the retries." §5.2: an error at the log file or at `starts` never stops the start. `connect` on a full disk replies `saveFailed` with the text "The disk is full", and does not lock.

VERIFY: `FakeSystem` and `files` tests with a write error at each file.

RESOLUTION: §5.9. There is no token file any more. `connect` on a full disk replies `saveFailed`.

### OR-20 [low] [fixed] A wrong clock and the lock block each other

PROBLEM: With a very wrong date, the certificate check of the API fails, and the core reports `apiUnreachable` (`core:errors.rs:85`). The time service of macOS is blocked while locked (MT-27), so the clock cannot correct itself. The app talks about the server or a sign-in page. The date is not named.

FIX: `engine.rs`: with `apiUnreachable`, compare the clock with the release date in the binary. If the clock is earlier: `problem = clockWrong`, text "The date of this Mac is wrong. Set it in System Settings > General > Date & Time." The settings work without the internet. For a clock in the future, the text of `apiUnreachable` ends with "Also check the date of this Mac."

VERIFY: Unit test with a clock before the release date.

RESOLUTION: §7.5: the text of `apiUnreachable` names the date. The code `clockWrong` is rejected: it is a rare case, and the user reads the same instruction without it.

### OR-21 [low] [fixed] One `problem` field has no priority, and `settingsReset` has no end

PROBLEM: §7.4 has one `problem` string, but several can be true at the same time: `settingsReset`, `otherVpn`, a core error. The design does not say which one wins, or when `settingsReset` goes away. A permanent `settingsReset` can hide `accountExpired`.

FIX: §7.5: "Order: `serviceFault`, `otherVpn`, core codes, `settingsReset`. After damaged settings the daemon writes the default file. `settingsReset` ends at the next `set` or `connect`."

VERIFY: Table test in `state` with pairs of problems.

RESOLUTION: §7.5 gives the order. `settingsReset` is removed (SM-20), so it cannot hide another problem.

### OR-22 [low] [fixed] Docker and guest machines have no owner test and no text

PROBLEM: §1.1 says "worse by default" for guest machines. MT-26 says that guests with a shared network have no network while locked, and that the Docker line is not verified. No test in §14.4 covers this, and the switch "Allow local network" does not say if it helps guests. A user of containers sees a failed download without a reason.

FIX: Add to T9: "a container that downloads a file, and a guest with a shared network, with LAN off and on". Write the result in one sentence below the LAN switch and in the README. No new rule in 0.1.

VERIFY: T9.

RESOLUTION: T23, the sentence below the LAN switch in §8.4, and §1.1.

## Checked and sound
- Daemon crash with the lock on: `pf` stays, launchd starts the daemon, and the rules without the utun part load first (§5.12, §6.8).
- `--cleanup` against a daemon that starts again: `wanted` is deleted first, so each later start stays unlocked (§5.13).
- Daemon turned off in Login Items: closed until a restart, then open (MT-25, likely). This is the only way out without Terminal, so keep it. The text needs OR-2.
- Config from a newer version: the core ignores unknown fields and resets only the bad ones (`core:config/persistence.rs`, `serde(default)` and `serde_safe`). `settings.json` falls back to the safest values (§5.9).
- `wanted` as an empty file: Disconnect works on a full disk (tested, see OR-19).
- Expired account: the core tries again each 5 minutes, and at once after an account check shows time (`core:tunnel_state.rs:653`). The lock stays closed. The text needs OR-3.
- Stale relay list: the core uses the cached list and updates it at each connect. The group rule permits this while locked.
- API behind the lock in the normal case: a built-in address, no DNS necessary (MT-17). The exception is OR-11.
- One night of sleep: `pf` stays in the kernel, and the core finds the dead tunnel after 2 lost probes (§6.6). T7 tests it.
- Network change with a closed lid, also on the same `en0`: the generation number gives a move or a reconnect (§5.8).
- New Wi-Fi while locked: no DNS exception is necessary, and T8 measures the captive check delay of macOS (MT-14).
- Reload of `/etc/pf.conf` and `pfctl -d` by another program: the child anchor stays, and the self-test repairs the second case in 60 s (§5.7).
- Order of `brew uninstall`: stop the job, quit the app, `--cleanup`, delete the files. It needs no download. A failed upgrade installs the old package again (`brew:cask/upgrade.rb:531`).
