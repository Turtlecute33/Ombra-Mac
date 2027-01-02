# Ombra Mac

macOS client for the Obscura VPN service: a root daemon in Rust (`daemon/`, with the Ombra core as a library) and a SwiftUI app with
one window and a status menu (`Sources/`). Obscura does not make it and does not support it.

## Sources of truth

- `docs/DESIGN.md` is the single source of truth. Read the section before you change its code. Code cites it as "DESIGN §x.y".
  A change of a name or a type of §5.1 or §8.2 changes that text in the same step. If the code and the design do not agree, stop and
  ask. Do not change a closed decision (§2).
- `docs/research/ui-concept.md` has each screen and text ("UI n.m"). Its part 0 (the Ombra style of 2026-12-25, DESIGN E10 and
  E11) has the layout and wins over its later parts. `docs/research/experience-spec.md` says what the app does
  (`EX-n`). The design wins for the daemon, the IPC and security. The concept wins for screens and texts. The spec is not edited any
  more: DESIGN §2.5 has its corrections.
- Reviews are in `docs/review/`, research is in `docs/research/`. The IDs in the code (for example LK-5, MT-18) point there.
- The Mac rules of the owner apply: `~/Documents/Github/Mega/MegaGlass/macos/CLAUDE.md`. This file has only the differences.

## State

The build round wrote the full scope: daemon, app, package and texts (DESIGN §16). Four code reviews found 48 defects
(`docs/review/code-*.md`), and all are fixed. `scripts/test.zsh` passes its 23 checks. While the VPN of an installed Ombra is on, it
does not run three Rust tests that need a network that is not ours, and its line says so. The core is the submodule `core/` at `1fd722f`.
The core patch C1 (post-quantum relay handshake) is on in `daemon/Cargo.toml`; its owner test T13 is open. C2 (connected QUIC socket) is
off, because the ping during an upload on Wi-Fi was worse with it (PF-32). The root probe is deleted (N11).
Since build 9 (2026-12-26, not released) the reader sets the limit of waiting `utun` packets by the rate of a full tunnel, and the core
has patch P63 for slow uplinks (PF-34, PF-35, DESIGN §16.6). The numbers are from the lab model: the owner test is in T11.
Build 10 (2026-12-27, not released) has the changes of four more reviews (`docs/review/code-polish.md`, DESIGN §16.7): the detailed
log is only for the user who logged in, a Connect does not wait for the drive, and 17 fixes of the app. The core at `4209ff7` has
the patches P65 (no probes at a wake after a long sleep, PF-38), Q5 (padding of a loss probe) and P64 (the limit of the window on a
link whose rate changes, PF-36). P64 is behind the cargo feature `delay-cap-dips` and off, as C2: it makes the ping during an upload
much shorter on a link with dips, and costs rate on a link with much jitter. Do not turn it on before its owner test (T11).
Build 11 (2027-01-01) has the icon in the menu bar without arrows (E13, DESIGN §16.8): the shape of the moon is the state,
and a small dot is a problem. Do not go back to arrows or to a !. The app asks for `traffic` only while its window is open.
Build 12 (2027-01-02) has the core at `1fd722f`: the QUIC socket has the address of its interface and no peer (core patch P74, DESIGN
§16.9), which took 17 to 45 % of the instructions of the client thread in the LAN lab. Do not go back to 0.0.0.0, and do not turn C2
on in its place. The test packet "own packets" of the lock uses the same kind of socket (`sys/pf.rs` `send`): keep the two equal.

**First install: 2026-12-25, by the owner.** An agent looked at this Mac the same day, with calls that only read: the daemon ran
under launchd without an exit, the tunnel had the default routes for IPv4 and IPv6, our DNS service was the primary service, and
there was no crash report. This is no result of `docs/LIVE-TESTS.md`: the owner does these tests, and their results are not recorded
yet. Until a named test passes, no text says that its part works. A release needs all "Must" tests and the yes of the owner. Open
for the owner: DESIGN §17.

