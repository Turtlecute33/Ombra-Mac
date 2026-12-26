# Review: core integration

Checked: each statement of `docs/DESIGN.md` about the Ombra core, against the source at commit `9e89bd8` and the API crate `e94483e` (`O:` = `rust/obscura-core/src/`, `API:` = `obscuravpn-api/src/`).
How: code reading, plus `cargo check --offline` of an external crate that makes each call of §5.3, and of a scratch copy of the core with patch C1. Nothing ran, and no network was used.

### CI-1 [high] [fixed] A change of exit, transport or padding applies the placeholder config
PROBLEM: §6.4 says that the core "sends an equal placeholder that `apply` skips" and that "the system state does not change until a new tunnel has another address". This is false for each `set` that changes the tunnel.
- The core keeps the config of the last tunnel only when the arguments and the relay transport stay the same (`O:tunnel_state.rs:255-256`, `:285-292`).
- For other arguments `kept_for` is `None`, so the core sends `OsNetworkConfig::dummy` (`:343-360`): 10.75.76.77, DNS 10.64.0.99 (`O:network_config.rs:68-75`). This is not equal to the real config.
- So one exit change runs steps 2, 3, 4 and 5 of §5.3 two times: two `pf` loads, two address changes, two DNS publications. UA-3 calls this a fault of the official app ("real, placeholder, real") and tells us not to copy it.
- §4.4 has the opposite error. In `connecting` the device can hold the real address, for example 5 s after a network loss (`O:tunnel_state.rs:555`: a TUN that is up stays as it is).

FIX: Add this rule to §5.3: "A placeholder never changes a device that exists. It only sets an empty sender." The daemon finds it with `config == OsNetworkConfig::dummy(Default::default(), false)`. This compiles from another crate. Correct §6.4. In §4.4, say that the system state follows the last applied config and not the phase.
Option for the lead: with `pf` as the lock, the first placeholder also needs no device. Then a connect changes the system one time, and the placeholder address leaves the design.
VERIFY: Unit test in `machine`: real config A, placeholder, real config B. Expect no call for the placeholder and one change for B. Owner: change the exit while connected. The log shows one `pf` load.

RESOLUTION: §5.3, case "Hold", §6.4 and §4.4. The option "no device for the first placeholder" is rejected: the `/1` routes are the second layer if macOS ignores `pf` after an update, and the device costs no extra code (§2.3).

### CI-2 [high] [fixed] An error of `Manager::new` leaves a locked Mac without a Disconnect button
PROBLEM: `Manager::new` returns `Result<_, ConfigLoadError>` (`O:manager.rs:211`). It fails when `config.json` cannot be read, and when a damaged file cannot be moved or replaced, for example on a full disk (`O:config/persistence.rs`, `load_with_key`). §5.2 does not say what the daemon does then.
The core starts in step 10 and the XPC listener in step 11. If the error ends the process, launchd starts it again without end. The lock is closed, the app shows `mismatch` ("Ombra was updated"), and a restart of the Mac does not help, because `wanted` stays. Only the recovery command opens the Mac.

FIX: In §5.2, start the listener and `Control` also when the core does not start. State: `phase = locked`, `problem = system`. `disconnect` works. `connect` and `login` reply `internal`. Try `Manager::new` again each 60 s. Never delete `config.json` automatically for a read error.
VERIFY: Unit test: a folder in place of `config.json` gives `ReadError`. Scripted test with a fake core that fails to start: `hello` and `disconnect` work, and the lock opens only after `disconnect`.

RESOLUTION: §5.2.1, recovery mode. It has no 60 s timer: "Try again" is a button, and Disconnect always works. A timer would only repeat a fault that a person must repair.

### CI-3 [high] [fixed] The daemon cannot repair a dead `utun` reader, and never asks the core for the config again
PROBLEM: §5.4 says that the reader is "the logic of `android/tunnel.rs`". That reader stops for good at each read error except `EAGAIN`, and at a read of 0 bytes (`O:android/tunnel.rs`, `read_loop`). Android repairs this: it skips an equal config only when `tun.is_alive()` (`O:android/os_impl.rs`, `set_os_network_config`). The skip rule of §5.3 has no such check.
- The liveness probes start inside the core, so they do not need the reader. The core stays `Connected` and sends no new config. The app shows "Protected", but no packet goes out.
- §5.3 also says "The daemon never asks for a refresh". There is a second case where it must. If the 3 s wait of §6.7 ends without "the core let go", `unlock` closes the device. A fast new `connect` can then turn `active` off and on before the core sees it, because a watch channel keeps only the last value. The core is still in its target state, so it does not call `set_os_network_config`. The Mac is locked, has no device, and stays so.

