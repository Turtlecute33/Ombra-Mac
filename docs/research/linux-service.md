# The Obscura Linux and Windows service, as a model for a Mac daemon

Summary:
1. Upstream already has the shape that we want: one root service with the Rust core, and a user UI that sends `ManagerCmd` JSON over a local socket. A Swift client is small.
2. The Linux kill switch is the strongest that upstream has (nftables). The official Mac app is "routing only" by default. A pf kill switch can give Ombra Mac better leak protection than the default of the official app.
3. The Linux service has no cleanup code for SIGTERM. The kernel and systemd clean up for it. macOS does not do this for pf rules, so a Mac daemon needs its own cleanup and its own recovery.
4. The Linux tools `fwmark`, policy routing and the systemd fd store do not exist on macOS. The replacements are `IP_BOUND_IF`, `/1` routes and a pf `group` rule.
5. Use the Ombra core as the base. The service code in both trees is almost the same. Port the TUN loops from `android/tunnel.rs`, not from `linux/tun.rs`.

Date of the check: 2026-12-23. No program was built or run. No network state was changed.

Source keys:
- `U:` = `/private/tmp/ombra-mac-scratch/obscuravpn-client/rustlib/src/` (upstream HEAD `5b695de`, v1.189)
- `UR:` = the root of the same upstream repository
- `O:` = `~/Documents/Github/android/Ombra/rust/obscura-core/src/` (upstream `85ef7e2` plus the Ombra patches)
- `M:` = `/private/tmp/ombra-mac-scratch/mullvadvpn-app/`
- `XNU:` = `github.com/apple-oss-distributions/xnu`, branch `main`, read on 2026-12-23. It can differ from the kernel of macOS 27.3.1.

Line counts of existing files are measured. Line counts of new code are estimates.

---

## 1. Process model

### LS-1: One binary is the root service and the CLI. A second binary is the user GUI.
Evidence:
- `U:bin/obscura/main.rs:115-130`: the hidden subcommand `service`, and the client subcommands `login`, `connect`, `disconnect`, `status`, `add-operator`, `debug-bundle`.
- `UR:linux/common/obscura.service:7-8`: `Type=notify`, `ExecStart=/usr/bin/obscura service`. There is no `User=`, so the service is root. `Group=obscura` sets only the group (line 10).
- `UR:docs/glossary.md`: "Service" runs independently of user sessions. "UI" is the GUI, the CLI and the tray.
- `U:bin/obscura-gui/main.rs`: the GUI is a separate process of the user (GTK and WebKit). It has no privilege.
- The unit has no sandbox options (no `CapabilityBoundingSet`, no `ProtectSystem`).

Implication for Ombra Mac: the hypothesis (root LaunchDaemon plus a SwiftUI menu bar app) is the proven upstream shape. A CLI in the same binary costs about 180 lines (`U:bin/obscura/cli/mod.rs`, 184 lines). It is useful for tests, but it is not necessary.

### LS-2: The start sequence is lock, DNS check, socket, firewall, TUN, routes, "ready".
Evidence: `U:linux/mod.rs:84-111`:
1. `ServiceLock::new()`: an exclusive `try_lock` on `/run/obscura.lock` (`U:linux/service_lock.rs`, 31 lines, only `std`). The kernel releases the lock when the process ends.
2. Find a DNS manager. The service stops with an error if there is none.
3. Bind the sockets. The lock is a parameter, so only the lock owner can delete a stale socket file (`U:linux/ipc.rs:87`).
4. Take the nftables socket back from systemd, or make a new one (LS-4).
5. Make the TUN device one time. It stays until the process ends.
6. Start the route enforcer and the interface watcher. Send `READY=1`.

Then `U:bin/obscura/service/mod.rs:51-60` makes the `Manager`, and the loop at lines 71-80 starts one tokio task for each command.

Implication for Ombra Mac: copy this sequence, but put the firewall first after the lock. `service_lock.rs` works on macOS as it is, with another path.

### LS-3: On Linux, the service has no SIGTERM handler and does no cleanup at exit.
Evidence:
- `U:bin/obscura/main.rs:210`: `service::run(args, log_persistence, None, None)`. The third argument is the shutdown signal. `None` means "wait forever" (`U:bin/obscura/service/mod.rs:62-69`).
- A search for `signal::`, `SIGTERM` and `ctrl_c` in `U:` finds only the GUI (`bin/obscura-gui/gtk_gui.rs:189`).
- The cleanup code after the loop (`service/mod.rs:82-97`: revoke the manager, then `unset_os_network_config`, with a limit of 20 s) runs only on Windows. There the service control manager gives the shutdown signal (`U:bin/obscura/service/scm.rs`, `ServiceControl::Stop | ServiceControl::Shutdown`).

What occurs on `systemctl stop`:

| State | Who removes it |
|---|---|
| nftables tables | The kernel, when the netlink socket closes. The tables have the `owner` flag (`U:linux/netfilter.rs:9`). systemd closes its copy when the service stops (`FileDescriptorStorePreserve=restart` is the default, `systemd.service(5)`). |
| TUN device, its addresses, its route, the resolved link DNS | They go with the device when the process ends. |
| `ip rule` 14999 to 15001 | Nobody. They stay, but they point to an empty table. At the next start the enforcer removes them (`routing_dirty`, `U:linux/routes/traffic_capture_routes.rs:128-171`). |
| `src_valid_mark` sysctl | Nobody. The code says that this is safe (lines 357-363). |

