# Experience spec of Ombra Mac (EX)

Date: 2026-12-24. Input for the UI concept and for the next revision of `docs/DESIGN.md`.

## Short answer

1. A user of the official Mac app v1.189 finds the same things in Ombra Mac: one main window with the sections Connection, Location, Account, Settings, Help and About, a menu bar icon with a switch and "Connect via...", one-click connect, pins, the account pages, and the same defaults. One default is different: packet padding is on (EX-143).
2. Ombra adds: entry relay choice, exit choice by country and by server, an exit change in the same city, Speed mode, custom DNS, a local network switch, key age, fix buttons for errors, a leak lock, and more privacy for the account number.
3. The default network behaviour is that of the official app: routes and DNS into the tunnel, the local network open, no VPN after a restart unless the user asks for it. The `pf` lock is on when it works. It is never a condition to connect, except in strict mode.
4. Dropped: update check, "Apps", promotions, deep links, the developer view, and all that needs an Apple entitlement. Later, because each one needs a change in the Ombra repo: the post-quantum exit tunnel, the post-quantum relay handshake, the full debug bundle, detailed logs, a longer proof-of-work limit, and one repair for Speed mode on macOS.
5. The daemon protocol grows from 7 to 16 typed commands (part C).

## How to read

| Short name | Source |
|---|---|
| SC, MS, BH, OF | Findings in `official-screens.md`, `official-mac-shell.md`, `official-behaviour.md`, `ombra-android-features.md` |
| CB, UA, UD, OP, MP, MT | Findings in the earlier notes of this folder |
| `U/` | The official client at v1.189 (commit `5b695de`), `UI/` is its `obscura-ui/src/`, `AP/` is its `apple/client/` |
| `A/` | `~/Documents/Github/android/Ombra/app/src/main/java/app/ombra/` (commit `9e89bd8`) |
| `C/` | `core/rust/obscura-core/src/` in this repo (commit `9e89bd8`) |
| E1 to E9 | The direction of the lead for this work |
| P1 to P10, T1 to T24 | Probe steps and owner tests in DESIGN §15.3 and §14.4 |
| O-1 to O-24 | Open points, part D |

- A statement about an existing app comes from source code. Nobody started an app for this spec.
- "Obscura" in a text names the service or the account. The name of this app is "Ombra".
- A quoted text is exact when it cites a source. A text for Ombra Mac is a proposal for the meaning, not for the layout.

### Corrections to the reader notes

I checked these points in the sources.

1. BH-10 gives the path picture as "Your device", "Blind Relay", "Obscura", "Internet". The code draws "Your device", "Obscura", "Blind Relay", "Internet" (`UI/views/ConnectionView.tsx:196-250`). SC-25 is correct.
2. The case of country codes is not known. BH-23 and `A/ui/components/Places.kt:17` say lower case. The contract test file and `fixtures/ipc.json` use upper case. The official code makes upper case for each display (`AP/StatusItem/StatusMenu.swift:408`, `UI/common/api.ts:23`). Rule: treat the code as an opaque value, and make it upper case only for display.
3. OF-55 calls the debug bundle "later". This spec has two rows: a local diagnostics file now (EX-192), and the full bundle later (EX-193).
4. Ombra shows a provider at each server (OF-17), and the block lists have a rule for other providers (BH-54). UD-4 cites research that all exits are Mullvad. The app must work in both cases (O-18).
5. `DnsContentBlock` of the core has private fields (`C/network_config.rs:99-107`). The daemon can make it only from JSON with `serde`. This needs no change of the core.
6. The official text "You must disconnect from Obscura VPN to disable this option" belongs to `includeAllNetworks` (BH-57). My reading: it is a limit of that technique, not a rule that a user needs. So EX-148 does not copy it.

---

# Part 1. What a user of the official Mac app knows

## 1.1 Install and first run

The user drags the app to Applications and opens it. The window shows "Starting Obscura", then checks (MS-12). At the first start the user must approve three things, in this order (MS-11, `AP/startup.swift:200-219`):

1. "Allow System Extension": text, a demo video, the button "Install Now", then "Open Login Items & Extensions Settings" (MS-14, SC-10).
2. "Allow VPN Configuration": "This configuration is required for Obscura VPN to anonymize your network traffic." macOS shows a request. A refusal gives "Permission was denied. Click below to request permission again." (MS-17).
3. "Open at Login": "Do you want Obscura VPN to open automatically when you log in?", "Yes" or "No". The app asks one time (MS-20).

Then the log-in page shows (1.7). At later starts the user sees only short "checking" views (MS-22). While the state loads: "Loading initial app status", and after about 5 s an offer to make a debug bundle (SC-11). A failure gives "Problem initializing Tunnel Provider" with no retry button (MS-19). An update with a new system extension shows "System Extension Update Required" with "Disconnect and Update" (MS-15).

## 1.2 App life: window, Dock, quit

- One window. Start size 800 x 600, minimum 715 x 525. macOS keeps the size and position (MS-4).
- Close (red button, Command-W, or Command-Q, which the app menu calls "Close Window"): the window hides, the Dock icon goes away, the menu bar icon and the VPN stay (MS-6, MS-7). The app menu has no "Quit" and no "Settings…" item (MS-7).
- An open from Finder, Spotlight or the Dock shows the window again (MS-6). A second process ends at once (MS-2).
- A start as a login item shows no window and no Dock icon, only the menu bar icon (MS-3).
- "Quit and Disconnect" in the status menu is the only command that stops the VPN and ends the app. The app does not wait for "disconnected" (MS-8). Another end of the app (Dock "Quit", a force quit) leaves the VPN on. This is from code, not tested (MS-8, UA-19).
- Theme: Light, Dark or System in Settings. Command-J changes between light and dark (MS-62, SC-4).

## 1.3 The main window and its sections

A sidebar on the left, one section on the right. The order is: Connection, Location, Account, Settings, Help, About, Apps (`AP/ContentView.swift:64-66`). The window title is the name of the section. The window opens on Connection (SC-2, MS-5). With no account, or during account creation, the sidebar is hidden and the title is "Obscura" (SC-1). "Account" can have a badge about the time left (1.7). "About" has a green dot when an update exists (SC-2). A hidden "Developer" section shows with Command-Shift-D (SC-59).

### Connection (SC-17 to SC-26, BH-10)

Purpose: see the state and connect with one click.

- **Title**: "Not connected to Obscura", "Connecting to {city}" or "Connecting to Obscura", "Reconnecting to Obscura", "Connected to Obscura", "Disconnecting", "Disconnected" (offline), "Validating Account..." (no account data yet), or an account message when the account has no time (SC-18).
- **Second line**: "Connect to enjoy seamless privacy protection", "Please wait a moment...", "Enjoy the free and open internet!", "Connect to the internet to enable Obscura", or a payment hint (SC-18).
- **Main button** (SC-19): "Quick Connect" while off. "Cancel Connecting" while a Quick Connect runs. "Manage Account" when the account has no time; it opens Account. No main button while connected. "Quick Connect" is off without internet.
- **City selector** (SC-20 to SC-22): under the caption "or connect to" (off) or "Connected to" (on). It shows the connected city, else the target, else the last chosen city, else the first pin. The list has "Pinned", then all cities by continent. A click on a city connects at once. The button next to it is "Connect", "Cancel" or "Disconnect". While connected, "Disconnect" here is the only stop control of this section. The selector is hidden during a Quick Connect, because the city is not known then (`UI/views/ConnectionView.tsx:65-79`).
- **"Check my Connection"**: a link to `https://obscura.com/check`, only while connected (SC-26).
- **Path picture**: "Your device", "Obscura", "Blind Relay", "Internet". Off: a red line "Obscura not connected". Offline: "No internet connection" (SC-25).
- Character art and an animated background follow the state (SC-24). A promotion banner can show (SC-27).

### Location (SC-28 to SC-35, BH-11)

- **Status card**: "Connected to {city}" with "Traffic is protected", "Disconnected" with "Obscura not connected", "Changing Locations..." with "Traffic is suspended", "Offline", and "Connecting...", "Reconnecting...", "Disconnecting...". Its button is "Quick Connect", "Cancel Connecting" or "Disconnect" (SC-29).
- **Session**: "Current Session: hh:mm:ss" (SC-30).
- **Server information** behind "Reveal server info": "Secured by {provider}", "Node" with the server name and place, "Public key", and "Matches published key for {server}" as a link. The app does not compare the key (SC-30, BH-30).
- **List**: "Available Locations", a field "Search locations", then "Last chosen", "Pinned" and all cities by continent. One card for each city with flag, city, country and a pin button. Search covers city name, city code, country name and country code, without case and accents (SC-31 to SC-33).
- A click on a card connects at once, also while connected (then it changes the exit and shows "Now connecting to {city}"). A click on the connected city does nothing. Cards are off when offline or when the account has no time (SC-34).
- No list: "No exit servers found" and "Fetch list of exits" (SC-35).
- The official app has no choice of a country, a single server or a relay, and no load or latency marks (SC-33).

### Account (SC-36 to SC-40, BH-12)

- A status card with one of 17 states (SC-38), "Refresh", and "Manage Payments" (opens the payment page in the browser; the link holds the account number).
- "Account Number": hidden as `XXXX - XXXX - XXXX - XXXX - XXXX`, with buttons to show, hide and copy, and "Log out" (SC-39).
- "WireGuard® Configurations" with "Manage Configurations" (a web page; the link holds the account number) (SC-40).
- "Delete Account", red, with one dialog (SC-40).

### Settings (SC-48 to SC-53, BH-19)

Cards in this order: General, DNS Settings, Experimental (closed at first), Network, Appearance. Each control applies at once; there is no Save button. All settings and defaults are in 1.6.

### Help, About, Apps, Developer (SC-54 to SC-59)

- **Help**: "Having trouble?", "Reach out to {support address}", "Create Debug Bundle", "View Latest Debug Bundle", and links to Discord, Matrix and X. The debug bundle is a zip on the Mac. Finder shows it. The user sends it (BH-14, MS-67).
- **About**: icon, version, "(latest version)" or "(update available: v…)", "Check for updates" or "Install update", copyright, "visit obscura.com", "Open Source Licenses", "Terms of Service and Privacy Policy", the WireGuard trademark line. Five clicks on the version open Developer (SC-56, SC-57).
- **Apps**: QR codes for the phone apps (SC-58).
- **Developer**: raw status, API address, relay name for TLS, raw commands (SC-59).

## 1.4 The status menu and the menu bar icon

A click on the icon opens a menu. The items in order (MS-23, SC-43, BH-8):

