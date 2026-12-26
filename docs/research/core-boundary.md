# Core boundary: what a macOS daemon must give to the Ombra Rust core

Summary:

1. The core starts without JNI. The chain is: tokio runtime, `logging::init`, rustls provider, `Manager::new` (8 arguments). The core compiles for macOS today with no change.
2. A daemon must supply one `Os` implementation, one `watch::Receiver<Option<NetworkInterface>>`, a wake call, and a key store. Nothing else is mandatory.
3. The macOS layer can be a separate crate. The desktop service of the core already does this with only `pub` items. One small core change is necessary for the LAN switch.
4. The core has no kill switch and gives no relay addresses to `Os`. On Android the OS does these jobs. On a Mac the daemon must do them.
5. The vendored core (upstream v1.182) is behind the official Mac app (v1.189) in three security points: post-quantum relay handshake, optional post-quantum exit tunnel, source-address filter. Port them, or the answer to "worse than standard Obscura?" is yes on these points.

Method (2026-12-23):

- Ombra at commit `9e89bd8`. `core/` below is `~/Documents/Github/android/Ombra/rust/obscura-core/`. `up/` is the upstream clone at `5b695de` (tag v1.189).
- Tags: [C] = read in the code or measured. [L] = likely, from code and general knowledge. "VERIFY" = not checked, with the check to do.
- Compile checks used `cargo check --locked --offline` with a target directory outside the repo. The Ombra repo stayed clean. No daemon ran, no utun was made, no network state changed.

---

## 1. How a host starts the core

### CB-1 [C] `Manager::new` is the only constructor that a host needs

Evidence: `core/src/manager.rs:202-226`. Three hosts use it: Android (`core/src/android/ffi.rs:67-114`), Apple (`core/src/apple/ffi.rs:61-111`), desktop service (`core/src/bin/obscura/service/mod.rs:20-67`).

Order of the start:

1. Make a tokio runtime and enter it. `Manager::new` calls `tokio::spawn` (`manager.rs:222-224`), so it panics outside a runtime.
2. `logging::init(base_layer, persistence_dir, datapath_stats)` (`logging.rs:104`). It sets the global subscriber and the panic hook. Call it one time.
3. `rustls::crypto::aws_lc_rs::default_provider().install_default()` (`android/ffi.rs:90`, `apple/ffi.rs:62`, `bin/obscura/main.rs:184`).
4. Make the `Os` implementation and the interface channel.
5. `Manager::new(...)`. It returns `Result<Arc<Manager>, ConfigLoadError>`.

| Argument | Type | Android | Apple (upstream host) | Desktop service |
|---|---|---|---|---|
| `config_dir` | `PathBuf` | `noBackupFilesDir/core` | from Swift | `STATE_DIRECTORY` |
| `wg_key_store` | `WgKeyStore` | `Keychain` | `Keychain` | `Sealed` (TPM), else `Plaintext` |
| `config_key` | `Option<ConfigKey>` | 32 bytes from the Keystore | `None` | `None` |
| `user_agent` | `String` | `Ombra-Android/<version>` | `obscura.net/macos/<version>` | `obscura.net/linux/<version>` |
| `os_impl` | `Arc<impl Os>` | `AndroidOsImpl` | `AppleOsImpl` | `RevocableOs<LinuxOsImpl>` |
| `network_interface` | `watch::Receiver<Option<NetworkInterface>>` | from Kotlin | from `NWPathMonitor` | netlink watcher |
| `log_persistence` | `Option<LogPersistence>` | only with Diagnostics on | `None` on macOS | log directory |
| `force_init_inactive` | `bool` | `true` | `true` | `!is_restart` |

Implication: the daemon start is about 40 lines of Rust. No FFI is necessary. The `Arc<Manager>` lives until the process ends (`manager.rs:199`).

### CB-2 [C] `force_init_inactive` decides if the tunnel comes back after a restart

Evidence: `client_state.rs:105-107` sets `tunnel_active = false` in the stored config. The desktop service passes `!is_restart`: after a crash the tunnel comes back, after a boot it does not (`service/mod.rs:26`, `:58`, `detect_restart` at `:111`). `autoConnect` is only stored; Rust does not act on it (`client_state.rs:453-457`).

Implication: pass `false` if the owner wants "connect at boot" and "reconnect after a crash". With `tunnel_active == true` and no network, the core still calls `set_os_network_config(dummy)` (`tunnel_state.rs:553-571`), so capture starts before the network is there. That is correct for a kill switch.

### CB-3 [C] `ManagerCmd::run` and `Manager::subscribe` are the full control surface

Evidence: `manager_cmd.rs:287` (`from_json`), `:311` (`run`), `manager.rs:236` (`subscribe`), `:415` (`wake`). All are `pub`.

Implication: the socket server reads JSON, calls `run`, writes JSON. To push status, use `subscribe()`; then no long-poll is necessary on the wire.

---

## 2. The `Os` trait

### CB-4 [C] The contract has five methods; three are mandatory

Evidence: `core/src/os/os_trait.rs:8-31`.