Implication for Ombra Mac: do not copy this. launchd sends SIGTERM at unload and at shutdown (`launchd.plist(5)`, `ExitTimeOut`). A signal handler must feed the existing `shutdown` parameter. This is about 15 lines, and the Windows path shows the pattern.

### LS-4: After a crash, the Linux kill switch stays closed until the service is back.
Evidence:
- `UR:linux/common/obscura.service:4,9,16,19-22`: `Restart=always`, `RestartSec=1`, no start limit, `FileDescriptorStoreMax=8`, `RuntimeDirectoryPreserve=restart`.
- `U:linux/netfilter.rs:304-327`: "adopting stored nftables socket, leaving the table untouched". The rules live during the gap.
- `U:bin/obscura/service/mod.rs:111-131`: the file `restart-marker` in the runtime directory tells a restart from a fresh boot. `!is_restart` goes to `Manager::new` as `force_init_inactive` (lines 51-59).
- `U:client_state.rs:96-99`: a fresh boot sets `tunnel_active = false`. A restart keeps it, so the service connects again.
- `U:bin/obscura-gui/webview_cmd.rs`, `StartTunnel`: the GUI tries again up to 10 times, "Fail closed: ... starts survive unfortunately timed service restarts".

macOS, for comparison:
- pf rules are kernel state. `pfclose` only decrements a counter, and an enable token has no link to the life of the process (`XNU:bsd/net/pf_ioctl.c`, `generate_token`, `remove_token`, `pfclose`). `pfctl -E` proves the same: the command ends and pf stays on.
- The utun device goes away when its file descriptor closes (`XNU:bsd/net/if_utun.c`, `utun_ctl_disconnect`, `ifnet_detach`). Its routes go with it.

Implication for Ombra Mac: a pf kill switch stays closed after a crash without an fd store. This is good, and `fd_store.rs` is not necessary. The cost: if the daemon does not come back, the Mac has no network until a reboot or a manual flush. The daemon needs a recovery step at start, a restart by launchd, and an uninstall script that flushes the anchor.
VERIFY: load a test anchor, `kill -9` the loader, then run `sudo pfctl -a <anchor> -sr`.

### LS-5: launchd is slower than systemd by default, and it can throttle the daemon.
Evidence (`man launchd.plist` on this Mac):
- `ThrottleInterval`: jobs are "not spawned more than once every 10 seconds" by default. Linux uses 1 s.
- `ProcessType`: "If left unspecified, the system will apply light resource limits to the job, throttling its CPU usage and I/O bandwidth". `Interactive` has no limits.
- `KeepAlive` true restarts the job always.

Implication for Ombra Mac: set `KeepAlive`, `ThrottleInterval` 1 and `ProcessType` `Interactive`. Without the last key, a VPN data path can run with a CPU limit.
VERIFY: measure the throughput with and without `ProcessType`.

### LS-6: Upstream has two boot gaps. Ombra fixes one of them.
Evidence:
- Gap 1: after a boot the Linux tunnel is off (LS-4). The GUI connects after the login of the user, if auto-connect is on (`U:bin/obscura-gui/auto_connect.rs`). There is no kill switch before that.
- Gap 2: if the target is "connected" but there is no network, upstream only shows `NoInternet`. It does not call `set_os_network_config` (`U:tunnel_state.rs:365-379`). Traffic is not captured until the first connect try after the network comes.
- Ombra closes gap 2: `O:tunnel_state.rs:550-575` sets the dummy config without a network, "so apps do not send outside the tunnel when the network comes".
- The official Mac app has an on-demand rule (`UR:apple/client/TunnelProvider.swift:79`), so macOS starts the tunnel.

Implication for Ombra Mac: the daemon can keep `tunnel_active` over a reboot (`force_init_inactive = false`) and load pf before its first connect. Then it protects before the login. The time between the start of the network and the start of the daemon stays open.
VERIFY: reboot with the daemon installed and capture on `en0` from an external device.

---

## 2. IPC

### LS-7: The protocol is the same `ManagerCmd` JSON as in the mobile apps, one connection for each command.
Evidence: `U:linux/ipc.rs`, `U:linux/ui/ipc.rs`, `U:linux/mod.rs:192-217`.

| Step | Direction | Bytes |
|---|---|---|
| 1 | service to client | `u32` big-endian length, then `{"version":"...","denied":false}` (limit 4096) |
| 2 | client to service | `u32` big-endian length, then the `ManagerCmd` JSON (limit 1,000,000, `U:os/mod.rs:4`) |
| 3 | service to client | the JSON `{"Ok": ...}` or `{"Err":"code"}`, with no length. The end is EOF. |
| 4 | client | closes. The service waits for this EOF. |

- The client compares `version` with its own version and stops when they differ (`U:linux/ui/ipc.rs:39-47`).
- A command with no result gives `{"Ok":null}` (`ManagerCmdOk::Empty`, untagged).
- Windows has no header, and its response has a length (`U:windows/ipc.rs:87-137`).

Implication for Ombra Mac: keep the framing and the header. The version check finds an old daemon after an app update. This is a real case with Homebrew updates.

### LS-8: Long-polls are open connections. They need no other mechanism.
Evidence:
- `GetStatus{known_version}` waits until the version differs (`U:manager_cmd.rs:316-324`). `GetExitList{known_version}` does the same (`U:manager.rs`, `get_exit_list`). Ombra adds `GetRelayList` (`O:manager_cmd.rs`).
- `GetTrafficStats` answers at once, so the UI polls it.
- If the client closes, the service stops the connection task (`U:linux/ipc.rs:196-210`). The command task continues until the next status change, because `tokio::spawn` is not cancelled (`U:bin/obscura/service/mod.rs:75-78`). The leak is small.

