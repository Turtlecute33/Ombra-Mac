# UI concept of Ombra Mac (UI)

Date: 2026-12-24, revised 2026-12-25 (part 0: the Ombra style). The specification of each screen and each text of the app. `docs/DESIGN.md` §8 has the structure. Engineers build the app from parts 2 to 14.

- `EX-n`, `O-n`, `C.n` and "spec" point to `experience-spec.md`. DESIGN §2.5 corrects some rows of it. `SC`, `MS`, `BH`, `OF` point to the notes in this folder.
- `XP`, `SE` and `BP` point to the reviews `v2-experience`, `v2-security` and `v2-build-plan` in `docs/review/`. Their results are in this text.
- No view of this concept was built or run. Sizes, line counts and run-time behaviour are estimates.
- A text in "quotation marks" is a text on the screen. Part 11 has each text with its key. If a screen and part 11 differ, part 11 wins. When the build round is done, the code is the source of the texts.
- Place names, server names and numbers in the pictures are made up.

# Part 0. The Ombra style, 2026-12-25

**Direction of the owner, 2026-12-25, after the first install.** First: the UI "still looks a bit chaotic and too crowded, too much sub text, informations", "reorganize everything and give to the UI a more minimal and original modern approach". Then, about the first revision of that day (a small window with one line of four stops and an info button for each text): "super empty and small", "Take more inspo from ombra app, the only thing i really like is the menu on top with the 4 tab", "remove speed in up and down when clicking on the icon in the navbar, i want just essential htings in the UI". DESIGN §2.1 has both as E10 and E11.

So the pages follow Ombra Android (`docs/screenshots` of that repo: Connect, Locations, Settings). This part has the layout of each page. Where it and a later part differ, this part wins. These stay as they are: the state table (part 3), the notices and fixes (4.3, 4.4), the behaviour of the account number (7.4), the pages G1 to G3, the palette, the keys and the accessibility rules (part 12), and each text that this part does not name.

## 0.1 Rules

1. **Cards.** A page is one column of rounded surfaces (`panel`, radius 20) on the fill of the window (`window`), 640 pt wide at most, in the middle of the window. A group of rows has a title in the colour of the app above its card.
2. **A row** has a title (15 pt), one text below it (13 pt, quiet), and at its right a switch, an arrow or a value. It is 52 pt high or more.
3. **An overview, then a page.** A part with more than one control has one row in the overview, with what it is now as its second text. Its page has the controls and their explanations. So the overview has only essential things, and no explanation is lost.
4. **The page is full.** The first window is 920 x 700. Connection has two columns in each window (E12).
5. **A place is neutral, a value has the colour of the app.** The tabs of the window and the two sides of Location are grey. A switch, a chosen mark and the selected part of a segmented control have the colour of the app.
6. **The toolbar is the same in each section**, and nothing in it moves.

## 0.2 Window and toolbar