| Method | Contract | Android (`android/os_impl.rs`) | Apple (`apple/os_impl.rs`) |
|---|---|---|---|
| `async set_os_network_config(config, tunnel) -> Result<(), ()>` | `Ok` = the OS routes traffic to the tunnel. Can come many times. Set as much as possible, also after an error, to prevent leaks. Never runs at the same time as itself or `unset`. | Same config and live TUN: only the packet sender changes (`:48-57`). Else Kotlin builds a new TUN and gives an fd; `Tun::spawn` starts the reader task and the writer thread (`:59-77`). | Stores the sender, sends the config as JSON to Swift, waits for the callback (`:59-81`). |
| `async unset_os_network_config() -> Result<(), ()>` | `Ok` = the OS stops routing to the tunnel soon. | Drops the TUN (`:79-82`). | Does nothing (`:83-86`). |
| `packet_for_os(packet)` | One packet from the exit to the device. Must not block. | Queue to the writer thread (`:84-88`). | One callback for each packet (`:88-90`). |
| `packets_for_os(&mut Vec<Bytes>)` | A batch. Must leave the `Vec` empty. Default: loop over `packet_for_os`. | One lock and one queue item for each batch (`:90-96`). | Default loop. |
| `forget_os_network_config()` | The next `set` must apply also an equal config. Default: nothing. | Clears the stored config (`:98-102`). | Default. |

Implication: copy the Android logic, not the Apple logic. The macOS `set` must skip an unchanged config, because the core calls it at each connect attempt (`tunnel_state.rs:346-361`).

### CB-5 [C] The packet direction from the OS to the tunnel is a push by the host

Evidence: `set_os_network_config` gives a `QuicWgConnPacketSender` (`quicwg.rs:374-388`). It is `Clone` and holds a `Weak` reference. `send(iterator of &[u8])` drops the packets when the tunnel is gone. During a connect the sender is `QuicWgConnPacketSender::new(None)`, which drops all packets.

Implication: the utun reader stays the same across reconnects. The host only replaces the sender in place (`android/tunnel.rs:142-144`). Set the new sender after the network config is applied. Upstream fixed this order for Apple in commit `2be9a98`; the vendored `apple/os_impl.rs:60` still has the old order.

### CB-6 [C] `OsNetworkConfig` on macOS has no routes and no LAN flag

Evidence: `network_config.rs:125-141`.

| Field | macOS today | Content |
|---|---|---|
| `dns: Vec<IpAddr>` | yes | Tunnel DNS from the API. With a content block flag and a Mullvad exit: one address `100.64.0.<bits>` (`:109-117`, `:153-159`). |
| `ipv4: Ipv4Addr` | yes | Tunnel address, /32. |
| `ipv6: Ipv6Network` | yes | Tunnel address with prefix, usually /128. |
| `mtu: u16` | yes | 1280 (`quicwg.rs:87`). Speed mode: `udpMtu`, 1280 to 1420 (`udp_tunnel.rs:57`). |
| `use_system_dns: bool` | yes | The user wants the system DNS. |
| `routes: Vec<Route>` | Android only | All addresses, or all minus the LAN ranges plus the DNS servers. |
| `local_network_access: bool` | Linux only | LAN switch. |

While the core connects, it sends a dummy config: 10.75.76.77, an fc00 address, DNS 10.64.0.99, MTU 1280 (`:68-75`).

Implication: the LAN switch is part of `TargetState` on all platforms (`tunnel_state.rs:31-41`). So a change calls `set_os_network_config` again, but on macOS the config is equal and has no flag. A macOS `Os` that skips an unchanged config then ignores the switch. Reading `Status.localNetworkAccess` in the `Os` does not fix this safely: another task updates the status (`manager.rs:307-332`), so it can be old at that moment. Fix: core change M1 in CB-28.

### CB-7 [C] LAN route logic is available on macOS

Evidence: `local_network.rs` is `pub`, has no cfg gate, and exports `LAN_V4`, `LAN_V6` and `tunnel_routes(dns, allow_lan)`.

Implication: use the same tables for the routes and for pf. Do not write a second list. The core default for LAN access is "Enabled" (`config/persistence.rs:388-393`). Ombra Android sets it to off (`docs/DESIGN.md` section 7).

### CB-8 [C] `RevocableOs` gives a clean shutdown

Evidence: `os_trait.rs:33-96`, used in `service/mod.rs:43`, `:93-100`. After `revoke()`, the tunnel loop cannot change the OS again. Then the host calls `unset_os_network_config` itself.

Implication: on SIGTERM: `revoke()`, then revert routes and DNS. The service waits up to 20 s for `revoke` (`service/mod.rs:87`). Set `ExitTimeOut` in the launchd plist higher than that, or use a shorter wait. `man launchd.plist` says that launchd sends SIGKILL after this time.

---

## 3. Host inputs and callbacks besides `Os`

### CB-9 [C] The network interface is a mandatory input

Evidence: `net.rs:29-44`, `tunnel_state.rs:535-574`. With `None`, the core stays in `connecting` with `noInternet`. The channel sender must live until the process ends (`manager.rs:200`, `:363-372`).

