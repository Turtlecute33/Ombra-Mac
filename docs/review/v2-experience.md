# Review: the experience of the revised design (v2-experience)

Checked: `DESIGN.md` §2 to §8, §10, §13.7, §14.4, §16, `research/experience-spec.md` (each row, "spec") and `research/ui-concept.md` (each part, "UI") against the official source v1.189 and the Ombra source at `9e89bd8` (`core/`).
How: only reading. I walked the 24 user tasks of spec part A through the concept, compared about 50 spec rows with the code (list at the end), and looked for states without a way forward. Nothing was built or run, and no app was started.

Short names: `UI/` is `obscura-ui/src/`, `AP/` is `apple/client/`, `PT/` is `apple/Packet Tunnel Provider/` of the official client. `A/` is `core/app/src/main/java/app/ombra/`, `C/` is `core/rust/obscura-core/src/`.

## Entries

### XP-1 [high] [fixed] While another VPN carries the traffic, the app says "Connected" and "Traffic uses the VPN."
PROBLEM: DESIGN §6.13 (line 828) keeps the phase `connected` when another VPN becomes primary, and sets only `problem = otherVpn`. UI 3.1 row 19 (line 206) then gives the headline "Connected to {place}", the second line "Traffic uses the VPN." and the same short form in the status menu. In this moment the traffic uses the other VPN. The notification for the same event says "Ombra tunnel stopped" and "Another VPN app took over the connection." (UI 10.1, line 802). So two texts of one app contradict each other, and the wrong one is the headline. In the official app the tunnel stops and the state is "Not Connected" (`PT/PacketTunnelProvider.swift:150-161`, MS-59). The two honesty rules of DESIGN §8.4 do not cover this case.
The notice text is also wrong here: "Turn it off first" (UI 4.4, line 364) is for a connect that was refused.

FIX:
1. UI 3.1: a new row before row 16. Condition: connected and `otherVpn`. Headline "Another VPN is on", second line "The traffic of this Mac does not use Ombra now.", short form "Another VPN is on", icon crescent with !, main button "Disconnect". The line of the route card is dashed.
2. UI 4.4: a second text for `otherVpn` while wanted: "Another VPN took over the connection. Turn it off, also its connect on demand switch. Ombra then continues by itself."
3. DESIGN §8.4, honesty rule 3: "Connected to…" and "Traffic uses the VPN." never with `otherVpn`.

VERIFY: The `Wording` test for all combinations: no row with `otherVpn` has "Connected to" or "uses the VPN". T21: start the official app while Ombra is on. Window, menu and notification say the same thing.
RESOLUTION: UI 3.1 row 16 "Another VPN is on", also for row 11 while connecting (UI 3.2). A second text for `otherVpn` while wanted (UI 4.4). Honesty rule 3 in DESIGN §8.4, §6.13.

### XP-2 [high] [fixed] The fix for "too old" needs the internet that Ombra holds
PROBLEM: `tooOld` shows while the phase is `connecting` (UI 3.1 row 11, UI 4.4 line 361). Text: "Update it in Terminal: brew upgrade ombra", button "Copy". In this phase the routes and the lock hold all internet traffic (DESIGN §6.3 step 5), so `brew upgrade` cannot download. The text does not say it. The core tries again only each 5 minutes (`C/tunnel_state.rs:652-664`), so the state does not end by itself. This is a dead end that UX-2 (`ux-mac.md`) closed before with "Disconnect, then run…". The new texts lost it.
The dialog "Ombra must disconnect to open this page" (EX-75) covers only the payment and the configuration page (UI 7.4, line 607). All other links have the same fault while connecting: the DNS help, "Releases", "Report a problem", the terms, the page of the exit server.

FIX:
1. `errTooOld`: "This version of Ombra is too old for the Obscura servers. Copy the command, disconnect, then run it in Terminal: brew upgrade ombra".
2. One function opens each web link of the app. While `phase` is `connecting`, it shows the dialog of EX-75 first. Write this in UI 7.4 and in spec EX-75.

VERIFY: Unit test: each fix of UI 4.4 that needs the internet has "disconnect" in its text or goes through the dialog. Test with the fake client: in `connecting`, each link gives the dialog.
RESOLUTION: `errTooOld` has the sentence `{update}`, which says "disconnect" while traffic waits (UI 11.6). Each web page goes through `Navigator.open` with the dialog (UI 7.4, DESIGN §8.2). The spec is not edited: DESIGN §2.5 has the correction of EX-75.

