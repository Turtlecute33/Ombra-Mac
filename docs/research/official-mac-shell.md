# Official Obscura Mac app v1.189: all that is outside the web UI (MS)

## Short answer

1. The app is a Dock app and a menu bar app. A closed window removes the Dock icon. The menu bar icon stays.
2. The tunnel runs in a system extension, not in the app. So the VPN stays on when the app ends, unless the user selects "Quit and Disconnect".
3. The status menu has: a switch row, "Connect via...", "Open Obscura Manager...", an account warning, "Live Usage", the debug bundle items, the version and "Quit and Disconnect".
4. Three notifications can occur. None tells "connected", "disconnected" or "account expires soon".
5. A connect has no total timeout. The core tries again until the user cancels.
6. Default mode: routing only. The local network is reachable. Auto-connect, on-demand and strict mode are off.

## Scope, method, short names

- `U` = the official client source at tag v1.189 (commit `5b695de`). All paths are below `U`.
- The installed app (v1.189) was read as static files only: `Info.plist`, entitlements, bundle layout, some strings. I did not start it and did not read its data, logs or keychain.
- The installed app gives source ID `456c591f`. This commit is not in the clone. The strings that I compared are the same as in the source.
- "Not tested" means: I read it in the code. I did not see it run.
- The screens of the main window after onboarding are web UI. They are in the scope of other notes. This file names them only where the shell depends on them.

| Short | File |
|---|---|
| CA | `apple/client/macOS/ClientApp.swift` |
| SU | `apple/client/startup.swift` |
| AS | `apple/client/app_state.swift` |
| CV | `apple/client/ContentView.swift` |
| SM | `apple/client/StatusItem/StatusMenu.swift` |
| TG | `apple/client/StatusItem/ObscuraToggle.swift` |
| BW | `apple/client/StatusItem/BandwidthStatus.swift` |
| AI | `apple/client/StatusItem/AccountStatusItem.swift` |
| NE | `apple/client/initNetworkExtension.swift` |
| TP | `apple/client/TunnelProvider.swift` |
| PT | `apple/Packet Tunnel Provider/PacketTunnelProvider.swift` |
| NS | `apple/Packet Tunnel Provider/NetworkSettings.swift` |
| WC | `apple/client/Webviews/WebviewsController.swift` |
| CMD | `apple/client/command.swift` |
| EN | `obscura-ui/src/translations/en.json` |
| core | `rustlib/src/` |

## 1. App lifecycle

### MS-1 App type: Dock and menu bar
- A normal app (`NSApplication` with `AppDelegate`, CA:12-37). The installed `Info.plist` has no `LSUIElement`.
- The status item is made at each start (CA:54).
- Activation policy `regular` when the window shows (CA:81-88). `accessory` when the window closes (CA:277-279) and at a login start (CA:48-51).
- Minimum system: macOS 13.0 (installed `Info.plist`). Universal binary (x86_64 and arm64).

### MS-2 Start sequence and second start
- `main()` ends the new process if more than one process with the same bundle ID runs (CA:21-37). No message.
- A normal second start from Finder or Spotlight does not make a second process. macOS calls "reopen" (MS-6).
- At start: set the notification delegate (CA:39-41), make the window, make the main menu, make the status item (CA:43-55).
- The startup flow starts at once, also when no window shows, because the status item uses `StartupModel.shared` (SM:157-160; SU:192-215).

### MS-3 Start as login item
- The app detects it from the Apple event (`keyAELaunchedAsLogInItem`, CA:44-47).
- No window, no Dock icon. The window is made with `defer: true` and is not shown (CA:48-52, 103, 127-129). The menu bar icon shows.
- If an onboarding step needs the user (for example a system extension update), no window opens by itself. Not tested.

### MS-4 Main window
| Property | Value | Source |
|---|---|---|
| Number of windows | one | CA:98-130 |
| Start content size | 800 x 600 | CA:99-100 |
| Minimum size | 715 x 525 (160 sidebar + 545 detail + 10) | CA:343-355; CV:84-85 |
| Style | titled, closable, miniaturizable, resizable, full-size content view | CA:101 |
| Toolbar style | unified | CA:107 |
| Window tabs | off | CA:108 |
| Size and position | saved with the autosave name `root-view`. Centered at the first start | CA:19, 115-121 |
| Released when closed | no | CA:123 |
| Title | "Obscura" on the login or new-account screen. Else the section name: "Connection", "Location", "Account", "Settings", "Help", "About", "Apps", "Developer" | CV:305-308 |
| Title during onboarding | the code sets none | SU:13-59 |

### MS-5 Window content
- Onboarding: `StartupView` (section 2). Ready: `ContentView` (CA:347-355).
- `NavigationSplitView`, style `prominentDetail`. Sidebar min 160, ideal 200. Detail min and ideal 545. Large sidebar rows. No animation when the sidebar shows or hides (CV:284-317).
- Sidebar, in this order (CV:29-48, 64-66): Connection (`network.badge.shield.half.filled`), Location (`mappin.and.ellipse`), Account (`person.circle`), Settings (`gear`), Help (`questionmark.circle`), About (`info.circle`), Apps (`iphone`). Icons are orange (CV:249-255).
- At each appearance of `ContentView`, the section is "Connection" (CV:239).
- Login or new-account flow: the sidebar is hidden (`detailOnly`) and the toolbar is hidden (CV:181-188, 208-221, 237).
- Account badge: see MS-58. Update dot: a green 8 pt circle on "About" (CV:199-201, 266-276).
- Hidden "Developer" section (`book.and.wrench`): Cmd-Shift-D cycles the view sets (CV:70-126).
- The detail area is one web view for all sections (CV:303-313; `apple/client/Webviews/ObscuraUIWebView.swift:5-49`).

