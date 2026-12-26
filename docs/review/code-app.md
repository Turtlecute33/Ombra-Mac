# Review: the SwiftUI app against its concept (code-app)

Checked: `Sources/OmbraKit`, `Sources/Ombra` and `Sources/OmbraShots` against `DESIGN.md` §7.4 to §7.6 and §8, `research/ui-concept.md` parts 2 to 13 ("UI") and the Mac rules of the owner. The proof table and the text comparison are in `ui-proof-table.md`.
How: a private copy of 2026-12-25, 01:50. I read all files of the app and the kit, ran `swift build` (Command Line Tools only) and `swift test` (181 tests pass), made all pictures again and those of 19 more states, read the accessibility tree of the main pages, wrote 5 more tests, and ran the app six times for some seconds without a daemon. No root, no change of the network.

The IDs continue after AP-13 of `m0-probe-app.md`, because the code and the design already point to AP-1 to AP-13. The hosting rules (EX-203) came into the repo after my copy: I did not review them. Each entry below is still in the code at 02:20, and the line numbers are from that time.

Sum: 0 critical, 2 high, 10 medium, 4 low.

## Entries

### AP-14 [high] [fixed] "Open at Login" and "Your account number" hide Disconnect while the VPN is wanted
PROBLEM: The pages G3 (`Views/Root/GatePages.swift:28`) and G5 (`Views/Root/NewAccountView.swift`) have no Disconnect. Only the log-in page has the bar with this button (`Views/Root/LoginView.swift:12`). A gate page has no toolbar. While the VPN connects, the main menu does not help: `App/Commands.swift:52` turns the main action on only for the kind `.disconnect`, and the kind is `.cancel` then. These states are normal:
- G3: the first start of a second user of this Mac while the VPN of the first user is on. EX-172 promises Disconnect to this user. Also: another program of the user sets `loginAsked` to false in the preferences.
- G5: the user makes an account on G4 while the VPN is wanted. The page is then G5 with the phase `connecting`. Internet traffic waits, and the page does not say it.

It is not critical, because two ways stay: the switch of the status menu and "Quit and Disconnect". If macOS hides the menu bar icon, only the second one stays.

EVIDENCE: My test: a state `connected` and a state `connecting` with `loginAsked` false give the page `askLogin` with the buttons `disconnect` and `cancel`. `newAccount` with `connecting` gives the page `newAccount` with `cancel`. My pictures of these states show only "No" and "Yes", and the page of the number without a word about the VPN.

FIX: Move the bar of `LoginView` into `RootView.gate` (`RootView.swift:54`), so that G3, G4 and G5 have it. It shows while the kind of the button is `disconnect`, `cancel` or `disconnecting`. The kit gives its text: the text of today for row 6 of UI 3.1, the text of AP-16 for row 5, else the short form. In `Commands.swift:52`, permit `.cancel` too. UI 2.4, 12.3, G3 and G5 need one line each.

VERIFY: A test over all pages and phases: if `phase` is not `off`, the page has the bar or a sidebar, and the main action of the main menu is on. New pictures for G3 while connected and G5 while connecting.
RESOLUTION: `StateBar` in `RootView.gate` shows the `GateBar` of the kit above G3, G4 and G5. Tests `whileTheVPNIsWantedEachPageHasDisconnect`, `onAGatePageOnlyDisconnectWorks` and `eachGatePageHasItsLines`, pictures `open-at-login-vpn-on` and `new-account-vpn-on`. DESIGN §8.3.

### AP-15 [high] [fixed] Location says "Connected" in green while another VPN has the traffic, and also when the lock does not work
PROBLEM: `Views/Location/LocationView.swift:63` gives the header "Connected", and `Views/Location/LocationRows.swift:149` and `:212` give "Connected" and "In use" in green. Both use only `app.tunnel`, which is also there with the problem `otherVpn`. So the window title says "Another VPN is on", and the list below it says "Connected" two times and shows the session time. This is the fault of XP-1 in another place. With `lock` = `broken` or `off`, the headline of Connection is not green, but the word in Location is.
Honesty rule 3 of §8.4 has a test, but the test reads only the texts of the kit (`Moment.texts`). This text is made in the view.

