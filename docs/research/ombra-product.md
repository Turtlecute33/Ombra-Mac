# Ombra Mac research: product, features and fixed decisions (OP)

Summary
1. Keep the identity of Ombra: the name, the moon icon, the orange palette, GPL-3.0, no telemetry, entry and exit choice, and Stealth with padding as the default.
2. Ombra Mac 0.1 is a menu bar app with 12 user actions. Drop account creation, split tunnelling, custom DNS, debug bundles and theme options.
3. The daemon must own the settings and push them to the core again after each login and logout. Core defaults differ from Ombra defaults.
4. The daemon must not forward raw core commands. Some commands let a local process send the account number to another host, or make root write files.
5. It is not only "better or worse". The Ombra core lacks the post-quantum key exchange of the official app 1.189. New root code has no audit. A `pf` kill switch can be stronger than the official default. Speed on macOS is not measured.

Path aliases: `A/` = `~/Documents/Github/android/Ombra/app/src/main/java/app/ombra/`. `R/` = `~/Documents/Github/android/Ombra/app/src/main/res/`. `C/` = `~/Documents/Github/android/Ombra/rust/obscura-core/src/`. `O/` = `~/Documents/Github/android/Ombra/`. `U/` = `/private/tmp/ombra-mac-scratch/obscuravpn-client/` (tag v1.189).

## Findings: identity and decisions

### OP-1 The identity is fixed
Evidence: `O/docs/DESIGN.md:26-51`, `:159`, `:302-312`; `O/README.md:127-134`; `~/.cargo/git/checkouts/obscuravpn-api-*/e94483e/doc/user-agent.md`.
Implication for Ombra Mac:
- Name: "Ombra" (project: Ombra Mac). Add the line "not made by Obscura".
- Licence: GPL-3.0-only. The core is GPL-3.0-only with a linking exception.
- Do not use Obscura mascots, wordmark or icons.
- User-Agent: `Ombra-Mac/<version>`. It holds an identity and a version that increases. It holds no user or device data.
- Text is English only. A decision that is made stays made.

### OP-2 The icon is a moon disc in light and shadow on brand orange
Evidence: `R/drawable/ic_launcher_foreground.xml`, `R/values/colors.xml`, `R/drawable/ic_launcher_monochrome.xml`, `R/drawable/ic_notification.xml`, `O/docs/images/icon.png`.
- Background `#FF6025`. Viewport 108. Disc diameter 48, centre (54,54).
- Lit crescent, white: `M54,30 A24,24 0 0,0 54,78 A10,24 0 0,1 54,30 Z`.
- Shadow, `#1B1D20`: `M54,30 A10,24 0 0,0 54,78 A24,24 0 0,0 54,30 Z`.
- One-colour form: the crescent is solid and the shadow has 40 % alpha.
- Status glyph, viewport 24: `M13,4 A8,8 0 1,0 13,20 A4,8 0 1,1 13,4 Z`.
Implication: Generate the `.icns` from these paths. Use the status glyph as the template image of the menu bar.
VERIFY: Build the `.icns` and look at it in Finder on macOS 27. Check that the system does not put it in a second frame.

### OP-3 Use the palette of `Color.kt`, not the text of DESIGN §8
Evidence: `A/ui/theme/Color.kt:14-125`. The code tunes the text colours for 4.5:1 contrast (`ThemeContrastTest`). DESIGN §8 (`DESIGN.md:304-307`) names `#2FA73B` and `#F4352F`; the code does not use them for text.

| Role | Dark | Light |
|---|---|---|
| Brand fill / gradient | `#FF6025`, `#FF7A49` to `#FF6025` | same |
| Primary (tint, text) | `#FF7A49` | `#B33A12` |
| Window background | `#1B1D20` | `#F6F8F7` |
| Panel | `#222528` | `#EEF1F0` |
| "Protected" green | `#4CC35A` | `#1A7228` |
| Error red | `#FF7D75` | `#C02A24` |

Implication: Set one `.tint` from the primary pair. Use green only for "Protected". Put ink `#1B1D20` on orange fills.