### MS-6 Close and reopen
- Close (red button or Cmd-W or Cmd-Q): the window hides. The app gets policy `accessory`, so the Dock icon goes. The app and the VPN continue (CA:271-279). There is no `applicationShouldTerminateAfterLastWindowClosed`.
- Reopen (Finder, Spotlight, Dock): set `regular` and show the window (CA:281-308). macOS 13 and older need a work-around (CA:296-305).
- `showPrimaryWindow()` also makes the main menu again (fix for an empty menu bar after a display change, CA:71-87) and activates the app (CA:358-368).
- The window is not released, so its web view stays in memory (CA:123).

### MS-7 Main menu (top menu bar)
Source: CA:132-267.

| Menu | Items in order (key) |
|---|---|
| App | "About Obscura" (standard About panel); separator; "Check for Updates…"; separator; "Services"; separator; "Hide Obscura VPN" (Cmd-H); "Hide Others" (Opt-Cmd-H); "Show All"; separator; "Close Window" (**Cmd-Q**) |
| Edit | "Undo" (Cmd-Z); "Redo" (Shift-Cmd-Z); separator; "Cut"; "Copy"; "Paste"; "Delete"; "Select All"; separator |
| View | "Enter Full Screen" (Fn-F) |
| Window | "Close" (Cmd-W); "Close All" (Opt-Cmd-W, alternate); "Minimize" (Cmd-M); "Minimize All" (alternate); "Zoom"; "Zoom All" (alternate); separator; "Bring All to Front" |
| Help | no items of the app |

- There is **no "Quit" item** and no "Settings…" item. Cmd-Q in the app menu only closes the window (CA:153).
- "Check for Updates…" appears only after the startup flow is ready (CA:168-176, 256-263).
- Other keys, handled by the app or the web view: Cmd-Shift-D (MS-5), Cmd-J changes light and dark (`obscura-ui/src/App.tsx:41-44`).

### MS-8 Quit and the VPN
| Way | Effect on the app | Effect on the VPN | Source |
|---|---|---|---|
| Status menu "Quit and Disconnect" | ends | turns on-demand off, stops the tunnel, then ends the app (it does not wait for "disconnected") | SM:126-130, 309-314; AS:289-299 |
| Cmd-Q with the window in front | window hides | no change | CA:153 |
| Dock menu "Quit", log out, shut down | ends (no terminate handler in CA) | the app sends no stop. The tunnel belongs to the extension. Not tested | CA:12-337 |

### MS-9 Open at login
- Method: `SMAppService.mainApp.register()` and `unregister()` (`apple/client/LoginItem.swift:6-44`).
- The first run asks one time (MS-20).
- Settings > General has the switch "Launch Obscura VPN at login" (`obscura-ui/src/views/Settings.tsx:149-157`; EN `openAtLoginRegister`).
- The switch state is `SMAppService.mainApp.status == .enabled`. It is read at app start and after each register or unregister (`apple/client/OsStatus.swift:56-61`; `LoginItem.swift:9-12, 25-30`). A change in System Settings shows only after the next app start.
- Result messages (in-app): "Success" + "Obscura VPN will open at login" or "Obscura VPN will no longer open at login"; "Failed" + "Could not register Obscura VPN as login item. Please go to Login Items in System Settings to manually add Obscura VPN from the Applications directory" or "Could not remove Obscura VPN from opening at login. Please go to Login Items in System Settings to manually remove Obscura VPN" (`Settings.tsx:115-147`; EN `openAtLogin*`).

### MS-10 URL scheme `obscuravpn:`
- Registered in `apple/client/Info.plist:5-17`. Constants: `apple/client/Constants.swift:14-17`.
- The handler shows the window for each URL, also for an unknown path (WC:168-206).

| URL | Action |
|---|---|
| `obscuravpn:///open` | show the window |
| `obscuravpn:///account` | show "Account" |
| `obscuravpn:///location` | show "Location" |
| `obscuravpn:///payment-succeeded` | web event: read the account again and end the new-account flow (`App.tsx:297-307`) |
| `obscuravpn:///manage-subscription` | sets an iOS-only sheet flag. On macOS only the window shows |

- The handler exists only after `ContentView` appeared. Before that, the app drops the URL and logs a warning (CA:320-336; CV:238-245). Thus a URL that starts the app is probably lost. Not tested.
- Users: the status menu (MS-27, MS-26), the account item (MS-28), the web pages of the service, and the app itself when the account is expired (AS:110-119).
- Each app or web page on the Mac can open these URLs.

## 2. First run

### MS-11 Order of the steps
SU:196-215 and the web UI:
1. Start screen (MS-12).
2. System extension (MS-13 to MS-16).
3. VPN configuration (MS-17 to MS-19).
4. "Open at Login" question (MS-20).
5. "Ready to launch", then the web UI: splash, then log in or create account (MS-21).

The app asks for no notification permission here (see MS-36). The log in comes after all system approvals.

### MS-12 Start screen
App icon 64 x 64 and "Starting Obscura" (SU:15-18, 63-67). The screens "checks" have the icon, a spinner and one headline (SU:69-81).

### MS-13 System extension check
- Text "Checking Network Extension" (SU:20-21). The app reads the installed extensions (NE:35-49).
- It also asks: is a tunnel not "disconnected"? If it cannot read this, it assumes "connected" (SU:223-239).
- Decision (NE:83-116):

| Condition | Result |
|---|---|
| Enabled extension with the same build number | activate without a screen; macOS cancels it as "no change"; continue (NE:103-105, 156-158, 188-192) |
| Other build and a tunnel is connected | screen MS-15 |
| Other build, no tunnel | activate without a screen ("Enabling Network Extension") |
| No enabled extension | screen MS-14 |

### MS-14 Screen "Allow System Extension"
- Layout (`apple/client/macOS/InstallSystemExtensionView.swift:13-99`): left column (width 350) with a mascot image, the title, the text and one orange button (width 300). Right side: a demo video, 360 x 410, muted, in a loop (one for macOS 14, one for macOS 15+). A decoration image at the bottom. A help button (?) at the bottom right opens `https://support.apple.com/en-ca/120363`.
- Title: "Allow System Extension".
- Text: "Please allow Obscura VPN's network extension to be installed in System Settings to extend the networking features of your Mac." (SU:26-31).
- Before the request, button "Install Now". It sends the activation request (NE:51-64).
- While macOS waits for the approval (SU:30-31): the same screen, button "Open Login Items & Extensions Settings" (macOS 15+) or "Open Privacy & Security Settings" (older). URLs in `Constants.swift:11-12`.
- The screen goes on by itself when macOS reports "completed" (NE:171-173).