EVIDENCE: My pictures of Location with the states `otherVpn` and `connected` with a broken lock. VoiceOver reads "Gothenburg, Sweden, Connected" (`LocationRows.swift:225`).

FIX: Let the kit give the word and its tone, next to `Wording.short`: with `otherVpn` no word and the header "Another VPN is on"; green only if `wording.tone` is `.green`; else quiet. UI 6.2 and the row "green" of UI 12.1 need the same rule.

VERIFY: Put the new word into `Moment.texts`. `withAnotherVPNNothingSaysThatOmbraHasTheTraffic` must also refuse the word "Connected". A picture `location-other-vpn`.
RESOLUTION: The kit gives the words (`InUseText`). Tests `thePlaceInUseIsGreenOnlyWithAGoodLockAndWithoutAProblem`, `withAnotherVPNNothingSaysThatOmbraHasTheTraffic` and `theRowInUseHasItsWordOnlyWhileOmbraHasTheTraffic`, pictures `location-other-vpn` and `location-lock-broken`. DESIGN §8.4 rule 3.

### AP-16 [medium] [fixed] A Disconnect that fails has no words on the gate pages, and the log-in page says the wrong thing
PROBLEM: Notices show only on Connection. So the result of a Disconnect or of "Try Again" is lost on G2, G4 and G5.
- **G4.** If the lock does not open after a log out, the daemon sends `off` with `unlockFailed`. The bar then says "The VPN is on, but there is no login. Log in, or disconnect." The VPN is off, and this Mac can be without internet, because the rules of the lock are still there. A user who only logs in stays without internet.
- **G2.** With a service fault, `serviceFault` is before `unlockFailed` in the order of the codes. After a Disconnect that fails, the phase is `off`, `Wording.swift:61` takes the button away, and `Notice.swift:36` hides the error. The page offers no second try of Disconnect.
- A `disconnect` without an answer for 15 s on G4 has its text only in the status menu, and its button "Open Help" opens G4 again.

EVIDENCE: My test with the state `recovery`: after `disconnect` with the answer `unlockFailed`, the error is `unlockFailed`, the notice is nil and the button is nil. My picture of G4 with `off` and `unlockFailed` shows the wrong sentence. `LoginView.swift:14` has one fixed text.

FIX: With the shared bar of AP-14, the kit gives for `unlockFailed` the text that exists already in `Code.text`: "The lock did not open. Press Disconnect again, or restart this Mac." Show `Code.text` of `connectError` below the buttons of `ServiceView`, and keep the Disconnect button there while this error is `unlockFailed`.

VERIFY: Tests: `off` with `unlockFailed` and no login gives this text in the bar. In recovery mode the button stays after a failed Disconnect.
RESOLUTION: Tests `anErrorOfTheLastCommandShowsAlsoWhenTheVPNIsOff`, `aDisconnectWithoutAnAnswerShowsTheWaysOut` and `afterADisconnectThatFailsTheButtonAndTheReasonStay`, pictures `06-login-lock-did-not-open`, `06-login-no-answer` and `03-service-fault-lock-did-not-open`. DESIGN §8.6.

### AP-17 [medium] [fixed] "Disconnect and Open" opens the browser although the lock did not open
PROBLEM: `AppModel.isOffAfterDisconnect` (`AppModel.swift:332`) looks only at the phase. After a failed unlock, the daemon sends the phase `off` with the problem `unlockFailed` (`control.rs`, test `a_disconnect_does_all_its_steps_and_names_the_worst_fault`; DESIGN §7.4.3). So `Navigator.swift:189` opens the page, although its comment says that a page cannot load then. For "Manage Payments", the user also gives a fingerprint, and the account number goes into the history of the browser for a page that does not load.

EVIDENCE: The test `ifTheLockDoesNotOpenNoPageOpens` passes only because it never sends the new state. My test with the answer `unlockFailed` and then the state of the daemon: the headline is "The lock did not open", and the recorder has `https://obscura.com/check`.

FIX: `return state?.phase == .off && state?.problem != .unlockFailed`.

