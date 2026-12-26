# The tunnel layer on macOS 27 without Network Extension (MT)

Summary:
1. A root daemon can do the tunnel side with `utun`, four `/1` routes, one SystemConfiguration service and `pf`. Estimate: 1100 to 1200 lines of Rust, no new crate.
2. Only `pf` stays after a crash. The kernel removes the `utun` device and its routes. `configd` removes our DNS keys. Thus a crash is fail closed, and there is almost nothing to restore.
3. Keep the outer socket off the tunnel with `IP_BOUND_IF`. Do not use a host route to the relay. Sockets of other apps that are bound to the interface **or to its address** use the same path, so `pf` is mandatory.
4. `pf` sees only the BSD IP stack. The kernel turns off user-space networking for **new** flows when it finds custom rules, but only if the anchor name is not on an Apple list. Put the rules in `com.apple/000.ombra`, never below `com.apple/250.ApplicationFirewall`. **Flows that are already open are not stopped by the kernel source that we read (MT-39). Expect a leak at "lock" until T4 proves the opposite.**
5. Weak points: Apple says that `pf` is not API, a short window at boot stays open, captive portals do not work while locked, and Mullvad saw macOS ignore `pf` rules after a system update. The daemon must test its own kill switch with a real packet, but that test sees only the BSD path.

Date of the check: 2026-12-23. macOS 27.3.1 (26C91), kernel `xnu-13432.61.2`. No root command was run. No network state was changed.

Review: a second engineer checked each finding. The result is in the line "Verified" or "VERIFY" of the finding. New findings of the review: MT-39 to MT-45. The review read the newer kernel tag `xnu-12377.121.6` and `configd-1405.120.5`, compiled small C programs against the 27.3 SDK, and ran `pfctl -n` and `RTM_GET` as a normal user.

Source keys:
- `M:` = `/private/tmp/ombra-mac-scratch/mullvadvpn-app/`
- `U:` = `/private/tmp/ombra-mac-scratch/obscuravpn-client/` (`5b695de`, v1.189)
- `O:` = `~/Documents/Github/android/Ombra/rust/obscura-core/src/`
- `SDK:` = `/Library/Developer/CommandLineTools/SDKs/MacOSX27.3.sdk/`
- `XNU:` = `github.com/apple-oss-distributions/xnu`, `main` at `f6217f891a`. This commit is `xnu-12377.1.9` from October 2025, thus an early macOS 26. **The newest public tag is `xnu-12377.121.6` (June 2026, macOS 26). No macOS 27 kernel source is public.** The review repeated the kernel checks on the newer tag. The conclusions stay the same, but some line numbers move by a few lines. Each `XNU:` finding is true for macOS 26 and likely for macOS 27.
- `CFGD:` = `github.com/apple-oss-distributions/configd`, `585b7f2fca` (macOS 26)

Labels: [checked] = read in source or measured here. [likely] = follows from source, not run on macOS 27. [unverified] = needs a test. Line counts of new code are estimates.

Related documents: `linux-service.md` (LS), `upstream-apple.md` (UA), `core-boundary.md` (CB), `macos-privilege.md` (MP).

---

## 1. utun

### MT-1 Seven system calls make a configured utun [checked: SDK, three implementations]
Evidence: `wireguard-go/tun/tun_darwin.go` (`CreateTUN`), `tun-rs-2.7.5/src/platform/macos/tuntap.rs`, `sing-tun/tun_darwin.go`. Numbers are from a C program built with the 27.3 SDK.

| Step | Call | Value |
|---|---|---|
| 1 | `socket(AF_SYSTEM, SOCK_DGRAM, SYSPROTO_CONTROL)` | 32, 2, 2. Works without root |
| 2 | `ioctl(CTLIOCGINFO)` with `ctl_info{0, "com.apple.net.utun_control"}` | `0xc0644e03`, 100 bytes |
| 3 | `connect(sockaddr_ctl{len 32, AF_SYSTEM, AF_SYS_CONTROL, id, unit})` | unit 0 = first free number, unit N+1 = `utunN` |
| 4 | `getsockopt(SYSPROTO_CONTROL, UTUN_OPT_IFNAME)` | option 2, gives the name |
| 5 | `ioctl(SIOCSIFMTU)` on an `AF_INET` datagram socket | `0x80206934` |
| 6 | `ioctl(SIOCAIFADDR)` for IPv4 | `0x8040691a`, `ifaliasreq` = 64 bytes |
| 7 | `ioctl(SIOCAIFADDR_IN6)` on an `AF_INET6` socket | `0x8080691a`, `in6_aliasreq` = 128 bytes |

- Step 3 needs root: the control has `CTL_FLAG_PRIVILEGED` (`XNU:bsd/net/if_utun.c`, `utun_register_control`).
- IPv4: destination address = own address, mask `/32`. IPv6: flags `IN6_IFF_NODAD` (0x20), both lifetimes `0xffffffff`.
- The device is up after `connect` (`IFF_UP`, then `IFF_RUNNING`, `utun_ctl_connect`). `SIOCSIFFLAGS` is not necessary.
- Set `FD_CLOEXEC` and `O_NONBLOCK` by hand.

Implication for Ombra Mac: about 170 lines of raw `libc`. Always use unit 0. Read the name, and never assume a number.
Verified: a C program with the 27.3 SDK gives the same numbers and sizes. Steps 1 and 2 worked as a normal user. Default MTU is 1500 and the socket buffers are 512 KiB (`XNU:if_utun.c`, `utun_register_control`).

### MT-2 Each packet has a 4-byte address family in network byte order [checked]
Evidence: `XNU:if_utun.c`, `utun_ctl_send` ("requires the first four bytes have the protocol family in network byte order") and `utun_output` (`htonl`). `AF_INET` = `00 00 00 02`, `AF_INET6` = `00 00 00 1e`.
Implication for Ombra Mac: use `iovec[2]` or 4 bytes of headroom. Do not move the payload. On write, take the family from the high 4 bits of the first IP byte.
Verified: `utun_ctl_send` and `utun_output` in the newer tag.

### MT-3 By default the kernel queues one packet. Reads can be batched [checked: source; unverified: speed]
Evidence:
- `utun_max_pending_packets = 1` at bind. `utun_start` stops the interface queue when the socket holds that number.
- `UTUN_OPT_MAX_PENDING_PACKETS` (16) changes the number, also after connect.
- `recvmsg_x` works on this socket: `soreceive_m_list` needs only a datagram socket. `sendmsg_x` works too: `ctl_usrreqs` has `pru_send_list`, but the kernel then calls the utun `send` function once for each packet.
- Both symbols are in the 27.3 `libsystem_kernel.tbd` (syscalls 480 and 481), without a public header. `kern.ipc.maxrecvmsgx` = 256 here.
- `sing-tun` reads utun with `recvmsg_x` and uses `sendmsg_x` only as an experiment. Its comment gives the trap: at `SO_RCVBUF` (512 KiB default) the kernel **drops** with `ENOBUFS`, but at the pending limit it only pauses.

Implication for Ombra Mac: set pending to 64 and read with `recvmsg_x`. 64 x 1284 bytes fit in 512 KiB, so there is no drop. More pending packets move the queue out of the interface scheduler and add delay. Write from one thread, in order.
VERIFY: CPU time and Mbit/s for pending 1, 64 and 256.
Traps found in the review:
- `recvmsg_x` accepts only `MSG_DONTWAIT` and `MSG_NBIO`. Other flags give `EINVAL`. `SO_DONTTRUNC` selects a different code path, so do not set it.
- `struct msghdr_x` is private (`XNU:bsd/sys/socket_private.h`). Define it by hand and test its size.
- Keep `SO_RCVLOWAT` at 1. `utun_start` ignores the pending limit while the queue is below this mark.

Verified: `utun_start`, `UTUN_OPT_MAX_PENDING_PACKETS`, `soreceive_m_list`, `ctl_send_list` (it calls `send` for each packet) in source, and the comment in `sing-tun`.

