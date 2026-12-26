# Ombra Mac research: the features of Ombra Android (OF)

Sources: Ombra Android at commit `9e89bd8` (version 0.2.22, `versionCode` 24). Official Obscura client at v1.189
(commit `5b695de`). This Mac repo, `docs/DESIGN.md` and `docs/research/ombra-product.md`.
Method: static read of source, strings and three screenshots. No app was run.

## Summary

1. Ombra Android has these things that no official Obscura UI file shows: entry relay choice, exit choice by country
   and by single server, a button that changes to another server of the same city, Speed mode (WireGuard over UDP),
   custom DNS servers, a WireGuard key-age setting, a screen lock for the account number, automatic clipboard clear,
   "who sees what", a referral switch, honest one-tap fixes for connect errors, and a route view with entry and exit.
2. The official app has things that Ombra Android does not have. See OF-64. The Mac app must keep them.
3. Four conflicts between Ombra and the official app need a decision of the lead. See "Conflicts".
4. The most important flow difference: in Ombra, a location choice is a stored setting. In the official app, a
   location click connects at once (OF-19).
5. The daemon must do two features, because the core does not do them on macOS: the LAN switch and custom DNS. Speed
   mode works with the core as it is, but has one weak point that needs a change in the Ombra repo (OF-24).
6. The earlier inventory `ombra-product.md` has errors and out-of-date verdicts. See OF-65.

## How to read

Path aliases:

| Alias | Path |
|---|---|
| `O/` | `~/Documents/Github/android/Ombra/` |
| `A/` | `O/app/src/main/java/app/ombra/` |
| `R/` | `O/app/src/main/res/` |
| `C/` | `O/rust/obscura-core/src/` |
| `U/` | `/private/tmp/ombra-mac-scratch/obscuravpn-client/` |
| `UI/` | `U/obscura-ui/src/` |
| `AP/` | `U/apple/client/` |
| `M/` | `~/Documents/Github/Ombra-Mac/` |

A file name without a path: `*View.tsx`, `Settings.tsx` and `About.tsx` are in `UI/views/`; `App.tsx` is in `UI/`;
`accountUtils.ts` is in `UI/common/`; `StatusMenu.swift` is in `AP/StatusItem/`; `CoreController.kt`, `SettingsSync.kt`
and `ServicePolicy.kt` are in `A/vpn/`; `Connect*.kt` files are in `A/ui/connect/`; the other `.kt` names are in the
folder that the entry names first.

String files: `ui.xml` = `R/values/strings_ui.xml`, `set.xml` = `R/values/strings_settings.xml`,
`loc.xml` = `R/values/strings_locations.xml`, `about.xml` = `R/values/strings_about.xml`,
`vpn.xml` = `R/values/strings_vpn.xml`, `app.xml` = `R/values/strings.xml`, `en.json` = `UI/translations/en.json`.

Fields of an entry:
- **Android**: what the user sees and does. Exact labels are in quotation marks.
- **Core**: the command and the JSON shape, or "app only".
- **Official**: `same`, `differs` or `absent` for the official Mac app.
- **Mac**: does it make sense on a Mac: `yes`, `other form` or `no`.
- **Verdict**: `official-same`, `official-adapted`, `ombra-extra`, `later` or `dropped` (classes of rule E3).

"Absent" means: I searched `UI/` and `U/apple/` and found no such control.

## Conflicts that the lead must close

| # | Subject | Official | Ombra | Note |
|---|---|---|---|---|
| X1 | Packet padding default | Off (experimental switch) | On | E1 wants official defaults. Ombra has padding on as an owner decision, and `M/docs/DESIGN.md` F11 has padding always on. Recommendation: on, and the README says it |
| X2 | Location click | Connects at once | Stores the choice only | Recommendation: official flow. Keep the Ombra choices inside it (OF-19) |
| X3 | Local network | Reachable (non-strict) | Blocked | E4 decides: reachable. A switch to block it stays as an extra (OF-33) |
| X4 | State words | Connected, Connecting, Disconnected | Protected, Not protected | E5 decides: official words. `M/docs/DESIGN.md` §8.4 still says "Protected" |

---

## 1. Visual identity and habits

### OF-1 Palette
Source: `A/ui/theme/Color.kt:14-125`. A unit test holds each text colour at 4.5:1 or more (`ThemeContrastTest`).

Brand: fill `#FF6025`. Ink `#1B1D20` (text or glyph on orange, and the darkest neutral). A vertical gradient
`#FF7A49` to `#FF6025` is only on the main action (`Color.kt:14-23`).

| Role | Dark | Light |
|---|---|---|
| Primary (tint, accent text, section headers) | `#FF7A49` | `#B33A12` |
| Text on primary | `#2B0D00` | `#FFFFFF` |
| Primary container / text on it | `#5C2410` / `#FFC7B2` | `#FFE3D8` / `#5C1F06` |
| Secondary container / text on it | `#34383D` / `#E3E6E8` | `#E3E7E8` / `#232629` |
| Window background | `#1B1D20` | `#F6F8F7` |
| Card (surfaceContainer) | `#222528` | `#EEF1F0` |
| Raised (high / highest) | `#2B2E33` / `#34383D` | `#E8EBEA` / `#E1E5E4` |
| Sheet (low) / lowest | `#1F2124` / `#141618` | `#FFFFFF` / `#FFFFFF` |
| Text / quiet text | `#ECEEED` / `#AEB4BA` | `#1B1D20` / `#4F555B` |
| Outline / hairline | `#80878E` / `#3A3F45` | `#6E747A` / `#D3D8D9` |
| Error / error container / text on it | `#FF7D75` / `#4F1715` / `#FFB5B3` | `#C02A24` / `#FDE3E2` / `#7A0B07` |
| Success (only "protected", "active", "on", "in use") | `#4CC35A` | `#1A7228` |
| Success container / text on it | `#173D1D` / `#B0F2B6` | `#DCF9DF` / `#0C4F15` |

Rules in the code: green keeps its meaning also with wallpaper colours (`Color.kt:100-103`). Orange is a fill with ink
text, never white text (`Color.kt:14`). `M/Sources/OmbraKit/Palette.swift` already has the same values.

### OF-2 Icon and mark
Source: `R/drawable/ic_launcher_foreground.xml`, `ic_launcher_monochrome.xml`, `ic_notification.xml`,
`R/values/colors.xml`, `O/docs/images/icon.png`.
- A moon disc in light and shadow on `#FF6025`. Viewport 108, disc diameter 48, centre (54, 54).
- Lit crescent, white: `M54,30 A24,24 0 0,0 54,78 A10,24 0 0,1 54,30 Z`.
- Shadow, `#1B1D20`: `M54,30 A10,24 0 0,0 54,78 A24,24 0 0,0 54,30 Z`.
- One-colour form: the crescent is solid, the shadow side has 40 % alpha (`#66`).
- Status glyph, viewport 24: `M13,4 A8,8 0 1,0 13,20 A4,8 0 1,1 13,4 Z`.
- In the app the mark sits on a soft nine-lobe shape ("cookie") in brand orange, art scaled 1.3
  (`A/ui/components/States.kt:36-45`). It is at the top of Connect (28 dp), on Welcome (112 dp) and on About (72 dp).
- Shortcut icons: connect = orange status glyph, disconnect = grey ring `#6E7378` (`R/drawable/ic_shortcut_*.xml`).

### OF-3 Typography and icons
Source: `A/ui/theme/Type.kt`, `A/ui/components/Icons.kt`.
- UI font Manrope (bundled). Headlines and titles are SemiBold. Tracking: display -0.02 and -0.015 em, headlines
  -0.015, -0.01, -0.005 em. Body is Regular, small body Medium, labels SemiBold (`Type.kt:40-65`).
- Mono font JetBrains Mono for account numbers, keys, IP addresses and server ids. 14 sp; account number 22 sp
  (`Type.kt:82-92`).
- Live numbers use tabular figures: large 22 sp SemiBold, small 15 sp SemiBold (`Type.kt:66-80`).
- Icons are Material Symbols Rounded.
- Mac: system fonts (SF Pro, SF Mono, `.monospacedDigit()`) and SF Symbols (Mac rule). Suggested symbols: power,
  `checkmark.shield`, `exclamationmark.triangle`, `laptopcomputer`, `globe`, `server.rack` (relay),
  `gauge.with.needle` (fastest), `pin` / `pin.fill`, `arrow.clockwise` (rotate), `arrow.down` / `arrow.up`.

### OF-4 Shape, space, motion
- Corner radii 6, 10, 16, 22, 26, 30, 34, 48 dp. Cards use 22 dp. Notices use 16 dp (`A/ui/theme/Shape.kt:7-16`).
- Spacing on a 4 dp grid: 2, 4, 8, 12, 16, 24, 32, 48. Screen side padding 20 dp. Content width 560 dp at most
  (`A/ui/theme/Spacing.kt:6-20`).
- Motion is short and spring-based. With "Remove animations" there are no loops and no morph
  (`A/ui/theme/Theme.kt:53-63`). Haptics on connect, disconnect, protected and rotate
  (`A/ui/components/ConnectControl.kt:137-160`, `RouteCard.kt:189-208`). Mac: no haptics, no shape morph.

### OF-5 Layout habits: how the screens are built
This is what must feel the same on the Mac.
- **Three destinations**: Connect, Locations, Settings (`ui.xml:4-6`, `A/ui/nav/Route.kt:24-38`).
- **Connect** is one column with three zones: brand row at the top; status headline, the large round control and its
  action word in the middle; notices, route card and live card at the bottom, 12 dp apart
  (`A/ui/connect/ConnectScreen.kt:104-190`).
