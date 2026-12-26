# Official behaviour of the Obscura Mac app v1.189 (BH)

## Summary

1. The Ombra core has each core command that the official UI uses, with the same name and JSON shape. Only the feature flag `postQuantumTunnel` is missing.
2. Much of the behaviour is not in the core. The daemon or the app must make it: routes, DNS, strict mode, on-demand, offline state, login item, appearance, notifications, debug data.
3. The default is a route-only VPN. The local network stays open. Placeholder routes drop packets while the app connects.
4. The official UI selects a city or "Quick Connect" only. It has no server, country or relay selection.
5. Differences from upstream that a user can see: no post-quantum tunnel switch, a shorter proof-of-work limit, longer waits between failed connects, a move to the new network in place of a reconnect, and tunnel settings that apply at once.

## How to read this file

| Short name | Path |
|---|---|
| `U/` | `/private/tmp/ombra-mac-scratch/obscuravpn-client` (tag v1.189, commit `5b695de`) |
| `UI/` | `U/obscura-ui/src` |
| `T` | `UI/translations/en.json` |
| `AP/` | `U/apple/client` |
| `SH/` | `U/apple/shared` |
| `EXT/` | `U/apple/Packet Tunnel Provider` |
| `RL/` | `U/rustlib/src` (upstream core at HEAD) |
| `OC/` | `~/Documents/Github/android/Ombra/rust/obscura-core/src` (Ombra `9e89bd8`) |
| `API/` | `~/.cargo/git/checkouts/obscuravpn-api-e8686c0572b4accd/e94483e/src` (API crate of the Ombra core) |

- "same": the Ombra core has the command or field with the same shape.
- "host": the core does not do it. The daemon or the app must do it.
- All statements come from source code. Nobody started an app or called the API.

---

## 1. Bridge commands

### BH-1. How a command travels

1. The React UI sends `{"<name>": args}` to the Swift message handler `commandBridge` (`UI/bridge/commands.ts:13-25`, `AP/ScriptMessageHandlers.swift:7-33`).
2. Swift decodes it into the `Command` enum (`AP/command.swift:9-34`). An unknown name fails with "decoding command failed".
3. A core command is wrapped as `jsonFfiCmd {cmd, timeoutMs}`. Swift sends it to the network extension (`commands.ts:53-60`, `command.swift:90-100`).
4. The extension gives it to Rust `ManagerCmd` (`RL/manager_cmd.rs:135-221`, `285-354`). The result is the bare payload. An error is one camelCase code.
5. The default limit is 10 s for each attempt, with 10 attempts (`commands.ts:53`, `AP/TunnelProvider.swift:282-345`). `login` uses 65 s. `getStatus` and `getExitList` have no limit because they are long polls.

For Ombra Mac: do not pass raw commands from the app to the core. Use a fixed list (see DESIGN F6).

### BH-2. Core commands that the UI calls

Setters return `null`. "Screen" is the official screen.

| Command | Arguments | Result | Screen | Core code | Ombra core |
|---|---|---|---|---|---|
| `getStatus` | `knownVersion: uuid\|null` | `Status` (BH-43). Waits for a new version | all | `RL/manager_cmd.rs:316-324` | same, `OC/manager_cmd.rs:344-352`. `tunnelArgs` has more fields |
| `login` | `accountId: string`, `validate: bool` | `null` | Login | `RL/manager.rs:215-236` | same, `OC/manager.rs:244-257`. Refuses `url_override` |
| `logout` | none | `null` | Account, Create account | `RL/manager.rs:238-240` | same. Reset rules differ a little (BH-35) |
| `apiGetAccountInfo` | none | `AccountInfo` (BH-37) | Account, background poll | `RL/manager.rs:262-266` | same, `OC/manager.rs:283-288` |
| `apiDeleteAccount` | none | `{}` | Account | `RL/manager.rs:258-260` | same |
| `apiServiceStatus` | none | `{free_trial:{available}, nnn:{claimed_months_target, claimed_months_total, submissions_open}}` | Login, promotion | `RL/manager.rs:268-270` | same |
| `getTrafficStats` | none | `{connectedMs, connId, txBytes, rxBytes, latestLatencyMs}` | Location, Developer, status menu | `RL/manager.rs:424-432` | same |
| `getExitList` | `knownVersion: base64\|null` | `{version, last_updated, value:{exits:[Exit]}}`. Waits | Connection, Location, status menu | `RL/manager.rs:395-416` | same |
| `refreshExitList` | `freshness: ms` | `null` | same | `RL/client_state.rs:693-747` | same |
| `setInNewAccountFlow` | `value: bool` | `null` | Login, Create account | `RL/client_state.rs:304-308` | same |
| `setPinnedExits` | `exits: [PinnedLocation]` (full list) | `null` | Location | `RL/client_state.rs:253-257` | same |
| `rotateWgKey` | none | `null` | Settings, Network | `RL/client_state.rs:858-864` | same |
| `setAutoConnect` | `enable: bool` | `null` | Settings, General | `RL/client_state.rs:365-369` | same. The core only stores it |
| `setUseSystemDns` | `enable: bool` | `null` | Settings, DNS | `RL/client_state.rs:371-373` | same |
| `setDnsContentBlock` | `value:{ad, tracker, malware, adult, gambling, socialMedia}` | `null` | Settings, DNS | `RL/client_state.rs:321-323` | same |
| `setFeatureFlag` | `flag: string`, `active: bool` | `null` | Settings, Experimental | `RL/config/feature_flags.rs:29-45` | same, but no `postQuantumTunnel` (`OC/config/feature_flags.rs:47-52`) |
| `setLocalNetworkAccess` | `enable: bool` | `null` | Settings (Android and Linux only) | `RL/client_state.rs:375-383` | same. No effect on macOS (BH-53) |
| `setTailscaleBypass`, `setWireGuardBypass` | `enable: bool` | `null` | Settings (Linux only) | `RL/client_state.rs:385-391` | same. No effect on macOS |
| `setApiUrl` | `url: string\|null` | `null` | Developer | `RL/client_state.rs:310-319` | same |
| `setApiHostAlternate` | `host: string\|null` | `null` | Developer | `RL/client_state.rs:276-290` | same. The user host is added, not a replacement (P15) |
| `setSniRelay` | `host: string\|null` | `null` | Developer | `RL/client_state.rs:292-302` | same |
| `terminateProcess` | none | `null`, then exit after 3 s | Developer | `RL/manager_cmd.rs:326-335` | same. Do not expose it |
| any JSON | free text | free | Developer (`UI/components/DevSendCommand.tsx`) | | Do not copy |

Arguments and wrappers: `UI/bridge/commands.ts:80-106`, `108-114`, `224-304`.

### BH-3. Native commands (Swift handles them)

| Command | Arguments | Result | Screen | What Swift does on macOS | Core command behind it | Ombra Mac |
|---|---|---|---|---|---|---|
| `startTunnel` | `tunnelArgs`: JSON string `{"exit": SEL}` | `{}` | Connection, Location | `AP/command.swift:39-41`, `AP/app_state.swift:223-287` | `setTunnelArgs{args, active}` (`EXT/PacketTunnelProvider.swift:132`) | same. Ombra `TunnelArgs` adds `relay`, `mode`, `udpMtu` with defaults (`OC/manager.rs:140-151`) |
| `stopTunnel` | none | `{}` | Connection, Location, Logout | `app_state.swift:289-299` | `setTunnelArgs{args:null, active:false}` (`PacketTunnelProvider.swift:186`) | same |
| `setStrictLeakPrevention` | `enable` | `{}` | Settings, Experimental | sets `includeAllNetworks` (`app_state.swift:191-221`) | none | host |
| `setColorScheme` | `value: dark\|light\|auto` | `{}` | Settings, Command-J | UserDefaults and window appearance (`command.swift:54-77`) | none | app |
| `setNavigationView` | `view` | `{}` | About, error screen | selects the sidebar item (`command.swift:78-89`) | none | app |
| `getOsStatus` | `knownVersion: uuid\|null` | `OsStatus` (BH-44). Waits | all | `AP/OsStatus.swift:47-108` | none | host |
| `debugBundle` | `userFeedback: string\|null` | path of a zip | Help, Login, splash | `AP/DebugBundle.swift` | `getDebugInfo` (`DebugBundle.swift:568`) | BH-14 |
| `revealItemInDir` | `path` | `{}` | debug bundle | Finder (`command.swift:115-116`) | none | app |
| `registerAsLoginItem`, `unregisterAsLoginItem` | none | `{}` | Settings, General | `SMAppService.mainApp` (`AP/LoginItem.swift:6-44`) | none | app |
| `resetUserDefaults` | none | `{}` | Developer | removes 2 keys (`AP/Constants.swift:3-7`) | none | drop |
| `checkForUpdates`, `installUpdate` | none | `{}` | About, app load | Sparkle (`command.swift:121-127`, `UI/App.tsx:337-341`) | none | drop (owner rule) |
| `emailDebugBundle`, `shareDebugBundle`, `purchaseSubscription`, `restorePurchases`, `associateAccount`, `showOfferCodeRedemption`, `resetOfferCodeRedemptionSuccess` | iOS | error `errorUnsupportedOnOS` on macOS | iOS only | `command.swift:112-114` | `apiAppleAssociateAccount` (iOS) | drop |