- No sidebar. A `NavigationStack` with one page. First size 920 x 700, smallest 860 x 600: the two columns of Connection need this width (E12). The autosave name of the frame is `main-920x700`, so a frame of an older layout is not used. A layout with another first size gets a new name.
- **Tabs**, in the middle of the toolbar: a segmented `Picker` with "Connection", "Location", "Account", "Settings". The keys of 2.5 stay.
- **Help and About have no tab.** The ways to them: their rows in Settings, the main menu (Command-5, Command-?, Command-6, "About Ombra"), and a fix of a notice. No tab is selected then. Each of the two pages has one line at its top: `chevron.left` "Settings", with the key Command-[. Escape is not this key: it belongs to the fields (UO-13).
- **Main action**, at the right: one round button in the colour of the state (3.3). It does what the control of Connection does, with the same name and tooltip (0.3, UO-1). Its symbol is `power` while the VPN is off and `power.circle.fill` while it is wanted, so the colour is not the only sign (UQ-2). Tooltip: the headline of 3.1, then the tooltip of the control. It is absent on Connection, which has the large control, and when 3.5 gives "Manage Account" or no button.
- **No other item.** One more item moves the tabs, and a long one takes the tabs out of the toolbar. So the search field of Location and "Refresh" of Account are on their pages. A test reads the source for this rule.
- **Badge of 2.6.** All tabs have the width of the longest one, so the tab has only a dot: "Account •". VoiceOver reads the text of the badge. Connection has the words below its control: `clock` "Account: {badge}" in the colour of the badge. A click opens Account.

## 0.3 Connection

After the Connect screen of Ombra Android, in the wide window of a Mac (E12). It has two columns in each window: the state and the control at the left, the cards at the right (440 pt). The page is in the middle of the window, and all of it shows in the first size and in the smallest size. It scrolls only when a long notice makes it higher than a small window.

**State and control**

1. The headline of 3.1 (26 pt, in the colour of 3.3) and the second line (15 pt). They keep their height, so the control never moves. The second line can be a warning, so it is never cut: a long headline gets smaller (UO-3).
2. **The control**: one round button of 168 pt. A click does what the switch of the status menu does (5.3): it connects to the last choice, which the route shows, or it does the main action of 3.5. Its name is below it: "Connect" while off, else the label of the main button. The main menu keeps "Quick Connect" (Command-Return) and "Connect to {choice}" (Option-Command-Return). So the tooltip of the control names the item that does the same: "Connect to Gothenburg (Option-Command-Return)", or "Quick Connect (Command-Return)" when the last choice is the fastest exit (UO-1).
3. The badge line of 0.2.
4. The notice of 4.3: a card, with the fill `redFill` for a problem. It is below the control, because the words of row 11 say "the step below". The page keeps a space of 96 pt for it below the control, also while there is no notice: the height of a notice with two lines and its buttons. A notice often comes 5 or 10 s after a click, when the pointer goes to "Cancel Connecting". Without the space, the page got higher and moved the control up by 57 pt at that moment (`docs/review/code-polish.md`, UP-4). Only a longer notice makes the page higher.

| Look | When | Fill | Sign |
|---|---|---|---|
| Ready | The main button is "Quick Connect" and on | the brand colour | `power`, ink |
| Working | The moon of 3.1 moves, or it disconnects. Also in the moment in which the button is off (UO-4) | `raised`, and a part of a ring turns around it for 60 s (not with Reduce Motion, UO-12) | `power`, the colour of the app |
| Waiting | The VPN is wanted, but nothing connects now: "Offline" | `raised` | `power`, the colour of the app |
| Protected | Connected, and the headline is green (3.3) | `greenFill` | `checkmark.shield.fill`, green |
| Connected | Connected, and the headline is not green | `raised` | `shield`, or `exclamationmark.shield` with a mark: only an outline (UO-5) |
| Problem | The headline is red, or the main button is "Manage Account" | `redFill` | `exclamationmark.triangle.fill`, red |
| Off | No main button, or it is off | `raised`, 55 % | `power`, quiet |

**Cards**, from top to bottom:

1. **The route card**: four rows with a 2 pt line through them (colours as 4.2).

| Row | In front | Texts | At the right |
|---|---|---|---|
| "This Mac" | `laptopcomputer` | "No internet connection" (red) or "Local network blocked" (quiet: it is the choice of the user, UO-8) after the name | The lock text of 4.2 with its symbol. A click opens the popover of 4.2. Absent while the VPN is off |
| Entry relay | The flag in a disc of 40 pt, or `gauge.with.needle` | "Entry relay · sees your IP", then the city in use or the choice (15 pt, medium), then the country, or "Chosen when you connect" for "Fastest" | An arrow. The row opens Location, side "Entry relay" |
| Exit | The flag in a disc | "Exit · sees your traffic", then the city in use or the choice, then the country and the company of 4.2 | `arrow.triangle.2.circlepath` "Another Server" if the city has another server, then an arrow. The row opens Location |
| "Internet" | `globe` | | |

   With a hosting rule, a line and the hosting mark of 4.2 are below the rows. A click opens the page "Hosting Providers".
2. **The card of the live numbers**, only with a tunnel: "Download" and "Upload" with large digits and a small unit, a line, then "Latency", "Protocol" and "Current Session". Each number has a fixed place and digits of the same width. `info.circle` "Connection details" opens a popover with the table of 6.2.

"Check my Connection" is in the main menu only. The location menu and "Connect" next to it are gone: Location and the route have their work.

## 0.4 Location

After the Locations screen of Ombra Android.

- Above the list, each as wide as the column: the two sides "Exit" and "Entry relay" as two halves of one control, then the search field (Command-F, Return chooses the first result, Escape clears it). On "Entry relay", the text of 6.3 is below the field.
- The first card is one row "Fastest": "Ombra picks the best one when you connect". On "Exit" a click is Quick Connect.
- Then "Pinned", then the continents. There is no part "Last chosen" and no part for the place in use.
- **One row for each country** (E12), as in Ombra Android: the flag, the country (15 pt), and one line: "2 cities · 5 servers", why it is off, and the word of the place in use in its colour ("2 cities · 5 servers · Connected"). A click connects to the country (on "Entry relay": it stores the country). An arrow shows its cities. A country is closed at first, and the app does not store which one was open.
- **A city** is below its open country. It has no flag: its name is below the name of the country, and its line is "2 servers". In "Pinned", and in a search that finds the city and not its country, it has its flag and "Sweden · 2 servers".
- While the VPN is off, the last choice has a check mark: "Connect" uses it. A closed row has the mark of the place below it, and the spinner of a connect to that place: a country for its city or server, a city for its server (UO-10). After a Quick Connect, "Fastest" keeps the mark while connected. On "Entry relay" the chosen relay has it.
- An arrow opens the servers of a city. A server is a smaller row with one line, one step further in.
- **The pin shows always** on a row that can have it (E12): a city on "Exit", a relay on "Entry relay". An empty pin is quiet, a full pin has the colour of the app. The context menu and Command-D pin too.
- The row draws the pointer and the selection itself, in the colour of the app.
- The bar above the list has the fill of the window, so no row shows behind it.

## 0.5 Account

After the account page of Ombra Android.

1. **The status card**: symbol and heading of 7.1 (17 pt, in the colour of the status), the text, "Paid with: {funding}", and one line with "Checked {time}" at the left and "Refresh" (Command-R) at the right. An error of "Refresh" has the place of the time.
2. **"On obscura.com"**: "Manage Payments", one button as wide as the column, prominent when 7.1 says so. Then the row "WireGuard® Configurations". Below both the link note, because both open a page with the number.
3. **"Account Number"**: the number, "Show" or "Hide", "Copy". Below it the number note, or "Copied. The clipboard clears in a minute." while it is true.
4. **"On this Mac"**: the row "Log out". Then, in its own card, "Delete Account" in red. Each row has one line that says what it does.

The text of an account that is not mine has the place of the button.

## 0.6 Settings

After the Settings screen of Ombra Android. **The overview:**

| Card | Rows |
|---|---|
| "VPN" | "Protocol": "Stealth, with padding", "Speed, MTU 1280" or "TCP/TLS". "DNS Settings": "Obscura DNS", "Obscura DNS, 2 block lists" (with ", not used now" while the exit in use does not have the lists), "Installed DNS profile" or "Custom: 9.9.9.9 and 1 more". "Hosting Providers": "All providers" or the hosting mark, or in red "No server fits these rules now." "Leak Prevention": the lock text while the VPN is wanted (red if broken), else "On while connected", "Kill switch", "Strict mode" or "Kill switch and strict mode". "Allow local network access": a switch, with the full text of 8.5, because its second sentence is a warning, or with the state text of 8.5 |
| "App" | "Launch Ombra at login" and "Automatically connect at launch": switches with one line. "Appearance": the segmented control of 8.6. "Advanced": "WireGuard key, relay host". "Help": "Trouble, diagnostics, speed test tips". "About Ombra": "Version {version}, who sees what, licences" |

**The pages.** Each has its name as a title and the line `chevron.left` "Settings" (Command-[) at its top. A fix or a menu item that names a part opens its page. An error of "Change Both" opens the page of the hosting rules, which shows it (UO-7).

| Page | Content |
|---|---|
| Protocol | One card with the three protocols as choices with their texts of 8.3. "Stealth": the two switches with their texts, off with another protocol ("These work only with Stealth."). "Speed": the MTU slider of 8.7, off with another protocol ("This works only with Speed.") |
| DNS Settings | One card with the three choices and their texts of 8.2. Below it only the controls of the chosen one: "Block lists" with six switches, or the address list. The note about a DNS profile, and a row "Learn more about DNS settings" that opens the browser |
| Hosting Providers | The switch of 8.8 with its text, or with the reason why it is locked. One card for each hop, with its name and its sum as the title, and one switch for each company |
| Leak Prevention | The result of the lock with its symbol and its detail: green only for a lock that passed its test, red for a broken one, else quiet (UO-2). Then the kill switch and strict mode with their texts of 8.4 |
| Advanced | "WireGuard® key": "Automatic new key" and "Rotate WireGuard® key". "Relay SNI host" |

## 0.7 Help and About

Pages behind their rows in Settings, in cards.

- Help: "Having trouble?", "Diagnostics" (a row with "Save…", and "Keep detailed logs"), "If this Mac has no internet", "Speed test tips" (closed), then the two links as rows.
- About: the icon (84 pt), the name and the version. A card with the line about the independent app and the line about updates. "Who sees what" as three rows. "Links" and "Support the Ombra developer" as rows that open the browser, and "Open Source Licences".

## 0.8 The status menu, and the pages G4 and G5

- **The status menu has no "Live Usage"** (E11). 5.2 item 9 is gone. The icon keeps its arrows (5.1), and Connection has the numbers.
- G4 is one column of 400 pt in the middle of the window: icon, name, "A private client for the Obscura VPN."; the number field and "Log In" with the same width; a line with "New to Obscura?"; "Create an Account" or "Start Trial"; the check box of the referral with its text; the legal line; "Having trouble? Save Diagnostics…"; the line about the independent app. The three facts of the left column are gone.
- G5 has larger words. Its content stays.

---

# Part 1. The decision

> Revision 2026-12-25: part 0 replaces the sidebar and the layout of each page of this decision with the style of Ombra Android. The words of the states and the keys stay. The status menu lost "Live Usage".

**Winner: `familiar-first`, with the surfaces of `mac-native`.** One window with the six official sections in the official order, and a real status menu with the official rows. The route, the lock, the notices and the toolbar come from `mac-native`. Some keys and rules come from `menu-bar-first`.

## 1.1 Scores

1 is bad, 5 is good. The weight follows the goal order of E1: honest states serve goal 1, the official experience is goal 2, the extras are goal 3.

| Criterion | Weight | familiar-first | menu-bar-first | mac-native |
|---|---|---|---|---|
| (a) An official user feels at home | 3 | **5** Same map, same menu, same words. None of the five daily tasks gets longer | **3** The status menu, which people use most, becomes a dense panel. The window keeps the map | **4** The words stay, but Settings, Help and About open other windows, and Location has no status |
| (b) Each extra has a place, the daily view stays calm | 2 | **4** Each extra is beside the official control. The path picture is the only sign of the relay | **3** The relay is always in view, but one 360 x 560 panel holds seven blocks | **5** Four route rows, and each row has a function |
| (c) A real macOS 27 app by the Mac rules | 1 | **3** Native parts, but glass below content, an own stop strip, and no `Settings` scene | **3** An own list with own arrow keys and an own highlight in a panel | **5** System parts only, `Settings` scene, toolbar |
| (d) Honest states, Disconnect near | 2 | **5** One state table for all surfaces, a stop control in each section. One error, see 1.3 | **4** Good table, but two controls for one action and one text that promises too much | **4** Good table. Three of the four windows have no Disconnect button, only the key |
| (e) Small to build and to keep | 1 | **4** One window, about 4,700 lines | **2** About 4,900 lines, and the search field of the panel is the largest risk | **3** About 4,700 lines, four windows and an inspector |
| (f) Quiet, functional, the taste of the owner | 1 | **4** Calm, but too many cards | **3** Dense | **5** No decoration |
| Sum without weights | | 25 | 18 | 26 |
| **Sum with weights** | | **44** | **31** | **43** |

The first and the last concept are nearly equal. Without the weights, `mac-native` is one point in front. So the result is a merge, not a copy of one concept.

## 1.2 The five most frequent tasks, walked again

Clicks. In a real menu, a submenu opens with the pointer, so "3" in the menu is in practice 2 clicks and one movement.

| Task | Official | familiar-first | menu-bar-first | mac-native | This concept |
|---|---|---|---|---|---|
| 1 See if it is on, and where | 0, city 1 | 0, 1 | 0, 1 | 0, 1 | 0, 1 |
| 2 On or off | menu 2, window 1 | 2, 1 in each section | 2, 1 in each section | 2, 1. In Settings, Help and About only the key | 2, 1 in each section |
| 3 VPN after a login | 3 | 3 | 3 | 3, or 4 if Settings opens on another tab (not tested) | 3 |
| 4 Pinned or last place | menu 3, window 2 | 3, 2. The last place: 1 | 2, 2 | 3, 2. The last place: 1, but a click on the wide control connects, and the official one opens the list | 3, 2. The last place: 1 |
| 5 Quick Connect | window 1, menu 3 | 1, 3 | 1, 2 | 1, 3 | 1, 3 |

The gain of `menu-bar-first` in tasks 4 and 5 is one pointer movement. It costs the native menu.

## 1.3 What came in, what went out

From `mac-native`:
1. The route is four rows. Each row has a function, as on Android (OF-11). It replaces the horizontal path card.
2. The lock is a small button on the row "This Mac", not a third line of the headline.
3. The state and the stop button are in the toolbar of each section except Connection. This replaces the stop strip of the sidebar and the status card of Location.
4. "Traffic is protected." shows only if no connection from before the connect is open. `familiar-first` showed it with old connections open, against EX-60 and O-11.
5. The log-in page has two columns. One column does not fit in 600 pt.
6. A service fault uses the service page. So Settings and Account need no recovery mode.
7. "Quit and Disconnect" is also in the app menu, for a user who hides the menu bar icon.

From `menu-bar-first`:
1. Keys for the entry relay and for a pin (Command-E, Command-D).
2. "Any city in Sweden" as the text of a country row.
3. A Disconnect without an answer for 15 s points to the ways out.
4. The account number leaves the app only in the section Account.

New, in none of the three:
1. After "Disconnect to Sign In", a notice says what to do next (4.3). Without it, the hint goes away with the state "connecting".
2. If the lock does not work, no text says that traffic waits (3.2).

Removed: the glass status card of Location, the stop strip, the inspector, the split button, the panel of the menu bar, the extra windows, tabs in Settings, "Settings…" in the status menu.

## 1.4 For the lead to write down

| # | Point | Reason |
|---|---|---|
| 1 | **Difference from the Mac rules**: Settings is a section of the window, not a `Settings { TabView }` scene. Command-comma opens the section. Write it in the project `CLAUDE.md` | The official app has it there, and the owner asked for the most similar experience. One window also keeps one meaning for "Close Window". The project already uses one form without tabs (DESIGN §8.4, UX-19) |
| 2 | The status item is AppKit (`NSStatusItem`, `NSMenu`), not `MenuBarExtra` | The official app has a real menu. The Mac rules permit AppKit for the status item |
| 3 | The word in the menu for a Mac without a network is "Offline", not "Not Connected" | The switch is off then (EX-63), and a switch that does nothing must say why. "Offline" is the official word in Location (SC-9) |
| 4 | Green has a new rule (3.3) | DESIGN §8.5 keeps green for "Protected", and that headline is gone (E5) |
| 5 | The app stores five small values (13). DESIGN §8.2 says "no preference" | C.4 of the spec. None has an effect on security |

---

# Part 2. Scenes, window, life of the app

## 2.1 Scenes

| Scene | What | API |
|---|---|---|
| Main window | One `Window("Ombra", id: "main")`. First size 920 x 700, smallest 860 x 600 (0.2). macOS keeps size and position: `setFrameAutosaveName`, after SwiftUI set its first size (AP-20) | `.defaultSize`, `.windowResizability(.contentMinSize)`, `.defaultLaunchBehavior(.suppressed)`, `.restorationBehavior(.disabled)` |
| Status item | `NSStatusItem` with an `NSMenu` (part 5). It exists from the start to the end of the app | AppKit |
| Alert before the start | `BundleCheck` (DESIGN §8.2) stays: an unknown key in `Info.plist` shows one alert, then the app ends | `NSAlert` |

No other window. No `Settings` scene, no `MenuBarExtra`, no URL scheme, no App Intents, no AppleScript.

## 2.2 When the window opens

| Event | Window | Dock icon |
|---|---|---|
| Start by hand (Finder, Spotlight, `open`), first or later | Opens on Connection, or on a gate page (2.4) | Yes |
| Start as a login item (`keyAELaunchedAsLogInItem`) | No window | No |
| Open again from Finder, Spotlight or the Dock, or a second start | Comes to the front. If it was closed: on Connection | Yes |
| "Open Ombra" in the menu | The same | Yes |
| "More Locations…" | On Location | Yes |
| "Save Diagnostics…" in the menu | No window, only the save panel | No change |
| Account row of the menu, "Manage Account" | On Account | Yes |
| A click on the lock line of the menu | On Connection | Yes |
| `accountExpired` during a connect | On Account, one time for each connect (EX-76) | Yes |
| A click on a notification | On Connection | Yes |
| The daemon becomes silent, or a problem starts | No window. The icon has its mark | No change |

- `LSUIElement` is true. The app sets `.regular` before the window opens and `.accessory` after it closes. Call `NSApp.activate()` after the change.
- A second process ends itself and opens the first one (EX-19).

## 2.3 When the window closes and when the app ends

| Way | Window | App | VPN |
|---|---|---|---|
| Red button, Command-W, Command-Q ("Close Window") | Closes, the Dock icon goes | Stays | Stays |
| "Quit and Disconnect" (status menu, app menu) | Closes | Ends after the disconnect | Off |
| "Quit" of the Dock, log out of macOS, force quit | Closes | Ends | Stays |

"Quit and Disconnect": send `disconnect`, wait for the answer for 5 s at most, then end. If the problem is `unlockFailed`, the app stays and opens the window on Connection. If there is no session with the daemon, ask: "The Ombra service does not answer, so Ombra cannot disconnect." with "Quit" and "Cancel". Ask too if the session ends during the wait, or if a `connect` without an answer blocks the disconnect for 5 s: the app cannot know then that the VPN is off.

`applicationShouldTerminateAfterLastWindowClosed` gives false.

## 2.4 What the window shows (root)

The first row that is true wins. Rows G1 to G5 have no tabs and no toolbar items, and the window title is "Ombra".

| Page | Condition |
|---|---|
| G1 Loading | No state of the daemon, less than 15 s |
| G2 Service | No answer for 15 s, or the problem `serviceFault` |
| G3 Open at Login | "The login question was asked" is not stored |
| G4 Log in | `account.loggedIn` is false |
| G5 New account | `account.newAccount` and `account.mine` are true |
| Main | All other cases: the tabs and a section |

**The state bar** (AP-14). G3, G4 and G5 have no toolbar and no notice. So a line above the page has a small moon, the headline and the second line of 3.1, and the main button, while this button is "Disconnect", "Cancel Connecting" or "Disconnecting". So Disconnect is one click away on each page while the VPN is wanted: G2 has its own button. Examples: "Connecting to Gothenburg. Internet traffic waits until the VPN is up.", in row 6 "The VPN is on, but there is no login. Log in, or disconnect.", in row 5 "The lock did not open. Press Disconnect again, or restart this Mac."
- A text of 4.3 that is also in the status menu (notices 1 to 4) comes in place of the second line. While the VPN is off, it stands alone and without a button (AP-16).
- With notice 1, the bar also has "Open Help". It opens a popover with the ways 2 and 3 of 9.1, because the section Help is behind the page.

`account.mine` means: this user of the Mac logged in to the account (DESIGN §7.3). Another user of this Mac sees the state and Disconnect, but never the page with the number.

After a gate page goes away, the last section comes back.

## 2.5 Main: tabs and toolbar

0.2 has the layout: four tabs and the main action. The sections and their keys:

| Section | Tab | Key |
|---|---|---|
| "Connection" | yes | Command-1 |
| "Location" | yes | Command-2 |
| "Account" | yes, with the dot of 2.6 | Command-3 |
| "Settings" | yes | Command-4, Command-comma |
| "Help" | no: Settings, the main menu, a fix | Command-5, Command-? |
| "About" | no: Settings, the main menu | Command-6 |

So Disconnect is one click away in each section: the main button of Connection, or the round button of the toolbar.

## 2.6 Badge on "Account" (EX-34)

The first row that is true wins. 0.2 has the two places of the badge. The account row of the menu (5.2 item 8) uses the same order.

| Condition | Text | Colour |
|---|---|---|
| `active` is false | "expired" | red |
| `renews` is true, or `until` is null, or more than 10 days are left | none | |
| less than 1 day | "exp. today" | red |
| 1 to 3 days | "exp. in {n}d" | red |
| 4 to 10 days | "expires soon" | yellow |

---

# Part 3. The state table

One table (`Wording`) gives the words for Connection, the toolbar, the menu, the icon and VoiceOver. The official app has up to three texts for one state (SC-9). Ombra has a headline for the page and a short form for all other places.

`wanted` means: `phase` is not `off`. `{place}` is the city, the country ("Germany"), or the city of the chosen server.
`{choice}` is the same, but one chosen server always has its name: "Gothenburg, se-got-wg-002". Each control that shows a choice uses `{choice}`, so that one server never looks like the full city (XP-8).

## 3.1 States

The first row that is true wins.

| # | Condition | Headline | Second line | Short form | Icon | Main button |
|---|---|---|---|---|---|---|
| 1 | No state, less than 15 s | page G1 | | "Checking..." | ring, or crescent if the last wish was on | none |
| 2 | No answer for 15 s | page G2 | | "No answer from the Ombra service" | the same with ! | none |
| 3 | `serviceFault` | page G2 | | "Service fault" | the same with ! | page G2 |
| 4 | `disconnect` sent, no result yet | "Disconnecting" | "Ombra removes the routes and opens the lock." | "Disconnecting..." | wanes | "Disconnecting", off |
| 5 | `unlockFailed` | "The lock did not open" | "Press Disconnect again, or restart this Mac." | "The lock did not open" | crescent with ! | "Disconnect" |
| 6 | Logged out, wanted | page G4 | | "Log in, or disconnect" | ring with ! | page G4 |
| 7 | Logged out | page G4 | | "Not Connected" | ring | page G4 |
| 8 | Off, `account.active` is false | account text (3.4) | account text (3.4) | "Not Connected" | ring with ! | "Manage Account" |
| 9 | Off, not `online` | "Offline" | "Ombra needs a network with IPv4 to connect." | "Offline" | ring | "Quick Connect", off |
| 10 | Off | "Not connected" | "This Mac uses the internet without the VPN." | "Not Connected" | ring | "Quick Connect" |
| 11 | Connecting, and a problem that a retry cannot fix (4.4) | "Cannot connect" | "Internet traffic waits. Do the step below, or cancel." | "Cannot connect" | crescent with ! | "Cancel Connecting" |
| 12 | Connecting, not `online` or `noInternet` | "Offline" | "Ombra connects when the network is back." | "Offline" | crescent, still | "Cancel Connecting" |
| 13 | Connecting after an own `connect` while connected | "Changing location to {place}" | "Internet traffic waits until the new exit works." | "Connecting..." | waxes | "Cancel Connecting" |
| 14 | `reconnecting` | "Reconnecting to {place}" | "Internet traffic waits until the VPN is back." | "Reconnecting..." | waxes | "Cancel Connecting" |
| 15 | Connecting | "Connecting to {place}", or "Connecting to Obscura" for a Quick Connect | "Internet traffic waits until the VPN is up." | "Connecting..." | waxes | "Cancel Connecting" |
| 16 | Connected, and the problem `otherVpn` | "Another VPN is on" | "The traffic of this Mac does not use Ombra now." | "Another VPN is on" | crescent with ! | "Disconnect" |
| 17 | Connected, `lock` is `ok`, no old flows, no problem | "Connected to {place}", green | "Traffic is protected." | "Connected to {place}" | full | "Disconnect" |
| 18 | Connected, `lock` is `ok`, old flows, no problem | "Connected to {place}", green | "Traffic uses the VPN." | the same | full | "Disconnect" |
| 19 | Connected, `lock` is `off` (no test result yet), no problem | "Connected to {place}" | 3.2 | the same | full | "Disconnect" |
| 20 | Connected, all other cases: `lock` is `broken`, or a problem | "Connected to {place}" | 3.2 | the same | full, with ! while a notice shows (5.1) | "Disconnect" |

A `connect` that waits for its answer counts as "connecting" with its new target at once, so rows 13 and 15 show directly after the click. An error in the answer brings the old row back and shows the notice 2 of 4.3.

Row 13: "changing" is known to the app only (C.3). It ends at `connected` with the new target, or at `off`. If a Quick Connect changes the exit, `{place}` is "Obscura".

## 3.2 Rules that keep the words true

- No text says "protected" outside row 17 (E5, EX-60).
- **Traffic waits.** The second line of rows 11 and 13 to 15 says that internet traffic waits. This is not sure if the lock does not work. So with `lock` = `broken`, or with `setupFailed` and a `lock` that is not `ok`, the second line of these rows is: "Until the VPN is up, this Mac can use the internet without it."
- **Second line of rows 19 and 20**, first match:

| Condition | Text |
|---|---|
| `lock` is `broken` | "The VPN is on, but nothing stops leaks." |
| `lock` is `off`, and the problem is `dnsFailed` or the DNS choice is `system` | "The VPN is on, but names can go outside it." |
| all else | "Traffic uses the VPN." |

- **Another VPN** (XP-1). "Connected to…" and "Traffic uses the VPN." never show with `otherVpn`. Row 11 with `otherVpn` has the headline, the second line and the short form of row 16, because the traffic does not wait then.
- "Routing only" shows only while `phase` is `connected`. In each other phase there is maybe no route, and the words are "Leak lock does not work" (SE-10).
- "Local network blocked" shows only with `lock` = `ok`.
- Row 10 for 10 s at most after a start or a log in, while `account.checked` is null and the Mac is online: the second line is "Validating Account...". "Quick Connect" stays on (EX-64).
- The state never shows an old value: a lost session goes to G1.

## 3.3 Colours of the headline and the large moon

| Rows | Colour |
|---|---|
| 17, 18 | green |
| 5, 11, 16 | red |
| 13, 14, 15 | orange for the moon, normal text for the headline |
| all others | normal text |

Colour is never the only sign: the words and the shape of the moon change too.

## 3.4 Account texts for row 8

| `plan` | Headline | Second line |
|---|---|---|
| `notStarted` | "Top-up or subscribe to start using Obscura" | none. With `freeMonth`: "You have a referral. Top-up or subscribe and get a second month for free." |
| `expired` | "Your account has expired" | "Top-up or subscribe to continue using Obscura." |
| `paymentFailed` | "Account expired due to failed payment" | "Top-up or subscribe to continue using Obscura." |

## 3.5 Main button

| Label | Look | Enabled | Sends |
|---|---|---|---|
| "Quick Connect", symbol `bolt.fill` | prominent, orange | `online`, and no `connect` or `disconnect` waits | `connect {"exit":{}}` |
| "Cancel Connecting" | glass | always | `disconnect` |
| "Disconnect" | glass | always | `disconnect` |
| "Disconnecting" | glass | never | |
| "Manage Account" | prominent | always | opens Account |

- Key: Command-Return in the window. In the open status menu, the same key is the switch row (5.3), which uses the last used choice.
- The button never moves. After a click it is off for 0.5 s at least and until the state agrees, 5 s at most (DESIGN §8.2). So a double click cannot connect and disconnect. A key that the user holds is one command.
- A login, a `set` or a `refresh` that waits does not turn it off.

---

# Part 4. Section Connection

One centred column in a `ScrollView`. The page scrolls only if it does not fit. The main button and all controls above it never move.

```
                       ( moon, 56 pt )
                  Connected to Gothenburg                 title, semibold
                   Traffic is protected.                  callout, quiet
                 [      Disconnect      ]                 320 x 36
                 or change location to                    caption, quiet
                 [ SE Gothenburg       v ]                320 x 28

   (notice, only when it is necessary)

  +--------------------------------------------------------------+   480 to 560 pt
  |  laptop   This Mac                          (lock) Leak lock on |   4 rows of 40 pt
  |    |                                                         |
  |   DE      Entry relay · sees your IP address               >  |
  |    |      Frankfurt, Germany                                 |
  |   SE      Exit · sees your traffic        [Another Server] >  |
  |    |      Gothenburg, Sweden · se-got-wg-001 · Mullvad VPN   |
  |  globe    Internet                       Check my Connection  |
  |--------------------------------------------------------------|
  |  Download    Upload     Latency    Protocol   Current Session |   52 pt
  |  1.2 MB/s    84.0 KB/s  28 ms      Stealth    00:12:39        |
  +--------------------------------------------------------------+
```

## 4.1 Header

> Revision 2026-12-25: 0.3 has the layout of this section. Its rules and its texts stay, where 0.3 does not say something different.

1. **Moon**, 56 pt, the shape of 3.1. Hidden for VoiceOver.
2. **Headline**, `.title.weight(.semibold)`, one line, `.accessibilityAddTraits(.isHeader)`.
3. **Second line**, `.callout`, quiet, one line. The line keeps its height when it is empty.
4. **Main button** (3.5), 320 x 36 pt.
5. **Location row**, 320 pt wide. It keeps its height in each state.

| State | Caption | Controls |
|---|---|---|
| Off, account has time or is not known | "or connect to" | location menu 232 pt, "Connect" 80 pt |
| Offline | "or connect to" | both off |
| Connected | "or change location to" | location menu 320 pt |
| Connecting to a place, changing, reconnecting | none | location menu 320 pt with the target, off |
| Quick Connect runs, disconnecting, account without time | none | hidden, the space stays |

- **Location menu** (`Menu`): label with flag and `{choice}`. First match: `target` (for Quick Connect: the connected exit), `lastChosen`, first pin, "Select Location". A quiet "Last chosen" stands at the right, if it is the last chosen place and the VPN is off.
- Content: header "Pinned" with the pins in the order of pinning; header "Last chosen" with one item, if it is not a pin; one submenu for each continent with "{city}, {country}"; "More Locations…". With an empty list: "Loading Locations..." (off) while a request runs, else "No exit servers found" (off, AP-24).
- A click on a place connects, or changes the exit, at once: `connect {"exit":{"country","city"}}`. The connected city has a check mark and does nothing. One exception: if the running choice is one server, the click sends the city, so the user can go back to all servers of it.
- **"Connect"** sends `connect` with the shown place. The last chosen place can be a country or a server: then this choice goes out. Off without a place.
- If a list is empty when this page opens, also from another section, the app sends `refresh {"what":"lists"}` (XP-19).

## 4.2 Route card

> Revision 2026-12-25: 0.3 has the layout of this section. Its rules and its texts stay, where 0.3 does not say something different.

`glassPanel(cornerRadius: 12)`. The first column (28 pt) has the symbol or the flag, and a 2 pt line that joins the rows: green in rows 17 and 18 of 3.1, orange while connecting, dashed and quiet while off and in row 16.

| Row | First line | Second line | At the right |
|---|---|---|---|
| `laptopcomputer` | "This Mac" | "No internet connection" in red when not `online`. "Local network blocked" when `lan` is off or strict mode is on, and `lock` is `ok`. Else none | lock button (below), only while wanted |
| Flag, or `gauge.with.needle` | "Entry relay · sees your IP address" | Connected: city, country of `tunnel.relay`. Else the choice: "Fastest", a country with "Any city", a city, or the relay name | chevron. The row opens Location on "Entry relay". `.help`: "Choose the entry relay (Command-E)" |
| Flag, or `gauge.with.needle` | "Exit · sees your traffic" | Connected: city, country, server, provider. Connecting: `{choice}` of the target. Off: `{choice}` of the last used choice, or "Chosen when you connect" if it is Quick Connect or none | "Another Server", then a chevron. The row opens Location on "Exit" |
| `globe` | "Internet" | none | "Check my Connection" with `arrow.up.right`, only while connected. Opens `https://obscura.com/check` |
| `server.rack`, orange, below a hairline. Only with a hosting rule (EX-203) | "Different hosting providers", "Different providers, {n} excluded" or "{n} hosting providers excluded". Quiet, `.callout`. `{n}` counts a company one time, also if both hops exclude it | none | chevron. The row opens Settings at "Hosting Providers". `.help`: "Open the hosting provider rules" |

**With a hosting rule** (EX-203), while connected, the second line of the entry relay ends with its hosting company, and the one of the exit has the company in place of the provider: the name of the operator would read as one. A company that is not known is absent. Without a rule the card does not change.

**Lock button** (EX-61), `.callout`, symbol and text:

| `lock` | Symbol | Text | Colour |
|---|---|---|---|
| `ok` | `lock.fill` | "Leak lock on" | quiet |
| `off` | `lock.badge.clock` | "Leak lock not tested yet" | quiet |
| `broken`, connected | `lock.open.trianglebadge.exclamationmark` | "Routing only" | red |
| `broken`, each other phase | the same | "Leak lock does not work" | red |

A click opens a popover, 300 pt: "The leak lock stops traffic that tries to leave outside the VPN." Then one sentence: "The last test passed." / "There is no test result yet." / "The leak lock does not work. This network, or a program that binds to Wi-Fi, can take traffic out of the VPN. Ombra tries again." With `oldFlows`: "Connections from before the connect can still be outside the VPN until they end." Then the button "Leak Prevention Settings…", which opens Settings at that section.

**"Another Server"** (EX-94, EX-95), glass, `.help`: "Use another server in this city (Shift-Command-R)".
- Starts from the server in use (`tunnel.exit.id`), else from the one server that the user chose (`target`). So it is there while connected, and also while the chosen server does not answer (XP-7). A choice of a city or a country alone names no server to leave.
- Shows only if the city of this server has two or more servers in the list. It is absent while an own `connect` or `disconnect` waits and while the location changes: then no server is there to leave (AP-27).
- With hosting rules, only the servers that fit the entry relay in use count, or the chosen entry relay (EX-203).
- Next server: all servers with the same `country` and `city`, sorted by `id`; the one after the start; after the last one, the first. Sends `connect {"exit":{"id":"<id>"}}`.
- First use only: dialog "Change the exit server", text "This button connects you to another server in the same city. Websites and services then see a different IP address. Use it when a service blocks the address of your exit. The new server becomes your last used choice.", buttons "Change Server" and "Cancel". "Change Server" stores "explained".

**Session** (EX-68, EX-69), only while connected: five columns of equal width: "Download", "Upload", "Latency", "Protocol", "Current Session". Values from `traffic` and `tunnel.transport`. A dash until a value exists. Rates in decimal units as in MS-29: "B/s", "KB/s", "MB/s", "GB/s"; 100 and more without a decimal, else one decimal.

## 4.3 Notice

One box between the header and the route card. One notice at a time, the first match. It stays until its cause is gone. No message disappears by a timer.

Look: `glassPanel(cornerRadius: 12)`, symbol, text with five lines at most, one or two buttons at the right or below. Red `exclamationmark.triangle.fill` for a problem, quiet `info.circle` for a hint. The first button has Shift-Command-Return.

| # | Condition | Text | Buttons |
|---|---|---|---|
| 1 | `disconnect` has no answer for 15 s | "The service does not answer. Help has the ways out if this Mac has no internet." | "Open Help" |
| 2 | A problem of 4.4, or the error of the last `connect` | 4.4 | 4.4. While the VPN is off, also "Dismiss" |
| 3 | Connecting for 10 s, no problem that shows | "No answer yet. If this network has a sign-in page, disconnect, sign in, then connect again." | "Disconnect to Sign In" |
| 4 | The user clicked "Disconnect to Sign In", until the next connect | "Sign in to the network now, then connect again. If no sign-in window opens, open captive.apple.com in your browser." | none |
| 5 | `lock` is `broken`, wanted | "The leak lock does not work. This network, or a program that binds to Wi-Fi, can take traffic out of the VPN. Ombra tries again." In strict mode, before it: "Strict mode does not hold now." With strict mode or `lan` off, also: "The local network is not blocked." With the DNS choice `system`, also: "Your network can see the names that you look up." | "Leak Prevention Settings…". In default mode also "Dismiss" |
| 6 | Strict mode, connected, `oldFlows` | "Apps that were open can still use your real address. Restart these apps." | "Dismiss" (until the next connect) |
| 7 | Donation (EX-199): the date is past, the user opened this window, no other notice | "Enjoying Ombra? Buy the dev a beer or send a few sats. Sats buy AI tokens for security reviews. Beer buys a happy dev." | "Donate", "Remind Me in 3 Months" |

- "Disconnect to Sign In" sends `disconnect`. It opens no page: one click must not open the lock and a browser together (DESIGN §2.3).
- An error of a command that has another place (Settings, Account) shows there, not here.
- **The error of a `connect` ends** (XP-5) at the next `connect`, `disconnect` or `set` that the service accepts, at a change of `phase` to `connecting` or `connected`, at a change of `online` or the login, or with "Dismiss". A change to `off` comes only from a command, and it can be the result of this error.
- **"Dismiss" of notice 5** is valid until the next connect, or until the lock was `ok` again. The mark on the icon goes away too, and the arrows come back (XP-14). The red words in the route card and in the menu, and the second line, stay. Strict mode has no "Dismiss", because there the user asked for the block.
- **Donation**: the first date is the first start plus 7 days. When the notice shows, the app stores the date plus 90 days at once, so a user who ignores it does not see it at each open (XP-18). It stays until the window closes. "Donate" opens the donation page and stores the date plus 365 days. "Remind Me in 3 Months" closes the notice.

## 4.4 Problems and fixes (EX-72 to EX-75)

"At once": a retry cannot fix it, so the headline is "Cannot connect" while connecting. All other codes show after 5 s of errors. The same text and the same buttons are in the status menu.
"Wanted" and "off" in the first column mean the phase in which the code shows. `{update}` is the sentence of 11.6 for this Mac.

| Code | Shows | Text | Button | Does |
|---|---|---|---|---|
| `accountExpired` | at once | "Your account has no time left." | "Manage Payments". Not `mine`: "Open Account" | opens Account and starts that action |
| `invalidAccount` | at once | "Obscura does not accept this account number. Log out and enter it again." | "Open Account" | opens Account |
| `notLoggedIn` | at once | page G4 | | |
| `noSlotsLeft` | at once | "You cannot have more than five active devices. Disconnect a device, or delete a WireGuard configuration." | "Manage Configurations". Not `mine`: "Open Account" | opens Account and starts that action |
| `tooOld` | at once | "This version of Ombra is too old for the Obscura servers. {update}" | "Copy", or without Homebrew "Open Releases" | copies `brew upgrade ombra`, or opens the releases page through the dialog of 7.4 |
| `unknownExit` | at once | "The location that you chose is not in the server list now." | "Quick Connect" | `connect {"exit":{}}` |
| `noAllowedServer`, another location fits the rules | at once | "No server at the location that you chose fits your hosting provider rules." | "Use an Allowed Location" | the smallest change: a chosen server becomes its city, else Quick Connect or Fastest. `set {"entry":…}`, then `connect`, each only if it changes |
| `noAllowedServer`, else | at once | "Ombra got no server that your hosting provider rules allow." | "Hosting Providers…" | opens Settings at "Hosting Providers" |
| `udpBlocked` | at once | "UDP seems blocked on this network." | "Switch to Stealth" | `set {"transport":"stealth"}` |
| `otherVpn`, off | at once | "Another VPN is on. Turn it off first, also its connect on demand switch." | "Open VPN Settings" | the VPN pane of System Settings |
| `otherVpn`, wanted | at once | "Another VPN took over the connection. Turn it off, also its connect on demand switch. Ombra then continues by itself." | "Open VPN Settings" | the same |
| `lockFailed`, off | at once | "Strict mode is on, and the leak lock does not work. So Ombra did not connect." | "Open Settings" | opens Settings at "Leak Prevention" |
| `lockFailed`, wanted | at once | "The leak lock blocks the VPN itself. Turn strict mode off, or save diagnostics." | "Open Settings", "Save Diagnostics…" | the same; 9.2 |
| `noRelay`, a relay was chosen | 5 s | "Cannot reach the entry relay that you chose." | "Use Fastest Relay" | `set {"entry":{}}` |
| `noRelay`, the hosting rules refuse some relays of the choice | 5 s | "Ombra cannot reach an entry relay that your hosting provider rules allow. This network may block the connection, or it may have a sign-in page." | "Use TCP/TLS", or with TCP/TLS "Hosting Providers…"; "Disconnect to Sign In" | as in the rows around it |
| `noRelay`, TCP/TLS | 5 s | "Cannot reach any relay over TCP/TLS. This network may block VPN traffic, or it may have a sign-in page." | "Disconnect to Sign In" | `disconnect` |
| `noRelay`, all else | 5 s | "Cannot reach any relay. This network may block QUIC (UDP), or it may have a sign-in page." | "Use TCP/TLS", "Disconnect to Sign In" | `set {"transport":"tcpTls"}`; `disconnect` |
| `noInternet`, off | at once | "This Mac has no internet connection. Connect again when the network is back." (the answer to a `connect`) | none | |
| `noInternet`, wanted | row 12 | the headline and the second line say it, no notice | | |
| `apiUnreachable` | 5 s | "Cannot reach the Obscura API. You may be offline, or this network blocks it." | "Disconnect to Sign In", after 10 s of connecting | `disconnect` |
| `apiError` | 5 s | "The Obscura API answered with an error. Ombra tries again." | none | |
| `rateLimited` | 5 s | "Too many requests to the Obscura API. Ombra tries again in a moment." | none | |
| `setupFailed` | 5 s | "Ombra could not set up the tunnel on this Mac. It tries again." | "Try Again", "Save Diagnostics…" | `connect` without `exit`; 9.2 |
| `dnsFailed`, `lock` is `ok` | 5 s | "The tunnel works, but Ombra could not set the DNS of this Mac. It tries again." | "Try Again", "Save Diagnostics…" | the same |
| `dnsFailed`, `lock` is not `ok` | at once, without "Cannot connect" | "Ombra could not set the DNS of this Mac, and no working leak lock is proven. Your network can see the names that you look up. Ombra tries again." | "Try Again", "Save Diagnostics…" | the same |
| `unlockFailed` | row 5 | the second line has the text | the main button | |
| `serviceFault` | page G2 | "The Ombra service has a fault." | "Try Again" | `connect` |
| `saveFailed` | at once | "Ombra could not write to the disk. Free some space, then try again." | none | |
| `other`, one server was chosen | 5 s | "The connection failed. The exit server that you chose may be down. Ombra tries again." | "Another Server" if the city has one, "Quick Connect" | 4.2; `connect {"exit":{}}` |
| `other`, a city or a country was chosen | 5 s | "The connection failed. Ombra tries again. If this goes on, choose a different location." | "Quick Connect" | `connect {"exit":{}}` |
| `other`, else | 5 s | "The connection failed. Ombra tries again. If this goes on, save diagnostics in Help." | "Save Diagnostics…" | 9.2 |
| `other`, the VPN is `off` | at once | "Something went wrong. Try again." | "Save Diagnostics…" | 9.2 |

`signupLimit` belongs to page G4, `invalidValue` to the control in Settings.
Each fix that needs the internet says "disconnect" in its text, or goes through the dialog of 7.4 (XP-2). A test checks each row.

---

# Part 5. Menu bar

## 5.1 Icon

A template image, 18 pt, constant width: the moon of the app icon. The label for VoiceOver and the tooltip are the short form of 3.1, plus the lock text if `lock` is `broken`: "Connected to Gothenburg. Routing only".

| Shape | When |
|---|---|
| ring (outline of the disc) | not connected |
| waxes: crescent, half, gibbous, one step each 0.5 s | connecting, changing, reconnecting |
| wanes: the same in reverse | disconnecting |
| full disc | connected. It says nothing about the lock (EX-35) |
| full disc with an arrow up, down, or both, cut out | connected, and that direction has 10 kB/s or more (EX-37) |
| ! in the ring, the crescent or the disc | the cases of "with !" in rows 2 to 16 of 3.1, and each time a notice 1, 2, 3 or 5 of 4.3 shows. It wins over the arrows |

- With Reduce Motion: a still crescent in place of both movements. After 60 s of connecting, the crescent also stands still, so that a long wait costs nothing.
- The app reads `traffic` each second only while connected, while the display is awake and while the user is at the screen. One loop gives the values to the icon, the menu and the window.

## 5.2 Status menu

> Revision 2026-12-25: item 9, "Live Usage", is gone (0.8, E11). The other items stay.

`NSMenu`, 280 pt wide. A click on the icon opens it. Official order (MS-23).

```
  Ombra                                    ( switch )
  Connected to Gothenburg
  Leak lock on
  ! Cannot reach any relay. This network may block         only with a problem
    QUIC (UDP), or it may have a sign-in page.
  Use TCP/TLS                              Shift-Cmd-Return
  Connect via...                                  >
  Use Another Server in This City          Shift-Cmd-R
  ------------------------------------------------
  Open Ombra                               Cmd-O
  ------------------------------------------------
  Fund your account...                     in 6 days
  Account expires soon
  ------------------------------------------------
  Live Usage
  up    Upload                              84.0 KB/s
  down  Download                             1.2 MB/s
  ------------------------------------------------
  Save Diagnostics…
  v0.2.0
  Quit and Disconnect                      Cmd-Q
```

| # | Item | Shows | Enabled | Action |
|---|---|---|---|---|
| 1 | Switch row (hosted view): "Ombra", the short form of 3.1, a switch at the right | always | not while disconnecting, not in rows 1 and 9 of 3.1 | 5.3 |
| 2 | Lock line, small: "Leak lock on", "Leak lock not tested yet", and in red "Routing only: the leak lock does not work" (connected) or "Leak lock does not work" (each other phase) | wanted | yes | opens the window on Connection |
| 3 | Problem text of 4.3 (rows 1, 2, 3 and 4), four lines at most, with a triangle. In row 11 of 3.1, the second line of the state comes first | when the notice shows | yes, because AppKit dims each item that is off. It has no action: a click only closes the menu | |
| 4 | The buttons of that notice, as menu items | when the notice has buttons | as in 4.3 | as in 4.3. "Copy" is "Copy Command". A button that needs the window opens it. "Dismiss" is not in the menu |
| 5 | "Connect via...", symbol `globe` | always | logged in, `online`, account with time, not disconnecting | submenu 5.4 |
| 6 | "Use Another Server in This City" | as "Another Server" in 4.2 | yes | the same. At the first use the window opens with the dialog |
| 7 | separator, "Open Ombra" (Command-O), app icon | always | yes | opens the window |
| 8 | separator, account row, symbol `exclamationmark.arrow.circlepath`: "Fund your account..." with "Account expires soon" and "in {n} days", "in 1 day" or "in < 1 day"; or "Account is expired" in red | 10 days or less and not `renews`, or `active` is false. Never while logged out or in the creation flow | yes | opens the window on Account |
| 9 | separator, header "Live Usage", rows "Upload" and "Download" (hosted view) | always. 0 when not connected | no | |
| 10 | separator, "Save Diagnostics…" | always | with a session | 9.2: only the save panel, the window stays closed |
| 11 | "v{version}" | always | no | |
| 12 | "Quit and Disconnect" (Command-Q) | always | yes | 2.3 |

- All items change while the menu is open. If a list is empty when the menu opens, the app sends `refresh {"what":"lists"}`.
- The menu has no "Settings…", as in the official app (MS-23). "Save Diagnostics…" is at the place of the official "Create Debug Bundle" (XP-16).
- Item 8 uses `subtitle` and `badge` of `NSMenuItem`. Only items 1 and 9 are hosted views. On macOS 27, an image of an item needs `preferredImageVisibility = .visible`.
- The kit makes the rows as a list of values (`MenuRow`), and the menu only draws them. So a test compares the list with this table for each row of 3.1.

## 5.3 Switch row

- The full row is one control. The switch is on only when connected.
- A click while connected, connecting or reconnecting: `disconnect`. A click while off: `connect` without `exit`, which means the last used choice (EX-54). The menu stays open after a click on the switch.
- Logged out: the click opens the window on G4, or sends `disconnect` in row 6 of 3.1. Account without time: opens the window on Account. Rows 2 and 3 of 3.1: opens the window on G2, or sends `disconnect` in row 3 while wanted.
- With the pointer or the arrow key on the row, the second line is italic:

| State | Text |
|---|---|
| connecting, reconnecting | "Click to Cancel" |
| off, last choice is Quick Connect or none | "Connect via Quick Connect" |
| off, last choice is a city | "Connect to {city}, {CC}" |
| off, last choice is a country | "Connect to {country}" |
| off, last choice is a server | "Connect to {city}, {server}" |

If the hosting rules do not allow the last choice with the chosen entry relay, the text names the nearest place that they allow (another server of the city, else Quick Connect), and the click connects to it. "Automatically connect at launch", the row "Exit" while off and "Connect to {choice}" of the main menu use the same place (EX-203).

- The item has the key Command-Return, so the row works without the pointer.

## 5.4 Submenu "Connect via..."

1. "Quick Connect". Sends `connect {"exit":{}}`.
2. Header "Pinned Locations". "{city}, {CC}" for each pin in the order of pinning. Without a pin: "Pinned locations will appear here" (small, off). A pin without a server in the list is hidden.
3. Header "Current Selection" with `{choice}` of the last used choice, if it is not Quick Connect and not a pin.
4. Separator, "More Locations…". Opens the window on Location.

A place that the hosting rules exclude is off (EX-203). A check mark shows the last used choice (`last`). A click connects, or changes the exit. With an empty list: "Quick Connect", then "Loading Locations..." while a request runs, else "No exit servers found" (AP-24), then "More Locations…". The two letters of a country are always upper case.

---

# Part 6. Section Location

```
 toolbar:  Location                       [Disconnect]   (search) Search locations
           Connected to Gothenburg
           [   Exit   |   Entry relay   ]                 tabs, below the toolbar

  Connected
    SE Gothenburg   Sweden                 Current Session 00:12:39
       > Reveal server info
  Last chosen
    CH Zurich       Switzerland            2 servers  >    (pin)
  Pinned
    NO Oslo         Norway                 2 servers  >    (pin.fill)
  Europe
    AT Vienna       Austria                2 servers  >    (pin)
    SE Any city in Sweden                  3 cities · 7 servers
    SE Gothenburg   Sweden      Connected  2 servers  v    (pin)
          se-got-wg-001     Mullvad VPN · Data centre 3 · Tier 1
          se-got-wg-002     Mullvad VPN · Data centre 3 · Tier 1
```

## 6.1 Frame

> Revision 2026-12-25: 0.4 has the layout of this section. Its rules and its texts stay, where 0.4 does not say something different.

- **Tabs** "Exit" and "Entry relay": `Picker` with `.pickerStyle(.tabs)` in a `safeAreaBar`. The section always opens on "Exit". The route row "Entry relay" and Command-E open the other side.
- **Search**: `.searchable(placement: .toolbar)`, prompt "Search locations". Command-F opens Location and puts the cursor in it.
- When the section opens, the app sends `refresh {"what":"lists"}`. The daemon asks the API only if the list is older than 60 s.
- **Reason line** below the tabs, only while the rows are off (EX-88): "Offline. Ombra needs a network with IPv4 to connect.", or the account headline of 3.4 with the button "Manage Account". While disconnecting, the rows are off without a line.

## 6.2 Side "Exit"

> Revision 2026-12-25: 0.4 has the layout of this section. Its rules and its texts stay, where 0.4 does not say something different.

One native `List`, rows of 28 pt.

1. **"Connected"**, only while connected: flag, city, country, "Current Session" with the time. Below it "Reveal server info" (a button with an arrow, closed at each visit; open: "Hide server info"). It is not a `DisclosureGroup`: this makes the list an outline, and all rows move to the right:

| Row | Value |
|---|---|
| "Secured by" | provider, a link to `home` |
| "Node" | server and "({city}, {country})" |
| "Public key" | `tunnel.exitKey`, monospaced |
| | link "Compare the key on the page of {provider}": opens `page`, only if it starts with `https://` |
| "Entry relay" | relay name and "({city}, {country})" |
| "Relay address" | "{address}, port {ports}" or "{address}, ports {ports}" |
| "Transport" | "WireGuard in QUIC", "WireGuard over UDP" or "WireGuard in TCP/TLS" |
| "Your public key" | `tunnel.ownKey`, monospaced |

   All values can be selected and copied.

   **The words "Connected" and "In use"** obey 3.2 as the headline does (AP-15). With `otherVpn`, the header of this part is "Another VPN is on", and no row has "Connected" or "In use". The words in the rows are green only when the headline is green (rows 17 and 18 of 3.1), else quiet. The tooltip of the row in use is the header of this part.
2. **"Last chosen"**: `lastChosen`, one row (a city, a country or a server).
3. **"Pinned"**: the pins in the order of pinning.
4. **Continents** in the order "North America", "Europe", "Latin America", "Asia", "Africa", "Oceania". Then country, then city by name. Mexico is in "Latin America". The continent comes from the region data of macOS, with one more rule for Cyprus, which is in "Europe". A country that macOS does not know goes to the end, below "Other".

| Row | Content | Click sends |
|---|---|---|
| City, below its open country | city, "{n} servers", "Connected" (see above) or a small spinner for the running target, a chevron, pin. In "Pinned" and alone in a search: with its flag and its country (0.4). While connected by the choice of one server, the city of it says "Any server in {city}" in place of the country | `connect {"exit":{"country","city"}}` |
| Country | flag, country, "{n} cities · {n} servers", and a chevron that shows its cities (0.4, E12) | `connect {"exit":{"country"}}` |
| Server, after a click on the chevron | server name (monospaced), "{company} · Data centre {n} · Tier {n}". The hosting company, or the provider when the company is not known | `connect {"exit":{"id"}}` |

- A click on a row connects at once, or changes the exit. The connected city does nothing, except if the running choice is one server: then the click sends the city (XP-8). The row of the server in use does nothing. `.help`: "Click to connect". The row has a highlight with the pointer.
- The chevron of a city shows only with two or more servers. The count shows always. A country and a city are closed at first. The app does not store which one was open.
- **Pin** (`pin`, `pin.fill` in orange): `pin {"side":"exit","place":{"country","city"},"on":…}`. It never connects. `.help` and label: "Pin {city}" or "Unpin {city}". Only cities have it.
- Context menu of a row: "Connect", "Pin Location" or "Unpin Location".
- Rows are off when offline, while disconnecting, or when the account has no time.
- **Hosting rules** (EX-203). A country, city or server that no route can use is off, and its second text ends with "Excluded by your hosting rules". Its pin and its chevron work. The same place is off in the location menu of 4.1 and in 5.4. Such a server or relay row has only its company before these words, if it is known, so that they fit into the line.
- **The question** (EX-203). A place that fits the rules only with another entry relay asks first: "Change the entry relay too?", "Your hosting provider rules do not allow this exit with your entry relay.", then the new choice: "Ombra then uses another entry relay in {city}." or "Ombra then uses the fastest entry relay." Buttons "Change Both" and "Cancel". The app sends `set {"entry":…}`, and after its success `connect`. An error shows below the tabs. If new lists change the answer while the question is open, it asks again.

**Search** (EX-85): text in the city name, city code, country name, country code or server name; no case, no accents. While searching, the parts 1 to 3 hide, the continents stay, and a match on a server name shows this server open. The row of a country shows only if the text matches the country: else its count and its click would mean cities that are not in the result. Then all its cities are below it, and it has no chevron. A city that the search finds without its country has its flag and its country in its line. No match: "No locations found".

**Keys**: Up and Down move the selection and do not connect. Return connects to the selected row, or, while the cursor is in the search field, to the first row that itself matches the text: a full server name connects to this server. Right and Left open and close the cities of a country and the servers of a city. Left on a closed row closes the row above that shows it. Command-D pins or unpins. Escape clears the search.

**No list** (`ContentUnavailableView`): while it loads, a spinner and "Loading Locations...". After an error: "No exit servers found", the text of the error, and "Fetch list of exits", which sends `refresh {"what":"lists"}`.

## 6.3 Side "Entry relay"

> Revision 2026-12-25: 0.4 has the layout of this section. Its rules and its texts stay, where 0.4 does not say something different.

Line below the tabs: "The entry relay sees your IP address, not your traffic. This is a setting for each connect, also for Quick Connect. A change while connected reconnects at once."

1. "Fastest" with "Ombra picks the best one when you connect".
2. "Pinned": single relays.
3. The same tree: country, city, relay. A relay row has the name, the hosting company when it is known, the address and a pin (`pin {"side":"entry","place":{"id"},"on":…}`). A city shows its arrow also with one relay, because only a relay row can have a pin.

A click sends `set {"entry":…}` and does **not** connect. A check mark shows the choice. The relay in use has "In use", with the rules of "Connected" in 6.2. `.help`: "Click to use this entry relay". The rows are on also when offline or without account time. An excluded row and the question are as in 6.2. The question is "Change the exit too?", "Your hosting provider rules do not allow this entry relay with your exit.", then "Ombra then uses another exit server in {city}." or "Ombra then uses Quick Connect." It comes only while the VPN is wanted: else no exit is chosen.

**No list** (XP-19): "Fastest" stays at the top and works. Below it: while the list loads, a spinner and "Loading relays...". After an error: "Ombra has no relay list yet. Fastest always works.", the text of the error, and "Load the list", which sends `refresh {"what":"lists"}`.

---

# Part 7. Section Account

One grouped `Form`, 560 pt wide at most. When it opens, the app sends `refresh {"what":"account"}`.

## 7.1 Status

> Revision 2026-12-25: 0.5 has the layout of this section. Its rules and its texts stay, where 0.5 does not say something different.

Symbol, heading, text; below them "Paid with: {funding}" and "Checked {time}" or the error; at the right "Refresh" (`arrow.clockwise`, Command-R, a spinner while it runs, except when the symbol is a spinner already, AP-29) and "Manage Payments" (prominent with 10 days or less, or without time).

Footer: "Opens obscura.com in your browser. The link holds your account number, so the browser history keeps it."

If `account.mine` is false (another user of this Mac logged in): the line "Another user of this Mac logged in to this account, or a log out did not finish. To use the account number here, log out and log in again." After a log out that failed and a new start of the service, the account belongs to nobody (AN-3). The parts "Account Number", "WireGuard configurations" and "Delete Account" and the button "Manage Payments" are absent. "Refresh" and "Log out" stay (SE-2).

The 17 states (SC-38), with British spelling and without exclamation marks. `{date}` is the long date of the system, and it does not break between two lines. Days are full 24 h blocks.

| `plan` and condition | Symbol, colour | Heading | Text |
|---|---|---|---|
| no data yet, a request runs | spinner | "Loading account information..." | |
| null, online | `questionmark.circle`, red | "Account Info Unavailable" | "Please check again" |
| null, offline | `wifi.slash`, red | "Account Info Unavailable" | "No internet connection" |
| `notStarted` | `exclamationmark.circle`, red | "Top-up or subscribe to start using Obscura" | with `freeMonth`: "You have a referral. Top-up or subscribe and get a second month for free." |
| `expired` | the same | "Your account has expired" | "Top-up or subscribe to continue using Obscura." |
| `paymentFailed`, `store` apple or google | the same | "Account expired due to failed payment" | "Your subscription was not charged successfully. Please update your payment method via the {store} to continue your subscription." |
| `paymentFailed`, stripe | the same | the same | "Your subscription was not charged successfully. Top-up or subscribe to continue using Obscura." |
| `freeTrial` | `gift`, normal | "Free Trial" | "You're on a free trial until {date}. Top-up or subscribe to keep using Obscura after it ends." |
| `renewing` | `checkmark.circle.fill`, green | "Subscription Active" | "Your subscription will renew automatically in {n} days on {date}." (today: "Your subscription will renew automatically today, {date}."). With `extraMonths`: "You have {n} months of extra credit once your subscription ends." |
| `cancelled` | `exclamationmark.circle`, yellow | "Subscription Cancelled" | "You've cancelled your subscription. Your account will remain active until {date}. Top-up or re-activate your subscription to avoid interruptions." |
| `subscriptionAfterTopUp` | `checkmark.circle.fill`, green | "Using top-up until {date}" | "You have a pending subscription which will start automatically once your topped-up time runs out." |
| `expires`, 10 days or more | the same | "Paid Up" | "Your account will expire in {n} days on {date}." |
| `expires`, 5 to 9 days | `clock`, yellow | "{n} days until expiry" | "Your account expires soon on {date}. Top-up or subscribe to continue using Obscura." |
| `expires`, 1 to 4 days | `clock`, red | "{n} days until expiry" | "Your account expires very soon on {date}. Top-up or subscribe to continue using Obscura." |
| `expires`, less than 1 day | `clock`, red | "{n} hours until expiry" | "Your account expires in {n} hours on {date}. Top-up or subscribe to continue using Obscura." |
| `expires`, less than 1 hour | `clock`, red | "{n} minutes until expiry" | "Your account expires in {n} minutes on {date}. Top-up or subscribe to continue using Obscura." |
| `active` | `checkmark.circle.fill`, green | "Account is active" | |

## 7.2 Account Number

> Revision 2026-12-25: 0.5 has the layout of this section. Its rules and its texts stay, where 0.5 does not say something different.

- "Account Number": `XXXX - XXXX - XXXX - XXXX - XXXX`, monospaced, "Show" or "Hide" (`eye`, `eye.slash`), "Copy" (`document.on.document`). The number is a `Text` without `.textSelection`: only the button copies, so a normal Command-C, the context menu and Services cannot go around the clipboard rules (SE-8).
- Footer: "Anyone with this number can use your account. A copy stays on this Mac and leaves the clipboard after a minute."
- After a copy, next to the button until it is cleared: "Copied. The clipboard clears in a minute."
- "Log out".

## 7.3 WireGuard configurations and delete

> Revision 2026-12-25: 0.5 has the layout of this section. Its rules and its texts stay, where 0.5 does not say something different.

- "WireGuard® Configurations" with "Manage Configurations". The same footer as "Manage Payments".
- "Delete Account", red.

## 7.4 Behaviour

- **Touch ID or password** (`LAContext`, `.deviceOwnerAuthentication`) before Show, Copy, "Manage Payments" and "Manage Configurations": one prompt for each visit. "Delete Account" always asks again.
- **A visit ends** when the section or the window closes, when Ombra is no longer the active app, when the display sleeps or the session is locked, and after 2 minutes (SE-9). Then the number hides, and an answer that comes later is dropped. The prompt of macOS can make Ombra inactive for its own time: this does not end the visit. But if Ombra is not the active app 1 s after the answer, the answer is dropped.
- **No prompt possible:** only if `canEvaluatePolicy` gives `passcodeNotSet` before a prompt: this Mac has no password. Then a normal dialog: "Use your account number now?" with "Continue" and "Cancel". After each other error of `canEvaluatePolicy`, after a cancel and after an error of the prompt itself, nothing opens and nothing is deleted (AN-1). An error, not a cancel, shows below the control: "macOS could not ask for Touch ID or your password. {error}" (O-17).
- The app asks for the number with `accountNumber` only after the prompt. It leaves the memory of the app when it hides, and after the copy or the open.
- Clipboard: `.currentHostOnly`, `org.nspasteboard.ConcealedType` and `TransientType`. Cleared after 60 s and at the end of the app, if the content is still the same (`changeCount`).
- **Web pages**: `https://obscura.com/pay#account_id=<number>` and `https://obscura.com/account/tunnels#account_id=<number>`, in the default browser.
- **Each web page of the app opens through one function** (`Navigator.open`, XP-2): these two pages, the help for DNS, the releases, the issues page, the terms, the page of an exit server, the donation links and all others. While `phase` is `connecting`, internet traffic waits, so this function first shows a dialog: "Ombra must disconnect to open this page", "Disconnect and Open", "Cancel" (EX-75). While connected or off, the page opens at once. "Disconnect and Open" waits for a `connect` that runs (AP-18), sends `disconnect`, and opens the page only after the service confirmed that the VPN is off and the lock is open. If the lock did not open, no page opens (AP-17).
- After "Manage Payments": `refresh {"what":"account"}` when the app becomes active, and each 60 s for 10 minutes.
- "Manage Payments" and "Manage Configurations" of 4.4 open this section and start the same action. So there is one code path for the number.
- **Log out** dialog: title "Log out". While wanted: "You are currently connected to Obscura VPN. Logging out will disconnect you and reset preferences." Else: "Logging out will reset preferences." Then "Make sure you saved your account number: you need it to log in again." Buttons "Log out" (red), "Cancel". Sends `logout`.
- **A log out that cannot write to the disk** (`saveFailed`, also after "Delete Account" and "Leave") ends on G4, because the service has no account in memory then. G4 shows a line above the page: "The account number can still be on this Mac. Free some space, then log out again." with "Log out". It stays until a log out works or an account is there (AN-3).
- **Delete** dialog: title "Delete Account", text "Account deletion is permanent."; with `hasCredit`: "You will lose your existing credit."; with `appleActive`: "You must manually cancel your Apple subscription."; "If you log in again, a new account will be created with the same ID." Buttons "Delete Account" (red), "Cancel". Sends `deleteAccount`.
- A failed action shows its text in the same form section: "Failed to log out. {error}", "Failed to delete account. {error}". It stays until the next action.

---

# Part 8. Section Settings

One grouped `Form`, 560 pt wide at most, that scrolls. Each control sends its value at once. There is no Save button. A control is off while its command waits. An error shows below the control: the text of 4.4, or "This value is not permitted." for `invalidValue`.

Order: "General", "DNS Settings", "Protocol", "Hosting Providers" (8.8), "Leak Prevention", "Network", "Appearance", "Advanced". The official group "Experimental" is gone: three of its switches are normal choices in Ombra.

## 8.1 General

> Revision 2026-12-25: 0.6 has the layout of this section. Its rules and its texts stay, where 0.6 does not say something different.

| Control | Default | Sends | Text |
|---|---|---|---|
| Switch "Launch Ombra at login" | the answer of G3 | `SMAppService.mainApp` register or unregister. The app reads the real state when the section opens and when the window becomes active | macOS wants an approval: "macOS needs your approval." A failure: "macOS did not accept the change. Add or remove Ombra in Login Items." Both with "Open Login Items" |
| Switch "Automatically connect at launch" | off | `set {"connectAtLaunch":…}` | "If you last chose Quick Connect, Ombra uses Quick Connect at the next launch. If you last chose a location, Ombra connects to that location." |

## 8.2 DNS Settings

> Revision 2026-12-25: 0.6 has the layout of this section. Its rules and its texts stay, where 0.6 does not say something different.

A help button at the header opens `https://obscura.com/knowledge/dns-options` (`.help`: "Learn more about DNS settings"). Radio group. Each change sends the full `dns` value.

1. "Use Obscura DNS" (default). Six check boxes, all off: "Block ads", "Block trackers", "Block malware", "Block gambling", "Block adult content", "Block social media". Off and grey with another DNS choice; the values stay. If a list is on, the VPN is connected and the provider of the exit is not Mullvad: "The exit in use is not run by Mullvad, so the block lists do not apply now."
2. "Use installed custom system DNS profile": "For a DNS profile that you installed, for example NextDNS. Its queries go through the VPN, except to a server on your local network. Without a profile, names do not resolve while the leak lock works."
3. "Use custom DNS servers": a list with a remove button for each address, a field "IPv4 or IPv6 address" and "Add" (Return). Eight at most. "They replace Obscura DNS. All queries go through the VPN, so a server on your local network cannot answer. The server sees the names that you look up." With an empty list, the app does not send the change yet and says: "Add an address. Until then, Obscura DNS answers." While the second choice still answers, only: "Add an address."
   Errors of the field (rules of `A/ui/settings/Addresses.kt`): "Enter an IP address, not a name", "This address is this Mac itself", "This address points to no server" (also for 255.255.255.255), "A multicast address cannot be a DNS server", "This server is in the list already". New on the Mac (XP-15), for the ranges of DESIGN N4: "A server on your local network cannot answer through the VPN".

Footer: "A DNS profile that is installed on this Mac can win over the other two choices." If a reliable test exists (O-13), a notice replaces this line when it is true.

## 8.3 Protocol

> Revision 2026-12-25: 0.6 has the layout of this section. Its rules and its texts stay, where 0.6 does not say something different.

Radio group, `set {"transport":…}`. The two switches are indented below "Stealth" and off with another protocol: "These work only with Stealth."

| Control | Default | Text |
|---|---|---|
| "Stealth" (`stealth`) | selected | "WireGuard inside QUIC, as web traffic uses. Many firewalls let it pass, but a network that inspects traffic closely can identify it. Slower than Speed." |
| Switch "Enable packet padding" (`padding`) | on | "Gives all packets that this Mac sends the same size. Packets from the relay keep their sizes. Uses more upload bandwidth." |
| Switch "Small MTU compatibility" (`smallMtu`) | off | "For networks that drop large packets. Lowers the speed a little." |
| "Speed" (`speed`) | | "Plain WireGuard over UDP. The fastest, but networks can see and block it and can tell which exit server you use. The relay cannot check that packets come from you. It uses a device slot while connected." |
| "TCP/TLS" (`tcpTls`) | | "For networks that block UDP. The slowest: use it only when the other two fail." |

Footer: "A change while connected reconnects at once. Ombra never changes the protocol by itself."

## 8.4 Leak Prevention

> Revision 2026-12-25: 0.6 has the layout of this section. Its rules and its texts stay, where 0.6 does not say something different.

First row: the lock text of 4.2 with its symbol, or while off: "The leak lock comes on when you connect."

| Control | Default | Sends | Text |
|---|---|---|---|
| Switch "On demand kill switch" | off | `set {"killSwitch":…}` | "If the VPN is on when this Mac restarts, it comes back by itself, before Ombra opens. Until it is up, this Mac can be without internet. With FileVault, macOS can use the network before you enter your password." If "Launch Ombra at login" is off, also: "Ombra does not open at login, so after a restart this Mac can be without internet and without the Ombra icon." |
| Switch "[Unstable] Enable Strict Leak Prevention" | off | `set {"strict":…}` | "Blocks new connections outside the VPN, also to the local network: printers, shares and AirDrop stop. A connect needs a leak lock that passes its test. It works only while the VPN is on: after a restart, connect again, or use the kill switch." While it is on and `lock` is `broken`, first: "Strict mode does not hold now." (AP-19). After `lockFailed` the switch goes back: "The leak lock did not pass its test, so strict mode stays off." |

"[Unstable]" goes away after the test O-10.

## 8.5 Network

> Revision 2026-12-25: 0.6 has the layout of this section. Its rules and its texts stay, where 0.6 does not say something different.

| Control | Default | Sends | Text |
|---|---|---|---|
| Switch "Allow local network access" | on | `set {"lan":…}` | "Printers, shares and AirPlay work while the VPN is on. Devices on this network can also reach this Mac: turn this off on a network that you do not trust." With strict mode it is off and grey. First match for its text: strict mode or `lan` off, wanted, and `lock` is `broken`: "The leak lock does not work, so the local network is not blocked." Strict mode: "Strict Leak Prevention turns this off." |
| Button "Rotate WireGuard® key" | | `rotateKey` | "The next connect uses the new key." After success "Rotated" with a check mark for 2 s |
| Pop-up "Automatic new key": "Every 30 days", "Every day", "At each connect" | 30 days | `set {"keyAge":30\|1\|0}` | "While the exit server sees the same key, it can link your sessions. A tunnel that stays up keeps its key." |

## 8.6 Appearance

> Revision 2026-12-25: 0.6 has the layout of this section. Its rules and its texts stay, where 0.6 does not say something different.

Segmented control "Light", "Dark", "System". Default "System". The app stores it. Command-J changes between light and dark.

## 8.7 Advanced

> Revision 2026-12-25: 0.6 has the layout of this section. Its rules and its texts stay, where 0.6 does not say something different.

A `DisclosureGroup`, closed at each visit.

| Control | Default | Sends | Text |
|---|---|---|---|
| Slider "Tunnel MTU for Speed", 1280 to 1420, steps of 10, value at the right | 1280 | `set {"speedMtu":…}` when the user lets go | "Larger packets are faster. If pages stall, go back to 1280." Off without Speed: "This works only with Speed." |
| Field "Relay SNI host", prompt "Default" | empty | `set {"sniHost":"…"}` with Return. An empty field sends `""`, the default | "The name that the relay connection shows to the network. For networks that block Obscura. A change reconnects." Error: "Enter a host name, for example cdn.example.org" |

## 8.8 Hosting Providers

> Revision 2026-12-25: 0.6 has the layout of this section. Its rules and its texts stay, where 0.6 does not say something different.

New with EX-203, between "Protocol" and "Leak Prevention". The rules and the words are those of Ombra Android. Each change sends the full `hosting` value.

| Control | Default | Text |
|---|---|---|
| Switch "Different providers for entry and exit" | off | "Ombra uses an entry relay and an exit at different hosting providers. The connection can be slower." Locked: "Not possible now: no entry relay and exit with different known providers" |
| `DisclosureGroup` "Entry relay", closed at each visit, at the right "All providers" or "{n} excluded". One check box for each hosting company of the relay list, by name | all on (= the hop can use it) | At the right "{n} relays". Locked: "Needed: no route is left without it". Below: "{n} relays have no known provider. Ombra does not use them while a rule applies to the entry relay." |
| `DisclosureGroup` "Exit", the same for the exit list | all on | "{n} servers", and the same with "exit" |

- **Nobody can exclude all providers.** A stricter rule is possible only when a route stays: an entry relay and an exit that fit the rules. If the last route would go away, the control is off with its reason. A looser rule is always possible.
- **A rule that needs another location asks first:** "Change your location too?", for each side that changes "Your chosen exit does not fit this rule." or "Your chosen entry relay does not fit this rule." and the new choice as in 6.2 and 6.3. Buttons "Change Both" and "Cancel". A chosen server becomes its city, else Quick Connect or Fastest. The exit counts only while the VPN is wanted: else no exit is chosen.
- An excluded company stays in its list also without a server, so that the user can allow it again.
- Without one of the two lists, a stricter rule is not possible: "The server lists are not loaded yet. You can add a rule when they are here."
- If new lists leave no route, the first row says "No server fits these rules now.", with "Allow All Providers".

Footer: "Each server is in the data centre of a hosting provider. A provider that hosts your entry relay and your exit can see the two ends of your connection. The provider names come with the app. They are made from public data when a version is released and can be out of date."

---

# Part 9. Sections Help and About

## 9.1 Help

> Revision 2026-12-25: 0.7 has the layout of this section. Its rules and its texts stay, where 0.7 does not say something different.

Grouped `Form`, 560 pt at most.

1. **"Having trouble?"** "If a connect fails:" 1. "Try Quick Connect." 2. "If the network has a sign-in page, disconnect, sign in, then connect again." 3. "Use TCP/TLS." 4. "Turn off other VPN and firewall apps." Button "Open Protocol Settings".
2. **"Diagnostics"**: button "Save Diagnostics…", text "One text file with the log and the state of the service. No account number, no address and no place. You choose where to save it. Ombra sends it nowhere."
   Switch "Keep detailed logs" (EX-160), off, `set {"detailedLog":…}`: "For a problem that you can repeat. This second log has addresses and places. It stays on this Mac, and only an administrator can read it. Off deletes it."
3. **"If this Mac has no internet"**: 1. "Disconnect in the menu of Ombra." 2. "In Terminal:" with the command `sudo /Library/PrivilegedHelperTools/app.ombra.mac.daemon --cleanup` (can be selected) and "Copy"; "If this file is gone:" with `sudo pfctl -a com.apple/000.ombra -F all`. 3. "Turn off Ombra in System Settings > General > Login Items, then restart this Mac." These are the words of `WaysOut` (DESIGN §5.13).
4. **"Speed test tips"**, closed at first: seven tips (11.9).
5. Links: "Report a problem" (issues page of this repo), "Questions about your account" (`https://obscura.com`). Text: "Obscura does not support Ombra."

## 9.2 Save Diagnostics

`log`, then a save panel with the name `Ombra Diagnostics.txt`, then the write. The file is the text of `log` plus the app version and the macOS version. If "Keep detailed logs" is on, the panel has one check box, off: "Include the detailed log. It has addresses and places." Then the app sends `log {"detailed":true}`. A failure shows below the button, or as an alert when the panel came from the menu: "Ombra could not save the file. {error}" (EX-186). Without an answer of the service, `{error}` is "No answer from the Ombra service."
The item is also in the status menu (5.2), in the Help menu of macOS, on G2 (fault) and on G4. It is off without a session. From the status menu, the app calls `NSApp.activate()` and shows only the panel.

## 9.3 About

> Revision 2026-12-25: 0.7 has the layout of this section. Its rules and its texts stay, where 0.7 does not say something different.

Centred column, 480 pt at most.

1. App icon 96 pt, "Ombra", "Version {version}", link "Releases" (releases page of this repo, in the browser). Text: "Ombra never looks for updates." and `{update}` of 11.6
2. "Ombra is an independent, open-source app. Obscura does not make it and does not support it."
3. **"Who sees what"**:

| Party | Text |
|---|---|
| "Obscura: the relay and your account" | "Sees your IP address, account number and payments. Cannot read your traffic: it is encrypted for the exit." |
| "The exit, for example Mullvad" | "Sees the sites you visit and your DNS queries. Does not see your IP address or your account." |
| "Ombra on this Mac" | "Has no servers, no analytics and no trackers. Its requests to the Obscura API go outside the VPN, so your network can see the API name." |

   Note: "No single company sees both who you are and what you do. To link the two, Obscura and the exit would have to work together."
4. Links: "Source code" (GPL-3.0), "Obscura VPN client" (the source of the core), "Open Source Licences" (a sheet: list at the left, full text at the right, files in the bundle, "Done" (Escape)), "Terms of Service and Privacy Policy" (`https://obscura.com/legal/`), "obscura.com".
5. "Support the Ombra developer": "Donate bitcoin", "X", "Nostr". Copy the addresses from `A/ui/Links.kt`.
6. "WireGuard® is a registered trademark of Jason A. Donenfeld."

All links open the browser. The app itself makes no network connection.

---

# Part 10. Gate pages, first run, notifications

First run (EX-10): G1, G2 only if it is necessary, G3, G4, then G5 or the main view.

## G1 Loading

Empty for 0.4 s. Then a spinner, "Loading initial app status", and if the last wish was on: "The VPN can be down until the service answers."

## G2 Service

One column, 420 pt. It goes away by itself. It reads its values again when the window becomes active (DESIGN §8.6).

1. Moon with !, title "No answer from the Ombra service". With `serviceFault`: "The Ombra service has a fault".
2. One line about the internet, first match (SE-10). It never says more than the app knows: the word `pf` in `net.filter_state` can stay while `pf` is off (LG-1).

| Condition | Text |
|---|---|
| `serviceFault`, wanted, `lock` is not `ok` | "The VPN is not up. This Mac uses the internet without it." |
| `net.filter_state` has `pf` | "This Mac can be without internet, because the leak lock can still be on." |
| the last wish was on | "The VPN can be down. This Mac can use the internet without it." |
| all else | none |

3. The first cause that is true:

| Test | Text | Button |
|---|---|---|
| problem `serviceFault` | "Try again. If this does not help, disconnect and install Ombra again." | "Try Again" (`connect`), and while wanted "Disconnect" (`disconnect`), "Save Diagnostics…" |
| version on the disk is not the running one | "Ombra was updated." | "Open Again" |
| status `requiresApproval` | "The Ombra service is off in System Settings." | "Open Login Items" |
| status `notFound` or `notRegistered` | "The Ombra service is not installed." | |
| else | "The Ombra service does not start." | |

   Below the buttons, the error of the last one in red (AP-16): the text of its code, or after 15 s without an answer "No answer from the Ombra service." If the error is `unlockFailed`, "Disconnect" stays also while the VPN is off.
4. "If this Mac has no internet": the ways 2 and 3 of 9.1, with "Copy".
5. Last, because it needs the internet: "Then install Ombra again: brew reinstall --cask ombra", without a full stop after the command. If this Mac has no folder `/opt/homebrew/Caskroom/ombra`, Ombra came from a package: "Then install the newest package again, in the same way as the first time." with the link "Releases" (XP-13).

## G3 Open at Login (one time)

Symbol `desktopcomputer.and.arrow.down`, title "Open at Login", text "Do you want Ombra to open automatically when you log in?", buttons "Yes" (prominent, Return) and "No" (Escape). "Yes" registers the login item. Both store "asked". A failure of the registration does not stop the flow: the switch in Settings shows the real state. While the VPN is wanted, for example by another user of this Mac, the state bar of 2.4 is above it.

## G4 Log in

> Revision 2026-12-25: 0.8 has the layout of this section. Its rules and its texts stay, where 0.8 does not say something different.

Two columns. The state bar of 2.4 is above both, and below it the line of a log out that failed (7.4).

**Left**, 280 pt: app icon 72 pt, "Ombra", "A private client for the Obscura VPN." Three facts with symbols: "No email, no password: one random account number." / "Two hops. The relay sees your IP, the exit sees your traffic, no server sees both." / "No analytics, no trackers, no ads." At the bottom: "Ombra is an independent, open-source app. Obscura does not make it and does not support it."

**Right**, grouped form:

1. **"Log In"**
   - Field "Obscura Account Number", prompt `XXXX - XXXX - XXXX - XXXX - XXXX`, monospaced. It has the focus. Digits only; spaces and dashes in a pasted number are fine; groups of four. No `.textContentType`, no autocorrection, no save offer (EX-103).
   - Line below, only with a text in the field: "Account Number is too short (should be 20)", "Account Number is too long (should be 20)", "Mistyped Account Number". They are live. The first one is quiet and not red, because the user still types.
   - Button "Log In" (Return): on only with 20 digits and a correct check digit. Spinner while it runs. Sends `login {"account":"<20 digits>"}`.
   - Error in red below the button, with the next step (11.6). After 65 s: "The request took too long. Try again." For `tooOld`, `{update}` has the form of 11.6 for the phase.
   - The field is empty after a success, after `invalidAccount`, and when the window closes. It stays after all other errors.
2. **"New to Obscura?"**
   - Switch "Use the referral of the Ombra developer", on: "After your first payment, you and the developer each get one free month. Obscura links the two accounts until one month after the free months."
   - Button "Create an Account". It is "Start Trial" if `trial` gives `available`. The app asks one time when the page opens. Sends `createAccount {"referral":…}`.
   - "By creating an account, you agree to the Terms of Service and Privacy Policy of Obscura." with a link.
3. Quiet link at the bottom: "Having trouble? Save Diagnostics…"

While one request runs, both buttons are off, and "Disconnect" stays on.

## G5 New account

> Revision 2026-12-25: 0.8 has the layout of this section. Its rules and its texts stay, where 0.8 does not say something different.

One column, 420 pt, below the state bar of 2.4. The page comes back after a restart until "Done". No Touch ID here (EX-122).

1. Title "Your account number". The number (`accountNumber`), `.title2`, monospaced, without `.textSelection` (SE-8). It stays on the page until "Done", also after the payment page opened.
2. "Copy Account Number", with the clipboard rules of 7.4. Command-C on this page does the same. After a copy, "Copied. The clipboard clears in a minute." stays next to the button until the clear (XP-6).
3. "Please write down your account number or store it in an encrypted vault. Nobody can recover it."
4. Check box "I saved my account number". A copy also sets it. If only the copy set it, and the payment page is not open yet, the clear of the clipboard sets it back to off: the number is then in no safe place (XP-6).
5. "Proceed to Payment" (prominent), off until the check is set. Dialog "Please confirm that you have stored your account number somewhere secure" with "Continue to payment" and "Cancel". It opens the payment page. Then the label is "Payment", and the page says "Come back to Ombra after the payment. Ombra checks for it each minute."
   Quiet: "Opens obscura.com in your browser. The link holds your account number, so the browser history keeps it."
6. "Done", off until the check is set. It works without a payment. Sends `endNewAccount`. If `account.active` is true, the page says "This account is active. You can connect now.", and "Done" is the prominent button.
   **After a payment the page ends by itself** (XP-11): if it opened the payment page, the check is set, and `account.active` goes from false to true, the app sends `endNewAccount` one time and shows Connection. An account that is active from the start (a trial) waits for "Done".
7. Link "Want to use an existing account instead? Go back". Dialog "Leave this account?" with "Ombra logs out of the new account. Without its number, nobody can use it again.", "Leave" (red), "Cancel". Sends `logout`.

The daemon reads the account each 60 s in this flow. The app also sends `refresh {"what":"account"}` when it becomes active.

## 10.1 Notifications

macOS asks for the permission at the first notification. Without the permission, the icon and the window show the event. No notification names a place. No sound.

| Event | Title | Text |
|---|---|---|
| The `connect` of "Automatically connect at launch" gives an error | "Automatic connect failed" | "Could not connect automatically at launch." |
| `problem` becomes `otherVpn` while connected | "Ombra tunnel stopped" | "Another VPN app took over the connection." |

The second one shows together with row 16 of 3.1, and it says the same as the window.

"Automatically connect at launch": at each start of the app, if `connectAtLaunch` is true and `phase` is `off`, wait for `online`, then send `connect` without `exit`, one time.

---

# Part 11. Strings

Source: **O** = official text, also with "Ombra" in place of "Obscura VPN". **O\*** = official meaning, changed words. **A** = Ombra Android, also with Mac words. **S** = text of the spec or of the present Mac app. **N** = new.

Rules: British spelling, no exclamation marks. "Obscura" is the service, "Ombra" is this app. Official title case stays for official labels. The three dots of the official app stay where the source has them ("Connect via...", "Connecting..."). Values: `{city}`, `{place}`, `{choice}`, `{country}`, `{CC}`, `{n}`, `{date}`, `{update}`. A text with `{n}` has a form for 1.

**Where a text is in the code.** Each text is in `OmbraKit`, and no view has a text of its own. A test checks this. This replaces BP-12. A text that depends on a state is in the file that makes the state: 11.2, 11.4 to 11.7, and in 11.10 the rows `account…`, `badge…`, `req…` and `service…`. The words of the dialogs are in `Navigator.Dialog` and `Question`. All other labels and the tooltips are in `Texts.swift`. No test reads this file.

## 11.1 Sections, window, app menu

| Key | Text | Source |
|---|---|---|
| `sectionConnection` | Connection | O |
| `sectionLocation` | Location | O |
| `sectionAccount` | Account | O |
| `sectionSettings` | Settings | O |
| `sectionHelp` | Help | O |
| `sectionAbout` | About | O |
| `appName` | Ombra | N |
| `badgeSoon` | expires soon | O |
| `badgeDays` | exp. in {n}d | O |
| `badgeToday` | exp. today | O |
| `badgeExpired` | expired | O |
| `menuAbout` | About Ombra | O |
| `menuSettings` | Settings… | N |
| `menuClose` | Close Window | O |
| `close` | Close | O |
| `menuFind` | Find Location | N |
| `menuDark` | Use Dark Appearance | N |
| `menuLight` | Use Light Appearance | N |
| `menuVPN` | VPN | N |
| `menuConnectLast` | Connect to {choice} | O |
| `menuAnother` | Use Another Server in This City | A |
| `menuEntry` | Choose Entry Relay… | A |
| `menuPin` | Pin Location | O |
| `menuUnpin` | Unpin Location | O |
| `menuHelp` | Ombra Help | N |
| `quitNoService` | The Ombra service does not answer, so Ombra cannot disconnect. | N |
| `quit` | Quit | N |
| `cancel` | Cancel | O |
| `continue` | Continue | O |
| `copy` | Copy | O |
| `dismiss` | Dismiss | O |
| `tryAgain` | Try Again | A |

## 11.2 States

| Key | Text | Source |
|---|---|---|
| `stateLoading` | Loading initial app status | O |
| `stateLoadingWanted` | The VPN can be down until the service answers. | S |
| `stateChecking` | Checking... | S |
| `stateSilent` | No answer from the Ombra service | S |
| `stateFault` | Service fault | S |
| `stateFaultTitle` | The Ombra service has a fault | S |
| `stateDisconnecting` | Disconnecting | O |
| `stateDisconnectingShort` | Disconnecting... | O |
| `stateDisconnectingDetail` | Ombra removes the routes and opens the lock. | S |
| `stateUnlock` | The lock did not open | S |
| `stateUnlockDetail` | Press Disconnect again, or restart this Mac. | S |
| `stateNoLogin` | Log in, or disconnect | S |
| `stateOffShort` | Not Connected | O |
| `stateOff` | Not connected | O* |
| `stateOffDetail` | This Mac uses the internet without the VPN. | S |
| `stateValidating` | Validating Account... | O |
| `stateOffline` | Offline | O |
| `stateOfflineDetail` | Ombra needs a network with IPv4 to connect. | O* |
| `stateOfflineWanted` | Ombra connects when the network is back. | A |
| `stateCannot` | Cannot connect | A |
| `stateCannotDetail` | Internet traffic waits. Do the step below, or cancel. | N |
| `stateChanging` | Changing location to {place} | O* |
| `stateChangingDetail` | Internet traffic waits until the new exit works. | O* |
| `stateReconnecting` | Reconnecting to {place} | O* |
| `stateReconnectingShort` | Reconnecting... | O |
| `stateReconnectingDetail` | Internet traffic waits until the VPN is back. | A |
| `stateConnecting` | Connecting to {place} | O |
| `stateConnectingAny` | Connecting to Obscura | O |
| `stateConnectingShort` | Connecting... | O |
| `stateConnectingDetail` | Internet traffic waits until the VPN is up. | S |
| `stateOpen` | Until the VPN is up, this Mac can use the internet without it. | N |
| `stateOtherVPN` | Another VPN is on | N |
| `stateOtherVPNDetail` | The traffic of this Mac does not use Ombra now. | N |
| `stateConnected` | Connected to {place} | O |
| `stateProtected` | Traffic is protected. | O |
| `stateUsesVPN` | Traffic uses the VPN. | S |
| `stateNoLock` | The VPN is on, but nothing stops leaks. | N |
| `stateNamesOpen` | The VPN is on, but names can go outside it. | N |

## 11.3 Connection and route

| Key | Text | Source |
|---|---|---|
| `quickConnect` | Quick Connect | O |
| `cancelConnecting` | Cancel Connecting | O |
| `disconnect` | Disconnect | O |
| `connect` | Connect | O |
| `manageAccount` | Manage Account | O |
| `orConnectTo` | or connect to | O |
| `orChangeTo` | or change location to | O* |
| `selectLocation` | Select Location | O |
| `lastChosen` | Last chosen | O |
| `pinned` | Pinned | O |
| `moreLocations` | More Locations… | O |
| `loadingLocations` | Loading Locations... | O |
| `routeMac` | This Mac | A |
| `routeEntry` | Entry relay · sees your IP address | A |
| `routeExit` | Exit · sees your traffic | A |
| `routeInternet` | Internet | O |
| `noInternet` | No internet connection | O |
| `lanBlocked` | Local network blocked | N |
| `fastest` | Fastest | A |
| `fastestDetail` | Ombra picks the best one when you connect | A |
| `anyCity` | Any city | A |
| `chosenLater` | Chosen when you connect | A |
| `chooseEntryHelp` | Choose the entry relay (Command-E) | A |
| `checkConnection` | Check my Connection | O |
| `anotherServer` | Another Server | A |
| `markDifferent` | Different hosting providers | A |
| `markBoth` | Different providers, {n} excluded | A |
| `markExcluded` | {n} hosting providers excluded (1: 1 hosting provider excluded) | A |
| `openHosting` | Open the hosting provider rules | A |
| `anotherServerHelp` | Use another server in this city (Shift-Command-R) | A |
| `explainTitle` | Change the exit server | A |
| `explainText` | This button connects you to another server in the same city. Websites and services then see a different IP address. Use it when a service blocks the address of your exit. The new server becomes your last used choice. | A |
| `explainConfirm` | Change Server | A |
| `download` | Download | O |
| `upload` | Upload | O |
| `latency` | Latency | A |
| `latencyValue` | {n} ms | A |
| `protocol` | Protocol | A |
| `currentSession` | Current Session | O |
| `rates` | B/s, KB/s, MB/s, GB/s | O |

## 11.4 Leak lock

| Key | Text | Source |
|---|---|---|
| `lockOn` | Leak lock on | S |
| `lockUntested` | Leak lock not tested yet | S |
| `lockBroken` | Routing only | S |
| `lockBrokenLong` | Routing only: the leak lock does not work | S |
| `lockBrokenOff` | Leak lock does not work | N |
| `lockWhat` | The leak lock stops traffic that tries to leave outside the VPN. | N |
| `lockPassed` | The last test passed. | N |
| `lockNoResult` | There is no test result yet. | N |
| `lockFailedDetail` | The leak lock does not work. This network, or a program that binds to Wi-Fi, can take traffic out of the VPN. Ombra tries again. | N |
| `lockOldFlows` | Connections from before the connect can still be outside the VPN until they end. | S |
| `lockSettings` | Leak Prevention Settings… | N |
| `lockWhenOff` | The leak lock comes on when you connect. | N |

## 11.5 Notices and fixes

| Key | Text | Source |
|---|---|---|
| `noticeStuck` | The service does not answer. Help has the ways out if this Mac has no internet. | N |
| `openHelp` | Open Help | N |
| `noticeSignIn` | No answer yet. If this network has a sign-in page, disconnect, sign in, then connect again. | S |
| `fixSignIn` | Disconnect to Sign In | S |
| `noticeSignInNow` | Sign in to the network now, then connect again. If no sign-in window opens, open captive.apple.com in your browser. | S |
| `noticeLock` | the text of `lockFailedDetail` | S |
| `noticeLockStrict` | Strict mode does not hold now. | N |
| `noticeLockLan` | The local network is not blocked. | S |
| `noticeLockDns` | Your network can see the names that you look up. | N |
| `noticeOldFlows` | Apps that were open can still use your real address. Restart these apps. | S |
| `noticeDonate` | Enjoying Ombra? Buy the dev a beer or send a few sats. Sats buy AI tokens for security reviews. Beer buys a happy dev. | A |
| `donate` | Donate | A |
| `donateLater` | Remind Me in 3 Months | A |
| `fixPayments` | Manage Payments | O |
| `fixAccount` | Open Account | A |
| `fixConfigurations` | Manage Configurations | O |
| `fixStealth` | Switch to Stealth | A |
| `fixTcp` | Use TCP/TLS | A |
| `fixRelay` | Use Fastest Relay | A |
| `fixAllowed` | Use an Allowed Location | A |
| `fixHosting` | Hosting Providers… | A |
| `fixVPN` | Open VPN Settings | A |
| `fixSettings` | Open Settings | S |
| `copyCommand` | Copy Command | O* |
| `openReleases` | Open Releases | N |
| `saveDiagnostics` | Save Diagnostics… | S |
| `disconnectOpenTitle` | Ombra must disconnect to open this page | S |
| `disconnectOpen` | Disconnect and Open | S |

## 11.6 Errors

| Key | Text | Source |
|---|---|---|
| `errAccountExpired` | Your account has no time left. | A |
| `errInvalidAccount` | Obscura does not accept this account number. Log out and enter it again. | A |
| `errNoSlots` | You cannot have more than five active devices. Disconnect a device, or delete a WireGuard configuration. | O |
| `errTooOld` | This version of Ombra is too old for the Obscura servers. {update} | A |
| `errUnknownExit` | The location that you chose is not in the server list now. | A |
| `errNoAllowedPlace` | No server at the location that you chose fits your hosting provider rules. | A |
| `errNoAllowed` | Ombra got no server that your hosting provider rules allow. | A |
| `errUdp` | UDP seems blocked on this network. | A |
| `errOtherVPN` | Another VPN is on. Turn it off first, also its connect on demand switch. | S |
| `errOtherVPNTook` | Another VPN took over the connection. Turn it off, also its connect on demand switch. Ombra then continues by itself. | N |
| `errLock` | Strict mode is on, and the leak lock does not work. So Ombra did not connect. | S |
| `errLockBlocks` | The leak lock blocks the VPN itself. Turn strict mode off, or save diagnostics. | N |
| `errRelayChosen` | Cannot reach the entry relay that you chose. | A |
| `errRelayTcp` | Cannot reach any relay over TCP/TLS. This network may block VPN traffic, or it may have a sign-in page. | A |
| `errRelay` | Cannot reach any relay. This network may block QUIC (UDP), or it may have a sign-in page. | A |
| `errRelayHosting` | Ombra cannot reach an entry relay that your hosting provider rules allow. This network may block the connection, or it may have a sign-in page. | A |
| `errNoInternet` | This Mac has no internet connection. Connect again when the network is back. | A |
| `errApiUnreachable` | Cannot reach the Obscura API. You may be offline, or this network blocks it. | A |
| `errApi` | The Obscura API answered with an error. Ombra tries again. | A |
| `errRate` | Too many requests to the Obscura API. Ombra tries again in a moment. | A |
| `errSetup` | Ombra could not set up the tunnel on this Mac. It tries again. | S |
| `errDns` | The tunnel works, but Ombra could not set the DNS of this Mac. It tries again. | S |
| `errDnsOpen` | Ombra could not set the DNS of this Mac, and no working leak lock is proven. Your network can see the names that you look up. Ombra tries again. | N |
| `errFault` | The Ombra service has a fault. | S |
| `errSave` | Ombra could not write to the disk. Free some space, then try again. | S |
| `errServer` | The connection failed. The exit server that you chose may be down. Ombra tries again. | A |
| `errPlace` | The connection failed. Ombra tries again. If this goes on, choose a different location. | A |
| `errOther` | The connection failed. Ombra tries again. If this goes on, save diagnostics in Help. | A |
| `errValue` | This value is not permitted. | S |
| `errUnlock` | The lock did not open. Press Disconnect again, or restart this Mac. | S |
| `noAnswer` | No answer from the Ombra service. | S |
| `reqUnreachable` | Cannot reach the Obscura API. Check your connection and try again. | A |
| `reqRate` | Too many attempts. Wait a moment and try again. | A |
| `reqSignup` | Sign up limit exceeded. Please try again in a few hours. | O |
| `reqApi` | The Obscura API answered with an error. Try again. | A |
| `reqInvalid` | Obscura does not accept this account number. | A |
| `reqTooOld` | This version of Ombra is too old. {update} | A |
| `reqSave` | Ombra could not save the account on this Mac. | A |
| `reqTimeout` | The request took too long. Try again. | A |
| `reqOther` | Something went wrong. Try again. | A |
| `errLogout` | Failed to log out. {error} | O |
| `errDelete` | Failed to delete account. {error} | O |

`{update}` (XP-2, XP-13). Homebrew: the folder `/opt/homebrew/Caskroom/ombra` exists. The second form of each is for `connecting`, when internet traffic waits:

| Key | Text | Source |
|---|---|---|
| `updateBrew` | Update it in Terminal: brew upgrade ombra | A |
| `updateBrewWaits` | Copy the command, disconnect, then run it in Terminal: brew upgrade ombra | N |
| `updatePackage` | Install the newest package in the same way as the first time. | N |
| `updatePackageWaits` | Disconnect, then install the newest package in the same way as the first time. | N |

The `req…` texts are for `login`, `createAccount`, `refresh`, `logout` and `deleteAccount`: `apiUnreachable`, `rateLimited`, `signupLimit`, `apiError`, `invalidAccount`, `tooOld`, `saveFailed`, 65 s, all else.

## 11.7 Status menu and notifications

| Key | Text | Source |
|---|---|---|
| `hoverCancel` | Click to Cancel | O |
| `hoverQuick` | Connect via Quick Connect | O |
| `hoverCity` | Connect to {city}, {CC} | O |
| `hoverCountry` | Connect to {country} | O* |
| `hoverServer` | Connect to {city}, {server} | O* |
| `connectVia` | Connect via... | O |
| `pinnedLocations` | Pinned Locations | O |
| `pinnedEmpty` | Pinned locations will appear here | O |
| `currentSelection` | Current Selection | O |
| `openOmbra` | Open Ombra | O* |
| `fund` | Fund your account... | O |
| `fundSoon` | Account expires soon | O |
| `fundDays` | in {n} days (1: in 1 day) | O |
| `fundToday` | in < 1 day | O |
| `fundExpired` | Account is expired | O |
| `liveUsage` | Live Usage | O |
| `version` | v{version} | O |
| `quitDisconnect` | Quit and Disconnect | O |
| `noteAutoTitle` | Automatic connect failed | O |
| `noteAuto` | Could not connect automatically at launch. | O |
| `noteOtherTitle` | Ombra tunnel stopped | O |
| `noteOther` | Another VPN app took over the connection. | O* |

## 11.8 Location

| Key | Text | Source |
|---|---|---|
| `tabExit` | Exit | A |
| `tabEntry` | Entry relay | A |
| `search` | Search locations | O |
| `offlineReason` | Offline. Ombra needs a network with IPv4 to connect. | O* |
| `connected` | Connected | O |
| `inUse` | In use | A |
| `serverInfoShow` | Reveal server info | O |
| `serverInfoHide` | Hide server info | O |
| `securedBy` | Secured by | O |
| `node` | Node | O |
| `publicKey` | Public key | O |
| `compareKey` | Compare the key on the page of {provider} | A |
| `relayAddress` | Relay address | A |
| `relayPort` | {address}, port {ports} | A |
| `relayPorts` | {address}, ports {ports} | A |
| `transport` | Transport | A |
| `transportQuic` | WireGuard in QUIC | A |
| `transportUdp` | WireGuard over UDP | A |
| `transportTcp` | WireGuard in TCP/TLS | A |
| `ownKey` | Your public key | A |
| `continents` | North America, Europe, Latin America, Asia, Africa, Oceania | O |
| `continentOther` | Other | N |
| `anyServerIn` | Any server in {city} | N |
| `choiceServer` | {city}, {server} | N |
| `cities` | {n} cities (1: 1 city) | A |
| `servers` | {n} servers (1: 1 server) | A |
| `relays` | {n} relays (1: 1 relay), on the side "Entry relay" | N |
| `site` | Data centre {n} | A |
| `tier` | Tier {n} | A |
| `excluded` | Excluded by your hosting rules | A |
| `moveEntryTitle` | Change the entry relay too? | A |
| `moveEntry` | Your hosting provider rules do not allow this exit with your entry relay. | A |
| `moveExitTitle` | Change the exit too? | A |
| `moveExit` | Your hosting provider rules do not allow this entry relay with your exit. | A |
| `useQuick` | Ombra then uses Quick Connect. | A |
| `useFastest` | Ombra then uses the fastest entry relay. | A |
| `useCityExit` | Ombra then uses another exit server in {city}. | A |
| `useCityEntry` | Ombra then uses another entry relay in {city}. | A |
| `moveConfirm` | Change Both | A |
| `clickConnect` | Click to connect | O |
| `clickEntry` | Click to use this entry relay | N |
| `pin` | Pin {city} | A |
| `unpin` | Unpin {city} | A |
| `showCities` | Show the cities of {country} | A |
| `hideCities` | Hide the cities of {country} | A |
| `showServers` | Show the servers in {city} | A |
| `hideServers` | Hide the servers in {city} | A |
| `showRelays` | Show the relays in {city} | N |
| `hideRelays` | Hide the relays in {city} | N |
| `noMatch` | No locations found | O |
| `noServers` | No exit servers found | O |
| `fetchList` | Fetch list of exits | O |
| `loadingRelays` | Loading relays... | N |
| `noRelays` | Ombra has no relay list yet. Fastest always works. | A |
| `loadList` | Load the list | N |
| `entryNote` | The entry relay sees your IP address, not your traffic. This is a setting for each connect, also for Quick Connect. A change while connected reconnects at once. | S |

## 11.9 Settings, Help, About

| Key | Text | Source |
|---|---|---|
| `general` | General | O |
| `openAtLogin` | Launch Ombra at login | O |
| `loginApproval` | macOS needs your approval. | N |
| `loginFailed` | macOS did not accept the change. Add or remove Ombra in Login Items. | O* |
| `openLoginItems` | Open Login Items | S |
| `autoConnect` | Automatically connect at launch | O |
| `autoConnectDetail` | If you last chose Quick Connect, Ombra uses Quick Connect at the next launch. If you last chose a location, Ombra connects to that location. | O |
| `dns` | DNS Settings | O |
| `dnsHelp` | Learn more about DNS settings | O |
| `dnsObscura` | Use Obscura DNS | O |
| `blockAds` | Block ads | O |
| `blockTrackers` | Block trackers | O |
| `blockMalware` | Block malware | O |
| `blockGambling` | Block gambling | O |
| `blockAdult` | Block adult content | O |
| `blockSocial` | Block social media | O |
| `blockNotNow` | The exit in use is not run by Mullvad, so the block lists do not apply now. | A |
| `dnsSystem` | Use installed custom system DNS profile | O |
| `dnsSystemDetail` | For a DNS profile that you installed, for example NextDNS. Its queries go through the VPN, except to a server on your local network. Without a profile, names do not resolve while the leak lock works. | O* |
| `dnsCustom` | Use custom DNS servers | A |
| `dnsCustomDetail` | They replace Obscura DNS. All queries go through the VPN, so a server on your local network cannot answer. The server sees the names that you look up. | A |
| `dnsCustomEmpty` | Add an address. Until then, Obscura DNS answers. | N |
| `dnsCustomEmptySystem` | Add an address. | N |
| `dnsAddress` | IPv4 or IPv6 address | A |
| `add` | Add | A |
| `removeAddress` | Remove {address} | A |
| `dnsNotAddress` | Enter an IP address, not a name | A |
| `dnsLoopback` | This address is this Mac itself | A |
| `dnsUnspecified` | This address points to no server | A |
| `dnsMulticast` | A multicast address cannot be a DNS server | A |
| `dnsDuplicate` | This server is in the list already | A |
| `dnsPrivate` | A server on your local network cannot answer through the VPN | N |
| `dnsProfileNote` | A DNS profile that is installed on this Mac can win over the other two choices. | S |
| `stealth` | Stealth | A |
| `stealthDetail` | WireGuard inside QUIC, as web traffic uses. Many firewalls let it pass, but a network that inspects traffic closely can identify it. Slower than Speed. | A |
| `padding` | Enable packet padding | O |
| `paddingDetail` | Gives all packets that this Mac sends the same size. Packets from the relay keep their sizes. Uses more upload bandwidth. | A |
| `smallMtu` | Small MTU compatibility | O |
| `smallMtuDetail` | For networks that drop large packets. Lowers the speed a little. | A |
| `stealthOnly` | These work only with Stealth. | A |
| `speed` | Speed | A |
| `speedDetail` | Plain WireGuard over UDP. The fastest, but networks can see and block it and can tell which exit server you use. The relay cannot check that packets come from you. It uses a device slot while connected. | A |
| `tcpTls` | TCP/TLS | O |
| `tcpTlsDetail` | For networks that block UDP. The slowest: use it only when the other two fail. | A |
| `protocolNote` | A change while connected reconnects at once. Ombra never changes the protocol by itself. | A |
| `hosting` | Hosting Providers | A |
| `hostingNote` | Each server is in the data centre of a hosting provider. A provider that hosts your entry relay and your exit can see the two ends of your connection. | A |
| `hostingSource` | The provider names come with the app. They are made from public data when a version is released and can be out of date. | A |
| `hostingBlocked` | No server fits these rules now. | A |
| `allowAllProviders` | Allow All Providers | A |
| `hostingNoLists` | The server lists are not loaded yet. You can add a rule when they are here. | A |
| `differentProviders` | Different providers for entry and exit | A |
| `differentDetail` | Ombra uses an entry relay and an exit at different hosting providers. The connection can be slower. | A |
| `differentLocked` | Not possible now: no entry relay and exit with different known providers | A |
| `providerNeeded` | Needed: no route is left without it | A |
| `allProviders` | All providers | A |
| `excludedCount` | {n} excluded | A |
| `unknownRelays` | {n} relays have no known provider. Ombra does not use them while a rule applies to the entry relay. (1: 1 relay has … use it …) | A |
| `unknownServers` | {n} servers have no known provider. Ombra does not use them while a rule applies to the exit. (1: 1 server has … use it …) | A |
| `ruleTitle` | Change your location too? | A |
| `ruleExit` | Your chosen exit does not fit this rule. | A |
| `ruleEntry` | Your chosen entry relay does not fit this rule. | A |
| `leakPrevention` | Leak Prevention | O* |
| `killSwitch` | On demand kill switch | O |
| `killSwitchDetail` | If the VPN is on when this Mac restarts, it comes back by itself, before Ombra opens. Until it is up, this Mac can be without internet. With FileVault, macOS can use the network before you enter your password. | S |
| `killSwitchNoLogin` | Ombra does not open at login, so after a restart this Mac can be without internet and without the Ombra icon. | S |
| `strict` | [Unstable] Enable Strict Leak Prevention | O |
| `strictDetail` | Blocks new connections outside the VPN, also to the local network: printers, shares and AirDrop stop. A connect needs a leak lock that passes its test. It works only while the VPN is on: after a restart, connect again, or use the kill switch. | O* |
| `strictOpen` | the text of `noticeLockStrict`, before `strictDetail` | N |
| `strictFailed` | The leak lock did not pass its test, so strict mode stays off. | S |
| `network` | Network | O |
| `lan` | Allow local network access | O |
| `lanDetail` | Printers, shares and AirPlay work while the VPN is on. Devices on this network can also reach this Mac: turn this off on a network that you do not trust. | A |
| `lanStrict` | Strict Leak Prevention turns this off. | O* |
| `lanBroken` | The leak lock does not work, so the local network is not blocked. | S |
| `rotateKey` | Rotate WireGuard® key | O |
| `rotated` | Rotated | O |
| `rotateDetail` | The next connect uses the new key. | A |
| `keyAge` | Automatic new key | A |
| `keyAge30` | Every 30 days | A |
| `keyAge1` | Every day | A |
| `keyAge0` | At each connect | A |
| `keyAgeDetail` | While the exit server sees the same key, it can link your sessions. A tunnel that stays up keeps its key. | A |
| `appearance` | Appearance | O |
| `themes` | Light, Dark, System | O |
| `advanced` | Advanced | A |
| `speedMtu` | Tunnel MTU for Speed | A |
| `speedMtuDetail` | Larger packets are faster. If pages stall, go back to 1280. | A |
| `speedOnly` | This works only with Speed. | A |
| `sni` | Relay SNI host | A |
| `sniDefault` | Default | A |
| `sniDetail` | The name that the relay connection shows to the network. For networks that block Obscura. A change reconnects. | A |
| `sniInvalid` | Enter a host name, for example cdn.example.org | A |
| `trouble` | Having trouble? | O |
| `troubleIntro` | If a connect fails: | N |
| `trouble1` | Try Quick Connect. | N |
| `trouble2` | If the network has a sign-in page, disconnect, sign in, then connect again. | S |
| `trouble3` | Use TCP/TLS. | N |
| `trouble4` | Turn off other VPN and firewall apps. | O* |
| `openProtocol` | Open Protocol Settings | N |
| `diagnostics` | Diagnostics | A |
| `diagnosticsDetail` | One text file with the log and the state of the service. No account number, no address and no place. You choose where to save it. Ombra sends it nowhere. | S |
| `diagnosticsFailed` | Ombra could not save the file. {error} | S |
| `diagnosticsFile` | Ombra Diagnostics.txt | N |
| `detailedLog` | Keep detailed logs | A |
| `detailedLogDetail` | For a problem that you can repeat. This second log has addresses and places. It stays on this Mac, and only an administrator can read it. Off deletes it. | A |
| `detailedLogInclude` | Include the detailed log. It has addresses and places. | N |
| `noInternetTitle` | If this Mac has no internet | S |
| `way1` | Disconnect in the menu of Ombra. | S |
| `way2` | In Terminal: | S |
| `way2Gone` | If this file is gone: | S |
| `way3` | Turn off Ombra in System Settings > General > Login Items, then restart this Mac. | S |
| `report` | Report a problem | N |
| `accountQuestions` | Questions about your account | N |
| `noSupport` | Obscura does not support Ombra. | S |
| `aboutVersion` | Version {version} | A |
| `releases` | Releases | N |
| `updates` | Ombra never looks for updates. {update} | N |
| `independent` | Ombra is an independent, open-source app. Obscura does not make it and does not support it. | A |
| `whoSees` | Who sees what | A |
| `whoObscura` | Obscura: the relay and your account | A |
| `whoObscuraDetail` | Sees your IP address, account number and payments. Cannot read your traffic: it is encrypted for the exit. | A |
| `whoExit` | The exit, for example Mullvad | A |
| `whoExitDetail` | Sees the sites you visit and your DNS queries. Does not see your IP address or your account. | A |
| `whoOmbra` | Ombra on this Mac | A |
| `whoOmbraDetail` | Has no servers, no analytics and no trackers. Its requests to the Obscura API go outside the VPN, so your network can see the API name. | A |
| `whoNote` | No single company sees both who you are and what you do. To link the two, Obscura and the exit would have to work together. | A |
| `sourceCode` | Source code | A |
| `upstream` | Obscura VPN client | A |
| `licences` | Open Source Licences | O |
| `terms` | Terms of Service and Privacy Policy | O |
| `obscuraLink` | obscura.com | O |
| `support` | Support the Ombra developer | A |
| `donateBitcoin` | Donate bitcoin | A |
| `x` | X | A |
| `nostr` | Nostr | A |
| `trademark` | WireGuard® is a registered trademark of Jason A. Donenfeld. | O |
| `tips` | Speed test tips | A |
| `tip1` | Test all protocols in the same place, with the same exit city, the Mac on its power adapter, Low Power Mode off and other VPNs off. | A |
| `tip2` | Speed should come close to plain WireGuard. Stealth needs more processor time. TCP/TLS is the slowest. | A |
| `tip3` | Do 5 rounds, with the protocols in a random order in each round. Compare the middle result (the median), not the best one. | A |
| `tip4` | Test download and upload apart. With Stealth, the upload in the first 10 seconds can be lower than later. | A |
| `tip5` | Test once on Wi-Fi and once on a cable, if you can. | A |
| `tip6` | Turn packet padding off for a fair test: it costs upload bandwidth. | A |
| `tip7` | If you can, use your own iperf3 server. Public speed test servers can be busy or limit the speed. | A |

## 11.10 Account, log in, new account, service

| Key | Text | Source |
|---|---|---|
| `accountLoading` | Loading account information... | O |
| `accountUnknown` | Account Info Unavailable | O |
| `accountCheckAgain` | Please check again | O |
| `accountNotStarted` | Top-up or subscribe to start using Obscura | O |
| `accountReferral` | You have a referral. Top-up or subscribe and get a second month for free. | O* |
| `accountExpired` | Your account has expired | O |
| `accountContinue` | Top-up or subscribe to continue using Obscura. | O |
| `accountPaymentFailed` | Account expired due to failed payment | O |
| `accountNotCharged` | Your subscription was not charged successfully. | O |
| `accountUpdateMethod` | Please update your payment method via the {store} to continue your subscription. | O |
| `stores` | App Store, Play Store | O |
| `accountTrial` | Free Trial | O |
| `accountTrialText` | You're on a free trial until {date}. Top-up or subscribe to keep using Obscura after it ends. | O |
| `accountRenewing` | Subscription Active | O |
| `accountRenews` | Your subscription will renew automatically in {n} days on {date}. | O |
| `accountRenewsToday` | Your subscription will renew automatically today, {date}. | O |
| `accountExtra` | You have {n} months of extra credit once your subscription ends. | O |
| `accountCancelled` | Subscription Cancelled | O |
| `accountCancelledText` | You've cancelled your subscription. Your account will remain active until {date}. Top-up or re-activate your subscription to avoid interruptions. | O |
| `accountTopUp` | Using top-up until {date} | O |
| `accountPending` | You have a pending subscription which will start automatically once your topped-up time runs out. | O |
| `accountPaidUp` | Paid Up | O |
| `accountExpiresOn` | Your account will expire in {n} days on {date}. | O |
| `accountDays` | {n} days until expiry | O |
| `accountHours` | {n} hours until expiry | O |
| `accountMinutes` | {n} minutes until expiry | O |
| `accountSoon` | Your account expires soon on {date}. | O |
| `accountVerySoon` | Your account expires very soon on {date}. | O |
| `accountInHours` | Your account expires in {n} hours on {date}. | O |
| `accountInMinutes` | Your account expires in {n} minutes on {date}. | O |
| `accountActive` | Account is active | O |
| `paidWith` | Paid with: {funding} | A |
| `fundings` | free trial, top-up, subscription on obscura.com, Google Play, App Store | A |
| `checked` | Checked {time} (for example: Checked 4 minutes ago) | A |
| `checkedNow` | Checked just now | A |
| `refresh` | Refresh | O |
| `linkNote` | Opens obscura.com in your browser. The link holds your account number, so the browser history keeps it. | A |
| `accountNumber` | Account Number | O |
| `show` | Show | O |
| `hide` | Hide | O |
| `numberForm` | XXXX - XXXX - XXXX - XXXX - XXXX | O |
| `numberNote` | Anyone with this number can use your account. A copy stays on this Mac and leaves the clipboard after a minute. | A |
| `copied` | Copied. The clipboard clears in a minute. | A |
| `accountNotMine` | Another user of this Mac logged in to this account, or a log out did not finish. To use the account number here, log out and log in again. | N |
| `wgConfigs` | WireGuard® Configurations | O |
| `logOut` | Log out | O |
| `logOutConnected` | You are currently connected to Obscura VPN. Logging out will disconnect you and reset preferences. | O |
| `logOutOff` | Logging out will reset preferences. | O |
| `logOutSaved` | Make sure you saved your account number: you need it to log in again. | A |
| `logOutAgain` | The account number can still be on this Mac. Free some space, then log out again. | N |
| `deleteAccount` | Delete Account | O |
| `deletePermanent` | Account deletion is permanent. | O |
| `deleteCredit` | You will lose your existing credit. | O |
| `deleteApple` | You must manually cancel your Apple subscription. | O |
| `deleteEnd` | If you log in again, a new account will be created with the same ID. | O |
| `authReason` | use your account number (macOS makes the sentence) | N |
| `authDelete` | delete your account (the same) | N |
| `authFallback` | Use your account number now? | N |
| `authFailed` | macOS could not ask for Touch ID or your password. {error} | N |
| `loginBar` | The VPN is on, but there is no login. Log in, or disconnect. | S |
| `tagline` | A private client for the Obscura VPN. | A |
| `fact1` | No email, no password: one random account number. | A |
| `fact2` | Two hops. The relay sees your IP, the exit sees your traffic, no server sees both. | A |
| `fact3` | No analytics, no trackers, no ads. | A |
| `loginField` | Obscura Account Number | O |
| `tooShort` | Account Number is too short (should be 20) | O |
| `tooLong` | Account Number is too long (should be 20) | O |
| `mistyped` | Mistyped Account Number | O |
| `logIn` | Log In | O |
| `newHere` | New to Obscura? | N |
| `referral` | Use the referral of the Ombra developer | A |
| `referralDetail` | After your first payment, you and the developer each get one free month. Obscura links the two accounts until one month after the free months. | A |
| `create` | Create an Account | O |
| `startTrial` | Start Trial | O |
| `legal` | By creating an account, you agree to the Terms of Service and Privacy Policy of Obscura. | O |
| `loginTrouble` | Having trouble? Save Diagnostics… | O* |
| `newTitle` | Your account number | A |
| `newCopy` | Copy Account Number | O |
| `newSave` | Please write down your account number or store it in an encrypted vault. Nobody can recover it. | O |
| `newSaved` | I saved my account number | A |
| `newProceed` | Proceed to Payment | O |
| `newConfirm` | Please confirm that you have stored your account number somewhere secure | O |
| `newContinue` | Continue to payment | O |
| `newPayment` | Payment | O |
| `newChecks` | Come back to Ombra after the payment. Ombra checks for it each minute. | N |
| `newActive` | This account is active. You can connect now. | A |
| `newDone` | Done | O |
| `newOther` | Want to use an existing account instead? Go back | O |
| `newLeaveTitle` | Leave this account? | A |
| `newLeaveText` | Ombra logs out of the new account. Without its number, nobody can use it again. | A |
| `newLeave` | Leave | A |
| `askLoginTitle` | Open at Login | O |
| `askLogin` | Do you want Ombra to open automatically when you log in? | O |
| `yes` | Yes | O |
| `no` | No | O |
| `serviceLocked` | This Mac can be without internet, because the leak lock can still be on. | S |
| `serviceOpen` | The VPN is not up. This Mac uses the internet without it. | N |
| `serviceMaybeOpen` | The VPN can be down. This Mac can use the internet without it. | N |
| `serviceFaultDetail` | Try again. If this does not help, disconnect and install Ombra again. | S |
| `serviceUpdated` | Ombra was updated. | S |
| `openAgain` | Open Again | S |
| `serviceOff` | The Ombra service is off in System Settings. | S |
| `serviceMissing` | The Ombra service is not installed. | S |
| `serviceNoStart` | The Ombra service does not start. | S |
| `reinstall` | Then install Ombra again: brew reinstall --cask ombra | S |
| `reinstallPackage` | Then install the newest package again, in the same way as the first time. | N |

## 11.11 Tooltips and VoiceOver

`Texts.Help` in the code. A tooltip that is not here is the label of its control, or a text of the tables above. The names of keys: "Command-Return", "Shift-Command-Return", "Command-C", "Command-1" to "Command-6". Only VoiceOver reads `waiting`, `refreshing` and `hidden`.

| Key | Text | Source |
|---|---|---|
| `key` | {label} ({key}), for example: Disconnect (Command-Return) | N |
| `web` | Open {title} in the browser | N |
| `copyCommand` | Copy the command for Terminal | N |
| `diagnostics` | Save one text file for a report of a problem | N |
| `askNo` | Do not open Ombra at login (Escape) | N |
| `askYes` | Open Ombra at login (Return) | N |
| `number` | The 20 digits of your account. Spaces and dashes are fine | N |
| `logIn` | Log in with this number (Return) | N |
| `referral` | Use a referral for the new account | N |
| `create` | Make a new account number | N |
| `waiting` | Waiting for Obscura | N |
| `saved` | You need the number for each log in | N |
| `payment` | Pay on obscura.com | N |
| `done` | Go to Ombra. It also works without a payment | N |
| `numberAgain` | Get the account number again | N |
| `otherAccount` | Leave this account and log in with another one | N |
| `refresh` | Check the account now (Command-R) | N |
| `refreshing` | Checking the account | N |
| `show` | Show the account number | N |
| `hide` | Hide the account number | N |
| `hidden` | The account number is hidden | N |
| `configurations` | See and delete the devices of the account on obscura.com | N |
| `logOut` | Remove the account from this Mac | N |
| `delete` | Delete the account at Obscura for ever | N |
| `openAtLogin` | Show the menu bar icon after you log in to this Mac | N |
| `openLoginItems` | Open Login Items in System Settings | N |
| `autoConnect` | Connect each time Ombra starts | N |
| `blockAds` | Block names of advertisements | N |
| `blockTrackers` | Block names of trackers | N |
| `blockMalware` | Block names of malware | N |
| `blockGambling` | Block names of gambling sites | N |
| `blockAdult` | Block names of adult sites | N |
| `blockSocial` | Block names of social networks | N |
| `dnsAddress` | The address of a DNS server on the internet | N |
| `dnsAdd` | Add this server (Return in the field) | N |
| `padding` | Hide the size of the packets that this Mac sends | N |
| `smallMtu` | Use smaller packets | N |
| `killSwitch` | Bring the VPN back after a restart of this Mac | N |
| `strict` | Connect only with a leak lock that works | N |
| `lan` | Use printers, shares and AirPlay while the VPN is on | N |
| `rotateKey` | Make a new key for the next connect | N |
| `keyAge` | How often Ombra makes a new WireGuard key | N |
| `theme` | Light, dark, or as the system (Command-J) | N |
| `advanced` | Show or hide the advanced settings | N |
| `speedMtu` | The size of the packets in the tunnel, 1280 to 1420 | N |
| `sni` | The server name in the connection to the relay. Press Return to use it | N |
| `openProtocol` | Choose Stealth, Speed or TCP/TLS | N |
| `detailedLog` | Write a second log with more data | N |
| `tips` | Show or hide the tips | N |
| `licences` | Show the licences of Ombra and of the code that it uses | N |
| `licence` | Choose a licence | N |
| `closeLicences` | Close the licences (Escape) | N |

---

# Part 12. Look, keys, accessibility

## 12.1 Palette

`Palette.swift` keeps its values and gets `yellow`. The name `protected` becomes `green`. I calculated the contrast of `yellow` on `window` and `panel`.

| Role | Dark | Light | Use |
|---|---|---|---|
| tint | `#FF7A49` | `#B33A12` | prominent button, sidebar symbols, switch, selected pin, the moon while connecting |
| text on tint | `#1B1D20` | `#FFFFFF` | label of a prominent button |
| check | `#C9502A` | `#B33A12` | fill of a check box and of a radio button. The system draws their mark in white, and white has only 2.6:1 on the tint of the dark mode (AP-22) |
| green | `#4CC35A` | `#1A7228` | rows 17 and 18 of 3.1, in these rows also "Connected" and "In use" (6.2), good account states |
| red | `#FF7D75` | `#C02A24` | a problem, delete, less than 5 days |
| yellow (new) | `#F2B84B` (8.6:1 or more) | `#7A5200` (6.1:1 or more) | 5 to 9 days, cancelled subscription, badge "expires soon" |
| quiet text | `#AEB4BA` | `#4F555B` | second lines, footers |
| window, panel | `#1B1D20`, `#222528` | `#F6F8F7`, `#EEF1F0` | fill of `glassPanel` |

Test: each text colour has 4.5:1 or more on each fill, also white on `check`. `check` has 3:1 or more on `window` and `panel`.

## 12.2 Glass and form

- System glass only: toolbar, menus, popovers, dialogs, buttons. No own blur, no `NSVisualEffectView`.
- `.glassProminent` for one primary action on a page. `.glass` for all others. A destructive button is `.glass` with the role `.destructive`.
- One helper, `glassPanel(cornerRadius:fill:)`, with a solid fill below the glass. It has two uses: the route card and the notice. Never more than these two on a page.
- Location is a `List`. Settings, Account and Help are grouped `Form`s. No cards, no tiles, no pictures except the moon and the app icon.
- System text styles, SF Pro and SF Mono. Monospaced: account number, keys, server names, commands. SF Symbols with `Label`.
- Live numbers have a fixed width and `.monospacedDigit()`.
- Movement: only the moon, the popover and the disclosure rows of the system. A change of the state has no animation of the layout.

## 12.3 Main menu and keys

| Menu | Items |
|---|---|
| Ombra | "About Ombra" (opens the section), "Settings…" (Command-comma), Services, Hide Ombra (Command-H), Hide Others, Show All, "Quit and Disconnect" (no key), "Close Window" (Command-Q) |
| File | Close (Command-W) |
| Edit | the standard items, "Find Location" (Command-F). On G5, Command-C is "Copy Account Number" |
| View | the six sections (Command-1 to Command-6), "Use Dark Appearance" or "Use Light Appearance" (Command-J), the full screen item of macOS |
| VPN | the main action with its label (Command-Return); "Connect to {choice}", the last used choice, only while off and if it is not Quick Connect (Option-Command-Return); the first button of the notice, with its label (Shift-Command-Return); "Use Another Server in This City" (Shift-Command-R); "Choose Entry Relay…" (Command-E); "Pin Location" or "Unpin Location" (Command-D, for the selected city or relay in Location); "Check my Connection" |
| Window | the standard items |
| Help | "Ombra Help" (Command-?, opens the section), "Save Diagnostics…" |

- The app sets `NSMenuItem.usesUserKeyEquivalents = false` before it makes the first menu. Else another program of the user could give "Quit and Disconnect" the key Command-Q (SE-13).
- An item is off when its button is off or absent. On a gate page, the items of View, VPN and "Ombra Help" are off, except the main action when it is "Disconnect" or "Cancel Connecting" (AP-14).
- Other keys: Command-R refreshes the account in Account. Return is the main button of G3 and G4. Escape closes a dialog, a popover and the search.
- Each `.help()` text of a button that has a key names the key.

## 12.4 Accessibility

- Each button with only a symbol has an `accessibilityLabel`: pin, refresh, show, hide, copy, remove, chevron ("Show the cities of {country}", "Show the servers in {city}", and the same with "Hide").
- A flag is hidden for VoiceOver. The row label has city, country, and "Connected" or "Pinned".
- A row in Location has the actions "Connect", "Pin Location", and "Show the cities of {country}" or "Show the servers in {city}" for VoiceOver.
- The headline and its second line are one element. When the short form changes, the app posts an announcement with the new short form, only while the window is in front.
- The switch row of the menu is one element with the role of a switch, the short form as its value and "Leak lock on" as a hint.
- Session values are read as "Latency, 28 milliseconds". They have the trait `.updatesFrequently`.
- Reduce Motion: a still moon. Reduce Transparency: `glassPanel` is a solid fill, buttons are `.bordered`. Increase Contrast: a line around each card, the notice, the search field, the two sides of Location and the disc of the connect control (`contrastEdge`), because the fill of a card and the fill of the window are almost the same colour.
- Colour is never the only sign: each state has a word and a shape.
- All pages work with the largest text size of macOS: the column scrolls, no text is cut except the menu problem text, which is complete in the window.
- The account number is read digit by digit, in groups of four.
- Tab reaches each control when "Keyboard navigation" is on. Each daily action also has a key.

---

# Part 13. What the app keeps

`UserDefaults` of the app. None of these values can weaken the VPN: another program of the user can write them (MP-26).

| Key | Value | Default |
|---|---|---|
| `theme` | `light`, `dark` or absent | absent: System |
| `loginAsked` | bool: G3 was answered | false |
| `exitChangeExplained` | bool: the dialog of 4.2 was confirmed | false |
| `donateAfter` | date of the next donation notice. The app sets it to 90 days later when the notice shows | first start plus 7 days |
| the window frame | written by macOS, with the name `main-920x700` (0.2) | 920 x 700 |

- Not kept: the last section, the side of Location, open cities, open server information, the search text. A list of open places shows an interest in a place.
- All settings with an effect on the VPN are in the daemon (C.4), also `connectAtLaunch`.
- A log out changes none of these values.
- macOS also reads its own keys from this place, for example the visibility of the menu bar icon and own keys for menu items. The first one can only hide the icon. The app turns the second one off (12.3).

---

# Part 14. For the build

## 14.1 Files

The files, the types and the lines are in DESIGN §8.1 and §8.2, the record of the build in DESIGN §16. The old screens of M0 are gone.

Pure functions in `OmbraKit` with tests: the table of 3.1 with the rules of 3.2, the order of the notices, the fix for each code, the rows of the status menu, the 17 account states, the badge, the location tree, the search, the next server, the DNS and host checks, the rate format.

`Navigator` is one `@Observable` object of `OmbraKit`. The menu commands, the status menu and the views use it, and each fix, each web page and each dialog goes through it. So no focused values are necessary (`@Entry` does not work with Command Line Tools).

## 14.2 Prove these first, with one small prototype

I found the API names in SDK 27.3. The behaviour at run time is not proven.

| # | Question | If it fails |
|---|---|---|
| 1 | The app stays alive after its only `Window` closes, and `openWindow` works from the status menu with no window open | One `NSWindow` with an `NSHostingController` |
| 2 | The Dock icon goes on and off, and the window comes to the front with the focus | The order of `setActivationPolicy`, `activate`, `openWindow` |
| 3 | The hosted switch row: orange switch, updates while the menu is open, highlight with the arrow keys, Return runs its action | The work-around of the official app (`AP/StatusItem/MenuItemView.swift`, `becomeKey`). Command-Return is the key of the item in each case |
| 4 | One click on a `List` row connects, and the arrow keys still move the selection | Rows as plain buttons. Return works from the search field |
| 5 | `.pickerStyle(.tabs)` below the toolbar looks right with a `List` that scrolls below it | `.segmented` |
| 6 | macOS keeps the window size with `.restorationBehavior(.disabled)` | It does not. `setFrameAutosaveName` works, but only after SwiftUI set its first size (AP-20) |
| 7 | Touch ID, notifications and the login item with a self-signed app. Does the prompt make the app inactive, and is it active again after the answer? | O-17 has the behaviour for each one. 7.4 has the rule for the visit |
| 8 | A login start shows no window | Close the window in `applicationDidFinishLaunching` |
| 9 | On G5, Command-C runs the button "Copy Account Number" and not the item "Copy" of the Edit menu | The item "Copy" of the app calls the button while G5 shows |
| 10 | The save panel opens in front from the status menu, with no window and no Dock icon | Open the window on Help, then the panel |

## 14.3 Needs of the UI that part C of the spec does not name

1. `refresh {"what":"lists"}` when Location opens: the daemon applies the limit of 60 s, and asks at once when there is no list.
2. `connect` without `exit` works as "Try Again" also while `connected` with `dnsFailed`.
3. `log` works in recovery mode and without a login.
4. The reply to `set {"strict":true}` is `lockFailed` if the lock is not proven, and the state keeps `strict: false`.
5. `account.mine` for the controls that need the account number (SE-2).
6. `sniHost` is a text, and `""` is the default: no field of `set` is null (BP-7).

All six are in DESIGN §7.4.

---

# Part 15. Check list: each kept row of the feature table

Rows with the verdict `later` or `dropped` are not in the list: EX-2, 3, 7, 25, 29, 30, 31, 32, 81, 127, 140, 145, 146, 153, 154, 155, 157, 158, 159, 189, 191, 193, 200, 201.

| Row | Screen and control |
|---|---|
| EX-1 | No view: package and README. The first view after it is G1 |
| EX-4 | G1 |
| EX-5 | G2, causes and buttons |
| EX-6 | G3 |
| EX-8 | G2, "Ombra was updated." and "Open Again". About, the text about `brew upgrade` |
| EX-9 | Help 9.1 part 3, G2 part 4 |
| EX-10 | 2.4 and part 10, order of the pages |
| EX-11 | 2.2, Dock icon |
| EX-12 | 2.1, main window |
| EX-13 | 2.5, sidebar |
| EX-14 | 2.2, opens on Connection |
| EX-15 | 2.4 and 2.5, title |
| EX-16 | 2.3, first row |
| EX-17 | 2.3 and 12.3, "Close Window" |
| EX-18 | 12.3, main menu |
| EX-19 | 2.2, second start |
| EX-20 | 2.2, login item |
| EX-21 | 2.2, open again |
| EX-22 | 2.4, no sidebar on G1 to G5 |
| EX-23 | Settings 8.6 |
| EX-24 | 12.3, Command-J |
| EX-26 | 4.1, large moon. 5.1, icon. 12.1, palette |
| EX-27 | 6.2, native `List` |
| EX-28 | 6.2, server information. 9.1, the commands. Not the account number (SE-8) |
| EX-33 | 5.3, switch. 12.3, menu "VPN" |
| EX-34 | 2.6, badge |
| EX-35 | 5.1, shapes |
| EX-36 | 5.1, !. 4.3, "Dismiss" of notice 5 |
| EX-37 | 5.1, arrows |
| EX-38 | 5.1, label |
| EX-39 | 5.2 item 1, 5.3 |
| EX-40 | 3.1, short form, in 5.2 item 1 |
| EX-41 | 5.3, texts with the pointer |
| EX-42 | 5.2 item 2 |
| EX-43 | 5.2 items 3 and 4 |
| EX-44 | 5.4 |
| EX-45 | 5.2 item 6 |
| EX-46 | 5.2 item 7 |
| EX-47 | 5.2 item 8 |
| EX-48 | 5.2 item 9 |
| EX-49 | 5.2 item 10, "Save Diagnostics…". Help 9.1 part 2 |
| EX-50 | 5.2 item 11 |
| EX-51 | 2.3, "Quit and Disconnect" in 5.2 item 12 and 12.3 |
| EX-52 | 5.2, the status menu |
| EX-53 | 3.5 "Quick Connect". 5.4 item 1 |
| EX-54 | 5.3, a click while off. 10.1, connect at launch. 12.3 "Connect to {place}" |
| EX-55 | 3.5 "Cancel Connecting" in 4.1 and in the toolbar. 5.3 "Click to Cancel" |
| EX-56 | 3.5 "Disconnect" in 4.1 and in the toolbar. 5.3 |
| EX-57 | 4.1, location menu |
| EX-58 | 3.1, headline and short form |
| EX-59 | 3.1, second line |
| EX-60 | 3.1 rows 17 to 20, 3.2 |
| EX-61 | 4.2, lock button. 5.2 item 2. 8.4 first row |
| EX-62 | 3.1 row 13. 4.1 location menu and 6.2 rows while connected |
| EX-63 | 3.1 rows 9 and 12 |
| EX-64 | 3.2, "Validating Account..." |
| EX-65 | 3.1 row 8, "Manage Account" |
| EX-66 | 4.2, route card |
| EX-67 | 4.2, row "Internet", "Check my Connection". 12.3 |
| EX-68 | 4.2, "Current Session". 6.2 part 1 |
| EX-69 | 4.2, "Latency" and "Protocol" |
| EX-70 | 6.2, "Reveal server info" |
| EX-71 | 6.2, "Compare the key on the page of {provider}" |
| EX-72 | 4.4, texts. 5.2 item 3 |
| EX-73 | 4.4, column "Shows" |
| EX-74 | 4.4, buttons. 5.2 item 4 |
| EX-75 | 7.4, "Disconnect and Open", for each web page |
| EX-76 | 2.2, `accountExpired`. Section Account |
| EX-77 | 3.1 rows 13 to 15: they stay until "Cancel Connecting" |
| EX-78 | 4.4 "Try Again". 6.2, a click on the running target |
| EX-79 | 3.1 rows 13 and 15, `{place}` in the headline |
| EX-80 | 4.3, 7.4, 8: the result is beside the control. 4.3, the end of a connect error |
| EX-82 | G4, bar with "Disconnect". 5.3 |
| EX-83 | 6.2 part 4 |
| EX-84 | 6.2, a click on a city row |
| EX-85 | 6.1 and 6.2, search |
| EX-86 | 6.2, pin. 4.1 and 5.4, pins |
| EX-87 | 6.2 part 2. 4.1, "Last chosen" |
| EX-88 | 6.1, reason line. 6.2, rows off |
| EX-89 | 6.2 and 6.3, no list |
| EX-90 | 6.1, `refresh`. The other times are in the daemon |
| EX-91 | 6.2, the row of a country |
| EX-92 | 6.2, server row |
| EX-93 | 6.2, "{n} cities · {n} servers" |
| EX-94 | 4.2, "Another Server". 4.4, `other` with one server. 5.2 item 6. 12.3 |
| EX-95 | 4.2, dialog |
| EX-96 | 6.3. 4.2, row "Entry relay". 12.3 "Choose Entry Relay…" |
| EX-97 | 6.3, pin of a relay |
| EX-98 | 4.4, `unknownExit` |
| EX-99 | 6.2, server row, "Data centre {n} · Tier {n}" |
| EX-100 | G4, field |
| EX-101 | G4, 65 s |
| EX-102 | G4, error line. 11.6 `req…` |
| EX-103 | G4, field without a content type |
| EX-104 | G4, legal line. About, link |
| EX-105 | G4, left column |
| EX-106 | G4, "Create an Account" |
| EX-107 | G4, "Start Trial" |
| EX-108 | G4, referral switch |
| EX-109 | G5 parts 1 to 4 |
| EX-110 | G5 part 5, dialog |
| EX-111 | G5 part 6, "Done", and the end after a payment |
| EX-112 | G5 part 7 |
| EX-113 | 2.4, G5 while `newAccount` is true |
| EX-114 | 7.1, table |
| EX-115 | 7.1, "Paid with: {funding}" |
| EX-116 | 7.1 and 2.5, "Refresh" |
| EX-117 | 7, `refresh` when the section opens. G5. The other times are in the daemon |
| EX-118 | 7.1, "Manage Payments" |
| EX-119 | 7.4, after "Manage Payments" |
| EX-120 | 7.3, "Manage Configurations" |
| EX-121 | 7.2, "Show", "Hide", "Copy" |
| EX-122 | 7.4, Touch ID |
| EX-123 | 7.4, clipboard. 7.2 and G5, text |
| EX-124 | 7.2, "Log out" and its dialog |
| EX-125 | 7.4, text of the dialog. The reset is in the daemon. 13, what stays |
| EX-126 | 7.3 and 7.4, "Delete Account" |
| EX-128 | 8, each control |
| EX-129 | 8.1, first switch |
| EX-130 | 8.1, second switch. 10.1 |
| EX-131 | 8.2, first choice |
| EX-132 | 8.2, six check boxes |
| EX-133 | 8.2, note about Mullvad |
| EX-134 | 8.2, help button |
| EX-135 | 8.2, second choice |
| EX-136 | 8.2, third choice |
| EX-137 | 8.2, footer |
| EX-138 | 8.3, radio group |
| EX-139 | 8.3, "Speed" |
| EX-141 | 8.3, footer. 4.4, only buttons change the protocol |
| EX-142 | 8.7, slider |
| EX-143 | 8.3, "Enable packet padding" |
| EX-144 | 8.3, "Small MTU compatibility" |
| EX-147 | 8.4, "On demand kill switch" |
| EX-148 | 8.4, strict switch. 4.4, `lockFailed` |
| EX-149 | 8.5, "Allow local network access" |
| EX-150 | 8.5, "Rotate WireGuard® key" |
| EX-151 | 8.5, "Automatic new key" |
| EX-152 | 8.7, "Relay SNI host" |
| EX-156 | 10.1: no place in a notification |
| EX-160 | Help 9.1 part 2, "Keep detailed logs". 9.2, check box |
| EX-161 | No control. 3.1 second lines, 4.2 route |
| EX-162 | 8.5, switch and its text |
| EX-163 | 3.1 rows 13 to 15, second line |
| EX-164 | 4.2, lock button and popover |
| EX-165 | 4.3 notice 5. 5.1 !. 5.2 item 2 |
| EX-166 | 4.2, popover. 4.3 notice 6 in strict mode |
| EX-167 | 4.4, `setupFailed` and `dnsFailed`. 3.2 second rule |
| EX-168 | G2, `serviceFault` |
| EX-169 | 2.3, last row. After a new start: 3.1 |
| EX-170 | 8.4, text of the kill switch. Else no control |
| EX-171 | G1 for the seconds without a daemon, then 3.1 rows 14 to 20 |
| EX-172 | No control. The next user sees 3.1 with "Disconnect" |
| EX-173 | 3.1 row 14 |
| EX-174 | 3.1 rows 17 to 20 stay. TCP/TLS: row 14 or 15 |
| EX-175 | 3.1, no change for 5 s, then row 12 or 15 |
| EX-176 | 4.3 notices 3 and 4. 4.4, `noRelay`. 5.2 items 3 and 4 |
| EX-177 | 4.4, `otherVpn`. 3.1 row 16 |
| EX-178 | No control: README. Strict mode: text of 8.4 |
| EX-179 | No control: README until O-14 |
| EX-180 | About 9.3, "Ombra on this Mac" |
| EX-181 | No control: daemon and README |
| EX-182 | No control: daemon |
| EX-183 | No control: daemon. A fault shows on G2 |
| EX-184 | 10.1, first row |
| EX-185 | 10.1, second row |
| EX-186 | 9.2, error text |
| EX-187 | 10.1, first sentence |
| EX-188 | 10.1: only two events |
| EX-190 | Help 9.1 |
| EX-192 | 9.2 |
| EX-194 | About 9.3 |
| EX-195 | About 9.3, "Who sees what" |
| EX-196 | About 9.3, "Open Source Licences" |
| EX-197 | Help 9.1 part 4 |
| EX-198 | About 9.3 part 5 |
| EX-199 | 4.3 notice 7 |
| EX-202 | Part 11, rules |
| EX-203 | 8.8. 4.2, last row, second lines and "Another Server". 4.4, `noAllowedServer` and `noRelay`. 5.3 and 5.4, places. 6.2 and 6.3, company, excluded rows and the question. DESIGN §2.5 has the row |
