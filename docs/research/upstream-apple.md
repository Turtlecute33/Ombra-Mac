# Upstream Apple client: what the official Obscura Mac app does (UA)

1. The official app is a route-only VPN by default: default routes into the tunnel, no firewall, and the on-demand "kill switch" is off.
2. Its only block in default mode is a placeholder tunnel that holds the routes while the core connects.
3. A `utun` + `pf` daemon can block more leaks. The official app is better at OS integration, captive portals, sandbox, notarization and supported API.
4. The tunnel protocol and servers are the same (same Rust core). Speed on this Mac is not measured.
5. New risks in the official app: the account number goes into the unified log, and downlink packets can lose their order (both from code, not measured).

## Scope and method

- `U` = `/private/tmp/ombra-mac-scratch/obscuravpn-client`, tag v1.189, commit `5b695de`.
- `H` = `/Library/Developer/CommandLineTools/SDKs/MacOSX27.3.sdk/System/Library/Frameworks`.
- Installed app: v1.189, inspected read-only. It was connected during the inspection (macOS 27.3.1).
- I did not read logs, keychains, VPN preferences or the content of `config.json`. I sent no test traffic.

## 1. Network settings

### UA-1 The provider applies one fixed shape of `NEPacketTunnelNetworkSettings`

| Field | Value | Evidence (under `U`) |
|---|---|---|
| `tunnelRemoteAddress` | `127.0.0.1` | `apple/Packet Tunnel Provider/NetworkSettings.swift:6` |
| `mtu` | 1280, real and placeholder config | `:8`; `rustlib/src/quicwg.rs:65`; `client_state.rs:403`; `network_config.rs:51` |
| IPv4 address | tunnel IPv4, mask /32 | `NetworkSettings.swift:10-13` |
| IPv4 routes | included: default. excluded: none | `:14` |
| IPv6 address | tunnel IPv6, prefix `min(p, 125)` | `:17-30` |
| IPv6 routes | included: default. excluded: none | `:31` |
| DNS servers | from the API. Mullvad exit with block lists: `100.64.0.<bitmask>` | `rustlib/src/network_config.rs:85-93,129-135` |
| DNS `matchDomains` | `[""]` | `NetworkSettings.swift:44` |
| DNS, "system DNS" mode | `["invalid.obscura.net"]` and `allowFailover` (macOS 26+) | `:36-41`; `H/NetworkExtension.framework/Headers/NEDNSSettings.h:86` |
| Search domains, proxy | not set | whole file |

- Implication: Ombra Mac needs the same values. The `/125` cap is necessary: the source says a smaller network gets no IPv6 default route.

### UA-2 The app sets only one protocol flag: `includeAllNetworks`

- Evidence: `apple/client/TunnelProvider.swift:79-85` sets `onDemandRules = [NEOnDemandRuleConnect()]`, `serverAddress = "obscura.net"` and `includeAllNetworks` (old value, else `false`). Only "Strict Leak Prevention" sets it to `true` (`app_state.swift:191-221`).
- A search of `apple/` finds no assignment of the other flags. The SDK defaults apply (`NEVPNProtocol.h:67-123`):

| Flag | Effective value | Has effect |
|---|---|---|
| `includeAllNetworks` | NO (strict mode: YES) | always |
| `excludeLocalNetworks` | NO (macOS default) | with `includeAllNetworks` or `enforceRoutes` |
| `enforceRoutes` | NO | always (ignored if `includeAllNetworks`) |
| `excludeAPNs` | YES | with `includeAllNetworks` |
| `excludeCellularServices` | YES | with `includeAllNetworks` |
| `excludeDeviceCommunication` | YES | with `includeAllNetworks` |
| `disconnectOnSleep` | NO | always |