Names in `commands.ts` that macOS does not decode: `restartService`, `linuxAddOperator`, `restartApp`, `windowsFix`, `refreshLoginItemStatus`, `sendNotification`, `getSubscriptionProduct` (`commands.ts:62-78`, `187-208`, `306-308`). They are for Windows, Linux or iOS.

### BH-4. Commands without a UI action, and Ombra-only commands

The Swift app sends these itself:

- `ping` each 30 s, to keep the extension alive (`app_state.swift:130-149`).
- `getStatus` long poll (`app_state.swift:103-128`).
- `getTrafficStats` each 1 s while connected (`AP/StatusItem/StatusMenu.swift:228-273`).
- `getExitList` long poll for city names (`StatusMenu.swift:168-181`, `ObscuraToggle.swift:211-240`).
- `refreshExitList` at start and each 3660 s (`StatusMenu.swift:487-499`, `538-545`).
- `apiGetAccountInfo` from the status menu (`StatusMenu.swift:501-536`).

Core commands that no Mac screen uses: `getDebugInfo` (debug bundle only), `createDebugBundle` (Android), `createServiceDebugBundle`, `deleteServiceDebugBundle`, `apiGoogleAssociateAccount`, `apiGoogleBillingDetails`.

Only the Ombra core has: `getRelayList`, `refreshRelayList`, `refreshOsNetworkConfig`, `setWgKeyMaxAge`, `apiUseReferralCode` (`OC/manager_cmd.rs:149-151`, `164-192`, `238-241`).

---

## 2. Screens, flows and app behaviour

### BH-5. First start

Official order (`AP/startup.swift:200-214`, `16-55`):

1. System extension check. The user approves it in System Settings (`startup.swift:25-33`).
2. VPN configuration permission: "Allow VPN Configuration" (`startup.swift:146-166`). If another VPN disabled it: "Obscura VPN was disabled by another VPN..." with "Continue" (`startup.swift:46`).
3. Communication test with the extension (`AP/TunnelProvider.swift:136-167`).
4. One question, asked one time: "Open at Login. Do you want Obscura VPN to open automatically when you log in?" Yes or No (`AP/macOS/RegisterLoginItemView.swift:16-39`, `startup.swift:267-279`).
5. Main window. With no account it shows Login.

While status loads, the web UI shows "Loading initial app status". After a long load it also offers a debug bundle (`UI/views/SplashScreen.tsx:19-37`).

Ombra Mac: the `.pkg` replaces steps 1 and 2. Keep the login item question.

### BH-6. Main window

- Sidebar, in this order: Connection, Location, Account, Settings, Help, About, Apps. Developer is hidden; Command-Shift-D shows it (`AP/ContentView.swift:64-76`, `92-105`).
- Default size 800 x 600. Minimum about 715 x 525. The frame is saved (`AP/macOS/ClientApp.swift:98-130`, `343-345`, `ContentView.swift:84-85`).
- With no account, or during account creation, the sidebar and toolbar are hidden. The title is "Obscura" (`ContentView.swift:181-221`, `304-308`).
- The Account row has a badge when the account ends soon (BH-39). The About row has a green dot when an update exists (`ContentView.swift:249-279`).

### BH-7. App life: window, Dock and quit

- One instance only (`ClientApp.swift:25-31`).
- A start as login item opens no window and shows no Dock icon (`ClientApp.swift:43-52`).
- Close of the window makes the app a menu bar app (`ClientApp.swift:277-279`). Open from Finder shows the window again (`281-308`).
- App menu "Close Window" is Command-Q. It does not quit (`ClientApp.swift:153`).
- The main menu has no Settings item and no Command-comma (`ClientApp.swift:132-254`).
- Status menu "Quit and Disconnect" (Command-Q in that menu) stops the tunnel, then quits (`StatusMenu.swift:126-130`, `309-314`).
- No terminate handler exists. Thus other ways to end the app (for example a force quit) keep the tunnel (likely, see `upstream-apple.md` UA-19).

### BH-8. Status menu (native)

Items in order (`StatusMenu.swift:132-147`):

1. Toggle row "Obscura VPN" with a status line and an orange switch (`AP/StatusItem/ObscuraToggle.swift:43-188`).

   | State | Status line | On hover |
   |---|---|---|
   | connected | "Connected to {city}" (or "Connected") | same |
   | connecting | "Connecting..." | "Click to Cancel" |
   | reconnecting | "Reconnecting..." | "Click to Cancel" |
   | disconnecting | "Disconnecting..." | switch disabled |
   | disconnected | "Not Connected" | "Connect to {city}, {CC}", "Connect to {CC}" or "Connect via Quick Connect" |

   A click when connected or connecting disconnects. A click when disconnected connects with `lastExit` (`ObscuraToggle.swift:90-124`).
2. Submenu "Connect via..." (`StatusMenu.swift:364-463`): "Quick Connect"; header "Pinned Locations" with `{city}, {CC}` rows, or "Pinned locations will appear here"; header "Current Selection" if `lastExit` is a city that is not pinned; "More Locations…" (opens Location). A check mark shows `lastExit`. A click connects or changes the exit.
3. "Open Obscura Manager..." (Command-O).
4. Account row, only if the account ends in 10 days or less, or is expired: "Fund your account..." with "Account expires soon" + "in N days" / "in < 1 day", or "Account is expired". A click opens Account. Hidden during account creation (`AP/StatusItem/AccountStatusItem.swift:6-58`, `StatusMenu.swift:524-528`).
5. Header "Live Usage": rows "Upload" and "Download" with rates (BH-49).
6. "Create Debug Bundle" / "Creating Debug Bundle (takes a few minutes)"; "View Latest Debug Bundle".
7. Version text.
8. "Quit and Disconnect".

Core: all data comes from commands that the Ombra core has. The menu itself is app work.

### BH-9. Menu bar icon

Template image with these states (`StatusMenu.swift:555-615`):

- Disconnected.
- Connect animation of 3 frames, one frame each 0.5 s. Disconnect runs it in reverse.
- Connected, with suffix for upload activity, download activity or both. A rate of 10 kB/s or more shows activity (BH-49).
- A small green dot in the connected state.

### BH-10. Connection screen

File `UI/views/ConnectionView.tsx`.

