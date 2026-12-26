# Ombra Mac research: screens of the official Obscura Mac app (SC)

## Scope and method

- Subject: the official client at tag v1.189 (commit 5b695de). The React UI runs in a web view inside the Swift app.
- Method: static reading of the source. The installed app 1.189 was read only as files (built CSS). Nothing was started. No account data was read. The SVG images were not rendered; SC-6 describes them from their markup and from the two PNG mock-ups.
- Branch: macOS desktop. Other platforms appear only where they explain a control.
- Path prefixes: `UI/` = `obscura-ui/src/`. `APP/` = `apple/client/`. `NE/` = `apple/Packet Tunnel Provider/`. `SH/` = `apple/shared/`. `CORE/` = `rustlib/src/`.
- A line number is given for each statement about the app. "Not found" means that the source does not show it.
- "Library default" means a behaviour of the Mantine UI library. The repository does not set it. It was not verified.
- `t('x')` shows the string with key `x`. All keys and texts are in Appendix A. A quoted text after a key is that string without its markup.

## Part A. Shell

### SC-1 Main window

- Purpose: one window that holds all screens.
- Initial content size 800 x 600. Style: titled, closable, miniaturizable, resizable, full-size content. Toolbar style: unified. No tabs (`APP/macOS/ClientApp.swift:98-108`).
- Minimum size: width 715 (sidebar 160 + detail 545 + 10), height 525 (`APP/macOS/ClientApp.swift:343-345`, `APP/ContentView.swift:84-85`).
- The window saves its frame with the name `root-view`. On the first start it is centred (`APP/macOS/ClientApp.swift:116-121`).
- While the app starts, the window shows the native start views (SC-10). After that it shows the content (`APP/macOS/ClientApp.swift:347-354`).
- Window title: "Obscura" while the log-in screen shows. In all other cases, the capitalized name of the selected section (`APP/ContentView.swift:305-308`).
- While the log-in screen shows, the sidebar is hidden (`detailOnly`) and the toolbar is hidden (`APP/ContentView.swift:181-188,213-221,237`).
- Animation: the app switches the sidebar with no animation, because the web view resizes too slowly (`APP/ContentView.swift:316-317`).
- On macOS 26 the web view extends below the sidebar and gets a left safe-area inset (`APP/ContentView.swift:293-300,309-310`, `APP/Webviews/ObscuraUIWebView.swift:97-116`).
- Text selection is disabled in all web screens (`UI/index.css:6-7`). The user can copy only with copy buttons.

### SC-2 Sidebar: sections, order, names

- Order: Connection, Location, Account, Settings, Help, About, Apps (`APP/ContentView.swift:64-66`).
- The labels are the capitalized internal names. They do not come from `en.json` (`APP/ContentView.swift:249-253`).
- SF Symbols: Connection `network.badge.shield.half.filled`, Location `mappin.and.ellipse`, Account `person.circle`, Settings `gear`, Help `questionmark.circle`, About `info.circle`, Apps `iphone`, Developer `book.and.wrench` (`APP/ContentView.swift:29-48`).
- Row size: large. Tint: the colour `ObscuraOrange` (`APP/ContentView.swift:254,292`).
- "Developer" is hidden. Command-Shift-D changes the view mode: stable, then stable plus Developer, then a third mode that adds an empty experimental set. A debug build starts in the third mode. A release build starts in the first mode (`APP/ContentView.swift:68-82,91-105`).
- The section "Connection" is selected each time the content appears (`APP/ContentView.swift:238-239`).
- A sidebar selection sets `osStatus.navigationView`. The web router follows it (`APP/ContentView.swift:204-207`, `APP/Webviews/ObscuraUIWebView.swift:56-65`, `UI/App.tsx:58-68,388`).
- Account badge at the right of "Account" (see SC-45).
- "About" shows a green 8 pt dot when an update is available (`APP/ContentView.swift:266-275`).
- iOS has a tab bar with only Connection, Location, Account, Settings, About (`APP/ContentView.swift:120-125`).

### SC-3 App menu bar and window life cycle

- Application menu: "About Obscura" (the standard system About panel), "Check for Updates…" (added when the updater is ready), "Services", "Hide Obscura VPN" (Command-H), "Hide Others" (Option-Command-H), "Show All", "Close Window" (Command-Q) (`APP/macOS/ClientApp.swift:139-166,256-267`).
- Command-Q does **not** quit. It closes the window (`APP/macOS/ClientApp.swift:153`).
- Edit: Undo, Redo, Cut, Copy, Paste, Delete, Select All, with the usual keys (`APP/macOS/ClientApp.swift:178-192`).
- View: "Enter Full Screen" (Fn-F) (`APP/macOS/ClientApp.swift:194-203`).
- Window: Close (Command-W), Close All, Minimize (Command-M), Minimize All, Zoom, Zoom All, Bring All to Front (`APP/macOS/ClientApp.swift:205-238`).
- Help: an empty menu that the system fills (`APP/macOS/ClientApp.swift:240-243`).
- Window close: the app becomes an accessory app (no Dock icon). The menu bar item stays. The tunnel stays (`APP/macOS/ClientApp.swift:269-279`).
- Re-open (Finder or Dock) shows the window again (`APP/macOS/ClientApp.swift:281-308`).
- A second instance quits at once (`APP/macOS/ClientApp.swift:21-31`).
- Start as a login item: no window, no Dock icon (`APP/macOS/ClientApp.swift:43-55,103,127-129`).

### SC-4 All keyboard handling

| Keys | Where | Action | Source |
|---|---|---|---|
| Command-J | web view (Control-J on other systems) | Set theme to light if it is dark, else to dark | `UI/App.tsx:41,44` |
| Command-Shift-D | window | Cycle the sidebar view mode | `APP/ContentView.swift:91-105` |
| Command-Q, W, M, H | app menu | See SC-3 | `APP/macOS/ClientApp.swift:132-254` |
| Command-O | status menu open | "Open Obscura Manager..." | `APP/StatusItem/StatusMenu.swift:66-70` |
| Command-Q | status menu open | "Quit and Disconnect" | `APP/StatusItem/StatusMenu.swift:126-129` |
| Return | log-in form | Submit "Log In" | `UI/views/LogInView.tsx:126,146` |
| Command-Return or Control-Return | Developer "Send Command" | Run the command | `UI/components/DevSendCommand.tsx:13-18` |
| (focus) | Debug bundle dialog | The feedback field gets the focus | `UI/components/DebugBundle.tsx:53` |
| (focus trap) | Location drop-down on Connection | Focus stays in the drop-down while it is open | `UI/views/ConnectionView.tsx:496,512` |

- Arrow keys, Return and Escape in the drop-down and Escape in dialogs are library defaults.
- Other custom key handling: not found.

### SC-5 Theme: colours, type, shape

- Default colour scheme: automatic (follows the system) (`UI/components/Mantine.tsx:110-111`, `APP/Style/Appearance.swift:13-16`).
- The app stores the choice (`SelectedAppearance`) and applies it to the window (`APP/command.swift:54-64`, `APP/macOS/ClientApp.swift:62-64`, `APP/Constants.swift:4-7`).
- Primary colour: Mantine `orange` (`UI/components/Mantine.tsx:95`). In the built CSS: shade 6 `#fd7e14`, shade 8 `#e8590c`.
- Buttons: default variant is a vertical gradient `#FF7A49` to `#FF6025`, radius `md` (`UI/components/Mantine.tsx:51-57,97`).
- Native accent `ObscuraOrange`: sRGB 255, 96, 37 (`#FF6025`) (`APP/Assets.xcassets/ObscuraOrange.colorset/Contents.json`).
- Dark scale (index 0 to 9): `#C1C2C5 #A6A7AB #909296 #5c5f66 #4F5156 #393939 #353535 #313131 #303030 #222528` (`UI/components/Mantine.tsx:100-102`).
- Page background: light `gray-0` (`#f8f9fa`), dark `dark-8` (`#303030`) (`UI/App.module.css:33-35`). Before the UI draws: `#313131` (`UI/index.css:3`).
- Raised surface: light = body colour, dark = `dark-6` (`#353535`) (`UI/common/common.module.css:30-32`).
- Disconnect style: variant light, text `red-7` (`#f03e3e`), background `red-1` (`#ffe3e3`) (`UI/components/Mantine.tsx:105`).
- Status colours: green `green-7` `#37b24d` / `green-8` `#2f9e44`, red `red-7`, chips `teal` (`UI/common/common.module.css:1-6`, `UI/components/ObscuraChip.tsx:8-10`).
- Disabled primary button: grey background, white text (`UI/common/common.module.css:8-14`).
- Font: system stack (`-apple-system, BlinkMacSystemFont, ...`). Monospace: `source-code-pro, ui-monospace, SFMono-Regular, Menlo, ...` (`UI/components/Mantine.tsx:22-23`). The pixel font "Press Start 2P" is only in the promotion (`UI/components/LockInPromo.module.css:36,165`).
- Spacing tokens (built CSS): xs 10, sm 12, md 16, lg 20, xl 32 px.
- Radius tokens (built CSS): xs 2, sm 4, md 8, lg 16, xl 32 px.
- Font sizes (built CSS): xs 12, sm 14, md 16, lg 18, xl 20 px. Headings: h1 34, h2 26, h3 22, h4 18 px.
- Breakpoint `xs` = 36em (576 px) (`obscura-ui/postcss.config.js:6`). Below it some screens use a narrow layout.
- Switches: label at the left, switch at the right (`UI/components/Mantine.tsx:34-39`). Links open in a new target (`:31`). Loader default size `xl` (`:29`). A copy button shows "copied" for 1.1 s (`:33`).
- Scroll screens: Developer, Location, Account, About, Settings, Apps. After a scroll of more than 50 px, a round orange arrow button appears bottom right and scrolls to the top smoothly, with a slide-up transition (`UI/App.tsx:58-68,398-410`, `UI/components/ScrollableView.tsx:8-31`).
- The scroll bar thumb always shows (`UI/index.css:16-24`).

### SC-6 Images (describe only; do not copy)

| File | What it shows | Used in |
|---|---|---|
| `UI/res/mascots/*.svg` | Pixel-art character, an orange TV-like computer with two antennae and a face. Variants: not-connected, connecting-1..4 (frames), connected, connected-first-time (more colours), dead, validating, thinking; `hat` | Connection (SC-24), Help, Apps |
| `UI/res/deco/deco-disconnected-{light,dark}.svg` | Grey pixel block pattern along the bottom | Connection background |
| `UI/res/deco/deco-connecting-{light,dark}-{1,2,3}.svg` | Same pattern with growing orange parts (3 frames) | Connection background |
| `UI/res/deco/deco-connected.svg` | Orange pixel pattern | Connection background |
| `UI/res/deco/deco-offline-{light,dark}.svg` | 246 faded grey squares | Connection background |
| `UI/res/deco/deco-orange-top.svg` | Orange pixel pattern for the top edge | Log in |
| `UI/res/deco/deco-signup-mobile.svg` | Orange pattern for the bottom edge | Log in, handheld only |
| `UI/res/deco/deco-bit-accent.svg` | Orange pixel accent | Apps, promotion |
| `UI/res/obscura-wordmark.svg`, `obscura-icon-happy.svg` | Word mark; small face icon | Splash and About; Connection path card |
| `UI/res/account-expired.svg` | Red rounded badge, white glyph | Account card |
| `UI/res/paid-up.svg`, `subscription-active.svg` | Green badge | Account card |
| `UI/res/paid-up-expiring-soon.svg` / `...-very-soon.svg` | Yellow badge / red badge | Account card |
| `UI/res/subscription-paused.svg` | Orange badge | Account card ("Subscription Canceled") |
| `UI/res/paid-up-subscription-active.svg` | Green badge in front of a grey badge | Account card (top-up plus pending subscription) |
| `UI/res/person.badge.key.svg`, `eye.fill.svg`, `eye.slash.fill.svg` | Account and show/hide icons | Account, server information |
| `UI/res/checkmark.circle.fill.svg`, `orange-checked-shield.svg`, `bolt.badge.automatic.fill.svg` | Check mark; orange shield; bolt with "A" | Location, Quick Connect |
| `UI/res/app-light.png`, `app-dark.png` | Phone mock-ups of the mobile apps | Apps |
| `UI/res/app-store.svg`, `play-store.svg` | Store badges | Apps |
| `UI/res/lockin/*.svg` | Pixel illustration and word mark of a promotion | Promotion |
| `UI/res/map.svg`, `map-marker.svg`, `arrow.up.right.circle.svg` | Dotted world map, green marker, arrow | Not referenced by any UI file |
| `APP/Assets.xcassets/MenuBar*` | Menu bar template icons (SC-42) | Status item |
| `APP/Assets.xcassets/UpdateAvailable.imageset` | Icon with a green corner | No Swift reference found |

## Part B. State behind the screens

### SC-7 State sources and commands

- The UI long-polls two objects: the app status (`getStatus`) and the OS status (`getOsStatus`). Each call sends the last known version (`UI/App.tsx:184-225`, `UI/bridge/commands.ts:80-90`).
- App status fields: DNS content block, VPN status (`connected` / `connecting` with `connectError`, `reconnecting` / `disconnected` "Disconnected"), account ID, pinned locations, last chosen exit, new-account flag, API URL, cached account info, auto connect, feature flags, system DNS, LAN access, bypass flags (`UI/common/appContext.ts:128-213`).
- OS status fields: internet available, OS VPN status (`invalid, disconnected, connecting, connected, reasserting, disconnecting`), version string, strict leak prevention, debug bundle status, login item status, shown section, colour scheme, updater status (`UI/common/appContext.ts:7-14,79-107`).
- "Internet available" comes from `NWPathMonitor` (`APP/OsStatus.swift:63-72`).
- A failed `getStatus` shows a permanent red toast `t('errorFetchingStatus')` "Error Fetching Status" with the raw error. A failed `getOsStatus` shows `t('errorFetchingOsStatus')` "Error Fetching OsStatus" (`UI/App.tsx:195-200,217-221`).

Commands that the macOS UI sends:

| Command | Meaning | Source |
|---|---|---|
| `startTunnel {tunnelArgs:{exit}}` | Connect, or change exit. `exit` is `{any:{}}`, `{exit:{id}}`, `{city:{country_code,city_code}}` or `{country:{country_code}}` | `UI/bridge/commands.ts:142-157` |
| `stopTunnel` | Disconnect | `:159-161` |
| `login {accountId, validate}` (65 s timeout), `logout` | Account | `:96-102` |
| `apiGetAccountInfo`, `apiServiceStatus`, `apiDeleteAccount` | API | `:252-264` |
| `setInNewAccountFlow` | New account flag | `:266-268` |
| `getExitList`, `refreshExitList {freshness ms}` | Exit list | `:238-250` |
| `setPinnedExits` | Pins | `:270-272` |
| `getTrafficStats` | Session time and bytes | `:216-226` |
| `setDnsContentBlock`, `setUseSystemDns` | DNS | `:282-284,302-304` |
| `setFeatureFlag {flag, active}` | Experimental switches | `:298-300` |
| `rotateWgKey` "Rotate WireGuard® key", `setAutoConnect` | Key, auto connect | `:274-280` |
| `setStrictLeakPrevention`, `setColorScheme`, `setNavigationView` | Native | `:92-94,116-122` |
| `registerAsLoginItem`, `unregisterAsLoginItem` | Login item | `:192-198` |
| `debugBundle`, `revealItemInDir` | Support file | `:163-169` |
| `checkForUpdates` "Check for updates", `installUpdate` "Install update" | Updater | `:208-214` |
| `setApiUrl`, `setApiHostAlternate`, `setSniRelay`, `terminateProcess`, `resetUserDefaults`, `setInNewAccountFlow` | Developer view only | `:104-114,200-202`, `UI/views/DeveloperView.tsx:125,134` |

- The default time limit of a core command is 10 s (`UI/bridge/commands.ts:53`).
- A command wrapper blocks a second call while one runs. It shows the loading state only after 200 ms (`UI/bridge/commands.ts:352-388`).
- The native handler is `APP/command.swift:36-153`.

### SC-8 Connection state of the UI (behaviour)

The UI keeps `vpnConnected` and `connectionInProgress` (`Connecting`, `Reconnecting`, `Disconnecting`, `Changing Locations`, `UNSET`) (`UI/common/appContext.ts:235-242`).