### XP-3 [medium] [fixed] "Cannot connect" does not say that this Mac has no internet
PROBLEM: UI 3.1 row 11 (line 198) shows "Cannot connect" and "This needs your action." The wish is still on, so internet traffic waits. Rows 13 to 15 say it, row 11 does not, and the status menu shows only "Cannot connect". A user reads this as "the VPN is off, the internet is normal" and looks for the fault in the router. Spec EX-59 asks for this fact while connecting. The state can stay for a long time with `accountExpired`, `noSlotsLeft` and `udpBlocked`. "Cannot connect" is also not in the list of state words of EX-58. It comes from Android.

FIX: Row 11, second line: "Internet traffic waits. Do the step below, or cancel." With `setupFailed` and a `lock` that is not `ok`, use the sentence of UI 3.2. The status menu shows the same sentence before the problem text. Add "Cannot connect" to EX-58 as the one extra word, with the reason.

VERIFY: `Wording` test: each row with the wish on, except connected, has a sentence about the traffic. First install: use an account without time, or a test account, and read the window and the menu.
RESOLUTION: Row 11 says "Internet traffic waits. Do the step below, or cancel.", and the menu shows it before the problem text. With a lock that does not work, the sentence of UI 3.2. EX-58 is corrected in DESIGN §2.5.

### XP-4 [medium] [fixed] "Ombra connects when the network is back" is false after a refused connect
PROBLEM: UI 4.4 (line 369) uses `noInternet` "only as an answer to a command", with the text "This Mac has no internet connection. Ombra connects when the network is back." (also spec 2.3, line 235). But DESIGN N8 (line 132) and §6.3 step 1 say that a `connect` while offline gets `noInternet` and stores no wish. So nothing connects later. A user who reads the text can go on without the VPN and believe that it will come. The sentence is true only in row 12, where the wish is on.

FIX: A new key for the answer: "This Mac has no internet connection. Connect again when the network is back." The text of row 12 stays.

VERIFY: Test with the fake client: phase `off`, `connect` answers `noInternet`. No text has "Ombra connects".
RESOLUTION: `errNoInternet` is now "Connect again when the network is back.", only for the refused connect. Row 12 keeps its text (UI 4.4, 11.6).

### XP-5 [medium] [fixed] The notice of a refused connect has no end, and the icon keeps its mark
PROBLEM: Notice 2 also shows "the error of the last `connect`" (UI 4.3, line 340), and a notice "stays until its cause is gone" (line 333). For a refused connect the app cannot see this: in the phase `off` the daemon sends no such problem (DESIGN §7.4.3, line 974). So "Another VPN is on", "Strict mode is on…" or "The location that you chose…" stays for ever while the VPN is off, also when it is not true any more. UI 5.1 (line 399) then also keeps the ! on the menu bar icon. There is no button to close it. Spec EX-80 says "until the next action", which is a different rule. The official message has a close button (`UI/App.tsx:93`, `131-138`). Android has the same warning in its code: the old notice "then says nothing true" (`A/ui/connect/ConnectScreen.kt:256`).

FIX: One rule in UI 4.3 and DESIGN §8.2: the error of a `connect` answer ends at the next accepted `connect`, `disconnect` or `set`, at a change of `phase`, `online` or the login, or with "Dismiss". The key `dismiss` exists.

VERIFY: `AppModel` test: `connect` answers `otherVpn`, then each of these events: the notice and the mark are gone.
RESOLUTION: One rule for the end of a connect error, with "Dismiss" while the VPN is off (UI 4.3, DESIGN §8.2).

### XP-6 [medium] [fixed] New account: a copy counts as "saved", and the clipboard is empty 60 s later without a word
PROBLEM: On G5 a copy sets the check box "I saved my account number" (UI G5, step 4), and the number leaves the clipboard after 60 s (step 2, "the clipboard rules of 7.4"). The page shows only "Copied Account Number" for 2 s. UI part 15 (line 1560) says that G5 has the text about the clipboard. It has not. The usual order is copy, "Proceed to Payment", confirm, pay, then paste into a password manager. After one minute the paste gives nothing, and nobody can recover the number. Neither app has this combination: the official app also accepts a copy, but does not clear the clipboard (`UI/views/LogInView.tsx:236-246`). Android clears it, but tells it, and its check box is only set by hand (`A/ui/onboarding/OnboardingScreen.kt:390-400`, string `copied`).