- Title (`:87-106`): account message if inactive; "Connecting to {city}" or "Connecting to Obscura"; "Reconnecting to Obscura"; "Disconnecting"; "Connected to Obscura"; "Disconnected" (offline); "Validating Account..." (no account info); "Not connected to Obscura".
- Subtitle (`:108-115`): "Enjoy the free and open internet!"; account hint; "Please wait a moment..."; "Connect to the internet to enable Obscura"; "Connect to enjoy seamless privacy protection".
- Main button (`:149-181`): "Quick Connect" (selector `any`); "Cancel Connecting"; "Manage Account" (inactive account, opens Account). Offline disables "Quick Connect".
- City list "or connect to" / "Connected to" with a "Connect" / "Disconnect" / "Cancel" button (`:434-626`). The list shows "Pinned", then continents. It has "Last chosen", "Connected", "Click to connect" and a pin mark. It is hidden while Quick Connect runs, and for an inactive account that is not connected (`:77-79`).
- Link "Check my Connection" while connected: `https://obscura.com/check` (`:133-137`).
- A path picture: "Your device", "Blind Relay", "Obscura", "Internet", or "Obscura not connected", or "No internet connection" (`:183-253`).
- Mascot art changes at the first connect. The flag is in web storage `connected-before` (`:369-397`).

Core: same commands. Offline state is host work (BH-44).

### BH-11. Location screen

File `UI/views/LocationView.tsx`.

- Status card (`:308-404`): title "Connecting..." / "Reconnecting..." / "Disconnecting..." / "Changing Locations..." / "Offline" / "Connected to {city}" / "Disconnected". Subtitle "Traffic is suspended" (change), "Traffic is protected" (connected), "Obscura not connected", or "Connect to the internet to enable Obscura". Button "Quick Connect" / "Cancel Connecting" / "Disconnect".
- While the system tunnel is up or connects: "Current Session: hh:mm:ss" and the server info (`:392-422`, BH-30).
- "Available Locations" with "Search locations", then the last chosen city, pinned cities and all cities (BH-29). Each card has a pin button. A click on a card connects.
- Cards are disabled when offline, while the app disconnects, or for an inactive account (`:230-242`).
- Empty list: "No exit servers found" with "Fetch list of exits" (`:263-306`). This sends `refreshExitList` with freshness 0.

Core: same.

### BH-12. Account screen

File `UI/views/AccountView.tsx`. It polls account info when it opens (`:38-41`).

- Status card (BH-38) with "Refresh" and "Manage Payments" (opens the pay page, `:449-468`).
- "Account Number": hidden as `XXXX - XXXX - XXXX - XXXX - XXXX`, with show, copy and "Log out" (`UI/components/AccountNumberSection.tsx:13-72`).
- "WireGuard® Configurations" with "Manage Configurations" (web page, `AccountView.tsx:423-435`).
- "Delete Account" (BH-36).
- With no account info: "Account Info Unavailable" and "Please check again" or "No internet connection" (`:139-152`).

### BH-13. Settings screen

File `UI/views/Settings.tsx:26-36`. Sections: General, "DNS Settings", Experimental (closed by default), Network, Appearance. Details in section 3.

### BH-14. Help and debug bundle

- Help: "Having trouble?", "Reach out to support@obscura.net" (a `mailto:` link with subject "Help needed for Obscura VPN (macOS, {version})"), "Create Debug Bundle", "View Latest Debug Bundle", Discord, Matrix, X (`UI/views/HelpView.tsx:12-25`, `UI/common/useMailto.ts`, `UI/common/links.ts:1-4`).
- The dialog asks for "Feedback" text (`UI/components/DebugBundle.tsx:45-72`).
- The bundle is a zip in a temporary folder. The app shows it in Finder (`AP/DebugBundle.swift:744-785`, `UI/common/debugBundleHook.tsx`). No upload step was found.
- It collects system profile, network state, logs and test requests to apple.com, google.com and the API (`DebugBundle.swift:678-720`, `RL/client_state.rs:866-938`).
- Core: `getDebugInfo` is the same. The Ombra core also lets `createDebugBundle` run on macOS; upstream refuses it off Android (`RL/manager.rs:353`, `OC/manager.rs:374-384`). The daemon must not expose these without a decision.

### BH-15. About, updates, licences, developer view

- About: icon, name, version, "(latest version)" or "(update available: vX)", "Check for updates" or "Install update", copyright, "visit obscura.com", "Open Source Licenses", "Terms of Service and Privacy Policy", WireGuard trademark (`UI/views/About.tsx:25-105`).
- Sparkle checks `https://pkgs.obscura.net/macos/appcast.xml` each 21600 s (`AP/Info.plist`). The app also checks at UI load (`UI/App.tsx:337-341`). Owner rule: drop both.
- Five clicks on the version open the developer view (`About.tsx:31-39`).
- Developer view (`UI/views/DeveloperView.tsx`): raw status JSON, traffic JSON, reset UserDefaults, API URL list (`UI/components/DevSetApiUrl.tsx:6`), alternate API host, relay SNI, raw command, kill the tunnel process.

### BH-16. Apps screen

QR codes and store links for iOS and Android: `https://obscura.com/download/ios/`, `https://obscura.com/download/android/` (`UI/views/Apps.tsx:10-41`, `links.ts:6-7`). It serves the vendor. It has no command.

### BH-17. Notifications and pop-up messages

System notifications:

| Title | Text | When | Code |
|---|---|---|---|
| "Automatic connect failed" | "Could not connect automatically at launch." | connect at launch fails | `app_state.swift:81-91` |
| "Obscura VPN tunnel stopped" | "Tunnel was disabled by another VPN app." | the system gives the VPN to another app | `PacketTunnelProvider.swift:150-167` |
| "Error Creating Debug Bundle" | error text | menu action fails | `StatusMenu.swift:331-338` |

`notifyConnectError` exists but no call was found (`AP/Notifications.swift:40-55`). The app asks for notification permission at the first notification, and at connect when the on-demand kill switch is on (`app_state.swift:226-228`).

A connect error of `accountExpired` opens the window on Account (`app_state.swift:111-119`).

In the window: "Error" + connect error text, 15 s (`UI/App.tsx:127-140`); "Error Connecting"; "Error Logging In"; "Now connecting to {city}" for a change from Location (`LocationView.tsx:53-61`); "Error Fetching Status".

### BH-18. Deep links

Scheme `obscuravpn` (`AP/Info.plist`, `AP/Webviews/WebviewsController.swift:168-206`). Each link brings the window to front.

| Link | Action |
|---|---|
| `obscuravpn:///open` | open the window |
| `obscuravpn:///account` | Account |
| `obscuravpn:///location` | Location |
| `obscuravpn:///manage-subscription` | iOS sheet |
| `obscuravpn:///payment-succeeded` | poll account and end account creation (`UI/App.tsx:297-307`) |

Ombra Mac: a URL scheme `obscuravpn` belongs to the vendor, and the official app can be installed too. Without it, the app must learn of a payment from a poll.

---

## 3. Settings

### BH-19. All settings that a user can change

"Reset" means: logout or account change sets the default again (BH-35).

| UI text (`T` line) | Stored in | Default | Effect | Applies | Reset | Ombra core |
|---|---|---|---|---|---|---|
| "Launch Obscura VPN at login" (`:305`) | macOS login item | answer at first start (BH-5) | app starts at login, no window | next login | no | host |
| "Automatically connect at launch" (`:61-62`) | core `auto_connect` | off | the app connects with `lastExit` when it starts and internet is up (`app_state.swift:54-101`) | next app start | yes | same (store only) |
| "Use Obscura DNS" / "Use installed custom system DNS profile" (`:137-140`) | core `dns` | Obscura | BH-55 | at once | yes | same |
| "Block ads", "Block trackers", "Block malware", "Block gambling", "Block adult content", "Block social media" (`:131-136`) | core `dns_content_block` | all off | BH-54. Disabled with system DNS (`Settings.tsx:53-58`) | at once | yes | same |
| "Rotate WireGuard® key" (`:340`), shows "Rotated" for 2 s | action | | new key; the next tunnel uses it | next connect | | same |
| "Enable packet padding" (`:172-174`), warns of more bandwidth | core flag `quicFramePadding` | off | pads QUIC packets | upstream: next connect. Ombra: at once | yes | same |
| "On demand kill switch" (`:168-169`) | core flag `killSwitch` + system on-demand | off | BH-56 | next connect from disconnected | yes | flag only; host |
| "Small MTU compatibility" (`:165-167`) | core flag `forceSmallMtu` | off | small outer MTU | upstream: next connect. Ombra: at once | yes | same |
| "Use TCP/TLS tunnel" (`:175-177`) | core flag `tcpTlsTunnel` | off | TCP/TLS to the relay | upstream: next connect. Ombra: at once | yes | same |
| "Post-quantum tunnel" (`:170-171`): "Connecting takes slightly longer." | core flag `postQuantumTunnel` | off | extra key exchange with the exit; Mullvad exits only | next connect | yes | missing |
| "[Unstable] Enable Strict Leak Prevention" (`:357-361`) | system VPN preference `includeAllNetworks` | off | BH-57 | at once. No switch to off while connected (`Settings.tsx:282-313`) | no | host |
| "Light" / "Dark" / "System" (and Command-J) | UserDefaults `SelectedAppearance` | System | theme (`AP/Style/Appearance.swift:7-17`, `UI/App.tsx:41-44`) | at once | no | app |

