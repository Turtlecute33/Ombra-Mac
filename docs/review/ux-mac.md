# Review: the Mac app, its states and its distribution (ux-mac)

Checked: `DESIGN.md` §4.4, §6 to §8, §10, §13 to §17 against the owner's Mac rules (`Mega/MegaGlass/macos/CLAUDE.md`, below "Mac rules"), `ombra-product.md`, `mac-conventions.md`, `macos-privilege.md` and `upstream-apple.md`.
How: a walk through each daemon state, the Ombra core and Homebrew 7.0.22 source on disk, compile checks with SDK 27.3, and two small run tests as a normal user (view state off screen, XPC in one process). No root, no network change, no window on the screen.

## Entries

### UX-1 [high] [fixed] The app has no words for "locked, no internet"
PROBLEM: §8.4 lists seven headlines. The states of §4.4, §7.4 and §8.6 are more:
- `locked` has no headline. If the app uses "Not protected", the text is wrong: the lock blocks all traffic.
- `lock = broken` with the phase `connecting` or `reconnecting` has no rule. In this state the Mac can leak.
- `checking`, a lost session and a disconnect that waits up to 3 s (§6.7) have no text.
- No headline or detail says that the Mac has no internet. Only the first-run card says it, one time (§8.6).
- §8.2 does not say what happens to `state` after a lost session. The menu can show "Protected" from an old state while the tunnel is gone (§6.8).

The lock is the main function (F5). A user who sees "Connecting" and no internet looks for the fault in the router.

FIX: Put this table in §8.4 and make it the specification of `Wording`. The first row that is true wins.

| State | Headline | Detail | Icon (UX-9) | Main button |
|---|---|---|---|---|
| `checking` | Checking | Ombra asks its service for the state. | off | none |
| No session, last `wanted` was on | No answer from the Ombra service | This Mac can be without internet until the service is back. Then the text of §8.6. | blocked, mark | the button of §8.6 |
| No session, other cases | No answer from the Ombra service | The text of §8.6 | off, mark | the button of §8.6 |
| `disconnect` is pending | Disconnecting | Ombra closes the tunnel. | no change | off |
| `lock = broken`, each phase | Not protected | The lock does not work. Restart the Mac. If this text comes back, press Disconnect and do not use Ombra on this macOS version. | off, mark | Disconnect |
| `unlocked` | Not protected | This Mac uses the internet without the VPN. | off | Connect |
| `connected`, `ok` | Protected | Exit city | protected | Disconnect |
| `connected`, `untested` | Connected | Exit city. Ombra could not test the lock on this network. | blocked | Disconnect |
| `wanted` on, problem shown | Cannot connect | The problem sentence. "This Mac has no internet until you disconnect." | blocked, mark | Disconnect |
| `reconnecting` | Reconnecting | Traffic waits until the tunnel is back. | blocked | Disconnect |
| `locked`, `connecting` | Connecting | This Mac has no internet until the tunnel is up. | blocked | Disconnect |

Add two rules. "A lost session sets `state` to nil at once. The app keeps only the last `wanted` value." "The main button is off while a command is pending." The second rule stops a double click that connects and then disconnects.

VERIFY: A Swift Testing test with `arguments:` for all combinations of service, phase, `lock` and `wanted`: each gives one row, and "Protected" comes only from a live session. A test with the fake client: end the session in `connected`, then the headline is not "Protected". The owner looks at each row in M3 with a debug build that uses the fake client.

RESOLUTION: §8.4, table of `StatusView`, adapted to three phases. The row `untested` is gone with the result (SM-7). §8.2: a lost session sets the state to nil.

### UX-2 [high] [fixed] The fixes that the app offers need the internet that the lock blocks
PROBLEM: §8.4 gives the button "Open obscura.com" for `accountExpired`. This problem occurs while `wanted` is on, after the lock (§6.3 checks only that a login exists). Then `pf` blocks the browser, so the page cannot load. The user cannot pay, and the text does not say why. The same dead end exists for:
- `noSlotsLeft`: the Android text sends the user to obscura.com (`strings_ui.xml:105`).
- `tooOld`: the fix is `brew upgrade`, which needs the internet.
- `mismatch` and `missing` (§8.6): the text shows the reinstall step before the recovery command. If the lock is on, the reinstall cannot download.