### MT-4 kqueue works. Writes do not wait [likely]
Evidence: `wireguard-go` puts the socket in the Go poller. `M:talpid-tunnel` uses `tun::AsyncDevice`. `ctl_send` gives the packet to the input queue of the interface (`ifnet_input`) in the same call and does not queue in the send buffer. If that queue is full, the kernel drops the packet and `write` still reports success.
Implication for Ombra Mac: tokio `AsyncFd` for read, a direct call for write.
Verified: source (`ctl_send`, `utun_pkt_input`). A kqueue run needs a utun, thus root. VERIFY (owner, with T11): the drop counter of the interface (`netstat -I utunN -d`) stays 0 at full download speed.

### MT-5 The device and its routes go away when the process ends [checked: source]
Evidence: closing the descriptor calls `utun_ctl_disconnect` ("make sure that the interface really goes away when the socket is closed"), which removes the addresses, detaches IPv4 and IPv6 and calls `ifnet_detach`. The protocol detach calls `if_rtproto_del`, which deletes each route of the interface (`dlil_subr.c:517`, `if.c`, `if_rtdel`).
Implication for Ombra Mac: no route cleanup after a crash. Keep one utun from "lock" to "unlock", also during a reconnect.
Verified: `utun_ctl_disconnect`, `dlil_detach_protocol` and `if_rtdel` in the newer tag. The run itself is T5.

### MT-6 MTU 1280 is correct for the QUIC transport. The UDP transport can use 1280 to 1420 [checked: core]
Evidence: `U:rustlib/src/quicwg.rs:65` has `TUNNEL_MTU = 1280`. Each inner packet must fit in one QUIC datagram. The WireGuard-over-UDP transport of the Ombra core uses 1280 by default and permits 1420 (`O:udp_tunnel.rs:27-31`). The kernel sets no useful limit for a control-socket utun (`utun_ioctl` accepts the value).
Implication for Ombra Mac: use the MTU from `OsNetworkConfig`.
Verified: both constants. The first version of this finding said that a larger MTU has no use. That is correct only for QUIC.

### MT-7 The fast channel path of Network Extension is not a safe option for us [checked: live and header]
Evidence: the utun of the official app shows `TSO4,TSO6,CHANNEL_IO`. `SDK:net/if_utun.h` has `UTUN_OPT_ENABLE_CHANNEL` and `UTUN_OPT_ENABLE_NETIF`, but the channel API has no public header.
Implication for Ombra Mac: use the control socket. This is one system-call batch and one copy more than the best possible path. We also lose `TSO4` and `TSO6`: the TCP stack of each app must then make packets of 1280 bytes, not large segments. This is a real CPU cost that the official app does not have.
Verified: live `ifconfig -v` shows `TSO4,TSO6,CHANNEL_IO,PARTIAL_CSUM` on the official utun and no options on the control-socket utuns of the system. VERIFY (owner, T11): CPU time for each Gbit against the official app.

---

## 2. Routes

### MT-8 Use four half routes on utun. Do not write the default route ourselves, but expect configd to change it [checked: design facts; unverified: run]
Evidence:
- `wg-quick` for macOS adds `0.0.0.0/1`, `128.0.0.0/1`, `::/1`, `8000::/1` (`darwin.bash`, `add_route`).
- Mullvad replaces the default route (`M:talpid-routing/src/unix/macos/mod.rs:504-547`). It then needs code to put it back: "FIXME: Hack. Restoring the default routes during cleanup sometimes fails" (`:676-695`).
- `configd` owns the default route and writes it again after each network change.

Implication for Ombra Mac: `/1` wins by prefix length over each default route. There is nothing to restore (MT-5).
Correction: the default route does not stay the same. When our service becomes primary (MT-13), `configd` puts the IPv4 `default` on utun and marks the default route of `en0` as scoped. This is live here with the official app: `default ... utun5` and `default ... I ... en0`. After a crash `configd` must put the normal default route back. The `/1` routes are then a second layer. They protect the time in which our service is not primary.
Verified: `darwin.bash`, `mod.rs:504-547` and the "FIXME: Hack" comment. The routing table was read live.

### MT-9 IPv6 needs our own routes. configd does not make them [checked: source and live]
Evidence:
- `CFGD:Plugins/IPMonitor/ip_plugin.c`: the IPv6 default route has `kRouteFlagsKernelManaged`, and `IPv6RouteApply` then returns without a write.
- Live, with the official app connected on a network without IPv6: `route -n get -inet6 2001:db8::1` says "not in table", but the provider asks for `NEIPv6Route.default()`. UA-5 has the same result.

Implication for Ombra Mac: always add `::/1` and `8000::/1` with `PF_ROUTE`. This can give IPv6 through the tunnel where the official app does not.
VERIFY: `curl -6` in the tunnel, on a network with and without IPv6.
Verified: `IPv6RouteApply` returns `EROUTENOTAPPLIED` for a kernel-managed route, and `RTM_GET` for `2001:db8::1` gives `ESRCH` here. Note: four system utuns of Apple have scoped IPv6 default routes. They do not catch unscoped traffic.

### MT-10 The route message is one 92-byte header and four addresses [checked]
Evidence: `IPv6RouteApply` in configd is the best model. `SDK:net/route.h`, sizes from a C program.
- Socket: `socket(PF_ROUTE, SOCK_RAW, 0)`. `write` gives the error at once, so no reply parser is necessary for add and delete.
- Header: `RTM_VERSION` 5, `RTM_ADD` 1 or `RTM_DELETE` 2, flags `RTF_UP | RTF_STATIC | RTF_CLONING`, addresses `RTA_DST | RTA_GATEWAY | RTA_NETMASK | RTA_IFP`.
- Order: destination, gateway as `sockaddr_dl{len 20, AF_LINK, index}`, netmask, interface as `sockaddr_dl`.
- Total: 164 bytes (IPv4), 188 bytes (IPv6). `EEXIST` = already there.
- `RTM_GET` works without root. Tested here for `192.0.2.1`: unscoped gives the tunnel, scoped to `en0` gives `en0`.

Implication for Ombra Mac: about 120 lines. After each network change and each wake, check with `RTM_GET` that `192.0.2.1` and `2001:db8::1` use our utun. If not, add the routes again. Mullvad had this bug after hibernation (changelog: "Ensure that the default tunnel route is added back").
Verified: a program wrote `RTM_GET` as a normal user. `192.0.2.1` gives the tunnel, and with `RTF_IFSCOPE` and index `en0` it gives `en0`. 92 + 16 + 20 + 16 + 20 = 164 bytes and 92 + 28 + 20 + 28 + 20 = 188 bytes. `RTM_ADD` needs root (owner, T1).

### MT-11 `IP_BOUND_IF` is better than a host route to the relay [checked]
Evidence:
- The kernel makes a scoped lookup for a bound socket. If there is no scoped route, it uses the unscoped default route when its interface is the bound one (`XNU:bsd/net/route.c`, `rt_lookup_common`, last block). Thus it works with and without a scoped default route.
- Tested here: `RTM_GET` scoped to `en0` finds the gateway while the default route is on the tunnel. `IP_BOUND_IF` can change on an open socket. A bad index gives `ENXIO`.
- The core already binds each outer socket (`O:net.rs`, `new_socket`; CB-16). The API client binds by name (`O:client_state.rs`, `make_unauthenticated_api_client`).
- Mullvad uses a relay route through the physical gateway, and must write it again for each gateway change (`mod.rs:551-589`). The only binding in its tunnel crates is for ping sockets.

| | `IP_BOUND_IF` | Host route |
|---|---|---|
| Wi-Fi A to Wi-Fi B, same `en0` | works, socket stays | new gateway, new route |
| Wi-Fi to Ethernet | new index on the socket, or rebind | new route |
| Other programs to the relay address | go into the tunnel | go outside the tunnel (TunnelCrack "ServerIP") |
| Cleanup | none | necessary |

Implication for Ombra Mac: no host route. A web page cannot make the browser contact the relay outside the tunnel.
Verified: `rt_lookup_common`. A program changed `IP_BOUND_IF` on a connected UDP socket, removed it, and got `ENXIO` for a bad index.
Caveat: with no known interface the core makes an **unbound** socket (`O:net.rs`, `new_socket`; `network_interface` is an `Option`). See MT-41.