Flags show in the order of `featureFlagKeys` (`Settings.tsx:219-228`): padding, kill switch, small MTU, TCP/TLS, post-quantum, then strict mode.

Feature flag storage: `active=true` stores `true`; `false` stores nothing (`RL/config/feature_flags.rs:29-31`). The kill switch flag changes no code in the macOS core; only Linux reads it (`RL/linux/netfilter.rs:564`).

The Experimental warnings (`T:167`, `172`, `175`): "This may slightly reduce speed and reliability"; "Enabling this feature may slightly increase bandwidth usage"; "This may reduce performance and slightly increase bandwidth usage".

### BH-20. State that the UI keeps by itself

| Key | Where | Content |
|---|---|---|
| `connected-before` | web local storage | 0, 1 or 2: mascot after the first connect (`UI/common/localStorage.ts:3-8`) |
| `lock-in-promo-seen`, `lock-in-banner-seen` | web local storage | account numbers that closed the promotion |
| `customApiUrls` | web local storage | developer API URLs |
| `SelectedAppearance`, `LoginItemRegistered` | UserDefaults | theme; "the question was asked" |
| window frame `root-view` | UserDefaults | window position |
| `includeAllNetworks`, `isOnDemandEnabled`, `isEnabled` | system VPN preferences | strict mode, on-demand, VPN enabled |

Pins and the last location are in the core, not in the UI.

### BH-21. Core config fields and defaults

File `config.json` (`RL/config/persistence.rs:229-291`; macOS folder `/Library/Application Support/obscura-vpn/system-network-extension/`, `SH/InfoDict.swift:55-57`).

| Field | Default |
|---|---|
| `account_id`, `cached_auth_token` | none |
| `in_new_account_flow`, `auto_connect`, `tunnel_active` | false |
| `tunnel_args` | `{exit: any}` |
| `last_chosen_exit_selector`, `last_exit_selector` | `any` |
| `pinned_locations` | empty |
| `feature_flags` | all unset |
| `dns` | `Default` (Obscura) |
| `dns_content_block` | all false |
| `local_network_access` | `Enabled` (`:303-308`) |
| `tailscale_bypass`, `wireguard_bypass` | `Enabled` (`:310-322`) |
| `api_url` | none, means `https://v1.api.prod.obscura.net/api` (`RL/constants.rs`) |
| `api_host_alternate` | none, means the backup host in `RL/constants.rs` |
| `sni_relay` | none, means `example.com` |
| `cached_exits`, `cached_relays`, `cached_account_status`, `dns_cache`, `wireguard_key_cache` | cache |

The Ombra core adds `owned_udp_tunnel_ids` (empty) and `wg_key_max_age_secs` (none = 30 days) (`OC/config/persistence.rs:365-371`). It can encrypt the file if the host gives a key.

Note: the Ombra Android app sends other defaults (LAN off, padding on; `~/Documents/Github/android/Ombra/docs/DESIGN.md` section 7). The official defaults are LAN open and padding off.

### BH-22. When a change applies

- Upstream reconnects for a new exit or a new network interface only (`RL/tunnel_state.rs:163-171`).
- DNS mode and block lists change the network config of a live tunnel without a reconnect (`RL/tunnel_state.rs:25-33`, `204-230`).
- Feature flags and SNI are not in the upstream target state. They apply at the next connect (`RL/client_state.rs:551-559`).
- The Ombra core puts padding, small MTU, TCP/TLS, SNI and mode in the target state. A change reconnects at once (`OC/tunnel_state.rs:180-190`, `OC/relay_selection.rs:76-102`).

---

## 4. Location choice

### BH-23. Fields of an exit

`API/types.rs:519-537`. The UI type has the first eight (`UI/common/api.ts:6-15`).

| Field | Meaning |
|---|---|
| `id` | exit id |
| `country_code` | 2 letters, lower case |
| `city_code`, `city_name` | city |
| `provider_id` | server name at the provider |
| `provider_url` | provider page of this server (published key) |
| `provider_name` | for example "Mullvad VPN" |
| `provider_homepage_url` | provider site |
| `datacenter_id` | number; random if absent |
| `tier` | 0 to 255, higher is better; 255 if absent |

Ombra core: same.

### BH-24. Selection modes

JSON forms (`UI/bridge/commands.ts:128-148`, `RL/exit_selection.rs:10-35`):

`{"any":{}}`, `{"exit":{"id":"..."}}`, `{"country":{"country_code":"..."}}`, `{"city":{"country_code":"...","city_code":"..."}}`

The official UI sends only `any` ("Quick Connect") and `city`. The core can do all four. Ombra core: same, and it also has a relay selector with the same shape.

### BH-25. How the core picks a relay and a server

Relay (`RL/client_state.rs:527-629`, `RL/relay_selection.rs:13`, `97-145`):

1. It starts handshakes with up to 100 relays on up to 5 ports each.
2. The lowest round-trip time wins. Port 53 gets 25 ms more.
3. The wait is 30 s at most. After a good answer it waits 3 times that time, 5 s at most. It stops at 5 relays.

Exit (`RL/exit_selection.rs:51-95`):

1. It skips exits that it tried: the same exit, 2 of one datacenter, 4 of one city, 6 of one country.
2. It ranks: preferred by the relay, then same city as the relay, same country, `tier`, random.
3. It resets the list of tried exits after a connect or a disconnect.

The Ombra core does the same. It also selects again in the same call when the filters remove all exits (patch P29, `OC/exit_selection.rs`). A relay race with no answer ends after 20 s (P51).

### BH-26. Pins

- A pin is a city: `{country_code, city_code, pinned_at}` with `pinned_at` in seconds (`UI/common/appContext.ts:157-163`, `RL/config/persistence.rs:411-419`).
- The core stores `pinned_locations`. The UI sends the full list with `setPinnedExits` (`LocationView.tsx:71-93`).
- There are no pins for countries or servers. Logout removes all pins.
- Status menu: stored order; a pin with no exit in the list is hidden (`StatusMenu.swift:392-431`).
- Location and Connection screens: sort order (BH-29).
- Ombra core: same.

### BH-27. Last location

The core writes two values after a connect that worked (`RL/client_state.rs:422-428`, `OC/client_state.rs:603-611`):

| Value | Content | Use |
|---|---|---|
| `lastExit` | the last selector, also `any` | menu switch, connect at launch, menu check marks |
| `lastChosenExit` | the last selector that is not `any` | "Last chosen" label, default city on Connection (else the first pin, `ConnectionView.tsx:460-478`) |

A connect that fails changes neither.

### BH-28. A change while connected

1. A click on the connected city does nothing (`ConnectionView.tsx:548`, `LocationView.tsx:45-52`).
2. Another choice sends `startTunnel`. Because the tunnel is active, Swift sends `setTunnelArgs{args}` only (`app_state.swift:241-258`).
3. The UI shows "Changing Locations" and "Traffic is suspended" (`UI/App.tsx:77-82`, `LocationView.tsx:322-329`). From Location it also shows "Now connecting to {city}".
4. The core drops the tunnel, applies the placeholder config and connects to the new exit (`RL/tunnel_state.rs:204-262`). Packets drop in this time.
5. The same applies for "Quick Connect" from the menu while connected to a city.
6. A choice while the app connects replaces the target and restarts the attempt (`RL/tunnel_state.rs` `poll_until_change`).