1. A switch row: "Obscura VPN" and a status line: "Connected to {city}", "Connecting...", "Reconnecting...", "Disconnecting..." or "Not Connected". With the pointer on it: "Click to Cancel", or "Connect to {city}, {CC}", or "Connect via Quick Connect". A click on any part of the row stops a running or connected VPN. Else it connects with the **last used** choice (`AP/StatusItem/ObscuraToggle.swift:90-124`).
2. "Connect via..." with a submenu: "Quick Connect"; "Pinned Locations" with "{city}, {CC}" rows, or "Pinned locations will appear here"; "Current Selection" when the last used city is not a pin; "More Locations…" (opens Location). A check mark shows the last used choice. A click connects or changes the exit (MS-26).
3. "Open Obscura Manager..." (Command-O).
4. Only when the account ends in 10 days or less: "Fund your account..." with "Account expires soon" and "in N days", or "Account is expired". It opens Account (MS-28).
5. "Live Usage": "Upload" and "Download" in B/s, KB/s, MB/s, GB/s (decimal). New each second (MS-29).
6. "Create Debug Bundle", "View Latest Debug Bundle".
7. The version.
8. "Quit and Disconnect" (Command-Q while the menu is open).

There is no update item and no settings item. A connect error from the menu shows no message (MS-25).

The icon is a template image with these states: not connected, connecting (3 moving frames, also for reconnecting), disconnecting (the same frames in reverse), connected (with a small green mark), and connected with a highlighted up or down arrow when that direction has 10 kB/s or more (MS-34). There is no icon for an error, for offline or for an expired account (MS-34).

## 1.5 Notifications and messages

macOS notifications exist for only three events (MS-36 to MS-39): "Automatic connect failed" with "Could not connect automatically at launch."; "Obscura VPN tunnel stopped" with "Tunnel was disabled by another VPN app."; "Error Creating Debug Bundle". The app asks for the permission at the first one. There is no notification for connected, disconnected, reconnecting or expiry (MS-40).

In the window: a red message with the error text of a connect (15 s, or until closed), a yellow message "Now connecting to {city}" that turns green, and messages for a failed log in, log out, delete, key change and login item (SC-61). An expired account during a connect opens the Account section (MS-45).

## 1.6 Settings and their defaults

| Label in the app | Default | What it does | Applies | Source |
|---|---|---|---|---|
| "Launch Obscura VPN at login" | the answer at the first start | Login item, no window | next login | SC-49, MS-9 |
| "Automatically connect at launch" | off | The app connects with the last used choice when it starts and the internet is there | next app start | MS-50, BH-19 |
| "Use Obscura DNS" | selected | DNS of the service in the tunnel | at once | SC-50 |
| "Block ads", "Block trackers", "Block malware", "Block gambling", "Block adult content", "Block social media" | all off | DNS block lists; only on exits of Mullvad | at once | SC-50, BH-54 |
| "Use installed custom system DNS profile" | not selected | The DNS profile of the Mac answers; the block lists are off | at once | SC-50, BH-55 |
| "Enable packet padding" (Experimental) | off | Packets of one size | next connect | SC-51, BH-22 |
| "On demand kill switch" (Experimental) | off | macOS starts the VPN again after a failure and after a restart. It is not a firewall | next connect | MS-51, BH-56 |
| "Small MTU compatibility" (Experimental) | off | For networks with a small MTU | next connect | SC-51 |
| "Use TCP/TLS tunnel" (Experimental) | off | For networks that block UDP | next connect | SC-51 |
| "Post-quantum tunnel" (Experimental) | off | One more key exchange with the exit | next connect | SC-51, UD-4 |
| "[Unstable] Enable Strict Leak Prevention" (Experimental) | off | Blocks all traffic outside the tunnel, also the local network. Cannot go off while connected | at once | SC-51, MS-52 |
| "Rotate WireGuard® key" | a button | A new key for the next tunnel, shows "Rotated" for 2 s | next connect | SC-52 |
| "Light", "Dark", "System" | System | Theme | at once | SC-53 |

Log out resets all of these except the theme, the login item and strict mode. It also removes the pins and the last location (SC-65, BH-35).

## 1.7 The account life cycle

1. **Log in** (SC-14, BH-32): a page with the legal notice, "Create an Account" (or "Start Trial" when the service offers a trial), the field "Obscura Account Number" and "Log In". The field makes groups of four digits and checks the number while the user types: "Account Number is too short (should be 20)", "Account Number is too long (should be 20)", "Mistyped Account Number". Errors show as "Error Logging In" with a text. The limit is 65 s.
2. **Create** (SC-15, BH-33): the app makes a random number, shows it, and asks: "Please write down your account number or store it in an encrypted vault". "Proceed to Payment" works only after a copy. A dialog asks "Please confirm that you have stored your account number somewhere secure". "Continue to payment" opens the browser. Then "Payment" and "Done" show. "Want to use an existing account instead? Go back" leaves the flow. The flow comes back after a restart until "Done".
3. **Time left** (SC-38, SC-45, MS-58): the card shows "Paid Up" with 10 days or more, then "{n} days until expiry" (yellow, red under 5 days), hours and minutes. The sidebar badge says "expires soon" (4 to 10 days), "exp. in 3d", "exp. today" or "expired". The status menu shows its row at 10 days or less. An account that renews by itself has no warning.
4. **No time left**: "Your account has expired", "Top-up or subscribe to continue using Obscura.", and "Manage Account" in place of "Quick Connect" (SC-18, SC-19).
5. **Payment** is always on the web. The page can open `obscuravpn:///payment-succeeded`, and then the app reads the account again (SC-16, MS-10).
6. **Log out**: "You are currently connected to Obscura VPN. Logging out will disconnect you and reset preferences." or "Logging out will reset preferences." (SC-40).
7. **Delete**: "Account deletion is permanent.", with a warning about credit and about an Apple subscription (SC-40).

The app reads the account at start, each 12 h, when Account opens, at "Refresh", at the expiry time, and each 60 s during creation (BH-40).

## 1.8 Connect behaviour

- "Quick Connect" means any exit. The core selects the relay with the shortest answer time, then an exit near that relay (BH-25).
- A city click connects to that city. The app remembers two values after a connect that worked: the last used choice (also Quick Connect) and the last chosen city. A failed connect changes neither (BH-27).
- A change of the exit while connected keeps the VPN on: the state goes to "Changing Locations", traffic stops, then the new exit works (BH-28).
- A connect has no time limit. The core tries again until the user cancels (MS-46). The errors show in the window only (MS-45).
- "Reconnecting" shows only when a working tunnel broke. A new network or a new city shows "Connecting" (MS-43).
- Without internet the app refuses a connect: "Device is offline" (MS-44).
- Cancel is the same as Disconnect (MS-47).

## 1.9 What happens at quit, restart, sleep, network change and errors

| Event | Official behaviour | Source |
|---|---|---|
| Window closed | VPN stays on | MS-6 |
| "Quit and Disconnect" | VPN off, app ends | MS-8 |
| App ends in another way | VPN stays on (not tested) | MS-8 |
| Restart of the Mac | VPN is off. It comes back only with "open at login" plus "connect at launch", or with the on-demand switch | MS-55, UA-18 |
| Login | The app starts without a window. Then "connect at launch", if it is on | MS-3, MS-50 |
| Sleep | Nothing | MS-56 |
| Wake | One probe. A dead tunnel gives "Reconnecting..." | MS-56, BH-58 |
| Another network | A full new connect. Traffic waits | MS-57, BH-58 |
| No network | The tunnel settings stay, the core waits for a network | MS-44, BH-51 |
| Another VPN app starts | macOS stops the tunnel, and a notification shows | MS-59 |
| The tunnel process ends | macOS removes the tunnel; traffic goes direct unless strict mode is on (not tested) | MS-60, UA-19 |
| Account has no time during a connect | The Account section opens. The core tries again until cancel | MS-58 |

## 1.10 Network behaviour that a user can notice

- All IPv4 and IPv6 traffic goes into the tunnel. The local network works: printers, shares, AirPlay. There is no switch for it on macOS (MS-53, BH-53).
- DNS goes to the service in the tunnel. Names of a local DNS server probably do not work, because the tunnel resolver is the default one (BH-50, UA-5; not tested).
- While the tunnel connects or reconnects, internet traffic stops. The local network still works (BH-51).
- A program that binds to Wi-Fi can go around the tunnel. The macOS window for sign-in networks probably uses this way (BH-52, UA-24; not tested).
- Requests to the Obscura API go outside the tunnel, also while connected (UA-11, BH-52).
- macOS shows a VPN entry in System Settings and lets only one VPN app be active (MS-61).

---

# Part 2. What Ombra adds or does in another way

## 2.1 The route and its two choices

Ombra shows the route with real places: this device, entry relay ("sees your IP"), exit ("sees your traffic"), Internet. Entry and exit are choices (OF-11). The official app shows only a picture (SC-25).

- **Exit**: Fastest, a country, a city or one server. Default: Fastest (OF-18).
- **Entry relay**: Fastest, a country, a city or one relay. Default: Fastest. It is a setting that applies to each connect. A change while connected reconnects (OF-20).
- **Change the exit server**: a button changes to the next server (by id) in the same city, for example when a service blocks the address. The new server becomes the exit choice. The button is absent when the city has one server. It never changes the city. At the first use, one dialog explains it (OF-12, `A/ui/connect/ConnectState.kt:99-116`).
- **Pins** also for relays (OF-21).
- On Android a location click only stores the choice (OF-19). On the Mac the official rule wins: a click on an exit connects (EX-84).

## 2.2 Protocols

Settings has one protocol choice with honest texts (OF-22):

- **Stealth** (default): WireGuard inside QUIC. With **packet padding**, default on (OF-25). With "Small-MTU compatibility", default off (OF-26).
- **Speed**: plain WireGuard over UDP. Faster, but networks can see and block it. Tunnel MTU 1280 to 1420, default 1280 (OF-24, OF-26). It uses an API tunnel that the core deletes at a disconnect.
- **TCP/TLS**: for networks that block UDP.

Ombra never changes the protocol by itself. It offers a button (OF-23). A change while connected reconnects at once (OF-22).

## 2.3 Errors that offer a fix

A short error shows only when errors go on for 5 s. An error that a retry cannot fix shows at once (OF-15). Many errors have one button that fixes the cause. The table is the merged list for Ombra Mac. "Exists" and "new" are about the codes of `daemon/src/protocol.rs:228-244`.