VERIFY: Push `off` with `unlockFailed` in the existing test. It must fail before the fix and pass after it.
RESOLUTION: `disconnect(within:)` gives `locked` for this case. Test `ifTheLockDoesNotOpenNoPageOpens` now pushes the state. DESIGN §8.2.

### AP-18 [medium] [fixed] "Disconnect and Open" does nothing while a connect waits for its answer
PROBLEM: `Navigator.open` asks also while the own `connect` waits. If the user confirms before the answer, `isFree(.disconnect)` is false. Then `isOffAfterDisconnect` sends nothing and the dialog closes. The VPN connects, no page opens, and no text says why. In normal use this time is less than a second. In strict mode it has the self-test of the lock.

EVIDENCE: My test: `connect`, `open(.check)`, `confirm`, then the answer. The client sent only `connect`, and no page opened.

FIX: `AppDelegate.quitAndDisconnect` has the loop that waits for a running `connect` and then disconnects. Move this loop into `AppModel` and use it in both places.

VERIFY: The same test: the client sends `connect` and then `disconnect`, and the page opens one time.
RESOLUTION: Both ways use `disconnect(within:)`, which waits for the `connect`. Test `disconnectAndOpenWaitsForARunningConnect`. DESIGN §8.2.

### AP-19 [medium] [fixed] The text of strict mode says that the local network is blocked while the lock does not work
PROBLEM: `SettingsView.swift` shows `Texts.strictDetail` in each state: "Blocks new connections outside the VPN, also to the local network: printers, shares and AirDrop stop." With `strict` on and `lock` = `broken`, this is against honesty rule 5 of §8.4 (SE-7). The rows around it say the opposite.

EVIDENCE: `settings-changed-light.jpg` and `settings-changed-dark.jpg`: "Leak lock does not work" in red, then the switch on with this text, then "The leak lock does not work, so the local network is not blocked."

FIX: A `strictNote` in the kit, next to `lanNote`: with `strict` and a broken lock, first the sentence of notice 5, "Strict mode does not hold now.", then the text of today.

VERIFY: Put `strictNote` into `Moment.texts` and the first sentence of `strictDetail` into the test of rule 5 for the case without the new sentence.
RESOLUTION: `strictNote` in the kit. Test `withABrokenLockNothingSaysThatStrictModeHoldsOrThatTheLocalNetworkIsBlocked`. DESIGN §8.4 rule 5.

### AP-20 [medium] [fixed] The size of the window is not kept
PROBLEM: UI 2.1 and the Mac rules say that the app keeps size and position. `AppDelegate.windowMade` (`AppDelegate.swift:155`) sets the autosave name while SwiftUI makes the window. AppKit restores the frame, then SwiftUI sets `.defaultSize` again, and the wrong size is stored. Only the top left corner stays. The fallback of UI 14.2 row 6 does not work in this form.

EVIDENCE: Live run with the stored frame `100 100 900 640`: after 2 s the window is at `100 140` with `800 x 600`, and the preferences have this value too. The same in a second run.

FIX: `Task { window.setFrameAutosaveName("main") }`. I tested this line in my copy: two starts give `100 100 900 640`.

VERIFY: Change the size, end the app, start it again. Add this step to T24 of `LIVE-TESTS.md`.
RESOLUTION: Test `theWindowHasTheFrameOfTheLastTime`. DESIGN §8.3. T24 step 11 for the real window.

### AP-21 [medium] [fixed] In the first window size, each notice pushes the end of the route card below the edge
PROBLEM: Confirmed. At 800 x 600 the card of a connected state ends at 556 pt. A notice with two lines and buttons needs 104 pt more. So the row "Internet" is at the edge and the session values are gone. Nothing shows that the page scrolls. At the smallest size, 720 x 540, the session values are cut also without a notice.

EVIDENCE: `20-lock-broken`, `20-dns-failed`, `16-other-vpn`, `notice-donation`, `notice-old-flows`, `15-connecting-no-lock`, `15-connecting-no-relay`, `11-cannot-connect-too-old` (light and dark). The main button, the headline and the notice itself are always in view, so this is not high.

