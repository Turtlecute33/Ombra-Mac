# Upstream delta since 85ef7e2, and the base for Ombra Mac (UD)

1. Upstream HEAD (`5b695de`, v1.189) has 63 commits after the Ombra base. The relay protocol does not change. A client at the base can still work.
2. Ombra misses two changes that matter on a Mac: post-quantum key exchange on the relay TLS (on by default upstream) and a source-address filter on outbound packets.
3. A full re-vendor gives conflicts in 8 of 43 Ombra commits. Most code conflicts come from the optional post-quantum WireGuard feature, which is off by default.
4. The Ombra core type-checks on this Mac and has no open RustSec advisory for the macOS target. Upstream HEAD has many.
5. Recommendation: build on the Ombra core and port the two changes as new Ombra patches. Do not use plain upstream.

Terms. "Base" is `85ef7e2692dc811a023360f08865bfb90815649c`. "HEAD" is upstream `5b695de`. Upstream paths start with `rustlib/`. "Ombra:" paths are in `~/Documents/Github/android/Ombra/rust/obscura-core/`. Date of the checks: 2026-12-23.

## Findings

### UD-1. The delta is 63 commits, and 20 of them touch `rustlib/`

Evidence: `git log 85ef7e2..HEAD` (63), the same with `-- rustlib` (20). `git diff --stat` for `rustlib/`: 111 files, +2589 and -1042. `tunnel_state.rs`, `net.rs`, `liveness.rs` and `wg_key_store/` have no change.

All commits by area:

| Area | Commits |
|---|---|
| Crypto, post-quantum (5) | `51a4a42` PQ WireGuard peers, `4e7bcc7` PQ key exchange, `8cc6c97` merge, `f516bb6` rustls 0.23.48, `bfb123d` merge |
| Data path, leaks (2) | `01d3e1b` drop packets with a wrong source IP, `2be9a98` Apple packet sender after network config |
| Relay selection (4) | `d1bc132` de-prioritize port 53, `2db1ccb` larger penalty, `2f5a18a`, `6ecfdf9` merges |
| Config (2) | `014a77b` save in a blocking thread, `6689638` merge |
| API, account (6) | `43b0498` longer proof-of-work timeout, `11259a4` client update, `8c20c0b`, `25beb17` merges, `abebe6b` payment state, `7b08f3f` eligibility |
| Android (3) | `a906451` TUN writer thread, `95866f3` 2 worker threads, `c735b64` channel name |
| Linux and Windows (14) | `9ca1d1c`, `22c10ec`, `e0d8c28`, `2ebd654` module moves and build, `369e413`, `3304771`, `c521fa5`, `a59f583`, `d387895` merges, `b9621a8` kernel IPv6 off, `f0e1737`, `ef5bcb5` Windows IPv6, `def6868` debug bundle restriction, `4263180` expiry warning |
| Apple and iOS UI (9) | `8206eed`, `3ee6b33`, `f5373d6`, `109e1f4`, `59bd7e9`, `e4d4dda`, `360bb89`, `a209289`, `40ef3c1` (vendor signing profiles) |
| Web UI, developer tools (5) | `8107b36`, `08c5a70`, `cbd52b7`, `cf72c4e`, `a99ff28` |
| Releases (13) | `5b695de`, `4ac7407`, `146da76`, `81f72ff`, `86465bf`, `2520702`, `e8f43f6`, `d515cf5`, `a699257`, `da758aa`, `0384832`, `75b4512`, `6994722` |

Implication: the review surface is small. Read UD-2 only.

### UD-2. Changes with an effect on protocol behaviour or security

"Conflict" means a textual conflict with Ombra patches (method: UD-12).