**First release: 0.1.0 (build 8), 2026-12-26.** The owner ordered it before the "Must" tests. The release notes and the README say that
these tests have no results.

**Second release: 0.1.1 (build 10), 2026-12-27.** The owner ordered it after the reviews of DESIGN §16.7, again before the "Must"
tests, and its notes say so too. The owner ordered an agent to run `scripts/release.zsh` for it. The script signs with the identity
of the owner, so macOS asks the owner for the keychain at that moment.

**Third release: 0.1.2 (build 11), 2027-01-01.** The owner ordered it for the new icon, again before the "Must" tests, and its notes
say so too. An agent ran `scripts/release.zsh` by this order.

**Fourth release: 0.1.3 (build 12), 2027-01-02.** The owner ordered it for the results of a performance pass (DESIGN §16.9), again
before the "Must" tests, and its notes say so too. An agent ran `scripts/release.zsh` by this order. The next release needs the
"Must" tests.
The owner installed it on the same night with `brew upgrade ombra`. An agent cannot do that: `sudo` cannot ask for a password from
an agent shell, and Homebrew quits the app before it fails. `ombrad.log` has no line of the core below a warning, so a check of the
core needs the detailed log or a look from outside, as `netstat -anv -p udp` for the local address of the tunnel socket.

**The UI was made new on 2026-12-25** (E10, E11, UI part 0). The owner refused the first try of that day, so do not go back to
a small window, a route in one line, or info buttons.
The owner then asked for a Connection that fits in the window and for a Location list by country (E12, DESIGN §16.5): Connection
has only two columns, the smallest window is 860 x 600, the stored frame has the name `main-920x700`, and Location has one row
for each country with its cities below it. Do not go back to one row for each city or to a pin that shows only with the pointer.

## Differences from the Mac rules

- macOS 27 and arm64 only (F3). No code path for older systems or Intel.
- SDK 27.3 from Command Line Tools. Do not pin SDK 26.5. `@State`, `@Entry`, `@Animatable`, `@Previewable` and `#Preview` need
  Xcode: use `@ViewState` of `Sources/Ombra/UI/Theme.swift`. `@Observable` and Swift Testing work (§8.1).
- A `.pkg`, not a DMG: the daemon must be a file that only root can change. The package is not signed, so Finder cannot open it.
- No Keychain: the app has no secret to keep, and a key next to the file of the daemon protects nothing (F8).
- No App Sandbox for the app: it would need an exception to find the Mach service, and the app has no network code (§8.7).
- No sidebar: four tabs in the toolbar, and Help and About behind Settings and the main menu (E11, UI 0.2). The owner chose
  the tabs on 2026-12-25.
- Cards with own rows in place of a grouped `Form`, and the fill of Ombra Android for the window: the owner wants the look of
  that app (E11).
- Settings is a section of the main window, not a `Settings` scene. Command-comma opens it. The official app has it there.
- The status item is AppKit (`NSStatusItem`, `NSMenu`), not `MenuBarExtra`: the official app has a real menu.
- The daemon uses the Rust core of Ombra: the git submodule `core/`, of which the build reads `core/rust/`. Never change a file in it.
  A fix goes into the Ombra repo.
- No new crate and no Swift package without a reason in DESIGN §12.

## Rules of the code

- **Never `.textSelection` on a secret.** The account number can be copied only by its button (§8.9).
- **The Ombra style, and no new toolbar item** (UI 0.1, 0.2). A page is a column of cards from `UI/Cards.swift`, as in Ombra
  Android. A part with more than one control is one row in an overview, and its controls and their texts are on a page behind
  it. The toolbar has the four tabs and the main action, and `test.zsh` checks it: one more item moves the tabs or takes them out
  of the toolbar. The status menu has no live numbers (E11), and the icon has only the moon and the dot (E13).