The core waits a long time after `accountExpired` (`tunnel_state.rs:655-664`), so this state does not end by itself.

FIX: Add this rule to §8.4: "A fix that needs the internet is a button only while the phase is `unlocked`. In all other phases the sentence starts with 'Disconnect, then …', and the button of the fix is not there." Texts:
- `accountExpired`: "Your account has no time left. Disconnect, then add time at obscura.com. This Mac is not protected in that time."
- `noSlotsLeft`: "All device slots are in use. Disconnect another device. Or disconnect here and delete a WireGuard configuration at obscura.com."
- `tooOld`: "This version is too old for the Obscura servers. Disconnect, then run `brew upgrade ombra`."
- `mismatch`, `missing`: first the recovery command ("if this Mac has no internet"), then the `brew` command.

If the phase is `unlocked` and `account.active` is false, show the expiry sentence with the button "Open obscura.com" before the user presses Connect.

VERIFY: Unit test on `Wording`: no state with `wanted` on returns a fix that opens a web page. Owner test: T1 has a locked Mac without a relay. In this state, follow each text and check that no step needs the internet.

RESOLUTION: §7.5, the rule and the texts. §8.6 has the ways out before the `brew` line.

### UX-3 [high] [fixed] After a restart the Mac is locked, but Ombra is not on the screen
PROBLEM: §6.2 locks the Mac at boot, before login. §8.4 has the switch "Open at login", but no section gives its default or asks the user. `SMAppService.mainApp` is off until the app registers it. So after the first restart there is no menu bar icon. If the tunnel does not come up (captive portal, expired account, relay blocked), the Mac has no internet and nothing on the screen names Ombra. The same occurs after "Quit, VPN stays on". The official app asks for the login item at its first start (UA-18). MP-29 asks for a visible way out.

FIX: In §8.6, add a switch "Open Ombra at login" to the first-run card, and set it to on. Connect on that card registers the login item. Add the text: "If you turn this off, a locked Mac shows no Ombra icon after a restart." Handle `requiresApproval` with a button to Login Items, as TextFix does (MC-17). Write the default in §8.4 and in §17.

VERIFY: Unit test: the first Connect with the switch on calls `register()` one time on a fake. Add to T3: after each of the 5 restarts, the icon is there after login and shows the correct state, also with the router off.

RESOLUTION: §8.4. The login item is registered at the first login, not at the first Connect: this happens one time, so the app needs no stored preference. T3 looks for the icon.

### UX-4 [high] [fixed] The hint about open connections can disappear for ever
PROBLEM: §9.4 and §6.11 name open user-space flows as the largest known gap. The hint of §6.11 is the only protection for a lock in a session. §8.2 stores `hintClosed` as a preference, and §10.2 says that the file holds "two bools". So one click on the close button removes the hint for all later connects. MT-39 and MT-45 ask for the hint at each new lock. In addition, another program of the user can write this preference (MP-26) and hide the warning.

FIX: Remove `hintClosed` from the preferences. Keep it in memory. Set it to false at each change from `unlocked` to another phase. After an app restart the hint can come back while `restartApps` is true. This is correct. §8.2 and §10.2 then say: "The app stores one bool, `introSeen`."

VERIFY: Unit test with the fake client: connect, close the hint, disconnect, connect. The hint is there again. T4 checks the text on the real Mac.

RESOLUTION: §8.2: `hintClosed` is only in memory and starts again at each new lock. `introSeen` is also gone.

### UX-5 [medium] [fixed] The login form can replace the only Disconnect button
PROBLEM: §8.4 shows the login form "in the menu when no login exists". But "no login" and "locked" can be true at the same time: §4.4 lists `notLoggedIn` as a problem of the phase `connecting`. Example: `core/config.json` is damaged. The core then resets it to the default (`config/persistence.rs`, `load_with_key`, message `Voosh7sa`), and the account is gone. The file `wanted` is separate and stays (§5.9). After the next start the Mac is locked, and the menu shows only the login form. A user who does not have the number at hand has no way out in the app.

FIX: §8.4: "The login form replaces only the exit menu and the account line. Headline, detail, `ProblemView` and the footer stay. If `wanted` is on, the Disconnect button stays above the form. If `wanted` is off, there is no Connect button until a login exists." Problem text for `notLoggedIn`: "Ombra lost the login. Log in again, or disconnect."