| Change | What it does | On by default | Base client still works | Conflict |
|---|---|---|---|---|
| PQ relay TLS `4e7bcc7` | Relay TLS uses aws-lc in place of ring. It offers X25519MLKEM768 first. | Yes | Yes. X25519 stays in the offer. VERIFY server policy. | No conflict on the changed lines |
| PQ WireGuard `51a4a42` | Gets an ephemeral WireGuard key and a preshared key from the Mullvad exit, then switches the peer. | No (`post_quantum_tunnel`, Settings > Experimental) | Yes | `quicwg.rs`, `client_state.rs`, `exit_selection.rs`, `network_config.rs` |
| Userspace TCP (in `51a4a42`) | smoltcp TCP stream inside the tunnel. Only PQ WireGuard uses it. | With PQ WireGuard only | Yes | `quicwg.rs` (`IpPacketIo`) |
| Source-IP filter `01d3e1b` | Drops outbound packets whose source is not the tunnel address. | Yes | Yes. Client side only. | `quicwg.rs` |
| Port 53 penalty `d1bc132`, `2db1ccb` | Adds 25 ms to a port 53 candidate. | Yes | Yes. Client side only. | `relay_selection.rs` (Ombra P6 does the same) |
| API crate `e94483e` to `f7578b5` `43b0498`, `11259a4` | See UD-6. | Yes | Yes, with one limit (UD-6) | `Cargo.toml`, `Cargo.lock` |
| rustls 0.23.48, newer roots `f516bb6` | Fixes RUSTSEC-2026-0349 and others. | Yes | Yes | `Cargo.lock` (Ombra has 0.23.46, which the advisory lists as fixed) |
| Config save `014a77b` | `block_in_place` around the save. | Yes | Yes | `config/mod.rs` (Ombra P41 replaces it) |
| Debug bundle `def6868` | Only Android can call it. The zip uses `File::create_new`. | Yes | Yes | None |
| Apple sender order `2be9a98` | Attaches the packet sender after the network config. Detaches on unset. | Yes (NetworkExtension) | Yes | None. A daemon writes its own `Os` code. |
| Android writer, workers `a906451`, `95866f3` | TUN writer thread, 2 runtime workers. | Android | Yes | `android/*` (Ombra P10, P25) |

Also: the pinned toolchain goes from 1.89.0 to 1.93.1. The lockfile gets 33 new crate names, among them `smoltcp`, `tonic`, `prost`, `h2`, `ml-kem`, `pqcrypto-hqc`.

Implication: nothing in the delta is a protocol break.

### UD-3. The Ombra core has no post-quantum key exchange on the relay link; official v1.189 offers it

Evidence:
- HEAD `rustlib/src/quicwg.rs:800-808`: `rustls_config` uses `aws_lc_rs::default_provider()`. QUIC and TCP/TLS use it.
- Ombra `src/quicwg.rs:1264-1269`: the same function uses `ring::default_provider()`. ring has no ML-KEM.
- `rustls-0.23.46/src/crypto/aws_lc_rs/mod.rs:254-262`: `X25519MLKEM768` is first with the `prefer-post-quantum` feature. `cargo tree -e features` for `aarch64-apple-darwin` shows that the Ombra build has this feature.
- The installed official app reports version 1.189 (`defaults read .../Info CFBundleShortVersionString`), which is the HEAD tag.
- The API link is different. `obscuravpn-api` uses the process default provider, which is aws-lc (Ombra `src/apple/ffi.rs:62`, `src/android/ffi.rs:90`).

Scope: this protects the client-to-relay leg against "record now, decrypt later". The relay-to-exit leg stays plain WireGuard (X25519).

Implication: port it. It is a change of one provider line. aws-lc is already a dependency, so there is no new crate.

VERIFY: (1) Run the host tests after the change. (2) Owner: connect with TCP/TLS in a test build and log `negotiated_key_exchange_group()`. This shows if the relay accepts ML-KEM. (3) The ClientHello grows by about 1.2 KB and can need two QUIC Initial packets. Run the lab and one connect on a poor network.

### UD-4. PQ WireGuard is optional, off by default, and costly in code

Evidence:
- HEAD `rustlib/src/client_state.rs:399` (`unwrap_or(false)`), `:411-417`.
- `rustlib/src/mullvad_ephemeral_peer/mod.rs:22-25`: gRPC to the in-tunnel Mullvad config service, port 1337, 10 s limit. `kem.rs`: ML-KEM-1024 and HQC-256. The preshared key is the XOR of the two secrets.
- `network_config.rs:16`: only exits of "Mullvad VPN" qualify. Ombra `docs/research/product.md:184` says that all exits are Mullvad.
- Size: 794 lines in `mullvad_ephemeral_peer/` and `userspace_tcp*.rs`, plus `switch_peer`.
- `pqcrypto-hqc`, `pqcrypto-internals` and `pqcrypto-traits` are "unmaintained" (RUSTSEC-2026-0168, -0163, -0162). HQC is C code from PQClean.
- `obscura-ui/src/translations/en.json:170`: "Connecting takes slightly longer."

Implication: do not port it for the first version. It conflicts with "few dependencies". The official app does not turn it on by default either. State in the README that Ombra Mac does not have it.

### UD-5. The Ombra core does not drop outbound packets with a foreign source address