### OP-4 Keep the words. Replace the fonts and the Material UI
Evidence: `R/values/strings_ui.xml`, `strings.xml`, `strings_locations.xml`; `DESIGN.md:311-312`; `~/Documents/Github/Mega/MegaGlass/macos/CLAUDE.md` ("system text styles only", Liquid Glass, SF Symbols).
Implication:
- Keep: "Protected", "Not protected", "Connecting", "Reconnecting", "Cannot connect", "Stealth", "Speed", "TCP/TLS", "Entry relay" ("sees your IP"), "Exit" ("sees your traffic"), "Fastest".
- Keep the honest protocol descriptions (`strings_settings.xml`, `connection_*_detail`).
- Use SF Pro and SF Mono. Do not bundle Manrope or JetBrains Mono. The Mac rules win for Mac matters.

### OP-5 These rules of Ombra also bind the Mac app
Evidence: `DESIGN.md:49-51`, `:396-406`, `:495-497`; `O/README.md:39-45`; `O` git log (owner releases); Mac `CLAUDE.md`.
- No analytics, no crash reporter, no third-party SDK, no update check, no Sparkle.
- The UI makes no network call. Only the Rust core uses the network.
- No in-app payment. No WebView.
- Speed mode never falls back to Stealth or the reverse without a user action.
- Never make or use a real account in a test. The owner does live tests.
- Mac rules add: Swift 6, SwiftPM only, zero third-party Swift packages, hardened runtime, a DMG and a Homebrew cask, a stable self-signed identity.
- Conflict: the Mac rules give macOS 26 as the minimum. This project asks for macOS 27 only. The project rule can override. See "Open questions".

Implication: Copy these rules into the project `CLAUDE.md` and `DESIGN.md` of Ombra Mac.

### OP-6 The hosts the app connects to
Evidence: `O/README.md:66-81`; `C/constants.rs:6-12`; `C/client_state.rs:1161-1202`; `A/ui/Links.kt:19`.
- Obscura API `v1.api.prod.obscura.net` (seed address `66.42.95.12`).
- Backup API domain `crimsonlance.net`. A user host can follow it (Advanced setting).
- Entry relays from the relay list (QUIC, TCP or UDP; ports from the API). The exit is reached only through the relay.
- Default relay SNI `example.com`.
- Debug bundle only: `www.apple.com`, `apple.com`, `google.com`, and the API.
- Browser only: `obscura.com/pay#account_id=...`, `obscura.com/legal`, the source link and the support links.
Implication: Publish the same list. Drop the debug bundle and the user host, so 0.1 has two API names and the relays.
VERIFY: The API name lookup uses `getaddrinfo` (`C/dns.rs:73`). On macOS `mDNSResponder` sends that query, not the daemon. Test that the `pf` rules let the API lookup work, or make the daemon resolve on its own socket.

### OP-7 Privacy promises: which ones a Mac can keep
Evidence: `O/README.md:39-62`.

| Promise on Android | Mac |
|---|---|
| No analytics, no trackers, no SDKs | Keep |
| WireGuard key and config encrypted | Keep, new key storage (OP-14) |
| New WireGuard key each 30 d, 1 d or connect | Keep |
| No log files by default | Keep |
| Account screens block screenshots | Cannot promise (OP-19) |
| Screen lock guards the account number | Keep (LocalAuthentication) |
| Copied number cleared after 60 s | Keep |
| API calls go outside the tunnel | True on Mac too. Tell the user |
| API sees app name and version | Keep the statement |
| Referral switch on account creation | Does not apply without account creation |

Implication: The README of Ombra Mac states only the promises that a test on the Mac confirms.

## Findings: feature inventory

Legend: KEEP = same behaviour. MAC = needs a Mac form. DROP = not in the Mac app. "0.1" = in the first version. Defaults come from `A/ipc/Settings.kt:19-52` unless the row names another file. Screen facts come from `DESIGN.md:314-355` and the string files.

### OP-8 Connect and locations