FIX: `.defaultSize(width: 800, height: 700)` in `OmbraApp.swift:33`, and the same number in UI 2.1. My picture of `20-lock-broken` at 700 pt has the full card. A tighter layout is not sufficient: rows of 40 pt as in UI 4.2 (they have 44 now) and buttons at the right of the text save about 48 pt of the 80 pt that are missing.

VERIFY: The scenes of Connection at 800 x 700. Only the notice with four lines (strict mode, broken lock, system DNS) may scroll.
RESOLUTION: The first size is 800 x 700. Test `theSmallestWindowHasSpaceForTheSidebarAndThePage`, new pictures of all states. DESIGN §8.3.

### AP-22 [medium] [fixed] The white check mark on orange has 2.6:1 in dark mode
PROBLEM: Confirmed. The system draws the mark of a check box and the dot of a radio button in white, and the fill is `#FF7A49` in dark mode: 2.58:1. The WCAG limit for a sign is 3:1. UI 12.1 has a dark label for the same fill, but these controls ignore it. `AppearanceSettings` already avoids the same fault for its segmented control.

EVIDENCE: `new-account-active-dark.jpg`, `settings-dark.jpg`, `settings-changed-dark.jpg`. The pixel of the fill is `#FC7E50`.

FIX: One more value in `Palette`, `check`: `#C9502A` in dark mode, the tint in light mode. Set it with `.tint` at the places that make these controls: `DnsSettings.swift:65`, `FormParts.swift:132`, `NewAccountView.swift:39`, `HostingSettings.swift:58`. White has 4.5:1 on it, and the fill has 3.3:1 or more on the form. I tested it in my copy: the look stays orange.

VERIFY: The pair "white on `check`" in `eachPairOfTextAndFillCanBeRead`. New dark pictures.
RESOLUTION: `Palette.check`. Tests `eachPairOfTextAndFillCanBeRead` and `eachCheckMarkHasItsOwnFill`. DESIGN §8.5.

### AP-23 [medium] [fixed] "Refresh" in the toolbar of Account loses its error
PROBLEM: `RootView.swift:71` calls `app.refresh(.account)` and drops the result. The button "Refresh" of the page shows its error (`AccountView.refresh`). So the same action with the same key text in its tooltip has two results. After a failed request from the toolbar, "Checked 4 minutes ago" stays and nothing else shows. This is against EX-80.

EVIDENCE: The code. The picture `account-unknown` has the error only because the page itself asked.

FIX: Make the toolbar item in `AccountView` (`.toolbar { ToolbarItem { … } }`), so that both buttons call the same `refresh()`.

VERIFY: A scene with an error for `refresh` that presses the toolbar button.
RESOLUTION: Both buttons call the same function. Test `theRequestsOfThePagesHaveTheirPlace`, picture `account-refresh-failed`.

### AP-24 [medium] [fixed] After a failed request, the location menus say "Loading Locations..." for ever
PROBLEM: UI 4.1: "If a list is empty when this page opens, the app sends `refresh`." The app does it only when the window or the status menu opens (`AppModel.refreshEmptyLists`), not when the user comes back to Connection from another section. And both menus (`ConnectionView.swift:122`, `Menu.swift:82`) say "Loading Locations..." for each empty list, also after an error, when nothing loads. The next request of the daemon can be hours away (XP-19).

EVIDENCE: The code. `ConnectionView` has no `task` and no `onAppear`.

FIX: `.onAppear { app.menuOpened() }` on `ConnectionView`, with a better name for this function. Show "Loading Locations..." only while a `refresh` of the lists waits, else "No exit servers found".

VERIFY: A test: an empty list after an error gives the second text. A second visit of Connection sends one `refresh`.
RESOLUTION: Tests `anEmptyListSaysLoadingOnlyWhileARequestRuns` and `theRequestsOfThePagesHaveTheirPlace`. DESIGN §8.2 (`locationsShown`, `isLoadingLists`).