Evidence:
- HEAD `rustlib/src/quicwg.rs:423` and `:1184` (`check_outbound_packet_source`): drops a packet whose source is not the tunnel IPv4 or IPv6 address.
- Ombra `src/quicwg.rs:629` (`fn send`): no such check. A search for `check_outbound_packet_source` and `client_ip_v6` finds nothing in Ombra.

Implication: this matters more on a Mac with `utun` and routes than in a NetworkExtension or `VpnService`. A socket that was bound before the connect can send into `utun` with the LAN address or the global IPv6 address. WireGuard at the exit rejects such a packet, but the exit can still see the address. That is a privacy leak. Port the filter (about 40 lines, plus a test). Include the Speed mode path (`connect_udp`), which upstream does not have. A `pf` rule that blocks foreign sources on `utun` is a second layer.

VERIFY: on the Mac, start a long connection, connect the VPN, then owner runs `tcpdump` on `utun` and looks for other source addresses.

### UD-6. A client at the base still works with the service, with one limit at proof of work

Evidence (diff of the public `obscuravpn-api` repo, `e94483e..f7578b5`):
- `src/client.rs`: `POW_SOLVE_TIMEOUT` goes from 10 s to 60 s.
- `src/cmd/mod.rs`: new error kinds `RelayUnavailable`, `IneligibleForFriendCodes`, `AdminNnnCaseNotFound`. The base maps unknown kinds to `Unknown`.
- `src/types.rs`: new field `eligible_for_friend_codes` with `serde(default)`.
- `Cargo.toml`: `webpki-roots` minimum 1.0.10 (Ombra has 1.0.11).
- No change in the relay protocol, ALPN, `neptun`, `quinn` or `quinn-proto`.
- HEAD does not act on `RelayUnavailable` (`errors.rs:80` maps it to the generic `ApiError`).
- Last recorded live test of the base client: 2026-11-27 (Ombra `docs/research/device-test.md`, 0.2.18). That is before the upstream PQ commits.

Implication: the limit is account creation or a rate-limit challenge that needs more than 10 s of work. A login-only Mac app is not likely to see it. To remove the limit, move the API rev to `f7578b5` and add the three error kinds to two `match` blocks (`errors.rs`, `manager_cmd.rs`).

VERIFY: owner connects the current Ombra release once to confirm that the service accepts the base client today.

### UD-7. Upstream fixed some of the same problems by itself

| Ombra patch | Upstream change | Same result? |
|---|---|---|
| P6: port 53 counts with 25 ms more | `d1bc132` (5 ms), `2db1ccb` (25 ms) | Yes, same constant. Ombra also applies it to the race deadline. |
| P10, P25: TUN writer thread, 4096 packets | `a906451`, queue of 4096 | Yes, on Android. Ombra also sets priority and has batching. |
| P10: 1 runtime worker | `95866f3`: 2 workers | Same aim, different value. Android only. |
| P41: config writer thread | `014a77b`: `block_in_place` | Same aim. Ombra does not block the worker and keeps only the newest config. |
| Crate update 2026-10-28 (rustls, webpki) | `f516bb6` | Yes, for TLS crates only. |

Evidence: Ombra `rust/UPSTREAM.md`; HEAD `relay_selection.rs:13`, `android/tunnel.rs:12`, `android/ffi.rs:52`, `config/mod.rs:32`.

Implication: these give no reason to re-vendor.

### UD-8. Plain upstream HEAD misses fixes that a root daemon needs

Evidence at HEAD (patch IDs from Ombra `rust/UPSTREAM.md`):
- `tunnel_state.rs`, `liveness.rs`, `net.rs`, `config/persistence.rs` and `config/cached.rs` have no upstream change. So the Ombra fixes in them are absent: connect backoff (P9, P19, P36), the tunnel that stays "Connected" after a failed OS network setup (P20), dummy TUN retries (P31), temporary config copies with the account number (P22).
- P12: `client_state.rs` `cache_auth_token` still writes a token into the current config with no account check.
- P17: `manager.rs:222-224` still stores an API URL from the login answer.
- P29: `exit_selection.rs` still returns no exit after it clears the filters.
- P34: the TCP/TLS `queued_oks` queue still has no limit (`quicwg.rs:1057`).
- P13 and P3: no encryption of `config.json` and no log redaction.
- Q1 to Q3: the `quinn-proto` stall fixes are not upstream (`quinn-proto` is still 0.11.19).
- P1, P5: no relay choice and no Speed mode.
- Not a HEAD defect: P48 (empty WireGuard message). HEAD decrypts into a 64 KiB buffer (`quicwg.rs:204`, `:338`), so the neptun panic needs the small buffer of the Ombra batched path.