| Code | Meaning for the user | Fix action | Code is |
|---|---|---|---|
| `accountExpired` | Your account has no time left. | Manage Payments (EX-118) | exists |
| `invalidAccount` | Obscura does not accept this account number. Log out and enter it again. | Open Account | exists |
| `notLoggedIn` | You are logged out. Log in to connect. | Log in | exists |
| `noSlotsLeft` | You cannot have more than five active devices. Disconnect a device, or delete a WireGuard configuration. | Manage Configurations (EX-75) | exists |
| `tooOld` | This version of Ombra is too old for the Obscura servers. | Text: `brew upgrade ombra` | exists |
| `unknownExit` | The location that you chose is not in the server list now. | Quick Connect | exists |
| `noInternet` | This Mac has no internet connection. Ombra connects when the network is back. | none | exists |
| `noRelay` | Cannot reach any relay. This network may block QUIC (UDP). With a chosen relay: Cannot reach the entry relay that you chose. | Use TCP/TLS, or Use fastest relay | exists |
| `apiUnreachable` | Cannot reach the Obscura API. You may be offline, or this network blocks it. | none | exists |
| `apiError` | The Obscura API answered with an error. Ombra tries again. | none | new |
| `rateLimited` | Too many requests to the Obscura API. Ombra tries again in a moment. | none | new |
| `signupLimit` | Sign up limit exceeded. Please try again in a few hours. | none | new |
| `udpBlocked` | UDP seems blocked on this network. | Switch to Stealth | new |
| `setupFailed` | Ombra could not set up the tunnel on this Mac. It tries again. | Try again; Save Diagnostics | new |
| `dnsFailed` | The tunnel works, but Ombra could not set the DNS of this Mac. It tries again. | Try again; Save Diagnostics | new |
| `otherVpn` | Another VPN is on. Turn it off first. | Open VPN Settings | exists |
| `lockFailed` | Strict mode is on, and the leak lock does not work. So Ombra did not connect. | Open Settings | exists, new meaning |
| `unlockFailed` | The lock did not open. Press Disconnect again, or restart this Mac. | Disconnect | exists |
| `serviceFault` | The Ombra service has a fault. | Try again | exists |
| `saveFailed` | Ombra could not write to the disk. | none | exists |
| `invalidValue` | A value of a setting is not permitted. | none | new |
| `other` | The connection failed. Ombra tries again. If this goes on, choose a different location. | Quick Connect, when one server or city was chosen | exists |

Sources for the words: OF-15, SC-62, BH-46, DESIGN §7.5.

## 2.4 DNS

- Block lists as in the official app, plus an honest note when they do not apply: the exit is not run by Mullvad, or other DNS servers are in use (OF-29).
- **Custom DNS servers**: IP addresses only. They replace the DNS of the service, and all queries go through the tunnel. So a server in the local network cannot answer. Default: none (OF-30, `A/ui/settings/Addresses.kt:4-33`).
- Android warns when a system-wide encrypted DNS overrides the choice (OF-32).

## 2.5 The leak lock and the local network

- Android has lockdown: no traffic without the VPN (OF-35). The Mac form is the `pf` lock of the daemon (DESIGN §5.7). It is on while the user wants the VPN and it works. The official app has no such lock (UA-24).
- **Local network switch**: Ombra has one (OF-33). The Mac default is open (E4).
- **Strict mode** blocks the local network and needs a proven lock (E4).

## 2.6 Account privacy

- On Android, show, copy, payment, log out and delete need the screen lock, one time for each visit (OF-48). On the Mac this is Touch ID or the password, for each use of the number and for delete (EX-122).
- A copied number has the mark for secrets and leaves the clipboard after 60 s (OF-47, `A/ui/components/Clipboard.kt:33-60`). On the Mac it also does not go to other devices.
- A note at the payment button: the link holds the account number, so the browser history keeps it (OF-46).
- **Referral switch** at account creation, default on: the account and the Ombra developer each get one free month after the first payment (OF-43).
- Welcome page: three facts about the service, and the line that Ombra is independent (OF-41).

## 2.7 Figures, details, keys

- Latency and protocol next to the rates and the session time (OF-13).
- Connection details: relay, relay address and ports, exit server, operator, transport, both public keys, and a link to compare the exit key (OF-14).
- **Key age**: a new WireGuard key each 30 days (default), each day, or at each connect (OF-51).
- **Relay SNI host** for networks that block Obscura, default empty (OF-27).

## 2.8 Behaviour from the Ombra core

No setting. The user sees fewer interruptions (OF-37, BH-61):

- A new network moves a Stealth or Speed tunnel to it. The exit address stays the same. The official app connects again.
- A lost network keeps the tunnel for 5 s.
- Failed connects wait 0, 1, 3, 7, 15, then 29 s, not 1 s each time. A new network, a wake or a user action ends the wait (`C/tunnel_state.rs:630-664`).
- An account without time waits 5 minutes between tries.

## 2.9 About, support, texts

A settings row that opens more shows its value, for example "Stealth, with padding" (OF-5). "Who sees what" (OF-57), speed test tips (OF-58), links to support the developer (OF-60), a small donation card (OF-61, `A/ui/Donate.kt:26-73`), licences (OF-59). The tone is plain: each choice states its cost, no marketing words, no exclamation marks (OF-6).

---

# Part 3. Feature table

Verdicts: `official-same`, `official-adapted`, `ombra-extra`, `later`, `dropped`.

Last column, "Ombra core at 9e89bd8":
- **Has**: the core has it. The call is named. "cs" means a call through `Manager::run_on_client_state`.
- **Daemon**: the core has no part in it. Only daemon code is necessary.
- **Repo**: a change in the Ombra repo is necessary. It is named.
- **App**: only app or package code. The core and the daemon have no part in it.

"Default mode" means: strict mode is off.

## 3.1 Install, first run, update

| ID | Element | From | Verdict | What Ombra Mac does | Reason | Ombra core at 9e89bd8 |
|---|---|---|---|---|---|---|
| EX-1 | Install | official | official-adapted | One unsigned `.pkg`, with Homebrew or `sudo installer`. One administrator password. macOS then shows its "background item" message. | E7 | App (package scripts) |
| EX-2 | "Allow System Extension", "Enabling Network Extension", "Reboot Required" | official | dropped | No such step. | E3: Apple entitlement | App |
| EX-3 | "Allow VPN Configuration", "Enable Obscura VPN", the VPN entry in System Settings | official | dropped | No such step and no entry. The app itself is the only place to see and stop the VPN. | E3: Apple entitlement | App |
| EX-4 | Start view "Starting Obscura", "Loading initial app status" | both | official-adapted | The window shows its content when the first state of the daemon comes. After 0.4 s without a state: a spinner. | One check, not five: the daemon replaces the extension | App |
| EX-5 | The service does not answer ("Problem initializing Tunnel Provider") | both | official-adapted | After 15 s without an answer: a view that names the cause (not installed, off in Login Items, does not start, updated), a fix for each cause, and if the lock can still be on. It goes away by itself when the service answers. | E9; the official view has no fix (MS-19) | App |
| EX-6 | Question "Open at Login" | official | official-same | One time at the first start, before the log-in page: "Do you want Ombra to open automatically when you log in?" Yes or No. The app does not register itself without a "Yes". | | App (`SMAppService.mainApp`) |
| EX-7 | "Check for Updates…", "Check for updates", "Install update", "(latest version)", the green dot, checks each 6 h | official | dropped | No check. About shows the version and a link to the releases page, which opens in the browser. | Owner rule: no update check, no Sparkle | App |
| EX-8 | "System Extension Update Required", "Disconnect and Update" | official | official-adapted | `brew upgrade ombra`. The lock stays closed, the tunnel comes back without a click. An app that still runs says "Ombra was updated" with "Open again". | E7, owner rule | Daemon |
| EX-9 | Uninstall, and the way out when nothing works | official | official-adapted | `brew uninstall`. The recovery command, and "turn Ombra off in Login Items, then restart", are in Help and in the service view. | E7: root files need their own removal | Daemon (`--cleanup`) |
| EX-10 | Order of the first run | official | official-adapted | Service check, "Open at Login" question, log in or create. | Two approvals are gone | App |

## 3.2 App life, window, menus

| ID | Element | From | Verdict | What Ombra Mac does | Reason | Ombra core at 9e89bd8 |
|---|---|---|---|---|---|---|
| EX-11 | Dock app and menu bar app | official | official-same | Dock icon while the window is open. Menu bar icon always. | Replaces the menu-only app of DESIGN §8.3 | App |
| EX-12 | One main window | official | official-same | One window, start size about 800 x 600. macOS keeps size and position. | | App |
| EX-13 | Sections Connection, Location, Account, Settings, Help, About | official | official-adapted | A user finds each of the six names and its content. The UI concept can join two of them if both names stay visible. "Apps" is absent (EX-200). | E2 | App |
| EX-14 | The window opens on Connection | official | official-same | Yes, after each open. | | App |
| EX-15 | Window title = section name; "Obscura" while logged out | official | official-same | "Ombra" while logged out. | Own name | App |
| EX-16 | Closing the window | official | official-same | The Dock icon goes, the menu bar icon and the VPN stay. | | App |
| EX-17 | Command-Q is "Close Window" in the app menu | official | official-same | The same. So a habit does not end the VPN or its icon. The app menu item has this name. | The Mac habit is "Quit", but an official user relies on this | App |
| EX-18 | App, Edit, View, Window and Help menus | official | official-adapted | Standard macOS menus. Plus "Settings…" (Command-comma), and menu items with keys for connect, disconnect and the sections. | Mac rule: keyboard first | App |
| EX-19 | One process | official | official-same | A second start shows the window of the first. | | App |
| EX-20 | Start as a login item | official | official-same | No window, no Dock icon. | | App |
| EX-21 | Open again from Finder, Spotlight or the Dock | official | official-same | Shows the window. This also works when the menu bar icon is hidden. | | App |
| EX-22 | Hidden sidebar while logged out or during creation | official | official-same | Only the log-in or creation page shows. If the VPN is wanted, Disconnect also shows (EX-82). | | App |
| EX-23 | "Light", "Dark", "System" | both | official-same | Default System. The app stores it. | | App |
| EX-24 | Command-J changes light and dark | official | official-same | The same key. | | App |
| EX-25 | Wallpaper colours | Ombra | dropped | One orange palette. | E3: Android only | App |
| EX-26 | Character art, pixel backgrounds, colours of the official app | official | official-adapted | The state has a picture in the Ombra identity (moon, orange, green, red). | Trademark; owner rule on identity | App |
| EX-27 | Round button "to the top" in long lists | official | official-adapted | Native scroll views with the normal macOS keys. No button. | E2: it replaces a web habit | App |
| EX-28 | Text cannot be selected | official | official-adapted | Keys, server names and addresses can be selected and copied. | OF-14 | App |
| EX-29 | `obscuravpn:///open`, `/account`, `/location`, `/payment-succeeded`, `/manage-subscription` | official | dropped | No URL scheme. After a payment the app reads the account by itself (EX-119). | The scheme is the vendor's. An own scheme lets each program command the app that passes the pin (MP-26): E1, security | App |
| EX-30 | "Fatal Error While Rendering" page | official | dropped | Not necessary. | Owner rule: no web view | App |
| EX-31 | Developer view, Command-Shift-D, five clicks on the version | official | dropped | None. | E1, security: raw commands and the API address let a user process send the account number to another host (OP-16) | App |
| EX-32 | Core console (debug builds) | Ombra | dropped | None. | Same as EX-31 | App |
| EX-33 | Launcher shortcuts "Connect", "Disconnect" | Ombra | official-adapted | The status menu switch, and menu items with keys. No App Intents and no AppleScript. | E3: Android form. App Intents let other programs give commands (MP-26) | App |
| EX-34 | Badge on "Account" | official | official-same | "expires soon" (4 to 10 days), "exp. in {n}d" (1 to 3), "exp. today", "expired". Yellow, red from 3 days. None when the account renews. | | Has: `Manager::get_account_info`, `Status.account` |