FIX: On G5, show `copied` ("Copied. The clipboard clears in a minute.") next to the button until the clear, as in UI 7.2. If only the copy set the check box and the payment page is not open yet, the clear sets it back to off. The dialog before the payment gets the number again with a "Copy" button.

VERIFY: Test with an injected clock: copy, 60 s: the text is gone and the check is off. T28: copy, pay, come back after 2 minutes: the page still shows the number and offers the copy.
RESOLUTION: "Copied. The clipboard clears in a minute." stays until the clear, and the clear sets the check back to off (UI G5). No copy button in the dialog: the page behind it always shows the number and the button until "Done", also after the payment page opened.

### XP-7 [medium] [fixed] "Another Server" does not follow the rule of Android
PROBLEM: Spec EX-94 and UI 4.2 (line 325) show the button only while connected. Android shows it when the exit is "one known server (in use or chosen)" (`core/docs/DESIGN.md:321-322`, `A/ui/connect/ConnectState.kt:100-102`): the server in use, else the chosen server. This matters exactly when the server is down. After one use of the button, the last used choice is one server. If it does not answer later, the Mac shows "The exit server that you chose may be down" with only "Quick Connect" (UI 4.4, line 378), which leaves the city. The button for this case is hidden, also in the status menu and at Shift-Command-R.

FIX: `Places.nextServer` starts from `tunnel.exit.id`, else from `target.server`. The button, the menu item and the key are there while connected, and while connecting to one chosen server. For `other` with one server chosen, the first button is "Another Server", the second one "Quick Connect". Correct EX-94 and EX-45.

VERIFY: The vectors of the Android test for `nextExitInCity` in `Places`, plus: connecting with `target = {"server":…}` gives the next server, connecting with a city gives none.
RESOLUTION: "Another Server" starts from the server in use, else from the chosen one (UI 4.2, 5.2), and is the first button of `other` for one server (UI 4.4). DESIGN §2.5 corrects EX-94 and EX-45.

### XP-8 [medium] [fixed] The choice of one server looks like the choice of the city, and nobody can undo it while connected
PROBLEM: UI part 3 defines `{place}` for a server choice as the city. The location menu shows "flag and city" (UI 4.1, line 298), and the exit row says "Chosen when you connect" while off, for each choice (UI 4.2, line 311). So after one use of "Another Server", the app shows "Gothenburg", "Last chosen", and "Connect", the menu switch and "Automatically connect at launch" all use one server only. In the official app "Gothenburg" always means each server of the city. Spec EX-66 says that the route shows the choices while off. Android shows the server name (`A/ui/connect/ConnectState.kt:174-176`).
While connected there is also no way back to the city: "The connected row does nothing" (UI 6.2, line 534), so a click on the city is ignored.

FIX:
1. A server choice always has its name: location menu, "Current Selection" and the exit row show "Gothenburg, se-got-wg-002" (made-up name).
2. While off, the exit row shows the last used choice. For Quick Connect: "Chosen when you connect".
3. In Location, the connected city does nothing only if the running choice is this city or Quick Connect. If it is one server, the city row says "Any server in {city}" and a click sends the city.

VERIFY: `Places` and `Wording` tests for the four kinds of choice. By hand with the fake daemon: "Another Server", then a click on the city: `target` is the city again.
RESOLUTION: `{choice}` always has the name of a chosen server (UI part 3). The exit row shows the last used choice while off. A click on the connected city goes back to the city when the choice was one server (UI 4.1, 6.2).

### XP-9 [medium] [fixed] Two "later" rows name a core change that is not the obstacle
PROBLEM: E3 permits "later" only if the feature needs a change in the Ombra repo.
- **EX-160, "Keep detailed logs"**: the reason is "a log file for macOS in `C/logging.rs:72-75`". That code is only for `logging::init`, and the daemon does not call it (DESIGN §5.3.1). The daemon has its own `tracing` subscriber (§5.11), which gets each event of the core with all fields. So a detailed log is daemon code only. Android has this feature (OF-55), and the first install (E9) needs it more than any later one: the small log has only the target and the `message_id` of a core error.
- **EX-193, full debug bundle**: `Manager::create_service_debug_bundle` makes a random 0700 folder by itself (`C/debug_bundle/mod.rs:72-92`, `service.rs:37-43`), so no core change is necessary for the path. What stops it is our own sandbox (one child program, one folder, §9.3) and the contact with other hosts (`populate_tasks.rs:26-62`). The official Mac bundle does not come from the core at all: the Swift app runs about 40 commands (`AP/DebugBundle.swift:636-720`). So the named change would not give the official feature.