| Field | Meaning on macOS |
|---|---|
| `name` | For example `en0`. Used for the MTU ioctl and for the API client. |
| `index` | 1 to 2^31-1. Used for `IP_BOUND_IF`. |
| `network_handle: u64` | Not used by the socket code on macOS. See CB-10. |
| `mtu_hint: Option<u16>` | `None` is correct: Rust reads the MTU with `SIOCGIFMTU` (`net.rs:132-158`). |

Implication: the daemon needs an interface monitor that never reports its own utun. It must send `None` when there is no network. The official app uses `NWPathMonitor` and takes `availableInterfaces.first` (`up/apple/Packet Tunnel Provider/PacketTunnelProvider.swift:55-72`). VERIFY: in a root daemon that owns the default route through utun, print the `NWPathMonitor` path. It can report the utun as the first interface.

### CB-10 [C] `network_handle` is a free "network generation" number on macOS

Evidence: only the Android code binds with it (`net.rs:80-85`). `same_network` compares name, index and handle on each platform (`net.rs:48-53`). `Handover::decide` uses that result (`handover.rs:34-41`). The core tests on macOS already change only the handle on `lo0` and get a move to a new socket (`tunnel_state.rs:699-703`, `:910-933`).

Implication: two Wi-Fi networks on `en0` have the same name and index. With handle 0 for both, the core does nothing when the user changes the Wi-Fi. The daemon must change the handle when the IPv4 address or the gateway changes. Then the tunnel moves to a new socket, the API client is new, and the DNS cache expires (`client_state.rs:414-433`). This needs no core change. The official app does not have it: it does a full reconnect at an interface change and nothing at a same-interface change.

### CB-11 [C] A short network loss does not end the tunnel

Evidence: `NETWORK_GAP` = 5 s (`tunnel_state.rs:621-624`, `:262-283`). QUIC and Speed mode move to the new network, TCP/TLS reconnects (`handover.rs:37-41`).

Implication: the monitor can report `None` and then the new interface. Do not add a delay in the daemon.

### CB-12 [C] Wake is a direct call; the host must detect it

Evidence: `Manager::wake()` (`manager.rs:415-420`). It sends a liveness probe and ends a wait between connects. After a wake, 2 lost probes end the tunnel, not 5 (`liveness.rs:10-11`, `:167-184`). No probe goes out if a packet came in the last 3 s (`liveness.rs:37`). `WakeInstant` uses `CLOCK_MONOTONIC_RAW` on macOS and counts sleep time (`wake_instant.rs:1-45`).

Implication: tokio timers do not run while the Mac sleeps, so the daemon must call `wake()` on "system has powered on" (IOKit). Call it on a runtime task, not on the callback thread (`android/ffi.rs:351-354`). VERIFY: does a root LaunchDaemon get `IORegisterForSystemPower` messages with a dispatch queue in place of a run loop?

### CB-13 [C] Key storage needs one secret, not two

Evidence: `WgKeyStore` has `Plaintext`, `Keychain { secret_key, set_secret_key }`, `Sealed` (Linux and Windows only) and `None` (`wg_key_store/mod.rs:85-94`). `ConfigKey` encrypts the full `config.json` with AES-256-GCM (`config/sealed.rs`). With `Plaintext`, the WireGuard key is in `config.json` (`config/persistence.rs:707`). So `ConfigKey` plus `WgKeyStore::Plaintext` puts the account number, the token and the WireGuard key in one encrypted file.

| Option | WireGuard key | Host code |
|---|---|---|
| `Plaintext` + `ConfigKey` | inside the encrypted config | read or make one 32-byte key |
| `Keychain` + `ConfigKey` (Android) | separate secret | two secrets and one callback |
| `None` | memory only, new key at each daemon start | none |

The `set_secret_key` callback runs on a tokio worker while the client state is locked (`android/ffi.rs:155`). It must not call the `Manager`.

Implication: use `Plaintext` + `ConfigKey`. Where the 32-byte key lives decides the real protection. A key file next to the config protects nothing. VERIFY: can the root daemon keep a generic password in the System keychain without an entitlement and without a prompt? A mode-0600 root file on a FileVault disk is the fallback. The core writes the config with a `NamedTempFile` and a rename (`persistence.rs:235-269`); the host must make the directory with mode 0700.

### CB-14 [C] Process exit reasons are Android only

Evidence: `android/ffi.rs:447`, called from `debug_bundle/mod.rs:170-173` behind a cfg gate.

Implication: the daemon ignores this.

### CB-15 [C] The core has periodic work that the host must trigger

Evidence: `CoreController.kt` (app side). Rust does not refresh account info by itself. Rust resets most settings at a login and at a logout (`client_state.rs:258-284`).

The host must:

- Send all settings again after each login and logout (LAN, DNS, padding, SNI, tunnel arguments).
- Call `apiGetAccountInfo` at start, after a login, each 12 h, and when the connect error is `accountExpired`.
- Call `refreshExitList` and `refreshRelayList` at the same times.
- Send `setFeatureFlag quicFramePadding true`. The core default is off (`relay_selection.rs:90`), and the owner's default is on.

Implication: the daemon must own the settings file, as `:vpn` does on Android. The Mac app must not be the source of truth, because the daemon can start before the app.

---

## 4. Outer sockets

### CB-16 [C] On macOS each outer socket is bound with `IP_BOUND_IF`