## 3.3 Menu bar icon and status menu

| ID | Element | From | Verdict | What Ombra Mac does | Reason | Ombra core at 9e89bd8 |
|---|---|---|---|---|---|---|
| EX-35 | Icon states | official | official-adapted | Moon icon with clear states: not connected, connecting (also reconnecting), disconnecting, connected. "Connected" depends on the connection only, not on the lock. Motion is a choice of the design and obeys Reduce Motion. | Own icon; E5 | App |
| EX-36 | Icon for a problem | Ombra | ombra-extra | A mark on the icon when a problem needs the user: a connect error that shows, a broken lock, no service, an account without time. | The official app is silent (MS-34) | App |
| EX-37 | Up and down activity in the icon, from 10 kB/s | official | official-adapted | The icon shows activity up and down from 10 kB/s. The app reads the counters each second, only while connected and while the display is awake. | Own icon; less work when idle | Has: `Manager::traffic_stats` |
| EX-38 | Accessibility text of the icon | Ombra | ombra-extra | The status line is the label. | Mac rule | App |
| EX-39 | The switch row | official | official-same | Two lines ("Ombra" and the state) and a switch. The full row is clickable. On: only when connected. | | Has: EX-54, EX-56 |
| EX-40 | Status line of the row | official | official-same | "Connected to {city}", "Connecting...", "Reconnecting...", "Disconnecting...", "Not Connected". | E5 | Has: `Status.vpn_status` |
| EX-41 | Text with the pointer on the row | official | official-same | "Click to Cancel", "Connect to {city}, {CC}", "Connect via Quick Connect". New: "Connect to {country}", and city plus server name for a server choice. | | Has: `Status.last_exit` |
| EX-42 | Lock line in the menu | Ombra | ombra-extra | A second, small line for the lock (EX-61). | E5 | Daemon (`lock` in the state) |
| EX-43 | A connect error from the menu | official | official-adapted | The menu shows the error text and its fix. | The official menu is silent (MS-70) | Has: `connect_error` |
| EX-44 | "Connect via..." | official | official-same | "Quick Connect", "Pinned Locations", "Current Selection", "More Locations…". A check mark on the last used choice. A click connects or changes the exit. Empty: "Pinned locations will appear here". While the list loads: "Loading Locations...". | | Has: EX-53, EX-86 |
| EX-45 | "Use another server in this city" in the menu | Ombra | ombra-extra | One item while connected, when the city has two or more servers. | | Has: EX-94 |
| EX-46 | "Open Obscura Manager..." (Command-O) | official | official-same | "Open Ombra". It always works, also before the log in. | Own name | App |
| EX-47 | "Fund your account..." row | official | official-same | At 10 days or less, or expired: the text and "in N days", "in 1 day", "in < 1 day" or "Account is expired". Opens Account. Hidden during creation and for an account that renews. | | Has: `Status.account` |
| EX-48 | "Live Usage" | official | official-same | Upload and download each second while the menu is open. Units B/s, KB/s, MB/s, GB/s, decimal. Fixed width. 0 when not connected. | Rates as in the official app, not bit/s of Android (OF-13): E1 | Has: `Manager::traffic_stats` |
| EX-49 | "Create Debug Bundle", "View Latest Debug Bundle" | official | official-adapted | Not in the menu. Help has "Save Diagnostics…" (EX-192). | It serves vendor support; the menu stays short | Daemon |
| EX-50 | Version line | official | official-same | One line, not clickable. | | App |
| EX-51 | "Quit and Disconnect" | official | official-same | Disconnect, wait for the answer for 5 s at most, then quit. If the lock did not open, the app stays and says it. | The official app does not wait (MS-8). A closed lock without an icon would be a trap | Has: EX-56 |
| EX-52 | Quick Settings tile | Ombra | official-adapted | The status menu replaces it. | E3: Android form | App |

## 3.4 Connect

| ID | Element | From | Verdict | What Ombra Mac does | Reason | Ombra core at 9e89bd8 |
|---|---|---|---|---|---|---|
| EX-53 | "Quick Connect" | official | official-same | Connects to any exit, through the entry relay choice (EX-96). Off without internet. | | Has: cs `set_tunnel_target_state(Some(args), Some(true))`, `ExitSelector::Any` |
| EX-54 | Connect with the last used choice | official | official-same | The menu switch and "connect at launch" use it. With no earlier connect: Quick Connect. | | Has: `Status.last_exit` |
| EX-55 | "Cancel Connecting", "Cancel" | official | official-same | Stops the attempt in each phase, also while reconnecting or changing. | The official "Cancel" next to the city sends a connect in two states (SC-66) | Has: EX-56 |
| EX-56 | "Disconnect" | both | official-same | One click, no question. The lock opens, the routes and DNS go back. | | Has: cs `set_tunnel_target_state(None, Some(false))`, plus Daemon |
| EX-57 | City choice next to the connect button | official | official-same | Reach a city, a pin and the last chosen city from Connection without a change of the section. | | Has: EX-84 |
| EX-58 | State words | both | official-adapted | Official words: connected, connecting, reconnecting, changing location, disconnecting, not connected, offline. Never "Protected" as the headline. | E5; Android and DESIGN §8.4 use "Protected" | Has: `VpnStatus` (`reconnecting`); the app adds "changing" and "disconnecting" |
| EX-59 | Second line under the state | both | official-adapted | A useful fact, not a slogan. Connecting: that internet traffic waits. Offline: that Ombra needs a network. | OF-6, OF-9; E2: quiet style | App |
| EX-60 | "Traffic is protected" | official | official-adapted | A sentence about leak protection only with `lock = ok`. Else: "Traffic uses the VPN." | E5; the official text shows without a check (BH-63) | Daemon (`lock`) |
| EX-61 | Lock indicator | Ombra | ombra-extra | A small second line or sign: lock on, lock not tested yet, or "routing only" with a notice. | E4, E5 | Daemon |
| EX-62 | Change of the exit while connected | official | official-same | No disconnect step. State "changing location", then connected to the new place. Internet traffic waits. | | Has: EX-53 with new args |
| EX-63 | Offline | official | official-same | "Offline"; connect controls are off; a connect command gets `noInternet`. A network that goes away later does not end the wish. | | Daemon (`online` from `monitor.rs`) |
| EX-64 | "Validating Account..." | official | official-adapted | The text shows only while a request runs. Connect stays possible when nobody knows the account state. | An API that does not answer must not stop a connect | Has: `Status.account` |
| EX-65 | "Manage Account" in place of connect | both | official-same | With an account without time, the main action opens Account. | | Has: `Status.account` |
| EX-66 | Path picture | both | ombra-extra | The route with real places: This Mac, entry relay ("sees your IP"), exit ("sees your traffic"), Internet. Off: it shows the choices. Connected: it shows the real relay and exit. | It replaces the picture of the official app (SC-25) | Has: `VpnStatus::Connected {relay, exit}` |
| EX-67 | "Check my Connection" | official | official-same | While connected: opens `https://obscura.com/check` in the browser. | | App |
| EX-68 | "Current Session" hh:mm:ss | both | official-same | Shows while connected. | | Has: `Manager::traffic_stats` |
| EX-69 | Latency and protocol in use | Ombra | ombra-extra | Shown with the session. A dash until a value exists. | | Has: `Manager::traffic_stats`, `transport` |
| EX-70 | "Reveal server info" | both | official-adapted | "Secured by {provider}", server name and place, exit public key, link to the page of the server. Plus relay, relay address and ports, transport and own public key. | OF-14 | Has: `VpnStatus::Connected` |
| EX-71 | "Matches published key for {server}" | official | official-adapted | "Compare the key on the page of {provider}". The link opens only when it starts with `https://`. | The official app does no comparison (BH-30) | Has: `provider_url` |
| EX-72 | Error texts | both | ombra-extra | The table in 2.3. The texts show in the window and in the menu. | OF-15 | Has: `ConnectErrorCode`, plus Daemon codes |
| EX-73 | When an error shows | Ombra | ombra-extra | A short error after 5 s of errors. An error that a retry cannot fix at once. | | App |
| EX-74 | One-click fixes | Ombra | ombra-extra | Use TCP/TLS, Switch to Stealth, Use fastest relay, Quick Connect, Open Account, Try again. | | Has: cs setters |
| EX-75 | A fix that needs a web page while the VPN connects | Ombra | ombra-extra | The app asks: "Ombra must disconnect to open this page", with "Disconnect and Open". While connected or off, the page opens at once. | Traffic waits while the VPN connects, in both apps (BH-51) | App |
| EX-76 | An expired account during a connect | official | official-adapted | The window comes to front on Account, one time for each connect. The tries go on each 5 minutes until cancel, or at once when the account has time. | Core rule P36 | Has: `ConnectErrorCode`, `update_account_info` |
| EX-77 | No time limit for a connect | official | official-same | Tries go on until cancel. | | Has |
| EX-78 | Time between tries | both | ombra-extra | 0, 1, 3, 7, 15, 29 s. A click on the target, "Try again", a wake or a new network tries at once. | P9 is in the core; the official wait is 1 s | Has: `tunnel_state::retry_connect_now` |
| EX-79 | "Now connecting to {city}" message | official | official-adapted | The state itself shows the target. No extra message. | E2: one place for the state | App |
| EX-80 | Messages for results: "Error Connecting", "Success", "Failed", "Rotated", "Error Fetching Status" | official | official-adapted | The result shows next to the control that the user clicked. An error stays until the next action. | OF-5: a problem shows where the user can fix it | App |
| EX-81 | "lock-in" banner and pop-up | official | dropped | None. | E3: vendor promotion | App |
| EX-82 | VPN wanted, but no login | Ombra | ombra-extra | Disconnect stays visible, with the text "Log in, or disconnect". | E9 (DESIGN §8.4, OR-4) | Daemon |