- Upstream states the result: traffic of a socket bound to a device, and LAN traffic, are "default-allowed" on Apple (`docs/traffic-enforcement.md:14,29,31,50`). Apple states that a scoped connection supersedes the routing table ([Routing your VPN network traffic](https://developer.apple.com/documentation/networkextension/routing-your-vpn-network-traffic)).
- Even strict mode lets DHCP, captive-portal negotiation, APNs and device communication go outside the tunnel.
- Implication: `pf` can be stricter than each official mode.

### UA-3 A placeholder ("dummy") config is the block in default mode

- Evidence: while the core connects or reconnects, it applies the same routes with fixed private placeholder addresses and no packet sender, so packets are dropped (`rustlib/src/tunnel_state.rs:248-262`, `network_config.rs:46-53`, `apple/os_impl.rs:69-71`).
- If no network exists, the core keeps the current settings (`tunnel_state.rs:374`). The app refuses to connect offline (`app_state.swift:243-246`).
- The block exists only while the extension runs.
- Each reconnect changes the tunnel addresses two times (real, placeholder, real).
- Implication: Ombra Mac must keep the `utun`, its addresses and its routes during a reconnect. Ombra Android already keeps the TUN (patches P0.1, P33 in `rust/UPSTREAM.md`).
- VERIFY: open a long TCP connection, change Wi-Fi network, see if it survives.

### UA-4 macOS has no LAN switch. Default mode allows LAN. Strict mode blocks it

- Evidence: the LAN switch shows only on Android and Linux (`obscura-ui/src/views/Settings.tsx:196-201`). The core ignores the LAN setting on Apple (`tunnel_state.rs:241-242`). The strict mode switch says it "also disables LAN access", it is labelled "[Unstable]", it names "known macOS and iOS bugs", and you cannot turn it off while connected (`translations/en.json`, keys `strictLeakPrevention*`).
- Implication: a LAN allow/block choice is new function for Ombra Mac, not parity. Strict mode is the official defence against route attacks (TunnelVision).

### UA-5 Live state of this Mac agrees with the code, except IPv6

- Tunnel `utunN`: MTU 1280, IPv6 `/125`, flag `IS_VPN`, agent `VPN: Obscura VPN`, effective interface = `en0`, Wi-Fi (`ifconfig -v`).
- IPv4: the unscoped default route is on the tunnel. The Wi-Fi default route is scoped (`UGScIg`). The LAN subnet route stays on Wi-Fi, and `route -n get <LAN gateway>` gives Wi-Fi (`netstat -rn`).
- DNS: two resolvers on the tunnel (one supplemental, one default). A scoped resolver with the DHCP DNS stays on Wi-Fi (`scutil --dns`).
- IPv6: this network gave Wi-Fi no global IPv6. The route table has no unscoped IPv6 default route, also not on the tunnel. `route -n get -inet6 <public address>` gives "not in table". `scutil --nwi` still lists the tunnel as primary IPv6 interface.
- Implication: on this network IPv6 does not leave the Mac, and it does not use the tunnel. Do not assume that the official app gives IPv6 here.
- VERIFY: on an IPv6 network, run `route -n get -inet6 <public address>` and `curl -6` to an address test page, with the official app connected.

## 2. Packet flow

### UA-6 Uplink: batch from NetworkExtension, then one FFI call for each packet

- Evidence: `readPackets` gives an array. Swift calls `send_packet` once for each packet (`PacketTunnelProvider.swift:224-253`, `RustFfi.swift:42-46`). The FFI takes no copy (`apple/ffi.rs:145-149`). Rust takes two mutexes for each packet: `os_impl.rs:49-51` (`std::iter::once(packet)`) and `quicwg.rs:420-421`. It encrypts, copies the WireGuard message (`quicwg.rs:486`) and gives it to quinn or the TCP/TLS queue (cap 1000) (`quicwg.rs:1010-1027`). The network stack gets no backpressure.
- Implication: a daemon gets one packet for each `utun` read. A batch loop with one lock for each batch is possible and simple.

### UA-7 Downlink: one Swift `Task` and one `writePackets` call for each packet

- Evidence: the callback copies the packet into `Data` and starts `Task { packetFlow.writePackets([packet], ...) }` (`PacketTunnelProvider.swift:403-430`, `RustFfi.swift:135-138`). Rust copied it before (`quicwg.rs:411`).
- Separate unstructured tasks have no FIFO guarantee. Thus the official app can reorder downlink packets. This is from code, not measured.
- Implication: Ombra Mac must write downlink packets from one thread, in order. This is a possible speed advantage.
- VERIFY: compare `netstat -s -p tcp` (out-of-order count) before and after a large download through the official app.

### UA-8 Build and threads are generic. The Ombra core gains are not yet proved on a Mac

- Evidence: the extension uses a default multi-thread tokio runtime (`apple/ffi.rs:65`) and `dispatchMain()` (`main.swift:12`). Release profile: `codegen-units=1`, LTO, `panic=abort`, no `target-cpu` (`rustlib/Cargo.toml:18-22`). The binary is universal (`lipo -info`).
- The official tunnel `utun` shows `CHANNEL_DRV` and Skywalk agents. A channel data path that a daemon cannot use is possible.
- Ombra patches P4, P7, P11, P26-P28, P39, P52 and Q1-Q3 improve the data path, measured on Android only (`~/Documents/Github/android/Ombra/rust/UPSTREAM.md`). P10, P24 and P25 are in Android files and do not apply.
- The Ombra 8 MiB UDP receive buffer works on this Mac: `setsockopt(SO_RCVBUF, 8 MiB)` succeeds on a test socket (`kern.ipc.maxsockbuf` = 8388608; default 786896).
- Implication: claim no speed result before an A/B test on the same relay and exit.
- VERIFY: benchmark both apps. Also check whether NetworkExtension uses a channel path (Instruments is not available without Xcode; use `sample` on the extension as root).

## 3. Network changes, sleep, outer socket

### UA-9 `NWPathMonitor` gives the core one interface. Upstream then reconnects fully

- Evidence: the provider sends index and name of `availableInterfaces.first`, or none if the path is not satisfied (`PacketTunnelProvider.swift:55-72`). A new interface does not match the tunnel, so the core goes to "connecting", applies the placeholder config and runs a new relay race (`tunnel_state.rs:163-171,206-262`), with 1 s between attempts (`:177-186`). It also drops the cached API client (`client_state.rs:357-361`).
- Implication: use the Ombra core, which moves the connection to a new socket (P4, P50, Q3). The daemon must run its own path monitor and must never select its own `utun`.
- VERIFY: the Ombra core moves the socket on macOS with the `apple` or a new macOS `Os` implementation.

### UA-10 Sleep does nothing. Wake sends one probe

- Evidence: `sleep()` only logs; `wake()` calls the core (`PacketTunnelProvider.swift:213-222`). The core resets the liveness checker, sends a probe and allows 1 lost probe (`manager.rs:389-393`, `liveness.rs:10-11,96-110`). On macOS 15+ the provider sets `reasserting` while it reconnects (`PacketTunnelProvider.swift:291-300`). The source comment records unreliable sleep behaviour on macOS 14.
- Implication: a root daemon gets no `NSWorkspace` notifications. Use IOKit `IORegisterForSystemPower`. After wake, check routes and DNS again. `pf` rules stay loaded.
- VERIFY: which routes survive sleep and DHCP renewal for a daemon-owned `utun`.

### UA-11 The outer socket is bound to the physical interface, and API calls bypass the tunnel

- Evidence: the core binds relay sockets with the interface index (`rustlib/src/net.rs:28-33`, IPv4 only). The API client gets the interface name (`client_state.rs:139-168`; `obscuravpn-api` `src/client.rs:390-395`), and hyper-util uses `IP_BOUND_IF` (`hyper-util-0.1.21/src/client/legacy/connect/http.rs:888-914`). In addition, the system excludes the connections of a provider from its own tunnel (Apple DTS, [forum 711787](https://developer.apple.com/forums/thread/711787), read as a search excerpt).
- Result: account, exit-list and key requests go out with the real IP address, also while connected.
- Implication: a daemon has no system exclusion. It needs (a) `IP_BOUND_IF` (already in the core), (b) a scoped default route on the physical interface, (c) a `pf` pass rule for its own traffic. NetworkExtension keeps (b) itself (UA-5). Mullvad must make it (`talpid-routing/src/unix/macos/mod.rs:445-601`).

## 4. Secrets

### UA-12 Only the WireGuard private key is in the Keychain, and its accessibility class has no effect

- Evidence: generic password, service `obscura`, account `wireguard-sk`, `kSecAttrAccessibleAlwaysThisDeviceOnly` (`Keychain.swift:4-24`). The extension runs as root (`ps`). Such a process can use only the file-based (System) keychain ([TN3137](https://developer.apple.com/documentation/technotes/tn3137-on-mac-keychains)). `kSecAttrAccessible` is not supported for these items (`H/Security.framework/Headers/SecItem.h:89,185-189`).
- The key rotates when it is older than 30 days and the tunnel stops (`config/persistence.rs:638-645`, `tunnel_state.rs:196-201`).
- Implication: a daemon can use the System keychain in the same way. Do not expect more protection than "root only".
- VERIFY (owner): `sudo security find-generic-password -s obscura -a wireguard-sk /Library/Keychains/System.keychain` (attributes only, no `-w`).

### UA-13 `config.json` holds the account number and the auth token in plaintext

- Evidence: folder `/Library/Application Support/obscura-vpn/system-network-extension/` (`shared/InfoDict.swift:55-61`). Observed: folder `0755 root`, file `0600 root`. Fields include account ID, auth token, old account IDs and cached lists (`config/persistence.rs:229-285`). The WireGuard secret is not serialized (`Detached`, `#[serde(skip)]`, `:450-453`). The folder gets protection `completeUntilFirstUserAuthentication` (`PacketTunnelProvider.swift:500-506`). Writes are atomic (temporary file, sync, rename).
- Implication: Ombra Mac: folder `0700 root`. The Ombra core already has encrypted config (P13), removal of old temporary files (P22) and no old account IDs (P3). Encryption with a key that root can read protects backups and copies, not against root.

### UA-14 The app writes the account number to the unified log

- Evidence: each status change runs `logger.info("Status updated: \(debugFormat(status), privacy: .public)")` (`client/app_state.swift:107`). `debugFormat` uses `debugPrint` (`shared/Debug.swift`). `NeStatus` has `accountId` and no custom debug output (`shared/NetworkExtensionIpc.swift:45-57`). Both `Info.plist` files set log level and persistence to Debug and enable private data. The debug bundle copies these logs without redaction (`DebugBundle.swift:332-377`).
- Upstream's own type says that this number "should almost never be displayed" (`obscuravpn-api` `src/types.rs:45-52`).
- Implication: Ombra Mac must not log status structures. Log error classes only. Tell the owner: a debug bundle can contain the account number.
- VERIFY (owner, prints a count only): `log show --info --debug --last 1d --predicate 'subsystem == "net.obscura.vpn-client-app" AND eventMessage CONTAINS "accountId: Optional("' | grep -c accountId`.

### UA-15 Web links and AutoFill move the account number out of the app

- Evidence: payment and tunnel pages open with `#account_id=<number>` (`obscura-ui/src/common/accountUtils.ts:138-147`). The fragment does not go to the server, but it goes into browser history. The login field has `autoComplete='username'` (`views/LogInView.tsx:388`) and the app has `webcredentials` associated domains, so Password AutoFill can offer to save the number (likely).
- Implication: Ombra Mac should copy the number to a local-only clipboard and open the page without the fragment, or ask first.

## 5. Processes, IPC, lifecycle

### UA-16 Two processes: an unprivileged app and a sandboxed root extension

- Evidence (`codesign`, `spctl`, `ps`): app and extension have Developer ID, hardened runtime, notarization ("Notarized Developer ID"). The extension runs as root inside App Sandbox, with `network.client`, `network.server`, one app group and read-write on one folder.
- Measured once: app 31 MB RSS (without WebKit helper processes), extension 14 MB RSS, bundle 49 MB.
- Implication: a root daemon without sandbox is a larger attack surface. Keep it small. Keep UI, URL handling and parsing of web content out of it. A sandbox profile for a daemon is a deprecated interface.

### UA-17 IPC is JSON over `sendProviderMessage`, with long polls

- Evidence: request = `ManagerCmd` JSON, reply = `{ok_json}` or `{error}` (`TunnelProvider.swift:282-345`, `PacketTunnelProvider.swift:202-211`, `manager_cmd.rs:135-220`). Default 10 attempts, 10 s timeout each.
- Status: long poll `getStatus{knownVersion}`. Traffic: poll each 1 s while connected (`StatusMenu.swift:228-273`). Keep-alive `ping` each 30 s, a work-around for macOS bugs (`app_state.swift:130-149`).
- Connect: `startVPNTunnel(options: tunnelArgs)`, or `setTunnelArgs` if the tunnel is active (`app_state.swift:223-281`).
- The web view can send each core command through `jsonFfiCmd` (`command.swift:90-100`).
- The system lets only the containing app talk to the provider (VERIFY in Apple documentation).
- Implication: the daemon must do this check itself. Use a Unix socket, check the peer UID (`getpeereid`), and accept a short list of commands. Upstream Linux uses a socket with a group check (`rustlib/src/linux/ipc.rs:20-23,150-166`).

### UA-18 By default no tunnel starts after a reboot until login

- Evidence: login item with `SMAppService.mainApp`, asked at first start (`LoginItem.swift`, `startup.swift:268-279`). A login launch shows no window (`ClientApp.swift:43-52`). "Connect at launch" runs in the app, not in the extension (`app_state.swift:54-101`). The core starts with the tunnel forced inactive (`apple/ffi.rs:100`). On-demand is enabled only with the feature flag `killSwitch`, default off (`app_state.swift:223-281`), and disabled on user disconnect (`:289-299`).
- On demand is not a leak protection: "VPN On Demand wasn't designed as a mechanism to prevent 'leaks'" (Apple DTS, [forum 778896](https://developer.apple.com/forums/thread/778896)). The UI text of the switch promises more ("automatically blocks all internet traffic").
- Implication: a LaunchDaemon that loads `pf` rules at boot is stronger. A short window before launchd starts it stays.
- VERIFY: with the switch on, reboot, do not log in, capture traffic at the router.

### UA-19 Quit does not always disconnect

- Evidence: "Quit and Disconnect" stops the tunnel, then quits (`StatusMenu.swift:309-314`). Command-Q in the app menu only closes the window (`ClientApp.swift:153`). No terminate handler exists, so other quits keep the tunnel (likely). If another VPN app takes over, the extension posts a notification (`PacketTunnelProvider.swift:150-167`). The extension calls `exit(0)` after stop, to avoid macOS bugs (`:91-104,194-199`).
- When the extension dies, the system removes the tunnel settings and traffic goes direct, unless strict mode is on (VERIFY by test).
- Implication: in Ombra Mac, `pf` rules stay when the daemon dies (fail closed). Give a clear way to remove them.

### UA-20 Install needs two system approvals. An update must stop the tunnel

- Evidence: system extension approval, then VPN configuration approval, then the login item question (`startup.swift`, `initNetworkExtension.swift`). A new extension version with an active tunnel needs "Disconnect and Update" (`initNetworkExtension.swift:103-108`, `macOS/UpdateSystemExtensionView.swift:27`).
- For Ombra Mac: `SMAppService` daemons need notarization: "Apps that contain LaunchDaemons must be notarized" (`H/ServiceManagement.framework/Headers/SMAppService.h:55`). Without it, install a plist in `/Library/LaunchDaemons` with `sudo` (`:57-58`).

## 6. User-visible features

### UA-21 Status menu (native AppKit and SwiftUI)

- Menu bar icon: disconnected, 3-frame connect animation (reverse for disconnect), connected with up/down activity and a green dot (`StatusMenu.swift:555-615`).
- Toggle row with status text: Connected to city, Connecting, Reconnecting, Disconnecting, Not Connected. Hover shows "Click to Cancel" or "Connect to city" (`ObscuraToggle.swift:43-124`).
- "Connect via...": Quick Connect, Pinned Locations, current selection, More Locations (opens the window).
- "Open Obscura Manager..." (Command-O).
- Account warning row when the account expires soon or is expired.
- "Live Usage": upload and download rate.
- "Create Debug Bundle", "View Latest Debug Bundle", version string, "Quit and Disconnect".

### UA-22 Notifications

- "Automatic connect failed", "Tunnel was disabled by another VPN app", "Error Creating Debug Bundle" (`app_state.swift:85-90`, `PacketTunnelProvider.swift:157-167`, `StatusMenu.swift:333-338`). `notifyConnectError` exists but nothing calls it.
- An expired account opens the account page (`app_state.swift:111-119`).

### UA-23 Main window (web view; the owner will not copy the web view)

- Start screens: extension approval with video, VPN permission, login item question, errors.
- Login, new account with number, payment link.
- Connection: connect, disconnect, current exit, "check my connection".
- Location: list, search, pin, last chosen, provider, exit public key, server information, traffic of the session.
- Account: show and copy the number, status and expiry, payment and WireGuard config pages, delete account, log out.
- Settings: Obscura DNS with 6 block lists (ads, trackers, malware, adult, gambling, social media) or system DNS profile; rotate WireGuard key; connect at launch; open at login; theme.
- Experimental: on-demand kill switch, strict leak prevention, packet padding, small MTU, TCP/TLS transport, post-quantum tunnel (`Settings.tsx:213-231`, `config/feature_flags.rs`).
- Help (email, Discord, Matrix), About (version, updates, licences), Apps (QR code), hidden Developer view (Command-Shift-D), theme shortcut Command-J, deep links `obscuravpn:///open|account|location|payment-succeeded`.
- Implication: a minimal Ombra Mac needs: log in, connect, location choice, DNS mode and block lists, account status, padding and transport. All exist as core commands. Create account and payment can stay on the web.
- Note: with system DNS mode and no DNS profile, queries can go to the router outside the tunnel. VERIFY by capture. Do not copy this mode without a test.

## 7. Parity: official app against `utun` + `pf` daemon

### UA-24 Neither side wins on all properties

The daemon column is a design target. It does not exist yet.

| Property | Official app | `utun` + `pf` daemon | Stronger, and why |
|---|---|---|---|
| Kill switch during reconnect | placeholder routes; LAN and bound sockets pass | `pf` blocks all but the daemon | Daemon: filter, not only routes |
| Kill switch after tunnel process crash | routes go away; strict mode blocks (both VERIFY) | kernel keeps rules | Daemon |
| DNS leaks | default resolver in tunnel; scoped resolver and router DNS stay reachable | can block DNS outside `utun` | Daemon, if rules are correct |
| IPv6 | /125 and default route requested; not routed on this network (UA-5) | can block all IPv6 outside `utun` | Daemon for blocking; equal for transport (VERIFY) |
| Route attacks, bound sockets | only strict mode | blocked by interface | Daemon |
| Inbound and injection from LAN | upstream names a Linux defence only | can block | Daemon |
| Boot before login | nothing, or on demand (VERIFY) | rules load at boot | Daemon (short window stays) |
| Sleep and wake | system restores settings | daemon must restore routes and DNS | Official (integration); daemon fails closed |
| Network change | system keeps scoped routes and DNS | daemon code | Official |
| Captive portals | strict mode excludes them; scoped sockets bypass routes | blocked unless allowed | Official |
| System UI, other VPN apps | System Settings entry, system arbitrates | none; conflicts possible | Official |
| Updates | Sparkle, signed, automatic check | manual or `brew` | Official gets fixes sooner; daemon is more private |
| Install | 2 approvals | `sudo` install | Official |
| Tunnel process | root in App Sandbox | root, no sandbox | Official |
| IPC access control | system | own code | Official |
| Signature | Developer ID, notarized | self-signed or ad hoc | Official |
| Logs | account number in log (UA-14) | can log nothing | Daemon |
| API status | supported | `pf` is not API (UA-25) | Official |
| Speed | UA-6, UA-7 | UA-8 | Unknown; measure |

### UA-25 Apple says that `pf` is not API

- Evidence: [TN3165](https://developer.apple.com/documentation/technotes/tn3165-packet-filter-is-not-api): "It is not considered API. Do not use Packet Filter in a software product that you distribute to a wide audience." It names conflicts with rules of the user, the system and other products.
- Mullvad needed NAT redirect rules on macOS 14.6 to 15.0, because Apple services went around the tunnel (`talpid-core/src/firewall/macos.rs:25-42,275-286`).
- Implication: acceptable for a personal app on one Mac, but state it. After each macOS update, run a leak test.

### UA-26 Captive portals are the clearest user-visible loss

- Evidence: the system always excludes captive-portal negotiation from `includeAllNetworks` ([Apple](https://developer.apple.com/documentation/networkextension/nevpnprotocol/includeallnetworks)). Mullvad answers captive-portal DNS names with its own resolver in the blocked state (`talpid-core/src/resolver.rs:62-65,104`).
- Implication: a `pf` kill switch needs an explicit, time-limited "captive login" action, or the user must disconnect.

### UA-27 Honest answer to "will it be worse than the standard app?"

- Same: protocol, relays, exits, tunnel encryption and padding (same core and API).
- Can be better: leak blocking, logs, no update check, no web view, smaller app.
- Worse: captive portals, sleep and network-change maturity, system integration, sandbox, notarization, supported API, automatic fixes, number of features.
- Not known: speed and battery on this Mac.
- The main risk is our own code: route, DNS and `pf` handling is new, root code. A bug there can leak or can cut the network.

## 8. Conflicts with the owner goals

### UA-28 Sparkle checks for updates automatically

- Evidence: installed `Info.plist`: `SUFeedURL` = `https://pkgs.obscura.net/macos/appcast.xml`, `SUScheduledCheckInterval` = 21600 (6 h); `client/Info.plist` sets `SUEnableAutomaticChecks`. `SparkleUpdater.swift:15-18` starts two updaters. The UI also checks at load (`obscura-ui/src/App.tsx`, `commands.checkForUpdates`).
- Implication: no Sparkle, no update check (owner Mac rules).

### UA-29 The web view is large and has wide rights

- Evidence: `WKWebView` with `allowUniversalAccessFromFileURLs` and a bridge to all core commands (`Webviews/ObscuraUIWebView.swift:14-20`). React, Mantine and more (`obscura-ui/package.json`).
- Implication: SwiftUI only. No bridge, no URL scheme.

### UA-30 I found no analytics, telemetry or crash reporter

- Evidence: `otool -L` shows only system frameworks and Sparkle. The only Swift packages are Sparkle and `swift-collections`. `package.json` has no analytics package. A search of `apple/`, `rustlib/` and `rustlib/Cargo.lock` for common SDK names finds nothing. Service status, account and lists come from the Obscura API.
- Say this in the comparison: the official app is not a tracking app.

### UA-31 StoreKit is iOS only. Associated domains exist on macOS

- Evidence: `import StoreKit` is under `#if os(iOS)` (`app_state.swift:2-5`); the Mac binary does not link StoreKit. Entitlements: `webcredentials:obscura.com` and `.net`. URL scheme `obscuravpn` in `Info.plist`.
- Implication: omit both. We cannot get associated domains without a paid team in any case.

### UA-32 Background work is more than necessary

- Evidence: account poll each 12 h in the UI (60 s during sign-up, 3 s during payment) (`App.tsx:311-319`); more polls near expiry (`StatusMenu.swift:501-523`); exit list each 3660 s (`StatusMenu.swift:538-545`); service status at UI load; two 0.5 s timers (`StatusMenu.swift:565`, `ObscuraToggle.swift:28`); 30 s ping.
- A promotion popup and banner ("lock-in" credit) show when the API opens submissions (`components/LockInPromo.tsx`).
- Implication: fetch lists when the menu opens; event-driven status; no timers when idle; no promotions.

### UA-33 The debug bundle collects much data and calls third parties

- Evidence: full `system_profiler`, `sysctl -a`, `ifconfig`, routes, ARP, logs; `dig` and `curl --insecure` to `apple.com`, `google.com` and the API (`DebugBundle.swift:675-720`). The user starts it.
- Implication: omit it. A short, readable local status dump is sufficient.

## Open questions

1. Does the on-demand tunnel start before login on macOS 27? (UA-18)
2. What happens to routes when the official extension is killed? (UA-19)
3. Does the official app route IPv6 on an IPv6 network? (UA-5)
4. Speed and CPU of both on the same relay and exit, and the downlink reorder count. (UA-7, UA-8)
5. Does `pf` on macOS 27 block all scoped sockets of Apple services? (UA-25)
6. Does a daemon-made `utun` keep its routes across sleep and DHCP renewal? (UA-10)
7. Owner decisions: kill switch always on while connected? LAN default? Captive-portal action? Is `pf` (not API) acceptable?

## Recommendations

1. Keep the official network shape: IPv4 /32, IPv6 /125, MTU 1280, DNS from the API, default routes (plus `pf`).
2. Keep `utun`, addresses, routes and rules constant during each reconnect.
3. Block with `pf` from "user wants connected" until "user disconnects". Load the rules at boot. Pass only: loopback, `utun`, DHCP, IPv6 neighbor discovery, the daemon's own flows, and LAN if the user allows it. Block DNS outside `utun` also for LAN.
4. Keep the physical scoped default route and use `IP_BOUND_IF`. Watch network changes and power in the daemon.
5. Unix socket with peer-UID check and a short command list.
6. Folder `0700 root`, encrypted config, key in the System keychain. Never log account data.
7. No Sparkle, web view, URL scheme, associated domains, debug bundle or promotions.
8. Before the owner stops use of the official app, pass a leak test: reconnect, kill the daemon, reboot, sleep/wake, IPv6 network, captive portal, DNS to the router.
9. Keep the official app as fallback. Do not connect both at the same time.