VERIFY: Unit test on the view model: for `loggedIn = false` and `wanted = true`, the Disconnect action is available. Scripted daemon test (§14.2): start with `wanted` and no core config, then `disconnect` opens the lock.

RESOLUTION: §8.4 Login.

### UX-6 [medium] [fixed] The captive portal text does not show in the usual case
PROBLEM: §6.12 shows the text only when the phase is `connecting`. The usual case is a Mac that was connected at home, sleeps, and wakes in a hotel. The core first moves the QUIC socket (§6.5), then loses the tunnel. It then reports `reconnecting: true` with the connect error (`manager.rs:169-174`, `disconnect_reason.is_some()`). §4.4 maps this to the phase `reconnecting`, so the text never shows. In addition, `noRelay` in Stealth already has a different sentence and the button "Use TCP/TLS". §8.4 permits only one sentence and one button, and §6.12 does not say which one wins. TCP/TLS does not help behind a portal.

FIX: §6.12: "When the phase is `connecting` or `reconnecting` for more than 10 s with `noRelay` or `apiUnreachable`, …". Make one text for both cases: "Cannot reach a relay. If this network has a sign-in page, disconnect, sign in, then connect again. This Mac is not protected in that time. If there is no sign-in page, use TCP/TLS." The button stays "Use TCP/TLS".

VERIFY: Unit test with a fake clock: `reconnecting` plus `noRelay` for 11 s gives the text. Add to T7: join a guest network with a sign-in page while locked, after a sleep.

RESOLUTION: §6.12 and the portal text of §7.5, with "Use TCP/TLS" as the button.

### UX-7 [medium] [fixed] "Ombra was updated" is false for most cases of `mismatch`
PROBLEM: §8.6 shows `mismatch` when the service is enabled but does not answer `hello` in 3 s, two times. Other causes are more probable than an update:
- A second crash in a short time. launchd then waits up to 10 s (§2.2, `ThrottleInterval` default). The app shows "Ombra was updated" after 6 s, during a normal recovery.
- The daemon stops at each start, because the sandbox call or the pin call fails (§5.2, §9.4 item 7).

For these cases, "Open again" starts a loop: the new app gets no answer and shows the same text. A true update is easy to detect, so a guess is not necessary. Also, §8.6 states `requiresApproval` for a service that is off as a fact. MP-2 tested only the values 0 and 1.

FIX: Replace `mismatch` by two cases:
- `updated`: `CFBundleVersion` in `Contents/Info.plist` on the disk is different from the value of the running process (`Bundle.main.infoDictionary`). Text "Ombra was updated.", button "Open again".
- `noAnswer`: the same version and no reply for 15 s. Text "The Ombra service does not start.", then the recovery command, then the reinstall step (see UX-2).

Mark the `disabled` row with [owner T14].

VERIFY: Unit tests for both cases with a fake version reader. Add to T14: with the service off in Login Items, the app shows `disabled`. Add to T15: after a direct package install, the running app shows `updated`, and "Open again" gives a working app.

RESOLUTION: §8.6, first and last row, 15 s. The row for Login Items has the mark for T14.

### UX-8 [medium] [fixed] If macOS hides the menu bar item, the app has no user interface
PROBLEM: §8.3 has no main window and no Dock icon. The menu bar item is the only entry. On macOS 27 the user can turn it off: the System Settings pane "Menu Bar" has the list "Allow in the Menu Bar" with the text "Turning off a menu bar item will prevent it from ever appearing in the menu bar" (`ControlCenterSettings.appex`, `Localizable.loctable`). A full menu bar beside the camera housing of a MacBook can also hide it. If the user then opens Ombra in Finder, nothing happens. The Mac can be locked at this time.

FIX: §8.3: "`applicationShouldHandleReopen` opens the Settings window. Its first section shows the headline and the main button." The design needs only one view for this (the status part of `MenuView`), used in both places. The window must come to the front from an agent app: call `NSApp.activate()` before `openSettings()`. The reference app MegaGlass is not an agent, so there is no tested example of this in the owner's SwiftUI apps.

VERIFY: M1, without root: with `LSUIElement` set, open Settings from the menu and from Finder while another app is in front. The window is in front and has the keyboard focus. Then turn the item off in System Settings and do the same.