### MS-15 Screen "System Extension Update Required"
- Symbol `puzzlepiece.extension.fill`. Title "System Extension Update Required". Text "An updated version of Obscura VPN's network extension is required." Button "Disconnect and Update" (SU:28-29; `UpdateSystemExtensionView.swift:10-33`).
- The button activates the new extension (the old tunnel stops).

### MS-16 Other extension states
| State | Screen text | Source |
|---|---|---|
| enabling | "Enabling Network Extension" + spinner | SU:22-23 |
| needs restart | "Reboot Required" (text only, no button) | SU:24-25 |
| failed | screen MS-14 with the text "Could not start the network extension. <error>. Please restart your Mac or contact support for help." and the settings button | SU:32-33; NE:182-204 |

### MS-17 VPN configuration
- "Checking Tunnel Provider" (SU:35-36).
- The app removes all extra VPN configurations of this app. It keeps the first (TP:36-47).
- If no configuration exists, it shows a primer. Else it continues without a question (TP:48-54).
- Screen "Allow VPN Configuration" (SU:116-166): blue symbol, title "Allow VPN Configuration", italic text, orange button.

| Phase | Text | Button | Symbol |
|---|---|---|---|
| primer | "This configuration is required for Obscura VPN to anonymize your network traffic." | "Allow VPN Configuration" | `network.badge.shield.half.filled` |
| macOS asks | "For Obscura VPN to add itself as a VPN to your system, please click "Allow" in the request for permission. If you are currently connected to a VPN, this will disconnect it." | "Allow VPN Configuration", disabled | `network` + badge `ellipsis.circle.fill` |
| denied | "Permission was denied. Click below to request permission again." | "Retry VPN Configuration" | `network` + red `xmark.circle.fill` |

- "Denied" is the error `configurationReadWriteFailed` (TP:92-103). Other error domains leave the screen as it is.
- With a configuration present, the text is "Configuring Tunnel Provider" (SU:43-44).
- The saved configuration: on-demand rule "connect", server address `obscura.net`, `includeAllNetworks` = old value or off (TP:79-85).

### MS-18 Screen "Enable Obscura VPN"
- Shows when the configuration is disabled, for example by another VPN app (TP:105-110).
- Title "Enable Obscura VPN". Text "Obscura VPN was disabled by another VPN. Click below to enable it. If you are currently connected to a VPN, this will disconnect it." Button "Continue" (SU:45-46, 83-114).

### MS-19 Communication test
- "Testing Tunnel Provider communication" (SU:47-48). Up to 3 rounds: status request (10 s, 3 attempts), then a forced start of the extension with the option `dontStartTunnel` (TP:136-166).
- Failure: app icon, red symbol, "Problem initializing Tunnel Provider", "Please try restarting your device or contact support for help." (SU:168-181). No retry button.
- From the code values, the failure can need more than 1 minute. Not tested.

### MS-20 Question "Open at Login"
- Shows one time, when the user default `LoginItemRegistered` is not set (SU:267-279).
- Symbol `desktopcomputer.and.arrow.down`, title "Open at Login", text "Do you want Obscura VPN to open automatically when you log in?", buttons "Yes" (orange) and "No" (dark gray) (`RegisterLoginItemView.swift:8-40`).
- The flag is set after each answer, also after a failed registration. No error shows.

### MS-21 Web UI start, log in, new account
- "Ready to launch" (SU:55-57), then `ContentView`.
- Splash: app icon, wordmark, "Loading initial app status" and a loader. After 5 s it also offers the debug bundle (`views/SplashScreen.tsx:18-39`).
- Log in (`views/LogInView.tsx:121-152`): title "Obscura VPN"; "By creating an account, you agree to our Terms of Service and Privacy Policy"; button "Start Trial" (if a free trial is available) or "Create an Account"; field "Obscura Account Number" with placeholder "XXXX - XXXX - XXXX - XXXX - XXXX"; button "Log In"; a debug bundle link.
- Field errors: "Mistyped Account Number", "Account Number is too long (should be 20)", "Account Number is too short (should be 20)" (EN `accountIdError-*`). Failed log in: "Error Logging In" + the error text. After 65 s: "Error" + "Failed to login; Reason is unknown" (`LogInView.tsx:55-95`).
- New account (`LogInView.tsx:97-115, 164-283`): the app makes a number on the Mac and logs in with it; an animation shows the number; button "Copy Account Number" (then "Copied Account Number"); text "Please write down your account number or store it in an encrypted vault"; button "Proceed to Payment" is disabled until the copy; dialog "Please confirm that you have stored your account number somewhere secure" + "Continue to payment" (opens `https://obscura.com/pay#account_id=...` in the browser); then "Payment" and "Done". Link "Want to use an existing account instead? Go back".

### MS-22 Later starts
The same flow runs at each start. With all approvals present, the user sees only short "checking" screens. An app update can show MS-15.

## 3. Status menu

### MS-23 Items in order
Source: SM:51-149. The menu is an `NSMenu` on the status item. A click on the icon opens it.