- Connect click: remember the selector. Set "Changing Locations" if connected, else "Connecting". Send `startTunnel` (`UI/App.tsx:76-85`).
- Connect error: `accountExpired` refreshes the account. All errors except `tunnelNotDisconnected` show a permanent red toast `t('Error Connecting')` with the VPN error text, and reset the progress (`UI/App.tsx:86-97`).
- Disconnect click: show "Disconnecting" and "not connected" at once. Ignore later connect errors. If `stopTunnel` fails, restore the state from a new `getStatus`, and show a red toast `t('Error')` (`UI/App.tsx:74,100-125`).
- Status `connected`: connected, progress clear, error toast hidden. It is ignored while "Disconnecting" (`UI/App.tsx:146-158`).
- Status `connecting`: not connected. "Reconnecting" if the flag is set, else keep "Changing Locations" or set "Connecting". A `connectError` shows a red toast `t('Error')` for 15 s with a close button (`UI/App.tsx:127-140,159-176`).
- On macOS the OS status ends the states: `disconnecting` sets "Disconnecting"; `disconnected` "Disconnected" clears all; `connected` clears the remembered selector (`UI/App.tsx:263-280`).
- "Offline UI" = no internet, no progress, status disconnected, OS status disconnected or invalid (`UI/common/appContext.ts:274-281`, `UI/App.tsx:361`).
- Connect needs the internet on macOS (`UI/bridge/SystemProvider.tsx:41`). The native side also refuses with `deviceOffline` (`APP/app_state.swift:244-246`).
- If the tunnel is already on, a new connect only sends new tunnel arguments (no restart) (`APP/app_state.swift:248-259`).
- A connect error `accountExpired` opens the window on the Account section (`APP/app_state.swift:111-119`).

### SC-9 Status words in each surface

| State | Connection title | Location card title | Status menu toggle |
|---|---|---|---|
| Off | "Not connected to Obscura" | "Disconnected" | "Not Connected" |
| Offline | "Disconnected" | "Offline" | "Not Connected" |
| Account not loaded | "Validating Account..." | "Disconnected" | "Not Connected" |
| Connecting | "Connecting to {city}" or "Connecting to Obscura" | "Connecting..." | "Connecting..." |
| Changing exit | "Connecting to ..." | "Changing Locations..." | "Connecting..." |
| Reconnecting | "Reconnecting to Obscura" | "Reconnecting..." | "Reconnecting..." |
| Connected | "Connected to Obscura" | "Connected to {city}" | "Connected to {city}" |
| Disconnecting | "Disconnecting" | "Disconnecting..." | "Disconnecting..." |

Sources: `UI/views/ConnectionView.tsx:87-106`, `UI/views/LocationView.tsx:313-320`, `APP/StatusItem/ObscuraToggle.swift:62-87`.

## Part C. Start screens and failure screens

### SC-10 Native start views (before the web UI)

- Purpose: get the system approvals and start the extension. Each view is SwiftUI (`APP/startup.swift:10-60`).
- Order: network extension, then VPN configuration, then the login item question (`APP/startup.swift:200-219`).

| Condition | Content | Source |
|---|---|---|
| initial | App icon, "Starting Obscura" | `APP/startup.swift:16-18` |
| extension check / enable | Icon, spinner, "Checking Network Extension" / "Enabling Network Extension" | `:20-23,70-81` |
| reboot needed | "Reboot Required" | `:24-25` |
| before the system pop-up | "Allow System Extension", "Please allow Obscura VPN's network extension to be installed in System Settings to extend the networking features of your Mac.", button "Install Now", looping demo video, help button (Apple article 120363) | `:26-27`, `APP/macOS/InstallSystemExtensionView.swift:14-97` |
| waiting for approval | Same view, button "Open Login Items & Extensions Settings" (macOS 15+) or "Open Privacy & Security Settings" | `APP/macOS/InstallSystemExtensionView.swift:41-60` |
| extension failed | Same view, "Could not start the network extension. {error}. Please restart your Mac or contact support for help." | `APP/startup.swift:32-33` |
| update while the tunnel is on | "System Extension Update Required", "An updated version of Obscura VPN's network extension is required.", button "Disconnect and Update" | `:28-29`, `APP/macOS/UpdateSystemExtensionView.swift:9-34` |
| provider check / configure / test | "Checking Tunnel Provider" / "Configuring Tunnel Provider" / "Testing Tunnel Provider communication" | `APP/startup.swift:35-36,43-48` |
| before the VPN permission | "Allow VPN Configuration", "This configuration is required for Obscura VPN to anonymize your network traffic.", button "Allow VPN Configuration" | `:37-38,116-166` |
| waiting for permission | "For Obscura VPN to add itself as a VPN to your system, please click \"Allow\" in the request for permission. If you are currently connected to a VPN, this will disconnect it." Button disabled | `:39-40,164` |
| permission denied | "Permission was denied. Click below to request permission again.", button "Retry VPN Configuration", red cross mark | `:41-42,159` |
| disabled by another VPN | "Enable Obscura VPN", "Obscura VPN was disabled by another VPN. Click below to enable it. If you are currently connected to a VPN, this will disconnect it.", button "Continue" | `:45-46,83-114` |
| unexpected error | "Problem initializing Tunnel Provider", "Please try restarting your device or contact support for help." | `:49-50,168-181` |
| first start only | "Open at Login", "Do you want Obscura VPN to open automatically when you log in?", buttons "Yes" and "No" (asked once) | `APP/macOS/RegisterLoginItemView.swift:12-39`, `APP/startup.swift:268-280` |
| done | "Ready to launch" | `APP/startup.swift:55-57` |

### SC-11 Web splash screen

- Shows while app status or OS status is not loaded, while a Linux or Windows service is degraded, or while logged out and the service status is not loaded (so the log-in button label does not flash) (`UI/App.tsx:345-350`).
- Centred: app icon 64 px, word mark 150 px, `t('splashScreenText')` "Loading initial app status" with a bar loader (`UI/views/SplashScreen.tsx:19-33`, `UI/components/ObscuraWordmark.tsx:4-6`).
- After a delay of about 5 s (throttle), the debug bundle block appears: `t('splashSupportMsg')` "Found a bug or need help? Send a debug bundle to {{ email }}" with a mail link, then the debug bundle buttons (`UI/views/SplashScreen.tsx:21-23,34-37`, `UI/components/DebugBundle.tsx:137-143`).

### SC-12 Fatal render error

- Heading "Fatal Error While Rendering". Text "Click the Obscura VPN status icon in the status menu (the area with the battery icon), and then click \"Create Debug Bundle.\" A finder window should spawn with the zip file selected. Please send this file to us as well a screenshot of the following error." Then "What went wrong", the error in red, an orange button "Refresh", and "After creating a debug bundle, you can try to get back to a usable state by pressing the \"Refresh\" button above. If this message is seen immediately after reload, an app update may also be needed." (`UI/views/render-fallbacks/FallbackAppRender.tsx:5-16`).
- "Refresh" retries the render and moves to Help if the shown section is Connection (or none), else to Connection (`UI/App.tsx:282-295,387`).

### SC-13 Service-degraded views (not macOS)

- Linux and Windows only: they replace the splash content when the background service fails, with a title, a message, a fix button and a terminal command (`UI/views/SplashScreen.tsx:27-28`, `UI/views/LinuxServiceDegraded.tsx:25-102`, `UI/views/WindowsServiceDegraded.tsx`). Strings `linuxService-*`, `windowsService-*`, `ipcError-linux*`.
- The macOS UI never shows them. A daemon client can use the same idea (not running, not authorized, version mismatch).

## Part D. Log in and new account

### SC-14 Log-in screen

- Purpose: log in, or start a new account. Shows while there is no account ID, or while the new-account flag is set (`UI/App.tsx:345,371-377`).
- The sidebar and toolbar are hidden (SC-1).
- Layout, top to bottom (`UI/views/LogInView.tsx:121-151`, `UI/views/LoginView.module.css:26-37`):
  1. Orange pixel pattern at the top edge. Content starts at 28 % of the height.
  2. App icon 64 px and "Obscura VPN" (`UI/common/utils.ts:11`).
  3. `t('legalNotice')` "By creating an account, you agree to our Terms of Service and Privacy Policy."; the marked part links to `https://obscura.com/legal` (`UI/common/accountUtils.ts:132`).
  4. Button: `t('Start Trial')` if the service status says a free trial is available, else `t('Create an Account')` (`:138`, `UI/App.tsx:374`).
  5. Error card (red text) after a failed account creation. It hides after 9 s, or after 12 h for the sign-up limit (`:42-47,139-144`).
  6. Field "Obscura Account Number", placeholder `XXXX - XXXX - XXXX - XXXX - XXXX`, required, numeric, `autocomplete=username` (`:388`).
  7. Outline button `t('Log In')`. While it waits: disabled, with a spinner (`:146`).
  8. Bottom right: "Experiencing issues? Submit a debug bundle" (`experiencingIssues`), a link that opens the debug dialog (`:148`, `UI/components/DebugBundle.tsx:82-103`, `UI/components/DebugBundle.module.css:9-15`).
- Field behaviour: digits only; the UI adds " - " after each 4 digits; after 20 digits the last group has the rest. The cursor position is kept (`UI/common/accountUtils.ts:118-128`, `UI/views/LogInView.tsx:352-386`).
- Live validation under the field: `accountIdError-tooShort` "Account Number is too short (should be 20)", `accountIdError-tooLong` "Account Number is too long (should be 20)", `accountIdError-invalidChecksum` "Mistyped Account Number". No error for an empty field (`UI/views/LogInView.tsx:366-386`, `UI/common/accountUtils.ts:100-116`).
- Account number format: 20 digits, the last one is a Verhoeff check digit (`UI/common/accountUtils.ts:3-74`).
- Submit: check the number locally, `setInNewAccountFlow(false)`, `login(id, validate=true)`. The spinner stays at least 400 ms on error (`UI/views/LogInView.tsx:55-95`, `UI/common/utils.ts:13`).
- Errors: red toast `t('Error Logging In')` with the text for the code. After 65 s with no result: red toast `t('Error')`, `t('loginError-unknown')` "Failed to login; Reason is unknown" (`UI/views/LogInView.tsx:60-93`).
- On success the status changes and the main window appears. There is no success message.

### SC-15 New account flow

- Start: click "Create an Account" / "Start Trial". The app makes a random number on the device, sets the new-account flag, then sends `login(number, true)` (`UI/views/LogInView.tsx:97-114`, `UI/common/accountUtils.ts:54-74`).
- Error: `ipcError-<code>` for API codes, else `vpnError-<code>` in the error card (`UI/views/LogInView.tsx:104-110`).
- Screen, centred, width 400 max (`:206-281`):
  1. App icon 64 px.
  2. A card (300 px) with the number as rolling digit wheels in groups of 4. Random numbers roll each 900 ms while loading, then two more times, then the real number shows (`:155-182,285-350`).
  3. Then this block fades up (600 ms) (`:234`).
  4. Button `t('Copy Account Number')`; after a click `t('Copied Account Number')` in teal for 1.1 s (`:236-246`).
  5. Before the first copy: `t('pleaseCopyAccountNumber')` "Please write down your account number or store it in an encrypted vault" (`:248-252`). The iOS variant asks for a copy or a screenshot.
  6. Button `t('proceedToPayment')` "Proceed to Payment", disabled until the number is copied. It opens a dialog (`:254-262`).
  7. Link text `t('wantExistingAccount')` "Want to use an existing account instead? Go back" ("Go back"): `logout`, then clear the flag. Hidden after the payment button or for an active account (`:195-204,269-276`). Error toast: `t('logOutFailed')` "Failed to log out" with `t('pleaseReportError')` "Please report this error" and the code.
- Dialog: title `t('Confirmation')`, text `t('accountNumberStoredConfirmation')` "Please confirm that you have stored your account number somewhere secure", link button `t('Continue to payment')` to `https://obscura.com/pay#account_id=<number>` (`:209-230`, `UI/common/accountUtils.ts:138-140`).
- After "Continue to payment", or if the account is active: the button reads `t('Payment')` and an outline button `t('Done')` appears. "Done" clears the flag and opens the main window, also without a payment (`:194,253-267`).
- While the flag is set, the app reads the account each 60 s (`UI/App.tsx:317`).
- The flag is stored, so this screen returns after a restart until "Done" or a payment (`CORE/client_state.rs:304-308`, `UI/App.tsx:345`).

### SC-16 Deep links

- URL scheme `obscuravpn` (`APP/Info.plist`, `CFBundleURLSchemes`). Each link opens and focuses the window (`APP/Webviews/WebviewsController.swift:168-188`).
- `/open` window only. `/account` Account. `/location` Location. `/payment-succeeded`: refresh the account and clear the new-account flag. `/manage-subscription`: iOS sheet (`APP/Webviews/WebviewsController.swift:190-205`, `UI/App.tsx:297-307`).

## Part E. Connection screen

### SC-17 Connection: purpose and layout

- Purpose: the main screen. It shows the state and connects with one click.
- Layout, top to bottom, centred (`UI/views/ConnectionView.tsx:117-143`):
  1. Background pixel pattern, fixed to the bottom (SC-24).
  2. Promotion banner and pop-up, only if eligible (SC-27).
  3. 40 px space, then the mascot (max width 90 px).
  4. Title (h2, weight 600) and subtitle (h4, weight 350, muted) (`:124-127`).
  5. Primary button, 320 px wide (SC-19).
  6. Exit selector row (SC-21), only when allowed.
  7. Link `t('checkMyConnection')` "Check my Connection" (SC-26), only when connected.
  8. Flexible space.
  9. Path card at the bottom (SC-25).
- The screen does not scroll (`UI/App.tsx:59-60`).

### SC-18 Connection: title and subtitle

Title, first match wins (`UI/views/ConnectionView.tsx:87-106`):

1. Account loaded and not active: `account-NotStarted` "Top-up or subscribe to start using Obscura", `account-Expired` "Your account has expired" or `account-ExpiredPaymentFailed` "Account expired due to failed payment" (`UI/common/accountPaymentState.ts:76-85`). This also wins while connected.
2. In a transition: connecting or changing: `connectingTo` ("Connecting to {{ location }}") with the city name, else "Obscura". Reconnecting: `reconnectingObscura` "Reconnecting to Obscura". Disconnecting: `Disconnecting`.
3. Connected: `connectedToObscura` "Connected to Obscura".
4. Offline UI: `disconnected` "Disconnected".
5. Account not loaded: `validatingAccount` "Validating Account...".
6. Else: `notConnected` "Not connected to Obscura".

Subtitle, first match wins (`:108-115`):

1. Connected and no transition: `enjoyObscura` "Enjoy the free and open internet!".
2. Inactive account: `continueUsingObscura` "Top-up or subscribe to continue using Obscura.", or `account-ReferralBonus` "You've got a referral! Top-up or subscribe and get a second month for free!" for a new account with a referral, or empty.
3. Transition: `pleaseWaitAMoment` "Please wait a moment...".
4. Offline UI: `connectToInternet` "Connect to the internet to enable Obscura".
5. Account not loaded: empty.
6. Else: `connectToEnjoy` "Connect to enjoy seamless privacy protection".

A "transition" is: OS status connecting, reasserting or disconnecting; or changing exit; or core status connecting (`UI/common/appContext.ts:255-262`).

### SC-19 Connection: primary button

One button or none. First match wins (`UI/views/ConnectionView.tsx:149-181`):

1. Connecting and no city target (a Quick Connect), and not disconnecting: `Cancel Connecting`, red light style. Sends `stopTunnel`.
2. Not connected and account inactive: `ManageAccount` ("Manage Account"). Opens the Account section (`obscuravpn:///account`).
3. Not connected, account loaded, OS status disconnected, no city target: gradient button with the bolt icon and `QuickConnect` ("Quick Connect"). Sends `startTunnel {any:{}}`. Disabled when there is no internet or a transition runs. During a transition the label is the state name plus "...".
4. All other cases (connected, connecting to a city, disconnecting, account not loaded): no primary button.

### SC-20 Connection: when the exit selector shows

- Shows when (a city target exists, or the app is not connecting) and (connected, or account active) (`UI/views/ConnectionView.tsx:65-79`).
- So it hides during the first "Connecting" of a Quick Connect (the target city is unknown), and while the account is not loaded or not active and there is no tunnel. It shows during a reconnect.
- Caption above it (`:583-593`): connected: divider with green `connectedTo` ("Connected to"). Off: divider with grey `or connect to`. In a transition: empty space.