RESOLUTION: §8.3 and §8.4 (`StatusView` in Settings). M1 tests the window.

### UX-9 [medium] [fixed] The menu bar glyph cannot show the four states
PROBLEM: §8.3 uses the status glyph of OP-2 as outline, half filled, filled, and filled with a mark. That glyph is only a crescent: its path is a half circle of radius 8 and an inner arc with a half width of 4. So it is 4 of 24 units wide, which is 3 pt at 18 pt. An outline of 1 pt leaves a gap of 1 pt, and "half filled" cannot be seen. In addition, "problem" is the "protected" shape plus a mark. So a Mac that can leak (`lock = broken`) looks almost like a protected Mac, and like a Mac that is only blocked. §8.5 also permits an icon animation without Reduce Motion, but §8.3 describes no animation. The phase `connecting` can last for hours, and an animation would use CPU all this time.

FIX: Use the one-colour moon disc of OP-2 (crescent plus shadow) for all states:
- off: outline of the disc
- blocked (all states with `wanted` on that are not "Protected"): outline of the disc with a solid crescent
- protected: solid disc
- mark: an exclamation mark, cut out of the "off" or the "blocked" shape, never of the solid disc

Delete the icon animation from §8.5: "The icon never moves."

VERIFY: `scripts/make-icon.swift` also draws the shapes at 18 pt and 36 px, light and dark, in one PNG. The owner looks at this image before the commit (M3) and can name each state without a label.

RESOLUTION: §8.3, table of icons. §8.5 has no animation. §13.3 `make-icon.swift` draws all shapes.

### UX-10 [medium] [fixed] `brew upgrade` opens the lock without a message, and no test runs the cask
PROBLEM: §6.9 and D8 accept that `brew upgrade` opens the lock, and "the README says it". A person who upgrades all packages does not read the README at that time. Homebrew quits the app and opens it again only if the quit was successful (`cask/upgrade.rb:363-388`, `abstract_uninstall.rb:138-175`). The only sign is then the outline icon. The cask in §13.6 has no `caveats`. Homebrew prints that text at each install and each upgrade (`upgrade.rb:458`), and the owner's cask `textfix` uses it. In addition, T1 to T18 (§14.4) contain no `brew install`, `brew upgrade`, `brew uninstall` or `--zap`. MP-21 marks the run as unverified, and MC-12 asks for a test from a local tap. So the only supported install path would run for the first time after the release.

FIX: Add to the cask:

```ruby
  caveats <<~EOS
    An upgrade opens the lock. Open Ombra and press Connect.
    Without this step the Mac uses the internet without the VPN.
  EOS
```

Add T19 to §14.4: "A local tap with a `file://` URL and two package versions: install, connect, upgrade, uninstall with the lock on, install again, `uninstall --zap`." Pass: the caveats show, the internet is back after the uninstall, no file of §13.2 is left, and the app is open again after the upgrade. Put T19 in M2.

VERIFY: T19. `brew audit --cask` and `brew style` on the cask file in M5.

RESOLUTION: §13.6 `caveats`, T19. The text is different, because an upgrade does not open the lock any more (LK-5). `brew audit` and `brew style` are in M5.

### UX-11 [medium] [fixed] The Connect button has too little contrast in dark mode
PROBLEM: §8.4 uses `.glassProminent` for Connect, and §8.5 sets the tint `#FF7A49` in dark mode. The design does not set the label colour. The system usually draws a white label on a prominent button. White on `#FF7A49` has a contrast of 2.58:1, and white on `#FF6025` has 3.02:1. The text needs 4.5:1 (OP-3 uses this limit). The ink `#1B1D20` has 6.54:1 and 5.59:1. OP-3 already says "Put ink `#1B1D20` on orange fills". In light mode, white on `#B33A12` has 5.95:1 and is correct.

FIX: §8.5: "In dark mode, the label of a `.glassProminent` button has the colour ink `#1B1D20`." Put this in one button helper in `UI/Theme.swift`.

VERIFY: Port `ThemeContrastTest` of the Android app: a Swift test calculates the contrast of each pair of text and fill, limit 4.5:1. Look at the real button in a screenshot in M3, because glass changes the fill.

RESOLUTION: §8.5, and the contrast test in §14.3.