| # | Item (exact title) | Icon | State | Enabled and visible | Action |
|---|---|---|---|---|---|
| 1 | Switch row: "Obscura VPN" + status line | none | switch | disabled only while disconnecting | MS-25 |
| 2 | "Connect via..." | custom symbol `custom.globe.badge.gearshape.fill` | none | always | submenu (MS-26) |
| 3 | separator | | | | |
| 4 | "Open Obscura Manager..." (Cmd-O) | app icon 16 x 16 | none | always | MS-27 |
| 5 | separator | | | hidden with item 6 | |
| 6 | account row | `exclamationmark.arrow.circlepath` | none | hidden unless the account expires soon (MS-28) | opens Account |
| 7 | separator | | | | |
| 8 | section header "Live Usage" | | | header (macOS 14+) | none |
| 9 | upload and download rows | `arrow.up`, `arrow.down` | | view only | none (MS-29) |
| 10 | separator | | | | |
| 11 | "Create Debug Bundle" or "Creating Debug Bundle (takes a few minutes)" | none | | disabled while a bundle is made | MS-30 |
| 12 | "View Latest Debug Bundle" | none | | hidden until a bundle exists | MS-30 |
| 13 | the version, for example "v1.189" | none | | disabled | none |
| 14 | "Quit and Disconnect" (Cmd-Q) | none | | always | MS-31 |

- Title of the menu items with views is not visible. Item 1 has the hidden title "Toggle VPN" (SM:53-60).
- The keys work only while the menu is open.
- There is **no update item** and no "Settings" item in this menu.
- The menu has the same items before the log in and during onboarding.

### MS-24 Status line of the switch row
First line: "Obscura VPN" (TG:147-152). Second line (TG:62-88, 126-155):

| State | Normal text | Text on pointer hover (italic) |
|---|---|---|
| connected | "Connected to <city>" or "Connected" | same |
| connecting | "Connecting..." | "Click to Cancel" |
| reconnecting | "Reconnecting..." | "Click to Cancel" |
| disconnecting | "Disconnecting..." (both lines dimmed) | same |
| not connected | "Not Connected" | the connect hint |

Connect hint from the last exit choice (TG:43-60):

| Last choice | Hint |
|---|---|
| Quick Connect or none | "Connect via Quick Connect" |
| city | "Connect to <city>, <CC>" (the city code alone if the name is not known) |
| country | "Connect to <CC>" |
| one exit | the exit ID as it is |

The "not connected" text has tab characters at its end to keep the menu width (TG:85-86).

### MS-25 Switch behaviour
- The switch is ON only when connected. It is OFF while connecting and reconnecting (TG:196-207).
- A click on the switch or on any part of the row does the same (TG:140-145, 166-174).
- connected, connecting, reconnecting: disconnect. The line shows "Disconnecting..." at once. The app stops the status sync for 2 s (TG:90-105).
- not connected: the line shows "Connecting..." at once, then connect to the last choice (Quick Connect if none) (TG:106-122).
- A connect error from this row only goes to the log. The line goes back to "Not Connected" (TG:114-119). No dialog, no notification.
- The row reads the status each 0.5 s (TG:28, 178-210). "Disconnecting" comes from the macOS VPN status. All other states come from the core status.
- Orange switch tint (TG:161-163). The row has a highlight when the pointer is on it (`StatusItem/MenuItemView.swift:14-94`).

### MS-26 Submenu "Connect via..."
Source: SM:100-117, 364-485. All entries have indent 1 (except "More Locations…").

1. "Quick Connect". Check mark when the last choice is Quick Connect.
2. Header "Pinned Locations".
3. One item "<City>, <CC>" for each pinned location, in the stored order. Check mark on the last choice. A pinned city that is not in the exit list is not shown (SM:392-400). No pinned location: an italic 10 pt line "Pinned locations will appear here".
4. If the last choice is a city that is not pinned: header "Current Selection" and that city with a check mark (SM:434-459).
5. Separator, "More Locations…" with the app icon. It opens `obscuravpn:///location`.

- Before the data is there: "Quick Connect", "Loading Locations...", separator, "More Locations…".
- A click on a location connects, or changes the location when connected (SM:281-295; MS-48). Errors only go to the log.
- A last choice "country" or "one exit" has no check mark.
- There is no pin, search or latency in this menu.

### MS-27 "Open Obscura Manager..."
Opens `obscuravpn:///open` (SM:297-303), so the window shows and gets focus. Before `ContentView` exists (during onboarding), nothing happens (MS-10).

### MS-28 Account row
- Visible only when the account expires in 10 days or less, or is expired; never in the new-account flow (SM:524-529; `apple/shared/Account.swift:37-57`).
- An account with auto-renew that is active never shows it.
- First line "Fund your account...". Second line: "Account expires soon" + on the right "in N days", "in 1 day" or "in < 1 day"; or red "Account is expired" (AI:6-57).
- Click: `obscuravpn:///account` (AI:54-56).

### MS-29 "Live Usage"
- Two rows: "Upload" then "Download", each with an arrow, a name and a monospaced value (BW:9-43). Always shown, also when not connected (then 0).
- Update: each 1 s while connected, from the counters of the core: bytes difference / connected time difference (SM:228-273). After a new connection, the first second shows 0.
- Format (BW:47-96), decimal units:

| Rate | Unit text | Intensity |
|---|---|---|
| below 100 B/s | " B/s" (a space is part of the unit) | 0 |
| 100 B/s and more | "KB/s" (divide by 1000) | 0 below 10 kB/s, 1 from 10 kB/s |
| 1 MB/s and more | "MB/s" | 1; 2 above 20; 3 above 100; 4 from 200 |
| 1 GB/s, 1 TB/s and more | "GB/s", "TB/s" | 4 |

- The number: from 100 up, a whole number; below 100, one decimal. It is padded on the left to 4 characters with the figure space U+2007. Text: "<number> <unit>".
- The intensity only controls the icon arrows (MS-34). The menu shows bytes, not bits. It shows no totals and no latency.

### MS-30 Debug bundle items
- "Create Debug Bundle": the title changes to "Creating Debug Bundle (takes a few minutes)" and the item is disabled (SM:322-362). The result is a zip "Obscura Debug Bundle <UTC date>.zip" in a temporary folder. Finder opens with the file selected (`DebugBundle.swift:747-785, 806-832`).
- "View Latest Debug Bundle": shows the file in Finder (SM:316-320).
- Failure: notification MS-39.
- The same function is in the web UI (splash, login, Help; About only on phones). On macOS the app has no mail or share command for the file (CMD:112-114). Content: MS-67.

