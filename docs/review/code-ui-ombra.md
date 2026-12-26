# Review: the Ombra style of the UI (code-ui-ombra)

Checked: the views of 2026-12-25 in the Ombra style (DESIGN E11, UI part 0) against the views before both changes of that day, the rules of `CLAUDE.md` and the Mac rules of the owner.
How: a second agent with private copies of the sources before and after, their diff, pictures of the new pages and three screens of Ombra Android. It read the diff and the new views, built a private copy, made pictures of more states, and sent keys and focus to windows beside the screen. No root, no network, no installed app: the new app cannot talk to the installed daemon (DESIGN §13.5).

Sum: 0 critical, 3 high, 7 medium, 5 low. All are fixed. The review found no break of the rules for the account number, for texts in views, for `phase` and for `Navigator`.

Not tested: the app with the real daemon, the speech of VoiceOver, real keys in an active window, and the light mode of the extra states. They are step 12 of T24 in `docs/LIVE-TESTS.md`.

## Entries

### UO-1 [high] [fixed] "Connect" and "Quick Connect" did not agree
PROBLEM: The large control connects to the last choice. Its tooltip named Command-Return, which is "Quick Connect" in the main menu. The round button of the toolbar had the same sign and did Quick Connect. A Quick Connect by accident replaces the last choice.
FIX: The button of the toolbar does what the control does (`navigator.toggle`), with the same name. The kit makes the tooltip of both (`controlHelp`): it names the item of the main menu that does the same, "Connect to {choice} (Option-Command-Return)" or "Quick Connect (Command-Return)".
VERIFY: Read in `Locations.swift`, `ConnectionView` and `MainActionItem`.

### UO-2 [high] [fixed] A lock without a test result is green
PROBLEM: On the page Leak Prevention, "Leak lock not tested yet" had a green symbol: each lock that was not broken was green.
FIX: Green only for `lock == ok`, red for a broken one, else quiet.
VERIFY: The pictures `settings-results` (not tested, quiet) and `settings-leak` (green).

### UO-3 [high] [fixed] A warning about an open lock is cut
PROBLEM: The words above the control had a fixed height, and only the headline could get smaller. With a long headline, the second line lost its end: "Until the VPN is up, this Mac can use the internet" without "without it."
FIX: The second line is never cut and has the higher priority. The block is 112 pt high.
VERIFY: The pictures `15-connecting-no-lock`.

### UO-4 [medium] [fixed] The control looks dead after a click
PROBLEM: While an own `connect` waits for its answer, the main button is off, and the control was grey without a ring under "Connecting to…".
FIX: The control works while the moon of 3.1 moves, also with a button that is off. Only the look `off` is dim.
VERIFY: The test `theRingTurnsWhileTheMoonMoves` over all states.

### UO-5 [medium] [fixed] A full shield in states without protection
PROBLEM: "Offline" with the VPN wanted had a full white shield, and so had a connected state with a broken lock after "Dismiss".
FIX: A new look `waiting` with the power sign for a wish that does not connect now. A connected state that is not green has only the outline of a shield.
VERIFY: The tests of `ConnectControlTests`: the green shield only for a good lock without a problem, and no shield under a red headline. The pictures `12-offline-vpn-on` and `20-lock-broken`.

### UO-6 [medium] [fixed] The warning of the local network is gone
PROBLEM: The row "Allow local network access" had only a short text with the benefits. "Devices on this network can also reach this Mac" was on no page.
FIX: The row has the full text of 8.5 again.
VERIFY: The pictures `settings`.

### UO-7 [medium] [fixed] An error of "Change Both" has no place in the overview
PROBLEM: `moveError` shows only on the page of the hosting rules. With the overview or another page open, the user saw nothing.
FIX: `Navigator` opens the page of the hosting rules for this error while the section is Settings.
VERIFY: Read in `Navigator.confirm`. The tests of `NavigatorTests` pass.

### UO-8 [medium] [fixed] "Local network blocked" is red
PROBLEM: The text after "This Mac" was always red, also for the choice of the user that works.
FIX: Red only without internet.
VERIFY: The pictures `11-cannot-connect` (quiet) and `12-offline-vpn-on` (red).

### UO-9 [medium] [fixed] The bar of Location disappears when the list scrolls
PROBLEM: The two sides and the search field have the fill of the cards, and the bar had no fill. Rows showed between and behind them.
FIX: The bar has the fill of the window.
VERIFY: Read in `LocationView.bar`. No picture has a list that scrolled.

### UO-10 [low] [fixed] The check mark of the last choice can be absent
PROBLEM: With one server as the last choice, only its row in the closed city had the mark. After a Quick Connect, "Fastest" had no mark while connected.
FIX: A chosen server marks its closed city, as a running one does. "Fastest" keeps its mark while its tunnel is up.
VERIFY: Read in `LocationRows.city` and `LocationView.chosen`.

### UO-11 [low] [fixed] The overview hides two problems
PROBLEM: With hosting rules that no server fits, the row said only how many companies are excluded. "Obscura DNS, 1 block list" showed while the exit in use does not have the lists.
FIX: The hosting row is red with "No server fits these rules now." The DNS line ends with ", not used now". The kit has the rule (`areBlockListsIdle`), and the page DNS uses it too.
VERIFY: The test `theDNSLineHasTheListsOrTheFirstServer`. The pictures `settings-hosting-no-server`.

### UO-12 [low] [fixed] The ring never stops
PROBLEM: The ring turned as long as the VPN connected, at each frame. On a network that blocks the VPN this is hours.
FIX: It turns for 60 s, as the moon of the icon moves, and then stands still.
VERIFY: Read in `Turn`.

### UO-13 [low] [fixed] Escape discards a typed text
PROBLEM: The way back from a page had the key Escape. In "Relay SNI host" or in the DNS address field, Escape closed the page with the text.
FIX: The way back has the key Command-[.
VERIFY: Read in `BackBar`.

### UO-14 [low] [fixed] Texts that are wrong or at the wrong place
PROBLEM: The line of "Advanced" named the tunnel MTU, which is on the page Protocol. Strict mode said "Strict mode does not hold now." two times. "Do the step below" was not true in the wide window, where the notice was at the right. "Delete Account" and the page of the configurations were under "On this Mac", and the row of the configurations had lost its link note.
FIX: The line is "WireGuard key, relay host". Strict mode has only `strictNote`, which starts with the truth (AP-19). The notice is below the control in both layouts. Account has "On obscura.com" with the two links and their note, "On this Mac" with "Log out", and "Delete Account" in its own card.
VERIFY: The pictures `settings`, `11-cannot-connect` and `account`.

### UO-15 [low] [fixed] Code without a user, and a gap in a test
PROBLEM: Eleven texts, `glassPanel`, `MoonView.hasGlow` and the location menu of the kit (`locationMenu`, `LocationMenuRow`) had no user. The test for texts in views did not look at the argument `detail`, which most rows use.
FIX: The code and its tests are gone. The pattern has `detail` and `lockFailed`.
VERIFY: A search finds no text of `Texts` without a user. `swift test`.