## 3.5 Locations

| ID | Element | From | Verdict | What Ombra Mac does | Reason | Ombra core at 9e89bd8 |
|---|---|---|---|---|---|---|
| EX-83 | List of cities by continent | official | official-same | The city is the main entry, with its flag and country. Continents in the official order, then country, then city. Mexico is in "Latin America". | | Has: cs `get_cached_exit_list` |
| EX-84 | A click on a location | official | official-same | Connects at once, or changes the exit. A click on the connected city does nothing. | E1: the official user relies on it. Android only stores the choice (OF-19) | Has: EX-53 with `ExitSelector::City` |
| EX-85 | Search | both | official-same | City name, city code, country name, country code, server name. No case, no accents. "No locations found". A key puts the cursor in the field. | | App |
| EX-86 | Pinned cities | both | official-same | Pin and unpin a city without a connect. In the list, the city choice and the menu. The menu has the order of pinning. A pin with no server in the list is hidden. | Do not copy the unpin fault (BH-63) | Has: cs `set_pinned_exits` |
| EX-87 | "Last chosen" | official | official-same | Marks the last place that worked and was not a Quick Connect. | | Has: `Status.last_chosen_exit` |
| EX-88 | Locations that cannot be used | official | official-same | Off when offline, while disconnecting, or with an account without time. The reason shows. | | App |
| EX-89 | "No exit servers found", "Fetch list of exits" | official | official-adapted | While the first list loads: "Loading". After an error: the reason and "Fetch list of exits". | The official text is wrong while the list loads (SC-66) | Has: `Manager::maybe_update_exits` |
| EX-90 | Refresh of the list | both | official-adapted | At a log in, when Location opens (if older than 60 s), at each connect and each 12 h. | The official app asks each 60 s while Location is open (SC-64). The list changes seldom: fewer requests | Has: `maybe_update_exits`, `maybe_update_relays` |
| EX-91 | Choice of a country | Ombra | ombra-extra | Connects to any city of the country. | | Has: `ExitSelector::Country` |
| EX-92 | Choice of one server | Ombra | ombra-extra | Connects to this server only. The list shows the server name and the provider. | | Has: `ExitSelector::Exit` |
| EX-93 | "3 cities · 7 servers" | Ombra | ombra-extra | Shown where a country or a city can open. | | App |
| EX-94 | Another server in the same city | Ombra | ombra-extra | While connected: the next server id in the same city, then the first again. The new server becomes the last used choice. Absent with one server. Never another city. | Owner decision (OF-12) | Has: EX-53 with `ExitSelector::Exit` |
| EX-95 | Dialog at the first use of EX-94 | Ombra | ombra-extra | One time: what changes, and when to use it. | | App |
| EX-96 | Entry relay choice | Ombra | ombra-extra | Fastest (default), a country, a city or one relay. It is a setting, so a click here does not connect. A change while connected reconnects. It stays for Quick Connect. | | Has: `TunnelArgs.relay`, cs `get_cached_relay_list` |
| EX-97 | Pinned relays | Ombra | ombra-extra | Pin and unpin one relay. | | Daemon (`settings.json`) |
| EX-98 | A chosen place that is not in the list | Ombra | ombra-extra | Error `unknownExit` with Quick Connect. | | Daemon |
| EX-99 | "Data centre N · Tier N" at a server | Ombra | ombra-extra | Shown only as detail of a server. | | Has: `OneExit.datacenter_id`, `tier` |

## 3.6 Account

| ID | Element | From | Verdict | What Ombra Mac does | Reason | Ombra core at 9e89bd8 |
|---|---|---|---|---|---|---|
| EX-100 | Log in with the number | both | official-same | A field for 20 digits. Spaces and dashes in a pasted number are fine. Live check: too short, too long, "Mistyped Account Number". A typing error makes no network call. | | Has: `Manager::login`; the check is in `protocol.rs` |
| EX-101 | 65 s limit of a log in | official | official-same | After 65 s: an error with "Try again". Disconnect works in this time. | | Daemon |
| EX-102 | Log-in errors | both | official-adapted | The Ombra texts with the next step (OF-42). | OF-6 | Has: `ApiError` |
| EX-103 | AutoFill can save the number | official | official-adapted | The field is not a user name or password field, so macOS does not offer to save it. | Privacy (UA-15); associated domains need an entitlement | App |
| EX-104 | "Terms of Service and Privacy Policy" | both | official-same | Text and link at the create button and in About. | | App |
| EX-105 | Facts on the first page | Ombra | ombra-extra | Three short facts, and "Ombra is independent. Obscura does not make it." | OF-41 | App |
| EX-106 | "Create an Account" | both | official-same | The daemon makes a random number with a check digit and logs in with it. | The app never makes or sends it | Has: `Manager::login`, cs `set_in_new_account_flow` |
| EX-107 | "Start Trial" | both | official-same | The button has this name when the service offers a trial. The daemon asks only while the log-in page is open. | | Has: `Manager::get_service_status` |
| EX-108 | Referral switch | Ombra | ombra-extra | On the creation page, default on, with the text of OF-43. The README names it. A failure shows nothing. | Owner decision on Android | Has: `Manager::use_referral_code` |
| EX-109 | New number: show, copy, store | both | official-adapted | The number shows at once. "Copy Account Number". The next step needs a copy, or the check "I saved my account number". No digit animation. | Two ways to go on (OF-44); E2 | Daemon (`accountNumber`) |
| EX-110 | "Please confirm that you have stored your account number somewhere secure" | official | official-same | Asked before the payment page opens. | | App |
| EX-111 | "Done" | both | official-adapted | Ends the flow, also without a payment. Needs a copy or the check, also with a trial. | The official app lets a trial user go on without the number (BH-63) | Has: cs `set_in_new_account_flow(false)` |
| EX-112 | "Want to use an existing account instead? Go back" | both | official-adapted | Asks first: without its number, nobody can use the new account again. Then log out. | OF-44 | Has: `Manager::logout` |
| EX-113 | The creation page comes back after a restart | official | official-same | Until "Done". | | Has: `Status.in_new_account_flow` |
| EX-114 | The 17 account states and texts | official | official-same | The states and words of SC-38. The daemon calculates the state from the account data, the app makes the text. | | Has: `AccountInfo`; the rules are Daemon code |
| EX-115 | "Paid with: …" | Ombra | ombra-extra | Free trial, top-up, subscription on obscura.com, Google Play or App Store. | OF-45 | Has: `AccountInfo.primary_funding` |
| EX-116 | "Refresh" | both | official-same | Reads the account now. Shows the time of the last check, or the error. | OF-45 | Has: `Manager::get_account_info` |
| EX-117 | When the account is read | both | official-adapted | At the start of the daemon, after a log in, each 12 h, when Account opens, at the expiry time, at `accountExpired`, and each 60 s during creation. | The official status menu asks more often near the end (MS-33): fewer requests | Has: `Manager::get_account_info` |
| EX-118 | "Manage Payments" | both | official-same | Opens `https://obscura.com/pay#account_id=…` in the default browser, with the note of 2.6. | | Daemon (`accountNumber`) |
| EX-119 | After the payment | official | official-adapted | The app reads the account when it becomes active again after it opened the page, and each 60 s for 10 minutes. | No URL scheme (EX-29) | Has: `Manager::get_account_info` |
| EX-120 | "WireGuard® Configurations", "Manage Configurations" | official | official-same | Opens `https://obscura.com/account/tunnels#account_id=…` with the same note. | | Daemon (`accountNumber`) |
| EX-121 | Account number: show, hide, copy | both | official-same | Hidden at each visit. Show and copy on a click. The number leaves the memory of the app when it hides. | E6 | Daemon (`accountNumber`) |
| EX-122 | Touch ID or password | Ombra | ombra-extra | Before each use of the number (show, copy, both web pages) and before Delete. One prompt for each visit of Account. No prompt during creation, and none on a Mac without a password. | The rule is one for all ways out of the number | App (`LAContext`) |
| EX-123 | Clipboard | Ombra | ombra-extra | The copy has the marks for secrets, stays on this Mac, and goes away after 60 s if it is still there. The text says it. | | App |
| EX-124 | "Log out" | both | official-same | Works also while connected: the daemon disconnects first. Dialog with the official text, plus "Make sure you saved your account number". | OF-49 | Has: `Manager::logout` |
| EX-125 | What a log out resets | both | official-adapted | Pins, last places, entry relay, protocol, DNS, key age, SNI, kill switch, connect at launch: back to the default. Kept: theme, open at login, strict mode, local network switch. | Official rule, and less data stays. Android keeps the settings (OF-49). A log out must not weaken a protection | Has: the core resets its part; Daemon for `settings.json` |
| EX-126 | "Delete Account" | both | official-same | One dialog with the official warnings (credit, Apple subscription). Then a log out. | | Has: `Manager::delete_account`, `logout` |
| EX-127 | Store purchase, promo codes, restore | official (phones) | dropped | None. | E3: store purchase | App |

## 3.7 Settings

