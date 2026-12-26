# Review: the UI revision "Quiet" (code-ui-quiet)

Checked: the new views of 2026-12-25 (DESIGN E10, UI part 0) against the views before them, the rules of `CLAUDE.md` and the Mac rules of the owner.
How: a second agent with private copies of the sources before and after the change and their diff. It read the diff and all new views, built a private copy, made pictures of more states with `ombra-shots` and read the accessibility tree of some pages. No root, no network, no installed app: the new app cannot talk to the installed daemon (DESIGN §13.5).

**This is the review of the first try of 2026-12-25, which the owner refused the same day (DESIGN E11).** Its route in one line, its info buttons and its toolbar items on pages are gone. UQ-2, UQ-12 and UQ-13 are still in the code. `code-ui-ombra.md` has the review of the state after it.

Sum: 0 critical, 1 high, 2 medium, 10 low. All are fixed. The review found no break of the rules for the account number, for texts in views, for `phase` and for `Navigator`.

Not tested: the speech of VoiceOver, the order of Tab with "Keyboard navigation" on, Reduce Transparency, the largest text size, and the app with the real daemon. The owner sees these after he installs the new package.

## Entries

### UQ-1 [high] [fixed] The route is drawn over the notice in a small window
PROBLEM: The route was a `safeAreaInset` without a background at the bottom of Connection. In a window of 580 x 560 with the VPN on and a long notice, the stops and their labels were in front of the text of the notice and of its buttons. With a broken lock, strict mode and the system DNS, most of the warning could not be read. The old page had all parts in one scroll view.
FIX: `ConnectionView` is a `VStack`: the scroll view with the header and the notice, then the route below it.
VERIFY: The pictures `20-lock-broken-smallest` (580 x 560, the longest notice): the notice ends at the route and scrolls.

### UQ-2 [medium] [fixed] The round button of the toolbar looks the same for "off" and for "connected without a proven lock"
PROBLEM: Both states have the tone `normal`, so the symbol `power` had the same colour. One click disconnects in one state and starts Quick Connect in the other, and only the tooltip said which. The colour was the only sign (UI 12.4).
FIX: The symbol is `power` only for "Quick Connect". For "Disconnect", "Cancel Connecting" and "Disconnecting" it is `power.circle.fill`.
VERIFY: The pictures `location-hosting` (full, green) and `account-loading` (a line).

### UQ-3 [medium] [fixed] The stop "This Mac" mixes the network and the lock
PROBLEM: Without internet and with a lock that works, the small lock sign was red, because one flag made the line and the sign red. For VoiceOver, the text of the lock replaced the title, so "This Mac", "No internet connection" and "Local network blocked" were never read.
FIX: The sign has its own flag: red only for a broken lock. The label is "This Mac", and the value has the two facts.
VERIFY: The pictures `12-offline-vpn-on-lock`. The scene `popover-lock` presses the label "This Mac".

### UQ-4 [low] [fixed] A country row loses its reason and its numbers
PROBLEM: A country row showed no second text, also not "Excluded by your hosting rules". Its numbers were in the tooltip only on the side "Exit" and only for a row that connects.
FIX: An excluded country shows the reason. Each tooltip of a country row has its numbers.
VERIFY: `LocationRowView.shown` and `help`. The test `theRowInUseHasItsWordOnlyWhileOmbraHasTheTraffic` passes.

### UQ-5 [low] [fixed] The MTU slider is off, and the page does not say why
PROBLEM: "This works only with Speed." was only in the popover. Rule 0.1.3 says that the reason of a control that is off is on the page.
FIX: The text is the note of the row while the protocol is not Speed. The popover always has the explanation.
VERIFY: The pictures `settings-changed` (Speed, no note) and `settings-hosting` (Stealth, the note).

### UQ-6 [low] [fixed] The route moves at each connect
PROBLEM: The live numbers were in the layout only with a tunnel, and the route is at the bottom. So the four stops moved by 34 pt at each connect, disconnect and change of the exit.
FIX: The row of the numbers keeps its place. Without a tunnel it is not visible, and VoiceOver does not see it.
VERIFY: The pictures `10-off` and `17-protected`: the stops are at the same place.

### UQ-7 [low] [fixed] An error of "Automatic new key" breaks its line
PROBLEM: `Setting` was inside the line, so its error came between the label and "Rotate".
FIX: The line is inside `Setting`, as in the part DNS.
VERIFY: Read in `NetworkSettings`.

### UQ-8 [low] [fixed] An empty popover stays when the VPN goes off
PROBLEM: With the lock popover open, a disconnect left a popover of 26 x 26 pt without content.
FIX: The popover closes when there is no lock text.
VERIFY: Read in `MacStop`.

### UQ-9 [low] [fixed] Two spinners for one request (AP-29 again)
PROBLEM: Without account data, the status shows a spinner in place of its symbol. The new place of "Refresh" showed a second one.
FIX: The spinner of "Refresh" shows only when the status has a symbol.
VERIFY: The pictures `account-loading`.

### UQ-10 [low] [fixed] The arrows of the rates move with the digits
PROBLEM: An arrow and its number were one centred group, so the arrow moved when the number got one more digit.
FIX: The number of a rate has a fixed width and starts at its left edge.
VERIFY: Read in `SessionRow`.

### UQ-11 [low] [fixed] A button that nobody can see on the side "Exit"
PROBLEM: The explanation of the entry relay had only an opacity of 0 on the side "Exit". A key could reach it.
FIX: On "Exit" the button is hidden and only its place stays.
VERIFY: Read in `LocationView.bar`.

### UQ-12 [low] [fixed] The test for texts in views does not see the new arguments
PROBLEM: `noViewHasATextOfItsOwn` did not look at `info:`, `value:`, `label:`, `text:`, `note:` and `warning:`.
FIX: The pattern has these names.
VERIFY: `swift test`.

### UQ-13 [low] [fixed] Code and comments of the sidebar and the route card
PROBLEM: The picture tool looked for a sidebar. Comments in the kit named the sidebar and the route card.
FIX: The code is gone, and the comments name the tabs and the route.
VERIFY: A search for the two words in `Sources` and `Tests` finds only the comment in `AppDelegate.swift` that explains the new name of the window frame.