FIX: In §5.4: the reader reports its end to `Control` as an event. `EINTR` and `ENOBUFS` do not end it. In §5.3: when the device is gone or its reader ended, close it and call `run_on_client_state(|c| c.refresh_os_network_config())`. The core then sends the current config and sender again without a reconnect (`O:tunnel_state.rs:240-246`, `O:client_state.rs:444`). Call it also at each `connect`. Delete the sentence "The daemon never asks for a refresh".
VERIFY: `cargo check` shows that the call is public. Scripted tests: the reader ends while connected, then a new device with the current sender appears. `disconnect` without an answer from the core, then `connect`, gives a device.

RESOLUTION: §5.4 (end of the reader), §5.3 (Replace with the stored config and sender, and `refresh_os_network_config` at each `connect`).

### CI-4 [medium] [fixed] After a login or logout that returns `saveFailed`, padding is off and nobody sends the settings again
PROBLEM: `set_account_id` first replaces the core config, and then returns `ConfigDirty` if the disk write failed (`O:client_state.rs:256-299`). So `login` and `logout` return an error, but the core has a new account state and default settings. The default of `quicFramePadding` is off (`O:relay_selection.rs`, `RelayTransport::new`). §5.3 sends the settings "after each login and after each logout" and does not name this case. A direct implementation sends them only after `Ok`. Stealth then runs without padding, while the app shows padding on.
After a logout with this error, the account number is still in the file. §5.10 promises that it is deleted.

FIX: §5.3: "Send all settings after each call of `login` and `logout`, also after an error." §5.10: "If logout returns `saveFailed`, the app says that the number is still on the disk and offers Log out again." A second call writes the file again, because `change_sync` repeats a failed write (`O:config/mod.rs:149-158`).
VERIFY: Scripted test: the fake core returns `ConfigDirty` for both calls. Expect a full settings push each time.

RESOLUTION: §5.3 "Settings push" and §5.10.

### CI-5 [medium] [fixed] `Control` can block on calls of the core
PROBLEM: `Control` is one loop that also answers `set_os_network_config` and `disconnect`. The design does not say which core calls it may await. Three can stop it:
- `get_exit_list(None)` waits until a list exists (`O:manager.rs:431-450`). Before the first login there is none. If `hello` awaits it, the app never gets a reply.
- `login` can run for minutes. Each request tries the API host, the backup host, and the API host without SNI, with a limit of 60 s each, and can add a proof of work of up to 10 s (`API:client.rs`, `send_http`, `request_token`). `disconnect` must work in that time.
- §6.7 step 3 waits up to 3 s for "the core let go". The core awaits `set_os_network_config` without a way to cancel it (`O:tunnel_state.rs:346-360`). If `Control` waits in place and does not answer a config in the channel, each such disconnect takes the full 3 s and leads to the second case of CI-3.

FIX: Add to §4.2: "`Control` never awaits a core call. `login`, `get_account_info` and the list updates run as tasks on the runtime and come back as events. The wait of §6.7 is a state with a timer, and the loop answers a waiting config with `Err` in that state." Replace `get_exit_list` in §5.3 by `get_cached_exit_list()` in `run_on_client_state`, which returns at once, and read it at each change of the client state. While a login runs, `logout` replies `busy`.
VERIFY: Scripted tests: `hello` without a list replies with `exits: []`. A login that never ends does not delay `disconnect`. A config in the channel at `disconnect` gets `Err` at once.

RESOLUTION: §4.2: `Control` never awaits a core call. §5.3: cached exit list. The wait of §6.7 is gone (SM-5). The reply during a login is `other`, not `busy`.

### CI-6 [medium] [fixed] The gate "only on macOS" also changes the host tests and the lab of the Android app
PROBLEM: F12 and §5.3 gate C1 and C2 by the target OS. The Android build does not change, this is correct. But the Ombra repo runs its Rust tests on this Mac (`rust/UPSTREAM.md:16`, `cargo test --locked --offline`), and `scripts/lab.zsh` builds for the Mac by default. With `cfg(target_os = "macos")`, these tests use aws-lc and later the connected socket. The Android path (`ring`, not connected) then has no host test, and old and new lab numbers do not compare.
The test relay has only the `ring` provider (`O:test_relay.rs:82`, `:402`). So a host test of C1 never completes a post-quantum handshake.