| Feature | Default | Verdict | Reason |
|---|---|---|---|
| Connect / disconnect | off | KEEP 0.1 | Main function |
| Connect when the app opens | off | MAC 0.1 | "Open at login" plus restore of the wanted state by the daemon |
| Exit: Fastest, country, city | Fastest | KEEP 0.1 | Product identity |
| Exit: single server | none | KEEP later | A long list does not fit a menu |
| Rotate exit (next server, same city) | button | KEEP 0.1 | One menu item; helps with blocked exit addresses |
| Entry relay: Fastest or a choice | Fastest | KEEP 0.1 | Product identity; upstream has no such choice |
| Pinned exits / pinned relays | none | MAC 0.1 (exits) | Keep pins in app preferences; no core call |
| Location search | n/a | DROP 0.1 | Menus have type-select |
| Route: This device, Entry, Exit, Internet | shown | MAC 0.1 | Two menu lines |
| Live rates, latency, session time | shown | MAC 0.1 | Poll only while the menu is open |
| Details: relay address, ports, exit key, own key, operator link | hidden | MAC 0.1 | Lets the user check the exit key |
| Connect errors with one-tap fix; transient errors after 5 s; fatal at once | on | KEEP 0.1 | `A/ui/connect/ConnectErrors.kt` |
| Haptics, shape morph, predictive back | on | DROP | No Mac equivalent that has a function |

Implication: The menu holds the daily actions. One small window holds login, account and details.

### OP-9 Protocols, network and DNS

| Feature | Default | Verdict | Reason |
|---|---|---|---|
| Stealth (WireGuard in QUIC) | selected | KEEP 0.1 | Main mode |
| TCP/TLS | off | KEEP 0.1 | Networks that block UDP |
| Speed (WireGuard over UDP) | off | KEEP 0.1 | Core has it. It holds an account slot; the core must delete the tunnel (`C/udp_tunnel.rs:1-5`) |
| Packet padding (Stealth) | **on** | KEEP 0.1 | Security default. The core default is off |
| Small-MTU compatibility | off | DROP 0.1 | Troubleshooting knob |
| Speed tunnel MTU 1280-1420 | 1280 | DROP | Keep the safe fixed value |
| Local network access | **off** | MAC 0.1 | The daemon must do it in routes and `pf` (OP-13) |
| Split tunnelling by app | off | DROP | Per-app routing needs an Apple entitlement that we do not have. VERIFY |
| Kill switch (Android: status of a system setting) | system | MAC 0.1 | The app must own it with `pf`. On while the user wants the VPN |
| Network change and wake handling | on | MAC 0.1 | Daemon must watch routes and sleep/wake and call `wake` |
| Obscura DNS through the tunnel | on | KEEP 0.1 | No leak |
| DNS block lists (ads, trackers, malware, adult, gambling, social) | all off | KEEP 0.1 | One core command; Mullvad exits only |
| Custom DNS servers | none | DROP 0.1 | Extra route and validation code |
| Use the network DNS | off | DROP | It is a deliberate leak |
| Private DNS warning | on if strict | MAC 0.1 | Warn when an encrypted DNS profile overrides the tunnel DNS. VERIFY with `scutil --dns` and a test profile |
| Relay SNI host | none | DROP 0.1 | Censorship knob |
| Backup API host | none | DROP | Gets the account number and token (OMBRA-SEC-007) |

Implication: Keep the security defaults (padding on, LAN blocked). Drop the expert knobs.

### OP-10 Account
Evidence: `A/vpn/CoreController.kt`, `A/ui/Links.kt`, `A/ui/ScreenLock.kt`, `A/ui/components/Clipboard.kt`, `O/docs/research/product.md` 1.11-1.13.

| Feature | Default | Verdict | Reason |
|---|---|---|---|
| Log in with 20 digits, local Verhoeff check | - | KEEP 0.1 | A typo makes no network call |
| Create account, trial check, "write it down" flow | - | DROP 0.1 | The web portal and Ombra Android can do it |
| Referral switch at creation | **on** | DROP | Follows from no creation |
| Account status, days left, check now; auto refresh at start, login, 12 h | - | KEEP 0.1 | The user must see expiry |
| Add time (payment page in the default browser only) | - | KEEP 0.1 | The link holds the number. Do not show an app chooser |
| Show / copy the number | hidden | MAC 0.1 | LocalAuthentication; concealed, transient, this-host pasteboard; clear after 60 s |
| Log out (also deletes WireGuard key, logs, bundles) | - | KEEP 0.1 | `A/vpn/RequestHandler.kt` |
| Delete account | - | DROP 0.1 | Destructive and rare. Use Ombra Android. VERIFY that the web portal can do it |

Implication: The Mac app manages one existing account. It does not create or delete accounts.

### OP-11 App, privacy, diagnostics