Implication for Ombra Mac: the menu bar app needs one open `getStatus` connection, and `getTrafficStats` only while the popover is visible. Idle CPU use is then near zero.

### LS-9: Access is by a Unix group on Linux and by the package identity on Windows.
Evidence:
- `/run/obscura.sock`: `Group=obscura` and `UMask=0007` give mode 0660 `root:obscura`. The file mode is the access check.
- `/run/obscura-live-groups.sock`: mode 0666. The service reads the peer uid with `peer_cred()` and looks up the current groups (`U:linux/ipc.rs:150-169`, `230-279`). Its only purpose: a new group member does not need a new login (lines 22-23).
- `obscura add-operator <user>` runs `usermod -a -G obscura` with sudo (`U:bin/obscura/cli/add_operator.rs`). The GUI uses `pkexec` (`U:bin/obscura-gui/fix.rs`).
- Windows: the pipe permits LocalSystem, Administrators and the package family name of the GUI (`U:windows/ipc.rs:140-183`). It also has a read timeout of 5 s (line 20). Linux has no read timeout, so a silent client holds a task and a file descriptor.
- There is no check for each command. Each permitted user can send all 32 commands, also `SetApiUrl`, `TerminateProcess` and `CreateServiceDebugBundle`.
- `Status.account_id` has the full account number (`U:manager.rs`, `struct Status`).

macOS facts:
- `connect()` needs write permission on the socket file (`XNU:bsd/kern/uipc_usrreq.c:1345`, `KAUTH_VNODE_WRITE_DATA`).
- A new file gets the group of its directory, not the group of the process. In `/var/run` each root socket has the group `daemon` (local `ls -la /var/run`). So the `Group=` plus umask method of Linux does not work without a `chown`.
- `/var/run` has mode 0775 `root:daemon`. Use a directory of root only for the socket.
- tokio `peer_cred()` works on macOS: `getpeereid` and `LOCAL_PEEREPID` (`tokio-1.54.1/src/net/unix/ucred.rs`, `impl_macos`).
- The SDK also has `LOCAL_PEERTOKEN`, the audit token of the peer (`sys/un.h:93`).

Implication for Ombra Mac: use one socket, owned by the uid that installed the app, mode 0600, plus a `peer_cred()` check. No group and no second socket are necessary. Another program of the same user can still use the socket. Only a code signature check can stop that, and an ad-hoc signature is weak for this. Remove the commands that the app does not use (LS-10). Copy the 5 s read timeout from Windows.

### LS-10: A Swift client is small, and upstream already has the Swift types.
Evidence:
- `UR:apple/shared/NetworkExtensionIpc.swift` (150 lines) has `NeManagerCmd`, `TunnelArgs`, `ExitSelector`, `NeStatus` and `NeVpnStatus`. The official app sends the same JSON to its extension.
- Rust uses empty struct variants (`Ping {}`), so serde writes `{"ping":{}}`. The `Codable` code that Swift makes for enums has the same shape.
- Upstream has 32 commands. Ombra has 37 (counted in `manager_cmd.rs`). The new ones: `ApiUseReferralCode`, `GetRelayList`, `RefreshOsNetworkConfig`, `RefreshRelayList`, `SetWgKeyMaxAge`.
- The Mac app needs about 15: `getStatus`, `getTrafficStats`, `getExitList`, `refreshExitList`, `getRelayList`, `refreshRelayList`, `setTunnelArgs`, `login`, `logout`, `apiGetAccountInfo`, `setPinnedExits`, `setLocalNetworkAccess`, `setDnsContentBlock`, `setFeatureFlag`, `rotateWgKey`.

Implication for Ombra Mac: estimate 80 to 120 lines for the socket client (POSIX `connect`, `read`, `write` off the main actor) and 150 to 200 lines for the types. No XPC and no Swift package is necessary. Take the JSON fixtures from the Ombra contract test (`O:kotlin_contract_test.rs`) for the Swift tests.
VERIFY: decode a real `Status` JSON of the core with the Swift types. The upstream Swift type leaves out some fields.

### LS-11: The upstream service logs more than we want.
Evidence:
- A command that does not decode is logged in full (`U:manager_cmd.rs:264-273`). For `login` that includes the account number. Ombra logs only the error class and position (`O:manager_cmd.rs`, `redacted_json_error`).
- The UI client logs the full response when it does not parse (`U:linux/ui/ipc.rs:76-84`). Ombra logs the length.
- Linux keeps up to 24 log files of 10 MB (`U:logging.rs:43-49`). On macOS the function for log files returns an error (lines 72-75), so there are no files.
- `debug_bundle/` (1088 lines) collects logs, `ip rule`, `nft list ruleset`, pings and HTTP tests into a ZIP for support. The service makes a private directory, then gives the files to the peer uid (`U:debug_bundle/service.rs:47-101`).

Implication for Ombra Mac: use the Ombra versions. Do not build the debug bundle. Log to stderr or to the unified log, warnings only by default.

---

## 3. TUN device