- **Cards** are for one object with many facts: route, live stats, account status, account number, "who sees what".
- **Grouped lists** are for choices and settings: rows on one rounded surface, with a small section title in the
  primary colour above and a small quiet note below (`A/ui/components/Lists.kt:40-59`, `settings/SettingsTexts.kt:49-57`).
- A row is: optional icon or flag, title, one quiet line, and one trailing control (switch, chevron, check, link sign,
  value) (`Lists.kt:115-160`). A radio choice has the button first (`Lists.kt:190-210`).
- **A navigation row shows the current value** as its quiet line, for example "Stealth, with padding", "Obscura DNS,
  2 block lists" (`A/ui/settings/SettingsScreen.kt:193-223`, `set.xml:29-53`).
- **States**: headline word + colour. Green = protected, red = blocked by a fault, normal text = all other states
  (`A/ui/components/Status.kt:41-90`). A problem shows as an inline notice box with one action button, next to the
  thing that it changes. Two tones: error and information (`Status.kt:93-141`).
- A dangerous action has a confirm dialog with a red button (`A/ui/components/Overlays.kt:23-50`).
- A failed request shows as a short bottom message (`A/ui/components/Screens.kt:42-51`).
- Detail lists open in a bottom sheet (`Overlays.kt:53-75`). Empty lists show a round tinted icon, a title, a
  sentence and one button (`States.kt:48-89`).
- The screenshots (`O/docs/screenshots/connect.png`, `locations.png`, `settings.png`) show a calm dark screen, one
  orange accent, green only for the live state, flag emoji in round nodes, and large titles. They are older than the
  code: `connect.png` has a second line under "Protected" that the code removed in 0.2.16, and it has no rotate
  button (added in 0.2.20). The code is the truth.

### OF-6 Tone of the texts
- Plain and honest. The app speaks about itself as "Ombra" and to the user as "you".
- Each choice states its cost: "Slower than Speed.", "Uses more upload bandwidth." (`set.xml:114-127`).
- Each error says what happens next and what to do: "Ombra tries again.", "Log out and enter it again."
  (`ui.xml:95-110`).
- A risk has its name: "This is a DNS leak on purpose" (`set.xml:160-161`).
- Short sentences. No exclamation marks. No marketing words. British spelling ("tunnelling", "colours", "licences").
  The official app uses American spelling ("Licenses"). The Mac app must select one.

---

## 2. Structure, state and the connect screen

### OF-7 Screens and navigation
- Android: tabs Connect, Locations, Settings. Pages under Settings: Account, Connection, DNS, Split tunnelling,
  Appearance, Advanced (with Debug bundle), About (with Licences) (`A/ui/nav/Route.kt:27-30`,
  `A/ui/nav/MainShell.kt:96-145`). Without a login, only the onboarding flow (`A/ui/AppViewModel.kt:26-36`).
- Official: **differs**. Sidebar with Connection, Location, Account, Settings, Help, About, Apps; Developer is hidden
  (`AP/ContentView.swift:64-70`). Also a status menu (OF-64).
- Mac: other form. Verdict: official-adapted. Keep the official section names. Put Ombra extras inside them.

### OF-8 Start states
- Android: nothing for 400 ms, then a spinner. After 8 s: "The VPN service does not answer" / "Close Ombra and open it
  again. If this goes on, restart the phone." (`ui.xml:177-178`, `A/ui/OmbraApp.kt:42-63`).
- Official: **differs**: splash "Loading initial app status", with a debug bundle button after 5 s
  (`UI/views/SplashScreen.tsx:22-39`).
- Mac: yes. The design already has `ServiceView` (`M/docs/DESIGN.md` §8.6). Verdict: official-adapted.

### OF-9 Connection states and headline
Android (`A/ui/connect/ConnectState.kt:17-27`, `ConnectScreen.kt:221-319`, `ui.xml:23-36`):

| State | Headline | Second line | Action word under the control |
|---|---|---|---|
| no status yet | "Starting" | "Waiting for the VPN service" | "Please wait" |
| disconnected | "Not protected" | none; with lockdown: "Android blocks all traffic until Ombra connects again" | "Connect" |
| connecting | "Connecting" | "Racing the relays for the fastest path" | "Cancel" |
| reconnecting | "Reconnecting" | "Traffic waits until the tunnel is back" | "Cancel" |
| connected | "Protected" (green) | none | "Disconnect" |
| disconnecting | "Disconnecting" | "Closing the tunnel" | "Please wait" |
| error that retries cannot fix | "Cannot connect" (red) | "This needs your action" | "Cancel" |
| error that retries go on for | the state word | "Ombra keeps trying, see below" | "Cancel" |

- The app shows "connecting" or "disconnecting" at once after a tap, before the core answers, for 20 s at most
  (`A/ui/connect/ConnectViewModel.kt:109-119`, `140`).
- Official: **differs**. "Connected to Obscura" / "Enjoy the free and open internet!"; "Connecting to {city}" /
  "Please wait a moment..."; "Reconnecting to Obscura"; "Disconnecting"; "Not connected to Obscura" / "Connect to enjoy
  seamless privacy protection"; offline: "Disconnected" / "Connect to the internet to enable Obscura"; "Validating
  Account..." (`UI/views/ConnectionView.tsx:89-116`). Location view card: "Traffic is protected", "Traffic is
  suspended" (`UI/views/LocationView.tsx:313-329`).
- Mac: yes. Verdict: official-adapted (rule E5: official words; the lock state is a second line). Keep the Ombra
  second lines for connecting and reconnecting: they are honest and useful.

### OF-10 Connect control
- Android: one large round button (164 dp) with a soft halo. Ready: orange gradient, ink power glyph. Working: grey,
  orange glyph, slow turn (8 s) and pulse (1.4 s). Connected: green container, green shield with check, circle.
  Problem: red container, warning glyph. No status: grey. The action word is below it
  (`A/ui/components/ConnectControl.kt:59-214`, `ConnectScreen.kt:120-140`). Disabled while "Starting" and
  "Disconnecting".
- Official: **differs**. A wide button "Quick Connect", "Cancel Connecting", or "Manage Account" (account without
  time); "Connect" / "Disconnect" / "Cancel" next to the city menu; a mascot and decorations
  (`ConnectionView.tsx:149-181`, `600-627`).
- Mac: other form (Liquid Glass button, same colour meaning, no own animation). Verdict: official-adapted. The label
  "Quick Connect" comes from the official app.

### OF-11 Route card: This device, Entry relay, Exit, Internet
- Android: one card with a vertical line through four stops: "This device"; "Entry relay · sees your IP";
  "Exit · sees your traffic"; "Internet". The line turns green when connected. Entry and Exit are buttons that open
  Locations on that side (`A/ui/components/RouteCard.kt:70-113`, `ui.xml:44-58`).
- A hop shows: automatic = "Fastest" / "Chosen when you connect" with a gauge or relay icon; a city = city name /
  "Country · provider" (exit, connected) or "Country · server id" (chosen server); a country only = country name /
  "Any city"; the flag emoji is in the node (`RouteCard.kt:136-187`, `245-258`, `Places.kt:6-23`).
- When connected, the card shows the live relay and exit. Else it shows the choice
  (`ConnectState.kt:74-100`, `150-175`).
- Core: app only. Data: `Status.vpnStatus` and the settings.
- Official: **absent** as a route with choices. It has a bottom bar "Your device" - "Obscura" - "Blind Relay" -
  "Internet" without places (`ConnectionView.tsx:183-250`).
- Mac: yes. It is the best place for the Ombra extras. Verdict: ombra-extra.

### OF-12 Rotate exit button
- Android: a circular-arrow button on the Exit row (accessibility text "Use another server in this city"). The icon
  turns one time for each tap (`RouteCard.kt:172-208`). The first use shows a dialog one time: title "Change the exit
  server", text "This button connects you to another server in the same country and city. Websites and services then
  see a different IP address." + "Use it when a service blocks the address of your exit. The new server becomes your
  exit choice.", buttons "Change server" and "Cancel" (`ui.xml:52-55`, `ConnectScreen.kt:169-177`, `195-206`).
- Rule (`ConnectState.kt:99-116`): the current server is the connected exit, else the chosen single server. The next
  one is the next id, in sorted order, among the exits with the same `country_code` and `city_code`. After the last
  comes the first. The button is hidden when there is no current server or the city has one server. It never changes
  the city (owner decision).
- Core: it stores `exit = {"exit":{"id":"<next>"}}` and sends `setTunnelArgs` with `active: null`. A live tunnel
  reconnects. The choice stays: after it, the picker shows that single server as selected
  (`ConnectViewModel.kt:90-97`).
- Official: **absent** (only "Rotate WireGuard key").
- Mac: yes (button on the exit row and one status-menu item). Verdict: ombra-extra.

### OF-13 Live figures
- Android: a card that shows only when connected: "Download" and "Upload" (bit/s, kbit/s, Mbit/s, Gbit/s, three
  significant digits), then "Latency" ("28 ms"), "Protocol" ("Stealth", "Speed", "TCP/TLS"), "Session" (m:ss or
  h:mm:ss). An info button opens the details (OF-14). A dash shows until there are two samples
  (`A/ui/components/LiveStats.kt:45-108`, `A/ui/connect/Traffic.kt:22-79`, `ui.xml:61-74`).
- Core: `{"getTrafficStats":{}}` each second, only while the screen shows. Result:
  `{"connId":str,"connectedMs":num,"txBytes":num,"rxBytes":num,"latestLatencyMs":num}`. The rate uses the
  `connectedMs` difference, so a reconnect does not give a false rate.
- Official: **differs**. Status menu "Live Usage" with Upload and Download in bytes per second, and arrows on the menu
  bar icon (`AP/StatusItem/BandwidthStatus.swift:9-97`, `StatusMenu.swift:140`, `590-605`). "Current Session" time in
  the Location view (`LocationView.tsx:406-422`). No latency and no protocol name.