FIX: Gate by a Cargo feature that is off by default, for example `relay-pq` and later `connected-udp`. `daemon/Cargo.toml` turns it on. Android does not, so F12 stays true for the build and for its tests. D4 becomes a one-word change. Tested on a scratch copy: `cargo check --lib --tests --locked --offline` passes with and without the feature, and `Cargo.lock` does not change. With the feature on, the test relay also uses aws-lc, and one test reads the negotiated group.
VERIFY: Run the host tests of the Ombra repo in both configurations. `cargo tree -e features` of the daemon shows the feature, the Android build does not.

RESOLUTION: §5.3, "Core patches": Cargo features `relay-pq` and `connected-udp`, off by default. F12 and D4 changed.

### CI-7 [medium] [fixed] T13 does not test post-quantum TLS for Stealth, which is the default transport
PROBLEM: §1.1 says "Same after core patch C1 and T13". T13 connects only with TCP/TLS. Both transports use the same client setting (`O:quicwg.rs:1264-1284`), but the relay can have other settings for QUIC. UD-3 also asks for a check that the design lost: the ClientHello grows by about 1.2 KB, so the first QUIC flight can need two packets for each relay and port of the race.

FIX: T13: capture one connect for each transport. The keys of QUIC Initial packets come from the visible connection ID, so Wireshark can decode the ServerHello. Pass: group `0x11EC` in both. Add one Stealth connect on a poor network. In §1.1, write "after T13 for each transport".
VERIFY: Owner test T13 in the new form. The CI-6 test shows the handshake over QUIC on loopback.

RESOLUTION: T13 has both transports and a poor network. §1.1 says "T13 for each transport".

### CI-8 [medium] [fixed] `login` with another number while a login exists stops the tunnel and forgets the account without a rule
PROBLEM: §7.4 limits `logout` to `unlocked`, but gives no condition for `login`. If an account exists and the number is different, the core drops the token, the WireGuard key, the lists and all settings, and sets `tunnel_active` to false (`O:client_state.rs:256-291`). It keeps a tunnel only when there was no account before (`:268`). So a login while connected closes the tunnel and starts a new one with another account. This is the case that the rule for `logout` prevents.

FIX: §7.4: `login` works only when no account exists. Else the reply is a new code `alreadyLoggedIn`. It stays possible while `wanted` is on, because after a reset of the config the user must be able to log in with the lock closed.
VERIFY: Scripted test: `login` with an account gives the error and no core call. `login` without an account and with `wanted` on keeps the lock and the device.

RESOLUTION: §7.4. See PI-9.

### CI-9 [medium] [fixed] Two important errors arrive only as `other`
PROBLEM: §7.5 says that `engine.rs` maps the core codes. The core gives `Other` for `NoExit` and for `SetOsNetworkConfig` (`O:errors.rs:94-103`).
- If the service removes the last server of the stored city, each connect fails with `NoExit` and repeats without end (about 30 s between the tries). The Mac is locked, and the app cannot say what to do. `unknownExit` exists only as a command error.
- `system` is in the `problem` list, but no text says where it comes from. The core cannot give it.

FIX: §7.5: "`Machine` sets `system` when a system step fails. `engine.rs` sets `unknownExit` when the stored exit has no entry in the current exit list." Add `unknownExit` to the `problem` list. `ProblemView` shows "This location is no longer available" with the button "Use Fastest". The daemon does not change the exit by itself.
VERIFY: Unit tests in `engine`: a list without the stored city gives `unknownExit`. A failed `Machine` step gives `system`.

RESOLUTION: §7.5: `unknownExit` is a problem with the button "Use Fastest". The code `system` is removed: a failed system step is `other`, and the log has the cause.

### CI-10 [medium] [fixed] The phase `reconnecting` cannot come from the core flag alone
PROBLEM: §4.4 defines `reconnecting` as "the core lost a tunnel". `VpnStatus::Connecting.reconnecting` is true only when the receive side of a tunnel failed (`O:manager.rs:173`, `O:tunnel_state.rs:107-117`). It is false when a TCP/TLS tunnel must connect again for a new network, when no network came back in 5 s, and when a setting changed. In these cases the app shows "Connecting". §6.12 then tells the user on a TCP/TLS tunnel to disconnect because of a sign-in page.