### MT-12 Scoped sockets go around the tunnel routes. This makes pf mandatory [checked]
Evidence: the same rule (MT-11) is true for each program. `setsockopt(IP_BOUND_IF)` needs no root (tested here). Mullvad: "apps are not required to respect the routing table" (`docs/known-issues.md`). Upstream says that bound traffic is "default-allowed" on Apple (`U:docs/traffic-enforcement.md`). DHCP option 121 routes (TunnelVision) are more specific than `/1`. A normal `bind()` to the LAN address is also sufficient: `ip_output` then selects the interface that has the source address (`in_selectsrcif`). Thus each TCP connection that was open before the lock also stays on `en0`.
Implication for Ombra Mac: routes are for function, `pf` is for security.
Verified: `in_selectsrcif` in source, `IP_BOUND_IF` as a normal user, `U:docs/traffic-enforcement.md` and the Mullvad document.

---

## 3. DNS

### MT-13 Publish one service with session keys [checked: API; unverified: result]
Evidence:
- The official app has these keys, read live with `scutil`: `State:/Network/Service/<id>/IPv4` {Addresses, InterfaceName, Router}, `/IPv6`, `/DNS` {ServerAddresses, SupplementalMatchDomains [""], ConfirmedServiceID, InterfaceName}, and `/<id>` {PrimaryRank: First}. The result: `utun` is the primary interface, resolver 1 is supplemental for all names (order 102000), resolver 2 is the default (200000). The Wi-Fi resolver is only scoped.
- `OverridePrimary` is public (`SDK:SCSchemaDefinitions.h`, `kSCPropNetOverridePrimary`). configd reads it in the IPv4 and IPv6 dictionaries (`get_override_primary`).
- A service without `Router` cannot become primary ("no default route means it's ineligible").
- `kSCDynamicStoreUseSessionKeys` is public. Keys of such a session go away when the session closes (`SCDynamicStore.h`, `CFGD:configd.tproj/_configset.c`). Opening such a session and making the dictionary from XML text worked here as a normal user, without a write.
- configd binds DNS queries to the interface only if `ConfirmedServiceID` equals the service ID (`get_dns_changes`, `merge_dns_servers`). This key name is private.

Implication for Ombra Mac: one session, three keys, own fixed UUID:
- `IPv4`: Addresses, InterfaceName, Router = own address, OverridePrimary = 1.
- `IPv6`: Addresses, PrefixLength, InterfaceName, Router = own address, OverridePrimary = 1. Without it, macOS asks only for A records.
- `DNS`: ServerAddresses, SupplementalMatchDomains `[""]`, ConfirmedServiceID.

Never change the keys of another service. Then there is no backup and no restore.
RISK: `vpnc-script` also publishes such a service, and added `networksetup` in 2022 "to fix dns setup on newer versions of MacOS". The reason is not written.
VERIFY: `scutil --dns` must show our server in resolvers 1 and 2. If it does not, use MT-14 as plan B.
Corrections and details:
- `IPv4` must **not** have `SubnetMasks` = `255.255.255.255`. With that mask `configd` makes a gateway route to our own address (`IPv4RouteListCreateWithDictionary`). Without a mask it makes a direct interface route.
- This service also makes utun the primary interface, moves the default route (MT-8), and adds the multicast and broadcast routes on utun.
- `vpnc-script` uses the same `IPv4` key and `OverridePrimary`, but no `ConfirmedServiceID`, no match domain `""` and no `IPv6` key. So its problem does not prove that our set fails.
- Session keys also go away when `configd` restarts. See MT-43.

Verified: `get_override_primary`, `merge_dns_servers`, `get_dns_changes`, `_configclose.c` (removes the session keys), `hasRootAccess` (a write needs effective UID 0) in source. Live resolver list: order 102000 and 200000, both with the index of utun. The result with our own keys needs root (owner, T6).

### MT-14 Mullvad rewrites the DNS of every service and runs a local resolver [checked]
Evidence:
- "Since we can't configure DNS on the tunnel interface, we have to configure all interfaces" (`M:talpid-dns/src/macos.rs`, `DnsMonitor::set`). It keeps a backup, watches `State:` and `Setup:` and writes again after each change (766 lines).
- Reason 1 for the resolver: "force queries to be sent on the tunnel interface", and control of AAAA answers (pull request 6890). The code says that queries were "forced out on the primary interface (in some cases)" (`resolver.rs:4-6`).
- Reason 2: in the blocked state it answers `captive.apple.com` and `netcts.cdn-apple.com` with a false address. macOS publishes the default route only after its captive check ends or times out (`docs/allow-macos-network-check.md`).
- Cost: 1069 lines, `hickory`, a random `127.x.y.z:53` alias on `lo0`, and bugs (file descriptor limit, removed alias).

Implication for Ombra Mac: reason 1 goes away if configd binds the queries to utun (MT-13). Reason 2 is weaker, because our sockets need only a scoped route (MT-11), and `configd` publishes a scoped default route also for a service of rank `Never` or `Scoped` (`ip_plugin.c`, `kRouteFlagsIsScoped`). That the captive check uses one of these two ranks is likely, but not checked. Do not write a resolver for version 1.
VERIFY: join a new Wi-Fi while locked. Measure the time to the first relay handshake. If it is more than about 5 s, add a small resolver (about 150 lines) for the two names.
Verified: `resolver.rs:1-6`, line counts 766 and 1069, the alias code on `lo0`, and `docs/allow-macos-network-check.md`.

### MT-15 DNS leaks through scoped resolvers are closed by pf, not by DNS settings [checked: live]
Evidence: `scutil --dns` keeps a scoped resolver with the DHCP servers on `en0` while the VPN is on. A lookup that is bound to `en0` uses it. `mDNSResponder` runs as `_mdnsresponder`, so a rule for our group does not permit it.
Implication for Ombra Mac: the default deny blocks it. With LAN access on, block ports 53 and 853 outside utun **before** the LAN rules, but **after** the rule for the daemon, because a relay can use port 53 (`U:rustlib/src/relay_selection.rs`, `PORT_53_RTT_PENALTY`).
Not confirmed: the reaction of `mDNSResponder`, because its macOS part is not in the public repository. VERIFY that the cache is empty after "lock". If not, send `SIGHUP`.
Verified: live `scutil --dns` has a scoped resolver with two LAN servers while the VPN is on. `mDNSResponder` runs as `_mdnsresponder`. `mDNSResponderHelper` and `apsd` run as root, which is one more reason against `user root`.