Implication: option (c) removes tested fixes and features. Reject it.

### UD-9. Upstream added no macOS logic to the core

Evidence: the only Apple change is `rustlib/src/apple/os_impl.rs` (UD-2, `2be9a98`). HEAD has no `utun`, route, DNS or `pf` code for macOS. `bin/obscura/service/mod.rs:29-31` supports Linux and Windows only. The official Mac app keeps network control in Swift and NetworkExtension.

Implication: Ombra Mac writes its own `Os` implementation and daemon under each option. The upstream `linux/` and `windows/` modules are a layout model for a `macos/` module.

### UD-10. The Ombra lockfile is in better shape than the HEAD lockfile

Evidence:
- `cargo deny --offline --locked --target aarch64-apple-darwin check advisories` in the Ombra core: `advisories ok` (with the ignore list in `deny.toml`). cargo-deny does not see the patched `quinn-proto`; a version match by script finds no advisory for 0.11.19.
- A version match of each lockfile against the local RustSec database (commit `6c06395`, 2026-12-23): base 47 hits, HEAD 33, Ombra 18. The Ombra hits are maintenance notices, `zip` extraction (the core only writes), an AVX-512 bug (x86 only), and `webpki-root-certs`, which is not in the macOS dependency tree.
- HEAD still has, among others: `serde_json` 1.0.140 (RUSTSEC-2026-0650, stack overflow from untrusted JSON), `bytes` 1.10.1 (-0007), `tokio` 1.45.1 (-0386), `etherparse` 0.17.0 (-0596), `time` 0.3.37 (-0009), `url` 2.5.8 (-0592), `tracing-subscriber` 0.3.18 (RUSTSEC-2025-0055).

Implication: a new client must start from the Ombra `Cargo.lock`, not the upstream one. Add `aarch64-apple-darwin` to the audit script, because `scripts/audit-rust.zsh` checks only Android.

VERIFY: the HEAD count is for all targets. It does not tell which crates reach a macOS build.

### UD-11. Key handling and daemon surface: points that a new Mac client must not miss

Evidence:
- `WgKeyStore` has `Plaintext`, `Keychain` (callbacks), `Sealed` and `None` (Ombra `src/wg_key_store/mod.rs:85`). The sealed back ends use a TPM (Linux, Windows). The Keychain callbacks come from the host code (`apple/ffi.rs:83`).
- Config encryption (P13) runs only if the caller gives a key: `Manager::new(.., config_key, ..)`. `config::ConfigKey` is public. With no key, `config.json` is plain text.
- The Ombra build has both rustls providers (`ring` and `aws_lc_rs`). `obscuravpn-api` calls `ClientConfig::builder()` (`client.rs:455`). The daemon must call `install_default()` first, or rustls panics.
- `ManagerCmd` has `SetApiUrl`, `SetApiHostAlternate`, `CreateDebugBundle` and `TerminateProcess`. `SetApiUrl` changes where the account number goes at the next login.
- Ombra `src/debug_bundle/zipper.rs:23` uses `File::create`, and the command runs on all platforms. HEAD changed both (`def6868`).

Implication: the daemon (1) installs aws-lc at start, (2) gives a `ConfigKey` and a key store, (3) forwards only a fixed list of commands from the socket, never these four, and (4) checks the peer user ID on the socket.

VERIFY: test if an ad-hoc signed daemon can read its own System keychain item after a rebuild. If it cannot, use a root-only 0600 key file.

### UD-12. Cost of a re-vendor to HEAD

Method: a temporary repo with base, HEAD and Ombra trees. `git merge-tree` for the whole tree, then one in-memory 3-way merge for each Ombra commit that touches the core. No change to the Ombra repo.

Evidence:
- 8 of 43 commits conflict: the squashed "Ombra 0.2.1" (11 files), "0.2.3", two crate updates, the fragment copy (P21), the pinned exit (P29), "0.2.18" (batched path) and the 0.2.22 stall fix (`Cargo.toml` only).
- Whole-tree merge: 13 files, 47 hunks, 15 of them in `Cargo.lock`. Files that a Mac build compiles: `quicwg.rs` 12, `client_state.rs` 5, `relay_selection.rs` 2, `Cargo.toml` 2, `config/mod.rs`, `exit_selection.rs`, `network_config.rs` 1 each. The other hunks are Android and Linux files.
- Breaks that a text merge does not show: `QuicWgConn::connect` has a new `client_ip_v6` parameter (Ombra lab and tests call it), `select_next_exit` has a new `require_post_quantum` parameter, and Ombra `connect_udp` must set the new address fields.
- The patch order in `UPSTREAM.md` then needs `cargo fetch` for the new crates, toolchain 1.93.1 and a new crate update round (UD-10).