FIX:
1. EX-160 becomes `ombra-extra`: setting `detailedLog`, default off, in Help > Diagnostics. `log.rs` then also writes core events from INFO with their text to a second 0600 file with a size limit. "Off" and a log out delete it. "Save Diagnostics…" says that this file has addresses and places, and asks before it adds it. The test that the account number, the token and the keys are in no line applies to it too. If the lead does not want it: verdict "dropped", reason "security (E1 goal 1)".
2. EX-193 becomes "dropped", reason: the sandbox and the contact with other hosts.
3. Take both rows out of DESIGN §3 "Later" and §5.3.6.

VERIFY: `log` tests: switch on, off, log out, size limit, the test number. Each row of §5.3.6 names code that the daemon really calls.
RESOLUTION: EX-160 is in the scope as "Keep detailed logs", off by default, daemon code only (DESIGN N15, §5.11, UI 9.1, 9.2). EX-193 is dropped for security. Both rows left §5.3.6.

### XP-10 [medium] [fixed] Two switch texts promise more than the lock gives
PROBLEM: E5 forbids a claim of leak protection without a proof.
- `killSwitchDetail` (UI 8.4, line 660): "The VPN comes back after a restart of this Mac, before you log in. Until it is up, this Mac has no internet." DESIGN §6.2 says the opposite for three cases: the lock fails at boot (the daemon connects anyway), FileVault (macOS uses the network before the first password), and a user who disconnected before (nothing comes back, §4.4.2).
- `strictDetail` (UI 8.4, line 661): "Blocks all traffic outside the VPN". DESIGN §1.1 and §6.11 say that open user-space connections go on, also in strict mode. A user of the official strict mode expects the full block, and §1.1 says "Not better" for this point.

FIX: Texts:
- "If the VPN is on when this Mac restarts, it comes back before you log in. While the leak lock works, this Mac has no internet until then. With FileVault, macOS can use the network before the first password."
- "Blocks new connections outside the VPN, also to the local network: printers, shares and AirDrop stop. Ombra connects only if the leak lock passes its test."

VERIFY: Read each text of UI part 11 with "block", "no internet" or "protected" against DESIGN §6.17: it is true in each row. T3 and T4 confirm it.
RESOLUTION: Both texts are new, together with SE-7 (UI 8.4): new connections, "can be without internet", FileVault, and only while the VPN is on.

### XP-11 [medium] [fixed] After the payment the official flow ends by itself, in Ombra the user must find "Done"
PROBLEM: Spec 1.7 step 2 ("until 'Done'"), EX-113 and task 20 ("then 'Done'") are not complete. The payment page can open `obscuravpn:///payment-succeeded`. The official app then comes to the front, reads the account and ends the creation flow without a click (`AP/Webviews/WebviewsController.swift:168-196`, `UI/App.tsx:297-307`, MS-10). Ombra has no URL scheme (EX-29, correct), but the design has nothing in its place. The user pays, looks at a browser page whose link to the app does not reach Ombra, goes back by hand, and must press "Done" before the sidebar and "Quick Connect" appear. The official app is on this Mac too (DESIGN §6.13), so that link can open the wrong app.

FIX:
1. App rule: on G5, after this page opened the payment page and with the check set, `account.active` goes from false to true: send `endNewAccount` and show Connection.
2. After "Continue to payment", G5 says: "Come back to Ombra after the payment. Ombra checks for it each minute."
3. Correct the three spec places.

VERIFY: `AppModel` test: the change from false to true sends exactly one `endNewAccount`. A trial account that is active from the start does not. T28: after the payment, a click on the Ombra window is sufficient.
RESOLUTION: G5 ends by itself after a payment that it opened, one time (UI G5, `AppModel.paymentOpened` in DESIGN §8.2). DESIGN §2.5 corrects the three places of the spec.