### UX-12 [medium] [fixed] "The full menu works with the keyboard" has no design
PROBLEM: §8.5 makes this claim, but §8.4 gives keys only for the main button, Settings and Quit. By default, Tab on macOS moves only between text fields. The user must turn on "Keyboard navigation" in System Settings before Tab goes to buttons and menus. So the exit menu, the fix button, the hint and the login button cannot be reached with the keyboard on a default Mac. The Mac rules ask for "Keyboard first".

FIX: Add a key list to §8.4: Command-Return main button, Command-E exit menu, Command-Shift-Return fix button, Return in the login field "Log in", Escape closes the menu, Command-comma Settings, Command-Q Quit. Each `.help()` text names the key. If a SwiftUI `Menu` cannot open from a key, show the exit list inside the panel with arrow keys. Decide this in M1, not in M3.

VERIFY: M1, without root: with "Keyboard navigation" off, do all actions of §8.4 with the keyboard and the fake client. Then do them with VoiceOver.

RESOLUTION: §8.4 "Keys". Decided in M1.

### UX-13 [medium] [fixed] The app tries to connect each 10 s for ever
PROBLEM: §8.2: after a lost session the app connects again "after 1, 2, 4, then 10 s", with no end. In the cases `missing`, `disabled` and `updated`, no try can be successful until the user acts. This is a poll in an app that must do almost nothing when idle (§11.1, UA-32).

FIX: §8.2: "The app makes a new session after a loss: at once, then after 1, 2, 4 and 10 s, then it stops. It tries one more time when the user opens the menu, when the Mac wakes, and when the user comes back from System Settings. In the cases `missing`, `disabled` and `updated` there is no timer." launchd owns the port of a loaded job, so a waiting `hello` also reaches a daemon that starts late. [probe P9]

VERIFY: Unit test with a fake clock: five tries, then none, then one more when the menu opens. P9: stop the daemon, send `hello`, start the daemon, and see one reply.

RESOLUTION: §8.2. Five tries, then only at an action of the user, a wake or an active session.

### UX-14 [medium] [fixed] The README promises have no list, and a direct install has no uninstaller
PROBLEM: The README text is spread over at least eight places (§1.1, §5.12, §6.9, §9.1, §9.4, §13.5, §13.6, §15.3), and M3 only says "README". The Mac rules fix its sections and ask for the app size, the memory use, the reason for no App Sandbox and the first-start steps. Three points have no text in any section:
- A person who downloads the `.pkg` cannot double-click it (§13.5). The steps for this person are not written.
- `scripts/uninstall.zsh` is only in the repo. It is not in the package (§13.2). This person has no uninstaller.
- F5 says that the uninstaller removes the lock. That is not true for a direct install without the repo.

The project `CLAUDE.md` (§13.1) also has no specified content. Without it, the Mac rules give the wrong instructions for this repo (macOS 26, SDK 26.5, DMG, Keychain secrets, universal binary). MC-1 asks for these overrides.

FIX: Add §13.7 "README and CLAUDE.md":
1. README sections in the order of the Mac rules. Known limitations are the rows "Worse" and "Unknown" of §1.1, plus: Private Relay, FileVault, bridged virtual machines (MT-40), Mac analytics, not notarized, captive portals.
2. Install: only `brew install <owner>/tap/ombra` (full name, because of tap trust, MP-21) or `sudo installer -pkg … -target /` after a check of the SHA-256. State that a double click does not work.
3. Uninstall in `<details>`: `brew uninstall --cask ombra`. For a direct install, the commands of §6.10 as text, with `--cleanup` first. Then the emergency unlock of §5.13.
4. `CLAUDE.md`: the Mac rules by reference, then the overrides: macOS 27, arm64, `ViewState` alias and SDK 27.3, `.pkg`, no Keychain, no App Sandbox before P11, no root by agents.

VERIFY: M3 has a check list: each "the README says" of `DESIGN.md` is in the README. The owner does the direct uninstall from the README text only, on a Mac with the lock on.

RESOLUTION: §13.7.

### UX-15 [medium] [fixed] The first-run card does not say that printers and AirDrop stop
PROBLEM: D1 blocks the local network by default. The rules then also block AirDrop, Handoff and Sidecar (macos-tunnel.md, section on other programs, "AirDrop, Handoff, Sidecar"). The card in §8.6 speaks only about the internet. After the first Connect, a printer, a NAS or AirDrop fails, and no text in the app connects this with Ombra. The switch is in Settings, where the user does not look. The official app in its default mode permits local traffic (UA-4), so a user who changes from it sees a new fault.