### SC-21 Connection: exit selector (city drop-down)

- Row: a wide "default" button (min 320 px) and a second button (min 130 px). On narrow width they stack (`UI/views/ConnectionView.tsx:502,512,613`).
- Button content: flag emoji and city name, or `selectLocation` ("Select Location"), or `noInternet` "No internet connection" when offline (`:532-538`).
- Right side of the button: chip `lastChosen` "Last chosen" if the shown city is the last chosen one, the list is loaded and there is no tunnel; grey pin icon if the city is pinned and the tunnel is on or starting; a chevron that turns 180 degrees in 200 ms (`:481-491,520-530`).
- Value shown, by priority: connected exit; target city during a transition; last chosen city; first pinned city; else the earlier value (`:456-478`).
- Disabled when offline or while any progress state is set (`:481`).
- Drop-down: max height 250 px, scroll bar always visible, no arrow (`:503-545`).
- Content (`:641-736`): heading `Pinned` with a pin icon and the pinned cities, a divider; then all cities by continent with the headings `Continent..` and dividers. Pinned cities appear twice. Order: SC-31. One entry per city (`:440-445`). No search field.
- Row: flag, city name, and at the right, by priority: green `Connected`; on hover grey `clickToConnect` "Click to connect"; chip `lastChosen` "Last chosen"; pin icon (only in the continent list) (`:651-663`).
- Click: close the list. If it is the connected city, do nothing. Else show it and send `startTunnel {city}` at once. This also changes the exit while connected (`:546-572`).
- If the city is not in the list: red toast `Error` / `InternalError` "An unexpected error has occurred. Please consider sending a Debug Bundle" (`:555-562`).
- An empty exit list gives an empty drop-down (`:647`).
- The list refreshes with a 60 s freshness while this control shows (`:437-439`).

### SC-22 Connection: the button next to the selector

- Label: `Cancel` while connecting; else `Disconnect` if connected; else `Connect` (`UI/views/ConnectionView.tsx:604-605`).
- Disabled: no city; drop-down open and label "Connect"; offline UI; OS status disconnecting (`:606-609`).
- Red light style when enabled and (connecting or connected) (`:611`).
- Click: if connected, or the state is "Connecting": `stopTunnel`. Else: `startTunnel {city}` (`:614-621`).
- While connected, this button ("Disconnect") is the only disconnect control on the screen.

### SC-23 Connection: all states at a glance

| State | Primary button | Selector row | Extra |
|---|---|---|---|
| Off, account active | "Quick Connect" | city + "Connect" | caption "or connect to" |
| Offline | "Quick Connect" (disabled) | disabled | offline background and mascot |
| Quick Connect running | "Cancel Connecting" | hidden | animation |
| City connect running | none | city (disabled) + "Cancel" | animation |
| Reconnecting after a Quick Connect | "Cancel Connecting" | city (disabled) + "Cancel" | animation |
| Connected | none | city + "Disconnect" | "Check my Connection" |
| Disconnecting | none | disabled | animation reversed |
| Off, account expired | "Manage Account" | hidden | dead mascot |
| Account not loaded | none | hidden | validating mascot |

Source: SC-18 to SC-22.

### SC-24 Connection: mascot and background animation

- Mascot, first match (`UI/views/ConnectionView.tsx:415-431`): transition: 4 frames; offline: dead; connected: "first time" mascot in the first connected session ever, else connected; account not loaded: validating; inactive: dead; else not-connected.
- Mascot frames change each 120 ms in the order 1, 2, 3, 4, 4, 4, 4 (`:384,399-401`).
- "First time" is stored in web local storage (`connected-before`: never, first session, yes) (`:369-397`).
- Background, first match (`:334-355`): offline pattern; transition: 3 frames; connected: orange pattern; else grey pattern. Light and dark files differ, except the connected one.
- Background frames change each 500 ms (750 ms while disconnecting) in the order 1, 2, 3, 3. The order is reversed while disconnecting (`:315-348`).
- No "reduce motion" handling: not found.

### SC-25 Connection: path card ("Your device ... Internet")

- A dark card (both themes), radius 16, strong shadow, width 80 % (max 600) (`UI/views/ConnectionView.tsx:196`, `UI/views/ConnectionView.module.css:31-36`).
- Left: laptop icon, `yourDevice` "Your device". Right: globe icon, `Internet` (`:198-203,244-249`).
- Offline: two empty bars with a red "Wi-Fi off" icon and red `noInternet` "No internet connection" between them; "Internet" is red (`:204-216,245-248`).
- Off or disconnecting: one full red bar with red `obscuraNotConnected` ("Obscura not connected") (`:217-225`).
- Connected or connecting: bar, "Obscura" (icon and fixed text), bar, eye-off icon and fixed text "Blind Relay", bar (`:226-243`). "Blind Relay" and the last bar are bright only when connected and not changing exit. "Internet" is dim while a progress state is set.
- Animation while connecting: in the first two bars a short orange segment runs from left to right, 40 ms per step, 16 steps (0.64 s) with a pause at the end (`:194,260-300`).

### SC-26 Connection: "Check my Connection"

- Shows when connected and no progress state. Underlined muted link with an external-link icon; opens `https://obscura.com/check` in the browser (`UI/views/ConnectionView.tsx:132-137`, `UI/common/accountUtils.ts:131`, `APP/Webviews/WebviewsController.swift:56-66`).

### SC-27 Promotion "lock-in" (vendor only)

- Eligible: account loaded, no case yet (`nnn` empty), and the service says submissions are open (`UI/components/LockInPromo.tsx:22-34`).
- Banner on the Connection screen: `lockInBannerTitle` "How long is your lock-in?", `lockInBannerSubtitleShort` "Earn up to 2 years of credit" (narrow) or `lockInBannerSubtitle` "Get up to 2 years of credit by showing us your receipt", button `lockInCtaShort` "Show us", close (X) (`:75-90`).
- Pop-up, once per account: word mark, `lockInPopupTitle` "Break out of your VPN lock-in.", `lockInPopupSubtitle` "Get up to 2 years of credit by showing us your receipt", button `lockInCta` "Show us and earn credit", close (X) (`:106-125`).
- Both buttons open `https://obscura.com/account/nnn/` (`UI/common/links.ts:9`). "Seen" is stored per account number in web local storage (`:19-20,36-53`).

## Part F. Location screen

### SC-28 Location: layout

- Padding 20 x 75 px (20 px on narrow) (`UI/views/Location.module.css:41-51`). Scrolls.
- Top to bottom (`UI/views/LocationView.tsx:177-208`): status card (SC-29); heading `Available Locations` and, at the right, the search field (placeholder `searchLocations` "Search locations", magnifier icon); divider; lists. With no exit list, only the status card and the empty card (SC-35).

### SC-29 Location: status card

- Left: icon and title, then a grey subtitle. Right: one wide button (min 190 px) (`UI/views/LocationView.tsx:353-391`).
- Icon: changing exit: small grey spinner; connected: green shield with check; else red shield with "!" (`:350-365`).
- Title: SC-9 (`:313-320`). Colour green when connected, grey while changing, else red.
- Subtitle (`:322-329`): changing: `trafficSuspended` "Traffic is suspended"; connected: `trafficProtected` "Traffic is protected"; other progress: `obscuraNotConnected` "Obscura not connected"; offline: `connectToInternet` "Connect to the internet to enable Obscura"; else `obscuraNotConnected` "Obscura not connected".
- Button label (`:336-341`): connecting or reconnecting: `Cancel Connecting`; other progress: state name plus "..."; connected: `Disconnect`; else bolt icon and `QuickConnect` "Quick Connect".
- Button disabled (not while connecting): disconnecting, changing exit, offline, or inactive account. Tooltip on the disabled button: `noInternet` "No internet connection", the inactive account title, or `busyConnection` "Connection is Busy" (`:331-348`).
- Click: connected or connecting: `stopTunnel`. Else: `startTunnel {any:{}}` (`:375-381`).
- Red light style while connected or connecting (`:334`).

### SC-30 Location: session and server information

- The card grows when the OS status is not disconnected and not disconnecting (`UI/views/LocationView.tsx:392-401`).
- `currentSession` "Current Session" + ":" and a time `hh:mm:ss` from `getTrafficStats`, read each 1 s. It shows 00:00:00 until connected (`:406-422`, `UI/common/utils.ts:174-184`).
- Until the exit is known: spinner and `exitInfoLoading` "Exit info loading".
- Collapsed row (accordion): orange shield, `securedBy` "Secured by {{ provider }}" ("Secured by {provider}", the name links to the provider home page), and at the right an eye icon with `serverInfoReveal` "Reveal server info" / `serverInfoHide` "Hide server info" (`:450-467`).
- Open: `Node` + provider node ID + "(city, country)"; `publicKey` "Public key" + the exit public key in monospace (wraps anywhere); green check, `exitPubKeyTooltip` ("Matches published key for") + node ID as a link to the provider server page, with an external icon (`:468-484,530-540`). The UI code does no key comparison.
- Handheld shows a button `viewServerInfo` "View server info" and a bottom drawer with title `networkInformation` "Network Information", rows `VPN`, `Node`, `publicKey` "Public key", button `Dismiss` (`:438,492-522`).

### SC-31 Location: data, grouping and sort order

- Data: the exit list (`id, country_code, city_code, city_name, provider_id, provider_url, provider_name, provider_homepage_url`) (`UI/common/api.ts:6-15`). Refresh with a 60 s freshness while the screen is open (`UI/views/LocationView.tsx:40-42`, `UI/common/useExitList.ts:12-24`).
- The list shows one card per city, not per server (`UI/views/LocationView.tsx:161-175`).
- Sort: continent in the order NA, EU, SA, AS, AF, OC, AN; then country name; then city name; then exit ID (`UI/common/exitUtils.ts:6-31`).
- Headings: `ContinentNA` "North America", `ContinentEU` "Europe", `ContinentSA` "Latin America", `ContinentAS` "Asia", `ContinentAF` "Africa", `ContinentOC` "Oceania", `ContinentAN` "Antarctica". Mexico is in "Latin America" (`UI/common/api.ts:17-20`).
- Country names are English names from the `countries-list` package (`UI/common/api.ts:1,22-31`).
- Section order: "Last chosen" (heading `lastChosen`), "Pinned" (heading `Pinned`), then the full continent list. Without a search, the last chosen city and the pinned cities also appear again in the continent list (`UI/views/LocationView.tsx:117-175`).
- "Last chosen" = the last city that a successful connection used with a specific selector. Quick Connect does not change it (`CORE/client_state.rs:423-428`).

### SC-32 Location: search

- Field filters while the user types. The query is trimmed (`UI/views/LocationView.tsx:36-37,102-113,190-191`).
- Match: substring in city name, city code, country code or country name; no case and no accents (`UI/common/utils.ts:192-204`).
- While searching, the headings "Last chosen" and "Pinned" hide. A city shows once: first as last chosen (with a chip `lastChosen`), then pinned, then the rest. Continent headings stay (`UI/views/LocationView.tsx:124-161`).
- No match: grey `noLocationsFound` "No locations found" (`:198-199`).
- No clear button and no keyboard shortcut for the field.

### SC-33 Location: cards, pins, flags, load

- Card: flag emoji (large), city name, muted country name; at the right a chip `Connected` or `lastChosen` "Last chosen" (search only) and a pin button (`UI/views/LocationView.tsx:241-259`).
- Flag: Unicode emoji from the country code. Windows uses SVG flags (`UI/components/CountryFlag.tsx:8-27`).
- Pin button: off = grey outline pin; on = orange gradient filled pin. Tooltip `pin exit` / `unpin exit` (fixed English, not in `en.json`). It does not connect (`:225-228,254-256`).
- A pin stores country code, city code and time (`:84-91`). Toggle sends `setPinnedExits` (`:71-93`).
- On screen, pinned cities follow the list, which is sorted in place (`UI/views/LocationView.tsx:115,160`). In the status menu they are in the order of pinning (`APP/StatusItem/StatusMenu.swift:392-431`).
- Load, latency, server count, "fastest" or "recommended" marks: not found. No country-only connect control. The only automatic choice is "Quick Connect" (`{any:{}}`). The UI type has `tier` only in Swift and does not show it (`APP/TunnelProvider.swift:251-262`).

### SC-34 Location: what a click on a card does

| Card state | Look | Click | Tooltip |
|---|---|---|---|
| Connected city | 2 px orange border, chip "Connected", "not allowed" cursor | nothing | none |
| Target of a running connect | animated orange wave (2 s, endless), "not allowed" cursor | connect again (allowed) | "Click to connect" |
| Disabled: OS disconnecting, offline, or inactive account | "not allowed" cursor | nothing | inactive account title, or none |
| Other, not connected | hover: light background (light theme: teal border); press: moves 2 px down | connect | "Click to connect" |

Sources: `UI/views/LocationView.tsx:230-242`, `UI/views/Location.module.css:1-29,64-84`.

- Click while off: `startTunnel {city}`.
- Click while connected, or while any progress runs: yellow toast `connectingToCity` ("Now connecting to {{ city }}", max 15 s), then `startTunnel {city}` (change of exit, no disconnect first). On connect the toast turns green and closes after 1 s (`UI/views/LocationView.tsx:44-69`, `UI/App.tsx:153-158`).

### SC-35 Location: empty, loading, error

- No exit list (also while it loads): card with red `noExitServers` "No exit servers found" and a green button `refetchExitList` "Fetch list of exits" (`UI/views/LocationView.tsx:96,180,263-306`).
- Click: `refreshExitList(0)`; the card shows a dot loader. Error toast `failedToFetchExitServers` "Failed to fetch exit servers" with the code text or `exitServerFetchResolution` "Make sure you are connected to the internet then try again." (`:271-290`).
- A separate loading state for the first fetch: not found.

## Part G. Account screen

### SC-36 Account: layout

- Padding 20 x 60 px, large gap (`UI/views/AccountView.module.css:1-17`). Scrolls.
- Top to bottom (`UI/views/AccountView.tsx:95-101`): status card; account number card; "WireGuard® Configurations" card; "Delete Account" button; (narrow only) "Log out" button.
- The screen reads the account when it opens (`:38-41`).

### SC-37 Account: status card frame

- Card: badge icon, heading and subtitle, and at the right `Refresh` (link with a circular arrow; a spinner while loading, min 400 ms) above the button `Manage Payments` (`UI/views/AccountView.tsx:359-421`, `UI/App.tsx:320`).
- "Manage Payments" is a browser link to `https://obscura.com/pay#account_id=<number>` (`:449-468`, `UI/common/accountUtils.ts:138-140`). Narrow layout: the label is `Manage`.
- Refresh error: red toast `Account Error` with the error (`:398-404`, `UI/common/utils.ts:20-29`).
- Dates use the system short date (`toLocaleDateString()`).

### SC-38 Account: every payment state

State selection: `UI/common/accountPaymentState.ts:35-143`. Card text: `UI/views/AccountView.tsx:108-351`. `active`, `primary_funding`, `auto_renews`, `current_expiry` and the subscription objects select the state.

| State and condition | Badge | Heading | Subtitle |
|---|---|---|---|
| No account info yet, online | red "?" square | "Account Info Unavailable" | "Please check again" |
| No account info, offline | red Wi-Fi off | "Account Info Unavailable" | "No internet connection" |
| Inactive, never paid | red | "Top-up or subscribe to start using Obscura" | if a free month waits: "You've got a referral! Top-up or subscribe and get a second month for free!"; else none |
| Inactive, paid before | red | "Your account has expired" | "Top-up or subscribe to continue using Obscura." |
| Inactive, Apple payment failed | red | "Account expired due to failed payment" | "Your subscription wasn't charged successfully." and "Please update your payment method via the App Store to continue your subscription." |
| Inactive, Google payment failed | red | same | same, "... via the Play Store ..." |
| Inactive, Stripe payment failed | red | same | "Your subscription wasn't charged successfully." and "Top-up or subscribe to continue using Obscura." |
| Free trial (funding `free_trial`, expiry known) | blue gift icon | "Free Trial" | "You're on a free trial until {date}. Top-up or subscribe to keep using Obscura after it ends." |
| Subscription renews | green | "Subscription Active" | "Your subscription will renew automatically in {n} day(s) on {date}." (n = 0: "... today, {date}."). If top-up credit goes past the renewal by 1 month or more: "You have {m} month(s) of extra credit once your subscription ends!" |
| Subscription cancelled, still active | orange | "Subscription Canceled" | "You've canceled your subscription. Your account will remain active until {date}. Top-up or re-activate your subscription to avoid interruptions." |
| Top-up funds, Stripe subscription waits | green over grey | "Using top-up until {date}" | "You have a pending subscription which will start automatically once your topped-up time runs out." |
| Expires, 10 days or more left | green | "Paid Up" | "Your account will expire in {n} days on **{date}**." |
| Expires, 5 to 9 days | yellow | "{n} days until expiry" | "Your account expires soon on {date}." + muted "Top-up or subscribe to continue using Obscura." |
| Expires, 1 to 4 days | red | "{n} day(s) until expiry" | "Your account expires very soon on {date}." + the same muted line |
| Expires, under 1 day | red | "{n} hour(s) until expiry" | "Your account expires in {n} hour(s) on {date}." + muted line |
| Expires, under 1 hour | red | "{n} minute(s) until expiry" | "Your account expires in {n} minute(s) on {date}." + muted line |
| Active with no dates | green | "Account is active" | none |