- Mac: yes. Verdict: official-adapted (official rates in the menu) plus ombra-extra (latency, protocol).

### OF-14 Connection details and exit key check
- Android: sheet "Connection details": "Entry relay" (id), "Relay address" ("IP, port(s) 443, ..."), "Exit server"
  (id), "Exit operator", "Transport" ("WireGuard in QUIC", "WireGuard in TCP/TLS", "WireGuard over UDP"),
  "Exit public key", "Your public key". Values are selectable. Link "Compare the key on the page of <operator>" opens
  `provider_url` in the browser, only when it starts with `https://` (`A/ui/components/ConnectionDetailsSheet.kt:29-81`,
  `ConnectState.kt:117-129`, `ui.xml:76-92`). Also reachable from Advanced: "Relay, exit and keys" / "Compare the exit
  key with the key of its operator" / "Connect to see them" (`set.xml:218-220`).
- Core: app only, from `vpnStatus.connected` (`relay`, `exit`, `transport`, `exitPublicKey`, `clientPublicKey`).
- Official: **differs**. "Secured by {provider}" + "Reveal server info": "Node", "Public key", "Matches published key
  for {id}" (link). No relay, no address, no own key (`LocationView.tsx:450-540`).
- Mac: yes. Verdict: official-adapted (official rows plus the relay rows and the own key).

### OF-15 Connect errors and one-tap fixes
- Android: an error notice above the route card, with an optional button. A transient error shows only after errors
  continue for 5 s. An error that retries cannot fix shows at once
  (`A/ui/connect/ConnectErrors.kt:13-96`, `A/ui/Messages.kt:34-65`, `ui.xml:94-115`).
- Fatal: `accountExpired`, `invalidAccountId`, `noSlotsLeft`, `noLongerSupported`, `notLoggedIn`,
  `udpHandshakeFailed`.

| `connectError` | Text | Button |
|---|---|---|
| `accountExpired` | "Your account has no time left. Add time to connect again." | "Open account" |
| `apiError` | "The Obscura API answered with an error. Ombra tries again." | none |
| `apiRateLimitExceeded` | "Too many requests to the Obscura API. Ombra tries again in a moment." | none |
| `apiUnreachable` | "Cannot reach the Obscura API. You may be offline, or this network blocks it." | none |
| `invalidAccountId` | "Obscura does not accept this account number. Log out and enter it again." | "Open account" |
| `noInternet` | "No internet connection. Ombra connects when the network is back." | none |
| `noLongerSupported` | "This version of Ombra is too old for the Obscura servers. Update the app." | none |
| `noRelay`, relay chosen | "Cannot reach the entry relay that you chose." | "Use fastest relay" |
| `noRelay`, TCP/TLS | "Cannot reach any relay over TCP/TLS. This network may block VPN traffic." | none |
| `noRelay`, other | "Cannot reach any relay. This network may block QUIC (UDP)." | "Use TCP/TLS" |
| `noSlotsLeft` | "All device slots of your account are in use. Disconnect another device, or delete a WireGuard configuration on obscura.com." | none |
| `notLoggedIn` | "You are logged out. Log in to connect." | none |
| `udpHandshakeFailed` | "UDP seems blocked on this network. Switch to Stealth?" | "Switch to Stealth" |
| `other`, chosen exit not in list | "The exit location that you chose is not in the server list now. Choose a different location." | "Use fastest exit" |
| `other`, one server chosen | "The connection failed. The exit server that you chose may be down. Ombra tries again. If this goes on, use a different exit." | "Use fastest exit" |
| `other`, else | "The connection failed. Ombra tries again. If this goes on, send a debug bundle from Settings." | none |

- Core: a fix is a settings change (`ConnectViewModel.kt:79-90`), so it sends `setTunnelArgs` (and the TCP/TLS flag).
- Official: **differs**. A red toast with fixed texts (`vpnError-*`), no fix button
  (`UI/App.tsx:127-139`, `en.json:394-414`).
- Mac: yes. Verdict: ombra-extra (fix buttons and the state-dependent texts). For official-only codes, keep the
  official words.

### OF-16 Other notices on Connect
- Account without time, disconnected: "Your account has no time left. Add time to connect." + "Open account"
  (`ui.xml:119`, `ConnectScreen.kt:272-279`). Official: **differs** (title and a "Manage Account" button,
  `ConnectionView.tsx:89-116`, `168-170`). Verdict: official-adapted.
- VPN permission refused: "Ombra needs the VPN permission to connect. If another VPN app is set to always-on, turn that
  off first." and "Another VPN is set to always-on in Android settings. Turn it off there to use Ombra." (`ui.xml:116-118`).
  Mac: no (Android consent). Verdict: dropped. The Mac needs its own "other VPN" notice (`M/docs/DESIGN.md` §6.13).
- Battery restriction hint with "Open app settings" (`ui.xml:40-41`, `ConnectScreen.kt:152-161`). Mac: no. Dropped.

---

## 3. Locations: exit and entry relay