FIX: §4.4: the daemon decides. `reconnecting` means that the core is in `Connecting` and a `Connected` status came since `wanted` went on. Ignore the flag of the core.
VERIFY: Table test in `state`: `Connected`, then `Connecting { reconnecting: false }`, gives `reconnecting`.

RESOLUTION: §4.4. The phase `reconnecting` is removed. The case is `connecting` with one set of texts, so the flag of the core has no use.

### CI-11 [low] [fixed] A copy of the account number can stay on the disk
PROBLEM: §5.9 and §5.10 know only `core/config.json`. If this file does not parse, the core moves it to `config-backup-<time>.json` and starts empty (`O:config/persistence.rs`, `load_with_key`). The backup holds the number and the token. The core deletes backups only when the account changes (`O:client_state.rs:292`). After such a reset there is no account, so `logout` deletes nothing. The copy stays until the next login. The user also gets no reason for the lost login.

FIX: Add the backup and the `.tmp*` files to the table of §5.9. If the core has no account after its start, call `obscuravpn_client::config::delete_backups(core_dir)` (public, checked) and report `settingsReset`.
VERIFY: Unit test in a temporary folder: a damaged `config.json` with a test number. After the start, no file has the number.

RESOLUTION: §5.3 (`delete_backups`) and the table of §5.9. The app shows `notLoggedIn`. There is no `settingsReset` code any more (SM-20).

### CI-12 [low] [fixed] `Err(())` does not always make the core try again
PROBLEM: §5.3 says that `Err(())` "makes the core try again with its own wait (P31, P9)". Without a network this is false. The core logs the error and waits for a change of the target state (`O:tunnel_state.rs:553-573`). After a failed `utun` open at boot without a network, there is no second try until a network comes. `pf` stays closed, so this is not a leak.

FIX: §5.3: "With a network, the core tries again after 0, 1, 3, 7, 15, then 29 s. Without a network it waits for the next change." If CI-1 drops the first placeholder, this case goes away.
VERIFY: Scripted test: fake network `None` and a failed device step give one error, then success after the network comes.

RESOLUTION: §5.3, first point of `Bridge`.

### CI-13 [low] [fixed] The log cannot tell why a connect failed
PROBLEM: §5.11 keeps only the `message_id` for core events. The line for a failed connect is one event for all causes (`OfLfwKhf`, `O:tunnel_state.rs:408`), and its cause is in a field that the log drops. Crates such as quinn and neptun have no `message_id`, so their lines hold only the target. The debug bundle is not in 0.1, so this log is the only help.

FIX: Log each change of the phase and of the `problem` code. Both are fixed words. For events without a `message_id`, write `metadata.name()`, which holds the source file and line and no data.
VERIFY: The log test of §14.1, plus one case for each: a connect error, and an event without a `message_id`.

RESOLUTION: §5.11: phase and problem changes, and `metadata.name()`.

### CI-14 [low] [fixed] The fallback of probe P2 needs an order that the core does not give
PROBLEM: If the group rule fails, P2 uses "a table of relay and API addresses from the core list". Both are readable: `get_cached_relay_list()` and `config().dns_cache.get(host)` compile from another crate (this closes the open check of CB-19). But the core starts the relay race in the same task that got the first list (`O:client_state.rs:739-747`, `:776-780`), and uses a new API address at once. The daemon hears of both only later. After a login, the first race runs against an empty table and can fail for up to 20 s (`O:relay_selection.rs`, `RACE_WITHOUT_ANSWER`).

FIX: Add to the P2 fallback: "Get the relay list and load the table before the tunnel becomes active. Expect one failed try after an address change." If that is not sufficient, the core needs a callback, which is a third core patch.
VERIFY: Only if P2 (b) or (c) fails: a scripted test for the order list, table, active.

RESOLUTION: §15.3 P2, the fallback has the order list, table, active.