### MS-31 Version and "Quit and Disconnect"
The version item is only text (SM:145). "Quit and Disconnect": MS-8.

### MS-32 Updates
Not in the status menu. See MS-66.

### MS-33 Refresh schedule of the status menu
| Data | When | Source |
|---|---|---|
| exit list refresh | at start, then each 3660 s (tolerance 60 s); only if older than 1 h | SM:487-499, 538-545 |
| city names | long poll on the exit list version | SM:171-181 |
| pinned and last choice | at each status change | SM:157-162 |
| account row | expired: each 30 s; expires soon: each 60 s; else sleep until 10 days before the end; no account: each 30 s | SM:183-218 |
| account from the API | no end date or end date in the past and data older than 5 min; or expires soon and older than 12 h | SM:501-523 |
| traffic | each 1 s (request only when connected) | SM:228-273 |

## 4. Menu bar icon

### MS-34 Icon states
- A template image, 22 x 22 (macOS colors it for the menu bar). Shape: a face of the mascot with two "ears" (`apple/client/Assets.xcassets/MenuBar*`). Variable item width, height 24, padding 4 (SM:47-49, 151-155, 571-615).

| State | Image | What it looks like |
|---|---|---|
| not connected, or no status | `MenuBarDisconnected` | body at 35 % opacity, two X eyes and a flat mouth at full opacity |
| connecting and reconnecting | `MenuBarConnecting-1`, `-2`, `-3` | solid body with 3 horizontal slots; one slot is clear and moves from bottom to top |
| disconnecting | the same 3 frames in reverse order | |
| connected, idle | `MenuBarConnected` | solid body with an up arrow (left) and a down arrow (right) cut out; both arrows filled at 57 % |
| connected, upload | `MenuBarConnectedUp` | up arrow fully clear, down arrow at 57 % |
| connected, download | `MenuBarConnectedDown` | down arrow fully clear, up arrow at 57 % |
| connected, both | `MenuBarConnectedUpDown` | both arrows fully clear |

- In all connected states, a green square 4 x 4 pt, color RGB 84, 214, 97, is at the bottom right, in a notch of the body (SM:603-608). It is not part of the template.
- "Upload" and "download" mean intensity above 0 (10 kB/s or more) (SM:589-596).
- No icon for error, offline, update or account expiry.

### MS-35 Icon timing
One timer of 0.5 s sets the image (SM:565, 577-601). Thus each change shows after 0.5 s at most. The animation shows one frame for each 0.5 s. The timer always runs.

## 5. Notifications

### MS-36 Permission and presentation
- Permission request (alert, badge, sound): at the first notification, and at each connect when the on-demand switch is on (`Notifications.swift:6-42`; AS:224-228). A refusal gives no message.
- Shown as banner also when the app is in front (CA:310-318; the sound is then not requested).
- No click handler and no action buttons (no `didReceive` in CA). Each type has one fixed ID, so a new one replaces the old one (`apple/shared/NotificationIds.swift`).

### MS-37 to MS-39 The notifications
| ID | Title | Body | Trigger | Sound | Source |
|---|---|---|---|---|---|
| MS-37 | "Automatic connect failed" | "Could not connect automatically at launch." | the auto-connect call returns an error (MS-50) | critical default | AS:81-92 |
| MS-38 | "Obscura VPN tunnel stopped" | "Tunnel was disabled by another VPN app." | the system stops the tunnel with reason `providerDisabled`, `superceded` or `configurationDisabled`; 1 s delay; sent by the extension. Not tested | none set | PT:147-167 |
| MS-39 | "Error Creating Debug Bundle" | the error description | the bundle from the status menu fails | default | SM:327-339 |

### MS-40 What does not exist
- `notifyConnectError` ("Tunnel failed to connect"; "Your account has expired." or "An error occurred while connecting to the tunnel.") has no caller (`Notifications.swift:44-55`).
- No notification for: connected, disconnected, reconnecting, account expiry, update, quit.

### MS-41 In-app messages that stand in for notifications
They show only in the window:

| Title | Text | Time | Source |
|---|---|---|---|
| "Error Connecting" | the `vpnError-` text of the thrown error | until closed | `App.tsx:84-97` |
| "Error" | the `vpnError-` text of the status error | 15 s | `App.tsx:127-140, 167-175` |
| "Error Fetching Status" | the error | until closed | `App.tsx:195-200` |

## 6. Connect behaviour

### MS-42 Connect path
All sources (switch, submenu, window button, auto-connect) use `enableTunnel` (AS:223-287):
1. If the on-demand switch is on, ask for notification permission.
2. Do up to 2 attempts:
   - Read the configuration.
   - If macOS reports no internet: error `deviceOffline`.
   - If the tunnel is active or on-demand is on: send the new exit choice to the running extension. Done.
   - Else: start the tunnel with the exit choice. Then set on-demand = the on-demand switch, set "enabled" = true, save.
3. After 2 failed saves (1 s apart): error `other`.

The extension starts the core with the choice. On macOS 15+ it reports "connecting" to macOS until the core is connected. On macOS 14 it reports started at once (PT:106-145). A start error of the tunnel is only logged by the app (AS:262-267). The app never reads the last disconnect error (the function at AS:381-403 has no caller).

### MS-43 Status words
| Core status (`core/manager.rs:117-153`) | Status menu | Window title text (web) |
|---|---|---|
| disconnected | "Not Connected" | "Not connected to Obscura" (offline: "Disconnected") |
| connecting, `reconnecting` = false | "Connecting..." | "Connecting to <city>" or "Connecting to Obscura" |
| connecting, `reconnecting` = true | "Reconnecting..." | "Reconnecting to Obscura" |
| connected | "Connected to <city>" | "Connected to Obscura" |
| macOS status disconnecting | "Disconnecting..." | "Disconnecting" |

- `reconnecting` is true only when a working tunnel failed (`manager.rs:151`; `tunnel_state.rs:331-343`). A change of network or of location shows "Connecting" (`tunnel_state.rs:204-228`).
- Window texts: `views/ConnectionView.tsx:87-115`; EN `connectedToObscura`, `connectingTo`, `reconnectingObscura`, `notConnected`.