### OF-17 Locations screen
- Android: title "Locations"; a two-part switch "Exit" / "Entry relay"; search field "Search a country or city"; then
  the list (`A/ui/locations/LocationsScreen.kt:83-200`, `loc.xml`). Order: "Fastest exit" or "Fastest relay" ("Ombra
  picks the best one when you connect"); "Pinned"; "All locations": countries, then cities, then single servers
  (`A/ui/locations/LocationTree.kt:249-275`). Countries and cities are sorted by name in the user language.
- Rows: country = flag, name, "3 cities · 7 servers", unfold chevron; city = "2 servers", pin (exit side), chevron;
  server = id in mono, exit side "Provider · Data centre N · Tier N", relay side "City · IP address", pin (relay side)
  (`LocationsScreen.kt:256-335`).
- A tap on a country, city or server selects that level. A check mark shows the choice. "· Connected" in green shows
  the location in use (`LocationsScreen.kt:337-406`). Folded by default, but open on the path to the choice
  (`LocationTree.kt:221-228`).
- Search ignores case and accents. A country match (name, or start of the code) shows all its cities
  (`LocationTree.kt:277-343`).
- States: "Loading the list" for 3 s; "No list yet" + reason + "Load the list"; "No locations"; "Nothing found for
  “x”" + "Search for a country, a city or a two-letter country code." (`loc.xml:30-38`, `LocationsScreen.kt:203-254`).
- Core: `getExitList` and `getRelayList` long polls; "Load the list" sends `refreshExitList` and `refreshRelayList`
  with `{"freshness":60000}` (`A/vpn/CoreController.kt:206-211`).
- Official: **differs** (OF-18 to OF-22). Mac: yes (Location window with a sidebar-style list, `.searchable`).
  Verdict: official-adapted.

### OF-18 Exit choice: Fastest, country, city, single server
- Core: `TunnelArgs.exit` = `{"any":{}}` | `{"country":{"country_code":"ch"}}` |
  `{"city":{"country_code":"ch","city_code":"zrh"}}` | `{"exit":{"id":"..."}}` (`A/core/model/Selectors.kt:10-32`).
  Upstream core accepts all four. No fork patch is necessary.
- Default: Fastest.
- Official: **differs**. City only, plus `any` for Quick Connect (`ConnectionView.tsx:173`, `569-571`;
  `LocationView.tsx:63-68`; `AP/StatusItem/StatusMenu.swift:101-103`, `419-447`). Grouped by continent (North America,
  Europe, Latin America, Asia, Africa, Oceania), city cards with flag and country (`LocationView.tsx:154-175`,
  `UI/common/exitUtils.ts`).
- Mac: yes. Verdict: official-same for Fastest and city; ombra-extra for country and single server.

### OF-19 What a choice does (the model)
- Android: a choice is stored in the app settings and the screen goes back to Connect. When connected, the core
  reconnects at once. When disconnected, nothing connects: the next "Connect" uses the choice
  (`LocationsViewModel.kt:119-126`, `A/vpn/SettingsSync.kt:35-36`, `MainShell.kt:111`).
- Official: **differs**. A click connects at once (`LocationView.tsx:44-69`, `ConnectionView.tsx:550-572`). The main
  button "Quick Connect" always uses `any` (`ConnectionView.tsx:173-178`). The status-menu switch and "Automatically
  connect at launch" use the last used exit (`AP/StatusItem/ObscuraToggle.swift:110`, `AP/app_state.swift:82`).
  "Last chosen" marks the last specific city (`LocationView.tsx:117-135`). Core fields: `lastExit` (last used,
  can be `any`) and `lastChosenExit` (last specific choice) (`C/client_state.rs:603-610`).
- Mac: yes. Verdict: official-same (see X2). The entry relay is different: it is a preference that applies to each
  connect.

### OF-20 Entry relay choice
- Android: the "Entry relay" side of Locations, and the Entry stop of the route card. "Fastest" or a country, city or
  single relay. Default: Fastest.
- Core: `TunnelArgs.relay` = `{"any":{}}` | `{"relay":{"id":"..."}}` | `{"country":{"country_code"}}` |
  `{"city":{"country_code","city_code"}}` (`Selectors.kt:42-64`, patch P1, `O/rust/UPSTREAM.md:28`). List:
  `{"getRelayList":{"knownVersion":null|"<base64>"}}` (patch P2, `UPSTREAM.md:29`).
- What it changes: the core filters the relays before the race. No match or a dead relay gives `noRelay` (OF-15). A
  change while connected reconnects. In Speed mode with one matching relay there is no race (patch P43).
- Official: **absent**. `TunnelArgs` has only `exit` (`UI/bridge/commands.ts:124-127`). The UI says "Blind Relay" and
  never names it.
- Mac: yes. Verdict: ombra-extra.

### OF-21 Pinned places
- Android: a pin button on each city row (Exit side) and on each server row (Entry side). Pins show in "Pinned" at
  the top, in the order of pinning (`LocationTree.kt:118-145`, `LocationsScreen.kt:392-403`).
- Core: exit pins `{"setPinnedExits":{"exits":[{"country_code","city_code","pinned_at":<unix s>}]}}` (replaces the
  list). Relay pins are app only (`Settings.pinnedRelays`, ids).
- Official: exit city pins are **same** (`LocationView.tsx:71-93`); they also show in the status menu under "Pinned
  Locations" with the hint "Pinned locations will appear here" (`StatusMenu.swift:381-433`). Relay pins are
  **absent**. Official unpin has a bug: it compares `loc.country_code` with itself, so it removes all pins with that
  city code (`LocationView.tsx:77-80`). Ombra fixed it (`LocationTree.kt:140-145`). Do not copy the bug.
- Mac: yes. Verdict: official-same (exit pins, stored in the core); ombra-extra (relay pins).

---

## 4. Transport

### OF-22 Protocol choice
- Android: Settings › Connection › "Protocol", three radio rows. Default "Stealth". Note "A change while connected
  reconnects at once." (`A/ui/settings/ConnectionScreen.kt:36-132`, `set.xml:113-117`, `ui.xml:72-74`).
  - "Stealth": "WireGuard inside QUIC, as web traffic uses. Many firewalls let it pass, but a network that inspects
    traffic closely can identify it. Slower than Speed. Ombra talks to the Obscura API outside the tunnel, so the
    network can see the API name."
  - "Speed": "Plain WireGuard over UDP. The fastest, but networks can see and block it and can tell which exit server
    you use. The relay cannot check that packets come from you."
  - "TCP/TLS": "For networks that block UDP. The slowest: use it only when the other two fail."
- Core: `TunnelArgs.mode` = `"quic"` | `"tcpTls"` | `"wireguardUdp"`; for TCP/TLS the app also sets
  `{"setFeatureFlag":{"flag":"tcpTlsTunnel","active":true}}` (`SettingsSync.kt:27-28`). The live value is
  `vpnStatus.connected.transport`.
- Official: **differs**. QUIC is the default with no name. TCP/TLS is a switch "Use TCP/TLS tunnel" in a closed
  "Experimental" group, with the warning "This may reduce performance and slightly increase bandwidth usage"
  (`UI/views/Settings.tsx:215-249`, `399-415`; `en.json:175-177`).
- Mac: yes (Settings, one picker). Verdict: official-adapted for Stealth and TCP/TLS.

### OF-23 No silent fallback
- Rule of Ombra: Speed never changes to Stealth, and Stealth never to Speed, without a user action
  (`O/docs/DESIGN.md:401-405`, `UPSTREAM.md:32`). The UI only offers "Switch to Stealth".
- Official: absent (no Speed). Mac: yes. Verdict: ombra-extra.

### OF-24 Speed mode (WireGuard over UDP)
- Core: patch P5. The relay race measures the round trip over QUIC, then WireGuard goes over UDP to the relay. The
  exit sees the same two-hop model. The core makes an API tunnel and deletes it on disconnect; it also deletes
  leftovers at the next start and at logout (`UPSTREAM.md:32`). No answer in about 5 s gives `udpHandshakeFailed`;
  retries wait 5, 10, 20, 40, then 60 s.
- Official: **absent**.
- Mac: yes. The core code is not Android-only; macOS sends one datagram for each system call
  (`C/quicwg.rs:1622`, `1699`). Weak point: the list of ICMP error numbers to ignore is empty on macOS
  (`C/quicwg.rs:1058-1068`), so an error such as `EMSGSIZE` or `EHOSTDOWN` ends the receive loop and the tunnel
  reconnects (`core-boundary.md` CB-26; not tested).
- Verdict: ombra-extra. Later, in the Ombra repo: add a macOS list to `ICMP_ERRNOS` in
  `rust/obscura-core/src/quicwg.rs`. Daemon duty: disconnect cleanly, so that the API tunnel is deleted.

### OF-25 Packet padding
- Android: Settings › Connection › "Stealth" › switch "Packet padding". Help: "Gives all packets that this phone sends
  the same size. Packets from the relay keep their sizes. Uses more upload bandwidth." Default **on**. Disabled in
  other protocols, with "These work only with Stealth." (`set.xml:125-130`, `A/ipc/Settings.kt:27`).
- Core: `{"setFeatureFlag":{"flag":"quicFramePadding","active":bool}}`. The core default is off. A change reconnects a
  Stealth tunnel (patch P1).
- Official: **differs**. "Enable packet padding" in "Experimental", default off: "Make network packets a uniform size to
  mitigate against size-based packet correlation by global network observers." + "Enabling this feature may slightly
  increase bandwidth usage" (`en.json:172-174`).
- Mac: yes. Verdict: official-adapted (see X1). Say "this Mac sends", not "this phone sends".

### OF-26 MTU options
- "Small-MTU compatibility" (Stealth only, default off): "For networks that drop large packets. Lowers the speed a
  little." (`set.xml:128-129`). Core: `setFeatureFlag` with `forceSmallMtu`. Official: **same** feature, label "Small
  MTU compatibility" (`en.json:166`). Verdict: official-same.
- "Tunnel MTU" slider (Speed only): 1280 to 1420 bytes, steps of 10, default 1280, value in mono, stored when the
  finger lifts. Help: "Larger packets are faster. If pages stall, go back to 1280. If they still stall, use Stealth
  with Small-MTU compatibility." (`ConnectionScreen.kt:95-125`, `set.xml:118-124`, `SettingsChanges.kt:40-49`).
  Core: `TunnelArgs.udpMtu`, sent only with `wireguardUdp`. Official: **absent**. Mac: yes, in an advanced place.
  Verdict: ombra-extra.

### OF-27 Relay SNI host
- Android: Settings › Advanced › "Hosts" › "Relay SNI host" ("The name that the relay connection shows to the
  network"), field with placeholder "Default", button "Save". Invalid: "Enter a host name, for example cdn.example.org".
  Note: "For networks that block Obscura. Leave empty for the default. Both apply at once: a new SNI host reconnects a
  Stealth or TCP/TLS tunnel." (`A/ui/settings/AdvancedScreen.kt:92-103`, `158-191`; `set.xml:210-217`;
  `Addresses.kt:101-110`).
- Core: `{"setSniRelay":{"host":str|null}}`. Core default `example.com` (`C/constants.rs:12`).
- Official: **differs**: only in the hidden Developer view ("Set Relay SNI", `UI/views/DeveloperView.tsx:97-119`).
- Mac: yes, in an advanced place. Verdict: ombra-extra. The daemon must check the host name.

### OF-28 Backup API host
- Android: "Backup API host": "An extra address for the Obscura API, after the Obscura backup address. It gets your
  account number and token, also when the Obscura API works, so enter only a host that Obscura publishes."
  (`set.xml:213-214`, `A/ipc/Settings.kt:44`).
- Core: `{"setApiHostAlternate":{"host":str|null}}` (patch P15 keeps the Obscura backup domain first).
- Official: **differs**: hidden Developer view only (`DeveloperView.tsx:74-96`).
- Mac: possible, but not safe: a user-interface setting could make the root daemon send the account number to another
  host (OMBRA-SEC-007, `O/docs/DESIGN.md`; `ombra-product.md` OP-16). Verdict: dropped, reason security (goal 1).

---

## 5. DNS

### OF-29 Block lists
- Android: Settings › DNS › "Block lists": six switches "Ads", "Trackers", "Malware", "Adult content", "Gambling",
  "Social media". All off. Notes: "Mullvad DNS blocks these names. This works only on exits that Mullvad runs."; on
  another exit "The exit in use is not run by Mullvad, so the block lists do not apply now."; with custom or network
  DNS they are disabled: "Block lists work only with Obscura DNS: custom servers or network DNS turn them off."
  (`A/ui/settings/DnsScreen.kt:48-103`, `set.xml:136-145`). Summary row: "Obscura DNS through the tunnel" or "Obscura
  DNS, N block list(s)".
- Core: `{"setDnsContentBlock":{"value":{"ad":b,"tracker":b,"malware":b,"adult":b,"gambling":b,"socialMedia":b}}}`
  (all six are necessary). The core then gives DNS `100.64.0.<bits>` only when the exit provider is "Mullvad VPN"
  (`C/network_config.rs:14`, `109-118`, `153-158`).
- Official: **same** function. Card "DNS Settings": radio "Use Obscura DNS" with six checkboxes "Block ads" and more,
  and a help link (`Settings.tsx:38-95`, `en.json:131-137`).
- Mac: yes. Verdict: official-same (official labels). Keep the Ombra "does not apply now" note.

### OF-30 Custom DNS servers
- Android: "Custom DNS servers": a list with a delete button for each, a field "IPv4 or IPv6 address" (placeholder
  "9.9.9.9") and "Add". Errors: "Enter an IP address, not a name", "This address is the phone itself", "This address
  points to no server", "A multicast address cannot be a DNS server", "This server is in the list already". Note:
  "They replace Obscura DNS. All queries go through the tunnel, also to a local address, so a server on your local
  network (for example your router) cannot answer. The server sees the names you look up." Default: empty. Disabled
  with network DNS (`DnsScreen.kt:105-175`, `Addresses.kt:4-33`, `set.xml:146-156`). Summary: "Custom: 9.9.9.9 and 1
  more".
- Core: none. The app replaces the DNS servers when it builds the TUN, adds a host route through the tunnel for each
  server, and sends `{"refreshOsNetworkConfig":{}}` for a live change (`A/vpn/TunPlan.kt:66-85`,
  `CoreController.kt:105-130`).
- Official: **absent** (only a system DNS profile).
- Mac: yes; the daemon does it (publish these servers, host routes through `utun`, allow them in `pf`). No change in
  the Ombra repo. Verdict: ombra-extra.

### OF-31 Network DNS (system DNS)
- Android: "Expert" › switch "Use the network's DNS": "DNS queries go outside the tunnel. The network sees every name
  you look up." Confirm dialog "Send DNS outside the tunnel?" / "This is a DNS leak on purpose: the network you are on,
  often your provider, sees every name you look up. Use it only where the network needs its own DNS." / "Use network
  DNS". Default off (`set.xml:157-162`, `DnsScreen.kt:100-124`).
- Core: `{"setUseSystemDns":{"enable":bool}}`; `OsNetworkConfig.useSystemDns`.
- Official: **differs** in meaning and words: radio "Use installed custom system DNS profile", "If you have a custom
  system DNS profile installed (e.g. NextDNS), ..." (`Settings.tsx:73-83`, `en.json:138-139`). The Apple provider then
  matches only a dummy domain and allows fail-over (`U/apple/Packet Tunnel Provider/NetworkSettings.swift:34-45`).
- Mac: yes. Verdict: official-adapted: official control and label; the daemon publishes no DNS service when it is on.
  Say what really happens on the Mac: a resolver on the local network is then reached outside the tunnel. Test it.

### OF-32 Encrypted system DNS warning
- Android: with Private DNS in strict mode, a red notice on the DNS page: "Private DNS is set to <host> in Android
  settings. Android then sends DNS queries there, so the settings on this page do not apply." + "Open network
  settings" (`set.xml:134-135`, `DnsScreen.kt:60-68`).
- Official: **absent** on the Mac (Android build only: `Settings.tsx:87-91`).
- Mac: other form: warn when a DNS profile overrides the tunnel DNS. Detection method: not verified.
  Verdict: official-adapted, or later if no reliable test exists.

---

## 6. Network, apps and the kill switch

### OF-33 Local network access
- Android: Settings › VPN › switch "Local network access": "Lets apps reach printers and other devices on this
  network". With lockdown: "Lets apps reach local devices. Block connections without VPN can stop this." Default
  **off** (`set.xml:8-10`, `SettingsScreen.kt:83-88`, `A/ipc/Settings.kt:35`).
- Core: `{"setLocalNetworkAccess":{"enable":bool}}`. On macOS the core ignores it (`C/network_config.rs:148-149`,
  `C/tunnel_state.rs:334-335`, `546-547`). The daemon must do it in routes and `pf`.
- Official: the Mac app has no switch; the switch is only for Android and Linux (`Settings.tsx:196-200`, "Allow local
  network access", `en.json:264`). Mac behaviour: LAN reachable, except in strict mode, which says "Enabling this
  feature also disables LAN access" (`en.json:359`). So: **differs**.
- Mac: yes. Verdict: ombra-extra: switch "Allow local network access", default on; strict mode forces it off.

### OF-34 Split tunnelling by app
- Android: page "Split tunnelling": "Off" ("All apps use the VPN"), "All apps except the chosen ones" ("The chosen apps
  bypass the VPN"), "Only the chosen apps" ("Other apps bypass the VPN"); app list with "Search apps" and "Show system
  apps"; a confirm dialog before "Only the chosen apps" (`A/ui/settings/SplitTunnelScreen.kt:77-266`,
  `set.xml:165-193`).
- Core: none (Android `VpnService` app lists, `A/vpn/TunPlan.kt:105-120`).
- Official: **absent**.
- Mac: no. Per-app routing on macOS needs NetworkExtension, which needs an Apple entitlement (`ombra-product.md` OP-9;
  not verified by me). Verdict: dropped.

### OF-35 Kill switch: always-on and lockdown
- Android: Settings › "Kill switch", read only: "Always-on VPN" ("Android starts Ombra at boot and keeps it on") with
  "On" (green), "Off" or "Unknown"; "Block connections without VPN" ("No app can use the network while the tunnel is
  down"); row "Open Android VPN settings" ("Only Android can turn these on: tap the gear next to Ombra", or before the
  first connect "Ombra can read these after its first connect. ..."). Note: "Even with both on, Android itself checks
  the connection and looks for Wi-Fi sign-in pages outside the tunnel." (`set.xml:55-63`, `SettingsScreen.kt:135-176`).
- Behaviour: always-on starts the tunnel with the stored arguments (`A/vpn/ServicePolicy.kt:41-52`); the notification
  and the tile then offer no Disconnect; the Connect screen still disconnects; with lockdown the traffic stays blocked
  until a connect (`ServicePolicy.kt:47-48`, `69-74`; `A/vpn/StatusView.kt:64-90`).
- Official: **differs**. "[Unstable] Enable Strict Leak Prevention" ("Protects against routing table attacks from your
  local network", LAN warning, reliability warning, cannot be turned off while connected) and "On demand kill switch",
  both under "Experimental" (`Settings.tsx:219-313`, `en.json:167-169`, `357-362`; `AP/TunnelProvider.swift:79-84`;
  `AP/app_state.swift:191-299`).
- Mac: other form. The read-only Android rows do not apply (dropped, Android owns those settings). The concept is
  strict mode of rule E4. Verdict: official-adapted. Keep the official label without "[Unstable]" only after a test.

### OF-36 Connect at launch, restore, and the wish
- Android: Settings › Connection › "Start" › "Connect when Ombra opens": "For a VPN that is always on, use Always-on
  VPN in Android settings". Default off (`ui.xml:183-184`, `ConnectionScreen.kt:83-90`). The UI connects on a fresh
  start when disconnected, after at most 10 s for the first status (`A/ui/AppViewModel.kt:38-44`, `57-62`,
  `MainActivity.kt:125-132`). It also sends `{"setAutoConnect":{"enable":bool}}`.
- A file marks "the user wants the VPN". After a process death or an app update the service connects again
  (`A/vpn/VpnWanted.kt:11-49`, `A/vpn/PackageReplacedReceiver.kt:15-29`, `ServicePolicy.kt:49-50`).
- A Disconnect during a login stays a disconnect (`CoreController.kt:222-245`).
- Official: **same** switch, label "Automatically connect at launch": "If you last chose \"Quick Connect\", ... will
  connect to that location at next launch." (`Settings.tsx:158-160`, `en.json:61-62`, `AP/app_state.swift:54-101`).
  Also "Launch Obscura VPN at login" (`Settings.tsx:153-155`), which Android does not have.
- Mac: yes. Verdict: official-same. The restore after crash or restart is a daemon duty (rule E4).

### OF-37 Behaviour from the core patches that the user can see
No setting. The Mac gets these with the core, if the daemon reports the network interface and wake events.

| Behaviour | Patch (`O/rust/UPSTREAM.md`) |
|---|---|
| A network change keeps the tunnel and the exit (Stealth and Speed rebind; TCP/TLS reconnects) | P4 D1, D2 |
| A lost network keeps the tunnel for 5 s, waiting for the next one | P50 |
| Port 53 wins the relay race only when it is 25 ms faster | P6 |
| Retry waits grow 0, 1, 3, 7, 15, 29 s; a setting change or wake ends the wait | P9, P19 |
| Account errors wait 5 minutes and do not loop | P36 |
| A relay race without an answer ends after 20 s | P51 |
| After sleep the WireGuard timers run before the first send | P47 |

- Official: **differs** (upstream core: new relay race on a new interface, one attempt each second; see
  `upstream-apple.md`). Mac: yes. Verdict: ombra-extra (comes with the core). Not tested on a Mac.

---

## 7. System surfaces

### OF-38 Notifications
- Android: one silent ongoing notification (channel "VPN status"). Title: "Protected", "Connecting", "Reconnecting",
  "Not protected" or "Cannot connect". Text: "Exit in <city>" only if details are allowed; else a problem text
  (`vpn.xml:7-12`). Action "Disconnect" (needs unlock; absent with always-on). The lock screen shows only the state.
  A second channel "VPN alerts": "Tap to allow Ombra to set up the VPN", "Ombra cannot start. Tap to try again"
  (`app.xml:12-17`, `A/vpn/VpnNotifications.kt:22-101`). The permission is asked one time, at the first connect
  (`A/ui/VpnConsent.kt:34-42`).
- Official: **differs**: only event notifications: "Automatic connect failed", "Tunnel failed to connect", "Obscura
  VPN tunnel stopped" (another VPN app), debug bundle failure (`AP/app_state.swift:84-90`,
  `AP/Notifications.swift:44-55`, `U/apple/Packet Tunnel Provider/PacketTunnelProvider.swift:150-163`).
- Mac: other form: no ongoing notification; the menu bar icon is the state. Verdict: official-adapted. No exit city
  in a notification by default (Ombra privacy habit).

### OF-39 Quick Settings tile
- Android: tile "Ombra VPN". Label = state; subtitle = exit city (only if allowed and unlocked), else "Ombra". Tap
  connects or disconnects (unlock first when the phone is locked); with always-on, or without VPN consent, it opens the
  app (`A/vpn/QuickTileService.kt:40-95`, `ServicePolicy.kt:69-74`).
- Official: **differs**: a status menu with a switch (OF-64).
- Mac: other form: the menu bar item. Verdict: official-adapted.

### OF-40 Shortcuts and widgets
- Android: two launcher shortcuts "Connect" / "Disconnect" (long label "Connect VPN" / "Disconnect VPN")
  (`R/xml/shortcuts.xml`, `A/ui/ShortcutActivity.kt:13-32`). Widget: **not found** (no widget receiver in
  `AndroidManifest.xml`).
- Official: **absent** (no App Intents found). Mac: other form: menu key commands. Verdict: official-adapted; App
  Intents for Shortcuts can be later.

---

## 8. Account

### OF-41 Welcome
- Android: mark, "Ombra", "A private, fast client for the Obscura VPN.", three points ("No email, no password: one
  random account number.", "Two hops. The relay sees your IP, the exit sees your traffic, no server sees both.", "No
  analytics, no trackers, no ads."), buttons "I have an account number" and "Create an account", line "Ombra is an
  independent, open-source app. It is not made by Obscura." (`ui.xml:134-141`, `OnboardingScreen.kt:165-208`).
- Official: **differs**: icon, legal notice, "Create an Account" or "Start Trial", number field, "Log In", debug bundle
  link on one page (`UI/views/LogInView.tsx:121-152`).
- Mac: other form (one window). Verdict: official-adapted, with the three points and the independence line.

### OF-42 Log in
- Android: "Log in" / "Enter your 20-digit account number. Ombra checks it on this device before it contacts
  Obscura." Five boxes of four digits with dots for missing digits; accepts paste with spaces or dashes; line under it:
  "N of 20 digits", "This number has a typo. Check the digits." (red) or "The number looks right" (green); "Paste"
  button; "Log in" is enabled only for a valid number (`ui.xml:142-148`, `OnboardingScreen.kt:210-269`,
  `AccountNumberField.kt:58-187`, `A/core/AccountNumber.kt:30-80` Verhoeff).
- Core: `{"setInNewAccountFlow":{"value":false}}`, then `{"login":{"accountId":"<20 digits>","validate":true}}` ->
  `null`. No timeout. Then the app sends all settings again, because login resets the core config
  (`CoreController.kt:132-139`, `222-245`).
- Errors (`ui.xml:121-132`): "Cannot reach the Obscura API. Check your connection and try again.", "Too many
  attempts. Wait a moment and try again.", "Obscura does not accept this account number.", "This version of Ombra is
  too old. Update the app.", "Ombra could not save the account on this device.", "The request took too long. Try
  again.", "The VPN service does not answer. Try again.", "Something went wrong. Try again."
- Official: **same** flow. Format "XXXX - XXXX - XXXX - XXXX - XXXX", errors "Mistyped Account Number" and too
  short or too long, 65 s timeout (`LogInView.tsx:55-95`, `352-389`; `UI/common/accountUtils.ts:122-128`).
- Mac: yes. Verdict: official-same (the Ombra live check is a small extra).

### OF-43 Create an account, with the referral switch
- Android: "Create an account": "Ombra makes a random 20-digit account number on this device. It is your only login."
  and "Anyone with the number can use your account. Keep it secret and safe."; a trial row ("Checking for a free
  trial", "A free trial is available", "No free trial at the moment. Add time on obscura.com after you create the
  account.", "Ombra could not check for a free trial."); switch "Use the referral of the Ombra developer" (**default
  on**): "After your first payment, you and the developer each get one free month. Obscura links the two accounts until
  one month after the free months."; button "Create account" or "Start free trial"; "By creating an account you accept
  the Obscura terms of service and privacy policy." + "Read the terms" (`ui.xml:149-161`,
  `OnboardingScreen.kt:271-340`, `OnboardingViewModel.kt:31-90`).
- Core: `{"apiServiceStatus":{}}` -> `{"free_trial":{"available":bool},...}`; number made on the device (CSPRNG +
  Verhoeff); `setInNewAccountFlow true`; `login`; then `{"apiUseReferralCode":{"code":str}}` in the background (patch
  P16). The code is a constant at `CoreController.kt:321-322`. A failure goes only to the log (`CoreController.kt:142-165`).
  If the config cannot be saved, the app still shows the number.
- Official: creation is **same** (`LogInView.tsx:97-114`, button label `:138`, legal notice `:132-137`). The referral
  is **absent** in the UI (the official app has only a referral bonus text for an account that has one).
- Mac: yes. Verdict: official-same (creation); ombra-extra (referral). The README must say it, as Ombra does
  (`O/README.md:51-54`).

### OF-44 New account: save the number
- Android: "Your account number" / "Write it down or save it in a password manager. It is the only way to log in, and
  nobody can recover it."; number card; "Copy" (or "Show account number" after a process death); "This account is
  active. You can connect now." or "This account has no time yet. Add time on obscura.com to connect."; checkbox "I
  saved my account number"; "Done" and "Add time on obscura.com" need the checkbox; "Use another account number" ->
  "Leave this account?" / "Ombra logs out of the new account. Without its number, nobody can use it again." / "Leave"
  (`ui.xml:162-174`, `OnboardingScreen.kt:342-452`).
- Core: the flow stays while `Status.inNewAccountFlow` is true; "Done" sends `setInNewAccountFlow false`; "Leave"
  sends `logout` first (`OnboardingViewModel.kt:110-140`).
- Official: **differs** in details: animated digits, "Copy Account Number", "Proceed to Payment" (enabled after copy),
  confirm "Please confirm that you have stored your account number somewhere secure", "Continue to payment", "Done",
  "Want to use an existing account instead? Go back" (`LogInView.tsx:164-283`, `en.json:47`, `316`, `415`).
- Mac: yes. Verdict: official-adapted (official order of steps; Ombra plain card without the animation).

### OF-45 Account page
- Android: Settings top row "Account" with one line and a coloured person icon: "Active, 23 days left", "Renews on
  <date>", "Active", "No time left", "Not checked yet" (`SettingsTexts.kt:74-92`, `set.xml:66-92`).
- Page: status card with headline "Active" / "No time left" / "Not checked yet"; lines "N days left, until <date>"
  (also hours, "less than an hour left"), "Renews on <date>", "Add time to connect again.", "Ombra gets the account
  status from Obscura after the login.", "Paid with: free trial | top-up | subscription on obscura.com | Google Play |
  App Store", "Free trial until <date>"; "Checked just now" / "Checked 4 minutes ago" / "Not checked" and "Check now"
  ("Checking"). Red line when less than 10 days are left (`A/ui/settings/AccountScreen.kt:184-254`,
  `AccountSummary.kt:8-113`).
- Core: `{"apiGetAccountInfo":{}}` -> AccountInfo (OF-63), stored in `Status.account`. When: at start, after login,
  every 12 h, when a connect says `accountExpired`, when connected with old "inactive" data (1 minute gap), "Check
  now", and after return from the payment page (`CoreController.kt:194-203`, `284-309`; `AccountViewModel.kt:86-112`).
- Official: **differs** in words and has more states (not started, cancelled, subscription after top-up, very soon
  below 5 days, minutes) (`UI/views/AccountView.tsx:105-351`). Also "WireGuard® Configurations" / "Manage
  Configurations", which Ombra does not have (`:423-435`).
- Mac: yes. Verdict: official-adapted (official states and words).

### OF-46 Add time
- Android: full-width "Add time" button, note: "Opens obscura.com in your browser. The link holds your account number,
  so the browser history keeps it, and a browser with sync can send it to its sync service." (`set.xml:95-96`).
  Opens `https://obscura.com/pay#account_id=<number>` only in the default browser, never a chooser; without one:
  "Set a default browser in the Android settings. ..." (`A/ui/Links.kt:18-19`, `36-50`, `ui.xml:20`). No in-app
  purchase.
- Official: **same** URL ("Manage Payments" / "Manage", `AccountView.tsx:449-468`, `accountUtils.ts:138-140`). No
  warning text. The official app also has a payment deep link back (`obscuravpn:///`,
  `AP/Webviews/ObscuraUIWebView.swift:69-73`).
- Mac: yes. Verdict: official-adapted: same link, plus the Ombra warning. A URL scheme is a lead decision
  (`M/docs/DESIGN.md` §8.3 has none).

### OF-47 Account number: show, copy, clear
- Android: card with five masked groups "••••" (three on line 1, two on line 2). "Show" -> number + "Hide" + "Copy".
  Note: "Anyone with this number can use your account. A copy leaves the clipboard after a minute."; toast "Copied.
  The clipboard clears in a minute." The number leaves memory when the screen stops
  (`AccountScreen.kt:256-306`, `AccountViewModel.kt:66-84`, `set.xml:97-101`).
- Clipboard: marked sensitive; cleared after 60 s, also by an alarm if the process ends
  (`A/ui/components/Clipboard.kt:20-107`).
- Core: the daemon-side request "reveal" reads `Status.accountId`; each pushed status has `accountId: null`
  (`A/ipc/StatusSanitizer.kt`, `A/ipc/Request.kt`, `CoreController.kt:213-214`).
- Official: **differs**: masked "XXXX - ..." with eye and copy buttons; no lock, no clipboard clear
  (`UI/components/AccountNumberSection.tsx:13-72`).
- Mac: yes (concealed and transient pasteboard types, this Mac only, clear after 60 s if unchanged). Rule E6 applies.
  Verdict: official-adapted (show and copy) plus ombra-extra (auto clear).

### OF-48 Screen lock for account actions (there is no app lock)
- Android: the system prompt "Confirm with your screen lock" (biometric or PIN) before "Show", "Copy", "Add time",
  "Log out" and the last "Delete for ever". One prompt for each visit of the page. No prompt when the phone has no
  screen lock (`A/ui/ScreenLock.kt:14-30`, `AccountScreen.kt:173-182`, `set.xml:102`).
- A lock for the whole app: **not found**.
- Official: **absent** (no `LocalAuthentication` in `U/apple/`).
- Mac: yes (`LAContext` with Touch ID or password; test it with the self-signed build). Verdict: ombra-extra.

### OF-49 Log out
- Android: Account › "On this device" › "Log out" ("Disconnects and removes the account from this device"). Confirm:
  "Log out of Ombra? Make sure you saved your account number: you need it to log in again." (`ui.xml:186-188`).
- Core: `{"logout":{}}`. Then delete the debug bundle, the WireGuard key and the persisted logs
  (`A/vpn/RequestHandler.kt:40-48`, `CoreController.kt:167-186`). The app settings (protocol, choices, DNS) stay and
  go to the core again.
- Official: **differs**: "You are currently connected to Obscura VPN. Logging out will disconnect you and reset
  preferences." (`AccountView.tsx:43-54`, `81-94`; `en.json:279`).
- Mac: yes. Verdict: official-adapted. Keep the official warning. Decide if settings reset (official) or stay (Ombra).

### OF-50 Delete account
- Android: "Delete account" (red, "Removes the account from Obscura for ever"). Dialog 1 "Delete your account?" /
  "Obscura deletes the account and Ombra logs out. Time that is left on the account is lost, and Obscura cannot give it
  back." / "Continue". Dialog 2 "This cannot be undone" / "Delete the account now? If you log in with the same number
  later, Obscura makes a new, empty account." / "Delete for ever" (`set.xml:104-110`, `AccountScreen.kt:142-171`).
- Core: `{"apiDeleteAccount":{}}`, then logout.
- Official: **same** function, one dialog with warnings about credit and Apple subscription
  (`AccountView.tsx:56-64`, `70-80`, `437-447`).
- Mac: yes. Verdict: official-same (two steps and the screen lock are a small extra).

---

## 9. Key, privacy and diagnostics

### OF-51 WireGuard key: new pair and automatic age
- Android: Settings › Advanced › "WireGuard key": "New key pair" ("Ombra uses the new key from the next connect"),
  button "Rotate" -> "Rotated" (2 s); "Your public key" in mono ("Shows while connected"). "Automatic new key":
  "Every 30 days" ("The Obscura default", default), "Every day" ("A new key at the first connect after one day"), "At
  each connect" ("A new key for each tunnel. A reconnect can take a little longer."). Note: "While the exit server sees
  the same key, it can link your sessions. A tunnel that stays up keeps its key: the new key comes at the next connect,
  reconnect or disconnect." (`set.xml:196-209`, `AdvancedScreen.kt:58-90`, `A/ipc/Settings.kt:85-96`).
- Core: `{"rotateWgKey":{}}`; `{"setWgKeyMaxAge":{"secs":2592000|86400|0}}` (patch P14, `UPSTREAM.md:40`).
- Official: "Rotate WireGuard® key" is **same** (`Settings.tsx:171-195`). The age setting is **absent**.
- Mac: yes. Verdict: official-same (rotate); ombra-extra (age).

### OF-52 Theme and colours
- Android: Settings › Appearance: "Theme" System / Dark / Light (default System); switch "Wallpaper colours" ("Use the
  colours of your wallpaper instead of the Ombra colours", default off) (`ui.xml:189-195`,
  `AppearanceScreen.kt:31-91`, `A/data/UiPrefs.kt:9-60`).
- Official: theme is **same**: Light / Dark / System (`Settings.tsx:251-279`, `417-421`; `AP/Style/Appearance.swift`),
  plus Command-J to toggle (`App.tsx:41-44`). Wallpaper colours: **absent**.
- Mac: theme yes, verdict official-same. Wallpaper colours: no (Android Material You only), dropped.

### OF-53 Screen protections
- "Block screenshots everywhere" ("Screens with your account number are always blocked"), default off
  (`ui.xml:197-198`, `A/ui/SecureWindow.kt:13-50`). Account and onboarding screens are always blocked.
  Mac: no reliable form (`ombra-product.md` OP-19, not verified by me). Verdict: dropped. Do not claim it.
- Overlay windows of other apps are always hidden (`A/ui/MainActivity.kt:51`). Mac: no. Dropped.
- "Hide details in the notification" ("The notification and the tile do not show the exit city"), default **on**
  (`set.xml:242-243`, `A/ipc/Settings.kt:51`). Official: **absent**. Mac: other form (OF-38): a fixed rule, not a
  switch. Verdict: ombra-extra.

### OF-54 Privacy facts that the product states
Source: `O/README.md:39-81`, `O/docs/DESIGN.md:419-467`.
- No analytics, no crash reporter, no third-party SDK, no update check. The UI makes no network call.
- The WireGuard key and the config file are encrypted with Android Keystore keys (patches P0, P13). Mac: the design
  uses a root-only file (`M/docs/DESIGN.md` F8).
- No log files by default. No backup of app data.
- Hosts: the Obscura API, the backup domain `crimsonlance.net`, an optional user API host, the relays. The debug
  bundle also contacts `apple.com` and `google.com` after consent.
- The API is reached outside the tunnel; the network can see its name. The User-Agent is `Ombra-<platform>/<version>`
  (`A/vpn/CoreHost.kt:258`).
- Official: **differs** (it has update checks and more background calls; see `upstream-apple.md`).
  Mac: yes. Verdict: ombra-extra. State only what a test on the Mac confirms.

### OF-55 Diagnostics logs and debug bundle
- Android: Advanced › "Diagnostics": "Keep detailed logs" ("Saved on this phone for a debug bundle. Applies after a
  restart. Off deletes them at once.", default off); "Debug bundle" ("Collects logs and network tests into one file
  that you can share") (`set.xml:221-224`, `CoreHost.kt:229-260`).
- Bundle page: intro, four consent facts (network tests to `apple.com`, `google.com` and the API outside the VPN; logs
  and core settings; no account number and no private key; the file stays on the phone), "What went wrong?
  (optional)", "I agree, make the bundle", progress, "Share the bundle" (`set.xml:226-239`, `DebugBundleScreen.kt:47-133`).
- Core: `{"createDebugBundle":{"userFeedback":str|null,"bundleInfo":{"AppVersion":str,"AndroidSDK":num},"androidCacheDir":str}}`
  -> path of the zip.
- Official: **differs**: "Create Debug Bundle" in the status menu, Help, About and login, with "Reveal in Finder" and
  email to Obscura support; no consent list (`StatusMenu.swift:81-95`, `UI/components/DebugBundle.tsx:25-147`).
- Mac: possible. Outside Android the core ignores the folder from the caller and writes to the temporary folder of the
  process (`C/debug_bundle/mod.rs:141-149`, `builder.rs:14-20`); it still uses `File::create` (`zipper.rs:23`).
- Verdict: later. Two things are open: the official button serves vendor support, and upstream commit `def6868` turns
  the command off outside Android. Change in the Ombra repo, if wanted: use `File::create_new` in
  `rust/obscura-core/src/debug_bundle/zipper.rs` and a macOS-safe output path. For 0.x: the daemon log and a
  "Reveal log" item are sufficient.

### OF-56 Core console
- Android debug builds only: send raw JSON commands (`ui.xml:200-208`, `ConsoleScreen.kt`).
- Official: a hidden Developer view (5 clicks on the version, or Command-Shift-D) (`UI/views/About.tsx:31-39`,
  `AP/ContentView.swift:87-105`).
- Mac: no. A root daemon must not take raw commands (`ombra-product.md` OP-16). Verdict: dropped.

---

## 10. About and support

### OF-57 About: version, who sees what, credits, terms
- Android: mark, "Ombra", "Version x (n)". "Who sees what" card (`about.xml:4-11`, `AboutScreen.kt:52-82`):
  - "Obscura: the relay and your account": "Sees your IP address, account number and payments. Cannot read your
    traffic: it is encrypted for the exit."
  - "Mullvad: the exit": "Sees the sites you visit and your DNS queries. Does not see your IP address or your account:
    only the relay talks to it."
  - "Ombra, this app": "Has no servers, no analytics and no trackers. Only the VPN core talks to the network."
  - Note: "No single company sees both who you are and what you do. To link the two, Obscura and Mullvad would have to
    work together."
- "Credits": "Obscura VPN client" ("Ombra uses its VPN core, by Sovereign Engineering Inc., under the GPL-3.0"),
  "Ombra source code" ("An independent app, not made by Obscura. GPL-3.0."), "Licences". Note: "WireGuard is a
  registered trademark of Jason A. Donenfeld." "Help": "Speed test tips", "Obscura terms and privacy"
  (`https://obscura.com/legal/`) (`about.xml:12-22`, `AboutScreen.kt:84-104`).
- Official: **differs**: icon, wordmark, version with update state, "Check for updates", "visit obscura.com", "Open
  Source Licenses", "Terms of Service and Privacy Policy", WireGuard trademark (`UI/views/About.tsx:49-101`).
- Mac: yes. Verdict: official-adapted; "who sees what" is ombra-extra. No update check (owner rule). Also add the
  official "Check my Connection" link (OF-64).

### OF-58 Speed test tips
- Android: a sheet with seven tips on a fair comparison of the protocols (`about.xml:24-35`, `AboutScreen.kt:124-139`):
  same place and exit, screen on, not charging, no other VPN; Speed near plain WireGuard, TCP/TLS slowest; 5 rounds in
  random order, use the median; test download and upload apart; test Wi-Fi and mobile; padding off for a fair test; use
  your own iperf3 server.
- Official: **absent**. Mac: yes, with Mac words (power adapter and Low Power Mode in place of phone words).
  Verdict: ombra-extra (low priority text).

### OF-59 Licences
- Android: page "Licences": "Ombra is free software under the GPL-3.0. These parts come from other projects."; one row
  for each component ("component · licence"), a tap shows the full text. Includes the Rust crate list and crate notices
  (`A/ui/settings/Licences.kt:23-64`, `LicencesScreen.kt:28-92`, `about.xml:37-55`,
  `O/app/src/main/assets/licenses/`).
- Official: **same** function ("Open Source Licenses" dialog with overview and full texts,
  `UI/components/Licenses.tsx:35-68`).
- Mac: yes. Verdict: official-same. Make the crate notices for the macOS target (the Android lists have the Android
  crates only). No font licences are necessary with system fonts.

### OF-60 Support links
- Android: Settings › "Support": "Donate bitcoin", "X", "Nostr", each with its address as the quiet line; each opens in
  the browser. The app does not connect to them (`set.xml:14-20`, `SettingsScreen.kt:105-110`, `A/ui/Links.kt:22-32`,
  `O/README.md:59-60`). Copy the addresses from `Links.kt`.
- Official: **differs**: support email and Discord, Matrix, X of Obscura (`UI/common/links.ts`,
  `UI/views/HelpView.tsx:18-25`).
- Mac: yes (About or Help). Verdict: ombra-extra. Do not point users to Obscura support as if Ombra were official.

### OF-61 Donation card
- Android: dialog "Enjoying Ombra?" / "Buy the dev a beer or send a few sats. Sats buy AI tokens for security
  reviews. Beer buys a happy dev." / "Donate" / "Remind me in 3 months". It shows only when the user opens the app from
  the launcher: first 7 days after install, then at most each 90 days, 365 days after "Donate". No notification, no
  network (`set.xml:21-25`, `A/ui/Donate.kt:25-74`, `OmbraApp.kt:35-37`).
- Official: **absent** (it has vendor promotions, `UI/components/LockInPromo.tsx`; those are dropped).
- Mac: other form: show it only inside an open window that the user opened, never from the menu bar item, never at a
  login start. Verdict: ombra-extra. The lead can drop it as a promotion; this is the owner's own app feature.

---

## 11. Core contract

### OF-62 Commands
Externally tagged JSON, one key. Setters answer `null`. An error is one string. Long polls answer only on a change.
Source: `A/core/model/ManagerCmd.kt`, `CoreCommands.kt`, `A/vpn/SettingsSync.kt:19-48`,
`O/app/src/test/resources/core-contract.json` (shapes only were read).

| Command | Used for |
|---|---|
| `{"getStatus":{"knownVersion":null\|uuid}}` | state, long poll |
| `{"getExitList":{"knownVersion":null\|b64}}`, `{"getRelayList":{...}}` | OF-17, OF-20 |
| `{"refreshExitList":{"freshness":60000}}`, `{"refreshRelayList":{...}}` | "Load the list" |
| `{"setTunnelArgs":{"args":A\|null,"active":true\|false\|null}}` | connect, disconnect, choices |
| `{"setFeatureFlag":{"flag":F,"active":b}}`, F = `quicFramePadding`, `forceSmallMtu`, `tcpTlsTunnel` | OF-22, OF-25, OF-26 |
| `{"setDnsContentBlock":{"value":{6 bools}}}` | OF-29 |
| `{"setUseSystemDns":{"enable":b}}` | OF-31 |
| `{"setLocalNetworkAccess":{"enable":b}}` | OF-33 (no effect on macOS) |
| `{"setPinnedExits":{"exits":[{"country_code","city_code","pinned_at"}]}}` | OF-21 |
| `{"setAutoConnect":{"enable":b}}` | OF-36 |
| `{"setWgKeyMaxAge":{"secs":n}}`, `{"rotateWgKey":{}}` | OF-51 |
| `{"setSniRelay":{"host":s\|null}}`, `{"setApiHostAlternate":{"host":s\|null}}` | OF-27, OF-28 |
| `{"getTrafficStats":{}}` | OF-13 |
| `{"login":{"accountId":s,"validate":true}}`, `{"logout":{}}`, `{"setInNewAccountFlow":{"value":b}}` | OF-42 to OF-44, OF-49 |
| `{"apiGetAccountInfo":{}}`, `{"apiServiceStatus":{}}`, `{"apiUseReferralCode":{"code":s}}`, `{"apiDeleteAccount":{}}` | OF-43, OF-45, OF-50 |
| `{"refreshOsNetworkConfig":{}}`, `{"createDebugBundle":{...}}`, `{"ping":{}}`, `{"setApiUrl":{"url"}}` | OF-30, OF-55; `ping` and `setApiUrl` are not used by the Android UI |

`A` = `{"exit":Sel,"relay":Sel,"mode":"quic"|"tcpTls"|"wireguardUdp","udpMtu":int|null}`. Connect = `args` +
`active:true`. Restore = `args:null, active:true`. Disconnect = `args:null, active:false`. Settings change =
`args` + `active:null` (a live tunnel reconnects, a stopped one only stores).

Order after start, login and logout: all setters, then `setTunnelArgs` last. The core forgets settings at login and
logout, so the client must hold them and send them again (`CoreController.kt:96-97`, `167-186`, `222-245`).

### OF-63 Result shapes
- Status: `{version, vpnStatus, accountId, inNewAccountFlow, pinnedLocations, lastChosenExit, lastExit, apiUrl,
  account:{account_info,last_updated_sec}|null, autoConnect, featureFlags, featureFlagKeys, useSystemDns,
  localNetworkAccess, tailscaleBypass, wireguardBypass, dnsContentBlock}`.
- `vpnStatus`: `{"disconnected":{}}` | `{"connecting":{tunnelArgs,connectError|null,reconnecting}}` |
  `{"connected":{tunnelArgs,exit,relay,clientPublicKey,exitPublicKey,transport}}`.
- Exit: `{id,country_code,city_code,city_name,provider_id,provider_url,provider_name,provider_homepage_url,
  datacenter_id,tier}`. Relay: `{id,country_code,city_code,city_name,preferred_exits:[{id}],ip_v4,ports,tls_cert}`.
  List envelope: `{version,last_updated,value}` (exits: `value.exits`; relays: `value` is the array).
- AccountInfo (snake_case): `active, current_expiry, auto_renews, top_up, free_trial, stripe_subscription,
  apple_subscription, google_subscription, primary_funding, has_paid, has_referrer, free_month_on_next_payment,
  referral_code, received_free_months, monero_pending_payments, nnn, id` (`id` is the account number: secret).
- Command errors: `apiAssociateAccountConflict, apiError, apiInvalidAccountId, apiNoLongerSupported,
  apiRateLimitExceeded, apiSaleNotFound, apiSignupLimitExceeded, apiUnreachable, configSaveError, notLoggedIn, other`.
- Unknown enum values must decode to "unknown"; unknown keys are ignored (`A/core/model/CoreJson.kt`).
- The app removes `accountId` and `account_info.id` from each pushed status (`A/ipc/StatusSanitizer.kt`).

---

## 12. Cross-check

### OF-64 Official features that Ombra Android does not have (do not lose them)
| Feature | Evidence |
|---|---|
| Status menu: switch with "Connected to <city>" / "Connecting..." / "Click to Cancel" / "Not Connected", hover hint "Connect to <city>" | `AP/StatusItem/ObscuraToggle.swift:43-188` |
| "Connect via..." submenu: "Quick Connect", "Pinned Locations", "Current Selection", "More Locations…" | `StatusMenu.swift:63`, `101`, `364-482` |
| "Open Obscura Manager...", account expiry warning item, "Live Usage", version line, "Quit and Disconnect" (Command-Q) | `StatusMenu.swift:67`, `501-535`, `140-145`, `127`, `309-313` |
| Menu bar icon: 3 connecting frames, green dot when connected, up and down arrows with traffic | `StatusMenu.swift:562-610` |
| "Launch Obscura VPN at login" | `Settings.tsx:153-155`, `AP/LoginItem.swift` |
| "Check my Connection" link (`https://obscura.com/check`) | `ConnectionView.tsx:133-135`, `accountUtils.ts:131` |
| "Manage Configurations" (WireGuard configs on the web) | `AccountView.tsx:423-435` |
| "Last chosen" mark; "Quick Connect" | `LocationView.tsx:117-135`, `ConnectionView.tsx:173-178` |
| "Strict Leak Prevention", "On demand kill switch" | OF-35 |
| "Post-quantum tunnel" (upstream after the Ombra core base; needs a core change: later) | `en.json:170-171` |
| DNS help link (`/knowledge/dns-options`) | `Settings.tsx:68-70` |
| Developer view; Command-J theme toggle | `About.tsx:31-39`, `App.tsx:44` |
| Vendor or forbidden items: update check (owner rule), "Apps" QR page, support email, lock-in promotion | `About.tsx:49-76`, `views/Apps.tsx`, `views/HelpView.tsx` |

### OF-65 Corrections to `ombra-product.md`
1. OP-16, second bullet is partly wrong. Outside Android the Ombra core ignores the folder of the caller
   (`C/debug_bundle/mod.rs:141-149`). The rest stays true: `File::create`, and no OS check at `C/manager.rs:374-384`.
2. OP-4: "Protected" and "Not protected" are out of date (rule E5: official state words).
3. OP-8: exit pins are not only app preferences. Ombra sends `setPinnedExits` to the core (`SettingsSync.kt:31`), and
   the official status menu reads the core pins. Single-server exit and search are in scope now.
4. OP-9: "Use the network DNS: drop" is wrong for parity: the official app has a system DNS choice (OF-31). "Local
   network blocked" is the Ombra default, not the Mac default (rule E4). Custom DNS and Speed mode are in scope.
5. OP-10: account creation and deletion are official features, so they are in scope.
6. OP-11: theme and the key rotate button are official features, so they stay.
7. OP-28 and the Summary (small menu app, 12 actions) are replaced by rules E1 to E3.
8. Not in the old file: the official unpin bug (OF-21), the choice model (OF-19), log out keeps the Ombra settings
   (OF-49), the donation card rules (OF-61), the two screenshots that are older than the code (OF-5).
9. `O/docs/DESIGN.md` is not the code in three places: §8 colour values (use `Color.kt`), "pin by long press" (only a
   button exists), and the screenshots.

## Not found and not verified
- Not found: a lock for the whole app; a home-screen widget; a relay choice, exit rotation, Speed mode, custom DNS,
  split tunnelling, screen lock or clipboard clear in the official app.
- Not verified: the run-time behaviour of each app (nothing was run); per-app routing limits on macOS; `LAContext`
  with a self-signed build; screenshot protection on macOS 27; detection of a DNS profile; Speed mode on macOS.
- The installed official bundle was only checked for version (1.189) and minimum system (13.0).