### XP-12 [medium] [fixed] An account without time gets no badge
PROBLEM: UI 2.6 (line 165) says: no badge "if `renews` is true, if `until` is null". A new account that never paid has no end date, so `until` is null. An account with a failed payment can still have a renewal date. For both, `active` is false, and the row "expired" of the same table can never show. The official code looks at `active` first: `daysUntilExpiry()` gives 0, so the badge is "expired" (`apple/shared/Account.swift:37-40`, `AP/ContentView.swift:129-143`). The account row of the status menu has the right rule (UI 5.2 item 8). Spec EX-34 and EX-47 have the same gap ("None when the account renews").

FIX: UI 2.6: "If `active` is false: 'expired', red. Else none if `renews` is true, if `until` is null, or if more than 10 days are left." The same order in EX-34 and EX-47.

VERIFY: `AccountText` test with `active: false` and each of `until: null` and `renews: true`.
RESOLUTION: UI 2.6 looks at `active` first, and the account row of the menu uses the same order. DESIGN §2.5 corrects EX-34 and EX-47.

### XP-13 [medium] [fixed] The repair texts know only Homebrew, but the first install does not use it
PROBLEM: G2 ends with "Then install Ombra again: brew reinstall --cask ombra" (UI G2 step 5), and About, `errTooOld` and `reqTooOld` say "brew upgrade ombra". The first install uses `scripts/install.zsh` with a local package (DESIGN §14.4), because the repo and the cask are not public yet (§17, D10). E7 also permits `sudo installer`. On such a Mac these commands end with an error, at the moment when the service does not start. This is the last way forward on that page.

FIX: One function in `ServiceText`: if the folder `Caskroom/ombra` of Homebrew exists, show the `brew` command. Else: "Install the newest package again, in the same way as the first time." with a link to "Releases". Use it at all four places.

VERIFY: Unit test with and without the folder. First install: stop the daemon in Login Items and read G2.
RESOLUTION: `ServiceText.hasHomebrew()` looks for `/opt/homebrew/Caskroom/ombra`. All four places use it (UI G2, 9.3, 11.6).

### XP-14 [low] [fixed] A broken lock takes the icon away from all other signs
PROBLEM: In default mode a broken lock keeps notice 5 and the ! on the icon for the full session, and the ! "wins over the arrows" (UI 5.1, line 399). Then the activity arrows (EX-37), which an official user knows, never show, and a real connect problem does not change the icon. O-1 and O-2 are open, so this can be the normal state after the first install or after a macOS update. The protection in this state is that of the official default (DESIGN §1.1).

FIX: Default mode: notice 5 gets "Dismiss" (until the next connect), as notice 6 has. After it, the ! on the icon goes away and the arrows come back. The red "Routing only" in the route card and in the menu stays, so E4 is still met. Strict mode: no change.

VERIFY: `Notice` test for both modes. Shots: connected with a broken lock, before and after "Dismiss".
RESOLUTION: Notice 5 has "Dismiss" in default mode, until the next connect or until the lock was ok again. The mark goes, the arrows come back. The red words and the second line stay, so the state stays honest (UI 4.3).

### XP-15 [low] [fixed] A private DNS address is refused without the reason
PROBLEM: DESIGN N4 refuses private and link-local DNS servers, and the field shows "This value is not permitted." The checks and texts of UI 8.2 are those of Android, which accepts such an address (`A/ui/settings/Addresses.kt:23-33`). A user with a DNS server at home enters 192.168.x.x. This is the most probable wrong entry, and it gets the only text that explains nothing. DESIGN §14.3 also wants "the vectors of the Android tests", which contradict N4.

FIX: A key `dnsPrivate`: "A server on your local network cannot answer through the VPN". `Checks` uses the ranges of N4 before it sends the value. §14.3: the Android vectors, except the private ones.

VERIFY: `Checks` test: 10.0.0.1, 192.168.1.1, fd00::1 and fe80::1 give this text, 9.9.9.9 is accepted.
RESOLUTION: `dnsPrivate` with the ranges of N4 (UI 8.2, 11.9). DESIGN §14.3 takes the Android vectors without the private ones.