Ombra core: same. It also removes the last connect error of the old choice.

### BH-29. List order and search

- Continent order: North America, Europe, "Latin America", Asia, Africa, Oceania, Antarctica. Mexico is in Latin America. Then country name, city name, id (`UI/common/exitUtils.ts:6-31`, `UI/common/api.ts:17-20`).
- One row for each city.
- Search covers city name, city code, country code and country name. It ignores case and accents (`LocationView.tsx:102-113`, `UI/common/utils.ts:192-204`).
- The list refreshes each 3600 s on Connection and each 60 s on Location and the city list (`ConnectionView.tsx:58-60`, `437-439`, `LocationView.tsx:40-42`, `UI/common/useExitList.ts:14-24`). Each connect also refreshes a list older than 60 s (`RL/client_state.rs:439-446`).

### BH-30. Server information (connected)

`LocationView.tsx:424-540`:

- "Secured by {provider}" with a link to `provider_homepage_url`.
- "Reveal server info" / "Hide server info".
- "Node": `provider_id` (city, country).
- "Public key": `exitPublicKey` from the status.
- "Matches published key for {provider_id}" with a link to `provider_url`.

The app does not compare the key. It only shows the link (`LocationView.tsx:530-540`). Ombra Mac must not claim a match without a check.

---

## 5. Account

### BH-31. Account number

20 digits: 19 random digits and 1 Verhoeff check digit (`UI/common/accountUtils.ts:4-69`). Shown as `XXXX - XXXX - XXXX - XXXX - XXXX` (`:122-128`). Input accepts any characters and keeps the digits (`:114-120`).

The number is the only credential. There is no password and no email. The user must save it.

Errors (`T:43-45`): "Account Number is too short (should be 20)", "Account Number is too long (should be 20)", "Mistyped Account Number".

Ombra core: it takes the digit string. The app or the daemon must check the digits and make new numbers.

### BH-32. Login

Screen (`UI/views/LogInView.tsx:126-149`): icon, "Obscura VPN", the legal notice with link `https://obscura.com/legal`, "Create an Account" (or "Start Trial" when `apiServiceStatus.free_trial.available`), the field "Obscura Account Number", "Log In", "Experiencing issues? Submit a debug bundle".

Steps (`:55-95`):

1. Check length and check digit.
2. `setInNewAccountFlow(false)`.
3. `login(number, validate: true)`. The core asks the API for a token (`POST token2`). Then it stores the number and token.
4. The status gets `accountId`. The main window opens.

Limit: 65 s, then "Failed to login; Reason is unknown". Error title: "Error Logging In". The field has `autoComplete='username'`, so AutoFill can offer to save it (`:388`).

The login resets all core settings except the API URL and the new-account flag (BH-35).

### BH-33. Create an account

1. Click "Create an Account" (or "Start Trial").
2. The UI makes a random number (`LogInView.tsx:97-99`).
3. `setInNewAccountFlow(true)`, then `login(number, true)` (`:100-103`). No separate create call exists in the client. The server makes the account at the first token request (likely, from the client code and `T:120`).
4. Errors show in a card for 9 s. "Sign up limit exceeded. Please try again in a few hours." stays 12 h (`:42-47`).
5. The number appears with a digit animation. Button "Copy Account Number" → "Copied Account Number". Text: "Please write down your account number or store it in an encrypted vault" (`:231-253`).
6. "Proceed to Payment" stays disabled until the user copies the number (`:254-262`).
7. Dialog: "Please confirm that you have stored your account number somewhere secure". Button "Continue to payment" opens the pay page (`:209-230`).
8. Then the buttons are "Payment" and "Done". "Done" sends `setInNewAccountFlow(false)` (`:254-267`).
9. A link `obscuravpn:///payment-succeeded` does the same (`UI/App.tsx:297-307`).
10. Before payment, the link "Want to use an existing account instead? Go back" sends `logout` and `setInNewAccountFlow(false)` (`:196-204`, `268-276`).

During this flow the app polls account info each 60 s (`UI/App.tsx:317`). If the account is already active (a trial), "Done" shows without a copy (`:194`, `263-266`).

The flag `in_new_account_flow` is in the core. After a restart, the app returns to step 5 (`LogInView.tsx:124`, `UI/App.tsx:345-377`).

Ombra core: same commands. It does not follow `url_override`.

### BH-34. Logout

1. "Log out" opens a dialog (`AccountView.tsx:81-94`). Connected: "You are currently connected to Obscura VPN. Logging out will disconnect you and reset preferences." Not connected: "Logging out will reset preferences." (`T:279-280`).
2. `stopTunnel`, then `logout` (`AccountView.tsx:43-54`).
3. Error: "Failed to log out", "Please report this error".

### BH-35. What logout and account change reset

- Reset: all core settings and caches, pins, last location, flags, DNS choices, connect at launch, the WireGuard key cache (`RL/client_state.rs:208-243`).
- Kept: `api_url`, `in_new_account_flow`, a list of old account numbers (upstream only).
- Kept outside the core: theme, login item, strict mode, web storage.
- The client sends no removal of the old key to the server.
- Ombra core: keeps no old account numbers (P3). A login while a tunnel waits keeps the tunnel settings (P12, `OC/client_state.rs:239-300`).

### BH-36. Delete account

Dialog (`AccountView.tsx:70-80`, `T:117-122`): "Account deletion is permanent." + "You will lose your existing credit." (if top-up credit is in the future) + "You must manually cancel your Apple subscription." (if active) + "If you log in again, a new account will be created with the same ID." Then `apiDeleteAccount`, then the logout steps (`:56-64`). Error: "Failed to delete account". Ombra core: same.

### BH-37. Account info fields

`API/types.rs:134-211`. Times are seconds since 1970. The core passes the JSON through (snake case).

| Field | Content |
|---|---|
| `id` | account number |
| `active` | the account can use the service |
| `has_paid` | a payment was made in the past |
| `current_expiry` | end date if nothing renews; none if it renews or is inactive |
| `auto_renews` | next charge date |
| `primary_funding` | `apple_subscription`, `free_trial`, `google_subscription`, `stripe_subscription`, `top_up`, `unknown`, or none |
| `top_up` | `{active, credit_expires_at}` |
| `stripe_subscription` | `{active, status, current_period_start, current_period_end, cancel_at_period_end}` |
| `apple_subscription` | `{active, status (1-5), auto_renew_status, renewal_date}` |
| `google_subscription` | `{active, status, auto_renew_status, expires_at}` |
| `free_trial` | `{active, expires_at}` |
| `free_month_on_next_payment`, `has_referrer`, `received_free_months`, `referral_code` | referral data |
| `nnn` | `{applied_months, claimed_months, share_id}` (promotion case) |
| `monero_pending_payments` | payments in progress |

The status also gives `account.last_updated_sec`.

### BH-38. Payment states (Account screen)

Source: `UI/common/accountPaymentState.ts:35-229`, cards `AccountView.tsx:108-305`.

Inactive account (`active` false):

| Condition | State | Heading | Second line |
|---|---|---|---|
| `has_paid` false | notStarted | "Top-up or subscribe to start using Obscura" | if `free_month_on_next_payment`: "You've got a referral! Top-up or subscribe and get a second month for free!" |
| `has_paid` true | expired | "Your account has expired" | "Top-up or subscribe to continue using Obscura." |
| expired with a failed payment | expired | "Account expired due to failed payment" | "Your subscription wasn't charged successfully." + "Please update your payment method via the App Store / Play Store to continue your subscription." (Stripe: the normal second line) |

"Failed payment": if `primary_funding` is a subscription, check that one. If it is `top_up`, check Apple, Google and Stripe. Else none (`:87-105`).

Active account, by `primary_funding`:

| Funding and condition | State | Heading | Second line |
|---|---|---|---|
| subscription, renewing, `auto_renews` set | renewing | "Subscription Active" | "Your subscription will renew automatically in {n} days on {date}." ("today" for 0). Plus "You have {n} months of extra credit once your subscription ends!" when top-up credit ends 1 full month or more after `auto_renews` |
| subscription, cancelled, `current_expiry` set | cancelled | "Subscription Canceled" | "You've canceled your subscription. Your account will remain active until {date}. ..." |
| `free_trial`, `current_expiry` set | freeTrial | "Free Trial" | "You're on a free trial until {date}. Top-up or subscribe to keep using Obscura after it ends." |
| `top_up`, Stripe active and `auto_renews` set | subscriptionAfterTopUp | "Using top-up until {date}" (`credit_expires_at`, else `auto_renews`) | "You have a pending subscription which will start automatically once your topped-up time runs out." |
| `top_up`, else `current_expiry` set | expires | see below | |
| all other cases: `auto_renews` set | renewing | "Subscription Active" | renew line |
| else `current_expiry` set | expires | see below | |
| else | active | "Account is active" | none |

State "expires":

- 10 days or more: "Paid Up", "Your account will expire in {n} days on {date}."
- Under 10 days: heading "{n} days until expiry" (or "hours" under 1 day, "minutes" under 1 hour). Second line "Your account expires soon on {date}." ("very soon" under 5 days; "Your account expires in {n} hours on {date}."). Then "Top-up or subscribe to continue using Obscura."
- The icon changes under 5 days.

Days, hours and minutes are floor values, never negative (`UI/common/api.ts:129-142`). Dates use the local date format.

Subscription status mapping (`accountPaymentState.ts:172-229`):

| Result | Stripe | Apple | Google |
|---|---|---|---|
| renewing | `active`, `trialing` without cancel at end | 1 with auto renew | `ACTIVE` with auto renew |
| cancelled | `active`/`trialing` with cancel at end; `canceled` | 1 without auto renew; 5 | `ACTIVE` without auto renew; `CANCELED`, `PENDING_PURCHASE_CANCELED` |
| payment failed | `past_due`, `unpaid` | 3, 4 | `IN_GRACE_PERIOD`, `ON_HOLD` |
| pending / paused / expired | `paused`; `incomplete`, `incomplete_expired` | 2 = expired | `PENDING`; `PAUSED`; `EXPIRED` |

Google values have the prefix `SUBSCRIPTION_STATE_` (`UI/common/api.ts:182-192`).

The detailed subscription list (status rows, "Period Start", "Period End", "Cancel at Period End", "Manage on obscura.com") is a phone screen only (`UI/components/PaymentManagementSheet.tsx`, `AccountView.tsx:454-462`).

### BH-39. Short account rules in the menu and sidebar

Swift reads only `active`, `auto_renews` and `current_expiry` (`SH/Account.swift:5-83`):

- Days left: 0 if inactive; none if `auto_renews` is set; else calendar days to `current_expiry`.
- "Ends soon": 10 days or less.
- Sidebar badge (`AP/ContentView.swift:128-150`): "expires soon" (over 3 days), "exp. in {n}d", "exp. today", "expired". Yellow, or red at 3 days or less.

### BH-40. When the app polls account info

| Trigger | Interval | Code |
|---|---|---|
| UI, logged in and online | 12 h; 60 s during account creation; 3 s during a store payment | `UI/App.tsx:309-320` |
| Account screen opens, "Refresh" | at once | `AccountView.tsx:38-41`, `393-421` |
| At `current_expiry` of an active account | then each 5 min | `UI/common/api.ts:205-230` |
| Status menu: no end date or end date past, data older than 5 min | about 30-60 s checks | `StatusMenu.swift:183-218`, `501-522` |
| Status menu: ends soon, data older than 12 h | | `StatusMenu.swift:510-514` |
| Connect error `accountExpired` | at once | `UI/App.tsx:88-90` |
| Errors | exponential random delay, 60 s at most | `UI/common/useLoadable.ts` |

The core does not poll by itself. Ombra Mac needs a poll in the daemon.

### BH-41. Links that the app opens

| Link | From | Account number in URL |
|---|---|---|
| `https://obscura.com/pay#account_id=<number>` | "Manage Payments", "Continue to payment" (`accountUtils.ts:138-140`) | **yes**, in the fragment |
| `https://obscura.com/account/tunnels#account_id=<number>` | "Manage Configurations" (`:146-148`) | **yes** |
| `https://obscura.com/subscription/stripe/checkout#account_id=<number>` | no caller found (`:142-144`) | **yes** |
| `https://obscura.com/check` | "Check my Connection" | no |
| `https://obscura.com/legal` | legal notice, About | no |
| `https://obscura.com` | About | no |
| `https://obscura.com/knowledge/dns-options` | help button of DNS Settings | no |
| `https://obscura.com/account/nnn/` | promotion | no |
| `https://obscura.com/download/ios/`, `/android/` | Apps | no |
| `mailto:support@obscura.net?subject=...&body=...` | Help | no |
| `https://discord.gg/xsP2Fp7s6r`, `https://matrix.to/#/...`, `https://x.com/obscuravpn` | Help | no |
| `provider_homepage_url`, `provider_url` | server info | no |

A fragment does not go to the server, but the browser history keeps it.

### BH-42. Referral and promotion

- Referral: the official client never sends a code. It only shows the text of BH-38 when `free_month_on_next_payment` is true. The web portal does referrals (`rust/UPSTREAM.md` P16). Ombra core can send one (`apiUseReferralCode`).
- Promotion "lock-in" (credit for a receipt): a pop-up and a banner when `account.nnn` is none and `apiServiceStatus.nnn.submissions_open` is true. Each closes one time for each account (`UI/components/LockInPromo.tsx:18-79`). It serves the vendor.
- Store promo codes and in-app purchase: iOS and Android only.

---

## 6. Status

### BH-43. Fields of the status stream

`RL/manager.rs:54-74`, `UI/common/appContext.ts:196-213`. Ombra: same fields (`OC/manager.rs:55-75`).

| Field | Content | UI use |
|---|---|---|
| `version` | uuid; changes with each change | long poll |
| `vpnStatus` | see BH-45 | all screens |
| `accountId` | account number or null | login state, number display, pay links |
| `account` | `{account_info, last_updated_sec}` or null | account states |
| `inNewAccountFlow` | bool | Create account screen |
| `pinnedLocations` | list | pins |
| `lastChosenExit`, `lastExit` | selectors | BH-27 |
| `apiUrl` | string | Developer |
| `autoConnect` | bool | Settings, launch |
| `featureFlags`, `featureFlagKeys` | map; names | Experimental |
| `useSystemDns`, `dnsContentBlock` | DNS choices | Settings |
| `localNetworkAccess`, `tailscaleBypass`, `wireguardBypass` | bool | Settings on other systems |

The status carries the full account number two times. Ombra Mac removes it (DESIGN F6).

### BH-44. Operating system status (host work)

`AP/OsStatus.swift:14-37`, `UI/common/appContext.ts:79-107`: `version`, `internetAvailable` (path monitor), `osVpnStatus` (`invalid`, `disconnected`, `connecting`, `connected`, `reasserting`, `disconnecting`), `srcVersion`, `strictLeakPrevention`, `debugBundleStatus {inProgress, latestPath, inProgressCounter}`, `canSendMail` (false on macOS), `loginItemStatus {registered, error}`, `navigationView`, `colorScheme`, `updaterStatus`.

Offline rule: `internetAvailable` false and idle gives the offline screens and disables connect (`UI/App.tsx:361`). A connect command while offline fails with `deviceOffline` (`AP/app_state.swift:243-246`).

### BH-45. Connection states

`RL/manager.rs:117-172`:

| Core state | Fields |
|---|---|
| `disconnected` | none |
| `connecting` | `tunnelArgs`, `connectError` (code or null), `reconnecting` |
| `connected` | `tunnelArgs`, `exit` (BH-23), `relay`, `clientPublicKey`, `exitPublicKey`, `transport` (`quic`, `tcpTls`; Ombra also `wireguardUdp`) |

`reconnecting` is true only when a live tunnel broke (`RL/manager.rs:151`). A new exit or a new network gives "connecting".