Evidence: `net.rs:65-68` calls `bind_device_by_index_v4`. In socket2 0.6.5 (`src/sys/unix.rs:2023-2037`) that is `setsockopt(IPPROTO_IP, IP_BOUND_IF, index)`. All relay sockets come from `new_udp` or `new_nonblocking_tcp` (`relay_selection.rs:326`, `quicwg.rs:687`, `:1038`, `:1134`).

| Platform | Outer sockets | API client (HTTPS) |
|---|---|---|
| Android | `android_setsocknetwork(handle)` | not bound, the app is outside the VPN |
| Linux | `SO_MARK` | `SO_MARK` |
| macOS | `IP_BOUND_IF` by index | `IP_BOUND_IF` by name: `client_state.rs:175-176`, hyper-util `connect/http.rs:902-915` |

Implication: the daemon's own traffic does not loop into the utun, with no core change. If the interface is `None`, a socket is not bound. The scoped lookup needs a scoped default route on the physical interface. VERIFY: with the capture routes in place, `route -n get -ifscope en0 <address>` must give the physical gateway. If the daemon deletes the original default route, the bound sockets can fail.

### CB-17 [C] The outer sockets are IPv4 only

Evidence: `Domain::IPV4` in `net.rs:64`. Upstream HEAD has the same (`up/rustlib/src/net.rs:29`).

Implication: no tunnel on an IPv6-only network without NAT64 translation on the Mac. The official app has the same limit. pf can block all outer IPv6 from the daemon except the API.

### CB-18 [L] DNS lookups of the core are not bound to the interface

Evidence: `dns.rs:73` uses `tokio::net::lookup_host`, which is `getaddrinfo`. The API host has a seed address in the binary (`constants.rs`), and an expired cache entry still answers at once (`dns.rs:40-46`). A name without an entry waits up to 60 s (`dns.rs:47-54`, `:70`). The backup API host has no seed.

Implication: on macOS a system process does the lookup, not the daemon. So `IP_BOUND_IF` and a pf rule for the daemon do not apply to it. While the tunnel connects, the DNS points at the dummy server and the lookup fails. The normal case works because of the seed and the cache. The backup host does not work on the first use behind the kill switch. While connected, the lookup goes through the tunnel, which is better for privacy than on Android. VERIFY: in the running daemon, watch port 53 on the physical interface during a refresh. Do not open DNS in pf for this.

### CB-19 [C] The core gives no addresses for a firewall

Evidence: `set_os_network_config` has no relay address. `VpnStatus::Connected.relay` comes only after the connect (`manager.rs:127-134`). The relay race sends to many relays and ports before that (`client_state.rs:803-834`). The Linux kill switch uses the socket mark (`service/os/linux/netfilter.rs:633-637`), which macOS does not have. The `killSwitch` flag has no effect in the shared core (`client_state.rs:1286-1287` test, `netfilter.rs:564` is the only reader).

Implication: the pf design must identify the daemon by user or group, or by a table of all relay addresses. The table is possible with `pub` items: `Manager::get_relay_list(None)` gives `ip_v4` and `ports`, and a closure in `run_on_client_state` can copy `c.borrow().config().dns_cache.get(host)` for the API addresses. VERIFY: compile the second call in an external crate; the type `DnsCache` is in a `pub(crate)` module.

---

## 5. JSON commands

### CB-20 [C] There are 37 commands

Evidence: `manager_cmd.rs:132-242`. Exact JSON for most of them: `~/Documents/Github/android/Ombra/app/src/test/resources/core-contract.json`, written by a core test. rust-ffi.md section 9 lists 32 upstream commands; Ombra adds 5.

Rules of the encoding:

- Request: `{"<command>":{...}}`. A command without fields is `{"ping":{}}`, not `"ping"`.
- Result: the bare payload. Setters give `null`.
- Error: one camelCase code from `ManagerCmdErrorCode` (`:43-58`).
- The desktop IPC wraps both: `{"Ok":...}` or `{"Err":"code"}` (`service/os/linux/mod.rs`, `next_manager_command`).

Minimum for the Mac app:

| Use | Request | Result |
|---|---|---|
| Status | `{"getStatus":{"knownVersion":null\|"<uuid>"}}` (waits for a new version) | `Status`: `version`, `vpnStatus`, `account`, settings |
| Connect | `{"setTunnelArgs":{"args":{"exit":SEL,"relay":SEL,"mode":"quic"\|"tcpTls"\|"wireguardUdp","udpMtu":null},"active":true}}` | `null` |
| Disconnect | `{"setTunnelArgs":{"args":null,"active":false}}` | `null` |
| Login | `{"login":{"accountId":"<digits>","validate":true}}` | `null` |
| Logout | `{"logout":{}}` | `null` |
| Account | `{"apiGetAccountInfo":{}}` | `AccountInfo` (snake_case) |
| Exit list | `{"getExitList":{"knownVersion":null\|"<base64>"}}` (waits) | `{"version","last_updated","value":{"exits":[...]}}` |
| Update exits | `{"refreshExitList":{"freshness":60000}}` (ms) | `null` |
| Speed and ping | `{"getTrafficStats":{}}` | `connectedMs`, `connId`, `txBytes`, `rxBytes`, `latestLatencyMs` |
| LAN | `{"setLocalNetworkAccess":{"enable":false}}` | `null` |
| DNS block | `{"setDnsContentBlock":{"value":{six bools}}}` | `null` |
| Flags | `{"setFeatureFlag":{"flag":"quicFramePadding","active":true}}` | `null` |