### MT-16 A VPN cannot control encrypted DNS in apps [likely]
DoH in a browser and a DNS profile use HTTPS or QUIC to their own servers. New connections go through the tunnel and do not leak to the LAN, but the block lists of Obscura do not see them. Write this in the README.
Correction for iCloud Private Relay: do not say that it "goes through the tunnel". The kernel gives its clients a flag when `pf` is on and has custom rules (`NECP_CLIENT_RESULT_FLAG_PF_RULES_PRESENT`, from `NET_FILTER_EVENT_PF_PRIVATE_PROXY`). So Apple treats this case as special. One public pf kill switch says "iCloud Private Relay can bypass the filter: turn it off" ([README](https://github.com/lesha19/KillSwitch)), without a cause. The cause can be MT-39.
Verified: the flag in `necp.c` and `pf_ioctl.c`. VERIFY (owner, T4): the same test with Private Relay on. Until then, tell the user to turn Private Relay off.

### MT-17 The core does not need DNS to connect [checked]
Evidence: the core has a cached API address (`U:rustlib/src/constants.rs`, `DEFAULT_API_IP_SEED`) and starts a system lookup in parallel (`dns.rs`). The lookup goes to `mDNSResponder` and is blocked while locked.
Limit: only the main API host has a built-in address. The backup host (`DEFAULT_API_BACKUP_DOMAIN`) has none, so while locked it can wait up to 60 s for a lookup that `pf` blocks (`dns.rs`, `TIMEOUT`). If the cached address of the main host stops to work, a locked client cannot find the API.
Implication for Ombra Mac: no DNS exception in `pf`. Add an address of the backup host to `DNS_CACHE_SEED`, or show the reason and let the user disconnect.
Verified: `constants.rs:8-11` and `dns.rs` upstream, `client_state.rs:154-177` in the Ombra core.

---

## 4. Kill switch

### MT-18 pf does not see user-space networking. The anchor name decides if the kernel turns it off [checked: source and sysctl]
Evidence:
- A search of `bsd/` finds calls of `pf_af_hook` only in `ip_input.c`, `ip_output.c`, `ip6_input.c`, `ip6_output.c`, `ip6_forward.c` and `if_bridge.c`. The directory `bsd/skywalk` and the file `bpf.c` have none.
- `pf_check_compatible_rules` (`XNU:bsd/net/pf.c:11163`) looks for custom anchors. These names do **not** count as custom: `com.apple`, and each path that starts with `com.apple.internet-sharing`, `com.apple/250.ApplicationFirewall` or `com.apple/200.AirDrop` (`:354`).
- With a custom anchor, `dlil_filter_event` sets `if_enable_fsw_transport_netagent = 0` (`dlil.c:1318`). Apps then use BSD sockets, which `pf` sees.
- `sysctl net.filter_state` shows the result without root. Here now: empty, `net.link.generic.system.enable_netagent` = 1, `net.necp.nexus_flow_count` = 17. A public report on macOS 15 shows `net.filter_state: pf` and `enable_netagent: 0` with custom rules ([issue 125](https://github.com/retropineaple/ForbiddenItlwm/issues/125)).

Implication for Ombra Mac: an anchor below `com.apple/250.ApplicationFirewall` would load without an error and leave user-space flows open. The name `com.apple/000.ombra` counts as custom. After each load, read the two sysctls. The kernel changes `enable_netagent` later, on a work queue (`net_filter_event_enqueue`), so read again for up to 1 s. If `pf` is not in `net.filter_state` or `enable_netagent` is not 0, report "not protected".
Cost: all apps lose user-space networking while locked. The official app does not have this cost.
Correction: the first version said that the source does not show what happens to open flows. It does. The kernel does not stop them (MT-39). T4 is the most important leak test.
Verified: `pf_check_compatible_anchor`, `dlil_filter_event` and `pf_process_compatibilities` in the newer tag. The prefix test uses the full path, so `com.apple/000.ombra` counts as custom also when `pf` is off. Sysctls read live. The public report (macOS 15.8.1) has both values.

### MT-19 Use the anchor `com.apple/000.ombra`, not a new anchor call [checked: source and pf.conf; unverified: run]
Evidence:
- `/etc/pf.conf` on this Mac is the default. It has `scrub-anchor "com.apple/*"` and `anchor "com.apple/*"`. A wildcard evaluates each child anchor in name order (`pf_step_into_anchor`, `pf_anchor_compare`). `quick` in an anchor ends the full evaluation (`pf.c:5361`).
- Mullvad inserts `anchor "mullvad"` in the main ruleset at runtime (`M:firewall/macos.rs:974-984`, `DIOCINSERTRULE`). IVPN writes the full main ruleset again (`pfctl -sr` plus one line).
- `pfctl -f /etc/pf.conf` replaces the main ruleset and so deletes an inserted call. `com.apple.pfctl.plist` does this **at each boot** (`RunAtLoad`). A daemon that starts first would lose its kill switch without an error.
- A child of `com.apple/*` survives this reload, because the default file loads only the ruleset `com.apple`.

Implication for Ombra Mac: load with `/sbin/pfctl -o none -a com.apple/000.ombra -f -`. The name `000` puts it before the Apple anchors. We use the name space of Apple. This is not clean, but it is the most robust option.
VERIFY: T2 and T3.
More evidence:
- A public signed product uses the anchor `com.apple/killswitch` in this way ([lesha19/KillSwitch](https://github.com/lesha19/KillSwitch)). So the method works on some current macOS.
- `DIOCINSERTRULE` puts a new anchor call after all rules of the same or a lower priority number. An anchor of Mullvad or Internet Sharing thus normally comes after `com.apple/*`, and our `quick` rules win.
- An own line in `/etc/pf.conf` before `anchor "com.apple/*"` still wins over us. The same is true if the user removed that anchor line. At "lock", check with `pfctl -s rules` that the first filter rule of the main ruleset is `anchor "com.apple/*"`. If it is not, report "not protected".

Verified: `pf_step_into_anchor`, `pf_anchor_compare`, `pf_commit_rules` (it replaces only the ruleset with the given path), `/etc/pf.conf`, `/etc/pf.anchors/com.apple` and `com.apple.pfctl.plist` on this Mac. The run needs root (owner, T1 and T2).

### MT-20 Use the pfctl binary, not the /dev/pf ioctls [checked]
Evidence:
- `pfvar.h` is not in the SDK. Mullvad has 1882 generated lines for it in `pfctl-rs`, and an ABI change broke it (changelog: "Fix issue with getting PF status due to an ABI change on macOS 12 Beta 9").
- `pfctl -f` loads one ruleset in a transaction (`DIOCXBEGIN`, `DIOCXCOMMIT`).
- `pfctl -n` checks rules **without root**. Exit code 0 for good rules, 1 for bad rules. Time for the parser here: 3 ms.
- `-o none` is necessary. The default optimizer changed the order of my rules in a test.

Implication for Ombra Mac: rule text is easy to read, to review and to test. Use the absolute path, an empty environment and stdin. Accept only typed values (interface name, IP address) in the text.
Verified: `pfctl -o none -nf` as a normal user: exit 0 for the rules of MT-22, exit 1 for bad text, about 4 ms. `pfctl` always writes a warning about `-f` to stderr, so use only the exit code. The default optimizer moved the DHCP rules here too. The parser resolves host names, so the text must have numbers only. `pfctl-rs/src/ffi/pfvar.rs` has 1882 lines.

### MT-21 Permit the daemon by its group, not by address or user [checked: source and syntax; unverified: run]
Evidence:
- Mullvad permits `user root` plus the relay address (`macos.rs:594-610`). `apsd` also runs as root here, so `user root` alone is too wide.
- The core contacts many relays and ports at the same time and gives no addresses to the OS layer (LS-18, CB-19).
- `pf` reads the effective group from the credentials of the socket (`pf_socket_lookup`, `in_pcblookup_hash_exists`).

Implication for Ombra Mac: the daemon calls `setgid(28514)` as one of its first steps. The number needs no entry in the directory, so nobody can be a member. The number is free on this Mac. Child processes (`pfctl`) must not make network sockets. The daemon must never set `SO_REUSEPORT`: `pf` finds the owner only by address and port, without the interface, and another user can share a wildcard port only if both sockets have this option (`in_pcbbind`). The core does not set it today. Test this.
Note: macOS 27 has a new counter, `net.pf.socket_lookup_contended` (0 here). It is not in the public source. If a lookup can fail, a rule with `no state` could drop single packets. Use `keep state`, then only the first packet of a flow needs the lookup.
Verified: `pf_socket_lookup` uses the credentials that the socket got when it was made. So `setgid` must come before the first socket. A normal user cannot take the group (`setgid` gives `EPERM` here). `net.pf.socket_lookup_contended` is not in the newest public tag. The run needs root (owner, T1).

### MT-22 The rule set (24 loaded rules) [checked: syntax, `pfctl -o none -nf`, exit 0]
`utun9`, the tunnel addresses and the group number are examples.

```
scrub all fragment reassemble
pass quick on lo0 all no state
block drop in quick on ! utun9 inet from any to 10.75.76.77
block drop in quick on ! utun9 inet6 from any to fc00:bbbb:bbbb:bb01::c:4c4d
block return out quick on utun9 group 28514 label "ombra-loop"
pass out quick on utun9 all keep state (if-bound)
block drop in quick on utun9 all label "ombra-tun-in"
pass out quick inet proto { udp tcp } from any to ! 192.0.2.0/24 group 28514 keep state (if-bound, udp.multiple 900)
pass out quick inet proto udp from any port 68 to any port 67 no state
pass in quick inet proto udp from any port 67 to any port 68 no state
pass out quick inet6 proto udp from fe80::/10 port 546 to { ff02::1:2 ff05::1:3 } port 547 no state
pass in quick inet6 proto udp from fe80::/10 port 547 to fe80::/10 port 546 no state
pass out quick inet6 proto icmp6 from any to ff02::2 icmp6-type routersol no state
pass out quick inet6 proto icmp6 from any to { ff02::1:ff00:0/104 fe80::/10 } icmp6-type neighbrsol no state
pass out quick inet6 proto icmp6 from any to fe80::/10 icmp6-type neighbradv no state
pass in quick inet6 proto icmp6 from fe80::/10 to any icmp6-type { routeradv neighbrsol redir } no state
pass in quick inet6 proto icmp6 all icmp6-type neighbradv no state
block return out quick all label "ombra-out"
block drop in quick all label "ombra-in"
```

Before the tunnel exists, omit the five utun rules (lines 3 to 7). With LAN access on, add these lines before `block return out` (checked, exit 0):

```
block return out quick on ! utun9 proto { udp tcp } from any to any port { 53 853 }
pass out quick inet from any to { 10.0.0.0/8 172.16.0.0/12 192.168.0.0/16 169.254.0.0/16 224.0.0.0/24 239.0.0.0/8 255.255.255.255 } keep state (if-bound)
pass in quick inet from { 10.0.0.0/8 172.16.0.0/12 192.168.0.0/16 169.254.0.0/16 } to any keep state (if-bound)
pass out quick inet6 from any to { fe80::/10 fc00::/7 ff01::/16 ff02::/16 ff03::/16 ff04::/16 ff05::/16 } keep state (if-bound)
pass in quick inet6 from { fe80::/10 fc00::/7 } to any keep state (if-bound)
```

Why:
- `ombra-loop` (new in the review): a socket of the daemon must never enter its own tunnel (MT-41).
- `udp.multiple 900` (new in the review): see MT-42.
- `if-bound`: the default state is "floating" and matches on each interface. A tunnel flow could then leave on `en0` after the tunnel stops.
- Outgoing state on utun, then block incoming: the exit cannot start a flow. This is the upstream Linux rule (LS-19). Mullvad on macOS permits both directions.
- Lines 3 and 4: no packet from the LAN to the tunnel address (CVE-2019-14899). For IPv4 the kernel also does this for utun (`net.inet.ip.check_interface` = 1).
- `block return out`: a blocked TCP connection gets a reset, so an app that was connected before the lock tries again and then uses the tunnel.
- The IPv6 rules keep the link alive. The relay is IPv4 only (CB-17), but on an IPv6-only network the kernel translates after `pf` (`dlil_output.c`, `dlil_clat46`), and then the link needs neighbour discovery.
- The rule for the group excludes `192.0.2.0/24` for the self-test (MT-24).
- The accepted IPv6 `redir` messages can only make routes that `pf` then blocks. You can remove `redir`.
- LAN ranges are private ranges only. A hostile network that gives public addresses as "local" (TunnelCrack "LocalNet") stays blocked.
- The state table holds 10000 entries (`PFSTATE_HIWAT`). Many peer-to-peer flows can fill it. Then new flows fail, but nothing leaks.
Verified: exit 0 for all rules, with the two changes. `pfctl` adds `flags S/SA` to each `keep state` rule for TCP. `ip_input.c` drops packets for a utun address on another interface (`IP_CHECKINTERFACE_HYBRID_ES`), only for IPv4 and only while forwarding is off (off here). CLAT46 is in `dlil_output.c`, after `pf`. The effect of the rules needs root (owner, T1 to T9).

### MT-23 Enable pf with a token, and never disable it with `-d` [checked]
Evidence:
- `/etc/pf.conf` asks each component to use `-E` and `-X`. A token has no link to the life of the process (`generate_token`, `DIOCSTARTREF`).
- `DIOCSTOP` (`pfctl -d`) stops `pf` and deletes **all** tokens. Mullvad does this at reset if `pf` was off before (`macos.rs:966-972`).
- A rule change does not remove old states. Mullvad flushes them after each change, because old connections leaked with Internet Sharing (changelog).

Implication for Ombra Mac: at "lock", load the rules, call `pfctl -E`, save the token in a root-only file, then `pfctl -F states` one time. At "unlock", flush only our anchor and call `pfctl -X <token>`. Do not flush states during a reconnect, because this would cut the flows in the tunnel.
Verified: `DIOCSTARTREF`, `DIOCSTOPREF`, `DIOCSTOP` and `invalidate_all_tokens` in the newer tag. `sudo pfctl -s References` lists the tokens. If the daemon ends between `-E` and the save of the token, one token stays until reboot. This only keeps `pf` on.

### MT-24 Test the kill switch with a real packet [checked: need; unverified: method]
Evidence:
- Mullvad saw macOS ignore `pf` rules after a system update, until a reboot ([blog](https://mullvad.net/en/blog/macos-sometimes-leaks-traffic-after-system-updates), `docs/known-issues.md`). No cause and no fix is public.
- `pf` has no notification when another program changes rules.
- For IPv4, `ip_output` does not copy the result of `pf` to the return value (`ip_output.c:1118-1155`). So `send` can report success for a blocked packet.

Implication for Ombra Mac: open a TCP socket, bind it to the physical interface, connect to `192.0.2.1:9` (a documentation address), and wait up to 200 ms. The last rule must block it. Proof: the counter of the label `ombra-out` grows (`pfctl -a com.apple/000.ombra -s labels`). A fast `ECONNREFUSED` is probably also proof, and needs no `pfctl` process. If `pf` is broken, one empty SYN goes to an address that does not exist.
Limits of this test: (1) it uses a BSD socket, so it does **not** see user-space flows. Always combine it with the two sysctls of MT-18 and with MT-39. (2) Without a route on the interface, `connect` fails at once with a different error. Count this as "not tested", not as "passed". (3) It tests only IPv4. If the interface has a global IPv6 address, repeat it with `2001:db8::1`.
Do the test after each lock, wake and network change, and each 60 s while locked. If it fails: load the rules again, test again, then show "Not protected. Restart the Mac."
Verified: `ip_output` does not use the `pf` result for the caller. `pf` makes the reset itself, and a packet that `pf` made is not filtered again (`PF_TAG_GENERATED`), so a fast `ECONNREFUSED` is likely. The Mullvad blog and document say the same as this finding. A second case exists: `quick` rules did not work in a macOS 14 beta ([Mullvad blog](https://mullvad.net/en/blog/2023/9/22/macos-14-sonoma-firewall-bug-fixed), read through HackTricks). So do the test after each update. The run needs root (owner, T1).

### MT-25 pf survives sleep and a crash, but not a reboot [checked: source; unverified: sleep]
| Event | utun, routes | DNS keys | pf | Result |
|---|---|---|---|---|
| Daemon crash or `kill -9` | gone | gone | stays | closed |
| Sleep, dark wake | stay | stay | stays (kernel memory) | closed |
| Reboot | gone | gone | gone | open until the daemon starts |
| `pfctl -f /etc/pf.conf` | stay | stay | anchor stays | closed |
| `pfctl -d` by another program | stay | stay | off | only routes; the self-test finds it |
| Daemon turned off in System Settings, Login Items | gone | gone | stays, nothing watches it | closed until reboot, then open |
Verified: `pf` state times use `microuptime`, so states do not end during sleep. The last row is new and likely, not tested. The rest needs root (owner, T3, T5, T7, T10).

### MT-26 Conflicts with other software [checked: marked lines; others unverified]
- **Official Obscura app**: installed and connected on this Mac. It has an on-demand rule (`U:apple/client/TunnelProvider.swift:79`) and starts again by itself. Our `pf` blocks its relay traffic, and both want to be primary. [checked]
- **WireGuard app, other VPNs**: the same. Before "lock", read `State:/Network/Global/IPv4`. If the primary interface is a `utun` that is not ours, stop and tell the user.
- **Mullvad**: `DIOCSTOP` can turn our `pf` off (MT-23). [checked]
- **Internet Sharing, virtual machines with shared network**: `bridge100` is not permitted, so guests have no network while locked.
- **Docker**: its user-space network probably uses normal sockets and then the tunnel.
- **Little Snitch, LuLu**: they filter by process. The user must permit the daemon.
- **AirDrop, Handoff, Sidecar, Xcode to a device**: these use link-local addresses on `awdl0`, `llw0` and system `utun` devices. The rules block them. Apple names them as `pf` test cases ([TN3165](https://developer.apple.com/documentation/technotes/tn3165-packet-filter-is-not-api)). An optional rule for `fe80::/10` on `awdl0` and `llw0` does not reach the internet.
- **Stale utun number**: after a crash the rule `pass out quick on utun9` stays. Another program can get the number 9. Its packets then pass `pf` on that utun, but its outer packets on `en0` stay blocked. Load the rules without utun as the first action after a restart.

Verified: `TunnelProvider.swift` sets `NEOnDemandRuleConnect`. TN3165 names AirDrop, Xcode, Internet Sharing and Mac Virtual Display as tests. The Docker, Little Snitch and LuLu lines stay unverified (owner, only if installed).

---

## 5. Leak classes

### MT-27 Table of leak classes
| Leak | How it is closed | Status |
|---|---|---|
| Boot, before the daemon | Load `pf` as the first action of a `RunAtLoad` daemon if the saved state is "on". A short window stays. Mullvad has "no good fix" (`known-issues.md`) | open, small |
| Reconnect, server change | utun, routes, DNS and `pf` stay. Packets go into a dead tunnel and stop there | closed by design |
| Flows open before "lock" | state flush, `block return`, S/SA rule for TCP | BSD closed. **User-space: open in the source (MT-39), T4** |
| Router advertisements, new IPv6 route | `::/1` wins, `pf` blocks IPv6 on the physical interface | closed |
| DHCP option 121 (TunnelVision) | the route wins, `pf` blocks the packet. Result: no service, no leak | closed |
| Captive portal helper | blocked. The login page does not open while locked | closed, costs function |
| Apple services bound to `en0` | blocked. iMessage failed on 14.6 to 15.0 for this reason. Apple lists a fix in 15.1. Mullvad uses the workaround only below 15.1, IVPN still has it on | closed; function VERIFY |
| AWDL, AirDrop | blocked, or optional link-local rule | closed |
| Wi-Fi calling | a Mac has no phone radio. Calls through an iPhone use the local link | not applicable |
| Dark wake, Power Nap | `pf` stays in the kernel | closed |
| TCP keep-alive offload in the Wi-Fi chip | the chip can send for a socket that was open on `en0` before the lock | unverified, small |
| Time sync | `timed` uses the tunnel, and is blocked before. A very wrong clock can break TLS to the API | closed |
| DNS for the API | cached address (MT-17) | closed |
| Bridged virtual machines, `/dev/bpf` writers, Apple programs with a private network channel | not seen by `pf` (MT-40) | open, document it |
| iCloud Private Relay | MT-16 | VERIFY (T4) |
| `configd` restart removes our DNS keys | LAN DNS is blocked by `pf`, the daemon publishes again (MT-43) | closed; function VERIFY |
| Co-processor and management interfaces | the kernel always permits them (`pf_af_hook`). They do not reach the internet | accepted |
| `pf` ignored after a system update | self-test (MT-24), reboot | detected, not closed |
Verified: against the findings that the rows name, `U:docs/traffic-enforcement.md`, and `firewall/macos.rs:24-44` (the workaround is on for 14.6 up to 15.1). The rows for keep-alive offload, Wi-Fi calling and iMessage stay unverified (owner, T7 and T9).

---

## 6. Network change, sleep, wake

### MT-28 The smallest reliable set: SCDynamicStore plus IORegisterForSystemPower [checked: API and live keys]
Evidence:
- `SCDynamicStoreSetDispatchQueue` and `IONotificationPortSetDispatchQueue` take plain C callbacks. A root daemon without a GUI can use them. DNS already needs the first framework.
- `nw_path_monitor` needs an Objective-C block, and after "lock" our own utun is the first interface. It adds code and gives no new data.
- `PF_ROUTE` messages come in bursts and carry no service order. Mullvad needs 200 ms to 2 s of debounce and still uses SCDynamicStore for the best interface (`interface.rs`, `default_routes.rs`).

Implication for Ombra Mac: watch `State:/Network/Service/[^/]+/IPv4`, `State:/Network/Global/IPv4` and `Setup:/Network/Global/IPv4`. Do **not** use `PrimaryInterface`, because it is our utun after "lock". Take the first service in `ServiceOrder` (key `Setup:/Network/Global/IPv4`, read live) that has Addresses, Router and an interface that is not `utun`, `ipsec` or `ppp`.
Verified: both functions and the 30 s limit in the SDK headers. `ServiceOrder` read live. `BURST_BUFFER_PERIOD` is 200 ms and the longest is 2 s in Mullvad. Also watch our own three keys (MT-43).

### MT-29 Mapping to the core inputs [checked: core]
| Event | Action |
|---|---|
| New best service | `NetworkInterface { name, index, network_handle, mtu_hint }` to the watch channel (CB-9) |
| Same `en0`, other network | name and index stay the same. Put a hash of service ID, address and router in `network_handle`, or the core sees no change (`O:net.rs`, `same_network`; CB-10) |
| No service | wait 5 s as Mullvad does (`NO_ROUTE_GRACE_TIME`), then send `None` |
| MTU | `interface_mtu` in the core reads it. `mtu_hint` = `None` |
| `kIOMessageSystemHasPoweredOn` (`0xe0000300`) | `Manager::wake()`, then route check and self-test |
| `kIOMessageCanSystemSleep`, `kIOMessageSystemWillSleep` | call `IOAllowPowerChange` at once. Without it, sleep waits up to 30 s |

Debounce: 250 ms. `WakeInstant` already counts sleep time on macOS, so a lost wake event costs only seconds.
VERIFY: which messages come in a dark wake.
Verified: message numbers with a C program (`0xe0000300`, `0xe0000270`, `0xe0000280`). `NO_ROUTE_GRACE_TIME` is 5 s. `same_network` compares name, index and `network_handle`. On macOS the core binds by index, and uses `network_handle` only for this comparison.

---

## 7. macOS 27

### MT-30 I found no announced change for utun, pf, routes or DNS [checked: SDK and release notes]
Evidence:
- Headers 26.5 against 27.3: `net/route.h`, `sys/kern_control.h`, `netinet/in.h`, `sys/sockio.h` are the same. `net/if_utun.h` has two new options: `UTUN_OPT_RX_FLOW_STEERING_AUTO` (31) and `UTUN_OPT_LOW_POWER_WAKE` (32). `NEPacketTunnelNetworkSettings.h` has new `includeAllNetworks` properties, but they are marked unavailable.
- Release notes 26, 26.1 to 26.4, 27, 27.2, 27.3: no entry for VPN, packet filter, packet tunnel or DNS. The page for 27.1 did not load.
- Release notes 27: launchd does not load a plist with the quarantine attribute (166415497). See MP-22.
- New sysctl in 27: `net.pf.socket_lookup_contended` (MT-21).

Could not confirm: the kernel behaviour itself, because the source is not public. Each `XNU:` finding needs its root test.
Verified: the header comparison, with 26.0 too. More changes that do not matter for the design: `IFCAP_IPSEC` in `net/if.h` and the socket option `SO_MAX_PACING_RATE` (0x1136) in `sys/socket.h`. The review also searched the pages for 26.5, 26.6 and 27.4: no entry. The page for 27.1 gives 404. A page without an entry does not prove that nothing changed.

### MT-31 Local Network privacy does not affect the daemon [checked: Apple document]
Evidence: [TN3179](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy): macOS automatically permits "any daemon started by launchd" and "any program running as root". A user agent or app is not exempt.
Implication for Ombra Mac: the daemon needs nothing. The menu bar app must not make network connections.
Verified: the text of TN3179.

---

## 8. Recommended design

### MT-32 Modules
| Module | System interface | Lines (estimate) | Crates avoided |
|---|---|---|---|
| `utun.rs` | MT-1 calls, `recvmsg_x`, `writev` | 170 | `tun-rs` (brings `route_manager`, `getifaddrs`, `ipnet`, `nix` 0.30) |
| `route.rs` | `PF_ROUTE` add, get | 120 | `route_manager` |
| `dns.rs` | SCDynamicStore session keys, dictionaries from XML text | 150 | `system-configuration`, `hickory` |
| `pf.rs` | rule text, `/sbin/pfctl`, token file, self-test, sysctls, end of open user-space flows (MT-39) | 300 | `pfctl` (brings `derive_builder`, `ioctl-sys`, `zerocopy`) |
| `monitor.rs` | SCDynamicStore callbacks, IOKit power | 200 | `block2`, `objc2` |
| `mod.rs` | the `Os` trait, sequence, retries | 200 | |

Raw `libc` and `extern "C"` for four system libraries. `libc`, `socket2` and `core-foundation` are in the core dependency tree already. `tun-rs` is a direct dependency of the core today, used only by the Linux code. Move it behind a Linux `cfg`.
On Android the core passes one packet for each call to the OS layer. The read loop must take the tunnel lock one time for each batch (CB-5).
Verified: `tun-rs-2.7.5/Cargo.toml` (`byteorder`, `bytes`, `getifaddrs`, `ipnet`, `nix`, `route_manager`) and `pfctl-rs/Cargo.toml`. The line counts are estimates and nobody can check them before the code exists.

### MT-33 Sequences
**Lock and connect** (user presses Connect, or start with saved state "on"):
1. Save "on" in the root-only state file. `setgid`.
2. Stop if another VPN is primary (MT-26).
3. Load `pf` without the utun rules, take the token, flush states, wait for `enable_netagent` = 0, end the open user-space flows (MT-39), self-test. If this fails, do not continue.
4. Open utun, set MTU and placeholder addresses. Load `pf` with the utun rules.
5. Add the four routes. Publish the DNS service.
6. Start the core. For each `set_os_network_config`: compare, then change only addresses, DNS and `pf` rules that are different. Load `pf` first, then the addresses.

**Reconnect**: no OS change. **Network change**: send the new interface to the core, check routes, self-test. `pf` does not name the physical interface, so there is no rule change. **Wake**: `wake()`, check routes, self-test.

**Unlock** (only when the user presses Disconnect): save "off", stop the core, remove the DNS keys, close utun, flush the anchor, release the token.

**After a crash**: launchd starts the daemon (`KeepAlive`). State "on" and `pf` still active: load the rules again with the old token, then continue at step 4.

**Emergency unlock** for the user, in the README: first `sudo launchctl bootout system/<label>`, then `sudo pfctl -a com.apple/000.ombra -F all`. Without the first command, the daemon loads the rules again in less than 60 s. The uninstaller must do the same.
Verified: only by reading, against the findings above. In "after a crash", load the rules without utun first (MT-26). The full sequence needs the root prototype (owner).

### MT-34 Failure policy
| Failure | Policy |
|---|---|
| `pf` load or self-test before connect | do not connect, state "off", show the error |
| `pf` self-test while connected | keep the tunnel, load again, warn in red |
| utun, route or DNS error | stay locked, return `Err`, the core tries again |
| Relay or API not reachable, account expired | stay locked, show the reason and Disconnect |
| Daemon ends without a user request (SIGTERM, update, crash) | leave `pf` loaded |
| Unknown network state | locked |
| Open user-space flows cannot be ended (MT-39) | stay locked, tell the user which apps to restart |
Verified: by reading, consistent with MT-23 to MT-25. The last row is new.

### MT-35 Rejected alternatives
- **NECP policies** (the kernel mechanism below `includeAllNetworks`): they also control user-space flows and would be the best kill switch. `necp_session_open` refuses each program that Apple did not sign ("Only platform-signed binaries can open NECP sessions", `necp.c`). Not possible for us.
- **`tun-rs`**: works, but sets routes by default, has no batch read on macOS, and brings about five crates for 170 lines.
- **`route`, `networksetup`, `scutil`, `ifconfig` binaries**: text parsers and no session keys. `networksetup` writes permanent user settings, so a crash leaves wrong DNS. `pfctl` is the one exception (MT-20).
- **`pfctl` crate**: private ABI (MT-20).
- **User-space network stack or SOCKS proxy without root**: only apps that obey the proxy use it. No UDP for most apps and no kill switch. Not a VPN.
- **Based on the WireGuard app or its Network Extension**: needs the packet-tunnel entitlement, thus a paid account. It also has no QUIC transport.
- **Mullvad route, DNS and resolver code**: about 3200, 770 and 1070 lines plus async layers. Good as a reference, too large for the goals. The licence (GPL-3.0) permits use.
Verified: `tun-rs` sets `associate_route` to true by default and has no `recvmsg_x` on macOS. Mullvad: `unix/macos` in `talpid-routing` has about 3200 lines.

### MT-36 Honest answer: is it worse than the standard Obscura app?
- Better by design, **against the official default only**: that default is "Routing only" (`U:docs/traffic-enforcement.md`). Here bound BSD sockets, LAN DNS, hostile routes and traffic after a crash are blocked. The exit cannot start flows.
- Against the official **strict leak prevention** (`includeAllNetworks`, an option with the label "[Unstable]", off by default) we are not clearly better. The system enforces that mode with NECP. It covers user-space flows and lets captive portals work. Our `pf` rules do not cover open user-space flows (MT-39).
- Worse: no TSO on utun (MT-7), captive portals need Disconnect, AirDrop and VM networks can stop, other apps lose user-space networking, no arbitration with other VPN apps, `pf` is not API, and a macOS update can break it without notice.
- Same: protocol, relays, exits, encryption.
- Unknown until the root tests: speed, iMessage and FaceTime while locked, IPv6.
Verified: `U:docs/traffic-enforcement.md`, the text of the setting in `en.json`, and the list of exceptions in `NEVPNProtocol.h`. Do not tell the owner "better leak protection" before T4 passes.

---

## 9. Tests

### MT-37 Tests without root (automatic)
- Rule text: compare with a stored file, then `pfctl -o none -nf -`, exit 0. Bad input must not enter the text.
- Route messages: compare bytes. `RTM_GET` against the live table.
- DNS dictionaries: XML text to `CFDictionary`, check the keys.
- Service choice: stored dictionaries, for example Wi-Fi plus Ethernet, a VPN as primary, no router.
- Packet header, `ifreq` layouts and ioctl numbers against the SDK values in MT-1.
- State machine with a fake `Os`: each failure in MT-34.
Verified: rule text, `RTM_GET`, constants and interface binding ran here without root.

### MT-38 Root tests for the owner
Quit the official app and turn off its on-demand switch first. `tcpdump` on `en0` needs a filter that excludes the relay address.

| ID | Test | Pass |
|---|---|---|
| T1 | Lock without a relay, `curl --interface en0 --connect-timeout 5 https://1.1.1.1` (a number, not a name) | fails, no packet on `en0` |
| T2 | Lock, then `sudo pfctl -f /etc/pf.conf`, then T1 | still blocked |
| T3 | Reboot with state "on" | time from first packet on the router to "locked"; T1 passes |
| T4 | Start a large Safari and `URLSession` QUIC download, then lock. Do it with the end of flows (MT-39) off and on, and with Private Relay on | the packet count on `en0`, without the relay address, goes to 0; `sudo skywalkctl flow` shows no old flow on `en0`; `net.filter_state` has `pf` |
| T5 | `sudo kill -9` of the daemon during a download | no packet on `en0`, DNS keys gone, new tunnel after restart |
| T6 | `scutil --dns`, `dig`, `curl -6` | our server first; no port 53 on `en0` |
| T7 | Wi-Fi to Wi-Fi, Wi-Fi to Ethernet, 30 min sleep, lid closed overnight | tunnel back in a few seconds, no leak |
| T8 | New Wi-Fi while locked | time to handshake (MT-14) |
| T9 | iMessage, FaceTime, App Store, AirDrop, Handoff | list what works |
| T10 | `sudo pfctl -d` while connected | self-test finds it in 60 s and repairs it |
| T11 | Speed and CPU with and without `pf`, pending 1 and 64 | numbers |
| T12 | First start after each macOS update | T1 passes |
Measurement traps:
- With a host name in T1, the lookup fails because DNS is blocked. The test then passes also with a broken `pf`.
- `net.necp.nexus_flow_count` counts flows on all interfaces. It is a hint, not a proof.
- For outgoing BSD traffic, `tcpdump` on `en0` shows packets after `pf`. For incoming traffic it shows them before `pf`, so a blocked incoming packet is not a leak.
- For T11, compare on the same relay and exit, and alternate the two apps. `pf` rules of a locked Ombra also change the numbers of other apps.

VERIFY: all of T1 to T12, by the owner, with root.

---

## 10. Findings of the review

### MT-39 Open user-space flows continue after the rules load [checked: source; unverified: run]
Evidence:
- The filter event only removes two flags from the network agent of the flow switch (`fsw_netagent_update`). The agent stays registered.
- NECP ends an assigned flow only if its agent is **not registered** any more (`necp_client_update_flows`). For blocked flows the source has only a comment: "TODO: Defunct nexus flows that are blocked by policy".
- A route change does not help. The flow keeps its interface, and the kernel looks up its route with the scope of that interface (`flow_route_configure`, `rtalloc1_scoped`).
- The transmit path drops a flow only if its source address went away (`dp_flow_route_process`), or in other special states.
- So a Safari or `URLSession` connection that was open on `en0` before the lock can continue on `en0`, and `pf` does not see it. The app can move the connection by itself after the path update. That code is not public.

Ways to end the flows, in the order to test:
1. **Lock at boot.** With the saved state "on", no user program has a flow yet. This needs no trick. It is the best mode.
2. **`pid_shutdown_sockets(pid, 2)`**, system call 436 (`SDK:sys/syscall.h`, no public prototype). It ends the sockets, NECP flows and channels of one process. Tested here, on my own test process, as a normal user: the call gave 0, the `NWConnection` went to `failed` (`ENOTCONN`), and `net.necp.nexus_flow_count` fell by one. It also ends BSD sockets. The test process then stopped to write output, probably because of `SIGPIPE`. So some apps can quit. It is private. Whether root may do it to Apple processes is not known, and nobody tested it here.
3. **Take the address away from the interface for a short time** (Wi-Fi off and on). Active flows then end. An idle flow can survive when the same address comes back (`flow_route_key_validate`).
4. **Tell the user** to restart the browser and other apps, with the list from `skywalkctl flow` (root).

Implication for Ombra Mac: a lock after login is not safe by default. Decide after T4. Until then, the UI and the README must say it.
VERIFY (owner, root): T4 for each way.

### MT-40 Programs that send frames below IP bypass pf [checked: source; unverified: run]
Evidence: `bpf.c` has no call of `pf`. `if_bridge.c` calls `pf` for bridge members only if the bridge has the flag `IFBF_FILT_MEMBER`. Flow switch agents for private use (`NETAGENT_FLAG_CUSTOM_IP_NEXUS`) stay on after the filter event.
- `/dev/bpf*` is root-only here (mode 0600). The `ChmodBPF` helper of Wireshark opens it to a user group.
- A virtual machine with a **bridged** network has its own address on the LAN. No route and no `pf` rule of the host stops it. A machine with a shared network is blocked (MT-26).

Implication for Ombra Mac: accept it, and write it in the README. Do not build a filter for it.
VERIFY (owner, only if a bridged machine is in use): start it while locked and look at `en0` with `tcpdump`.

### MT-41 A daemon socket without an interface can loop into the tunnel [checked: source]
Evidence: `new_socket` binds only if `network_interface` is `Some`. The API client is the same. Tunnel sockets always have an interface (`O:tunnel_state.rs`). With `None`, an API request uses the `/1` route, enters utun and goes into our own tunnel, and `pass out quick on utun9 all` permits it. The core has no function that needs its own tunnel: DNS lookups come from `mDNSResponder`.
Implication for Ombra Mac: the rule `ombra-loop` in MT-22 blocks this with a clear error. No code is necessary.
Verified: rule syntax, exit 0. VERIFY (owner, root): the counter of `ombra-loop` stays 0 in normal use.

### MT-42 The pf state for UDP ends after 60 s, and the idle ping comes after 55 s [checked: source]
Evidence: `PFTM_UDP_MULTIPLE_VAL` is 60 s (`XNU:pfvar.h`). `IDLE_PING_PERIOD` in the core is 55 s (`O:liveness.rs:13`). A late timer is sufficient to lose the state. Then `pf` drops each packet from the relay until the daemon sends again.
Implication for Ombra Mac: `udp.multiple 900` on the rule for the group (syntax checked, exit 0). This permits only packets from a relay that the daemon used. For flows of apps in the tunnel, 60 s is shorter than the 2 minutes that RFC 4787 asks of a NAT. Use `udp.multiple 300` on the utun rule if a messenger or a call loses its connection.
VERIFY (owner, root): an idle tunnel for 10 minutes, then a push message.

### MT-43 A restart of configd removes our keys without an error for us [likely]
Evidence: only the server keeps the list of session keys (`configd.tproj/_configset.c`, `_configclose.c`). The client library connects again and sends an empty notification (`SCDOpen.c`), but I found no code that writes the keys again. Another root program can also remove a key.
Effect: DNS goes back to the servers of the LAN, and `pf` blocks them. No leak, but no names.
Implication for Ombra Mac: watch our own three keys. At each notification, also an empty one, compare and publish again. About 15 lines.
VERIFY (owner, root): `sudo killall configd` while connected. The keys must come back in about 1 s.

### MT-44 The unlock command is the shortest attack on the kill switch [checked: design]
Evidence: a program that can send "Disconnect" to the daemon does not need to attack `pf`. `macos-privilege.md` (MP-8 to MP-12) selects the XPC check of the client. Mullvad gives this access to each local process and puts it out of scope.
Implication for Ombra Mac:
- Unlock only on a command from the checked app. The end of the app, a lost connection or a crash of the client must never unlock.
- The interface never accepts an interface name, an address, a rule or a file path. Only typed commands from MP-12.
- Write each lock and unlock with the time to the local log, without user data.
Verified: by reading `macos-privilege.md`. VERIFY (no root, unit test): each way in which a client can go away leaves the state "on".

### MT-45 A simpler design: always locked [checked: design]
The first version did not consider this option. If the daemon has only one mode, "locked from boot until the user presses Disconnect", then MT-39 has almost no effect. The user presses Disconnect only for a captive portal. After that, a new lock has the problem of MT-39 again, so show the hint to restart open apps at that moment.
Implication for Ombra Mac: make "lock at boot" the default after the first successful connection. This is less code than a perfect end of flows, and it gives the better result.
VERIFY (owner, root): T3 shows how long the window at boot is, and if user programs start in it.

---

## Open questions
1. Do open user-space flows stop when the rules load (T4)? The kernel source says no (MT-39). Does the app side move them?
2. Does a `State:` service with `OverridePrimary` fully replace DNS on macOS 27 (T6)?
3. Does the kernel of macOS 27 still evaluate a child of `com.apple/*` in this way (T1, T2)?
4. What does `net.pf.socket_lookup_contended` mean for `group` rules?
5. How long is the open window at boot (T3)?
6. Do Apple push services work through utun while `en0` is blocked (T9)?
7. How much speed does `pf` cost? Each packet passes it two times, below one global lock (`pf_af_hook`).
8. Owner decisions: LAN access on or off by default? AirDrop rule? Is `pf` (not API) acceptable? Is "lock at boot" the default (MT-45)?
9. May a root process use `pid_shutdown_sockets` on Apple processes, and which apps quit (MT-39)?

## Recommendations
1. Build the design in section 8. `pf` first at lock, last at unlock.
2. Before other code, make a small root prototype for T1, T2, T4 and T6. Expect T4 to fail without extra work (MT-39). If no way in MT-39 passes, the claim is only: "closed from boot, and for new connections". If T1 or T2 fails, change the anchor method.
3. `/1` routes with `PF_ROUTE`, `IP_BOUND_IF` for outer sockets, no host route.
4. DNS as one service with session keys. No local resolver until T8 shows the need.
5. Rules as text through `/sbin/pfctl`, checked in unit tests with `-n`.
6. Permit the daemon by a group number without members. Do not use `user root`.
7. Make the self-test (MT-24) a part of version 1, not an addition.
8. LAN access off by default, as a visible switch. Security is the first goal.
9. Say in the README: not API, captive portals, boot window, open connections at the moment of the lock, bridged virtual machines, Private Relay, test after each macOS update.
10. Lock at boot by default (MT-45). It closes the largest gap with no private call.