The UI adds two states (`UI/common/appContext.ts:235-242`, `UI/App.tsx:47-98`, `142-182`):

- "Disconnecting": from the click, or from the system state.
- "Changing Locations": a connect while connected.

The UI ignores a late `connected` while it disconnects (`App.tsx:146-149`). There are no finer progress steps (no "selecting relay" text).

### BH-46. Connect error codes

`RL/errors.rs:25-100`, `OC/errors.rs:25-110`. Text key `vpnError-<code>`.

| Code | Cause | Text |
|---|---|---|
| `accountExpired` | API: account not active | "Your account has expired" |
| `apiError` | other API error | "API request failed. Please make sure you are connected to the internet and no other VPN or firewall is running." |
| `apiRateLimitExceeded` | rate limit or proof of work | "API rate-limit exceeded. Please try again later." |
| `apiUnreachable` | request did not reach the API | "Unable to connect to the Obscura API. You may be offline or something is interfering with your connection." |
| `invalidAccountId` | API | "Account Number invalid (checksum failed)" |
| `noInternet` | no network interface | "Not connected to the internet" |
| `noLongerSupported` | API | "This client is too old, please update to the latest version to connect" |
| `noRelay` | all relays failed (Ombra: also no relay matches) | "Unable to connect to relay servers. You may be offline or something is interfering with your connection." |
| `noSlotsLeft` | tunnel limit | "You cannot have more than five active devices. Disconnect a device or delete a WireGuard config in your user portal" |
| `notLoggedIn` | no account | "Not logged in. Please log in to connect." |
| `other` | network config, no exit, route setup, tunnel handshake, and more | macOS: "An unknown error occurred, please send us a debug bundle which can be created from the status menu or the Help tab" |
| `udpHandshakeFailed` | Ombra only (Speed mode) | no official text |
| `deviceOffline` | Swift, connect while offline | "Device is offline" |

Ombra Mac needs its own texts for "other" and "noSlotsLeft" actions that fit its screens. A failed route or DNS setup gives `other` (`setOsNetworkConfig`).

### BH-47. Command error codes

`RL/manager_cmd.rs:43-129`; Ombra: same list. Text key `ipcError-<code>` (`T:204-229`).

| Code | Text |
|---|---|
| `apiAssociateAccountConflict` | "This subscription is already associated with another account." |
| `apiError` | "API request failed. Please make sure you are connected to the internet and no other VPN or firewall is running." |
| `apiInvalidAccountId` | "Account Number is invalid" |
| `apiNoLongerSupported` | "This client is too old, please update to the latest version for this functionality." |
| `apiRateLimitExceeded` | "API rate-limit exceeded. Please try again later." |
| `apiSaleNotFound` | "Invalid promo code." |
| `apiSignupLimitExceeded` | "Sign up limit exceeded. Please try again in a few hours." |
| `apiUnreachable` | "Unable to connect to the Obscura API. You may be offline or something is interfering with your connection." |
| `configSaveError` | "Could not save config" |
| `notLoggedIn` | "Not logged in. Please log in and try again." |
| `other` | "An unexpected error occurred. Please consider sending us a Debug Bundle." |

Swift adds `errorUnsupportedOnOS`, `updaterFailedToCheck`, `updaterFailedToStartInstall`, `purchaseFailed`, `failedToAssociateAccount`, `deviceOffline` (`SH/StringError.swift:11-17`).

### BH-48. Traffic counters

- `txBytes` and `rxBytes` count IP packet bytes inside the tunnel. Padding and headers do not count (`RL/quicwg.rs` `send` and receive).
- `connectedMs` is connected time.
- The three values add up over reconnects of one session. `connId` stays the same until a disconnect (`RL/tunnel_state.rs:74-91`).
- `latestLatencyMs` is the in-tunnel ping. No official screen shows it.
- Ombra core: same (`OC/tunnel_state.rs:83-101`).

### BH-49. Rates

`StatusMenu.swift:228-273`, `AP/StatusItem/BandwidthStatus.swift:44-96`:

1. Poll each 1 s while connected.
2. Rate = byte difference / `connectedMs` difference. Use it only if `connId` is the same. Else show 0.
3. Decimal units: B/s, KB/s (from 100 B/s), MB/s, GB/s, TB/s. One decimal under 100, none from 100.
4. Activity level 0 under 10 kB/s. The icon shows activity from level 1.

"Current Session" on Location = `connectedMs` as hh:mm:ss (`LocationView.tsx:406-422`).

---

## 7. Network behaviour

### BH-50. Settings of a connected tunnel

`EXT/NetworkSettings.swift:4-50`:

| Item | Value |
|---|---|
| Remote address shown to the system | `127.0.0.1` |
| MTU | 1280 |
| IPv4 | tunnel address /32, default route |
| IPv6 | tunnel address, prefix `min(p, 125)`, default route |
| DNS | servers from the API, match all (`matchDomains [""]`) |
| Proxy, search domains | not set |

Ombra core: it gives `dns`, `ipv4`, `ipv6`, `mtu`, `useSystemDns` in `OsNetworkConfig` (`OC/network_config.rs:127-141`). Routes and DNS publish are host work.

### BH-51. Traffic while the app connects or reconnects

- The core applies a placeholder config first: 10.75.76.77, an fc00 address, DNS 10.64.0.99, default routes, no packet sender. Packets drop (`RL/network_config.rs:46-53`, `RL/tunnel_state.rs:244-262`).
- This lasts for each attempt and between attempts.
- The block exists only while the tunnel process runs (`upstream-apple.md` UA-3).
- Without any network, upstream keeps the current settings and reports `noInternet` (`RL/tunnel_state.rs:365-377`).
- Ombra core: it keeps the real config during a reconnect of the same target (`OC/tunnel_state.rs:343`). It applies the placeholder also with no network when no tunnel is up.

### BH-52. Traffic outside the tunnel

- Relay sockets use the physical interface (`RL/net.rs:28-33`). API requests use it too, also while connected (`RL/client_state.rs:139-168`). So account, list and key requests show the real IP address.
- Apps that bind to the physical interface can go around the tunnel in default mode (`U/docs/traffic-enforcement.md:14`, `29`).
- DHCP and IPv6 neighbor discovery pass (`:32`).

### BH-53. Local network

- Default: open. The local subnet route is more specific than the default route (`traffic-enforcement.md:31`, `upstream-apple.md` UA-5).
- There is no switch on macOS. The core ignores `local_network_access` on Apple (`RL/tunnel_state.rs:241-242`, `UI/views/Settings.tsx:196-201`).
- Strict mode blocks the local network (`T:359`).
- Ombra core: the value is in the status and in the target state, but not in the macOS `OsNetworkConfig`. The daemon must read it (see `core-boundary.md` CB-6).

### BH-54. DNS block lists

- They work only with exits of "Mullvad VPN". The DNS server becomes `100.64.0.<n>` (`RL/network_config.rs:85-93`, `129-135`).
- `n` = ads 1 + trackers 2 + malware 4 + adult 8 + gambling 16 + social media 32.
- Ombra core: same (`OC/network_config.rs:109-117`).

### BH-55. System DNS mode

- The tunnel DNS matches only `invalid.obscura.net`, and failover is on (macOS 26) (`NetworkSettings.swift:36-42`). So an installed DNS profile answers.
- Text: "If you have a custom system DNS profile installed (e.g. NextDNS), enabling this option will make your connections use the custom DNS profile instead of Obscura's default DNS servers." (`T:139`).
- Without a profile, the path of the queries is not checked. It can be the router.
- Ombra core: it gives the flag `useSystemDns`. The daemon must give the same result without NetworkExtension.

### BH-56. On-demand kill switch (experimental)

- At a connect from disconnected, Swift sets `isOnDemandEnabled` with the rule "always connect" (`AP/TunnelProvider.swift:79`, `AP/app_state.swift:223-281`).
- A user disconnect turns on-demand off first (`app_state.swift:289-299`).
- Effect: the system starts the tunnel again after a failure or restart (Apple on-demand; not tested). It is not a packet filter.
- Ombra Mac: the daemon can keep its wish and reconnect. The pf lock is stronger.

