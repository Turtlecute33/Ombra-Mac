<div align="center">

<img src="docs/icon.png" width="96" alt="Ombra icon">

# Ombra Mac

**A private macOS client for the Obscura VPN service.**<br>
Two hops, one window, a menu bar icon and no telemetry. Not made by Obscura.

[![macOS 27+](https://img.shields.io/badge/macOS%2027%2B-Apple%20Silicon-000000?logo=apple&logoColor=white)](#install)
[![Release](https://img.shields.io/github/v/release/Turtlecute33/Ombra-Mac?include_prereleases&color=B33A12)](https://github.com/Turtlecute33/Ombra-Mac/releases)
[![Licence: GPL-3.0](https://img.shields.io/badge/Licence-GPL--3.0-blue)](LICENSE)

<img src="docs/banner.png" width="100%" alt="Pages of Ombra Mac, with made-up data">

</div>

## About

Ombra is a client for the [Obscura VPN](https://obscura.com) service, for macOS 27 on Apple silicon. It is the Mac version of
[Ombra for Android](https://github.com/Turtlecute33/Ombra). It is independent, not made by Obscura. Obscura does not support it.

It has two parts:

- `ombrad`, a root service in Rust. It runs the Ombra core, the tunnel, DNS and the leak lock.
- A SwiftUI app with one window and a menu bar icon. The app has no network code.

**Status:** version 0.1.1. The first install on a real Mac was on 2026-12-25. The tests with root, a real relay and a real network,
T1 to T29, are in [docs/LIVE-TESTS.md](docs/LIVE-TESTS.md). Their results are not recorded yet.

## Features

- **The look of Ombra for Android.** Four tabs: Connection, Location, Account and Settings. One large round control connects.
  Cards show the route and the live numbers. Settings is a short overview, with a page behind each row.
- **A status menu.** A switch, "Connect via...", pinned locations and "Quit and Disconnect".
- **Your route.** Choose the entry relay. Choose the exit: country, city or one server. "Another Server" goes to the next server in the
  same city. Pin your locations.
- **Hosting providers.** Ask for an entry relay and an exit at two different hosting companies, or exclude companies from each of them.
  Ombra then connects to no server that breaks a rule. The names of the companies come with the app and can be out of date. A server
  whose company is not known passes no rule. Not tested with the real server lists yet (T29).
- **Three protocols.** Stealth (WireGuard in QUIC, with packet padding), Speed (WireGuard over UDP) and TCP/TLS.
- **Leak lock.** A set of `pf` rules against traffic that tries to leave outside the VPN. The service tests the rules and repairs
  them. Strict mode and an on-demand kill switch are options.
- **DNS.** Obscura DNS with six block lists, your installed DNS profile, or your own public DNS servers.
- **Errors with a fix.** Most errors come with a button for the next step, in the window and in the menu.
- **Account number.** In Account, Touch ID or your password comes before Ombra shows or copies the number, or opens a page with it. If
  your Mac has no password, a normal question comes. A copied number leaves the clipboard after a minute.
- **Diagnostics.** "Save Diagnostics…" makes one text file and you choose where to save it. It has no account number. It has
  addresses and places only if you turn on "Keep detailed logs" and include that log.

Pictures of the pages, with made-up data, are in [docs/screenshots](docs/screenshots).

### Ombra and the official app

The comparison is with the official Obscura Mac app v1.189.

| Point | Result | Reason |
|---|---|---|
| Relays, exits, tunnel protocol, WireGuard encryption | Same | Same service, same core protocol |
| Daily tasks: connect, change the location, pins, status menu, account, settings | Same steps, another look | The same sections and words. One default is different: packet padding is on |
| Default network behaviour: routes, DNS, open local network, VPN off after a restart | Same by design. The local network: only after T9 | This is a fixed goal of the design |
| More features | Better | Entry relay, country and single server, another server in the city, rules for hosting providers, Speed mode, custom DNS, local network switch, key age, errors with a fix button |
| Logs, command surface | Better by design | The official code writes the account number to the system log (read in its source, not measured). 16 typed commands against more than 30 raw ones |
| Update check, web view, background requests | Better for privacy | None, none, and fewer |

**Not proven yet.** Do not rely on these points before the named tests pass.

| Point | Result | Reason |
|---|---|---|
| New connections outside the tunnel, default mode | Better, only after T1, T2 and T5 to T7 pass. Without a working lock: as the official default ("routing only"), also for DNS and for routes that the network sends | The official default has no packet filter. Ombra adds a `pf` lock |
| After a daemon crash | Better, only after T5 passes | The `pf` rules stay in the kernel |
| With "On demand kill switch", after a restart | Better, only after T3 passes. With FileVault, not before the first password | The rules load before the tunnel. The service is on the encrypted disk |

[Known limitations](#known-limitations) shows where Ombra is worse, and what nobody knows.

Some differences come from fixed rules of this project:

- No update check. Update with `brew upgrade ombra`, or install the newest package.
- No web view. Account and payment pages open in your browser.
- No URL scheme, no App Intents and no AppleScript. So another program cannot command the app through them.
- No support by Obscura. Report a problem on the [issues page](https://github.com/Turtlecute33/Ombra-Mac/issues).
- No Apple Developer account. The package is not signed and not notarized.
- No telemetry and no crash reporter.

## Network behaviour

- **Default mode.** All IPv4 and IPv6 traffic and DNS go into the tunnel. The local network stays open: printers, shares and AirPlay
  work. The leak lock is on while you want the VPN, when it works. It is not a condition to connect. If it does not work while you
  are connected, the app shows "Routing only".
- **DNS to a local server** (ports 53 and 853) is blocked while the leak lock works.
- **Strict mode** ("[Unstable] Enable Strict Leak Prevention"). It blocks new connections outside the VPN, also to the local network:
  printers, shares and AirDrop stop. A connect needs a leak lock that passes its test. It works only while the VPN is on.
- **While the VPN connects or reconnects,** internet traffic waits. If the leak lock does not work, this Mac can use the internet
  without the VPN in this time.
- **After a restart the VPN is off.** With "Automatically connect at launch", Ombra connects when it starts.
- **On demand kill switch** (off by default). If the VPN is on when the Mac restarts, it comes back by itself, before Ombra opens.
  With FileVault, macOS can use the network before you enter your password.
- **Packet padding is on by default.** With Stealth, all packets that this Mac sends have the same size. This uses more upload bandwidth.
- **Close and quit.** "Close Window" (Command-Q), sleep and a log out of macOS do not stop the VPN. "Disconnect", "Quit and
  Disconnect" and a log out of the account stop it.
- **Another network.** Stealth and Speed move to the new network and keep the exit address, as a rule. TCP/TLS connects again.
- **Sign-in pages.** Disconnect, sign in to the network, then connect again.
- **Other VPN apps.** Turn them off by hand. Tailscale and WireGuard devices that are not the main VPN can stay. By design they
  work in default mode (not tested yet). Strict mode blocks them.

## Install

You need a Mac with Apple silicon, macOS 27 or later and an administrator password. If you use the official Obscura app, first
disconnect it and turn off its on-demand switch.

With Homebrew (use the full name, then Homebrew trusts this cask):

```zsh
brew install turtlecute33/tap/ombra
```

With the package from [Releases](https://github.com/Turtlecute33/Ombra-Mac/releases):

```zsh
shasum -a 256 Ombra-0.1.1.pkg                   # must agree with SHA256SUMS of the release
sudo installer -pkg Ombra-0.1.1.pkg -target /
```

A double click does not work: the package is not signed, and Finder blocks it. From a clone of this repo,
`scripts/install.zsh <package> <sha256>` checks a copy that only root can change, then installs it.

At the first start, macOS tells you about a new background item. Open Ombra. It asks one time if it must open at login. Then log in,
or create an account.

To update, run `brew upgrade ombra`, or install the newest package in the same way. With the VPN on, the leak lock stays closed
during an update, and the tunnel comes back by itself (by design, not tested yet). If an update fails and this Mac has no internet,
restart it.

<details>
<summary><b>Uninstall</b></summary>

First:

1. To delete the account number from this Mac, log out in Ombra. An uninstall without `--zap` keeps
   `/Library/Application Support/Ombra`, so that a new install finds the login.
2. Choose "Quit and Disconnect" in the menu. If you uninstall with the lock on, the rules stay until a restart.

With Homebrew:

```zsh
brew uninstall --cask ombra          # keeps the account and the settings
brew uninstall --zap --cask ombra    # also removes the lock rules, that folder and the app preferences
```

After an install from the package, with a clone of this repo, run `scripts/install.zsh --uninstall`. It asks one time if it must
also delete the folder. Without a clone:

```zsh
sudo /Library/PrivilegedHelperTools/app.ombra.mac.daemon --cleanup
sudo launchctl bootout system/app.ombra.mac.daemon
sudo rm -f /Library/LaunchDaemons/app.ombra.mac.daemon.plist /Library/PrivilegedHelperTools/app.ombra.mac.daemon{,.new}
sudo rm -rf /Applications/Ombra.app
sudo pkgutil --forget app.ombra.mac
```

To delete the account number, the key and the settings from this Mac after that:

```zsh
sudo rm -rf "/Library/Application Support/Ombra" "/Library/Application Support/Ombra.damaged"
defaults delete app.ombra.mac
```

The account stays at Obscura. "Delete Account" in Ombra deletes it.

**If this Mac has no internet**

1. Disconnect in the menu of Ombra.
2. In Terminal: `sudo /Library/PrivilegedHelperTools/app.ombra.mac.daemon --cleanup`<br>
   If this file is gone: `sudo pfctl -a com.apple/000.ombra -F all`
3. Turn off Ombra in System Settings > General > Login Items, then restart this Mac.

In default mode, a restart alone is sufficient. After `--cleanup`, `pf` can stay on, without Ombra rules, until the next restart.

</details>

## More than one Mac or user

- On a new Mac (after Migration Assistant or a restore), log out, then log in again. This makes a new device key.
- With more than one user on a Mac, only the user who logged in can see the account number, delete the account or use the detailed
  log. Each user at the screen can disconnect and log out.
- Ombra and the official app on one Mac use two of the five device slots of the account.

## Privacy

- No telemetry, no analytics, no crash reporter, no update check and no log upload.
- The app makes no network connection. Links open in your browser.
- Requests to the Obscura API go outside the tunnel, also while you are connected. Obscura sees your IP address and your account.
  Your network can see the name of the API.
- The links to the payment page and the configuration page hold your account number. The browser does not send this part of the
  link to the server, but the history of the browser keeps it.
- "Use the referral of the Ombra developer" is on when you create an account. It links the new account to the account of the developer
  at Obscura. After your first payment, you and the developer each get one free month. Turn it off to send no referral.
- A copy of the account number stays on this Mac (no Universal Clipboard), and Ombra clears it after a minute.

<details>
<summary><b>Hosts and data on this Mac</b></summary>

| Who | Host | When |
|---|---|---|
| Service | `v1.api.prod.obscura.net` (built-in address `66.42.95.12`) | Login, account creation, trial question, account information, lists, tunnel setup, key registration |
| Service | `crimsonlance.net`, the backup API host of Obscura | Only if the first host fails |
| Service | Entry relays from the list of the API, UDP and TCP. TLS name `example.com`, or your SNI host | Relay race and tunnel. In Speed mode also the endpoint that the API gives |
| Service | `192.0.2.1`, `2001:db8::1` (documentation addresses) | Test of the leak lock. `pf` blocks them. If `pf` is broken, one empty packet leaves |
| macOS (`mDNSResponder`) | Lookup of the API names | Disconnected: at your resolver. Connected: in the tunnel. While Ombra connects with the lock on: blocked |
| App | none | |
| Browser | `obscura.com` (check, payment, configurations, DNS help, terms), the page of an exit server, the pages of this project and its donation links | Only after a click |

- The account number, the API token, the WireGuard key, the server lists, the pins, the settings and the log are in
  `/Library/Application Support/Ombra`. Only root can read it. Time Machine does not back it up.
- The app keeps only the theme, two marks for questions that it asked, the date of the donation notice and the window size.
- The log has no account number, key, IP address, network name, place or DNS name.
- "Keep detailed logs" (off by default) writes a second log with addresses and places. Only root can read it, and the service gives
  it only to the user who logged in. Ombra deletes it when you turn it off or log out.
- A diagnostics file goes only to the place that you choose. It gets the second log only if you set its check box.
- If the service crashes and you share Mac analytics, macOS can send the crash report to Apple.
- The API gets the name `Ombra-Mac/<version>`.
- A donation notice can show in the window: first 7 days after the first start, then at most once each 3 months. It sends nothing.

</details>

## Security

- The service takes commands only from the app of the same package (by its code hash) and only from the user at the screen. It has 16
  typed commands.
- The service runs in a sandbox, with the hardened runtime and memory tagging. The only program that it can start is `/sbin/pfctl`.
- The code signature is not a security control. The controls are the code hash, files that only root can change and the SHA-256 of
  the package.
- The app has no App Sandbox: a sandboxed app needs an exception to find the service. The app has no network code. It writes only
  its preferences and the diagnostics file that you ask for.
- Turn on FileVault. Without it, a thief of a Mac that is off can read the account number.

## Build

You need a Mac with Apple silicon, macOS 27, the Command Line Tools with the macOS 27.3 SDK (Xcode is not necessary) and Rust 1.100.1
(`daemon/rust-toolchain.toml`).

```zsh
git clone --recurse-submodules https://github.com/Turtlecute33/Ombra-Mac.git
cd Ombra-Mac
(cd daemon && cargo fetch --locked)   # one time. The build itself uses no network
SIGNED=0 scripts/build.zsh            # app, service and the package in build/, with ad hoc signatures
scripts/build.zsh --app               # only the app
```

The submodule `core/` is the [Ombra](https://github.com/Turtlecute33/Ombra) repo. The build uses only `core/rust/`.

## Tests

```zsh
scripts/test.zsh                      # all checks without root. It does not change the network
```

The script needs `cargo-deny` and no network. Its advisory check reads the RustSec list of the last `cargo deny fetch db`. The tests
that need root, a real relay or a person are in [docs/LIVE-TESTS.md](docs/LIVE-TESTS.md).

## Performance

Nobody measured speed, ping, battery use or memory yet. Ombra makes no claim about speed before the comparison with
the official app (T11) has a result. All numbers are estimates:

- Sizes of one build of version 0.1.0: app 2.6 MB with the licence texts, service 6.8 MB, package 4.5 MB.
- Targets: memory of the service below 20 MB, memory of the app below 60 MB with the window open.

## Releases and signing

- The version is in `Resources/Info.plist` and in `daemon/Cargo.toml`.
- `scripts/release.zsh` makes the GitHub release (the package and `SHA256SUMS`) and the Homebrew cask. Only the owner runs it.
- `scripts/make-signing-identity.zsh` (the owner, one time) makes a self-signed identity in `~/.config/ombra-mac/`.
  `SIGNED=1 scripts/build.zsh` needs it. Without it, the signatures are ad hoc.
- Nothing is notarized.

<details>
<summary><b>Project layout</b></summary>

| Path | Contents |
|---|---|
| `Sources/OmbraKit` | Messages, model, rules and texts of the app, without views |
| `Sources/Ombra` | Window, status menu, pages and life of the app |
| `Sources/OmbraShots` | Tool that makes the pictures of `docs/screenshots` |
| `Tests/OmbraKitTests` | Swift Testing |
| `daemon` | `ombrad`, with the XPC shim in C and the sandbox profile |
| `core` | Git submodule: the Ombra repo |
| `fixtures` | Examples of the messages and of the `pf` rules, for tests |
| `packaging` | Package scripts, entitlements and the cask |
| `scripts` | Build, test, licences, install, release, icon and signing identity |
| `Resources` | `Info.plist`, icon and licence texts |
| `docs` | [Design](docs/DESIGN.md), owner tests, research, reviews and pictures |

</details>

## Known limitations

**There is no post-quantum exit tunnel, and no test shows yet that the relays take the post-quantum handshake.**

Compared with the official app:

| Point | Result | Reason |
|---|---|---|
| Features that are not there | Worse | Post-quantum exit tunnel, debug bundle with network tests, update check, phone QR codes, links that control the app |
| Post-quantum handshake with the relay | Same by design, only after a test with a real relay | Ombra offers the same key exchange as the official app 1.189, and X25519 to a relay without it |
| Privilege of the network process | Worse | Our root process can change `pf`, routes and DNS. The official one cannot |
| Trust, install, speed of security fixes | Worse | No Developer ID, no notarization, an administrator password, no external audit, only `brew upgrade` |
| PPPoE, and networks with only IPv6 | Worse | Ombra shows "Offline" there |
| Networks with a sign-in page, other VPN apps, VPN entry in System Settings | Worse | You must disconnect first. You turn the other VPN off by hand. No entry |
| `pf` as a base | Worse | Apple says that `pf` is not API. A macOS update can break it. Then Ombra is "routing only", as the official app is always |
| Test coverage by users | Worse | One user |
| Strict mode against the official strict mode | Not better | The official one uses NECP, which also stops open user-space flows. `pf` does not |
| Connections from before the connect | Not known until T4 | `pf` does not see open user-space flows |
| Virtual machines, containers, Internet Sharing | Not tested until T23 | The lock can stop them |
| Speed, ping, battery, IPv6 in the tunnel | Unknown | T6 and T11 |

What you can do:

- **Application firewalls** (for example Little Snitch or LuLu): permit `app.ombra.mac.daemon` for all connections, also before
  login. Else the test of the leak lock can fail.
- **Other VPN apps:** turn them off, also their connect on demand switch.
- **Virtual machines and containers** can lose the internet while the VPN is on.
- **After a macOS update,** connect one time and look at the lock line.

Risks that stay:

1. One root process reads network data. A bug there can open the lock. The official app has less privilege in its network process.
2. In default mode the lock is a best effort. If it does not work: a program that binds to Wi-Fi, and routes that the network sends,
   can go around the VPN. Connections from before the connect stay outside it. The resolver of the network sees the names if our DNS
   service does not become the primary one, or in the system DNS mode. If Ombra replaces its tunnel device with one of the same
   address, traffic goes direct for some milliseconds. The app shows "Routing only" and "nothing stops leaks".
3. Open user-space connections can continue after a connect, also in strict mode.
4. After a restart the VPN is off by default. With the kill switch and FileVault, macOS can use the network before the first password.
5. `pf` is not API. In the past, macOS ignored `pf` rules after a system update. The self-test finds this, but cannot repair each
   case. Example: another root program sets `set skip` on the physical interface. The lock then stays broken until
   `sudo pfctl -f /etc/pf.conf`.
6. `pf` does not see bridged virtual machines, programs with access to `/dev/bpf*`, and Apple programs with a private network channel. A
   translation rule of another program with `pass`, in its own `pf` anchor, also goes around the lock. The kernel always permits
   co-processor and management interfaces.
7. The Wi-Fi chip can send keep-alive packets for a connection from before the connect, also during sleep (not proven).
8. If the service is off in Login Items, or in safe mode, there is no VPN and no lock after the next restart (likely, not tested).
9. iCloud Private Relay is a special case in the kernel. Turn it off until test T4 is done.
10. The sandbox call is deprecated. If Apple removes it, the service goes to recovery mode. If a macOS update breaks the call that
    checks the app, the service ends at each start, and Disconnect does not work. A restart then opens the Mac in default mode. The
    ways 2 and 3 of "If this Mac has no internet" open it in each case.
11. On a Mac with a hostile process of your user, no install with `sudo` or Homebrew is safe.
12. The self-test, the check of the app and the count of old connections depend on code of Apple that is not public.
13. If a relay does not take the post-quantum key exchange, its handshake uses X25519. A recorded handshake could then be opened in
    the future.
14. Ombra cannot lock the Mac before the first network comes, because a connect needs a network, as in the official app. To be
    covered from the first packet of a new network, connect before you leave a good network and keep the VPN on, or use the kill
    switch.
15. Ombra has no crash reporter, but macOS has one. After a crash of the Ombra service, macOS writes a report with the state of
    its threads, and sends it to Apple if "Share Mac Analytics" is on (System Settings > Privacy & Security > Analytics &
    Improvements). The service holds your account number and its keys in memory, and no test shows what such a report holds. Turn
    that setting off.

## Licence

GPL-3.0-only ([LICENSE](LICENSE)). The core is [obscuravpn-client](https://github.com/Sovereign-Engineering/obscuravpn-client) by
Sovereign Engineering (GPL-3.0-only with a linking exception), with the changes of Ombra. The licence texts of the parts are in
`Resources/Licences/` and in About > Open Source Licences. WireGuard is a registered trademark of Jason A. Donenfeld. "Obscura" is a
trademark of its owner. Ombra uses its own name and icon.

---

<sub>Ombra is an independent project. It is not affiliated with or endorsed by Obscura.</sub>