### LS-12: The Linux service opens one persistent device with `tun-rs` and changes only its addresses.
Evidence: `U:linux/tun.rs`:
- `DeviceBuilder::new().name("obscuravpn").enable(false).build_async()`, then a dummy config, then `enabled(true)` (lines 26-54).
- `set_config` calls `set_mtu`, `add_address_v4(ip, 32)`, `add_address_v6(net, prefix)`, then removes the old addresses. New addresses go in before old ones go out (lines 107-164).
- `if_index()` gives the index for the routes.
- The MTU is 1280 (`TUNNEL_MTU`, `U:quicwg.rs:65`; the dummy config has the same value).

macOS facts of `tun-rs` 2.7.5:
- The device name must start with `utun` (`src/platform/macos/tuntap.rs`). The name "obscuravpn" gives an error. With no name the kernel selects a free unit.
- `associate_route` is true by default. The crate then adds its own host route for the address (`macos/device.rs`, `add_route`). Set it to false and control the routes in one place.
- The read uses `readv` and the write uses `writev`, to remove and add the 4-byte utun header (`src/platform/unix/tun.rs`). For utun the async type uses `AsyncFd` (kqueue).
- There is no multi-packet call for utun in the crate. `recv_multiple` and `send_multiple` are for Linux.
- On macOS the crate also brings `route_manager`, `getifaddrs`, `ipnet`, `byteorder` and `nix` 0.30.

Implication for Ombra Mac: `tun-rs` works, and it is already in `Cargo.lock`. Direct `libc` code (open utun, 4 ioctls, about 150 lines) removes 4 or 5 crates from a root process. That fits the goal "few dependencies". Decide after the utun research.

### LS-13: The Linux data loops are simple. The Ombra Android loops are better.
Evidence:

| Point | `U:linux/tun.rs` | `O:android/tunnel.rs` |
|---|---|---|
| Read | Wait until readable, then read up to 100 packets into one buffer (`U:os/packet_buffer.rs`), then one `tunnel.send(iterator)` | The same, plus a yield after a full batch (P24, lines 67-73) |
| Write | `try_send` in the receive task. A full device drops the packet without a log. | Own thread with a queue of 4096 packets (P10, P25, lines 123-131) |
| Batch write | One packet for each call of `packet_for_os` | `packets_for_os` gives a batch of up to 64 (P39) |
| New tunnel | Stops the reader task and starts a new one | `set_tunnel` changes the sender, the reader stays (lines 140-144) |
| Same config again | Applies everything again | Skips it (`O:android/os_impl.rs:43-57`) |

- `QuicWgConnPacketSender` holds a `Weak` reference to the connection. `send` does nothing when there is no tunnel, so packets are dropped (`U:quicwg.rs:244-256`). This is the fail-closed state during a connect.
- Upstream drops an outgoing packet whose source is not the tunnel address (`U:quicwg.rs:420-466`, `check_outbound_packet_source`). Ombra does not have this check (no match in `O:`).
- `O:bin/obscura/service/os/linux/tun.rs` in the Ombra tree does not use the Ombra improvements.

Implication for Ombra Mac: port `O:android/tunnel.rs` (235 lines). It needs only a `OwnedFd`, plus the 4-byte header. The thread priority helper is for Android only. The numbers in its comments come from a phone, so measure the queue length again on the Mac. Take the source check from upstream: it stops a packet with a LAN source address from going to the exit.
VERIFY: compare one thread and two threads with `scripts/lab.zsh` and a real utun.

### LS-14: Upstream applies the full OS config again on each connect try.
Evidence: `U:tunnel_state.rs:250-262` calls `set_os_network_config(dummy)` in each loop run, and a failing connect runs each second (`DEBOUNCE_PERIOD`). On Linux that means new nftables tables, a D-Bus DNS call and a DNS cache flush each time (`U:linux/mod.rs:119-162`). Ombra waits up to 29 s between tries (P9) and keeps the config of a broken tunnel (`O:tunnel_state.rs:216-222`, `280-292`).

Implication for Ombra Mac: compare the new config with the current one, and skip the parts that did not change. If not, each try writes pf and SystemConfiguration again, and other programs see a DNS change each time.

---

## 4. Traffic capture and leak protection

### LS-15: Linux uses policy routing. The default route stays as it is.
Evidence: `U:linux/routes/traffic_capture_routes.rs:1-26`:
- Rule 14999: the tunnel resolver goes to our table.
- Rule 15000: use the main table, but not its default route (`suppress_prefixlength 0`). LAN routes continue to work.
- Rule 15001: all traffic without our mark goes to our table, which has only `default dev obscuravpn`.
- A task listens to netlink and puts the rules back when another program removes them (lines 55-103).
- IPv4 and IPv6 have the same rules. If the kernel has no IPv6, the service uses IPv4 only (`U:linux/mod.rs:41-55`).

macOS has no policy routing, so this file has no direct port.

### LS-16: Windows uses `/1` routes. This is the pattern for macOS.
Evidence: `U:windows/iphelper.rs:14-31`: `0.0.0.0/1`, `128.0.0.0/1`, `::/1`, `8000::/1`, plus one host route for each resolver. The comment gives the reasons not to replace the default route: it is the source for the preferred interface, there is no correct value to restore, and network managers overwrite it.

macOS check, from the kernel source (`XNU:bsd/net/route.c`, `rt_lookup_common`):
- A socket with `IP_BOUND_IF` does a scoped lookup. If the best unscoped route is on another interface, the kernel ignores it.
- If no scoped route matches, the kernel takes the unscoped default route, but only when its interface is the bound interface ("use the non-scoped default route as long as the interface portion satisfies the scope").
- So a QUIC socket that is bound to `en0` goes around the `/1` routes, as long as the default route of `en0` is there.