### BH-57. Strict Leak Prevention

- Sets `includeAllNetworks` (`app_state.swift:191-221`). The system then blocks all traffic outside the tunnel, also the local network.
- A running tunnel applies its settings again (`PacketTunnelProvider.swift:336-379`).
- The value survives logout. A connected user cannot turn it off.
- Connect at launch waits 2 s more (`app_state.swift:61-64`).
- Texts (`T:357-361`): "Protects against routing table attacks from your local network"; "Enabling this feature also disables LAN access"; "Keep this feature turned off for a reliable connection. You may encounter (re)connection issues on macOS and iOS when this is turned on."; "You must disconnect from Obscura VPN to disable this option".

### BH-58. Restart, login, sleep, network change

| Event | Official behaviour | Core |
|---|---|---|
| Restart of the Mac | The core starts with the tunnel off (`RL/apple/ffi.rs:100`). It comes up only through on-demand or connect at launch | same flag `force_init_inactive` |
| Login | Login item starts the app with no window. Then connect at launch | host |
| Sleep | nothing (`PacketTunnelProvider.swift:213-216`) | |
| Wake | `wake()` sends a probe (`:218-222`, `RL/manager.rs:389-393`) | same `Manager::wake`; Ombra also ends a retry wait |
| New network | path monitor gives the first interface (`:55-72`); the core reconnects; the system shows "reasserting" on macOS 15+ (`:291-300`) | Ombra moves the tunnel to the new socket and keeps the exit. It waits 5 s for a network (`OC/tunnel_state.rs:624`) |
| No network | `noInternet`; offline screens | same |
| Other VPN app | tunnel disabled, notification | host |
| Tunnel broke | "Reconnecting", 1 s between attempts (`RL/tunnel_state.rs:177-186`) | Ombra: waits grow (BH-61) |
| Key age | a new WireGuard key after 30 days, at a disconnect (`RL/config/persistence.rs:638-645`, `RL/tunnel_state.rs:196-201`) | Ombra: also before each new tunnel (P14) |

---

## 8. What needs the vendor

### BH-59. Beyond the VPN API

| Item | Need |
|---|---|
| Payment, top-up, subscription | web pages on obscura.com (BH-41) |
| WireGuard config management | web portal |
| Referral use and share | web portal (Ombra core can send a code) |
| "Check my Connection" | web page |
| Legal and DNS help pages | web pages |
| Support | email, Discord, Matrix, X; the user sends the debug bundle |
| Updates | `pkgs.obscura.net` appcast (drop) |
| Promotion "lock-in" | web page and API state (drop) |
| Store purchases, offer codes | Apple and Google (drop) |
| Apps screen | download pages (drop) |
| Associated domains `webcredentials:obscura.com`, `.net` | Apple entitlement (`AP/client-macos.entitlements`) (drop) |

### BH-60. API calls of the client

User agent `obscura.net/macos/<version>` (`PacketTunnelProvider.swift:44-49`). Ombra Mac must use its own.

`POST token2`, `GET account`, `DELETE account`, `GET relays`, `GET exits2`, `POST tunnel`, `DELETE tunnel` (Ombra Speed mode), `POST cache_wg_key`, `GET status`, `POST referral/use` (Ombra only). Paths: `API/token.rs:46-48`, `API/cmd/`.

If the API host fails, the client tries the backup host, then no SNI (`API/client.rs` `send_http`). The test hosts of the debug bundle are apple.com and google.com.

---

## 9. Ombra core (`9e89bd8`) against upstream HEAD (`5b695de`)

### BH-61. Differences that a user can notice

| # | Upstream HEAD | Ombra core | User effect |
|---|---|---|---|
| 1 | Post-quantum tunnel switch | missing | One Experimental switch is not there. With it on, upstream offers Mullvad exits only (`RL/exit_selection.rs:62`) |
| 2 | Relay TLS offers X25519MLKEM768 by default | does not (`upstream-delta.md` UD-3) | not visible; weaker against later decryption |
| 3 | Drops packets with a wrong source address (`RL/quicwg.rs:423-453`) | sends them (UD-5) | not visible; privacy |
| 4 | Proof-of-work limit 60 s | 10 s (`API/client.rs:100`) | Login or account creation under load can fail with "rate-limit exceeded" (UD-6) |
| 5 | Retry each second | 0, 1, 3, 7, 15, 29 s (`OC/tunnel_state.rs:647-650`) | After a captive portal, the connect can come up to 30 s later, unless a wake or a change ends the wait |
| 6 | Same for account errors | 5 min wait (`:653-664`); ends when account info shows active | A paid account can stay "connecting" until a refresh |
| 7 | New network: full reconnect | QUIC and Speed mode move to a new socket (TCP/TLS reconnects); tunnel stays "connected" up to 5 s with no network | Fewer drops, same exit address |
| 8 | Flags and SNI apply at next connect | reconnect at once | A switch causes a short drop |
| 9 | Login follows `url_override` | refuses it (`OC/manager.rs:249-252`) | Vendor demo accounts fail |
| 10 | Relay race ends at 30 s | 20 s with no answer | "noRelay" comes sooner |
| 11 | No relay choice, no Speed mode | relay selector, `wireguardUdp`, code `udpHandshakeFailed` | more features |
| 12 | No referral command, key age fixed | `apiUseReferralCode`, `setWgKeyMaxAge` | more features |
| 13 | Plain `config.json` | encrypted when the host gives a key | not visible |
| 14 | `createDebugBundle` only on Android | on all systems | the daemon must block it |

Ombra also has fixes for stalls, padding ACK traffic, timers after sleep and lost handshakes (`rust/UPSTREAM.md` P44, P46-P52, Q1-Q3). A user sees fewer "Reconnecting" states. Speed on a Mac is not measured.

### BH-62. What is the same

Port 53 penalty (both 25 ms). Account states data: `primary_funding`, `has_paid` and all fields of BH-37 exist in the Ombra API crate. The new upstream field `eligible_for_friend_codes` is not used by the official UI. New upstream error kinds give the generic API error on both sides (UD-6).

---

## 10. Defects in the official app. Do not copy them

### BH-63. List of defects

1. Unpin removes each pin with the same city code in all countries. The filter compares `loc.country_code` with itself (`UI/views/LocationView.tsx:77-80`).
2. The status menu sends `refreshExitList` freshness 3600 as milliseconds, so 3.6 s (`StatusMenu.swift:491`, `SH/NetworkExtensionIpc.swift:26`, `RL/manager_cmd.rs:172-175`).
3. "Matches published key" shows without a comparison (BH-30).
4. During "Reconnecting", the button "Cancel" next to the city list sends a connect, not a cancel (`ConnectionView.tsx:605`, `614-621`; from code, not tested).
5. The promotion stores account numbers in web storage (`LockInPromo.tsx:22-23`).
6. Copy of the account number has no expiry and no "concealed" mark (`AccountNumberSection.tsx:30`).
7. The status with the account number goes into the system log (`app_state.swift:107`, UA-14).
8. "Traffic is protected" shows also without strict mode (`LocationView.tsx:326`).
9. With an active trial, account creation can end without a copy of the number (BH-33).

---

## 11. Open points

### BH-64. Conflicts for the lead

1. Padding default: official off; Ombra Android on; DESIGN F11 "always on".
2. LAN default: official open; Ombra Android closed. Owner direction E4 says open.
3. The official app has no pf lock. So "lock broken, connect anyway" matches the official default.
4. `setSniRelay`, `setApiUrl`, `setApiHostAlternate` are developer tools. `setApiUrl` sends the account number to another server.
5. The URL fragment with the account number: keep for parity, or copy the number and open the page without it.

### BH-65. Not found or not checked

- Behaviour of the tunnel at macOS user logout or user switch.
- Traffic in the time between a connect click and the first network config.
- The API rule that makes an account at the first token request (server code is not public here).
- What system DNS mode does without a DNS profile.
- What happens to routes when the extension crashes.
- A caller of `subscriptionUrl` and of `notifyConnectError`.