### MS-44 Offline
- "Internet available" is the state of `NWPathMonitor` in the app (`OsStatus.swift:62-70`).
- Connect while offline: refused with `deviceOffline` = "Device is offline" (AS:243-246; `apple/shared/StringError.swift:17`).
- The window disables "Quick Connect" while offline and shows "Disconnected" + "Connect to the internet to enable Obscura" (`ConnectionView.tsx:103, 112, 174`; EN `connectToInternet`). The status menu switch stays enabled.
- Network lost while connected: the core sets `noInternet` and waits for an interface (`tunnel_state.rs:365-379`). The tunnel routes stay.

### MS-45 Errors and their texts
Errors of the app (thrown by the connect call):

| Code | Text (EN `vpnError-*`) |
|---|---|
| `deviceOffline` | "Device is offline" |
| `other` | "An unknown error occurred, please send us a debug bundle which can be created from the status menu or the Help tab" (`vpnError-other_macosx`) |

Errors of the core status (`core/errors.rs:23-107`):

| Code | Cause | Text |
|---|---|---|
| `accountExpired` | API | "Your account has expired" |
| `apiError` | other API error | "API request failed. Please make sure you are connected to the internet and no other VPN or firewall is running." |
| `apiRateLimitExceeded` | rate limit, proof of work | "API rate-limit exceeded. Please try again later." |
| `apiUnreachable` | request failed | "Unable to connect to the Obscura API. You may be offline or something is interfering with your connection." |
| `invalidAccountId` | API | "Account Number invalid (checksum failed)" |
| `noInternet` | no network interface | "Not connected to the internet" |
| `noLongerSupported` | API | "This client is too old, please update to the latest version to connect" |
| `noRelay` | no relay answered | "Unable to connect to relay servers. You may be offline or something is interfering with your connection." |
| `noSlotsLeft` | tunnel limit | "You cannot have more than five active devices. Disconnect a device or delete a WireGuard config in your user portal" |
| `notLoggedIn` | no account | "Not logged in. Please log in to connect." |
| `other` | all else (also a failed network setup) | as above |

- The errors show only in the window (MS-41). The status menu shows "Connecting..." while the core tries again.
- `accountExpired` also opens the Account section (AS:110-119).

### MS-46 Retry and time limits
| Item | Value | Source |
|---|---|---|
| total connect limit | none. The user must cancel | `core/tunnel_state.rs:183-381` |
| time between attempts | 1 s minimum | `tunnel_state.rs:176-188` |
| relay race | 30 s; after each new best relay, the limit is 3 x the time to find it (max 5 s); stops at 5 relays | `core/client_state.rs:571-613` |
| QUIC, TCP, TLS, relay control steps | 30 s each | `core/quicwg.rs:57, 661-707` |
| first WireGuard handshake | 100 ms, 25 sends | `core/quicwg.rs:50-51` |
| dead tunnel | probe each 1 s (busy) or 55 s (idle); dead after more than 4 lost, more than 1 after wake | `core/liveness.rs:10-13` |
| app to extension | 10 attempts x 10 s, 1 s apart | TP:273-344 |
| keep-alive ping | each 30 s, 5 s limit; after a failure 5 s | AS:130-149, 307-309 |
| log in | 65 s in the window | `LogInView.tsx:63-70` |

### MS-47 Cancel and disconnect
- Cancel = disconnect: status menu row (MS-25); window button "Cancel Connecting" (`ConnectionView.tsx:164-166`).
- Disconnect: on-demand off, save, stop the tunnel (AS:289-299). The extension sets the core inactive, waits for "disconnected" and ends its process (PT:177-199).
- Log out in the window disconnects first (`views/AccountView.tsx:43-55`). Text: "You are currently connected to Obscura VPN. Logging out will disconnect you and reset preferences." (EN `logOutPrompt_connected`).

### MS-48 Change of location while connected
- The app sends the new choice to the running extension (AS:249-258). No stop of the tunnel.
- The status goes to connecting. macOS shows "reasserting" (macOS 15+, PT:291-305).
- The extension sets a placeholder network config with the same routes until the new tunnel works, so traffic is blocked (`core/tunnel_state.rs:248-268`).
- The same location as before changes nothing.

### MS-49 Quick Connect and the remembered choice
- Quick Connect = any exit. The core ranks: preferred exit of the relay, same city, same country, tier, random (`core/exit_selection.rs:52-95`).
- The core saves the last choice at each successful connect (`client_state.rs:422-428`). Switch, auto-connect and check marks use it.

## 7. Lifecycle events and protection settings

### MS-50 Auto-connect
- Setting: Settings > General, switch "Automatically connect at launch". Text: "If you last chose "Quick Connect", Obscura will "Quick Connect" at next launch. If you last chose a specific location, Obscura will connect to that location at next launch." (EN `autoConnectStartup*`; `Settings.tsx:157-160`). Default off.
- It runs in the app, once, after the startup flow (AS:54-101). Not in the extension.
- Steps: wait for internet; wait 0.2 s (plus 2 s in strict mode); stop if it was turned off or the tunnel is already on; connect to the last choice; wait 1 s for "connecting"; else do it again, without limit.
- An error of the connect call ends it with notification MS-37.

### MS-51 "On demand kill switch"
- Settings > Experimental (Apple only). Label "On demand kill switch". Text: "A kill switch automatically blocks all internet traffic if the VPN connection drops unexpectedly, preventing data leaks and ensuring your IP address remains hidden until the connection is restored." (EN `featureFlag-killSwitch-*`; `Settings.tsx:215-225`). Default off.
- Technically: `isOnDemandEnabled` with one rule "connect for all traffic" (TP:79; AS:270-278). It is not a firewall (UA-18).
- A change applies at the next full start of the tunnel, not during a session (AS:249-258 returns early).
- "Disconnect" in the app turns on-demand off first (AS:289-297).
- On macOS the extension does not turn on-demand off when the user stops the VPN in System Settings (PT:169-175). Thus macOS can start it again. Not tested.