For comparison, Mullvad replaces the default route on macOS and adds a scoped one (`M:talpid-routing/src/unix/macos/mod.rs:445-610`, a 789-line file with a timer that restores routes, line 676).

Implication for Ombra Mac: use the `/1` routes. They need less code, and a crash needs no route repair, because the routes go away with the utun device.
VERIFY: with the routes in place, `route -n get -ifscope en0 1.1.1.1` must show `en0`, and `route -n get 1.1.1.1` must show the utun device.

### LS-17: The outer sockets avoid the tunnel with `fwmark` on Linux, and with an interface binding on Apple.
Evidence:
- Linux: `socket.set_mark(FWMARK)` (`U:net.rs:34-38`) and `Some(FWMARK)` for the API client (`U:client_state.rs:162-163`).
- Apple: `bind_device_by_index_v4` (`U:net.rs:30-33`), and the interface name for the API client (`U:client_state.rs:154-155`). `hyper-util` binds IPv4 and IPv6 sockets by index.
- The relay socket is IPv4 only (`Domain::IPV4`, `U:net.rs:29`).
- Both lines are active for `target_os = "macos"` in the Ombra tree too (`O:net.rs:65-68`).
- The kernel permits the mark only with `CAP_NET_ADMIN`. So the nftables rule `meta mark ... accept` permits only trusted traffic. An interface binding needs no privilege, so it is not proof of identity.

Implication for Ombra Mac: routing for the outer sockets needs no new code. The firewall still needs another way to know our own packets (LS-18).

### LS-18: pf can identify the daemon by its effective group. This is the best twin for `fwmark`.
Evidence:
- `man pf.conf` on this Mac: `group <group>` matches "sockets owned by the specified group", for TCP and UDP only, with the effective ID at the time when the socket was made.
- `XNU:bsd/net/pf.c`, `pf_socket_lookup` and the rule test with `pf_match_gid`.
- `launchd.plist(5)`: `GroupName` sets the group of a system job.
- The `Os` trait does not give relay addresses to the OS layer (`U:os/os_trait.rs:8-24`). The relay race also contacts many relays. So a rule for each relay address, as Mullvad has, would need a change of the core.
- Mullvad uses the address plus `user root` (`M:talpid-core/src/firewall/macos.rs`, `get_allow_relay_rule`). A rule with only `user root` would permit all root processes. That is too wide.

Implication for Ombra Mac: run the daemon as root with a special group (for example `_ombra`) and write `pass out quick proto { tcp udp } all group _ombra keep state`. The group must have no members. If it has members, a member can start a process with this group and go around the kill switch. So do not use the same group for the IPC socket.
VERIFY: test the rule with a QUIC socket (not connected, bound to 0.0.0.0) and with a TCP socket.
VERIFY: check that a child process of the daemon does not keep the group when it is not necessary.

### LS-19: The Linux kill switch is a "drop all" policy with a short list of exceptions.
Evidence: `U:linux/netfilter.rs:11-142` (the full rule set as a comment), `624-792` (the code).

Outgoing (`kill-switch`, policy drop), in this sequence: loopback; our mark; into the TUN; forwarded replies from the TUN; related ICMP; **drop** the tunnel resolver outside the TUN; WireGuard devices; Tailscale; DHCPv4 and DHCPv6; neighbour discovery; **drop** ports 53 and 853 (not with system DNS); the local network, if it is on.

Incoming (`input`, policy drop): loopback; our mark; replies; DHCP; router and neighbour messages from link-local; WireGuard, Tailscale and local network, if they are on.

From the TUN (`tunnel-ingress`): only replies. Packets to the tunnel address from another interface are dropped. An `arp` table drops ARP requests for the tunnel address.

- All rules go to the kernel in one atomic batch.
- `LocalNetworkAccess`, `TailscaleBypass` and `WireGuardBypass` are all **on** by default (`U:config/persistence.rs:303-322`).
- The DNS drop comes before the local network rule. So a LAN resolver cannot get queries.

Implication for Ombra Mac: this list is the specification for the pf anchor. Leave out the forwarding, WireGuard and Tailscale rules (minimalism). pf `keep state` gives the "replies only" behaviour. Estimate 25 to 35 pf rules. pf has a transaction for a ruleset too (`DIOCXBEGIN`, `DIOCXCOMMIT`).
VERIFY: check that `pfctl -a <anchor> -f -` replaces the rules with no gap.
VERIFY: check that pf sees packets on the utun device in both directions, so that "replies only" works for traffic from the exit.

### LS-20: `traffic-enforcement.md`: what upstream promises on each platform.
Evidence: `UR:docs/traffic-enforcement.md`. Enforcement starts when the target state is "connected". It includes connecting and reconnecting.