| ID | Element | From | Verdict | What Ombra Mac does | Reason | Ombra core at 9e89bd8 |
|---|---|---|---|---|---|---|
| EX-128 | Settings apply at once | both | official-same | No Save button. A change that needs a new tunnel reconnects at once, and the text says it. | The core reconnects by itself (BH-22) | Has: `TargetState` |
| EX-129 | "Launch Obscura VPN at login" | official | official-same | "Launch Ombra at login". The switch shows the real state, also after a change in System Settings. A failure names the place in System Settings. | | App |
| EX-130 | "Automatically connect at launch" | both | official-same | Default off. At each start of the app: wait for the internet, then connect with the last used choice. Does nothing when the VPN is on. | | Daemon (setting), App (sends `connect`) |
| EX-131 | "Use Obscura DNS" | both | official-same | Default. | | Has: `OsNetworkConfig.dns` |
| EX-132 | Six block lists | both | official-same | All off. Off and grey with other DNS modes, the values stay. | | Has: cs `set_dns_content_block` (value from JSON) |
| EX-133 | Note when the lists do not apply | Ombra | ombra-extra | "The exit in use is not run by Mullvad, so the block lists do not apply now." | | App (provider of the exit) |
| EX-134 | Help link of DNS | official | official-same | Opens `https://obscura.com/knowledge/dns-options`. | | App |
| EX-135 | "Use installed custom system DNS profile" | both | official-adapted | The daemon publishes no DNS server for all names. The rule that blocks DNS to local servers stays. So an encrypted DNS profile works through the tunnel. Without a profile, names do not resolve while the lock is on, and the text says it. | Same control. The Android meaning "network DNS" is a leak on purpose (OF-31): goal 1 | Has: cs `set_use_system_dns`; Daemon for the DNS service |
| EX-136 | Custom DNS servers | Ombra | ombra-extra | A third DNS mode with a list of IP addresses (8 at most). Queries go through the tunnel. Checks as in `A/ui/settings/Addresses.kt`. Default empty. | | Daemon (`TunConfig.dns`, host routes), Has: cs `refresh_os_network_config` |
| EX-137 | Warning when a DNS profile overrides the choice | Ombra | ombra-extra | A notice in DNS, if a reliable test exists on the Mac. Until then the help text says it. | O-13 | Daemon |
| EX-138 | Protocol choice; "Use TCP/TLS tunnel" | both | official-adapted | One choice: Stealth (default), Speed, TCP/TLS, each with its cost. | One control, not a switch and a mode | Has: `TunnelArgs.mode` |
| EX-139 | Speed mode | Ombra | ombra-extra | As on Android. The text names the risk. It uses a device slot while connected. | O-15 | Has: `TunnelMode::WireguardUdp` |
| EX-140 | Speed mode: network error messages do not end the tunnel | Ombra | later | Until then, such an error gives a short reconnect. | E3: Repo change | Repo: a macOS list in `ICMP_ERRNOS`, `C/quicwg.rs:1067-1068` |
| EX-141 | No silent change of the protocol | Ombra | ombra-extra | Only the user changes it. | | Has |
| EX-142 | Tunnel MTU of Speed mode | Ombra | ombra-extra | 1280 to 1420 in steps of 10, default 1280, in an advanced place. | | Has: `TunnelArgs.udp_mtu` |
| EX-143 | "Enable packet padding" | both | official-adapted | A switch, default **on**, only for Stealth. Text: "Uses more upload bandwidth." | The official default is off. A user does not rely on "off": nothing breaks. The owner decided "Stealth with padding" as the main mode. This also brings back the switch that F11 removed | Has: cs `set_feature_flag("quicFramePadding")` |
| EX-144 | "Small MTU compatibility" | both | official-same | Default off, only for Stealth. | | Has: cs `set_feature_flag("forceSmallMtu")` |
| EX-145 | "Post-quantum tunnel" | official | later | Not shown. The README says it. | E3: Repo change | Repo: port upstream `51a4a42` (`mullvad_ephemeral_peer/`, `userspace_tcp*`, `switch_peer`) (UD-4) |
| EX-146 | Post-quantum handshake with the relay (always on, no setting) | official | later | The README says that it is not post-quantum yet. | E8 | Repo: patch C1, `rustls_config` in `C/quicwg.rs` with `aws_lc_rs` |
| EX-147 | "On demand kill switch" | official | official-adapted | Default off. On: the wish for the VPN survives a restart of the Mac. The daemon then loads the lock and connects at boot, before the login. It applies at once. The text says this, not more. If "Launch Ombra at login" is off, it also says that the Mac can be without internet and without the icon after a restart. | No NetworkExtension; the lock replaces "on demand" (BH-56) | Daemon (`wanted`); Has: cs `set_tunnel_target_state(None, Some(true))` |
| EX-148 | "[Unstable] Enable Strict Leak Prevention" | official | official-adapted | Default off. On: the local network is blocked, and a connect needs a proven lock, else `lockFailed`. It can change while connected. If the lock is not proven at that moment, the switch stays off. If the lock breaks later, the tunnel stays, a notice shows, and the daemon repairs. "[Unstable]" goes away only after the test of O-10. | E4; another technique than `includeAllNetworks` | Daemon |
| EX-149 | Local network switch | Ombra | ombra-extra | "Allow local network access", default **on**. Strict mode turns it off and says so. Off with a broken lock: the notice says that the local network is not blocked. | E4: the official Mac app is open and has no switch | Daemon (`Want.lan`) |
| EX-150 | "Rotate WireGuard® key" | both | official-same | Shows "Rotated". The next tunnel uses the new key. | | Has: cs `rotate_wg_key` |
| EX-151 | Automatic new key | Ombra | ombra-extra | Each 30 days (default), each day, at each connect. | | Has: cs `set_wg_key_max_age` |
| EX-152 | Relay SNI host | Ombra | ombra-extra | In an advanced place, default empty. The daemon checks the name (`A/ui/settings/Addresses.kt`, `isHostName`). | | Has: cs `set_sni_relay` |
| EX-153 | Backup API host | Ombra | dropped | None. The core still uses the backup host of Obscura. | E1, security: the setting makes the root daemon send the account number to another host (OF-28) | App |
| EX-154 | Split tunnelling by app | Ombra | dropped | None. | E3: Apple entitlement (OF-34) | App |
| EX-155 | "Always-on VPN" and lockdown rows, "Open Android VPN settings" | Ombra | dropped | None. The meaning is in EX-147 and EX-148. | E3: Android only | App |
| EX-156 | "Hide details in the notification" | Ombra | ombra-extra | No switch. A notification never names a place. | OF-53 | App |
| EX-157 | "Block screenshots everywhere" | Ombra | dropped | None. The app does not claim it. | E3: Android only. No reliable form on macOS (OP-19) | App |
| EX-158 | Hide windows of other apps on top | Ombra | dropped | None. | E3: Android only | App |
| EX-159 | Battery hint, VPN consent texts, haptics | Ombra | dropped | None. | E3: Android only | App |
| EX-160 | "Keep detailed logs" | Ombra | later | No switch. The daemon always keeps one small log without addresses or places, and EX-192 gives it to the user. | E3: Repo change. Texts of the core log can hold addresses (DESIGN §5.11) | Repo: a log file for macOS in `C/logging.rs:72-75` |

## 3.8 Network and life cycle

| ID | Element | From | Verdict | What Ombra Mac does | Reason | Ombra core at 9e89bd8 |
|---|---|---|---|---|---|---|
| EX-161 | All traffic in the tunnel | both | official-same | IPv4 and IPv6 routes into the tunnel, MTU 1280, tunnel DNS for all names. | | Daemon; Has: `OsNetworkConfig` |
| EX-162 | Local network works by default | official | official-same | Printers, shares, AirPlay and AirDrop work while connected and while connecting. DNS (ports 53 and 853) to a local server is blocked. | E4. The DNS block prevents a leak; by default the official app also uses the tunnel DNS | Daemon |
| EX-163 | Internet traffic waits during a connect | official | official-same | Yes, for the full time that the VPN is wanted and not up. | | Daemon; Has: placeholder config |
| EX-164 | Leak lock in default mode | Ombra | ombra-extra | On while the user wants the VPN, when it works. It also stops programs that bind to Wi-Fi. The daemon tests it and repairs it. | E4 | Daemon |
| EX-165 | The lock does not work | Ombra | ombra-extra | Default mode: the VPN connects and works with routes only. A visible notice in the window, in the menu and on the icon. The daemon tries again. Strict mode: EX-148. A lock that stops the traffic of the daemon itself also counts as broken. | E4, E9 | Daemon |
| EX-166 | Connections from before the connect | Ombra | ombra-extra | Default mode: a detail of the lock line, not a warning. Strict mode: a visible hint "Restart these apps". | In default mode the feel of the official app comes first; the text stays true | Daemon (`oldFlows`) |
| EX-167 | Routes, device or DNS cannot be set | Ombra | ombra-extra | Device or routes: state "connecting" with `setupFailed`. DNS: state "connected" with the notice `dnsFailed`. A new try each 5 s. After Disconnect the Mac works without the VPN. The log names the step. | E9 | Daemon |
| EX-168 | Fault in the service | Ombra | ombra-extra | Recovery mode: `serviceFault`, "Try again", and Disconnect always works. | E9 (DESIGN §5.2.1) | Daemon |
| EX-169 | The app ends without "Quit and Disconnect" | official | official-same | The VPN stays on. A new start of the app shows the state. | | Daemon |
| EX-170 | Restart of the Mac | official | official-same | VPN off and lock open after a restart. Then only "connect at launch" connects. With EX-147 on: lock and tunnel at boot. | E4. DESIGN F5 and §6.2 kept the wish after each restart | Daemon (`wanted` with the boot ID) |
| EX-171 | The daemon ends in the same boot | both | ombra-extra | The lock stays, launchd starts the daemon again, the tunnel comes back in seconds. | Safer than the official app (UA-19), and not visible | Daemon |
| EX-172 | Log out of macOS, or change of the user | official | official-same | The VPN stays on for the Mac. The next user at the screen can see and stop it. | Not tested in both apps | Daemon |
| EX-173 | Sleep and wake | both | official-same | Nothing at sleep. At wake one probe, then "Reconnecting..." if the tunnel is dead. | | Has: `Manager::wake` |
| EX-174 | Another network | both | ombra-extra | Stealth and Speed move to the new network and stay "connected", with the same exit address. TCP/TLS reconnects. | OF-37 | Has: `Handover`; Daemon gives the interface |
| EX-175 | A short loss of the network | Ombra | ombra-extra | The tunnel stays for 5 s, then "connecting". | | Has: `NETWORK_GAP` |
| EX-176 | Networks with a sign-in page | official | official-adapted | After 10 s of connecting without an answer: a hint with "Disconnect to sign in". The user signs in and connects again. Strict mode: the same. | The lock also stops the sign-in window of macOS. O-12 decides about a better way | App (a timer on the state) |
| EX-177 | Another VPN app | official | official-adapted | At a connect: a refusal with `otherVpn` and "Open VPN Settings". While connected: a notice and EX-185. | macOS decides for VPN apps with the entitlement; a daemon cannot turn the other one off | Daemon (`monitor::other_vpn`) |
| EX-178 | WireGuard or Tailscale devices that are not the main VPN | official | official-adapted | Default mode: traffic into other tunnel devices passes. Their own packets go through the Ombra tunnel. Strict mode: blocked. | E4: "default-allowed" in `U/docs/traffic-enforcement.md`. DESIGN §6.13 blocks it | Daemon |
| EX-179 | Virtual machines, containers, Internet Sharing | official | official-adapted | The aim is the official behaviour: they work in default mode. Until O-14 has a result, the README says that they can lose the internet while the VPN is on. | The lock can stop them (DESIGN T23) | Daemon |
| EX-180 | API requests go outside the tunnel | both | official-same | Yes. The README and "Who sees what" say it. | | Has |
| EX-181 | Name of the client at the API | both | official-adapted | `Ombra-Mac/<version>`. | Own name | Has: argument of `Manager::new` |
| EX-182 | Packets with a wrong source address | official | official-same | The daemon drops them before the tunnel. | The Ombra core does not do it (UD-5) | Daemon (`utun::keep`) |
| EX-183 | Protection of the network process | official | official-adapted | Own sandbox profile and hardened runtime. | No App Sandbox for a daemon (DESIGN §9.3) | Daemon |