### MS-52 "Strict Leak Prevention"
- Settings > Experimental. Label "[Unstable] Enable Strict Leak Prevention". Text "Protects against routing table attacks from your local network". Warnings: "Enabling this feature also disables LAN access"; "Keep this feature turned off for a reliable connection. You may encounter (re)connection issues on macOS and iOS when this is turned on." While on and connected the switch is disabled: "You must disconnect from Obscura VPN to disable this option" (EN `strictLeakPrevention*`; `Settings.tsx:282-313`). Default off.
- Sets `includeAllNetworks` in the VPN configuration (AS:191-221). A change outside the app updates the switch (`OsStatus.swift:72-95`).
- Turn on while connected is possible; the extension applies the network settings again (PT:336-379).

### MS-53 Network behaviour that the user can notice (default mode)
| Item | Behaviour | Source |
|---|---|---|
| routes | IPv4 and IPv6 default routes into the tunnel; no excluded routes | NS:10-32 |
| local network | reachable (more specific LAN routes stay). There is no LAN switch on macOS | UA-4; `Settings.tsx:196-201` |
| sockets bound to a device | can go outside the tunnel | `docs/traffic-enforcement.md:29` |
| IPv4 / IPv6 address | /32; prefix not longer than /125 | NS:10-30 |
| MTU | 1280 | `core/quicwg.rs:65` |
| DNS "Use Obscura DNS" (default) | tunnel DNS for all names | NS:42-44 |
| DNS "Use installed custom system DNS profile" | tunnel DNS matches only `invalid.obscura.net`; failover allowed (macOS 26+), so the system profile answers | NS:34-41 |
| block lists (ads, trackers, malware, adult, gambling, social media) | all off by default; only for Mullvad exits | `core/network_config.rs:84-135` |
| switching | each reconnect applies a placeholder config, then the real one | `core/tunnel_state.rs:248-325` |

### MS-54 Quit while connected
See MS-8. Only "Quit and Disconnect" stops the VPN. The extension continues without the app; menu, notifications of the app and auto-connect are then not there.

### MS-55 Restart of the Mac and log out
- The core starts inactive on Apple (`core/client_state.rs:96-99`; `apple/ffi.rs:92-101`). Thus the tunnel does not come back by itself.
- With "open at login" and "connect at launch": the app starts without a window and connects (MS-3, MS-50).
- With the on-demand switch on at shutdown: macOS can start the tunnel. The extension uses the last choice (PT:114-135). Before log in: not tested (UA-18).

### MS-56 Sleep and wake
- The configuration does not set `disconnectOnSleep` (default off). The extension only logs "sleep" (PT:213-216).
- At wake the core sends a probe at once and allows 1 lost probe, then reconnects (PT:218-222; `core/liveness.rs:96-110`). The user sees "Reconnecting..." if the tunnel is dead.
- The app has no sleep or wake handler.

### MS-57 Network change
- The extension sends the first available interface to the core (PT:55-72).
- A new interface makes a new connection. Menu: "Connecting...", icon animation. Traffic is blocked by the placeholder config until connected.
- No network: MS-44. The tunnel stays and tries again when a network is there.

### MS-58 Account expiry
- "Expires soon" = 10 days or less, only without auto-renew, or inactive (`apple/shared/Account.swift:37-57`).
- Sidebar badge on "Account" (CV:128-150, 255-265; updated each 5 s):

| Days left | Badge | Color |
|---|---|---|
| 4 to 10 | "expires soon" | yellow |
| 2 to 3 | "exp. in 2d" / "exp. in 3d" | red |
| 1 | "exp. in 1d" | red |
| 0 and active | "exp. today" | red |
| 0 and not active | "expired" | red |

- Status menu row: MS-28.
- A connect with an expired account: error `accountExpired`, the Account section opens (AS:110-119), the core tries again until cancel.
- No system notification. No disconnect by the app at the expiry time.
- The window polls the account each 12 h (60 s in sign-up, 3 s during payment) (`App.tsx:309-319`).

### MS-59 Another VPN app
- It disables this configuration. The tunnel stops. Notification MS-38.
- At the next app start: screen MS-18.
- At a connect while the app runs: the app sets "enabled" again (AS:273-277). The first try can do nothing, because it starts the tunnel before it enables it (AS:260-279). Not tested.

### MS-60 Failure of the extension
- The extension ends its own process after stop (`exit(0)`, work-around for macOS faults, PT:91-104, 194-199). macOS starts a new one when needed.
- If it ends while connected, macOS removes the tunnel settings; traffic goes direct unless strict mode is on (UA-19, not tested).

## 8. What macOS itself shows because of NetworkExtension

### MS-61 System surfaces
| Surface | What the user gets | Source |
|---|---|---|
| system extension approval | a macOS prompt, then a switch for "Obscura Network Extension" in System Settings (Login Items & Extensions on 15+, Privacy & Security before) | installed extension `Info.plist` `CFBundleDisplayName`; `Constants.swift:11-12`; MS-14 |
| VPN permission | a macOS request with "Allow" | SU:39-40; MS-17 |
| VPN settings pane | an entry of the app with server address `obscura.net`; the user can stop, start or delete it. The code sets no name (`localizedDescription`); the name is the macOS default | TP:79-85 |
| delete of the entry | the next app start shows MS-17 again | TP:48-54 |
| other VPN apps | macOS keeps one active; the other one is disabled | MS-59 |
| update with a tunnel on | screen MS-15 | NE:106-108 |
| login item | the app in Login Items | MS-9 |
| notifications | one permission request | MS-36 |

The exact texts of the macOS prompts are not in the source. I did not inspect them.

## 9. Appearance

### MS-62 Theme
- Settings > "Appearance": "Light", "Dark", "System" (`Settings.tsx:251-279, 417-421`). Cmd-J toggles light and dark.
- Stored in the user default `SelectedAppearance` (`dark`, `light`, `auto`); default `auto` (`Style/Appearance.swift:7-17`).
- Applied to the main window only (`Appearance.swift:30-45`; CA:61-64; CMD:54-65). The menu bar and the status menu follow the system.