| Feature | Default | Verdict | Reason |
|---|---|---|---|
| Theme: system, dark, light | system | DROP | Follow macOS |
| Wallpaper (dynamic) colours | off | DROP | One brand tint |
| Block screenshots everywhere | off | DROP | Not reliable (OP-19) |
| Hide overlay windows | on | DROP | No macOS equivalent |
| Hide details in notification and tile | on | MAC 0.1 | The menu bar icon shows state only, never a location |
| Foreground notification with Disconnect | on | MAC | The menu bar item replaces it. Notify only when the user must act |
| Quick Settings tile | - | MAC 0.1 | The menu bar item |
| App shortcuts Connect / Disconnect | - | MAC 0.1 | Menu key equivalents. No App Intents |
| WireGuard key age: 30 d, 1 d, each connect | 30 d | KEEP 0.1 | Limits session linking at the exit |
| "New key pair" button | - | DROP 0.1 | "Each connect" covers it |
| Diagnostics logs | off | DROP UI | Fixed warn level |
| Debug bundle with consent | - | DROP 0.1 | Probes third-party hosts and holds network data |
| Core console | debug only | DROP | Never ship it in a root daemon |
| About, "who sees what", licences, source, terms | - | KEEP 0.1 | GPL duty and honesty |
| Speed test tips | - | DROP | Docs can hold them |
| Support links (donate, X, Nostr) | - | KEEP 0.1 (About) | They open in the browser |
| Donation card (day 7, then each 90 days) | on | DROP 0.1 | A pop-up adds code to a menu bar app. Owner decides |
| Battery restriction hint | - | DROP | Android only |

Implication: No settings window with tabs is necessary. Most options fit in the menu.

### OP-12 Settings belong to the client. The core forgets them
Evidence: `DESIGN.md:266-270`; `A/vpn/CoreController.kt:84,99,183,226`; `A/vpn/SettingsSync.kt:19-42`; `C/config/feature_flags.rs:13` (`Option<bool>`, unset = off).
Login and logout reset the core config. Ombra stores the settings and pushes all of them at start, after login and after logout. `setTunnelArgs` goes last.
Implication: Put this logic in the daemon (Rust port of `CoreController` + `SettingsSync`). Without it, padding is off after each login.

### OP-13 On macOS the core applies no LAN rule and gives no routes
Evidence: `C/network_config.rs:127-141` (`routes` is Android only, `local_network_access` is Linux only); `C/tunnel_state.rs:334-335,546-547` (`let _ = local_network_access`).
Implication: The daemon must make the default routes, the LAN exception and the `pf` rules itself. `setLocalNetworkAccess` has no effect on the Mac data path.
Note: The official Mac app sets only a default route and has no LAN switch (`U/apple/Packet Tunnel Provider/NetworkSettings.swift`; `U/obscura-ui/src/views/Settings.tsx:196-200`). So it lets LAN traffic pass. "LAN blocked by default" is stricter and can break printers, AirPlay or AirDrop.
VERIFY: Test AirDrop, Handoff, AirPlay and a printer with the final `pf` rules.

## Findings: security

### OP-14 The DESIGN security checklist, mapped to the Mac
Evidence: `DESIGN.md:419-467`; `O/app/src/main/AndroidManifest.xml`; `R/xml/data_extraction_rules.xml`; `A/vpn/KeystoreVault.kt`.

| Android item | Mac form |
|---|---|
| No backup, data extraction rules | Exclude the daemon data folder from Time Machine (OP-17) |
| WireGuard key under an Android Keystore key | Key outside `config.json`. The core has `WgKeyStore::Keychain` with host callbacks (`C/apple/ffi.rs`) |
| `config.json` AES-256-GCM (P13); plain text if the key store fails | Same core feature (`config_key`). Do not fall back to plain text without a clear alert |
| `FLAG_SECURE`, overlay block | OP-19. Mask the number by default |
| Only the launcher, VPN service and tile are exported; binder UID check | The local socket is the exposed surface (OP-16) |
| Cleartext off, system CAs | The UI makes no network call. The core uses its own TLS with compiled-in `webpki-roots` |
| API outside the tunnel | `pf` must allow the daemon. Tell the user |
| Strip logs; never log status, number, token | Set `RUST_LOG=warn`. macOS unified log is readable by admins |
| RustSec audit before each tag | The script checks only the Android target (`O/scripts/audit-rust.zsh`). Add `aarch64-apple-darwin` |
| Sensitive clipboard, 60 s | `NSPasteboard` concealed and transient types, this host only |
| Screen lock before show, copy, add time, log out | `LAContext` in the app. VERIFY that it works with a self-signed build |
| Debug bundle consent, host list | No bundle in 0.1 |
| Minimal permissions | No entitlements, hardened runtime, no Full Disk Access |
| Memory tagging (`memtagMode`) | VERIFY: can a self-signed binary opt in to M5 memory integrity (hardened-process entitlement) without a paid account? |