`SEL` is `{"any":{}}`, `{"country":{"country_code":"US"}}`, `{"city":{"country_code":"US","city_code":"nyc"}}` or `{"exit":{"id":"..."}}` (for `relay`: `{"relay":{"id":"..."}}`).

`vpnStatus` is `{"disconnected":{}}`, `{"connecting":{"tunnelArgs","connectError","reconnecting"}}` or `{"connected":{"tunnelArgs","exit","relay","clientPublicKey","exitPublicKey","transport"}}`.

Useful later: `getRelayList`, `refreshRelayList`, `setPinnedExits`, `setSniRelay`, `setUseSystemDns`, `setWgKeyMaxAge`, `rotateWgKey`, `refreshOsNetworkConfig` (custom DNS), `apiServiceStatus`, `apiDeleteAccount`.

All other commands: `apiAppleAssociateAccount`, `apiGoogleAssociateAccount`, `apiGoogleBillingDetails`, `apiUseReferralCode`, `createDebugBundle`, `createServiceDebugBundle`, `deleteServiceDebugBundle`, `getDebugInfo`, `terminateProcess`, `ping`, `setApiHostAlternate`, `setApiUrl`, `setAutoConnect`, `setInNewAccountFlow`, `setTailscaleBypass`, `setWireGuardBypass`.

### CB-21 [C] The daemon must not pass each command through

Evidence:

- `setApiUrl` sends the account number to another server at the next login or API call (`client_state.rs:367-376`).
- `terminateProcess` ends the process with `exit(1)` and no OS revert (`manager_cmd.rs:354-363`).
- `getDebugInfo` and the debug bundles contact apple.com and google.com (`client_state.rs:1150-1222`) and run programs as the daemon user (`debug_bundle/populate_tasks.rs`).
- `Status` has the full account number in `accountId` and in `account.account_info.id`.

Implication: use an allow-list of commands in the daemon. Check the peer user of the socket. Remove the account number from the status that goes to the app, as `StatusSanitizer` does on Android. `run` takes an `Option<PeerUid>`, but only the service debug bundle uses it.

### CB-22 [C] A hung-up client leaves a waiting task

Evidence: the desktop service spawns `cmd.run()` (`service/mod.rs:77`). When the client hangs up, only the stream handler ends (`linux/ipc.rs`, `handle_stream`). The task waits until the next status change.

Implication: push the status from `Manager::subscribe()` on one open connection. This is less code than long-polls and has no leak.

### CB-23 [C] The log level needs target names

Evidence: `logging.rs:84-86` adds a global `INFO` directive after `RUST_LOG`. So `RUST_LOG=warn` has no effect. At `INFO` the liveness check writes some lines each second (`liveness.rs:235-263`), and the logs have relay addresses, exit ids and each command. Android sets `obscuravpn_client=warn,obscuravpn_api=warn,quinn=warn,quinn_proto=warn,neptun=warn` before the start (`CoreHost.kt`, `QUIET_RUST_LOG`). Log files do not exist on macOS: `build_log_roller` returns an error (`logging.rs:72-75`).

Implication: set the same string plus the daemon's own target. Use `tracing_subscriber::fmt` to stderr as the base layer. No `tracing-oslog` is necessary.

---

## 6. What compiles on macOS today

### CB-24 [C] The full core compiles for macOS without a change

Evidence: `cargo check --lib --locked --offline`, dev profile:

| Check | Toolchain | Result |
|---|---|---|
| `--lib` | 1.89.0 (pinned in `rust-toolchain.toml`) | OK, 62 s from empty |
| `--lib --bins --examples` | stable 1.100.1 | OK, 1 warning (unused import, `quicwg.rs:48`) |
| `--lib --tests --features quinn-udp/fast-apple-datapath` | stable 1.100.1 | OK |

- `aws-lc-sys` with the `bindgen` feature builds with Command Line Tools only.
- rustc 1.100.1 says that `flume`, `oslog` and `tun-rs` are not used on macOS (`Cargo.toml:45`, `:80`, `:108`).
- rustc 1.89.0 knows `apple-m4` but not `apple-m5`. 1.99.1 and 1.100.1 know `apple-m5`.
- The macOS dependency tree has 234 crate names (`cargo tree -e normal,no-proc-macro`). VERIFY: count again after the cuts in CB-27.

Implication: the daemon must select its own toolchain, 1.99.1 or later. Pin it. Run the core tests with it one time, because Ombra tests with 1.89.0.

### CB-25 [C] The Apple UDP path uses one system call for each datagram, unless a feature is on