FIX: Second sentence of the card: "Printers, shared folders and AirDrop on your local network also stop. You can permit the local network in Settings." Do not promise that AirDrop works with the switch on before T9. The text under the switch gives the result of T9.

VERIFY: T9 with the switch off and on, then compare the card and the switch text with the list.

RESOLUTION: §8.4, the line below Connect. It is always there in the phase `off`, not one time.

### UX-16 [medium] [fixed] The probe does not test the Swift side of the IPC
PROBLEM: §7.1 rests on `XPCSession(machService:options: .privileged)` with replies and pushes on one session. This is not marked as unproven. P9 uses "a test client", and `probe/` is a Rust program (§15.1). MP-8 proved C against C. If `XPCSession` behaves differently with a real Mach service, M1 finds it late, after the daemon is written. My test in one process (a C listener with an endpoint and a Swift `XPCSession`) worked: the reply came, the push came on a background queue, and after a cancel by the server the client got its cancellation handler with `canRetry = false`. The Mach service name, `.privileged` and a daemon restart are still open.

FIX: P9: "The right client is a small Swift command line tool with `DaemonClient.swift` of `OmbraKit`. It sends `hello`, gets one push, sees a stop of the daemon, and connects again." §8.2: "After each cancellation, make a new `XPCSession`. Handlers run on a background queue, so they only decode and send the value to the `AsyncStream`."

VERIFY: P9 prints `reply`, `push`, `cancelled` and `reply` again.

RESOLUTION: §15.3 P9 (Swift client with the files of the app) and §8.2.

### UX-17 [low] [fixed] The session time is not in the scope, and "23 days left" can become old
PROBLEM: F11 does not contain a session time. §8.4 shows it, and §7.4 has the field `since` for it. It is the only live number of the app, and it needs a tick each second. No function depends on it. Second point: the footer shows "23 days left". The daemon pushes only after a change (§7.4), and `expires` does not change for weeks. A menu bar app runs for weeks. So the text stays old, unless something else redraws it. `renews` also has no text: an account that renews does not end in 23 days.

FIX: Delete the session time and `since`. The app then has no live number and no timer. Calculate the days when the menu opens and in a `TimelineView(.everyMinute)`, which runs only while the view is visible. Text for `renews`: "Renews in 23 days".

VERIFY: Unit test: `Wording.timeLeft(expires, renews, now)` with fixed dates, also 0 days and an expired account.

RESOLUTION: §7.4 (no `since`) and §8.4 footer.

### UX-18 [low] [fixed] The build copy of the app can start in place of the installed app
PROBLEM: The row `build-app.zsh` in §13.3 leaves out two steps of the Mac rules: build into `build/app.noindex/`, and run `lsregister -u` on that copy. Homebrew opens the app after an upgrade with `open -b app.ombra.mac` (`cask/upgrade.rb:386`). On the owner's Mac, Launch Services can select an old build copy with the same bundle ID. The new daemon refuses it, and the user sees an error for a good install. The row also leaves out `PkgInfo`, `LICENSE.txt` and `ThirdPartyNotices.txt` in the bundle. The keys of `Info.plist` are not listed.

FIX: §13.3: "`swift build -c release`, bundle in `build/app.noindex/`, `PkgInfo`, licences, `strip -x`, sign, `lsregister -u`, print the size and the `cdhash`." List the `Info.plist` keys of MC-2: `LSUIElement` true, `LSMinimumSystemVersion` 27.0, `NSSupportsAutomaticTermination` false, `NSSupportsSuddenTermination` false, no URL types.

VERIFY: After a build, `mdfind "kMDItemCFBundleIdentifier == 'app.ombra.mac'"` lists only `/Applications/Ombra.app`. `test.zsh` checks the keys with `plutil`.

RESOLUTION: §13.3 `build.zsh` and §13.4 `Info.plist`.

### UX-19 [low] [fixed] Four Settings tabs for eight controls
PROBLEM: §8.4 has four tabs with about eight controls together. OP-11 says that no settings window with tabs is necessary, and §2.2 does not record this difference. Tabs also bring a duty: the Mac rules ask to keep the UI state of each window, and §8.2 stores no selected tab. The design does not name `Form` with `.formStyle(.grouped)`, which the rules require.