## 3.9 Notifications

| ID | Element | From | Verdict | What Ombra Mac does | Reason | Ombra core at 9e89bd8 |
|---|---|---|---|---|---|---|
| EX-184 | "Automatic connect failed" | official | official-same | "Could not connect automatically at launch." | | App |
| EX-185 | "Obscura VPN tunnel stopped" | official | official-adapted | "Another VPN app took over the connection." It opens the window. | The daemon sees it, macOS does not tell it | Daemon (`otherVpn`), App |
| EX-186 | "Error Creating Debug Bundle" | official | official-adapted | An error text in the window. | The action is in the window now | App |
| EX-187 | Permission for notifications | official | official-same | macOS asks at the first notification, not at the first start. | | App |
| EX-188 | No notification for connected, disconnected, reconnecting, expiry | official | official-same | None. | Quiet style | App |
| EX-189 | Permanent notification with the state | Ombra | dropped | None. The menu bar icon has this function. | E3: Android only | App |

## 3.10 Help, About, support

| ID | Element | From | Verdict | What Ombra Mac does | Reason | Ombra core at 9e89bd8 |
|---|---|---|---|---|---|---|
| EX-190 | "Having trouble?" | official | official-adapted | Help has: what to do when a connect fails, "Save Diagnostics…", the ways out of a locked Mac, and a link to the source page of Ombra for reports. | Ombra is not made by the vendor | App |
| EX-191 | Support address, Discord, Matrix, X of Obscura | official | dropped | None. A link to `obscura.com` for questions about the account. | E3: vendor support. The vendor does not support Ombra (OF-60) | App |
| EX-192 | "Create Debug Bundle" | both | official-adapted | "Save Diagnostics…": the log and the state of the daemon as one text file. The user selects the place. No account number, address or place in it. No network test. | Same need, less data | Daemon (`log`) |
| EX-193 | Debug bundle with network tests | both | later | None. | E3: Repo change. It also contacts apple.com and google.com, and the sandbox denies its folder | Repo: an output folder from the caller outside Android in `C/debug_bundle/mod.rs:141-149`, and `File::create_new` in `debug_bundle/zipper.rs` |
| EX-194 | About | both | official-adapted | Icon, name, version, "independent, not made by Obscura", source, licence, WireGuard trademark, terms, a link to `obscura.com`. | Own app | App |
| EX-195 | "Who sees what" | Ombra | ombra-extra | Three parties and what each one sees (OF-57), with "this Mac". | | App |
| EX-196 | "Open Source Licenses" | both | official-same | A list and the full texts, made for the macOS build. | | App |
| EX-197 | Speed test tips | Ombra | ombra-extra | The seven tips with Mac words. | | App |
| EX-198 | Donate, X, Nostr of the Ombra developer | Ombra | ombra-extra | Links that open in the browser. | | App |
| EX-199 | Donation card | Ombra | ombra-extra | Only in a window that the user opened: 7 days after the first start, then each 90 days, 365 days after "Donate". Never from the menu, never at a login start, no notification. | OF-61. The rule on promotions is about the vendor | App |
| EX-200 | "Apps" with QR codes | official | dropped | None. | E3: vendor promotion | App |
| EX-201 | Account creation under load | official | later | "Too many requests" can show when the check needs more than 10 s. "Try again" helps. | E3: Repo change | Repo: move `obscuravpn-api` to `f7578b5` (60 s), with the new error kinds in `C/errors.rs` and `C/manager_cmd.rs` (UD-6) |
| EX-202 | Language | both | official-same | English only. Spelling: British, as in Ombra. | Owner habit (OF-6) | App |

---

# Part A. User tasks, most frequent first

The order is an estimate. No usage data exists. "Steps today" are clicks in the official app v1.189, with the menu bar icon visible.

| # | Task | Steps in the official app today | What the UI must do |
|---|---|---|---|
| 1 | See if the VPN is on, and where | 0: the icon. City: 1 click (menu) | The same: state in the icon, place in one click |
| 2 | Turn the VPN on or off | 2: icon, switch row. Or 1 in the open window ("Quick Connect" or "Disconnect") | The same. The largest control |
| 3 | Have the VPN on after a login | 0 after setup. Setup: Settings, two switches in General | The two switches stay next to each other |
| 4 | Go to a pinned or the last location | 3: icon, "Connect via...", city. Or 2 in Connection: list, city | The same |
| 5 | Quick Connect to any place | 1 in the window. 3 in the menu | The same |
| 6 | Stop a connect that does not end | 2: icon, row ("Click to Cancel"). Or 1 in the window | The same, in each phase |
| 7 | Find out why there is no connection, and fix it | Open the window, read a message that goes away after 15 s, find the switch in Settings, open Experimental, change it, disconnect, connect: 6 or more | One error text with one button, in the window and in the menu |
| 8 | Get online in a network with a sign-in page | 0: the macOS window opens (from code, not tested) | A hint and one click to disconnect. Then connect |
| 9 | Change the address because a service blocks it | Not possible in the same city. Another city: 2 or 3 | 1 click (window) or 2 (menu) |
| 10 | Find a location | 3: Location, type, card | The same, plus a key for the search |
| 11 | Pin a location | 2: Location, pin button | The same |
| 12 | Check that the VPN works | 1: "Check my Connection" | The same, plus lock, latency and protocol |
| 13 | See the speed or the session time | Speed: 1 (menu). Session: 1 (Location) | The same |
| 14 | See the time left, and pay | 0 when it ends soon (badge). Else Account, "Manage Payments": 2, then the browser | The same, plus one Touch ID prompt |
| 15 | Use a device of the local network | 0: it works | The same |
| 16 | Block ads and trackers | 2 or more: Settings, check boxes | The same |
| 17 | Block the local network, or use strict mode | 3: Settings, Experimental, switch | A clear place, not "Experimental" |
| 18 | Select the entry relay, a country or one server | Not possible | A clear place that does not make task 4 longer |
| 19 | Log in at the first start | Three approvals, then type and "Log In" | One question, then the same |
| 20 | Create an account and pay | 5: create, copy, proceed, confirm, browser; then "Done" | The same steps |
| 21 | Copy the account number for another device | 2: Account, copy | The same, plus one Touch ID prompt |
| 22 | Get help or a file for a report | 2: icon, "Create Debug Bundle" | 2: Help, "Save Diagnostics…" |
| 23 | Stop all of Ombra | 2: icon, "Quit and Disconnect" | The same |
| 24 | Log out, delete the account | 2 or 3 in Account, one dialog | The same |

Rules for the design from this list:
- Tasks 1 to 6 must not need the main window.
- Tasks 7 to 9 are where Ombra is better or different. They need a visible place on Connection and in the menu.
- Tasks 17 and 18 must be easy to find, but they must not be in the way of tasks 1 to 6.

---

# Part B. What an official user will notice, most visible first

1. **Another look and name**: native macOS views, the moon icon, no character art, no "Apps" section.
2. **Setup**: one administrator password at the install, no system extension and no VPN request. No VPN entry in System Settings.
3. **Networks with a sign-in page**: the user must disconnect first. In the official app the macOS window probably works while the VPN connects (EX-176).
4. **Other VPN apps**: the user must turn them off by hand (EX-177).
5. **More choices**: entry relay, country, server, another server in the city, Speed mode, custom DNS, a local network switch.
6. **Error texts with a fix**, also in the menu, and an icon mark for problems.
7. **A second line for the leak lock.** It says "routing only" when the lock does not work.
8. **Touch ID** before the account number shows, and before the payment page. A copied number goes away after a minute.
9. **No update message.** Updates come from `brew upgrade`.
10. **Fewer interruptions**: a change of Wi-Fi keeps the connection and the exit address.
11. **A slower retry** when a network blocks the service for a longer time: up to 30 s between tries.
12. **Padding is on**: a little more upload traffic.
13. **A changed setting reconnects at once.** In the official app it waits for the next connect.
14. **Virtual machines and containers** can lose the internet while the VPN is on, until O-14 is solved.
15. **DNS to a local server** does not work while the VPN is on, also not on purpose with a tool such as `dig`.
16. **Not there**: the post-quantum switch, the debug bundle, the developer view, the vendor support links.

---

# Part C. Daemon commands and pushed fields

"Exists" means: in the M0 protocol (`daemon/src/protocol.rs:13-30`, `124-222`, `fixtures/ipc.json`). A message to the daemon keeps the limit of 4096 bytes. Each command answers `{"ok":true}` or `{"error":"<code>"}` if the table gives no other result.

## C.1 Values

```
ExitChoice   {} | {"country":"xx"} | {"country":"xx","city":"yyy"} | {"server":"<exit id>"}      {} = Quick Connect
EntryChoice  {} | {"country":"xx"} | {"country":"xx","city":"yyy"} | {"relay":"<relay id>"}      {} = Fastest
Server       {"id","country","city","name","server","provider","page","home","site","tier"}
             name = city name, server = name at the provider, page and home = https links, site = data centre
Relay        {"id","country","city","name","address","ports":[…]}
```

`server` in ExitChoice and `relay` in EntryChoice are new. The daemon refuses a choice that is not in its list (`unknownExit`).

## C.2 Commands

| Name | Arguments | Result | Used by | Status |
|---|---|---|---|---|
| `hello` | none | `{ok, version, state, exits, relays}` | start of the app | changed: `relays` is new |
| `connect` | `exit?: ExitChoice` | ok | EX-53, EX-54, EX-84, EX-62, EX-94, EX-78 | changed: with `exit` it works in each phase and changes the exit; without it the daemon uses the last used choice; the same target again means "try now". In default mode a broken lock is no error. In recovery mode: try again |
| `disconnect` | none | ok, `unlockFailed`, `saveFailed` | EX-56, EX-55, EX-51 | exists |
| `login` | `account: "<20 digits>"` | ok or an error | EX-100 | exists |
| `logout` | none | ok, `saveFailed` | EX-124, EX-112 | changed: works in each phase, disconnects first, resets the settings of EX-125, ends the new-account flow |
| `createAccount` | `referral: bool` | ok or an error | EX-106, EX-108 | new |
| `endNewAccount` | none | ok | EX-111 | new |
| `accountNumber` | none | `{"number":"<20 digits>"}`, `notLoggedIn` | EX-121, EX-109, EX-118, EX-120 | new. The number is only in this reply (E6). Never logged |
| `deleteAccount` | none | ok or an error | EX-126 | new. After success: the steps of `logout` |
| `set` | any subset of the settings in C.4 | ok, `invalidValue`, `lockFailed` (strict), `saveFailed` | all of 3.7, EX-96 | changed: more fields, and `exit` goes away (it is an argument of `connect`) |
| `pin` | `exit?: {country, city}`, `relay?: "<id>"`, `on: bool` | ok | EX-86, EX-97 | new |
| `refresh` | `what: "account" \| "lists"` | ok or an error, after the request ended | EX-116, EX-119, EX-90, EX-89 | changed: M0 always asks for both |
| `rotateKey` | none | ok | EX-150 | new |
| `traffic` | none | `{"connection":"<id>"\|null,"ms":n,"up":n,"down":n,"latencyMs":n\|null}` | EX-48, EX-37, EX-68, EX-69 | new. The app asks each second, only while it shows a value |
| `trial` | none | `{"available":bool}` | EX-107 | new. Only without a login |
| `log` | none | `{"text":"…"}`, 512 KiB at most | EX-192 | new |