| Concern | Linux | Windows | Apple (macOS and iOS) | Android |
|---|---|---|---|---|
| Method | nftables, almost independent of routing | Routing only: two `/1` routes per family | **Routing only**, unless the user turns on "strict leak prevention" (`includeAllNetworks`) | Routing only, unless "Always-on VPN" and "Block connections without VPN" are on |
| Traffic of a program that binds to an interface | denied | allowed | **allowed by default** | denied |
| Local network | allowed by default | allowed | allowed by default | allowed by default |
| Loopback, service traffic, DHCP, neighbour discovery | allowed | allowed | allowed | allowed |
| Forwarded flows (containers) | allowed | allowed | allowed | not applicable |
| WireGuard devices, Tailscale device | allowed by default | allowed | allowed by default | not applicable |
| Route attack with DHCP (TunnelVision, CVE-2024-3661) | dropped, except LAN destinations with LAN access on | a more specific route wins | only strict leak prevention stops it | the OS prefers the VPN routes |
| Packets that the exit sends without a request | only replies are accepted | no text | **no text** | no text |
| Packets from the LAN or the internet without a request | dropped, with exceptions | not handled; Windows Defender blocks inbound by default | **no text** | no text |
| Injection to the tunnel address from the LAN (CVE-2019-14899) | dropped | not a weak-host system | **no text**, but the document says that all systems except Windows are weak-host | no text |
| ARP question for the tunnel address | dropped | no text | **no text** | no text |

- An administrator on Linux can exempt flows with the mark `0x6f627363`.
- In the Apple code, `includeAllNetworks` is false until the user changes it (`UR:apple/client/TunnelProvider.swift:84`). `enforceRoutes` occurs only in the debug bundle (`UR:apple/client/DebugBundle.swift:473-481`), so the app does not set it.
- The app itself shows a reliability warning and a LAN warning for strict mode (`UR:obscura-ui/src/views/Settings.tsx:302-309`).

Implication for Ombra Mac: the Linux column is our target. The Apple column is what the standard Mac app gives by default.

### LS-21: DNS on Linux goes to the TUN link. The setting goes away with the device.
Evidence:
- systemd-resolved: `SetLinkDNS`, the routing domain `~.`, DNS-over-TLS off, cache flush (`U:linux/dns/systemd_resolved.rs:32-60`). Reset is `RevertLink`.
- NetworkManager is the second option (218 lines, with many comments about errors in its versions).
- Windows: a name resolution policy rule for "." with a fixed GUID. The service deletes a rule from an unclean stop **at start** (`U:windows/tun.rs:41-44`, `U:windows/nrpt.rs`).
- With `use_system_dns`, the DNS settings and the port 53 drops are not used.

macOS facts: SystemConfiguration has session keys. `SCDynamicStoreAddTemporaryValue`: "the key-value pair will be removed automatically when the session is closed". The option `kSCDynamicStoreUseSessionKeys` does the same for all keys of a session (`SCDynamicStore.h:163-198`, `280-293`, SDK 27.3). Mullvad does not use this. It changes the DNS key of each network service and keeps a backup (`M:talpid-dns/src/macos.rs`, 766 lines).

Implication for Ombra Mac: try session keys first. They give the Linux behaviour: DNS goes back by itself after a crash. If only the Mullvad method works, the daemon needs a backup on disk and a repair at start, as on Windows.
VERIFY: check that a session key `State:/Network/Service/<id>/DNS` with `SupplementalMatchDomains` "" takes all queries, and that it goes away after `kill -9`.

### LS-22: The preferred interface comes from the main default route.
Evidence: `U:linux/routes/preferred_interface.rs` (114 lines): the IPv4 default route of the main table with the lowest metric, sent through a `watch` channel. Our own table is not read, so the TUN is never selected. Windows leaves out its own adapter by LUID (`U:windows/active_adapter.rs:19`).

Limits:
- `NetworkInterface` is only name and index. A change from one Wi-Fi network to another on `en0` gives the same value, so there is no event. Then only the liveness check finds the change.
- Ombra has the field `network_handle: u64` and moves a live tunnel to a new socket when it changes (`O:net.rs:33-58`, `O:handover.rs`). The field binds a socket only on Android.
- `Manager::wake()` has one caller, the Apple FFI (`U:apple/ffi.rs:182`). The Linux service has no sleep or wake handling.
- On macOS, `State:/Network/Global/IPv4` can show a utun device as `PrimaryInterface` when a NetworkExtension VPN is active. This was the case on this Mac during the check.

Implication for Ombra Mac: write the watcher for SystemConfiguration or a route socket. Ignore each `utun` interface. Put a counter in `network_handle` that changes when the router or the network changes on the same interface. Then Ombra's fast move works for Wi-Fi changes. Add a power notification that calls `wake()`. If another VPN is active, stop with a clear error.
VERIFY: check that `PrimaryInterface` stays `en0` when our own utun has only `/1` routes.

### LS-23: The core finds the API without DNS during a block.
Evidence: `U:dns.rs:18-41` answers from a cache in the config. The cache has built-in addresses (`U:config/dns_cache.rs:21-26`). Upstream still starts a system lookup on each use. Ombra looks up only when an entry is older than 1 hour (P3, `O:dns.rs`).

Implication for Ombra Mac: no DNS exception in pf is necessary for the daemon. A system lookup goes through `mDNSResponder`, which does not have our group, so pf blocks it while the tunnel is down. The cached address is used.
VERIFY: connect with an expired cache and the kill switch on, and check the time to connect.

---

## 5. Key storage

### LS-24: Linux seals only the WireGuard key with the TPM. It falls back to plain text.
Evidence:

| Platform | Store | Fallback |
|---|---|---|
| Linux | TPM 2.0 through `/dev/tpmrm0`, bound to PCR 7 (Secure Boot state) (`U:wg_key_store/linux.rs:22`, `113-117`, `147-176`) | `WgKeyStore::Plaintext`: the key goes into `config.json` (`U:bin/obscura/service/mod.rs:37-43`) |
| Windows | TPM through the platform crypto provider, RSA-OAEP (`U:wg_key_store/windows.rs`, `mod.rs:75-78`) | `WgKeyStore::None`: only in memory, so there is a new key at each start (`service/mod.rs:44-48`) |
| Apple | Keychain item of the extension, `kSecAttrAccessibleAlwaysThisDeviceOnly` (`UR:apple/Packet Tunnel Provider/Keychain.swift`) | an error in the log |
| Others | `SealingKey::open()` gives an error (`U:wg_key_store/mod.rs:24-38`) | the caller decides |