Implication: the work is medium to large. It changes the Android app too, so it needs new phone tests by the owner.

VERIFY: the counts are text conflicts only. Nobody compiled a merged tree. The replay takes the Ombra side at each conflict, so later conflicts can be higher or lower.

### UD-13. The Ombra core type-checks on this Mac, but that covers only the portable part

Evidence:
- `cargo check --lib --locked --offline` in the Ombra core, toolchain 1.89.0, host `aarch64-apple-darwin`: success in 58 s. The target directory was outside the repo.
- Ombra `docs/research/lab-2026-12.md`: the link lab and the CPU lab run on this Mac.
- `net.rs:67` binds sockets to an interface on Apple. An unbound test socket on this Mac accepts the 8 MiB receive buffer (P28) and the 2 MiB send buffer.
- Not on macOS: the Android TUN reader and writer (P10, P24, P25, part of P39), `sendmmsg` and `recvmmsg` (`quicwg.rs:1622`, `:1699` select a one-packet loop), and the extra ICMP error list (`quicwg.rs:1067`, empty).
- `UPSTREAM.md` marks P39, P47, P50 and P52 "done, phone test open".

Implication: "proven on the phone" applies to most of the protocol logic. It does not apply to TUN input and output, routes, DNS, the kill switch, sleep or network change on a Mac. Speed mode has no test against a real relay from macOS.

### UD-14. "Will it be worse than the standard Obscura app?" (core part only)

| Point | Ombra Mac on the Ombra core, with no change | With the two ports |
|---|---|---|
| PQ relay TLS (official default) | Worse | Equal |
| PQ WireGuard (official option, off) | Missing | Missing |
| Source-IP filter | Worse | Equal |
| Stall, retry and leak fixes (UD-8) | Better | Better |
| Relay choice, Speed mode | More | More |
| Speed on this Mac | Not measured | Not measured |

Evidence: UD-3 to UD-8. The large Android speed gain against official 1.181 (Ombra `docs/research/device-test.md`, 2026-10-23) came from Android TUN handling. Do not claim it for a Mac.

Implication: the honest answer is: the tunnel core can be equal or better, if the two ports are done. The risk is in the new macOS code (UD-13), where the official app uses Apple NetworkExtension and Ombra Mac cannot.

VERIFY: A/B on this Mac with the same relay and exit: speed, idle and loaded ping, CPU time for each GB, leak test at sleep, wake and Wi-Fi change.

## Open questions

1. Does the relay negotiate X25519MLKEM768 today? (UD-3)
2. Does the owner want PQ WireGuard later, with `smoltcp`, `tonic` and unmaintained C code? (UD-4)
3. How does Ombra Mac take the core: a path to the Ombra repo, a submodule, or a copy at a pinned commit? A shared core gives one patch log. A copy lets the two apps move apart.
4. Does the source-IP filter also go into the Android build? (UD-5)
5. Will Ombra Mac create accounts? If yes, move the API rev first. (UD-6)

## Recommendations

| Option | Effort | Risk | Verdict |
|---|---|---|---|
| (a) Ombra core as it is, then add two patches | Small: 1 provider line, about 40 lines and a test, plus the Mac daemon that each option needs | Low for the service (UD-6). Medium for the new macOS code. | **Use this** |
| (b) Re-vendor HEAD, apply the patches again, then build | Medium to large: 47 conflict hunks, silent signature breaks, crate updates, Android retest | Medium: regressions in a released Android app | Later, as a separate Ombra task |
| (c) Plain HEAD, no Ombra patches | Smallest for the core | High: connect loops with no backoff, open advisories, plain text config, no Speed mode | Reject |

1. Build on the Ombra core at its current commit.
2. Add two patches in the Ombra repo with the process in `rust/UPSTREAM.md` (one commit each, a table row, tests): PQ relay TLS (UD-3) and the source-IP filter (UD-5). Do not change the core silently from the Mac project.
3. Do not port PQ WireGuard now.
4. Start the Mac lockfile from the Ombra lockfile. Audit the macOS target before each release.
5. Follow the four daemon rules in UD-11.
6. Plan option (b) when upstream changes the protocol or when the owner wants PQ WireGuard.