Note: a key store protects the data on a copied disk or backup. It does not protect against root.
VERIFY: Which store can a root daemon with a self-signed identity use: System keychain, a Secure Enclave key (CryptoKit), or only a `0600` file? The data protection keychain needs an entitlement.

Implication: Copy this table into the security checklist of the Mac `DESIGN.md`.

### OP-15 Review IDs that also describe Mac risks
Evidence: `DESIGN.md:427,438,444,460`; `A/vpn/ServicePolicy.kt:54-59`; `AndroidManifest.xml:25-26`; `O/rust/UPSTREAM.md:39,41,113`.

| ID | Risk | On the Mac |
|---|---|---|
| OMBRA-SEC-001 | Old compiled-in root list | Applies. Update `webpki-roots` with each release |
| OMBRA-SEC-004 | Key store fails; VPN does not start and the user does not know | Applies. Alert and keep `pf` closed |
| OMBRA-SEC-005 | Crates with advisories | Applies. Audit the Mac target |
| OMBRA-SEC-006 | Config stays plain text without a key | Applies |
| OMBRA-SEC-007 | A user API host gets the account number and token | Applies. Do not expose the setting |
| OMBRA-SEC-008 | Android task hijack and memory tagging | Android only. Mac analog: see OP-14 last row |
| OMBRA-PRIV-003 | API name visible outside the tunnel | Applies |
| OMBRA-PRIV-007 | Debug probes show the real address | Gone without the bundle |
| OMBRA-PERF-003 | App list change drops all connections | Gone without split tunnelling |

Implication: Track these IDs in `docs/review/` of Ombra Mac.

### OP-16 The daemon must not forward raw `ManagerCmd` from the socket
Evidence:
- `C/manager_cmd.rs:373` runs `setApiUrl`. The client then sends the account number to that URL at the next login or token request.
- `C/manager_cmd.rs:323`, `C/manager.rs:374-384`, `C/debug_bundle/builder.rs:16`, `zipper.rs:23`: `createDebugBundle` writes a zip into a folder that the caller gives. The Ombra core has no OS check and uses `File::create`. Upstream fixed both after our base (commit `def6868`, 2026-10-24).
- `C/manager_cmd.rs:354`: `terminateProcess` stops the process.
- Android accepts raw commands only in debug builds (`A/ipc/Request.kt:98-99`) and checks the caller UID (`DESIGN.md:264`).
Implication: The daemon speaks a small typed protocol (OP-22). It builds the core commands itself. It checks the peer identity. A UID check alone lets each process of the user disconnect the VPN or ask for the account number.
VERIFY: Check the peer code signature (audit token) with a self-signed requirement.

### OP-17 Time Machine backs up the usual daemon paths
Evidence: `tmutil isexcluded` on this Mac reports "Included" for `/Library/Application Support` and `/private/var/db`.
Implication: The config holds the account number and the token. Exclude its folder with `tmutil addexclusion -p` (root) at install. Remove the exclusion at uninstall.
VERIFY: Run `tmutil isexcluded <folder>` after install. Also check Migration Assistant behaviour.

### OP-18 `SMAppService` daemons are not possible without notarization
Evidence: `/Library/Developer/CommandLineTools/SDKs/MacOSX27.3.sdk/System/Library/Frameworks/ServiceManagement.framework/Headers/SMAppService.h:49,54-58`: "Apps that contain LaunchDaemons must be notarized." Legacy daemons in `/Library/LaunchDaemons` still start.
Implication: Install the daemon with one admin step (root-owned binary and plist). A Homebrew cask alone is not sufficient.

### OP-19 Do not promise screenshot protection
Evidence: The SDK header still describes `NSWindowSharingNone` (`AppKit/NSWindow.h:80-90,520`). Public reports say ScreenCaptureKit ignores it from macOS 15, and that Apple DTS answered that no public API prevents capture: https://developer.apple.com/forums/thread/792152 , https://github.com/tauri-apps/tauri/issues/14200 . I did not read the Apple thread (HTTP 429).
Implication: Show the number only on a user action, after authentication, for a short time.
VERIFY: Set `sharingType = .none` on a test window and capture it with Screenshot on macOS 27.3.