### MS-63 Colors
| Use | Color | Source |
|---|---|---|
| brand orange "ObscuraOrange" | sRGB 255, 96, 37 (`#FF6025`); the dark variant entry has no value | `Assets.xcassets/ObscuraOrange.colorset` |
| used for | sidebar icons, menu switch, primary buttons (white text, radius 8, scale 0.97 on press; gray when disabled) | CV:254; TG:163; `Style/NoFadeButtonStyle.swift:3-15` |
| accent color | the asset has no value (system accent) | `Assets.xcassets/AccentColor.colorset` |
| onboarding symbols | blue; denied badge red | SU:92, 129-141 |
| expiry badge | yellow, red | CV:146-149 |
| update dot / activity square | green / RGB 84, 214, 97 | CV:270-272; SM:607 |

### MS-64 Window chrome and type
- Standard title bar with unified toolbar and the sidebar toggle of `NavigationSplitView`. System fonts.
- macOS 26+: the web view goes under the sidebar (`ignoresSafeArea`); the app gives the sidebar width to the page as a CSS inset (CV:223-227, 292-313; WC:77-101).

### MS-65 Status menu look
- Switch row: two lines, padding 5/14/5/12 (TG:147-169).
- Bandwidth rows: rounded boxes (radius 5) with a light fill and a shadow (BW:24-28).
- Each custom row has a selection highlight with radius 4 (`MenuItemView.swift:14-58`).

## 10. Updates and debug bundle

### MS-66 Updates (Sparkle)
- Automatic checks each 21600 s; feed `https://pkgs.obscura.net/macos/appcast.xml`; EdDSA key (`apple/client/Info.plist:100-109`).
- Two updaters: the standard Sparkle one (its windows) and one with an own driver that only reports the state to the web UI and does not install (`macOS/SparkleUpdater.swift:15-45`; `macOS/UpdaterDriver.swift:9-76`).
- Surfaces: app menu "Check for Updates…"; About: version + "(latest version)" or "(update available: vX)", buttons "Check for updates" / "Install update" (`views/About.tsx:47-75`); green dot (MS-5). The window also checks at load when online (`App.tsx:337-341`).
- This breaks the owner rule "no update check".

### MS-67 Debug bundle content
Zip with app and OS data, system log (since boot if uptime is under 24 h, else 12 h), extension data, VPN configuration data, output of network tools and system plists. It also sends DNS, HTTP and ping probes to apple.com, google.com and the API (`DebugBundle.swift:267-430, 660-727`; UA-33).

## 11. Stored values and defaults

### MS-68 Defaults of a new install
| Setting | Default | Source |
|---|---|---|
| auto-connect | off | `core/config/persistence.rs:229-237` |
| on-demand switch, packet padding, small MTU, TCP/TLS, post-quantum tunnel | all off | `core/config/feature_flags.rs:8-24` |
| strict leak prevention | off | TP:84 |
| DNS | Obscura DNS, no block list | `core/network_config.rs:66-82` |
| exit choice | Quick Connect | `core/exit_selection.rs:37-41` |
| appearance | system | `Appearance.swift:15` |
| open at login | asked one time | MS-20 |

| Stored value | Place |
|---|---|
| `LoginItemRegistered`, `SelectedAppearance` | user defaults (`Constants.swift:3-7`) |
| window frame `root-view` | user defaults |
| account, settings, pinned locations | `config.json` of the extension (UA-13) |
| WireGuard key | keychain (UA-12) |
| strict mode, on-demand, enabled | the VPN configuration of macOS |

Log out resets the settings of the core (also pinned locations, auto-connect, DNS, flags). It keeps theme and login item (`core/client_state.rs:208-243`).

## 12. Code that no user can reach, and faults

### MS-69 Unused code (do not build it)
`CheckForUpdatesView`; `SidebarButton` (CV:392-410); `ConditionallyDisabled`; `HyperlinkButtonStyle`; `notifyConnectError`; `quitApp()` (CA:57-59); `waitForStateChange` and `fetchDisconnectErrorAsErrorCode` (AS:345-403); `URLs.NetworkSettings`; the asset `UpdateAvailable`; the spinner of the login question (`isRegistering` is never true).

### MS-70 Weak points seen in the code (not tested; do not copy)
1. The menu switch can stay on "Connecting..." if the user clicks it before the startup is ready (TG:106-122).
2. "Open Obscura Manager..." does nothing during onboarding (MS-10).
3. A connect error from the menu is silent (MS-25, MS-26).
4. On-demand on: a stop in System Settings can start again (MS-51).
5. Cmd-Q means "close window" in the app menu and "quit and disconnect" in the status menu.
6. The app writes the account number to the system log (UA-14).
7. Timers of 0.5 s, 1 s and 30 s run when nothing changes (MS-25, MS-35, MS-46).

## 13. Not found or not verified

- The texts of the macOS approval prompts.
- The name of the VPN entry in System Settings.
- Whether a system VPN icon shows in the menu bar.
- Whether the notification of the extension (MS-38) shows.
- Behaviour at log out, shutdown and Dock "Quit" (MS-8).
- A Dock menu of the app: the code has none.
- Whether the window goes back to "Connection" when it opens again (CV:239 sets it at each appearance).
- A tooltip or accessibility label of the status item: the code sets none.
- An icon for the error or offline state: none.

## 14. Notes for a daemon design (my inference, not official behaviour)

- MS-13 to MS-19 and MS-61 exist only because of NetworkExtension. A daemon cannot copy them. Its first run needs: the service check, log in, "open at login".
- To keep the feel of the official app: keep MS-6 (close hides, menu bar stays), MS-8 (only "Quit and Disconnect" stops the VPN), MS-23 (menu order), MS-50 (connect at launch, default off), MS-53 (LAN reachable by default).
- "Disconnecting" and "reasserting" come from macOS in the official app. A daemon must report these states itself.