- If one sealing fails later, the key stays in memory only (`U:config/persistence.rs`, `rotate_now_internal`).
- The **account number and the auth token are always plain text** in `config.json` (`U:config/persistence.rs:229-290`). The protection is the file mode: `NamedTempFile` makes files with mode 0600, and the state directory has 0750 `root:obscura`.
- Ombra can encrypt the whole `config.json` with a 256-bit key that the OS side gives (P13, `O:config/sealed.rs`, the `config_key` parameter of `Manager::new`).

Implication for Ombra Mac: a root-only file (0600 in a 0700 directory) is equal to the upstream Linux fallback. Better: put one random 256-bit key into the System keychain, give it to `config_key`, and use the `Keychain` variant with two closures for the WireGuard key. No change of the core is necessary.
VERIFY: check that a root LaunchDaemon with a self-signed identity can read its System keychain item without a dialog, also after an update of the binary.
VERIFY: check if a daemon can use the Secure Enclave without an entitlement.

---

## 6. Portability

### LS-25: The core builds the outer connection on macOS already. The OS layer is missing.
Evidence:
- `U:net.rs:30-33`, `69-70`, `U:wake_instant.rs:38-45` and `U:logging.rs:72-75` have macOS code.
- `U:bin/obscura/main.rs:220-224`: on macOS the `service` command prints "unsupported OS".
- The Ombra labs run the full data path on a Mac, on the loopback interface (`~/Documents/Github/android/Ombra/docs/research/lab-2026-12.md`, section 2: about 4.3 to 4.5 s of client CPU for each GB of upload).
- The field `OsNetworkConfig.local_network_access` exists only for Linux (`O:network_config.rs:135`). The pf rules need it. The `cfg` lines in `network_config.rs` and `tunnel_state.rs` must include `macos` (17 and 13 lines with `target_os = "linux"` in the Ombra tree, but not all of them need the change).

| Part | Linux, upstream (lines) | macOS | New Rust lines (estimate) |
|---|---|---|---|
| `os/os_trait.rs`, `os/packet_buffer.rs`, `manager*.rs`, `tunnel_state.rs`, config | shared | as it is | 0 |
| `service_lock.rs` | 31 | as it is, other path | 5 |
| `bin/obscura/service/mod.rs` | 131 | small change: macOS branch, SIGTERM, restart marker | 40 |
| `linux/mod.rs` (`Os` implementation) | 234 | twin | 180 to 220 |
| `ipc.rs` | 279 | twin, simpler (one socket, uid check) | 110 to 150 |
| `tun.rs` | 177 | twin, from `O:android/tunnel.rs` (235) plus utun setup | 200 to 300 |
| `netfilter.rs` | 1009 (142 are the comment, about 290 the rules, the rest is netlink code) | twin as pf rule text to `/sbin/pfctl -a ... -f -` | 150 to 220 |
| | | the same with `/dev/pf` ioctls | 500 or more (Mullvad: 1055 plus the `pfctl` crate) |
| `routes/traffic_capture_routes.rs` | 363 | twin: 4 routes plus DNS host routes, route socket, repair | 150 to 250 |
| `routes/preferred_interface.rs` | 114 | twin: SystemConfiguration or route socket | 100 to 150 |
| `dns/` | 341 | twin with session keys | 80 to 150 |
| `fd_store.rs` | 83 | not necessary (LS-4) | 0 |
| Recovery at start, wake notification | 0 | new | 60 to 100 |
| `wg_key_store/linux.rs` | 176 | `Keychain` variant with closures | 60 to 90 |
| `linux/debug_bundle.rs`, `linux/ui/`, the GTK GUI | about 2,470 (GUI: 2,263) | leave out | 0 |
| **Total** | 2,850 in `linux/` | | **about 1,150 to 1,700** |

- Only for Linux: `netfilter.rs`, `fd_store.rs`, `dns/*`, `routes/*`, `wg_key_store/linux.rs`, and the crates `rtnetlink`, `sd-notify`, `zbus`, `zbus_systemd`, `tss-esapi`, `ksni`, `tracing-journald`.
- Swift (estimate): 230 to 320 lines for the IPC client and the types (LS-10), without the UI.

Implication for Ombra Mac: the new privileged code is small enough to review line by line.

---

## 7. Ombra copy and upstream HEAD

### LS-26: The service code is almost the same in both trees.
Evidence (`diff` of each file):
- Moved: `bin/obscura/service/os/linux/*` went to `linux/*`, the GUI parts of `linux/*` went to `bin/obscura-gui/*`, and the client IPC went to `linux/ui/ipc.rs`.
- `netfilter.rs`: only imports and one `is_multiple_of`. `fd_store.rs`: the same. `service_lock.rs`: imports only.
- New at HEAD: support for a kernel without IPv6 (`Ipv6Support`). It is Linux only.
- New at HEAD for Windows: deletes old IPv6 addresses and turns off duplicate address detection.
- HEAD keeps the OS code in the library (`crate::linux`), not in the binary. This is cleaner.

### LS-27: The cores are different, and each has things that the other does not have.