### XP-16 [low] [fixed] A diagnostics file from the menu needs five steps, the official one two
PROBLEM: Task 22. Official: icon, "Create Debug Bundle" (`AP/StatusItem/StatusMenu.swift:84-94`, `142-144`). Ombra (EX-49, UI 9.1): icon, "Open Ombra", "Help", "Save Diagnostics…", "Save". Spec part A counts "2: Help, 'Save Diagnostics…'" and leaves out the window and the save panel. This is the one task of the list that needs the window although the user is in the menu. The first install (E9) depends on this file.

FIX: One menu item "Save Diagnostics…" at the official place, above the version line. It opens only the save panel. It is off without a session. Correct EX-49 and task 22.

VERIFY: T24: icon, item, "Save": the file is there and the main window stayed closed.
RESOLUTION: "Save Diagnostics…" is in the status menu above the version line and opens only the save panel (UI 5.2 item 10, 9.2). DESIGN §2.5 corrects EX-49 and task 22.

### XP-17 [low] [fixed] The copied account number cannot go to the user's other devices, and the spec says that it can
PROBLEM: Task 21 is "Copy the account number for another device", with "The same, plus one Touch ID prompt". But the copy has `.currentHostOnly` (UI 7.4, EX-123), so the shared clipboard of an iPhone or a second Mac does not get it. An official user who uses this way loses it. The privacy rule is right (the owner's Android app also marks the number). Only the documents are wrong: spec part B point 8 says only that the number "goes away after a minute".

FIX: Task 21: "Show, then type it on the other device." Part B point 8 and the README: "A copy stays on this Mac." No change of the code.

VERIFY: Part B, README and `numberNote` say the same.
RESOLUTION: DESIGN §2.5 corrects task 21 and part B point 8, and the README says that a copy stays on this Mac (§13.7). No change of the code.

### XP-18 [low] [fixed] The donation notice stays until a click, against its own rule
PROBLEM: EX-199 says "then each 90 days". On Android the card sets its next date at the moment when it shows, so that a closed card also waits 90 days (`A/ui/Donate.kt:63-70`). UI 4.3 notice 7 sets a date only at "Donate" or "Remind Me in 3 Months". A user who ignores it sees it each time the window opens.

FIX: The app stores the date plus 90 days when notice 7 shows the first time. It stays until the window closes.

VERIFY: Test with an injected date: show, close the window, open: no notice. After 90 days: again.
RESOLUTION: The date moves by 90 days when the notice shows, and the notice stays until the window closes (UI 4.3, part 13).

### XP-19 [low] [fixed] Two lists have no state for "no list"
PROBLEM: UI 6.3 (entry relay) has no text for an empty or failed relay list. The only empty state is "No exit servers found" and "Fetch list of exits" (UI 6.2), which is wrong for relays. Android has its own text (`locations_missing_relays`). The location menu (UI 4.1) and "Connect via..." (UI 5.4) know only "Loading Locations...". If the first request of the daemon fails, this text stays until the next connect or 12 h (DESIGN §5.3.3), because only the page Location asks again.

FIX: Side "Entry relay" without a list: "Ombra has no relay list yet. Fastest always works.", the error text, and "Load the list". The app also sends `refresh {"what":"lists"}` when Connection opens or the status menu opens while `exits` is empty. The daemon has the 60 s limit already.

VERIFY: Shots with empty lists for both sides. `AppModel` test: an empty list and an open menu send one `refresh`.
RESOLUTION: The side "Entry relay" has its own empty state (UI 6.3). An empty list is asked again when Connection or the menu opens (UI 4.1, 5.2).

### XP-20 [low] [fixed] "Offline" also shows on a Mac that has internet, and it turns the connect off
PROBLEM: `online` means "`choose` gives a result" (DESIGN §5.8). `choose` takes no network without IPv4 service data and no `ppp` interface (`daemon/src/sys/monitor.rs`, `is_tunnel`, `choose`). On such a network the app says "Offline", "Ombra needs a network to connect.", and "Quick Connect" and the menu switch are off (UI 3.1 row 9, UI 3.5). The user sees that the internet works. The official app asks `NWPathMonitor` (`AP/OsStatus.swift:62-70`). DESIGN §18 names the limit only for developers.

FIX: `stateOfflineDetail`: "Ombra needs a network with IPv4 to connect." Add PPPoE and IPv6-only networks to the limitations of the README (§13.7).

VERIFY: `monitor` test for both snapshots exists or is added. The README has the line.
RESOLUTION: The text names IPv4 (UI 3.1 row 9, 6.1). PPPoE and networks with only IPv6 are in DESIGN §1.1, §5.8 and the README list (§13.7).

### XP-21 [low] [fixed] The text of Speed mode lost its security sentence
PROBLEM: Spec EX-139: "As on Android. The text names the risk." The Android text ends with "The relay cannot check that packets come from you." (`connection_speed_detail`). UI 8.3 and `speedDetail` do not have this sentence, and mark the text as "A" (Android).

FIX: Put the sentence back before "It uses a device slot while connected."

VERIFY: Compare each key with the source mark "A" against the Android strings one time.
RESOLUTION: The sentence is back in `speedDetail` (UI 8.3, 11.9).

### XP-22 [low] [fixed] The Android app gets a feature that has no row
PROBLEM: The working tree of the Ombra repo has a new, not committed feature "Hosting providers" (its patch P53, 2026-12-24): different companies for entry and exit, excluded companies for each hop, and a new error code `noAllowedServer`. It also changes the rule of "Another Server". It is not in `9e89bd8`, so it is correct that the Mac app does not have it. But spec E3 (b) and DESIGN §3 ("non-goals are only the rows…") do not name it.

FIX: One row EX-203, "later": it needs a pushed commit of the Ombra repo with P53. One line in DESIGN §3 and §5.3.6.

VERIFY: At the next change of the submodule, compare the Android settings pages with the feature table.
RESOLUTION: EX-203 is "later" in DESIGN §2.5, §3 and §5.3.6.

### XP-23 [low] [fixed] Small wrong statements in the spec
PROBLEM and FIX:
- EX-41 calls "Connect to {country}" new. The official menu has "Connect to {CC}" for a country (`AP/StatusItem/ObscuraToggle.swift:53-54`). Write "adapted: the full name".
- EX-174 and part B point 10 say that Stealth keeps its connection and its exit address at each new network. The core connects again when the new network needs other MTU values (`C/handover.rs:30-33`). Write "as a rule", also in the README and in T7.
- EX-136 says "Checks as in `A/ui/settings/Addresses.kt`". DESIGN N4 is stricter (see XP-15).

VERIFY: The rows agree with the cited lines.
RESOLUTION: DESIGN §2.5 corrects the three rows, and T7 says "as a rule".

## Checked and sound

- **Places**: each kept row has a screen and a control in UI part 15, and a command or a field in DESIGN §7. Exceptions are only the entries above. EX-137 has no field on purpose (O-13).
- **Daily tasks 1 to 6 and 9 to 15**: the same number of steps as in the official app, or fewer. The words, the order of the status menu, the "Connect via..." submenu, the check mark and the pointer texts agree with `StatusMenu.swift` and `ObscuraToggle.swift`.
- **Defaults**: open local network, VPN off after a restart, kill switch off, strict off, connect at launch off, block lists off, key age 30 days, MTU 1280. Padding on is a decision of the owner and is in part B and in the README plan.
- **"Later" rows that are true**: EX-140 (`C/quicwg.rs:1067-1068`, empty list on macOS), EX-145 (no `postQuantumTunnel` in `C/config/feature_flags.rs`), EX-146 (`C/quicwg.rs:1264-1265` uses `ring`), EX-201 (10 s in `client.rs:100` of the API crate at `e94483e`).
- **Core behaviour in the spec**: last used and last chosen place change only after a connect that worked (`C/client_state.rs:602-611`), the retry times and the 5 minutes, the 5 s gap, "now active" ends the wait (EX-76), `retry_connect_now` for "Try Again".
- **Upgrade with Homebrew**: it quits the app and opens it again after the upgrade (`cask/upgrade.rb:364-388` of the installed Homebrew). So the icon comes back.
- **Way out**: Disconnect is on each page while the wish is on, also on G2 with a fault and on G4.
- Spec rows compared with the code: EX-12, 17, 34, 37, 39 to 41, 44, 47 to 49, 51, 53, 54, 57, 66, 71, 76, 78, 83 to 89, 94 to 98, 100, 101, 107, 109, 111 to 114, 125, 126, 130, 132, 134 to 136, 139, 140, 142, 143, 145, 146, 151, 160, 174, 175, 184, 185, 193, 199, 201.
- Not checked: how the pages look, and each point that needs the installed app (O-1 to O-24).