- All other active cases use the summary: "Subscription Active" if `auto_renews` is set, else the "expires" rows if `current_expiry` is set, else "Account is active" (`UI/common/accountPaymentState.ts:104-143`).
- Days are full 24 h blocks of the time left; hours and minutes are the rest (`UI/common/api.ts:129-142`).
- The app reads the account again when the expiry time passes (each 5 min while it stays active) (`UI/common/api.ts:205-230`).
- Failed payment = Stripe `past_due`/`unpaid`; Apple grace period or billing retry; Google grace period or on hold (`UI/common/accountPaymentState.ts:171-228`).

### SC-39 Account: account number card

- Header: person-key icon, fixed text "Account Number", eye button (tooltip `show account number` / `hide account number`), copy button (tooltip `copy account number`; green after copy), and at the right a red text button `Log out` (`UI/components/AccountNumberSection.tsx:22-47`).
- Number in monospace: hidden as `XXXX - XXXX - XXXX - XXXX - XXXX`, or shown in groups of 4 (`:48-52`). It starts hidden each time (`:17`).
- Narrow layout: two buttons `Copy` (teal after copy) and `Reveal` / `Hide` (`:53-70`).
- Copy uses the web clipboard. No concealed mark and no clipboard clearing: not found.

### SC-40 Account: WireGuard configurations, delete, log out

- Card "WireGuard® Configurations" (`WGConfigs`) with a link button `Manage Configurations` to `https://obscura.com/account/tunnels#account_id=<number>` (`UI/views/AccountView.tsx:423-435`, `UI/common/accountUtils.ts:146-148`).
- Button `deleteAccount` ("Delete Account"), red light, nuclear icon (`UI/views/AccountView.tsx:437-447`).
  - Dialog title `Confirmation`. Text: `deleteAccountConfirmationStart` "Account deletion is permanent."; `deleteAccountConfirmationCredit` "You will lose your existing credit." if top-up credit is left; `deleteAccountConfirmationAppleSubscription` "You must manually cancel your Apple subscription." if an Apple subscription is active; `deleteAccountConfirmationEnd` "If you log in again, a new account will be created with the same ID.". One button "Delete Account"; no Cancel button (close with X) (`:70-80`, `UI/common/api.ts:101-104`).
  - Action: `apiDeleteAccount`, then the log-out steps. Error toast `deleteAccountFailed` "Failed to delete account" with `pleaseReportError` "Please report this error" and the code (`:56-64`).
- `Log out`: dialog title `logOut`. Text: connected: "You are currently connected to Obscura VPN. Logging out will **disconnect you** and **reset preferences**."; else "Logging out will **reset preferences**." Buttons `Cancel` (default) and red `Log out` with an icon (`:81-94`).
  - Action: `stopTunnel`, `logout` (`:43-54`). Error toast `logOutFailed` "Failed to log out" with `pleaseReportError` "Please report this error" and the code.

### SC-41 Payment sheet (iOS and Android only; not on macOS)

- macOS opens the browser; the sheet shows only on handheld (`UI/views/AccountView.tsx:449-468`).
- Title `accountManagement` "Account Management". Loading `account-loading` "Loading account information..."; no data `account-InfoUnavailable` "Account Info Unavailable" (`UI/components/PaymentManagementSheet.tsx:46-73`). Processing: `processingPaymentTitle` "Activating Subscription", spinner, `processingPaymentTitleMessage` "Your purchase was successful! Please wait a moment while we update your account status."; cannot be closed (`:78-97`).
- Rows: `Account ID`; `Status` `Active` (green) / `Inactive` (red); `Top Up` + `Expiration Date`; `subscribedOnWeb` "Subscribed on Obscura.net" with `Status` (`stripeStatus-*`), `Source` "obscura.com", `Period Start`, `Period End`, `cancelAtEnd` "Cancel at Period End" `Yes`/`No`; Apple and Google blocks with `Status` (`appleStatus-*`, `googleStatus-*`), `Source`, `Auto-Renewal` `Enabled`/`Disabled`, `Renewal Date`; store purchase buttons `Subscribe In-app`, `Manage Subscription`, `Have a promo code?`, `Redeem Code`, `Restore Purchases`; web link `manageOnWeb` "Manage on obscura.com" / `payOnWeb` "Pay on obscura.com" (`:59-60,162-381`).
- Colours: Stripe active/trialing green; past due, incomplete, paused yellow; canceled, unpaid, incomplete expired red. Apple active green, grace orange, retry/expired/revoked red. Google active/canceled green, grace orange, expired/on hold/paused red. Else grey (`:383-430`).

## Part H. Status item (menu bar)

### SC-42 Menu bar icon

- Template image of the TV-like mascot, refreshed each 0.5 s (`APP/StatusItem/StatusMenu.swift:562-615`).
- Disconnected: dim TV with a pattern. Connecting or reconnecting: 3 frames. Disconnecting: the 3 frames in reverse. Connected: TV with an up and a down arrow; an arrow is highlighted (cut out) while traffic is at 10 KB/s or more; plus a small green square `rgb(84,214,97)` (`:576-608`, `APP/StatusItem/BandwidthStatus.swift:52-88`).
- No tooltip text and no click action other than the menu: not found.

### SC-43 Status menu: items

Top to bottom (`APP/StatusItem/StatusMenu.swift:132-147`):

1. Toggle row (SC-44).
2. "Connect via..." with a globe-gear icon, submenu (SC-46).
3. Separator.
4. "Open Obscura Manager..." (Command-O, app icon): opens and focuses the window (`:66-73,297-303`).
5. Separator and account warning row, only when needed (SC-45).
6. Separator.
7. Header "Live Usage" and the two rate rows (SC-47).
8. Separator.
9. "Create Debug Bundle". While it runs: disabled "Creating Debug Bundle (takes a few minutes)". Failure: notification "Error Creating Debug Bundle" (`:8-9,84-88,322-362`).
10. "View Latest Debug Bundle": only if a bundle exists; shows it in Finder (`:90-95,316-320`).
11. Version string, disabled (`:145`).
12. "Quit and Disconnect" (Command-Q): disconnect, then quit (`:126-129,309-314`).

### SC-44 Status menu: toggle row

- Two lines: "Obscura VPN" and a status line; at the right a system switch with orange tint. The full row is clickable (`APP/StatusItem/ObscuraToggle.swift:136-180`).
- Switch is on only when connected (`:178-209`).
- Status line (`:62-87`): "Connected to {city}" or "Connected"; "Connecting..."; "Reconnecting..."; "Disconnecting..."; "Not Connected".
- Hover (italic) (`:43-60,126-134`): while connecting or reconnecting: "Click to Cancel". While off: "Connect to {city}, {CC}", "Connect to {CC}", the exit ID, the city code if the name is not known, or "Connect via Quick Connect".
- Click: connected or connecting: show "Disconnecting...", disconnect, ignore status for 2 s. Else: connect to the last used selector (`lastExit`), or Quick Connect (`:90-127`).
- Disabled only while disconnecting (`:137,164,170-173`).
- A failed connect returns to "Not Connected" with no message (log only) (`:105-121`).

### SC-45 Account warning (status menu and sidebar badge)

- "Expiring soon" (native) = inactive, or 10 days or less and no auto renewal (`SH/Account.swift:30-57`).
- Menu row (icon with "!" arrow): "Fund your account..." and a second line "Account expires soon" + "in {n} days" / "in {n} day" / "in < 1 day", or red "Account is expired". Click opens the Account section. Hidden in the new-account flow (`APP/StatusItem/AccountStatusItem.swift:6-57`, `APP/StatusItem/StatusMenu.swift:501-536`).
- Sidebar badge (bold, monospaced digits): "expires soon" (4 to 10 days, yellow); "exp. in {n}d" (2 or 3, red); "exp. in 1d"; "exp. today"; "expired" (`APP/ContentView.swift:128-150,255-265`). Updated on status change and each 5 s (`:178-203`).
- The menu refreshes the account: if the period ended and the data is older than 5 min; if it expires soon and the data is older than 12 h (`APP/StatusItem/StatusMenu.swift:503-523`).

### SC-46 Status menu: "Connect via..." submenu

Order (`APP/StatusItem/StatusMenu.swift:364-485`):

1. "Quick Connect", check mark if the last used selector is "any" (`:100-107,373-378`).
2. Header "Pinned Locations". No pins: italic small "Pinned locations will appear here". Else "{city}, {CC}" per pin, check mark on the last used one. A pin whose city is not in the exit list is hidden (`:380-431`).
3. If the last used city is not pinned: header "Current Selection" and that city with a check mark (`:434-458`).
4. Separator, "More Locations…" (app icon): opens the Location section (`:473-485,305-307`).

- Before the data is loaded the submenu has "Quick Connect", "Loading Locations..." and "More Locations…" (`:109-117`).
- A click connects at once (also changes the exit while connected). Errors go only to the log (`:281-295`).
- Items are not disabled when offline.
- The menu refreshes the exit list with 1 h freshness, each 61 min (`:487-499,538-545`).

### SC-47 Status menu: live usage

- Two rounded rows: up arrow "Upload", down arrow "Download", value at the right in monospace (`APP/StatusItem/BandwidthStatus.swift:9-45`).
- Read each 1 s while connected; else 0 (`APP/StatusItem/StatusMenu.swift:228-273`).
- Units "B/s", "KB/s", "MB/s", "GB/s", "TB/s" (decimal, 1000). Under 100 B/s shows B/s. Values of 100 or more show no decimal; else 1 decimal (`APP/StatusItem/BandwidthStatus.swift:47-97`).

## Part I. Settings

### SC-48 Settings: layout

- Cards, top to bottom: General, DNS Settings, Experimental (collapsed), Network, Appearance (`UI/views/Settings.tsx:26-36`). Padding 20/60/40/60 px (`UI/views/Settings.module.css:1-17`). No Save button: each control applies at once.

### SC-49 Settings: General

- Title `General`.
- Switch `openAtLoginRegister` ("Launch Obscura VPN at login"). Shows when the OS reports a login item status. Disabled with an error text under it after a failure (`UI/views/Settings.tsx:153-156`, `APP/LoginItem.swift:6-40`).
  - On: `registerAsLoginItem`. Off: `unregisterAsLoginItem`. Toast: green `Success` with `openAtLoginEnabled` "Obscura VPN will open at login" / `openAtLoginDisabled` "Obscura VPN will no longer open at login", or red `Failed` with `openAtLoginFailedToEnable` "Could not register Obscura VPN as login item. Please go to Login Items in System Settings to manually add Obscura VPN from the Applications directory" / `openAtLoginFailedToDisable` "Could not remove Obscura VPN from opening at login. Please go to Login Items in System Settings to manually remove Obscura VPN" (`:115-147`).
- Switch `autoConnectStartup` ("Automatically connect at launch"), description `autoConnectStartup-behavior` "If you last chose "Quick Connect", Obscura will "Quick Connect" at next launch. If you last chose a specific location, Obscura will connect to that location at next launch." → `setAutoConnect` (`:158-160`). Default off.

### SC-50 Settings: DNS

- Title `dnsSetting` "DNS Settings" with a block icon; at the right a help icon (label `dnsSettingHelp` "Learn more about DNS settings") to `https://obscura.com/knowledge/dns-options` (`UI/views/Settings.tsx:62-71`, `UI/common/accountUtils.ts:133`).
- Radio `dnsModeObscura` ("Use Obscura DNS", default) with 6 indented checkboxes: `dnsBlockAds` "Block ads", `dnsBlockTrackers` "Block trackers", `dnsBlockMalware` "Block malware", `dnsBlockGambling` "Block gambling", `dnsBlockAdult` "Block adult content", `dnsBlockSocialMedia` "Block social media" (`:51-76`). All off by default (`CORE/network_config.rs:73-82`).
- Radio `dnsModeSystemApple` ("Use installed custom system DNS profile"), description `dnsModeSystemDescription` "If you have a custom system DNS profile installed (e.g. NextDNS), enabling this option will make your connections use the custom DNS profile instead of Obscura's default DNS servers." → `setUseSystemDns(true)`. Then the checkboxes are disabled (values kept) (`:73-82`).
- A checkbox sends the full set with `setDnsContentBlock` (`:45-49`).

### SC-51 Settings: Experimental

- A closed accordion titled `Experimental` (`UI/views/Settings.tsx:230-247`). Items with dividers, in this order (`UI/views/Settings.tsx:215-228`, `CORE/config/feature_flags.rs:50-56`):

| Switch label | Description | Extra warning | Sends |
|---|---|---|---|
| "Enable packet padding" | `featureFlag-quicFramePadding-Description` "Make network packets a uniform size to mitigate against size-based packet correlation by global network observers." | orange `...-BandwidthWarning` | `setFeatureFlag quicFramePadding` |
| "On demand kill switch" | `featureFlag-killSwitch-Description` "A kill switch automatically blocks all internet traffic if the VPN connection drops unexpectedly, preventing data leaks and ensuring your IP address remains hidden until the connection is restored." | none | `killSwitch` |
| "Small MTU compatibility" | `featureFlag-forceSmallMtu-Description` "Assume the underlying network has a small MTU. This may help on networks with MTU issues." | orange `...-Warning` | `forceSmallMtu` |
| "Use TCP/TLS tunnel" | `featureFlag-tcpTlsTunnel-Description` "Use TCP/TLS instead of QUIC (which is UDP-based) for the tunnel to Obscura servers. This may allow you to use Obscura on networks that restrict UDP traffic." | orange `...-BandwidthWarning` | `tcpTlsTunnel` |
| "Post-quantum tunnel" | `featureFlag-postQuantumTunnel-Description` "Add an extra key exchange using post-quantum algorithms to the exit tunnel, protecting recorded traffic against future breaks in elliptic-curve cryptography. Connecting takes slightly longer." | none | `postQuantumTunnel` |
| "[Unstable] Enable Strict Leak Prevention" | `strictLeakPreventionDescription` "Protects against routing table attacks from your local network" | see below | `setStrictLeakPrevention` |

- All flags are off by default. An unknown flag would show its key as label (`:369-397`).
- A switch is disabled while its command runs; a command error shows under it (`:372-393`).
- Kill switch: the next connect sets the OS "VPN on demand" rule; disconnect removes it. It also asks for notification permission (`APP/app_state.swift:223-228,272,289-291`).
- Strict switch (`UI/views/Settings.tsx:282-313`): disabled when it is on and the tunnel is connected, with a blue note `strictLeakPreventionTooltip` ("You must disconnect from Obscura VPN to disable this option"). The orange note `strictLeakPreventionLanWarning` "Enabling this feature also disables LAN access" and the red note `strictLeakPreventionReliabilityWarning` "Keep this feature turned off for a reliable connection. You may encounter (re)connection issues on macOS and iOS when this is turned on." always show. It sets `includeAllNetworks` in the VPN profile (`APP/app_state.swift:191-221`).

### SC-52 Settings: Network

- Title `Network`. Button `rotateWgKey` ("Rotate WireGuard® key") → `rotateWgKey`. Success: teal "Rotated" with a check for 2 s. Error: red toast `Error` (`UI/views/Settings.tsx:166-195`).
- LAN access, Tailscale and WireGuard bypass switches are for Android and Linux only (`:196-209`). macOS has no LAN switch: LAN works unless strict mode is on (`strictLeakPreventionLanWarning` "Enabling this feature also disables LAN access").

### SC-53 Settings: Appearance