Evidence: quinn-udp 0.5.16 `build.rs` defines `apple_fast` = Apple + feature `fast-apple-datapath`. Without it, `BATCH_SIZE` is 1 and it uses `sendmsg` and `recvmsg` (`src/unix.rs:433`, `:541`, `:808-809`). With it, `BATCH_SIZE` is 32 and it uses `sendmsg_x` and `recvmsg_x` (`:384`, `:506`, `:804-806`). Both symbols are in `libsystem_kernel.tbd` of the 27.3 SDK, but in no public header. Neither Ombra nor upstream HEAD turns the feature on (`core/Cargo.toml:56`, `up/rustlib/Cargo.toml:65`).

Implication: the daemon crate can turn it on in its own `Cargo.toml`. Cargo joins features, so no core change is necessary. This is a speed advantage over the official app. The functions are private, so a macOS update can break them. VERIFY: `lab::bench` with and without the feature, in turn. Look at packet loss too: `send` returns `Ok` when `sendmsg_x` sends only a part of the batch (`src/unix.rs`, `apple_fast` `send`).

### CB-26 [C] Code behind an Android or Linux gate that the Mac needs

| Code | Where | What the Mac needs |
|---|---|---|
| TUN reader (batch of 100, yield after a full batch) and writer thread, queue of 4096 | `android/tunnel.rs` (235 lines) | A copy in the daemon. Replace `nix` read and write with `readv` and `writev`, because each utun packet has a 4-byte family header. Replace `use_normal_scheduling`. |
| Skip an unchanged config, change the sender in place, forget | `android/os_impl.rs:16-102` | The same logic. |
| Batch buffer | `os/packet_buffer.rs` | Available on macOS, `pub`. |
| `sendmmsg` and `recvmmsg` for Speed mode | `quicwg.rs:1580-1697` | macOS uses one call for each datagram (`:1622`, `:1699`). `sendmsg_x` and `recvmsg_x` can replace it later. Not for the default mode. |
| ICMP errors that must not end a Speed mode tunnel | `quicwg.rs:1058-1068` | The macOS list is empty. An error such as `EMSGSIZE` or `EHOSTDOWN` ends the receive loop and the tunnel reconnects. Small core change. |
| Service loop, restart marker, shutdown | `bin/obscura/service/mod.rs` | Use as a model. |
| Socket protocol | `linux/ipc.rs`, `service/os/linux/ipc.rs` | Use as a model: length prefix, 1 MB limit, peer credentials. |

`tun-rs` is already a dependency and has a macOS device (`tun-rs-2.7.5/src/platform/macos`), but it writes routes by default (`associate_route`, `device.rs:27-30`). A small own utun module is less code to audit.

### CB-27 [C] The `apple` module is not necessary for a daemon

Evidence: `apple/` is 311 lines of C FFI for Swift. It uses `tracing-oslog` (`apple/ffi.rs:29`). Nothing uses `oslog` directly. `cbindgen` is a build dependency and does nothing without two environment variables (`build.rs:43-57`). `dispatch` comes from neptun, which uses it only in its `device` module (`neptun/src/device/mod.rs:123-199`). `aws-lc-rs` is there only to turn on `bindgen` (`Cargo.toml:105-107`).

Implication: do not use the module. To remove the crates, the core needs a feature gate, for example `apple-ffi`. That is a clean-up, not a condition for the first version. The core also builds a `cdylib` and a `staticlib` (`Cargo.toml:17`), which cost link time in a daemon build.

---

## 7. Separate crate or module in the core

### CB-28 [C] A separate crate works with the items that are `pub` today

Evidence: `bin/obscura` is its own crate. It has a full `Os` implementation and imports only `obscuravpn_client::...` paths (`service/mod.rs:5-9`, `service/os/linux/mod.rs:20-24`, `tun.rs:1-15`). `examples/connect.rs` also compiles on macOS as an external crate.

| Item | Visibility |
|---|---|
| `manager::{Manager, Status, VpnStatus, TunnelArgs}`, `manager_cmd::*` | `pub` |
| `os::os_trait::{Os, RevocableOs}`, `os::packet_buffer::PacketBuffer` | `pub` |
| `network_config::OsNetworkConfig`, `net::NetworkInterface`, `positive_u31::PositiveU31` | `pub` |
| `quicwg::QuicWgConnPacketSender`, `tokio::AbortOnDrop`, `rate_limited_log!` | `pub` |
| `wg_key_store::WgKeyStore`, `config::ConfigKey`, `logging::init`, `local_network::*` | `pub` |
| `android::tunnel::Tun` | `pub(crate)` and Android only |
| `constants::*` (API host names), `dns`, `config::dns_cache`, `liveness`, `handover` | private or `pub(crate)` |

Minimum core changes:

| Change | Separate crate | Module in the core |
|---|---|---|
| M1: `local_network_access` in `OsNetworkConfig` on macOS. Extend the cfg gates in `network_config.rs` and `tunnel_state.rs`. | yes | yes |
| M2: relay TLS with the `aws_lc_rs` provider (upstream `4e7bcc7`, 3 lines), see CB-31 | yes | yes |
| M3: source-address filter (upstream `01d3e1b`), see CB-32 | yes | yes |
| M4: macOS list for `ICMP_ERRNOS` (Speed mode only) | if Speed mode ships | same |
| M5: new `macos/` module, `[[bin]]`, macOS dependencies in `Cargo.toml` | no | yes |
| M6: feature gates to remove `apple`, `cbindgen`, `clap`, `zip`, `diva` | optional | optional |