There is no command for: the API address, the backup API host, raw core commands, the debug bundle of the core, the end of the process (EX-31, EX-153).

## C.3 Pushes and the state

Pushes: `{"state":…}` exists. `{"exits":[Server]}` is changed: one entry for each server, not for each city. `{"relays":[Relay]}` is new.

| Field of `state` | Type | Meaning | Status |
|---|---|---|---|
| `phase` | `off`, `connecting`, `connected` | | exists |
| `reconnecting` | bool | A working tunnel broke | new |
| `online` | bool | The Mac has a network | new |
| `lock` | `off`, `ok`, `broken` | Last self-test | exists |
| `oldFlows` | bool | EX-166 | exists |
| `problem` | code of 2.3 or null | The most important one | changed: 7 new codes, `lockFailed` only in strict mode |
| `target` | ExitChoice or null | The choice of the running connect or tunnel | new |
| `tunnel` | null or `{exit: Server, relay: Relay, transport, exitKey, ownKey}` | Only while connected | new. It replaces `exit` of M0 |
| `last` | ExitChoice | The last used choice that worked | new |
| `lastChosen` | ExitChoice or null | The last one that was not Quick Connect | new |
| `pins` | `[{country, city}]`, in the order of pinning | | new |
| `settings` | C.4 | | changed |
| `account` | C.5, or null in recovery mode | | changed |

"Changing location" and "disconnecting" need no field: the app knows its own command (DESIGN §8.2).

## C.4 `settings`

| Field | Type and default | Status |
|---|---|---|
| `entry` | EntryChoice, `{}` | new |
| `transport` | `"stealth"` (default), `"speed"`, `"tcpTls"` | changed: `speed` is new |
| `padding` | bool, true | new |
| `smallMtu` | bool, false | new |
| `speedMtu` | 1280 to 1420, 1280 | new |
| `lan` | bool, **true** | changed: the default of M0 is false |
| `strict` | bool, false | new |
| `killSwitch` | bool, false | new |
| `connectAtLaunch` | bool, false | new |
| `dns` | `{"mode":"obscura"\|"custom"\|"system","servers":["<ip>"],"block":{"ads","trackers","malware","adult","gambling","social"}}`; `obscura`, empty, all false | new |
| `sniHost` | host name or null, null | new |
| `keyAge` | 30, 1 or 0 days (0 = at each connect), 30 | new |
| `pinnedRelays` | `["<relay id>"]`, empty. Changed only by `pin` | new |
| `exit` | | goes away |

The daemon is the only owner of these values, also of `connectAtLaunch`: another program of the user can write the preferences of the app (MP-26).
The app stores only: theme, "the login question was asked", "the exit change was explained", the date of the donation card, and the window size.

## C.5 `account`

| Field | Type | Status |
|---|---|---|
| `loggedIn` | bool | exists |
| `newAccount` | bool: the creation flow is open | new |
| `checked` | Unix seconds or null: the last answer of the API | new |
| `active` | bool, true while nobody knows | exists |
| `plan` | `"notStarted"`, `"expired"`, `"paymentFailed"`, `"freeTrial"`, `"renewing"`, `"cancelled"`, `"subscriptionAfterTopUp"`, `"expires"`, `"active"` or null: the rules of `UI/common/accountPaymentState.ts:35-159` | new |
| `store` | `"apple"`, `"google"`, `"stripe"` or null: only for `paymentFailed` | new |
| `until` | Unix seconds or null: end of the time, end of the credit, or next payment | changed: `expires` of M0 |
| `renews` | bool | exists |
| `funding` | `"freeTrial"`, `"topUp"`, `"stripe"`, `"apple"`, `"google"` or null: for EX-115 | new |
| `extraMonths` | number, 0: credit after the renewal | new |
| `freeMonth` | bool: the referral text of SC-38 | new |
| `hasCredit`, `appleActive` | bool: the two warnings of EX-126 | new |

No account number and no part of it. The daemon reads no other field of the account data for the app.

---

# Part D. Open points that only a real install can settle

Each point has a behaviour at run time, so that the Mac stays usable and the text stays true (E9).

| ID | Question | Behaviour until it is proven | Test |
|---|---|---|---|
| O-1 | Does macOS 27 evaluate the anchor of the lock, also after a reload of `pf.conf`? | The self-test decides. No proof: `lock = broken`, routing only, a notice | P2, P3, T1, T2 |
| O-2 | Does the group rule let the traffic of the daemon pass? If not, the lock stops the VPN itself | A counter on the rule of the daemon. If blocked packets grow and this counter does not, the lock is `broken`. The daemon removes its rules and goes on with routes only. Strict mode: `lockFailed` | P2, T7 |
| O-3 | Do the tunnel device, its addresses and its routes work as designed, and do foreign routes win? | `setupFailed`, a new try each 5 s, Disconnect always works | P1, P4, T22 |
| O-4 | Does the DNS service of the daemon win over the DNS of Wi-Fi, and does the relay socket keep its route then? | `dnsFailed` when the published values are not there. The tunnel stays | P5, T6, T17 |
| O-5 | Does the sandbox profile permit all root steps? | Recovery mode, `serviceFault`, and the log names the step | P8 |
| O-6 | Does the package install, does launchd start the daemon, and does the code-hash pin accept only the app? | The view of EX-5 with the cause | P9, P10, T16 |
| O-7 | Is the VPN off after a restart by default, and on at boot with the kill switch? What leaves the Mac before the first password with FileVault? | Default as the official app. The README names the open time before the password | T3 |
| O-8 | Sleep, wake and a change of the network: does the tunnel come back in seconds, does the address stay? | "Reconnecting..." until it works. A new try at each wake and each new network | T7, T8 |
| O-9 | Do AirDrop, AirPlay, Handoff, printers, shares, iMessage and FaceTime work in default mode with the lock on? | If one does not work, correct the local rules. If that is not possible, the README names it | T9 |
| O-10 | What stops in strict mode, and is it reliable? | The label keeps "[Unstable]" until the test passes | T1, T4, T9 |
| O-11 | How long do connections from before the connect go on outside the tunnel? | The lock line says it. No word "protected" in that time | P7, T4 |
| O-12 | Sign-in networks: does the hint come in time, does the page open after Disconnect? Does the macOS window open if only the lock opens and the routes stay? | EX-176. If the last answer is yes: a button that opens the lock for 5 minutes in default mode, in place of Disconnect. This is a new command | T20 |
| O-13 | System DNS mode: does a DNS profile answer through the tunnel? What happens without a profile? Does a profile win over the tunnel DNS in the normal mode? Is there a reliable test for a profile? | EX-135: no plain DNS leaves the Mac while the lock is on, and the text names the effect | New test: with and without a profile, `scutil --dns`, port 53 at the router |
| O-14 | Other VPN apps, Tailscale, WireGuard devices, virtual machines, containers, Internet Sharing: what works in default mode? Can one `pf` rule name all other tunnel devices? | EX-177, EX-178, EX-179 | T21, T23 |
| O-15 | Speed mode has no test from macOS. Do network error messages end the tunnel (EX-140)? Does the core delete the API tunnel after Disconnect, a crash and a log out? | `udpBlocked` with "Switch to Stealth". The core deletes left-over tunnels at its next start | New test on two networks |
| O-16 | Does IPv6 work through the tunnel? | Without it, IPv6 does not leave the Mac outside the tunnel while the lock is on | T1, T6 |
| O-17 | Do Touch ID prompts, notifications and the login item work with a self-signed app, and do they stay after an upgrade? | No Touch ID prompt possible: ask with a normal dialog. No notifications: the window and the icon show the event. Login item: the switch shows the real state | T19b, T24, new test |
| O-18 | The real lists: case of country codes, number of servers, more than one provider, size of the message | Codes are opaque. The app does not depend on one provider | First login: look at the list |
| O-19 | Account: does creation work with the 10 s limit (EX-201)? How long after a payment does the account become active? Does the referral work? | "Try again". The 60 s reads of EX-119 | Owner only |
| O-20 | Log out of macOS and change of the user with the VPN on | The VPN stays, the next user can stop it | T16 |
| O-21 | iCloud Private Relay together with the lock | The README says to turn it off until the test is done | T4 |
| O-22 | Name lookups of the API while the lock is on: does the backup host work? | The built-in address of the first host. After `apiUnreachable`, one request after Disconnect (DESIGN §6.7) | T14 |
| O-23 | App behaviour on macOS 27: Dock icon on and off, menu bar icon turned off by the user, focus of the window, Command-Q, start as a login item | An open from Finder always shows the window with Disconnect | T24 |
| O-24 | Upgrade with the VPN on | The lock stays closed, the tunnel comes back. After a failed upgrade, a restart opens the Mac (default mode) | T15, T19 |

## Texts of DESIGN that this spec replaces

For the lead. E1 lets the new direction win; none of these makes a new hole against the official default.

| DESIGN | Old | New |
|---|---|---|
| F5, §6.2, D7 | The wish survives each restart | Only with the kill switch (EX-170, EX-147). In one boot it survives a crash |
| §5.7.4, §6.3 | A failed lock refuses a connect | Only in strict mode (EX-165) |
| D1, §5.9, §8.4 | Local network blocked by default | Open by default (EX-149) |
| F6, §7.4 | 7 commands, the number is write-only, `logout` only while off | 16 commands, `accountNumber` for the pinned app, `logout` in each phase |
| F11, §3 non-goals | Small scope, no padding switch | The scope of part 3 |
| §6.13 | A mesh VPN stops | It works in default mode (EX-178) |
| §8.2 | The app stores no preference | It stores the five values of C.4, none with an effect on security |
| §8.3 | Menu-only app, login item registered at a log in | Dock and menu bar app, one question (EX-11, EX-6) |
| §7.4, §8.4 | Headline "Protected" and "Not protected" | Official words, the lock is a second line (EX-58) |
| §9.3 | | Unchanged. The daemon needs no new right for this scope: random numbers, UDP and the log file are already permitted. O-5 proves it |