- Title `Appearance`. Three large tiles (100 x 80 px) with icon and text: `Light` (sun), `Dark` (moon), `System` (half circle). The current one has a tinted style. Click: `setColorScheme light|dark|auto` (`UI/views/Settings.tsx:251-279,417-421`, `UI/common/useSetAppearance.ts:11-20`).

## Part J. Help, About, Apps, Developer, support file

### SC-54 Help

- Left aligned, no scroll: thinking mascot (100 px); title `havingTrouble` "Having trouble?"; `supportMsg` "Reach out to {{ email }}" with a mail link to support@obscura.net; debug bundle buttons (SC-55); title `socials`; `ConnectWithUs` "Connect with us via"; icons Discord, Matrix, X with tooltips of the same names (`UI/views/HelpView.tsx:11-26`, `UI/components/Socials.tsx:7-31`, `UI/common/links.ts:1-4`).
- The mail link has subject `emailSubject` ("Help needed for Obscura VPN ({{ platform }}, {{ version }})") and body `emailBodyIntro` "Please describe the problem you're seeing and what you expected to happen below", plus the feedback text if the user typed some (`UI/common/useMailto.ts:7-22`).

### SC-55 Debug bundle (component and flow)

- Desktop row: button `createDebugBundle` "Create Debug Bundle" (disabled while one runs); "This will take a few minutes." with a spinner; button `viewLatestDebugBundle` "View Latest Debug Bundle" when a bundle exists → `revealItemInDir` (`UI/components/DebugBundle.tsx:40-48,105-108,128-135,186-192`).
- Dialog: title `Debug Bundle`; text area `debugBundleFeedbackLabel` with placeholder `debugBundleFeedbackPrompt` "Please describe the issue you are experiencing" (3 to 6 lines); button `Continue` → `debugBundle {userFeedback}` and close. From the log-in screen the dialog stays open and then shows `supportMsgOrDebugBundle` "Reach out or send a debug bundle to {{ email }}" and the view button (`:30-80`).
- Result toast: `Debug Bundle Created` with `findDebugBundleInFinder_macosx` "A Finder window should have opened with the debug bundle selected. Reveal in Finder" ("... Reveal in Finder" is a link), or red `Debug Bundle Failed` (`UI/common/debugBundleHook.tsx:11-37`).
- Handheld adds `shareLatestDebugBundle` "Share Bundle", `emailLatestDebugBundle` "Email Bundle", `emailServiceUnavailable` "Email isn't configured on your device." (`UI/components/DebugBundle.tsx:173-184`).

### SC-56 About

- Centre: app icon 120 px; word mark; version line: the source version, plus a green check and "(latest version)" or a yellow warning and "(update available: v{{ version }})"; a spinner while the check runs; a red error text if the check fails; button `checkForUpdates` "Check for updates" or `installUpdate` "Install update" (`UI/views/About.tsx:49-76,107-125`).
- The screen checks for an update when it opens, if none is known (`:41-46`). The app also checks at start when online (`UI/App.tsx:337-341`). The updater has automatic checks each 6 h (`APP/Info.plist`, `SUEnableAutomaticChecks`, `SUScheduledCheckInterval` 21600).
- Bottom: `copyright` "© 2026 Sovereign Engineering Inc. All rights reserved."; "visit obscura.com"; links `openSourceLicenses` "Open Source Licenses" and `tosAndPrivacyPolicy` "Terms of Service and Privacy Policy"; `WGTrademark` "WireGuard® is a registered trademark of Jason A. Donenfeld." (`UI/views/About.tsx:83-99`).
- Five clicks on the version text open the Developer view (`:29-39,60`).

### SC-57 Open source licences dialog

- Title `openSourceLicenses` "Open Source Licenses", large, centred; bar loader while it loads (`UI/views/About.tsx:85-91`).
- `licensesOverview` "Overview of Licenses": list "{name} ({count})". `fullLicenseTexts` "Full License Texts": accordion rows "{name} - {packages}"; open: `Packages` with links and versions, then the licence text (`UI/components/Licenses.tsx:33-68`).

### SC-58 Apps (vendor promotion)

- Left: `apps-onTheGo` "Use Obscura on the go" (26 px), `apps-scanQRCode` "Connect to Obscura wherever you are. Click or scan below to download our mobile apps.", two cards, each with a QR code (114 px) and a store badge: `https://obscura.com/download/ios/` and `https://obscura.com/download/android/`. Right: two phone pictures and a hat figure; a pixel accent behind. Narrow: one column (`UI/views/Apps.tsx:14-55`, `UI/views/AppsView.module.css:1-137`, `UI/common/links.ts:6-7`).

### SC-59 Developer view

- Fixed English. "Developer View"; accordions "App Status", "OsStatus", "Build Time Info" (raw JSON; the app status holds the account ID); state lines; "Reset app UserDefaults"; "Set Backend URL" (choice list with "+ new"); "Set Alternate API Host"; "Set Relay SNI"; "Traffic Stats" (each 1 s); "Send Command" (raw JSON to the core, "Run"); "setInNewAccountFlow"; "Local Storage" and delete key; "kill tunnel manager process"; "Simulate error boundary reset"; "Show error notification" (`UI/views/DeveloperView.tsx:36-149`, `UI/components/DevSetApiUrl.tsx:8-51`, `UI/components/DevSendCommand.tsx:5-47`).

## Part K. Notifications and behaviour

### SC-60 macOS system notifications

| Title | Body | When | Source |
|---|---|---|---|
| "Automatic connect failed" | "Could not connect automatically at launch." | auto connect could not start | `APP/app_state.swift:81-91` |
| "Obscura VPN tunnel stopped" | "Tunnel was disabled by another VPN app." | another VPN took over | `NE/PacketTunnelProvider.swift:150-167` |
| "Error Creating Debug Bundle" | error text | debug bundle from the menu failed | `APP/StatusItem/StatusMenu.swift:328-339` |
| "Tunnel failed to connect" | "Your account has expired." or "An error occurred while connecting to the tunnel." | function exists; no caller found | `APP/Notifications.swift:44-55` |

- The app asks for notification permission before the first notification; banners show also when the app has the focus (`APP/Notifications.swift:13-42`, `APP/macOS/ClientApp.swift:310-318`).
- No "connected" or "disconnected" notification: not found.

### SC-61 In-window toasts

| Title key | Colour, duration | Cause |
|---|---|---|
| `Error Connecting` | red, stays | connect command failed (`UI/App.tsx:91-93`) |
| `Error` | red, 15 s | connect error in the status (`UI/App.tsx:127-140`) |
| `errorFetchingStatus` "Error Fetching Status" | red, stays | `getStatus` failed (`UI/App.tsx:198-199`) |
| `errorFetchingOsStatus` "Error Fetching OsStatus" | red, default time | `getOsStatus` failed (`UI/App.tsx:220`) |
| `navigationFailed` "Navigation Failed" | red | section change failed (`UI/App.tsx:292`) |
| `connectingToCity` "Now connecting to {{ city }}" | yellow 15 s, then green 1 s | exit change (SC-34) |
| `Error` / `InternalError` "An unexpected error has occurred. Please consider sending a Debug Bundle" | red | city missing (SC-21) |
| `failedToFetchExitServers` "Failed to fetch exit servers" | red | SC-35 |
| `Error Logging In`, `Error` | red | SC-14 |
| `logOutFailed` "Failed to log out", `deleteAccountFailed` "Failed to delete account", `Account Error` | default or red | SC-15, SC-37, SC-40 |
| `Success` / `Failed` | green / red | login item (SC-49) |
| `Error` | red | disconnect or key rotation failed |
| `Debug Bundle Created` / `Failed` | default / red | SC-55 |

- Position and default duration are library defaults (`UI/components/Mantine.tsx:112`).

### SC-62 VPN error texts

- A connect error code `c` shows `vpnError-c` (on macOS `vpnError-c_macosx` if it exists) (`UI/components/VpnErrorFmt.tsx:4-9`).
- Codes from the core: `accountExpired, apiError, apiRateLimitExceeded, apiUnreachable, invalidAccountId, noInternet, noLongerSupported, noRelay, noSlotsLeft, notLoggedIn, other` (`CORE/errors.rs:22-38`). From the Swift app: `deviceOffline` and `other` (`SH/StringError.swift:9-16`, `APP/app_state.swift:244-246`). A function that would give `noNetworkAvailable` has no caller (`APP/app_state.swift:381-403`).
- A failed command code `c` shows `ipcError-c` (`UI/bridge/commands.ts:37-49`, `CORE/manager_cmd.rs:46-58`).

### SC-63 Connect at launch, login, quit, close

- Login item: asked once at the first start; a switch in Settings (SC-10, SC-49). A login start shows no window (SC-3).
- Auto connect runs in the app at each launch when the switch is on: wait for the internet, then 0.2 s (2 s more with strict mode), then connect to the last used selector (Quick Connect or the location). It stops if the switch goes off or a tunnel is already on. It tries again until the tunnel starts (`APP/app_state.swift:54-101`).
- Close window or Command-Q: the app and the tunnel stay (SC-3). "Quit and Disconnect" is the only disconnect-and-quit path in the UI (SC-43).

### SC-64 Refresh periods

| Data | Period | Source |
|---|---|---|
| App and OS status | long poll (push) | `UI/App.tsx:184-225` |
| Account | 12 h; 60 s in new-account flow; 3 s while a store payment processes; none while offline or logged out; on screen open; at expiry | `UI/App.tsx:309-319` |
| Retry after a load error | random delay up to 0.5 s x 2^n, max 60 s | `UI/common/useLoadable.ts:22-41` |
| Service status (trial, promotion) | once at UI start | `UI/App.tsx:252-257` |
| Exit list | 60 s on Location and in the selector, 1 h for the screen title and the status menu | `UI/views/ConnectionView.tsx:58-60,437-439`, `UI/views/LocationView.tsx:40-42` |
| Traffic stats | 1 s | `UI/views/LocationView.tsx:406-410`, `APP/StatusItem/StatusMenu.swift:232-233` |

### SC-65 Defaults, and what log out resets

- Defaults: auto connect off; DNS = Obscura, no blocks; all experimental switches off; theme System; open at login only if the user answers "Yes" (SC-10, SC-49 to SC-51).
- Log out resets all core settings (pins, last exit, DNS, blocks, flags, auto connect). It keeps the API URL, a list of old account IDs and the new-account flag (`CORE/client_state.rs:208-238`). It does not reset the theme, the login item or the strict mode profile (stored by the app and the OS).

## Part L. Defects of the official UI (do not copy)

### SC-66 Defects found while reading

1. Unpin removes each pin with the same city code in any country: the test compares a value with itself (`UI/views/LocationView.tsx:77-80`).
2. The "Cancel" button next to the selector calls connect, not disconnect, while "Reconnecting" or "Changing Locations" (`UI/views/ConnectionView.tsx:605,614-621`).
3. The Location screen shows "No exit servers found" while the list loads (`UI/views/LocationView.tsx:96,180`).
4. The "expires soon" limits differ: fewer than 10 days (account card), 10 days or less (menu), 3 days for red in the sidebar but 5 days on the card (`UI/views/AccountView.tsx:105-106,131`, `SH/Account.swift:52-57`, `APP/ContentView.swift:134-149`).
5. The log-out text says "not connected" while a tunnel is still connecting (`UI/views/AccountView.tsx:83`).
6. The account number goes into browser URLs for payment and WireGuard pages, and AutoFill can save it from the log-in field (`UI/common/accountUtils.ts:138-148`, `UI/views/LogInView.tsx:388`).
7. Many texts are not in `en.json`: the sidebar, the status menu, the start views, the notifications, "Account Number", "Blind Relay", "pin exit", "unpin exit", "Obscura VPN" (sources above).
8. The string `account-ExpiresOn_0` "Your account wil expire today, {{ endDate }}." has the typo "wil" (`UI/translations/en.json:16`). The macOS screens do not reach it (SC-38).

## Not found

- Latency, load or capacity marks; "fastest" or "recommended" server; country-level connect; favourites other than pins.
- Sleep, wake or network-change screens; a "connected" notification.
- "Reduce motion" or other accessibility options in the UI code.
- A macOS LAN switch, split tunnel, or per-app rules.
- A confirmation before disconnect or quit.

## Appendix A: every string of `UI/translations/en.json`

436 keys. "Line" is the line in `en.json`. "Used at" paths are below `UI/`. "no use found" means that no UI source file shows the key. `<0>`, `<1>` and `<b>` mark a link or bold part. `{{ x }}` is a value. Suffixes `_one`, `_other`, `_0`, `_macosx`, `_iphoneos` are plural or platform variants.