| Only in the Ombra tree | Only at upstream HEAD |
|---|---|
| Speed work: P4, P7, P11, P24 to P28, P39, P52, quinn-proto patches Q1 to Q3 | Post-quantum key exchange with Mullvad exits (`U:mullvad_ephemeral_peer/`, 401 lines, `userspace_tcp.rs`, 253). It is a feature flag and off by default (`U:client_state.rs:399`, `unwrap_or(false)`). |
| Tunnel moves to a new network without a reconnect (P4 D1, `handover.rs`) | Source address check for outgoing packets (LS-13) |
| Capture without a network (LS-6), waits between tries (P9, P19, P31) | `obscuravpn-api` at `f7578b5` with new error kinds (`RelayUnavailable`, `IneligibleForFriendCodes`) |
| Encrypted config (P13), key age (P14), redacted logs, relay selection (P1, P2) | Ten more direct crates: `tonic`, `tonic-prost`, `prost`, `tower`, `http`, `hyper-util`, `ml-kem`, `pqcrypto-hqc`, `sha2`, `smoltcp`. At least `tonic`, `prost`, `ml-kem`, `pqcrypto-hqc` and `smoltcp` are not in the local cargo cache. |

Notes for macOS:
- Some Ombra speed code is only for Linux and Android: `recvmmsg` for Speed mode (`O:quicwg.rs:85`, `1622-1632`, a slower fallback for others).
- The Android binding (`android_setsocknetwork`) and the CLAT MTU hint are not used on macOS.
- The buffer sizes and the queue length come from measurements on one phone.

Implication for Ombra Mac: use the Ombra core as the base. It has the security and speed work that the owner already tested, and the service files can come from HEAD with only new import lines. Move two things from HEAD: the source address check (small) and, if the owner wants it, the post-quantum exchange (about 650 lines plus the ten crates).

### LS-28: Evidence for the question "will it be worse than the standard Obscura app?"
From this part of the code only:

| Point | Standard Mac app | Ombra Mac with this design |
|---|---|---|
| Servers, protocol, exits | the same relays and exits | the same core protocol, so no loss |
| Leak protection by default | routing only (LS-20) | better, if the pf anchor is on by default |
| Strict mode | the OS blocks (`includeAllNetworks`) | pf, about the same goal, but our own code |
| Unrequested packets from the exit or the LAN | no text in the upstream document | pf can drop them |
| Start at boot | on-demand rule of macOS | a LaunchDaemon; also before login |
| Crash | the on-demand rule should start the extension again (VERIFY); without strict mode, traffic can leave outside the tunnel in the gap (VERIFY) | pf stays closed, launchd starts the daemon again (LS-4) |
| Privilege | the extension runs as root too, but in the App Sandbox (`UR:apple/system-network-extension/entitlements.entitlements`, and `ps` on this Mac shows the user root) | **worse**: a root process that parses network data, with no sandbox unless we add one |
| Post-quantum option | yes, off by default | not in the Ombra core today |
| Integration (VPN icon, VPN settings, network service DNS) | yes | **worse**: none |
| Test coverage by other users | many users | **worse**: one user |

Short answer: the tunnel can be equal or faster, and the leak protection can be better. The risk is in the new root code for pf, routes and DNS. Upstream has no macOS version of it.
VERIFY: speed needs an A/B test on this Mac. No number in this document shows it.

---

## Open questions

1. Does a pf `group` rule match all packets of a quinn UDP socket on macOS 27 (LS-18)?
2. Do session keys in SystemConfiguration give a complete DNS override (LS-21)?
3. How does our anchor get evaluated? `/etc/pf.conf` calls only `com.apple/*`. The options are a runtime anchor call in the main ruleset, or a child of `com.apple/`. Can a macOS update or another program flush it?
4. How long is the time between network start and daemon start at boot (LS-6)?
5. If the user deletes the app with the kill switch on, who removes the pf rules?
6. What must occur if the official Obscura app or another VPN is active at the same time (LS-22)?
7. Can the daemon drop root after it opens utun, `/dev/pf` and the route socket, or can it use a sandbox profile? Upstream does not do this on Linux. The official Mac extension has the App Sandbox.
8. Must local network access be on by default, as upstream has it, or off?

## Recommendations

1. Keep the upstream shape: a root daemon, `ManagerCmd` JSON over a Unix socket, one connection for each command, and long-polls.
2. Base: the Ombra core. Add a `macos/` module in the library, with the HEAD layout.
3. Sequence at start: lock, pf anchor, socket, utun, DNS, routes. Sequence at a clean stop: routes, DNS, utun, pf last.
4. Handle SIGTERM with the existing `shutdown` parameter. At start, remove or adopt the state of an earlier run.
5. Fail closed: keep pf rules after a crash. Set `KeepAlive`, `ThrottleInterval` 1 and `ProcessType` `Interactive`.
6. Routes: `/1` routes plus a host route for each resolver. Do not replace the default route.
7. Firewall: use the Linux rule list as the specification. Permit our own traffic with a group that has no members.
8. IPC: one socket, mode 0600 for the uid that installed the app, a `peer_cred()` check, a read timeout, and only the commands that the app uses. Leave out `SetApiUrl`, `TerminateProcess` and the debug bundle.
9. Port the TUN loops from `O:android/tunnel.rs`. Skip a config that did not change.
10. Leave out: Tailscale and WireGuard exceptions, forwarding rules, the live-groups socket, the fd store, the debug bundle, log files.