### AP-25 [medium] [fixed] Some texts that depend on a state are made in views, and the main menu, four dialogs and the icon label have no test
PROBLEM: §8.1 and CLAUDE.md: a text that depends on a state is in the kit, and a view has no condition on `phase`. §16.3 point 3 wants a test for the main menu and the dialogs.
- `AccountView.swift:59` has a condition on `phase` for the text of "Log out". No test and no picture has the text for `off`.
- `DnsSettings.swift:103`: "Add an address." for the system DNS mode is not in UI part 11.
- `StatusItem.show` makes the label of the icon for VoiceOver.
- The dialogs of G5 ("Please confirm…", "Leave this account?"), the dialog "Use your account number now?" and the question of "Quit and Disconnect" have no picture and no test of their words.
- `Commands.swift` makes the main menu, and nothing compares it with UI 12.3.

The tooltips are literals in the views. This is permitted (BP-12, N19).

EVIDENCE: A search in `Sources/Ombra/Views` for `.phase`, and a search in `Tests` for these texts.

FIX: Make the dialogs values in the kit, as `Navigator.Dialog` is. Make the main menu a list of values, as `MenuRow` is. Move the label of the icon to the kit.

VERIFY: The tests of `ui-proof-table.md` for EX-18, EX-38, EX-110, EX-112 and EX-124.
RESOLUTION: `MainMenu`, `Question` and the label of the icon are in the kit, as are all texts and tooltips (N19 of DESIGN). Tests `theMainMenuHasTheItemsAndTheKeysOfTheTable`, `theQuestionsOfThePagesHaveTheirWords`, `theLabelOfTheIconIsTheShortFormAndTheBrokenLock`, `noViewHasATextOfItsOwn` and `noViewHasAConditionOnThePhase`.

### AP-26 [low] [fixed] The badge "expires soon" is cut in the smallest window
PROBLEM: At 720 pt the sidebar has 180 pt, and the row "Account" shows "expires s…" when it is selected. UI 12.4: no text is cut.
EVIDENCE: My picture of Account at 720 x 540. `Sidebar.swift:47` lets the text shrink only to 80 %.
FIX: The smallest sidebar width 200 (`RootView.swift:37`) and the smallest window width 740.
VERIFY: The same picture at the smallest size.
RESOLUTION: The smallest sidebar has 200 and the smallest window 740. Test `theSmallestWindowHasSpaceForTheSidebarAndThePage`, picture `account-smallest`.

### AP-27 [low] [fixed] "Use Another Server in This City" is on in the main menu while its button is off
PROBLEM: UI 12.3: an item is off when its button is off. `Commands.swift:61` looks only at `nextServer`, and the button also looks at the main button (`RouteCard.swift:182`). During a disconnect, the first use shows the dialog, "Change Server" stores "explained", and no command goes out. Also, during a change of the location, the card shows "Another Server" at the new city for the server of the old one.
EVIDENCE: `13-changing-dark.jpg`: "Zurich" with "Another Server" (off).
FIX: Give `nextServer` nil while `isChanging` or while a disconnect waits. Then the button, the item and the row of the status menu agree.
VERIFY: A test of `nextServer` in both moments.
RESOLUTION: Test `whileACommandReplacesTheServerThereIsNoOtherServer`.

### AP-28 [low] [fixed] The main menu names a city when the last choice is one server
PROBLEM: `Commands.swift:54` uses `Places.name`: "Connect to Gothenburg" for the choice `se-got-wg-002`. The status menu says "Connect to Gothenburg, se-got-wg-002". XP-8: one server must never look like its city. UI 11.1 has `{place}` here, and UI part 3 wants `{choice}` for each control that shows a choice, so the concept does not agree with itself.
EVIDENCE: The code, and `withThePointerTheSwitchSaysWhereItConnects`.
FIX: `Places.choice`, and `{choice}` in UI 11.1 and 12.3.
VERIFY: The test of EX-18 with a server as the last choice.
RESOLUTION: Test `theMainMenuHasTheItemsAndTheKeysOfTheTable` with a server as the last choice. UI 11.1 and 12.3 have `{choice}`.