### CI-15 [low] [fixed] The exit and the start of the runtime need two exact rules
PROBLEM:
- §5.12 says "stop the loop and exit 0" in less than 1 s. If `main` returns, tokio waits for blocking tasks without a limit (`tokio-1.54.1/src/runtime/runtime.rs:43-44`). A name lookup of the core is such a task (`O:dns.rs`, `lookup_host`), and with the lock closed it can hang. launchd then kills the daemon after 10 s, which delays each upgrade and shutdown.
- `Manager::new` calls `tokio::spawn` (`O:manager.rs:222-224`), so it panics outside a runtime. §5.2 makes the core in step 10, before `block_on` in step 12. With `panic = "abort"` this ends the start.

FIX: §5.12: "Call `std::process::exit(0)` from the loop. Do not drop the runtime." §5.2 step 8: "Enter the runtime for the rest of `main`."
VERIFY: Test with a blocking task of 60 s on the runtime: `SIGTERM` ends the process in less than 1 s.

RESOLUTION: §5.12: there is no signal handler and no clean exit, so nothing waits for the runtime (SM-6). §5.2 step 9 enters the runtime.

### CI-16 [low] [fixed] The P9 fallback names a private type
PROBLEM: P9 says "compare `WakeInstant` with a 5 s timer". The module is private (`O:lib.rs`, `mod wake_instant`). The compiler stops with E0603 in the external crate.
FIX: Write "compare `clock_gettime_nsec_np(CLOCK_MONOTONIC_RAW)`, which counts sleep, with a 5 s timer". This is the call that the core uses.
VERIFY: `cargo check` of the daemon, if this fallback is necessary.

RESOLUTION: §15.3 P9 names `clock_gettime_nsec_np(CLOCK_MONOTONIC_RAW)`.

### CI-17 [low] [fixed] The build settings do not set the deployment target
PROBLEM: §13.4 lists what the daemon crate must repeat, but not the macOS version. `rustc --print deployment-target` gives 11.0 for this target. The Rust code and the C shim are then built for macOS 11. The pin call of §7.3 is from macOS 14.4, so clang treats it as a symbol that can be absent. F3 asks for macOS 27.
FIX: Set `MACOSX_DEPLOYMENT_TARGET = "27.0"` in `[env]` of `daemon/.cargo/config.toml`. `build-pkg.zsh` checks `minos` with `otool -l`.
VERIFY: `minos 27.0` in the binary, and no availability warning for `xpc_shim.c`.

RESOLUTION: §13.4 and the `minos` check of §13.5.

### CI-18 [low] [fixed] `zeroize` in the daemon protects nothing
PROBLEM: §5.10 and §12 use `Zeroizing<String>` for the account number. The core keeps the number as a normal `String` in its config for the life of the process (`API:types.rs:55`) and copies the full config at each change (`O:config/mod.rs:137-145`). The daemon also must give a plain `String` to `AccountId::from_string_unchecked`. So many copies stay in memory.
FIX: Remove `zeroize` from the dependency list and the sentence from §5.10. Write there: "The number is in the memory of the daemon while a login exists."
VERIFY: `daemon/Cargo.toml` has no `zeroize`.

RESOLUTION: §5.10 and §12. `zeroize` is removed.

## Checked and sound
- `Manager::new`: the eight arguments, their order and types, `WgKeyStore::Plaintext` and `force_init_inactive = true` compile from another crate.
- All methods of §5.3 are public. No raw JSON command is necessary. `quicFramePadding`, `Quic` and `TcpTls` are the correct names, and the core default for padding is off.
- `mtu_hint = None` is correct: the core reads the interface MTU. On macOS `network_handle` only compares networks, so a counter is safe. QUIC moves to a new socket, TCP/TLS connects again.
- No extra wait before `None` is correct: a live tunnel waits 5 s for the next network.
- `RevocableOs` is not necessary: the daemon refuses configs when `wanted` is off, and at `SIGTERM` the process ends at once.
- `packets_for_os` runs after the core released its WireGuard lock, so a direct `writev` holds no core lock.
- Relay sockets are bound by interface index and API sockets by interface name. The API client uses built-in root certificates and no system proxy crate, so the sandbox needs no `trustd`.
- A login with `wanted` on and no account keeps the tunnel target and the settings. Logout removes the number, the token and the key from memory and from `config.json`, when the write works.
- `message_id` is unique in the WARN and ERROR events of the core.
- `[patch.crates-io]`, a copied `Cargo.lock` and the path dependency work: 530 of 567 packages stay, and no version changes. `prefer-post-quantum` is on in this build.
- The hosts and the built-in address of §10.1 agree with `O:constants.rs`.