## Findings: the client contract

### OP-20 Core commands that the Kotlin app sends
Evidence: `O/app/src/test/resources/core-contract.json` (written by `C/kotlin_contract_test.rs`); `A/core/model/ManagerCmd.kt`, `CoreCommands.kt`. The fixture holds a synthetic test account number and test codes. They are not copied here.

Shape: externally tagged, one key. Setters answer the JSON `null`. An error is one string. Long-polls answer only on a change and cannot be cancelled. Timeouts: local 15 s, API 2 min, none for long-polls and `login`.

Mark: **S** = smallest first version. **1** = also in 0.1. **-** = not needed. **X** = never accept from the UI.

| Mark | Command JSON | Result |
|---|---|---|
| S | `{"getStatus":{"knownVersion":null\|"<uuid>"}}` | Status |
| S | `{"login":{"accountId":"<20 digits>","validate":true}}` | null |
| S | `{"logout":{}}` | null |
| S | `{"setTunnelArgs":{"args":TunnelArgs\|null,"active":true\|false\|null}}` | null |
| S | `{"getExitList":{"knownVersion":null\|"<base64>"}}` | ExitList envelope |
| S | `{"refreshExitList":{"freshness":60000}}` | null |
| S | `{"setFeatureFlag":{"flag":"quicFramePadding","active":true}}` | null |
| 1 | `{"getRelayList":{"knownVersion":null\|"<base64>"}}` | RelayList envelope |
| 1 | `{"refreshRelayList":{"freshness":60000}}` | null |
| 1 | `{"getTrafficStats":{}}` | TrafficStats |
| 1 | `{"apiGetAccountInfo":{}}` | AccountInfo |
| 1 | `{"setDnsContentBlock":{"value":{"ad":b,"tracker":b,"malware":b,"adult":b,"gambling":b,"socialMedia":b}}}` (all 6 needed) | null |
| 1 | `{"setWgKeyMaxAge":{"secs":2592000\|86400\|0}}` | null |
| - | `{"setFeatureFlag":{"flag":"forceSmallMtu"\|"tcpTlsTunnel","active":b}}` (`mode` replaces the second) | null |
| - | `{"ping":{}}`, `{"rotateWgKey":{}}`, `{"refreshOsNetworkConfig":{}}` | null |
| - | `{"setPinnedExits":{"exits":[{"country_code","city_code","pinned_at"}]}}`, `{"setAutoConnect":{"enable":b}}`, `{"setLocalNetworkAccess":{"enable":b}}` | null |
| - | `{"apiServiceStatus":{}}`, `{"apiUseReferralCode":{"code":s}}`, `{"setInNewAccountFlow":{"value":b}}`, `{"apiDeleteAccount":{}}` | creation and deletion only |
| X | `{"setApiUrl":{"url":s\|null}}`, `{"setApiHostAlternate":{"host":s\|null}}`, `{"setSniRelay":{"host":s\|null}}`, `{"setUseSystemDns":{"enable":b}}` | null |
| X | `createDebugBundle` (not in the contract file), `terminateProcess` | - |

### OP-21 JSON shapes that the client decodes
Evidence: `core-contract.json`; `A/core/model/Status.kt`, `Selectors.kt`, `Lists.kt`, `Account.kt`.