Without M1 to M6 the separate crate still builds and connects; only the LAN switch does not work live.

Implication: use a separate crate. Reasons: the core stays one shared source for both apps, a re-vendor of upstream stays a clean patch series (`rust/UPSTREAM.md`, "How to update upstream"), and the privileged macOS code is small and easy to review. Upstream HEAD moved its services into the library (`9ca1d1c`), but it has only one product.

### CB-29 [C] A separate crate must repeat four build settings

Evidence: the Cargo Book says that Cargo reads `[patch]` and profiles only from the workspace root (https://doc.rust-lang.org/cargo/reference/overriding-dependencies.html, https://doc.rust-lang.org/cargo/reference/profiles.html).

1. `[patch.crates-io] quinn-proto = ...`. Without it the core does not compile, because `local_ack_eliciting_threshold` is only in the patched copy (`quic_tuning.rs:145`). So the error is loud.
2. `[profile.release]`: `lto`, `codegen-units = 1`, `panic = "abort"`.
3. `Cargo.lock`: start from the core's lock file. It has security updates (`rust/UPSTREAM.md`, "Crate updates"). A new lock file can select other versions.
4. `rust-toolchain.toml` and `.cargo/config.toml` (Cargo and rustup read them from the working directory).

Implication: write these into the first commit. Add an audit script like `scripts/audit-rust.zsh`.

### CB-30 [C] Two ways to get the core, one source

- Git dependency on the public Ombra repo with a fixed `rev`, and the quinn-proto patch from the same `rev`.
- A copy of `rust/` in the Ombra Mac repo.

Implication: the git dependency means that a security fix goes into one place. A copy must be updated by hand. M1 to M4 then go into the Ombra repo first. VERIFY: Android must not change behaviour with M1; it must get M2 and M3 as its own tested release. This needs the owner's decision.

---

## 8. "Will it be worse than standard Obscura?" from the core side

### CB-31 [C] The relay handshake of the vendored core is not post-quantum; the official v1.189 is

Evidence: the core uses the `ring` provider for the relay TLS (`quicwg.rs:1265-1269`). In rustls 0.23.46 only the `aws_lc_rs` provider has `X25519MLKEM768`, and it puts it first with the default feature `prefer-post-quantum` (`src/crypto/aws_lc_rs/mod.rs:255-274`). No such group is in `src/crypto/ring`. Upstream changed the relay TLS to `aws_lc_rs` on 2026-12-08 (`4e7bcc7`). Upstream also added a post-quantum key exchange with the exit on 2026-12-16 (`51a4a42`, about 1350 new lines, a third of them in `Cargo.lock`, flag `postQuantumTunnel`, default off, text in `en.json:170`). The Ombra core has neither.

Implication: M2 is 3 lines and closes the default gap. The exit exchange is large and adds crates (`tonic`, `prost`, `smoltcp`, `ml-kem`, `pqcrypto-hqc`). Leave it out of the first version and say so. VERIFY: that the relays accept the hybrid group (a live test by the owner), and the CPU cost of AES-GCM in aws-lc against ring with `lab::bench`.

### CB-32 [C] The vendored core sends packets with a wrong source address into the tunnel

Evidence: upstream `01d3e1b` drops outbound packets whose source is not the tunnel address. A search for this in `core/src` and `UPSTREAM.md` finds nothing.

Implication: on a Mac this matters more than on Android [L]. A TCP connection that was open before the tunnel keeps its LAN address, and its packets now go to the utun. The exit then sees private LAN addresses. Port the filter to the core (M3), or drop such packets in the daemon's utun reader. VERIFY: open a connection, connect the tunnel, and count the packets with another source on the utun.

### CB-33 [C] Points where the Ombra core is better than the official app

| Point | Official Mac app | Ombra core |
|---|---|---|
| Packets to the OS | One FFI callback and one Swift `Data` for each packet (`up/rustlib/src/apple/os_impl.rs`, `PacketTunnelProvider.swift:403`) | Batches to a writer thread |
| Packets from the OS | One FFI call and one lock for each packet (`PacketTunnelProvider.swift:246-248`) | One lock for a batch of up to 100 |
| Network change | Full reconnect | Move to a new socket, same exit address |
| Data path on loopback | 1311 to 1335 Mbit/s (upstream core at `85ef7e2`, not v1.189) | 1800 to 1829 Mbit/s (`rust/PERF.md` section 1, a bench that copies the code, a Mac, no real TUN, estimate) |
| Padding | Flag, off by default | Fixes for a stall and for ACK traffic (Q1 to Q3) |
| Config on disk | Plain text, key in the keychain | Can be encrypted |

### CB-34 [C] Points where the daemon must replace what NetworkExtension gives

The official host gets these from the OS: sockets of the provider outside the tunnel, DNS lookups outside the tunnel, route and DNS changes in one call, removal of all settings when the provider ends, a wake callback, and the "include all networks" switch. A LaunchDaemon has none of them.

Implication: the data path will not be worse. The risk is in the OS layer: routes, DNS, kill switch, sleep and crash cases. That is where the test time must go.

---

## 9. Android decisions to look at again

### CB-35 One tokio worker thread

Evidence [C]: `RUNTIME_WORKER_THREADS = 1` (`android/ffi.rs:51-55`), chosen from phone tests. The CPU lab on a Mac also has one client worker. It used about 4.3 to 4.5 s of CPU for each GB of upload and 5.4 to 5.5 s for download (`docs/research/lab-2026-12.md` section 2; GB = 10^9 bytes, `lab/bench.rs:503`). That is a limit of about 1.8 Gbit/s up and 1.5 Gbit/s down for one core. It has no real TUN and no `fast-apple-datapath`.

Implication: start with one worker. It is enough for a 1 Gbit/s line, and it uses the least energy. Keep the IPC and the OS calls off this thread: run `route` and pf work in `spawn_blocking` or on the main thread in `block_on`. VERIFY: test 1 against 2 workers with the real utun.

### CB-36 Nice values and the scheduling class

Evidence [C]: `use_normal_scheduling` sets `SCHED_NORMAL` and nice -4 (`android/util.rs:96-113`). `SCHED_NORMAL` is Linux only. The lab sets `QOS_CLASS_USER_INTERACTIVE` on macOS (`lab/bench.rs:361`). `man launchd.plist`: without `ProcessType`, launchd throttles the CPU and the I/O of the job; `Interactive` has no limits.

Implication: set `ProcessType` to `Interactive` and a QoS class for the tokio worker (`on_thread_start`) and the utun writer. VERIFY: `USER_INITIATED` against `USER_INTERACTIVE` for speed and energy.

### CB-37 The 8 MiB receive buffer

Evidence [C]: `net.rs:26-27`. On this Mac `kern.ipc.maxsockbuf` is 8388608 and the default UDP receive buffer is 786896. A test socket got the full 8 MiB. A request for 16 MiB gave 8 MiB and no error.

Implication: keep 8 MiB and 2 MiB. No change is necessary.

### CB-38 The TUN write queue of 4096 packets

Evidence [C]: `android/tunnel.rs:18-23`. It is a fix for slow writes on the phone (up to 15 ms).

Implication [L]: keep the writer thread, because a utun write runs the receive path of the kernel. Measure the queue length on the Mac, then choose the size. For the read side: XNU sets the number of packets that can wait for the reader to 1 (`utun_max_pending_packets`, `bsd/net/if_utun.c` in `apple-oss-distributions/xnu` main). `UTUN_OPT_MAX_PENDING_PACKETS` (16) in `net/if_utun.h` of the SDK changes it. Without that, a batch read gets few packets. VERIFY: read the option with `getsockopt` on a real utun of macOS 27.3.1, and measure the batch size.

### CB-39 Keys

See CB-13. The Keystore has no direct equal for a root daemon. The callback design is not necessary.

### CB-40 Other Android-only behaviour

- `mtu_hint` for CLAT: send `None`.
- Split tunnel: Android does it in Kotlin. The core has no support for it on a Mac. Leave it out.
- Custom DNS: the host replaces `config.dns` and calls `refreshOsNetworkConfig`.
- User agent: `obscuravpn-api/doc/user-agent.md` asks for an identity and a version, and forbids user data. Use `Ombra-Mac/<version>`.

---

## Open questions

1. Does the core stay in the Ombra repo as a git dependency, or does Ombra Mac get a copy? (CB-30, owner)
2. Do M2 (post-quantum relay TLS) and M3 (source filter) also go into Ombra Android? (owner)
3. Where does the 32-byte config key live: System keychain or a root-only file? (CB-13)
4. Does the tunnel start at boot without a login of the Mac user? This decides `force_init_inactive` and the settings owner. (CB-2, CB-15)
5. Do the bound sockets still find the physical gateway after the capture routes are set? (CB-16)
6. How does pf identify the daemon: user, group, or a relay table? (CB-19)
7. Is the backup API host necessary behind the kill switch? If yes, the core needs a seed or a bound DNS query. (CB-18)
8. Does Speed mode ship on the Mac? If no, M4 and the batch code are not necessary.

## Recommendations

1. Make one Rust crate `ombra-daemon` that depends on the core. Do not use the `apple` module. Write no C FFI.
2. Do M1, M2 and M3 in the core before the first release. Together they are small. State openly that the optional post-quantum exit tunnel is missing.
3. Copy the logic of `android/os_impl.rs` and `android/tunnel.rs` into the crate, with `readv` and `writev` for the utun header.
4. Turn on `quinn-udp/fast-apple-datapath` only after an A/B run in the lab.
5. Send a new `network_handle` at each change of address or gateway, so that the tunnel moves and does not reconnect.
6. Use `WgKeyStore::Plaintext` with a `ConfigKey`: one secret, no callback.
7. Give the socket an allow-list of about 15 commands, check the peer user, and remove the account number from the status.
8. Push status from `Manager::subscribe()`; do not copy the long-poll.
9. Set the quiet `RUST_LOG` string in the code. Write no log files.
10. Start with one tokio worker, QoS on both data path threads, `ProcessType` `Interactive`, and the same socket buffers. Measure before any other change.