| Key | English text | Line | Used at |
|---|---|---|---|
| `About` | `About` | 2 | no use found |
| `Account` | `Account` | 3 | no use found |
| `Account Error` | `Account Error` | 4 | views/AccountView.tsx:402; components/PaymentManagementSheet.tsx:180,265 (toast title) |
| `Account ID` | `Account ID` | 5 | components/PaymentManagementSheet.tsx:309 |
| `Account is active` | `Account is active` | 6 | views/AccountView.tsx:259 |
| `account-DaysUntilExpiry_one` | `{{ count }} day until expiry` | 7 | views/AccountView.tsx:346 |
| `account-DaysUntilExpiry_other` | `{{ count }} days until expiry` | 8 | views/AccountView.tsx:346 |
| `account-Expired` | `Your account has expired` | 9 | common/accountPaymentState.ts:82; views/AccountView.tsx:217 |
| `account-ExpiredPaymentFailed` | `Account expired due to failed payment` | 10 | common/accountPaymentState.ts:82; views/AccountView.tsx:232 |
| `account-ExpiresInHours` | `Your account expires in {{ count }} hour on {{ endDate }}.` | 11 | views/AccountView.tsx:338 |
| `account-ExpiresInHours_other` | `Your account expires in {{ count }} hours on {{ endDate }}.` | 12 | views/AccountView.tsx:338 |
| `account-ExpiresInMinutes` | `Your account expires in {{ count }} minute on {{ endDate }}.` | 13 | views/AccountView.tsx:330 |
| `account-ExpiresInMinutes_other` | `Your account expires in {{ count }} minutes on {{ endDate }}.` | 14 | views/AccountView.tsx:330 |
| `account-ExpiresOn` | `Your account will expire in {{ count }} day on <0>{{ endDate }}</0>.` | 15 | views/AccountView.tsx:277 |
| `account-ExpiresOn_0` | `Your account wil expire today, <0>{{ endDate }}</0>.` | 16 | views/AccountView.tsx:277 |
| `account-ExpiresOn_other` | `Your account will expire in {{ count }} days on <0>{{ endDate }}</0>.` | 17 | views/AccountView.tsx:277 |
| `account-ExpiresSoon` | `Your account expires soon on {{ endDate }}.` | 18 | views/AccountView.tsx:347 |
| `account-ExpiresVerySoon` | `Your account expires very soon on {{ endDate }}.` | 19 | views/AccountView.tsx:347 |
| `account-ExtraCredit_one` | `You have {{ count }} month of extra credit once your subscription ends!` | 20 | views/AccountView.tsx:181 |
| `account-ExtraCredit_other` | `You have {{ count }} months of extra credit once your subscription ends!` | 21 | views/AccountView.tsx:181 |
| `account-FreeTrial` | `Free Trial` | 22 | views/AccountView.tsx:248 |
| `account-FreeTrialEndsOn` | `You're on a free trial until {{ endDate }}. Top-up or subscribe to keep using Obscura after it ends.` | 23 | views/AccountView.tsx:249 |
| `account-HoursUntilExpiry_one` | `{{ count }} hour until expiry` | 24 | views/AccountView.tsx:337 |
| `account-HoursUntilExpiry_other` | `{{ count }} hours until expiry` | 25 | views/AccountView.tsx:337 |
| `account-InfoUnavailable` | `Account Info Unavailable` | 26 | components/PaymentManagementSheet.tsx:70; views/AccountView.tsx:148 |
| `account-loading` | `Loading account information...` | 27 | components/PaymentManagementSheet.tsx:65 |
| `account-MinutesUntilExpiry_one` | `{{ count }} minute until expiry` | 28 | views/AccountView.tsx:329 |
| `account-MinutesUntilExpiry_other` | `{{ count }} minutes until expiry` | 29 | views/AccountView.tsx:329 |
| `account-NotStarted` | `Top-up or subscribe to start using Obscura` | 30 | common/accountPaymentState.ts:79; views/AccountView.tsx:205 |
| `account-PaidUp` | `Paid Up` | 31 | views/AccountView.tsx:276 |
| `account-PaymentFailed` | `Your subscription wasn't charged successfully.` | 32 | views/AccountView.tsx:235 |
| `account-ReferralBonus` | `You've got a referral! Top-up or subscribe and get a second month for free!` | 33 | common/accountPaymentState.ts:79; views/AccountView.tsx:206 |
| `account-SubscriptionActive` | `Subscription Active` | 34 | views/AccountView.tsx:177 |
| `account-SubscriptionCanceled` | `Subscription Canceled` | 35 | views/AccountView.tsx:194 |
| `account-SubscriptionCanceledSubtitle` | `You've canceled your subscription. Your account will remain active until {{ endDate }}. Top-up or re-activate your subscription to avoid interruptions.` | 36 | views/AccountView.tsx:195 |
| `account-SubscriptionPending` | `You have a pending subscription which will start automatically once your topped-up time runs out.` | 37 | views/AccountView.tsx:161 |
| `account-SubscriptionRenewsOn` | `Your subscription will renew automatically in {{ count }} day on {{ endDate }}.` | 38 | views/AccountView.tsx:180 |
| `account-SubscriptionRenewsOn_0` | `Your subscription will renew automatically today, {{ endDate }}.` | 39 | views/AccountView.tsx:180 |
| `account-SubscriptionRenewsOn_other` | `Your subscription will renew automatically in {{ count }} days on {{ endDate }}.` | 40 | views/AccountView.tsx:180 |
| `account-UpdatePaymentMethod` | `Please update your payment method via the {{ store }} to continue your subscription.` | 41 | views/AccountView.tsx:225,227 |
| `account-UsingTopUp` | `Using top-up until {{ endDate }}` | 42 | views/AccountView.tsx:160 |
| `accountIdError-invalidChecksum` | `Mistyped Account Number` | 43 | common/accountUtils.ts:94-96 (built from the error code) |
| `accountIdError-tooLong` | `Account Number is too long (should be 20)` | 44 | common/accountUtils.ts:94-96 (built from the error code) |
| `accountIdError-tooShort` | `Account Number is too short (should be 20)` | 45 | common/accountUtils.ts:94-96 (built from the error code) |
| `accountManagement` | `Account Management` | 46 | components/PaymentManagementSheet.tsx:50 |
| `accountNumberStoredConfirmation` | `Please confirm that you have stored your account number somewhere secure` | 47 | views/LogInView.tsx:211 |
| `Active` | `Active` | 48 | components/PaymentManagementSheet.tsx:310 |
| `androidPrivateDnsAlert` | `Android's Private DNS is turned on, this overrides Obscura's DNS settings.` | 49 | views/Settings.tsx:89 |
| `App Store` | `App Store` | 50 | components/PaymentManagementSheet.tsx:346; views/AccountView.tsx:225 |
| `Appearance` | `Appearance` | 51 | views/Settings.tsx:259 |
| `appleStatus-active` | `Active` | 52 | components/PaymentManagementSheet.tsx:432-447 (handheld only) |
| `appleStatus-billingRetry` | `Billing Retry` | 53 | components/PaymentManagementSheet.tsx:432-447 (handheld only) |
| `appleStatus-expired` | `Expired` | 54 | components/PaymentManagementSheet.tsx:432-447 (handheld only) |
| `appleStatus-gracePeriod` | `Grace Period` | 55 | components/PaymentManagementSheet.tsx:432-447 (handheld only) |
| `appleStatus-revoked` | `Revoked` | 56 | components/PaymentManagementSheet.tsx:432-447 (handheld only) |
| `appleStatus-unknown` | `Unknown` | 57 | components/PaymentManagementSheet.tsx:432-447 (handheld only) |
| `apps-onTheGo` | `Use Obscura on the go` | 58 | views/Apps.tsx:23 |
| `apps-scanQRCode` | `Connect to Obscura wherever you are. Click or scan below to download our mobile apps.` | 59 | views/Apps.tsx:24 |
| `Auto-Renewal` | `Auto-Renewal` | 60 | components/PaymentManagementSheet.tsx:347,368 |
| `autoConnectStartup` | `Automatically connect at launch` | 61 | views/Settings.tsx:159 |
| `autoConnectStartup-behavior` | `If you last chose "Quick Connect", Obscura will "Quick Connect" at next launch. If you last chose a specific location, Obscura will connect to that location at next launch.` | 62 | views/Settings.tsx:159 |
| `Available Locations` | `Available Locations` | 63 | views/LocationView.tsx:184 |
| `busyConnection` | `Connection is Busy` | 64 | views/LocationView.tsx:347 |
| `Cancel` | `Cancel` | 65 | views/ConnectionView.tsx:605,623; views/AccountView.tsx:85 |
| `Cancel Connecting` | `Cancel Connecting` | 66 | views/ConnectionView.tsx:165; views/LocationView.tsx:337 |
| `cancelAtEnd` | `Cancel at Period End` | 67 | components/PaymentManagementSheet.tsx:331 |
| `cancelSignUp` | `I have an Account ID already` | 68 | no use found |
| `Changing Locations` | `Changing Locations` | 69 | t(connectionInProgress): ConnectionView.tsx:178; LocationView.tsx:314,338 |
| `checkForUpdates` | `Check for updates` | 70 | views/About.tsx:73 |
| `checkMyConnection` | `Check my Connection` | 71 | views/ConnectionView.tsx:135 |
| `clickToConnect` | `Click to connect` | 72 | views/ConnectionView.tsx:656; views/LocationView.tsx:239 |
| `Confirmation` | `Confirmation` | 73 | components/ConfirmationDialog.tsx:30,42 |
| `Connect` | `Connect` | 74 | views/ConnectionView.tsx:605,623 (t(buttonText)) |
| `Connected` | `Connected` | 75 | views/ConnectionView.tsx:653; views/LocationView.tsx:252 |
| `connectedTo` | `Connected to` | 76 | views/ConnectionView.tsx:587 |
| `connectedToLocation` | `Connected to {{ location }}` | 77 | views/LocationView.tsx:318 |
| `connectedToObscura` | `Connected to Obscura` | 78 | views/ConnectionView.tsx:102 |
| `ConnectFailed` | `Failed to connect` | 79 | no use found |
| `Connecting` | `Connecting` | 80 | t(connectionInProgress): ConnectionView.tsx:178; LocationView.tsx:314,338 |
| `connectingTo` | `Connecting to {{ location }}` | 81 | views/ConnectionView.tsx:95 |
| `connectingToCity` | `Now connecting to {{ city }}` | 82 | views/LocationView.tsx:56 |
| `Connection` | `Connection` | 83 | no use found |
| `connectToEnjoy` | `Connect to enjoy seamless privacy protection` | 84 | views/ConnectionView.tsx:114 |
| `connectToInternet` | `Connect to the internet to enable Obscura` | 85 | views/ConnectionView.tsx:112; views/LocationView.tsx:328 |
| `ConnectWithUs` | `Connect with us via` | 86 | components/Socials.tsx:12 |
| `contactUsText` | `If you have any questions or requests, feel free to send an email to {{ email }}` | 87 | no use found |
| `ContinentAF` | `Africa` | 88 | LocationView.tsx:164; ConnectionView.tsx:717 (t(`Continent..`)) |
| `ContinentAN` | `Antarctica` | 89 | LocationView.tsx:164; ConnectionView.tsx:717 (t(`Continent..`)) |
| `ContinentAS` | `Asia` | 90 | LocationView.tsx:164; ConnectionView.tsx:717 (t(`Continent..`)) |
| `ContinentEU` | `Europe` | 91 | LocationView.tsx:164; ConnectionView.tsx:717 (t(`Continent..`)) |
| `ContinentNA` | `North America` | 92 | LocationView.tsx:164; ConnectionView.tsx:717 (t(`Continent..`)) |
| `ContinentOC` | `Oceania` | 93 | LocationView.tsx:164; ConnectionView.tsx:717 (t(`Continent..`)) |
| `ContinentSA` | `Latin America` | 94 | LocationView.tsx:164; ConnectionView.tsx:717 (t(`Continent..`)) |
| `Continue` | `Continue` | 95 | components/DebugBundle.tsx:62 |
| `Continue to payment` | `Continue to payment` | 96 | views/LogInView.tsx:220,226 |
| `continueUsingObscura` | `Top-up or subscribe to continue using Obscura.` | 97 | common/accountPaymentState.ts:83; views/AccountView.tsx:218,223,300 |
| `Copied Account Number` | `Copied Account Number` | 98 | views/LogInView.tsx:243 |
| `copiedUrl` | `Copied!` | 99 | no use found |
| `Copy` | `Copy` | 100 | components/AccountNumberSection.tsx:59 |
| `copy account number` | `copy account number` | 101 | components/AccountNumberSection.tsx:32,56 |
| `Copy Account Number` | `Copy Account Number` | 102 | views/LogInView.tsx:243 |
| `copyPubKey` | `Copy public key` | 103 | no use found |
| `copyright` | `© 2026 Sovereign Engineering Inc. All rights reserved.` | 104 | views/About.tsx:84 |
| `Create an Account` | `Create an Account` | 105 | views/LogInView.tsx:138 |
| `createDebugBundle` | `Create Debug Bundle` | 106 | components/DebugBundle.tsx:107 |
| `createDebugBundleInProgress` | `This will take a few minutes.` | 107 | components/DebugBundle.tsx:45 |
| `currentSession` | `Current Session` | 108 | views/LocationView.tsx:414 |
| `daemonStatusFailed` | `Could not get daemon status` | 109 | no use found |
| `daemonStatusStreamRecheck` | `Will recheck daemon status in 5 minutes` | 110 | no use found |
| `Dark` | `Dark` | 111 | views/Settings.tsx:419,271 |
| `Debug Bundle` | `Debug Bundle` | 112 | components/DebugBundle.tsx:50 |
| `Debug Bundle Created` | `Debug Bundle Created` | 113 | common/debugBundleHook.tsx:22 |
| `Debug Bundle Failed` | `Debug Bundle Failed` | 114 | common/debugBundleHook.tsx:31 |
| `debugBundleFeedbackLabel` | `Feedback` | 115 | components/DebugBundle.tsx:54 |
| `debugBundleFeedbackPrompt` | `Please describe the issue you are experiencing` | 116 | components/DebugBundle.tsx:55 |
| `deleteAccount` | `Delete Account` | 117 | views/AccountView.tsx:443 |
| `deleteAccountConfirmationAppleSubscription` | `You must manually cancel your Apple subscription.` | 118 | views/AccountView.tsx:75 |
| `deleteAccountConfirmationCredit` | `You will lose your existing credit.` | 119 | views/AccountView.tsx:74 |
| `deleteAccountConfirmationEnd` | `If you log in again, a new account will be created with the same ID.` | 120 | views/AccountView.tsx:76 |
| `deleteAccountConfirmationStart` | `Account deletion is permanent.` | 121 | views/AccountView.tsx:73 |
| `deleteAccountFailed` | `Failed to delete account` | 122 | views/AccountView.tsx:62 |
| `Developer` | `Developer` | 123 | no use found |
| `Disabled` | `Disabled` | 124 | components/PaymentManagementSheet.tsx:347,368 |
| `Disconnect` | `Disconnect` | 125 | views/ConnectionView.tsx:605,623; views/LocationView.tsx:339 |
| `disconnected` | `Disconnected` | 126 | views/AccountView.tsx:83; views/ConnectionView.tsx:103 |
| `Disconnected` | `Disconnected` | 127 | views/LocationView.tsx:319 |
| `DisconnectFailed` | `Failed to disconnect` | 128 | no use found |
| `Disconnecting` | `Disconnecting` | 129 | ConnectionView.tsx:99; LocationView.tsx:314,338 |
| `Dismiss` | `Dismiss` | 130 | views/LocationView.tsx:519 |
| `dnsBlockAds` | `Block ads` | 131 | views/Settings.tsx:53 |
| `dnsBlockAdult` | `Block adult content` | 132 | views/Settings.tsx:57 |
| `dnsBlockGambling` | `Block gambling` | 133 | views/Settings.tsx:56 |
| `dnsBlockMalware` | `Block malware` | 134 | views/Settings.tsx:55 |
| `dnsBlockSocialMedia` | `Block social media` | 135 | views/Settings.tsx:58 |
| `dnsBlockTrackers` | `Block trackers` | 136 | views/Settings.tsx:54 |
| `dnsModeObscura` | `Use Obscura DNS` | 137 | views/Settings.tsx:75 |
| `dnsModeSystemApple` | `Use installed custom system DNS profile` | 138 | views/Settings.tsx:79 |
| `dnsModeSystemDescription` | `If you have a custom system DNS profile installed (e.g. NextDNS), enabling this option will make your connections use the custom DNS profile instead of Obscura's default DNS servers.` | 139 | views/Settings.tsx:80 |
| `dnsModeSystemLinux` | `Use system DNS` | 140 | views/Settings.tsx:79 |
| `dnsSetting` | `DNS Settings` | 141 | views/Settings.tsx:67 |
| `dnsSettingHelp` | `Learn more about DNS settings` | 142 | views/Settings.tsx:68 |
| `Done` | `Done` | 143 | views/LogInView.tsx:265 |
| `downgradeAvailable` | `Version {{ VERSION }} has been yanked. Please downgrade to v{{ v }}.` | 144 | no use found |
| `emailBodyIntro` | `Please describe the problem you're seeing and what you expected to happen below` | 145 | common/useMailto.ts:13,14; components/DebugBundle.tsx:181 |
| `emailLatestDebugBundle` | `Email Bundle` | 146 | components/DebugBundle.tsx:182 |
| `emailServiceUnavailable` | `Email isn't configured on your device.` | 147 | components/DebugBundle.tsx:184 |
| `emailSubject` | `Help needed for Obscura VPN ({{ platform }}, {{ version }})` | 148 | common/useMailto.ts:16; components/DebugBundle.tsx:181 |
| `Enabled` | `Enabled` | 149 | components/PaymentManagementSheet.tsx:347,368 |
| `enjoyObscura` | `Enjoy the free and open internet!` | 150 | views/ConnectionView.tsx:109 |
| `Error` | `Error` | 151 | App.tsx:135; bridge/commands.ts:181,374; views/ConnectionView.tsx:558; views/LogInView.tsx:66; views/Settings.tsx:182 |
| `Error Connecting` | `Error Connecting` | 152 | App.tsx:93 |
| `Error Logging In` | `Error Logging In` | 153 | views/LogInView.tsx:88 |
| `errorFetchingOsStatus` | `Error Fetching OsStatus` | 154 | App.tsx:220,244 |
| `errorFetchingStatus` | `Error Fetching Status` | 155 | App.tsx:199 |
| `exitInfoLoading` | `Exit info loading` | 156 | views/LocationView.tsx:397 |
| `exitPubKeyTooltip` | `Matches published key for` | 157 | views/LocationView.tsx:535 |
| `exitServerFetchResolution` | `Make sure you are connected to the internet then try again.` | 158 | views/LocationView.tsx:279 |
| `experiencingIssues` | `Experiencing issues? <0></0><1>Submit a debug bundle</1>` | 159 | components/DebugBundle.tsx:89,99 |
| `Experimental` | `Experimental` | 160 | views/Settings.tsx:234 |
| `Expiration` | `Expiration` | 161 | no use found |
| `Expiration Date` | `Expiration Date` | 162 | components/PaymentManagementSheet.tsx:318 |
| `Failed` | `Failed` | 163 | views/Settings.tsx:125,142 |
| `failedToFetchExitServers` | `Failed to fetch exit servers` | 164 | views/LocationView.tsx:282,283 |
| `featureFlag-forceSmallMtu-Description` | `Assume the underlying network has a small MTU. This may help on networks with MTU issues.` | 165 | views/Settings.tsx:376-414 (built from the flag key) |
| `featureFlag-forceSmallMtu-Label` | `Small MTU compatibility` | 166 | views/Settings.tsx:376-414 (built from the flag key) |
| `featureFlag-forceSmallMtu-Warning` | `This may slightly reduce speed and reliability` | 167 | views/Settings.tsx:376-414 (built from the flag key) |
| `featureFlag-killSwitch-Description` | `A kill switch automatically blocks all internet traffic if the VPN connection drops unexpectedly, preventing data leaks and ensuring your IP address remains hidden until the connection is restored.` | 168 | views/Settings.tsx:376-414 (built from the flag key) |
| `featureFlag-killSwitch-Label` | `On demand kill switch` | 169 | views/Settings.tsx:376-414 (built from the flag key) |
| `featureFlag-postQuantumTunnel-Description` | `Add an extra key exchange using post-quantum algorithms to the exit tunnel, protecting recorded traffic against future breaks in elliptic-curve cryptography. Connecting takes slightly longer.` | 170 | views/Settings.tsx:376-414 (built from the flag key) |
| `featureFlag-postQuantumTunnel-Label` | `Post-quantum tunnel` | 171 | views/Settings.tsx:376-414 (built from the flag key) |
| `featureFlag-quicFramePadding-BandwidthWarning` | `Enabling this feature may slightly increase bandwidth usage` | 172 | views/Settings.tsx:376-414 (built from the flag key) |
| `featureFlag-quicFramePadding-Description` | `Make network packets a uniform size to mitigate against size-based packet correlation by global network observers.` | 173 | views/Settings.tsx:376-414 (built from the flag key) |
| `featureFlag-quicFramePadding-Label` | `Enable packet padding` | 174 | views/Settings.tsx:376-414 (built from the flag key) |
| `featureFlag-tcpTlsTunnel-BandwidthWarning` | `This may reduce performance and slightly increase bandwidth usage` | 175 | views/Settings.tsx:376-414 (built from the flag key) |
| `featureFlag-tcpTlsTunnel-Description` | `Use TCP/TLS instead of QUIC (which is UDP-based) for the tunnel to Obscura servers. This may allow you to use Obscura on networks that restrict UDP traffic.` | 176 | views/Settings.tsx:376-414 (built from the flag key) |
| `featureFlag-tcpTlsTunnel-Label` | `Use TCP/TLS tunnel` | 177 | views/Settings.tsx:376-414 (built from the flag key) |
| `findDebugBundleInFinder` | `A window of the folder containing the debug bundle should have opened. <0>Open containing folder</0>` | 178 | common/debugBundleHook.tsx:23 (other platforms) |
| `findDebugBundleInFinder_macosx` | `A Finder window should have opened with the debug bundle selected. <0>Reveal in Finder</0>` | 179 | common/debugBundleHook.tsx:23 (macOS) |
| `findDebugBundleInFinder_windows` | `A File Explorer window should have opened with the debug bundle selected. <0>Reveal in File Explorer</0>` | 180 | common/debugBundleHook.tsx:23 (Windows) |
| `footerAlpha` | `Thanks for trying out the Alpha` | 181 | no use found |
| `fullLicenseTexts` | `Full License Texts` | 182 | components/Licenses.tsx:45 |
| `fundYourAccount` | `Fund Your Account` | 183 | no use found |
| `General` | `General` | 184 | views/Settings.tsx:152 |
| `googleStatus-active` | `Active` | 185 | components/PaymentManagementSheet.tsx:449-466 (handheld only) |
| `googleStatus-canceled` | `Canceled` | 186 | components/PaymentManagementSheet.tsx:449-466 (handheld only) |
| `googleStatus-expired` | `Expired` | 187 | components/PaymentManagementSheet.tsx:449-466 (handheld only) |
| `googleStatus-inGracePeriod` | `Grace Period` | 188 | components/PaymentManagementSheet.tsx:449-466 (handheld only) |
| `googleStatus-onHold` | `On Hold` | 189 | components/PaymentManagementSheet.tsx:449-466 (handheld only) |
| `googleStatus-paused` | `Paused` | 190 | components/PaymentManagementSheet.tsx:449-466 (handheld only) |
| `googleStatus-unknown` | `Unknown` | 191 | components/PaymentManagementSheet.tsx:449-466 (handheld only) |
| `Have a promo code?` | `Have a promo code?` | 192 | components/PaymentManagementSheet.tsx:220,292 |
| `havingTrouble` | `Having trouble?` | 193 | components/DebugBundle.tsx:117; views/HelpView.tsx:20 |
| `Help` | `Help` | 194 | no use found |
| `Hide` | `Hide` | 195 | components/AccountNumberSection.tsx:67 |
| `hide account number` | `hide account number` | 196 | components/AccountNumberSection.tsx:27,64 |
| `IMPORTANT NOTICE_one` | `IMPORTANT NOTICES` | 197 | no use found |
| `IMPORTANT NOTICE_other` | `IMPORTANT NOTICES` | 198 | no use found |
| `Inactive` | `Inactive` | 199 | components/PaymentManagementSheet.tsx:310 |
| `installingUpdate` | `Installing update v{{ v }}` | 200 | no use found |
| `installUpdate` | `Install update` | 201 | views/About.tsx:71 |
| `InternalError` | `An unexpected error has occurred. Please consider sending a Debug Bundle` | 202 | views/ConnectionView.tsx:559 |
| `Internet` | `Internet` | 203 | views/ConnectionView.tsx:248 |
| `ipcError-apiAssociateAccountConflict` | `This subscription is already associated with another account.` | 204 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-apiError` | `API request failed. Please make sure you are connected to the internet and no other VPN or firewall is running.` | 205 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-apiInvalidAccountId` | `Account Number is invalid` | 206 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-apiNoLongerSupported` | `This client is too old, please update to the latest version for this functionality.` | 207 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-apiRateLimitExceeded` | `API rate-limit exceeded. Please try again later.` | 208 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-apiSaleNotFound` | `Invalid promo code.` | 209 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-apiSignupLimitExceeded` | `Sign up limit exceeded. Please try again in a few hours.` | 210 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-apiUnreachable` | `Unable to connect to the Obscura API. You may be offline or something is interfering with your connection.` | 211 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-configSaveError` | `Could not save config` | 212 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-debugBundleInProgress` | `A debug bundle is already being created. Please wait for it to finish.` | 213 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-errorUnsupportedOnOS` | `Unexpectedly tried to do something unsupported on the current OS. Please consider sending us a Debug Bundle.` | 214 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-failedToAssociateAccount` | `Failed to associate Apple account with Obscura account` | 215 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-linuxFix-addOperatorFailed` | `Authorizing this user failed.` | 216 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-linuxFix-authorizationDenied` | `Authorization failed.` | 217 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-linuxFix-authorizationDismissed` | `The authorization prompt was dismissed.` | 218 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-linuxFix-pkexecUnavailable` | `Could not show an authorization prompt.` | 219 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-linuxFix-serviceEnableAndRestartFailed` | `Enabling and restarting the Obscura VPN service failed.` | 220 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-linuxFix-serviceRestartFailed` | `Restarting the Obscura VPN service failed.` | 221 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-linuxFix-serviceStartFailed` | `The Obscura VPN service failed to start.` | 222 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-linuxFix-serviceStartTimeout` | `The Obscura VPN service did not become active in time.` | 223 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-linuxFix-usernameUnknown` | `Could not determine the current username.` | 224 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-linuxIpc-insufficientPermissions` | `Not authorized to control the Obscura VPN service.` | 225 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-linuxIpc-noListener` | `The Obscura VPN service is not running.` | 226 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-linuxIpc-versionMismatch` | `The running Obscura VPN service does not match the app version.` | 227 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-notLoggedIn` | `Not logged in. Please log in and try again.` | 228 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-other` | `An unexpected error occurred. Please consider sending us a Debug Bundle.` | 229 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-playServicesDisabled` | `Play Services is disabled. Please enable Play Services and try again.` | 230 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-playServicesMissing` | `Play Services is missing.` | 231 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-playServicesUpdateRequired` | `Play Services requires an update. Please update Play Services and try again.` | 232 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-playServicesUpdating` | `Play Services is currently updating. Please wait for the update to finish and try again.` | 233 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-purchaseFailed` | `Failed to initiate purchase. Are you connected to the internet?` | 234 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-purchaseFailedAlreadyOwned` | `Failed to initiate purchase. You're already subscribed!` | 235 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-updaterFailedToCheck` | `Failed to check for updates` | 236 | bridge/commands.ts:46-48 (built from the error code) |
| `ipcError-updaterFailedToStartInstall` | `Failed to initiate update. Is one in progress already?` | 237 | bridge/commands.ts:46-48 (built from the error code) |
| `lastChosen` | `Last chosen` | 238 | views/ConnectionView.tsx:521,659; views/LocationView.tsx:130,253 |
| `latestVersion` | `latest version` | 239 | views/About.tsx:61 |
| `legalNotice` | `By creating an account, you agree to our <0>Terms of Service and Privacy Policy</0>.` | 240 | views/LogInView.tsx:134 |
| `licensesOverview` | `Overview of Licenses` | 241 | components/Licenses.tsx:39 |
| `Light` | `Light` | 242 | views/Settings.tsx:418,271 |
| `linuxService-appVersion` | `App Version` | 243 | views/LinuxServiceDegraded.tsx (Linux only) |
| `linuxService-authorizeButton` | `Authorize this user` | 244 | views/LinuxServiceDegraded.tsx (Linux only) |
| `linuxService-copyCommand` | `copy command` | 245 | views/LinuxServiceDegraded.tsx (Linux only) |
| `linuxService-enableAndStartButton` | `Enable and start service` | 246 | views/LinuxServiceDegraded.tsx (Linux only) |
| `linuxService-restartAppButton` | `Restart app` | 247 | views/LinuxServiceDegraded.tsx (Linux only) |
| `linuxService-restartServiceButton` | `Restart service` | 248 | views/LinuxServiceDegraded.tsx (Linux only) |
| `linuxService-serviceVersion` | `Service Version` | 249 | views/LinuxServiceDegraded.tsx (Linux only) |
| `linuxService-socketPermissionDeniedMessage` | `The service is running, but this user is not authorized to control it.` | 250 | views/LinuxServiceDegraded.tsx (Linux only) |
| `linuxService-socketPermissionDeniedTitle` | `No access to the Obscura service` | 251 | views/LinuxServiceDegraded.tsx (Linux only) |
| `linuxService-terminalHint` | `Or run this in a terminal:` | 252 | views/LinuxServiceDegraded.tsx (Linux only) |
| `linuxService-unitActivatingMessage` | `The background service is starting. This should only take a moment.` | 253 | views/LinuxServiceDegraded.tsx (Linux only) |
| `linuxService-unitActivatingTitle` | `The Obscura service is starting` | 254 | views/LinuxServiceDegraded.tsx (Linux only) |
| `linuxService-unitInactiveMessage` | `The background service that runs the VPN is stopped.` | 255 | views/LinuxServiceDegraded.tsx (Linux only) |
| `linuxService-unitInactiveTitle` | `The Obscura service is not running` | 256 | views/LinuxServiceDegraded.tsx (Linux only) |
| `linuxService-unitNotInstalledMessage` | `Reinstall Obscura to restore the background service.` | 257 | views/LinuxServiceDegraded.tsx (Linux only) |
| `linuxService-unitNotInstalledTitle` | `The Obscura service is not installed` | 258 | views/LinuxServiceDegraded.tsx (Linux only) |
| `linuxService-unknownMessage` | `Obscura could not determine why the background service is unreachable. Make sure it is installed and running.` | 259 | views/LinuxServiceDegraded.tsx (Linux only) |
| `linuxService-unknownTitle` | `The Obscura service is unavailable` | 260 | views/LinuxServiceDegraded.tsx (Linux only) |
| `linuxService-versionMismatchMessage` | `The background service does not match the app version, likely because of an update. Restart the app to continue.` | 261 | views/LinuxServiceDegraded.tsx (Linux only) |
| `linuxService-versionMismatchServiceMessage` | `The background service does not match the app version, likely because of an update. Restart the service to continue.` | 262 | views/LinuxServiceDegraded.tsx (Linux only) |
| `linuxService-versionMismatchTitle` | `Service and app versions do not match` | 263 | views/LinuxServiceDegraded.tsx (Linux only) |
| `localNetworkAccessLabel` | `Allow local network access` | 264 | views/Settings.tsx:364 |
| `locatePrefs` | `Locate preferences file` | 265 | no use found |
| `Location` | `Location` | 266 | no use found |
| `lockInBannerSubtitle` | `Get up to 2 years of credit by showing us your receipt` | 267 | components/LockInPromo.tsx:83 |
| `lockInBannerSubtitleShort` | `Earn up to 2 years of credit` | 268 | components/LockInPromo.tsx:82 |
| `lockInBannerTitle` | `How long is your lock-in?` | 269 | components/LockInPromo.tsx:80 |
| `lockInCta` | `Show us and earn credit` | 270 | components/LockInPromo.tsx:121 |
| `lockInCtaShort` | `Show us` | 271 | components/LockInPromo.tsx:86 |
| `lockInPopupSubtitle` | `Get up to 2 years of credit by showing us your receipt` | 272 | components/LockInPromo.tsx:119 |
| `lockInPopupTitle` | `Break out of your VPN lock-in.` | 273 | components/LockInPromo.tsx:118 |
| `Log In` | `Log In` | 274 | views/LogInView.tsx:146 |
| `loginError-unknown` | `Failed to login; Reason is unknown` | 275 | views/LogInView.tsx:67 |
| `LoginFailed` | `Failed to login. Most likely an invalid account number` | 276 | no use found |
| `logOut` | `Log out` | 277 | components/AccountNumberSection.tsx:43; views/AccountView.tsx:81,89,476 |
| `logOutFailed` | `Failed to log out` | 278 | views/AccountView.tsx:50; views/LogInView.tsx:202 |
| `logOutPrompt_connected` | `You are currently connected to Obscura VPN. Logging out will <b>disconnect you</b> and <b>reset preferences</b>.` | 279 | views/AccountView.tsx:83 (context) |
| `logOutPrompt_disconnected` | `Logging out will <b>reset preferences</b>.` | 280 | views/AccountView.tsx:83 (context) |
| `Manage` | `Manage` | 281 | views/AccountView.tsx:458,466 |
| `Manage Configurations` | `Manage Configurations` | 282 | views/AccountView.tsx:431 |
| `Manage Payments` | `Manage Payments` | 283 | views/AccountView.tsx:458,466 |
| `Manage Subscription` | `Manage Subscription` | 284 | components/PaymentManagementSheet.tsx:215,286 |
| `ManageAccount` | `Manage Account` | 285 | views/ConnectionView.tsx:169 |
| `manageOnWeb` | `Manage on obscura.com` | 286 | components/PaymentManagementSheet.tsx:60 |
| `mostRecent` | `most recent` | 287 | no use found |
| `navigationFailed` | `Navigation Failed` | 288 | App.tsx:292; views/About.tsx:34; views/DeveloperView.tsx:140 (toast title) |
| `Network` | `Network` | 289 | views/Settings.tsx:192 |
| `networkInformation` | `Network Information` | 290 | views/LocationView.tsx:497 |
| `No` | `No` | 291 | components/PaymentManagementSheet.tsx:331; views/DeveloperView.tsx:61,62 |
| `Node` | `Node` | 292 | views/LocationView.tsx:471,506 |
| `noExitServers` | `No exit servers found` | 293 | views/LocationView.tsx:297 |
| `noExitsFoundMatching` | `no exits matching country {{ country }} and city {{ city }} were found` | 294 | no use found |
| `noInternet` | `No internet connection` | 295 | views/AccountView.tsx:149; views/ConnectionView.tsx:212,534; views/LocationView.tsx:345 |
| `noLocationsFound` | `No locations found` | 296 | views/LocationView.tsx:199 |
| `notConnected` | `Not connected to Obscura` | 297 | views/ConnectionView.tsx:105 |
| `Obscura Account Number` | `Obscura Account Number` | 298 | views/LogInView.tsx:388 |
| `obscuraNotConnected` | `Obscura not connected` | 299 | views/ConnectionView.tsx:222; views/LocationView.tsx:327,328 |
| `Offline` | `Offline` | 300 | views/LocationView.tsx:315 |
| `openAtLoginDisabled` | `Obscura VPN will no longer open at login` | 301 | views/Settings.tsx:143 |
| `openAtLoginEnabled` | `Obscura VPN will open at login` | 302 | views/Settings.tsx:126 |
| `openAtLoginFailedToDisable` | `Could not remove Obscura VPN from opening at login. Please go to Login Items in System Settings to manually remove Obscura VPN` | 303 | views/Settings.tsx:143 |
| `openAtLoginFailedToEnable` | `Could not register Obscura VPN as login item. Please go to Login Items in System Settings to manually add Obscura VPN from the Applications directory` | 304 | views/Settings.tsx:126 |
| `openAtLoginRegister` | `Launch Obscura VPN at login` | 305 | views/Settings.tsx:155 |
| `openSourceLicenses` | `Open Source Licenses` | 306 | views/About.tsx:85,95 |
| `or connect to` | `or connect to` | 307 | views/ConnectionView.tsx:590 |
| `Packages` | `Packages` | 308 | components/Licenses.tsx:52 |
| `Payment` | `Payment` | 309 | views/LogInView.tsx:261 |
| `payOnWeb` | `Pay on obscura.com` | 310 | components/PaymentManagementSheet.tsx:60 |
| `Period End` | `Period End` | 311 | components/PaymentManagementSheet.tsx:330 |
| `Period Start` | `Period Start` | 312 | components/PaymentManagementSheet.tsx:329 |
| `Pinned` | `Pinned` | 313 | views/ConnectionView.tsx:686; views/LocationView.tsx:140 |
| `Play Store` | `Play Store` | 314 | components/PaymentManagementSheet.tsx:367; views/AccountView.tsx:227 |
| `pleaseCheckAgain` | `Please check again` | 315 | views/AccountView.tsx:149 |
| `pleaseCopyAccountNumber` | `Please write down your account number or store it in an encrypted vault` | 316 | views/LogInView.tsx:250 |
| `pleaseCopyAccountNumber_iphoneos` | `Please <b>copy and save</b> your account number safely or <b>take a screenshot</b> to proceed` | 317 | views/LogInView.tsx:250 |
| `pleaseReportError` | `Please report this error` | 318 | views/AccountView.tsx:50,62; views/LogInView.tsx:202 |
| `pleaseWaitAMoment` | `Please wait a moment...` | 319 | views/ConnectionView.tsx:111 |
| `proceedToPayment` | `Proceed to Payment` | 320 | views/LogInView.tsx:261 |
| `processingPaymentTitle` | `Activating Subscription` | 321 | components/PaymentManagementSheet.tsx:86 |
| `processingPaymentTitleMessage` | `Your purchase was successful! Please wait a moment while we update your account status.` | 322 | components/PaymentManagementSheet.tsx:94 |
| `Provider` | `Provider` | 323 | no use found |
| `publicKey` | `Public key` | 324 | views/LocationView.tsx:479,513 |
| `purchaseFailed` | `Purchase Failed` | 325 | components/PaymentManagementSheet.tsx:186,271 (toast title, handheld only) |
| `QuickConnect` | `Quick Connect` | 326 | views/ConnectionView.tsx:178; views/LocationView.tsx:340 |
| `Reconnecting` | `Reconnecting` | 327 | t(connectionInProgress): ConnectionView.tsx:178; LocationView.tsx:314,338 |
| `reconnectingObscura` | `Reconnecting to Obscura` | 328 | views/ConnectionView.tsx:97 |
| `Redeem Code` | `Redeem Code` | 329 | components/PaymentManagementSheet.tsx:233 |
| `refetchExitList` | `Fetch list of exits` | 330 | views/LocationView.tsx:301 |
| `Refresh` | `Refresh` | 331 | views/AccountView.tsx:417 |
| `relaunchNow` | `Relaunch now` | 332 | no use found |
| `releaseNotes` | `Release Notes` | 333 | no use found |
| `Renewal Date` | `Renewal Date` | 334 | components/PaymentManagementSheet.tsx:350,371 |
| `Restore Purchases` | `Restore Purchases` | 335 | components/PaymentManagementSheet.tsx:235 |
| `Reveal` | `Reveal` | 336 | components/AccountNumberSection.tsx:67 |
| `revealFile` | `Show {{ item }} in file system` | 337 | no use found |
| `revealFile_darwin` | `Reveal {{ item }} in Finder` | 338 | no use found |
| `Rotated` | `Rotated` | 339 | views/Settings.tsx:194 |
| `rotateWgKey` | `Rotate WireGuard® key` | 340 | views/Settings.tsx:194 |
| `searchLocations` | `Search locations` | 341 | views/LocationView.tsx:188 |
| `securedBy` | `Secured by <0>{{ provider }}</0>` | 342 | views/LocationView.tsx:459 |
| `selectLocation` | `Select Location` | 343 | views/ConnectionView.tsx:534 |
| `serverInfoHide` | `Hide server info` | 344 | views/LocationView.tsx:464 |
| `serverInfoReveal` | `Reveal server info` | 345 | views/LocationView.tsx:464 |
| `Settings` | `Settings` | 346 | no use found |
| `settings.Version` | `Version: {{ VERSION }}` | 347 | no use found |
| `shareLatestDebugBundle` | `Share Bundle` | 348 | components/DebugBundle.tsx:179 |
| `Show` | `Show` | 349 | no use found |
| `show account number` | `show account number` | 350 | components/AccountNumberSection.tsx:27,64 |
| `socials` | `Socials` | 351 | views/HelpView.tsx:23 |
| `Source` | `Source` | 352 | components/PaymentManagementSheet.tsx:328,346,367 |
| `splashScreenText` | `Loading initial app status` | 353 | views/SplashScreen.tsx:31 |
| `splashSupportMsg` | `Found a bug or need help? Send a debug bundle to <0>{{ email }}</0>` | 354 | components/DebugBundle.tsx:140 |
| `Start Trial` | `Start Trial` | 355 | views/LogInView.tsx:138 |
| `Status` | `Status` | 356 | components/PaymentManagementSheet.tsx:310,327,345,366 |
| `strictLeakPreventionDescription` | `Protects against routing table attacks from your local network` | 357 | views/Settings.tsx:298 |
| `strictLeakPreventionLabel` | `[Unstable] Enable Strict Leak Prevention` | 358 | views/Settings.tsx:297 |
| `strictLeakPreventionLanWarning` | `Enabling this feature also disables LAN access` | 359 | views/Settings.tsx:306 |
| `strictLeakPreventionReliabilityWarning` | `Keep this feature turned off for a reliable connection. You may encounter (re)connection issues on macOS and iOS when this is turned on.` | 360 | views/Settings.tsx:309 |
| `strictLeakPreventionTooltip` | `You must disconnect from Obscura VPN to disable this option` | 361 | views/Settings.tsx:302 |
| `strictLeakPreventionWarning` | `This feature protects against attacks from your local network, but there are known macOS and iOS bugs that sometimes cause (re)connection issues while this is turned on. For a reliable connection, we recommend you keep this feature turned off.` | 362 | no use found |
| `stripeStatus-active` | `Active` | 363 | components/PaymentManagementSheet.tsx:327 (handheld only) |
| `stripeStatus-canceled` | `Canceled` | 364 | components/PaymentManagementSheet.tsx:327 (handheld only) |
| `stripeStatus-incomplete` | `Incomplete` | 365 | components/PaymentManagementSheet.tsx:327 (handheld only) |
| `stripeStatus-incomplete_expired` | `Incomplete Expired` | 366 | components/PaymentManagementSheet.tsx:327 (handheld only) |
| `stripeStatus-past_due` | `Past Due` | 367 | components/PaymentManagementSheet.tsx:327 (handheld only) |
| `stripeStatus-paused` | `Paused` | 368 | components/PaymentManagementSheet.tsx:327 (handheld only) |
| `stripeStatus-trialing` | `Trialing` | 369 | components/PaymentManagementSheet.tsx:327 (handheld only) |
| `stripeStatus-unpaid` | `Unpaid` | 370 | components/PaymentManagementSheet.tsx:327 (handheld only) |
| `Subscribe In-app` | `Subscribe In-app` | 371 | components/PaymentManagementSheet.tsx:215,286 |
| `subscribedOnWeb` | `Subscribed on Obscura.net` | 372 | components/PaymentManagementSheet.tsx:326 |
| `Subscription` | `Subscription` | 373 | no use found |
| `Success` | `Success` | 374 | views/Settings.tsx:125,142 |
| `supportMsg` | `Reach out to <0>{{ email }}</0>` | 375 | views/HelpView.tsx:21 |
| `supportMsgOrDebugBundle` | `Reach out or send a debug bundle to <0>{{ email }}</0>` | 376 | components/DebugBundle.tsx:151 |
| `synchronizing` | `Synchronizing` | 377 | no use found |
| `System` | `System` | 378 | views/Settings.tsx:420,271 |
| `tailscaleBypassLabel` | `Allow Tailscale traffic` | 379 | views/Settings.tsx:328 |
| `toggleTheme` | `Toggle theme` | 380 | no use found |
| `Top Up` | `Top Up` | 381 | components/PaymentManagementSheet.tsx:317 |
| `tosAndPrivacyPolicy` | `Terms of Service and Privacy Policy` | 382 | views/About.tsx:97 |
| `trafficProtected` | `Traffic is protected` | 383 | views/LocationView.tsx:326 |
| `trafficSuspended` | `Traffic is suspended` | 384 | views/LocationView.tsx:324 |
| `unresponsiveDaemonError` | `Daemon is Unresponsive ({{ timeStamp }})` | 385 | no use found |
| `UNSET` | (empty) | 386 | never shown (empty text) |
| `updateAvailable` | `update available: v{{ version }}` | 387 | views/About.tsx:62 |
| `usedBy` | `Used by` | 388 | no use found |
| `validatingAccount` | `Validating Account...` | 389 | views/ConnectionView.tsx:104 |
| `viewLatestDebugBundle` | `View Latest Debug Bundle` | 390 | components/DebugBundle.tsx:190 |
| `viewServerInfo` | `View server info` | 391 | views/LocationView.tsx:496 |
| `visitObscura` | `visit <0>obscura.com</0>` | 392 | views/About.tsx:92 |
| `VPN` | `VPN` | 393 | views/LocationView.tsx:501 |
| `vpnError-accountExpired` | `Your account has expired` | 394 | components/VpnErrorFmt.tsx:7 (built from the error code) |
| `vpnError-apiError` | `API request failed. Please make sure you are connected to the internet and no other VPN or firewall is running.` | 395 | components/VpnErrorFmt.tsx:7 (built from the error code) |
| `vpnError-apiRateLimitExceeded` | `API rate-limit exceeded. Please try again later.` | 396 | components/VpnErrorFmt.tsx:7 (built from the error code) |
| `vpnError-apiUnreachable` | `Unable to connect to the Obscura API. You may be offline or something is interfering with your connection.` | 397 | components/VpnErrorFmt.tsx:7 (built from the error code) |
| `vpnError-deviceOffline` | `Device is offline` | 398 | components/VpnErrorFmt.tsx:7 (built from the error code) |
| `vpnError-errorLegacyAlwaysOn` | `Unable to request permission to run as a VPN on your device. Do you have a Legacy VPN profile with Always-On enabled in your device Settings?` | 399 | components/VpnErrorFmt.tsx:7 (built from the error code) |
| `vpnError-errorOtherAppAlwaysOn` | `Unable to request permission to run as a VPN on your device. Do you have another VPN app with Always-On enabled in your device Settings?` | 400 | components/VpnErrorFmt.tsx:7 (built from the error code) |
| `vpnError-errorPermissionNotGranted` | `Permission must be granted to run as a VPN on your device. Make another connection attempt to try again.` | 401 | components/VpnErrorFmt.tsx:7 (built from the error code) |
| `vpnError-invalidAccountId` | `Account Number invalid (checksum failed)` | 402 | components/VpnErrorFmt.tsx:7 (built from the error code) |
| `vpnError-noInternet` | `Not connected to the internet` | 403 | components/VpnErrorFmt.tsx:7 (built from the error code) |
| `vpnError-noLongerSupported` | `This client is too old, please update to the latest version to connect` | 404 | components/VpnErrorFmt.tsx:7 (built from the error code) |
| `vpnError-noNetworkAvailable` | `Not connected to a network` | 405 | components/VpnErrorFmt.tsx:7 (built from the error code) |
| `vpnError-noRelay` | `Unable to connect to relay servers. You may be offline or something is interfering with your connection.` | 406 | components/VpnErrorFmt.tsx:7 (built from the error code) |
| `vpnError-noSlotsLeft` | `You cannot have more than five active devices. Disconnect a device or delete a WireGuard config in your user portal` | 407 | components/VpnErrorFmt.tsx:7 (built from the error code) |
| `vpnError-notLoggedIn` | `Not logged in. Please log in to connect.` | 408 | components/VpnErrorFmt.tsx:7 (built from the error code) |
| `vpnError-other` | `An unknown error occurred, please send us a debug bundle which can be created from the status menu, Help tab, or About tab` | 409 | components/VpnErrorFmt.tsx:7 (built from the error code) |
| `vpnError-other_iphoneos` | `An unknown error occurred, please send us a debug bundle which can be created from the About tab` | 410 | components/VpnErrorFmt.tsx:7 (built from the error code) |
| `vpnError-other_macosx` | `An unknown error occurred, please send us a debug bundle which can be created from the status menu or the Help tab` | 411 | components/VpnErrorFmt.tsx:7 (built from the error code) |
| `vpnError-timeout` | `The connection timed out. Is there another VPN or firewall running?` | 412 | components/VpnErrorFmt.tsx:7 (built from the error code) |
| `vpnError-tunnelConnectFailed` | `Tunnel failed to connect` | 413 | components/VpnErrorFmt.tsx:7 (built from the error code) |
| `vpnError-tunnelLimitExceeded` | `Too many simultaneous connections. Disconnect from another device to connect from this one.` | 414 | components/VpnErrorFmt.tsx:7 (built from the error code) |
| `wantExistingAccount` | `Want to use an existing account instead? <0>Go back</0>` | 415 | views/LogInView.tsx:272 |
| `WARNING_one` | `WARNING` | 416 | no use found |
| `WARNING_other` | `WARNINGS` | 417 | no use found |
| `warningNotice_one` | `{{ notice }}` | 418 | no use found |
| `warningNotice_other` | `- {{ notice }}` | 419 | no use found |
| `WGConfigs` | `WireGuard® Configurations` | 420 | views/AccountView.tsx:430 |
| `WGTrademark` | `WireGuard® is a registered trademark of <0>Jason A. Donenfeld.</0>` | 421 | views/About.tsx:99 |
| `willRelaunch` | `GUI will close automatically. Please start the GUI manually if it does not relaunch automatically.` | 422 | no use found |
| `windowsService-disabledMessage` | `The service is installed but disabled. Enabling it requires administrator approval.` | 423 | views/WindowsServiceDegraded.tsx (Windows only) |
| `windowsService-disabledTitle` | `Obscura VPN Service is disabled` | 424 | views/WindowsServiceDegraded.tsx (Windows only) |
| `windowsService-enableAndStartButton` | `Enable and start` | 425 | views/WindowsServiceDegraded.tsx (Windows only) |
| `windowsService-notInstalledMessage` | `Could not communicate with the service. Reinstall Obscura to make the service available.` | 426 | views/WindowsServiceDegraded.tsx (Windows only) |
| `windowsService-notInstalledTitle` | `Obscura VPN Service is not installed` | 427 | views/WindowsServiceDegraded.tsx (Windows only) |
| `windowsService-otherMessage` | `Obscura could not determine why the background service is unreachable. Make sure it is installed and running.` | 428 | views/WindowsServiceDegraded.tsx (Windows only) |
| `windowsService-otherTitle` | `Obscura VPN Service is unavailable` | 429 | views/WindowsServiceDegraded.tsx (Windows only) |
| `windowsService-packageIdentityMissingMessage` | `The Obscura VPN service cannot be reached without package identity. Reinstall Obscura or contact support.` | 430 | views/WindowsServiceDegraded.tsx (Windows only) |
| `windowsService-packageIdentityMissingTitle` | `App is missing package identity` | 431 | views/WindowsServiceDegraded.tsx (Windows only) |
| `windowsService-startButton` | `Start service` | 432 | views/WindowsServiceDegraded.tsx (Windows only) |
| `windowsService-stoppedMessage` | `The service that runs the VPN is stopped. Starting it requires administrator approval.` | 433 | views/WindowsServiceDegraded.tsx (Windows only) |
| `windowsService-stoppedTitle` | `Obscura VPN Service is not running` | 434 | views/WindowsServiceDegraded.tsx (Windows only) |
| `wireguardBypassLabel` | `Allow WireGuard® traffic` | 435 | views/Settings.tsx:346 |
| `Yes` | `Yes` | 436 | components/PaymentManagementSheet.tsx:331; views/DeveloperView.tsx:61 |
| `yourDevice` | `Your device` | 437 | views/ConnectionView.tsx:202 |