```
TunnelArgs    {"exit":Selector,"relay":Selector,"mode":"quic"|"tcpTls"|"wireguardUdp","udpMtu":int|null}
ExitSelector  {"any":{}} | {"exit":{"id"}} | {"country":{"country_code"}} | {"city":{"country_code","city_code"}}
RelaySelector {"any":{}} | {"relay":{"id"}} | {"country":{...}} | {"city":{...}}
Status        {version, vpnStatus, accountId, inNewAccountFlow, pinnedLocations, lastChosenExit, lastExit,
               apiUrl, account:{account_info,last_updated_sec}|null, autoConnect, featureFlags, featureFlagKeys,
               useSystemDns, localNetworkAccess, tailscaleBypass, wireguardBypass, dnsContentBlock}
vpnStatus     {"disconnected":{}}
              | {"connecting":{tunnelArgs, connectError|null, reconnecting}}
              | {"connected":{tunnelArgs, exit, relay, clientPublicKey, exitPublicKey, transport}}
OneExit       {id, country_code, city_code, city_name, provider_id, provider_url, provider_name,
               provider_homepage_url, datacenter_id, tier}
OneRelay      {id, country_code, city_code, city_name, preferred_exits:[{id}], ip_v4, ports, tls_cert}
ExitList      {version, last_updated, value:{exits:[OneExit]}}
RelayList     {version, last_updated, value:[OneRelay]}
TrafficStats  {connId, connectedMs, txBytes, rxBytes, latestLatencyMs}
AccountInfo   used: {active, current_expiry, auto_renews, top_up, stripe_subscription, free_trial, primary_funding}
              secret: id
```
- `connectError`: `accountExpired, apiError, apiRateLimitExceeded, apiUnreachable, invalidAccountId, noInternet, noLongerSupported, noRelay, noSlotsLeft, notLoggedIn, other, udpHandshakeFailed`.
- Command errors: `apiAssociateAccountConflict, apiError, apiInvalidAccountId, apiNoLongerSupported, apiRateLimitExceeded, apiSaleNotFound, apiSignupLimitExceeded, apiUnreachable, configSaveError, notLoggedIn, other`.
- Decode an unknown enum value as "unknown". Ignore unknown keys.
- `osNetworkConfig` (`dns, ipv4, ipv6, mtu, useSystemDns`; `routes` on Android only) stays in the daemon.

Implication: Make the Swift models from these shapes. Test them against a copy of `core-contract.json`.

### OP-22 The Swift UI needs the app-level protocol, not the core commands
Evidence: `A/ipc/Request.kt`, `A/ipc/StatusSanitizer.kt`, `DESIGN.md:214-264`.
Ombra Android splits UI and core: typed requests in, sanitized state out. The status push has no `accountId` and no `account_info.id`. The number leaves the core process only on `revealAccountNumber`.
Implication: Smallest protocol for 0.1:
- Requests: `connect`, `disconnect`, `login`, `logout`, `revealAccountNumber`, `updateSettings(patch)`, `refreshAccount`, `refreshLists`, `trafficStats`.
- Pushes: `status` (sanitized, typed), `exits`, `relays`, `settings`.

## Findings: will it be worse than the official app?

### OP-23 Yes in one point now: no post-quantum key exchange
Evidence: The official 1.189 builds its relay TLS with `aws_lc_rs` (`U/rustlib/src/quicwg.rs:801`, commit `4e7bcc7`). `rustls` 0.23.46 has `prefer-post-quantum` as a default feature (`~/.cargo/registry/src/*/rustls-0.23.46/Cargo.toml:70-76`). The Ombra core uses `ring` for QUIC and TCP/TLS (`C/quicwg.rs:1264-1281`); `ring` has no post-quantum group. Upstream also added an optional "Post-quantum tunnel" to the exit, off by default (commit `51a4a42`).
Implication: Change the provider in the core before 0.1 (small change; `aws-lc-rs` is already in `Cargo.lock`). Decide on the exit option later.
VERIFY: After the change, the owner checks that a live relay negotiates `X25519MLKEM768`.

### OP-24 The Ombra core is behind upstream
Evidence: Ombra vendors `85ef7e2` (version 1.182). `git log 85ef7e2..HEAD -- rustlib` in `U/` shows: drop of outbound tunnel packets with an unexpected source address (`01d3e1b`), debug bundle restriction (`def6868`), TLS update (`f516bb6`), port 53 penalty (Ombra has its own, P6), post-quantum (OP-23). A search of `C/quicwg.rs` finds no source address filter.
Implication: Rebase on v1.189, or take `01d3e1b` and `4e7bcc7`. A Mac has many interfaces and addresses, so the source filter matters.

### OP-25 Trust and install are weaker
Evidence: Official: a Developer ID system extension, updates through Sparkle with a signature key (`/Applications/Obscura VPN.app`, 49 MB, v1.189). The Cure53 audit of May 2025 covered the official macOS app and its network extension (`O/docs/research/product.md:218-223`). We have no Developer ID and no notarization. The daemon, routes, DNS and `pf` code will be new and without an external audit.
Implication: This is the largest honest quality risk. A leak or a root bug is more likely in new code. Updates come only from `brew upgrade`, so a security fix reaches the user later.
Challenge to the hypothesis: one root daemon parses all network data as root. Consider a small root helper (utun, routes, DNS, `pf`) and a core process without root that gets the utun descriptor.