- The account number leaves the daemon only in the reply to `accountNumber`. It is never in a state, a push or a log line (§5.10).
- Each text and each tooltip is in `OmbraKit` (§8.1, N19). A view has no text of its own and no condition on `phase`: it shows what the kit gives (§8.4).
- Each fix, web page and dialog goes through `Navigator` (§8.2).
- All root calls are in `daemon/src/sys/`. `engine.rs`, `account.rs` and `bridge.rs` use only its packet helpers of `utun` (§5.1).
- No text says "better protection" or "faster" before the named test of §1.1 passes.
- Comments, docs and texts are in ASD-STE100. Test names are sentences. No open-work markers (`test.zsh` checks it).

## Safety

- **Agents never use `sudo`.** Agents never run `installer`, `scripts/install.zsh`, `scripts/release.zsh`,
  `scripts/make-signing-identity.zsh`, or a `launchctl`, `pfctl`, `route`, `ifconfig`, `scutil` or `networksetup` command that changes
  this Mac. `pfctl -n` and calls that only read are permitted.
- No zsh script runs as root: zsh first reads a file of the user (§13.3). Package scripts are `#!/bin/sh` with absolute paths. A zsh
  script calls `/usr/bin/sudo` only for one program with its full path.
- The signature is not a control. The control is the code hash of the app in the daemon (§13.5). Agents build with `SIGNED=0`.
- No login, no call of the Obscura API and no real relay in a test. No account number, address, network name or home path in the repo.
- What needs root, a relay, sleep or a real network is not tested by agents (§14.5). Name these parts in each report.
- Ask the owner before a push, a tag, a release or a change of the Homebrew tap.

## Commands

| Command | Work |
|---|---|
| `scripts/test.zsh` | All 23 checks without root, about 1 minute after a first build. Run it before you report a task as done |
| `SIGNED=0 scripts/build.zsh` | App, daemon and `build/Ombra-<version>.pkg`. It prints the SHA-256 that the owner needs for `scripts/install.zsh` |
| `scripts/build.zsh --app` | `build/app.noindex/Ombra.app` |
| `scripts/licences.zsh` | Makes `Resources/Licences/` again, for example after a new crate |
| `swift run ombra-shots docs/screenshots` | New pictures of the pages, and `docs/banner.png`. A user must be logged in at the screen. About 3 minutes |
| `cd daemon && cargo test --offline --locked` | Only the Rust tests |
| `swift test` | Only the Swift tests |

No script downloads a toolchain or a crate. If one is missing, a person runs `cargo fetch --locked` in `daemon/`. A new clone needs
`git submodule update --init`.

## How to measure a change

A speed test is not evidence for a change of the speed, the ping or the CPU: the owner does not accept it. The tools are
in the Ombra repo, of which `core/` is a submodule: `~/Documents/Github/android/Ombra`. Run them there. Its
`docs/research/measure.md` has the method, the rules and the noise of each tool, and its `CLAUDE.md` has the short form.

| What | Command in the Ombra repo | Who runs it |
|---|---|---|
| The client code of the core on the loopback interface, for each change of the core | `scripts/lab.zsh ab <git ref> 5 lab::bench::bench_padding` | Agents |
| The same through a real interface, with the far end on the home server of the owner | Add `-r`. For a cargo feature of the core, for example C2 (PF-32): `LAB_FEATURES=connected-udp scripts/lab.zsh ab -r HEAD 5 lab::bench::bench_padding` | Agents |
| The installed app through the real relay (T11) | `scripts/bench.zsh ab off on 5` | Only the owner |

On a Mac the labs have the behaviour of Ombra Mac. They have no utun and no `pf`, so a lab result does not close a test of
`docs/LIVE-TESTS.md`. Only a change with the word "clear" counts (5 or more rounds). Write numbers as estimates.
At a fixed rate the test number is the instructions for each byte (`client_instr_per_byte`), not the CPU time: the thread moves
between the two core types, and its CPU time can go up while its energy goes down (`measure.md` of the Ombra repo, section 7).