### AP-29 [low] [fixed] Account: two spinners for one request, and a date that breaks
PROBLEM: While the first request runs, the page has a spinner in place of the symbol and a second one next to "Refresh". And the long date breaks between the day and the month: "on 8 / July 2027".
EVIDENCE: `account-loading-dark.jpg`, `account-light.jpg`, `account-renewing-light.jpg`.
FIX: No second spinner while `AccountText.symbol` is empty. Non-breaking spaces in the date of `AccountText`.
VERIFY: The three pictures.
RESOLUTION: Non-breaking spaces in the date (test `eachStateOfTheAccountHasItsWords`), and one spinner (picture `account-loading`).

## Not proven

Only a real window, a real daemon or VoiceOver can show these points:
- The app with the real daemon: the order of the answer and the push, the pin, the recovery page, a session that the daemon ends.
- The app in front. I started it from a terminal, so macOS did not make it active. So these are open: focus after a start from Finder, the click on the Dock icon with a window in the Dock, Command-C on G5, Command-F with the cursor in the search field, and one click in the list with the arrow keys after it.
- The status menu on the screen: the switch row with keys, its colour, the menu while it changes, the lines of a long problem text. T24 has it.
- The start as a login item without a window, `SMAppService`, Touch ID, notifications and their permission with a self-signed app.
- "Enter Full Screen" of UI 12.3 was not in the View menu of the live run. macOS can add it later, when the app is in front. The same run had two separators in a row in this menu.
- What VoiceOver says. The tree has a label for each control of the pages that I read, and the session values have a value. The announcement of a new state was not heard.
- Reduce Transparency, Increase Contrast, Reduce Motion and the largest text size have no picture.
- The save panel from the status menu without a window.
- The picture tool is not fully repeatable: in my run three pictures of Location had a row with the look of the pointer on it. The pictures of the repo do not have this.

## Checked and sound

- **The state table.** Rows 1 to 20 of UI 3.1, the rules of 3.2, the colours of 3.3, the account texts of 3.4 and the buttons of 3.5 agree with `Wording`. The tests run over all combinations. "Traffic is protected." needs `connected`, `ok`, no old flows and no problem. The headline and the large moon are green only in rows 17 and 18.
- **Notices, fixes, codes.** Each row of UI 4.3 and 4.4 agrees, with texts, buttons, time and order. While the VPN connects, no fix opens a web page without the dialog.
- **Status menu.** The rows, their order, the hover texts, the submenu and the account row agree with UI 5.2 to 5.4. The switch works in each state in which the daemon can answer, also while a login waits.
- **Account.** The 17 states, the badge and the limits of days agree with UI 7.1 and 2.6.
- **A lost session.** State, version, lists and commands go away at once, and G1 shows. An unreadable push also ends the session. An answer from an old session changes nothing.
- **Life cycle.** Live run without a daemon: G1, then G2 after 15 s with "The Ombra service is not installed.", no hang, 0.0 % CPU and about 80 MB. The Dock icon comes with the window and goes with it, and the window opens again.
- **Concurrency.** Each stream of the client ends on a loss, on `close` and on an error. Each continuation resumes one time. The closures of the delegate, the status item and the menu make no cycle that matters: these objects live as long as the app. The minute timers and the large moon stop when the window closes, and the menu reads the model only while it is open.
- **The traffic loop** runs only while connected, with an awake display and the user at the screen. It does not stop when no window and no menu is open, because the arrows of the icon need it (§7.4.5, UI 5.1). If the owner wants a stop there, the arrows must go.
- **Preferences.** Four values, each read with its type. None can connect, disconnect or change the daemon. The only effect on a control is AP-14. `usesUserKeyEquivalents` is off before the first menu, so no other program can move a key.
- **Account number.** Only two views ask for it, it is not in the model, it cannot be selected, and the clipboard rules agree with §8.9.
- **Build.** No Xcode macro. Command Line Tools build the app, the tests and the tool.
- **Look.** System glass, two panels at most on a page, one prominent button on a page, SF Symbols, system text styles. Live numbers have fixed digits. All text colours have 4.5:1 or more on the real fills that I measured.
- **Pictures.** No personal data: test addresses, a test account number, made-up names. The files have only an sRGB profile and no other metadata.