### OP-26 Speed against the official Mac app is unknown
Evidence: The "13x" numbers are Android against Android (`O/README.md:83-101`). The main causes were Android threads and Linux batch calls (`O/rust/UPSTREAM.md` P10, P24, P25, P39; `C/quicwg.rs:1580,1632` are Linux and Android only). Nobody measured the Mac.
Implication: Do not claim that Ombra Mac is faster. The portable QUIC tuning (MTU floor, ACK policy, coalescer, BBR copy) applies, but it was tuned on a phone.
VERIFY: Same network, same exit city, official 1.189 against Ombra Mac: download, upload, ping under load, CPU time per GB.

### OP-27 Where Ombra Mac can be better (only after tests)
Evidence: `U/docs/traffic-enforcement.md`: Apple is "Routing only" unless the user enables strict leak prevention, and the official app marks that "[Unstable]" (`U/obscura-ui/src/translations/en.json:358`). Its kill switch is an on-demand restart (`U/apple/client/TunnelProvider.swift:79`).
- A `pf` rule set that fails closed blocks LAN route attacks (TunnelVision) and leaks during a crash. Better than the official default.
- Entry relay choice, exit rotation, Speed mode: not in the official app.
- Padding on by default with shared padded packets.
- No update check and no auto-updater.

## OP-28 Proposed Ombra Mac 0.1 (menu bar app)

Evidence: OP-8 to OP-13 (features and limits), OP-18 (install), OP-23 (core base). This is a proposal, not a measured fact.
Implication: It is the scope of the first Mac `DESIGN.md`.

The user can:
1. See the state in the menu bar: off, connecting, protected, problem. The menu shows This Mac, Entry relay, Exit, Internet.
2. Connect and disconnect.
3. Log in with an account number and log out.
4. Choose the exit: Fastest, country or city, with pinned cities on top.
5. Choose the entry relay: Fastest or a city.
6. Change to another exit server in the same city.
7. Choose Stealth (default, padding on/off), Speed or TCP/TLS, and apply the fix that an error offers.
8. Trust that no traffic leaves outside the tunnel while the VPN is wanted, also after sleep, network change, crash and restart.
9. Allow local network access (default: blocked).
10. Turn on DNS block lists.
11. See the time left, open the payment page, and show or copy the account number after Touch ID or password.
12. Set "open at login", set the WireGuard key age, and view connection details with live rates.

Non-goals for 0.1:
- Account creation, account deletion, referral, in-app payment.
- Split tunnelling, custom DNS, network DNS.
- User API host, API URL, relay SNI, MTU options.
- Debug bundle, log files, command console.
- Theme choice, dynamic colour, bundled fonts, donation pop-up.
- Updater, update check, telemetry, crash reports.
- Intel Macs, macOS below 27, App Store, notarized distribution.
- Obscura mascots, wordmark and icons.

## Open questions
1. Do you accept "local network blocked" as the default on a Mac, if AirDrop, AirPlay or printers then fail?
2. Is account creation necessary on the Mac, or is the phone or the web sufficient?
3. Do you want the donation pop-up, only the support links, or neither?
4. macOS 27 only (this task) or 26 and later (your Mac app rules)?
5. System fonts (proposed) or Manrope as on Android?
6. Do you accept a base on upstream v1.189 before the first Mac release?
7. Is one admin password at install acceptable (no `SMAppService`, OP-18)?
8. Block all traffic also before login and at early boot, or only while the VPN is wanted?

## Recommendations
1. Tell the user: "Features: fewer. Post-quantum: missing until we take it from upstream. Kill switch: can be stronger. Speed: not measured. New root code: no audit."
2. Take upstream `4e7bcc7` and `01d3e1b` (or rebase) first.
3. Put settings, re-apply logic and sanitizing in the daemon. Keep Swift as UI only.
4. Use a typed socket protocol with a peer signature check. Never pass raw core JSON.
5. Make `pf` fail closed. Persist the wanted state so that a restarted daemon blocks and reconnects.
6. Exclude the data folder from Time Machine. Keep keys out of `config.json`.
7. Sign app and daemon with one stable self-signed identity (the MegaGlass script).
8. Add a Mac target to the RustSec audit.
9. Measure against the official app before the README states any speed.