FIX: One `Settings` scene with one `Form`, `.formStyle(.grouped)`, and the sections Status (UX-8), Connection (transport, padding, local network), Account, About. No tabs, no stored state. If the owner wants tabs, add `@AppStorage("settingsTab")` and `Tab(_:systemImage:value:)`. Both compile with SDK 27.3 [checked].

VERIFY: The full form is visible without scrolling at the standard text size on the display of a MacBook. Screenshot in M3.

RESOLUTION: §8.4 Settings: one form, no tabs.

### UX-20 [low] [fixed] A network error deletes the 20 digits that the user typed
PROBLEM: §8.4: "The text is set to empty after the send." The local check digit finds typing errors. So most failures after the send are `apiUnreachable`, `apiRateLimit` or `busy`. The user must then type 20 hidden digits again. The other case has no rule: if the user closes the menu with digits in the field, the number stays in the memory of the app.

FIX: "The field is set to empty after a successful login, after `invalidAccount`, and when the menu closes. It stays after all other errors."

VERIFY: Unit test with the fake client for `ok`, `invalidAccount` and `apiUnreachable`, and for a closed menu.

RESOLUTION: §8.4 Login.

### UX-21 [low] [fixed] `settingsReset` has no end and can hide a connect error
PROBLEM: §5.9 reports `settingsReset` in the field `problem`, which holds one code (§7.4). No section says when it goes away or which code wins. If it stays, it can hide `noRelay` or `accountExpired`, and the headline becomes "Cannot connect" for a tunnel that works.

FIX: §7.5: "Order: account codes, connect codes, `otherVpn`, `settingsReset`. After a reset the daemon writes the defaults at once. `settingsReset` ends at the next `set`." It is a note, not a problem: it does not change the headline. Text: "Ombra could not read its settings and uses the defaults."

VERIFY: Daemon test: damaged settings plus `noRelay` gives `noRelay`. After `set`, the code is null.

RESOLUTION: `settingsReset` is removed (SM-20). §5.9: a log line, the defaults, and the menu shows the values.

### UX-22 [low] [fixed] No test measures the idle cost of the app
PROBLEM: §11.3 has a target for the app size and one memory target without a name of the process. T11 measures only the daemon. The Mac rules ask for low idle CPU, for windows that are released when they close, and for the app size and memory use in the README. SwiftUI can keep the menu panel and the Settings window in memory after they close. Nobody checked this.

FIX: Add to T11: the memory of the app from `footprint` after the start, with the menu open, and 1 minute after Settings closes; the wakeups from `powermetrics` in 10 idle minutes with the menu closed. Target (estimate): 0 timers of our own, below 40 MB. If the Settings window stays in memory, record the number. Do not add code before there is a measurement.

VERIFY: The numbers are in `docs/research/device-test.md` and in the README.

RESOLUTION: §11.3, T11.

## Checked and sound

- The `ViewState` alias (§8.1) is correct on SDK 27.3. `@State`, `@Animatable` and `#Preview` fail to compile. The alias, `@FocusState`, `@AppStorage`, `MenuBarExtra`, `Settings`, `Tab`, `TimelineView`, `openSettings` and the glass button styles compile with the three Swift settings of the Mac rules. In an off-screen run, a view with `@ViewState` updated its body. Add `@Animatable` and `@Previewable` to the list of macros that the code must not use.
- `XPCSession` handlers are `@Sendable`, so the default main-actor isolation does not apply to them. A handler that sends its value to the main actor compiles in Swift 6 mode.
- `SMAppService.statusForLegacyPlist(at:)` takes less than 1 ms as a normal user. It can run on the main actor.
- `depends_on macos: :golden_gate` is macOS 27 in Homebrew 7.0.22. `livecheck` with `:github_latest` follows the Mac rules.
- One unsigned `.pkg` in place of a DMG (D3) is a justified deviation: a drag install cannot put a root file in place.
- The menu bar icon and its label never show a location. This follows OP-11.
- No notification, no URL scheme, no App Intents, no global shortcut and no custom blur: correct for this app.
- §1.1 is honest. It claims nothing that a test does not prove.
