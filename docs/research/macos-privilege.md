# macOS privilege: how to install, run and talk to the root daemon

1. Use one root LaunchDaemon in `/Library/LaunchDaemons`, with its binary in `/Library/PrivilegedHelperTools`. Install both, and the app, with one `pkg`. `SMAppService` is not an option: its header asks for notarization.
2. Use an XPC Mach service, not a Unix socket. On this Mac a hostile process passed the code-signature check on a Unix socket (exec race, MP-9). The same attack failed over XPC between two processes (MP-8). XPC works from Rust with no new crate.
3. Pin the client by the `cdhash` of the app that is in the same pkg (MP-24). This is stronger and simpler than the certificate pin: no old version passes, and the signing key is not a security secret. Stop the daemon if the pin call returns an error (MP-25).
4. Keep one root process in version 1, but confine it with a Seatbelt profile and turn on memory tagging (MP-27, it works with a self-signed binary on this M5). This is weaker than the official app in one point: our root process can change pf, routes and DNS. The official extension cannot (MP-14).
5. Keep the secrets in a root-only file. The Secure Enclave works for a self-signed binary, but it only binds the key to this Mac, not to our program.

Evidence classes: **[checked]** = seen in a header, a source file or a test on this Mac (macOS 27.3.1, no root). **[likely]** = a good secondary source. **[unverified]** = needs the test in the VERIFY note. XNU line numbers are from the public `main` branch of `apple-oss-distributions/xnu`; the running kernel can be different. The tests used a temporary keychain and two temporary self-signed certificates. Both are deleted. A second reader checked each finding. The lines "Verified" and the findings MP-24 to MP-29 are from that review. Its tests used two separate processes. The listener port went to the client through an inherited exception port, so no launchd job was necessary.

---

## 1. Install options

### MP-1 SMAppService.daemon is not a safe base without notarization [checked: header; unverified: enforcement]

- Evidence: `ServiceManagement.framework/Headers/SMAppService.h` (SDK 27.3): "Apps that use SMAppService APIs must be code signed" and "Apps that contain LaunchDaemons must be notarized". `registerAndReturnError` can return `kSMErrorInvalidSignature`. The daemon does not start until an admin approves it in System Settings.
- Evidence: field reports do not agree. Some ad-hoc apps get error 1 and must use a hand-written plist ([Aevan 0.2.12](https://github.com/kilisk/Aevan/releases/tag/v0.2.12)). Some see the error but the item goes to `requiresApproval` ([lss-network-tools #106](https://github.com/lssolutions-ie/lss-network-tools/pull/106)). No source tested a self-signed certificate.
- Facts if it did work: the plist must be in `Contents/Library/LaunchDaemons`. `BundleProgram` is relative to the bundle and is only for `SMAppService` (`man launchd.plist`). After each change of the plist or the binary, the app must register again, or the job "may not launch" (same header).
- Implication: reject. The binary would also stay in the `.app` (MP-5). Apple can enforce the notarization text in any update.
- VERIFY (optional, changes the Login Items list of the owner): call `register()` from a self-signed test app and read `status`.
- Verified: header text read again (`SMAppService.h`, discussion of the class and of `registerAndReturnError`). A new web search found no test with a self-signed certificate. The enforcement stays unverified.

### MP-2 A plist in /Library/LaunchDaemons is still supported and needs no approval click [checked]

- Evidence: `SMAppService.h`: "Legacy LaunchDaemons installed in /Library/LaunchDaemons will continue to be bootstrapped without explicit approval in System Settings since writing to /Library is protected with filesystem permissions."
- Evidence: Mullvad installs `net.mullvad.daemon.plist` this way in its pkg ([postinstall](https://github.com/mullvad/mullvadvpn-app/blob/main/dist-assets/pkg-scripts/postinstall)). `tailscaled install-system-daemon` also writes a plist there ([install_darwin.go](https://github.com/tailscale/tailscale/blob/main/cmd/tailscaled/install_darwin.go)).
- The user sees a "background item" notification and a switch in System Settings > Login Items. If the user turns the switch off, the daemon does not run.
- `AssociatedBundleIdentifiers` does not help us. Apple: the Team Identifier of the program must match the Team Identifier of the app ([Apple](https://developer.apple.com/documentation/servicemanagement/updating-helper-executables-from-earlier-versions-of-macos)). A self-signed binary has `TeamIdentifier=not set` (test). Without a match, the panel shows the organisation name in the certificate, or the executable name.
- Implication: use this option. Put `O=Ombra` in the certificate subject and give the binary a clear name. The app can read the switch with `SMAppService.statusForLegacyPlist(at:)`.
- VERIFY (root): the name that System Settings shows for a self-signed daemon.
- Verified: header and the Apple page read (JSON of the page). The panel shows the executable name only when "the executable isn't signed". `statusForLegacyPlist(at:)` works for a normal user process: it returned 1 (enabled) for an installed daemon and 0 for a plist that does not exist (test).

### MP-3 On-demand root is the worst option [checked: sources]

- `AuthorizationExecuteWithPrivileges` is deprecated. It runs the file at a path as root and does not check the file. A local process can replace the file before the user types the password ([Objective-See 0x55](https://objective-see.org/blog/blog_0x55.html), [Zoom case 0x56](https://objective-see.org/blog/blog_0x56.html)).
- `osascript … with administrator privileges` has the same path problem if the script is in a user-writable place. It also asks for the password each time, and it cannot start a kill switch at boot.
- `wg-quick` shows the related risk of "sudo on demand": it adds its own directory to `PATH` ([darwin.bash](https://github.com/WireGuard/wireguard-tools/blob/master/src/wg-quick/darwin.bash), line 14). With Homebrew that directory belongs to the user, so root runs user-writable programs. The system folders come first in this `PATH`, so this applies to names that macOS does not have (`wg`, `wireguard-go`).
- Implication: reject. The app never asks for the admin password.
- Verified: `Authorization.h:431` (deprecated in 10.7) and `darwin.bash` line 14 read.

### MP-4 One pkg serves the owner and the cask [checked: build; unverified: install]

- Evidence: `pkgbuild --ownership recommended` made a pkg without root and without a certificate. Its bill of materials has owner `0/0`, mode `100755` for the binary and `100644` for the plist (test, `lsbom`).
- Evidence: the Homebrew `pkg` artifact runs `sudo /usr/sbin/installer -pkg <path> -target /` (`cask/artifact/pkg.rb`, Homebrew 7.0.22).
- Evidence: `spctl -a -t install` rejects the unsigned pkg ("no usable signature"). A double click in Finder will thus be blocked. The Homebrew path does not use Finder.
- The pkg also makes `/Applications/Ombra.app` root-owned. Then a normal process of the admin user cannot change files in the app. It can still rename the bundle and put a different one there (MP-5), but a different app fails the client check (MP-10).
- Implication: `scripts/build-pkg.zsh` makes one pkg. The owner runs `sudo installer -pkg … -target /`. The cask uses `pkg` and `uninstall`. This is a deviation from the "app in a DMG" rule; the reason is the root daemon.
- Corrected: `BundleIsRelocatable` is already false by default on macOS 27 (`man pkgbuild`). Set it anyway, because a build on an older macOS has the other default.
- Set `BundleIsVersionChecked` to false. The default is true (`pkgbuild --analyze`). Then Installer keeps a newer app but writes the older daemon, and the two do not match.
- The payload also contains the parent folders. In a test, `Applications` was in the bill of materials as `40755 0/0`, but the real folder is `0775 root:admin`, and `PackageInfo` has `overwrite-permissions="true"`. Give the staging folders the real modes, or use one component package for each location (`--install-location`). VERIFY (root): the modes of `/Applications` and `/Library/*` are the same before and after the install.
- VERIFY (root): `installer` accepts the unsigned pkg on 27.3, and the installed files have no quarantine attribute.
- Verified: build, owners and `spctl -t install` result repeated. The Homebrew code is as described. The install itself is unverified. The path to the installer is writable by the user: see MP-28.

## 2. Files and permissions

### MP-5 A root daemon in the .app bundle is a known privilege escalation [checked]

- Evidence: `/Applications` is `drwxrwxr-x root admin` on this Mac. Each process of an admin user can rename or replace a bundle there (macOS App Management can add a prompt).
- Evidence: Mullvad runs its daemon from the `.app` and fixed this class of bug several times: CVE-2025-46351 (app in the Trash, daemon plist stays), CVE-2026-32323 (installer trusts a planted bundle, [GHSA-c2g6-w5fq-vw3m](https://github.com/mullvad/mullvadvpn-app/security/advisories/GHSA-c2g6-w5fq-vw3m)), more admin-to-root bugs in `preinstall` and `postinstall`, and GHSA-f33p-7hj4-mvwj (admin replaces the daemon binary) ([CHANGELOG](https://github.com/mullvad/mullvadvpn-app/blob/main/CHANGELOG.md)).
- Evidence: Tailscale with Homebrew has the same shape: `/usr/local/bin/tailscaled` can be a symlink to the Homebrew file (comment in `install_darwin.go`), and Homebrew files belong to the user.
- Implication: the daemon binary is not in the `.app`. No root script runs anything from `/Applications`.
- Verified: folder mode, `CHANGELOG.md` and the current `postinstall` read. Correction: the changelog does not contain the number CVE-2026-32323; the advisory does. The current Mullvad `postinstall` also stops when a folder `Mullvad VPN.localized` exists, because Installer uses such a folder when a different bundle has the target path. Our `postinstall` must check the same for `Ombra.localized`.

### MP-6 Recommended layout [checked: parent folders]

`/`, `/Library`, `/Library/LaunchDaemons` and `/Library/PrivilegedHelperTools` are `root:wheel 0755` on this Mac. `/Library/Application Support` is `root:admin 0755` (no group write). `/var/run` is `root:daemon 0775`. `/usr/local/*` is not a good place: Intel Homebrew makes parts of it user-owned.

| Path | Owner | Mode | Note |
|---|---|---|---|
| `/Library/LaunchDaemons/<label>.plist` | root:wheel | 0644 | launchd refuses group or world write (`man launchctl`) |
| `/Library/PrivilegedHelperTools/<label>` | root:wheel | 0755 | static binary, no dylibs |
| `/Applications/Ombra.app` | root:wheel | 0755 | from the pkg |
| `/Library/Application Support/Ombra/` | root:wheel | 0700 | config, keys, exit list cache |
| files in that folder | root:wheel | 0600 | atomic write, `Umask` 077 |
| log | in memory, or one small file in the 0700 folder | 0600 | not in `/var/log`, not world-readable |
| socket | none | | XPC (MP-8) |

- Verified: owners and modes read again with `ls -lde` (no ACL on these folders). `/Library/PrivilegedHelperTools` can be absent on a new Mac, so the pkg must contain the folder with `root:wheel 0755`.

### MP-7 A cdhash launch constraint works for self-signed code, but we do not need it [checked]

- Evidence: Mullvad now adds `SpawnConstraint` with the daemon `cdhash` to its plist (`daemonSpawnConstraint` in [distribution.cjs](https://github.com/mullvad/mullvadvpn-app/blob/main/desktop/packages/mullvad-vpn/tasks/distribution.cjs)). `launchd` tests the constraint at each start ([Apple](https://developer.apple.com/documentation/security/defining-launch-environment-and-library-constraints)). `/sbin/launchd` on this Mac contains the key `SpawnConstraint`.
- Evidence (test): a `LaunchCodeRequirement` with the correct `cdhash` started a self-signed program. With a wrong `cdhash` the kernel killed it (signal 9). There is no constraint fact for a certificate hash; `cdhash` is the only exact pin for us.
- Implication: with a root-only path (MP-6) an attacker needs root first. Leave it out of version 1. Add it if the binary ever moves to a path that an admin can write.
- Verified: the Mullvad source, the Apple page and the `launchd` string. The system refuses a constraint with a key for a certificate: `xpc_connection_set_peer_lightweight_code_requirement` returned 22 for `certificate-leaf` and 0 for `cdhash`. The start test was not repeated. The same constraint type is the best client pin: MP-24.

## 3. IPC and client authentication

### MP-8 XPC works from Rust with no crate, and it is the better choice [checked]

- Evidence (test): a 62-line Rust file declares the XPC C functions and builds the blocks by hand (a static `_NSConcreteGlobalBlock` with no captures). It made a listener, set `xpc_connection_set_peer_code_signing_requirement` and answered a request. The program had a self-signed certificate.

| Peer requirement | Result | Handler calls |
|---|---|---|
| correct identifier and leaf hash | reply | 1 |
| correct identifier, other certificate | error | 0 |
| other identifier, correct certificate | error | 0 |

- The handler did not run for a wrong peer. Thus an unknown process cannot reach our message parser. It still reaches the parser of `libxpc` in our root process, and it can start the daemon on demand. First round trip: about 19 ms. Later: less than 1 ms (estimates).
- The function is public C API since macOS 12 (`xpc/connection.h`). "All messages received on this connection will be checked."

| | Unix socket | XPC Mach service |
|---|---|---|
| Rust code (estimate) | 80–120 lines + 60 lines of Security FFI | 120–160 lines FFI, one `unsafe` file |
| Swift code | hand-written framing | `XPCSession(machService:options: .privileged)` |
| Framing, length limits | ours | the system |
| Start on demand | `Sockets` + `launch_activate_socket` | `MachServices` |
| Code identity of the client | not sound (MP-9) | per message, from the kernel |
| Fake daemon | path in a root folder | only a root plist can publish the name (`.privileged`) |
| Reach from a web page or an App Sandbox container | no | no |

- Implication: use XPC. `XPCSession` and the `.privileged` option are in the Swift interface of the SDK (`XPC.swiftmodule`, lines 614 and 646). Swift `XPCPeerRequirement` has no certificate option, but only the daemon (C API) must check the peer.
- Limit: only a launchd job can publish a Mach service. The first test used an anonymous listener in one process.
- Send `XPCDictionary` values from Swift, not `Codable` messages. The coding of `Codable` messages is not documented, so a C or Rust peer cannot rely on it.
- Verified: test with a C server and a client in a **second process** (no launchd):

| Client | Pin on listener | Pin on peer connection |
|---|---|---|
| pinned | reply | reply |
| wrong | dropped, no peer connection | "Peer Forbidden", handler not called |
| wrong client sends, then calls `exec` on the pinned program; server reads after 1.5 s | dropped | "Peer Forbidden", handler not called |
| the same race with no pin | message arrives | message arrives |

- Set the pin on the listener and on each peer connection. They are different connections, so this is not the "more than once" error of the header.
- VERIFY (needs a launchd job): the same with a real `MachServices` name and the `.privileged` option.

### MP-9 LOCAL_PEERTOKEN is not safe for a code-signature check [checked]

- Evidence: XNU `uipc_usrreq.c:900-934`. `getsockopt(LOCAL_PEERTOKEN)` reads `peerso->last_pid`, finds the process with `proc_find` and returns its token **at the time of the call**. It is not the token at `connect`. `last_pid` changes at each socket operation (`uipc_socket.c:400-423`).
- Evidence (test on 27.3.1): the server used `LOCAL_PEERTOKEN`, `SecCodeCopyGuestWithAttributes` (audit attribute) and `SecCodeCheckValidity` with the pinned requirement.

| Client | Result |
|---|---|
| pinned client | accepted |
| same identifier, other certificate | rejected (-67050) |
| ad-hoc | rejected (-67050) |
| ad-hoc client that sends a command and then calls `exec` on the pinned program | **accepted** |

- A challenge and a second check make the attack harder, but probably not impossible (from the source, not tested): the attacker can give the socket to the real app as its `stderr`, and a log line of the app then sets `last_pid`.
- `LOCAL_PEERCRED` is a copy from the time of `connect` (`uipc_usrreq.c:1427-1466`). It is sound, but it gives only the user ID and the groups.
- XPC does not have this problem: the kernel puts the token of the sender in each Mach message when it is sent (`ipc_kmsg.c:548`). The token contains the PID version, and that changes at each `exec` (`kern_exec.c:7099-7104`). The race over XPC is now tested, and it fails (MP-8).
- Implication: this is the main reason for XPC. A Unix socket is acceptable only if a user-ID check is sufficient.
- Verified: XNU source read again. The exec race was written again and repeated: `SecCodeCheckValidity` returned 0 for a command that an unpinned program sent. The control case returned -67050. The attack through `stderr` stays untested.

### MP-10 The requirement string for a self-signed certificate [checked]

- String: `identifier "<app id>" and certificate leaf = H"<SHA-1 of the certificate>"`. `codesign -d -r-` shows this as the default requirement when the subject has only a `CN` (the type that `make-signing-identity.zsh` makes). Corrected: with `O=` in the subject, as MP-2 recommends, the default is `certificate root = H"…"` (test). The certificate is its own root, so both forms accept the same certificate. Write the string by hand; do not copy it from `codesign`.
- It works when macOS does not trust the certificate (`CSSMERR_TP_NOT_TRUSTED` in the test keychain). Do not use `anchor trusted` and do not ask the user to trust the certificate.
- Hardened runtime stops code injection into the pinned app: `DYLD_INSERT_LIBRARIES` had no effect with it and loaded our library without it (test). Library validation refused a dylib from the **same** self-signed certificate, because there is no Team ID (test). Thus ship no dylibs and no frameworks.
- Do not add these entitlements: `get-task-allow`, `cs.disable-library-validation`, `cs.allow-dyld-environment-variables` ([Fitzl](https://theevilbit.github.io/posts/secure_coding_xpc_part3/)). Never sign a debug build with the release identity.
- Weak point: the signing key. A person who has it can make a valid client. Keep the MegaGlass scheme (own keychain, lock after 300 s).
- Build: put the leaf hash in the daemon at build time. A person who builds from source uses their own identity.
- Weak point: this string accepts **each** version of the app that the key ever signed. An attacker can keep an old version that has a bug and use it as the client. `and info[CFBundleVersion] >= "N"` closes this (test: 5 is accepted for N=5 and refused for N=6 and N=10, so the compare is numeric). MP-24 is simpler.
- Verified: leaf pin, wrong certificate, wrong identifier, `DYLD_INSERT_LIBRARIES` and library validation repeated with new throwaway certificates.

### MP-11 Honest threat model [checked: sources]

| Attacker | Protection |
|---|---|
| Web page, container | cannot reach XPC |
| Process of the same user, no root | cannot send commands directly (pinned client). Can still quit the app, show a false window, read traffic before the tunnel, change the `UserDefaults` of the app, or click in the app if the user gave it Accessibility or Automation permission (MP-26) |
| Other local user | can start the same signed app. Add one check: `xpc_connection_get_euid` = owner of `/dev/console` |
| Admin user process that gets the password | has root: no protection |
| Root | no protection |

- Comparison: Mullvad gives access to each local process: "Any local process or user can therefore control the VPN state or extract account credentials. Protecting against this is outside of the app's threat model" ([security.md](https://github.com/mullvad/mullvadvpn-app/blob/main/docs/security.md)). Tailscale uses socket mode 0666 and permits writes for root, the operator or a local admin (`ipnauth.go`).
- Comparison: the official Obscura app talks to its extension with `sendProviderMessage` (`apple/client/TunnelProvider.swift:327`). `scutil --nc` is a system tool that controls VPN services. VERIFY: a normal user process can stop the official tunnel with `scutil --nc stop`. If yes, our disconnect protection is better.
- Verified: Mullvad `security.md`, the Tailscale mode 0666 (`safesocket/unixsocket.go:85-90`) and `TunnelProvider.swift:327` read. The sentence "cannot send commands" was too strong: the attacker can still operate the real app.

### MP-12 Expose nine commands, not the upstream set [checked]

Upstream `ManagerCmd` has more than 30 commands (`rustlib/src/manager_cmd.rs:135-221`). `Status` returns the full `account_id` (`rustlib/src/manager.rs:56-59`). Each command is dangerous if the pin fails:

| Command | Damage | Decision |
|---|---|---|
| `SetApiUrl`, `SetApiHostAlternate`, `SetSniRelay` | sends the account number or token to another host | remove from the build |
| `SetFeatureFlag`, `CreateDebugBundle`, `GetDebugInfo`, `TerminateProcess` | logs, unknown states | remove |
| `ApiDeleteAccount` | loss of the account | remove (use the web site) |
| `SetUseSystemDns`, `SetLocalNetworkAccess`, bypass flags | leaks | remove, or one setting with a fixed safe default |
| disconnect, kill switch off | traffic without VPN | keep, pinned client only |
| exit choice | lower privacy | keep, validate against the exit list |
| account number | identifies the user | write-only: status returns `logged_in` and the expiry date |

- Implication: `status` (long poll), `connect(exit)`, `disconnect`, `exits`, `login(number)`, `logout`, `account`, `set_kill_switch`, `version`. The daemon maps them to core calls. JSON `ManagerCmd` never crosses the process boundary.
- Verified: the enum has 32 commands. `Status` has `account_id: Option<AccountId>` and also `api_url`.

## 4. Less privilege

### MP-13 What needs root, and when [checked: utun, devices; likely: rest]

| Operation | Needs root | When |
|---|---|---|
| create utun | yes, only at `connect` of the control socket (`kern_control.c:463-471`) and for some options (`if_utun.c:2288-2291`) | once for each connection |
| read and write packets on the utun fd | no check in those files; the fd can be passed | always |
| address, MTU, routes | yes. Address and MTU: at each ioctl. Routes: the check uses `SS_PRIV` of the socket (`rtsock.c:394-399`), and the kernel sets it when root opens the socket. Thus a route socket can be passed to a process without root | at connect |
| bind the relay socket to an interface | no | network change (upstream uses it: `rustlib/src/net.rs:32`) |
| pf | yes, at **each** ioctl (`pf_ioctl.c:1470` checks the caller). An open `/dev/pf` descriptor does not help a process without root | connect, relay change |
| DNS in the dynamic store | yes for writes | connect, network change |
| TLS, JSON, QUIC, WireGuard | no | always |

- Root is thus necessary during the full life of the tunnel, for DNS and pf. "Get root once, then drop it" is not possible. Real separation needs two processes.
- Verified: XNU source read for utun, pf, route socket and address ioctls. The check for DNS writes is in `configd` and was not read.

### MP-14 Privilege separation: possible, but not for version 1 [likely]

- Design: a small root parent (utun, pf, DNS, routes) and a child with the network code and a role account. The child gets the utun fd over a socket pair. `sysadminctl` has role accounts: the name starts with `_` and the UID is 450–499 (`sysadminctl -h`). pf can match the user, so the kill switch becomes "only `_ombra` can use the physical interface". Mullvad uses the same pf match, but for root (`talpid-core/src/firewall/macos.rs:606,628`).
- Cost (estimate): 250–400 lines, a second process, a system account to create and delete, more failure cases.
- Mullvad does not do it: the full daemon runs as root with no sandbox in its plist or documents.
- The official Obscura extension also runs as root (`ps` on this Mac), in the App Sandbox, with hardened runtime (`codesign -d --entitlements`).
- Corrected: one root process with Seatbelt is **not** the same model as the official app. The entitlements of the official extension are App Sandbox, network client and server, one folder and `packet-tunnel-provider-systemextension`. It has no access to `/dev/pf`, to route writes or to DNS writes: macOS does these for it. An attacker who controls our daemon can turn off the kill switch and change the DNS of the full system. With these entitlements, an attacker who controls the official extension can misuse the tunnel, but cannot write these settings directly.
- A cheaper split that the author did not list: two launchd jobs. The network job has `UserName` = `_ombra` in its plist, so there is no `fork` or `setuid` code. The root job makes the utun and sends the descriptor in an XPC message (`xpc_dictionary_set_fd`).
- Implication: one root process with Seatbelt (MP-15) and memory tagging (MP-27) is acceptable for version 1. Tell the user the difference. Keep all root calls in one Rust module, so that a later split is easy.
- Verified: `sysadminctl -h`, the Mullvad lines, the entitlements with `codesign -d --entitlements` and the user of the process with `ps`.

### MP-15 A custom Seatbelt profile still works on macOS 27.3.1 [checked: no root]

- Evidence: `sandbox.h` says "deprecated and may be removed in a future release" (deprecated in 10.8). But `sandbox_init(profile, 0, …)` and `sandbox_init_with_parameters` (exported by `libsystem_sandbox`, not in the header) both returned 0 with a custom profile string.
- Test with `(deny default)` and a small allow list:

| Operation | Result |
|---|---|
| PF_SYSTEM control socket and utun ID lookup, PF_ROUTE socket, UDP | works |
| `SCDynamicStore` read (Mach name `com.apple.SystemConfiguration.configd`) | works |
| write in the state folder (profile parameter) | works |
| `getaddrinfo` | works after `file-read-metadata` and `com.apple.system.opendirectoryd.libinfo` |
| read the home folder, read `/etc/hosts` | denied |
| `posix_spawn`, `fork` | denied |

- Evidence: Apple has a profile of this type for its own root VPN daemon: `/System/Library/Sandbox/Profiles/racoon.sb` starts with `(deny default)` and permits `system-socket` and `sysctl-write`. Corrected: this profile is not tight. It also has `(allow file-read*)` and `(allow file-write*)` without a path.
- `(deny process-exec)` means: no `pfctl`, `route` or `networksetup` child processes. The daemon must use `/dev/pf` ioctls, PF_ROUTE and the SystemConfiguration API. If the project wants the `pfctl` tool (`macos-tunnel.md`, MT-20 recommends it), the profile must permit exactly that path, and `process-fork`. A child process inherits the profile. Test: `pfctl -o none -nf -` stopped with signal 6 in a profile with only `process-exec` for its path. It worked after `(import "system.sb")`.
- The core does not need `trustd`: the API client uses the compiled-in `webpki_roots` (`obscuravpn-api/src/client.rs:472`).
- The header permits only `SANDBOX_NAMED` as a flag; "All other values are reserved". A custom string with flag 0 is thus not documented. Find the function with `dlsym`. With a direct link, dyld does not start the daemon at all if Apple removes the symbol.
- `sandbox_init_with_parameters` returns -1 and the process continues **without** a sandbox when a parameter is missing (test). Check the result.
- Behaviour if Apple removes the API: decide now. Recommendation: log an error and continue; a VPN that does not start is worse for the user. The app shows the state.
- **The peer check with a requirement string does not work in the first draft of the profile.** With `(deny default)` each client was refused, also the correct one (it fails closed). Cause: the check with a requirement string runs `com.apple.CodeSigningHelper`, and for a certificate also `trustd` (sandbox log and test). A read of the client file is not necessary:

| Pin | Works with these additions to `(deny default)` |
|---|---|
| string, `identifier` + leaf hash | `(xpc-service-name "com.apple.CodeSigningHelper")` + `com.apple.trustd.agent` (for a root daemon probably `com.apple.trustd`) |
| string, `cdhash`, app signed with a certificate | the same two (refused without `trustd`) |
| string, `cdhash`, ad-hoc app | `CodeSigningHelper` only |
| lightweight requirement, `cdhash` | **nothing** |

- VERIFY (root): utun `connect`, `/dev/pf` ioctls, route and address writes (possibly `system-privilege`), `SCDynamicStore` writes and the XPC listener (possibly `mach-register`), all under the profile.
- Verified: custom profile string, sockets, UDP and denial of `exec` repeated. The socket ioctls (`SIOCGIFMTU`, `SIOCSIFMTU`) gave no sandbox denial.

### MP-16 Other hardening [checked]

| Measure | Result | Decision |
|---|---|---|
| hardened runtime on the bare Mach-O (`codesign -o runtime`) | works with the self-signed identity | yes |
| `HardResourceLimits` Core = 0 | the soft limit is already 0 (`launchctl limit core`) | yes, one plist key |
| `ptrace(PT_DENY_ATTACH)` | works | no: hardened runtime without `get-task-allow` already stops a debugger |
| `mlock` for keys | works | no: swap is encrypted (`sysctl vm.swapusage`) |
| zeroize keys | the crate is already a dependency of the core | keep |
| `Umask` 077, no `EnvironmentVariables` | plist keys | yes |
| `ProcessType` = `Interactive` | without it, launchd applies "light resource limits … throttling its CPU usage and I/O bandwidth" (`man launchd.plist`) | yes, for speed |
| `panic = "abort"` | a crash report can contain registers | yes. The crash report goes to `/Library/Logs/DiagnosticReports`. Our code sends nothing, but macOS sends reports to Apple if the user permits "Share Mac Analytics" |
| memory tagging (MTE) | works with a self-signed or ad-hoc signature (test) | yes: MP-27 |

- Verified: core limit, encrypted swap, `ProcessType` text and the `Umask` string format (`man launchd.plist`: a leading 0 means octal). `mlock`, `PT_DENY_ATTACH` and the debugger claim were not repeated.

## 5. Secrets

### MP-17 Secure Enclave: works without an account, but protects less than expected [checked: user; unverified: root]

- Evidence (test): an ad-hoc and a self-signed program, with hardened runtime and no entitlements, made a `SecureEnclave.P256.KeyAgreement` key and did a key agreement (about 5 ms). `SecKeyCreateRandomKey` with `kSecAttrTokenIDSecureEnclave` and `kSecAttrIsPermanent = false` also worked. No keychain was used.
- Evidence (test): the key blob (324 bytes) from one program opened in a **different program with a different certificate**. The blob is bound to the Mac, not to the program.
- Evidence: the API uses the Mach service `com.apple.ctkd.token-client`. When the profile denied it, `isAvailable` was false (test). The system domain has its own `ctkd` job with that name (`/System/Library/LaunchDaemons/com.apple.ctkd.plist`). Apple forum threads [804612](https://developer.apple.com/forums/thread/804612) and [799625](https://developer.apple.com/forums/thread/799625) say that a root daemon can use CryptoKit keys (read only as search excerpts).
- Implication: a live attacker who can read our root-only file can also use the blob. The gain is only for copies: a backup, or a disk that is moved. The cost is a Swift shim in the daemon and one more Mach service in the sandbox. Not in version 1.
- Corrected: a key with the default access control does not open before the first unlock after a boot. For a daemon that starts before login, the key needs its own `SecAccessControl` with `kSecAttrAccessibleAlwaysThisDeviceOnly` (deprecated). Apple says this in thread 804612 (read only as a search summary; the page needs a browser check).
- VERIFY (root): create and open a key from a LaunchDaemon before login.
- Verified: test repeated as a user. The default key blob has 284 bytes. A key with `AlwaysThisDeviceOnly` also worked (324 bytes). A program with a different identifier opened the blob.

### MP-18 The keychain does not help the daemon [checked: documents]

- Evidence: [TN3137](https://developer.apple.com/documentation/technotes/tn3137-on-mac-keychains): the data protection keychain is not available to a launchd daemon. Only the file-based System keychain is. "The file-based keychain is on the road to deprecation."
- The system unlocks the System keychain automatically (`man systemkeychain`), so root can read it. It is not stronger than a 0600 root file.
- The official extension stores its WireGuard key with `kSecAttrAccessibleAlwaysThisDeviceOnly` (`Keychain.swift:14`). Its config goes to `/Library/Application Support/obscura-vpn/` (`InfoDict.swift:57`).
- Secrets in the user's login keychain, sent at connect: no connection at boot and no reconnection when the app is not open. The secrets also pass through one more process. Reject.
- Verified: TN3137 read (JSON of the page). The quotes are correct. `Keychain.swift:14` and `InfoDict.swift:57` read.

### MP-19 Recommendation: a root-only file, FileVault, and no backup copy [checked: parts]

- One `config.json`, mode 0600, in the 0700 folder. It contains the account number, the token and the WireGuard key. FileVault protects the file when the Mac is off; the README must tell users to turn it on.
- Do not use the Android config encryption (`config/sealed.rs`, patch P13) on the Mac. Without a better place for the key, the key would be next to the file.
- Corrected: do not use `tmutil addexclusion -p`. The manual says that `-p` needs root **and Full Disk Access**, so it can fail in a `postinstall` script. Use `tmutil addexclusion <path>` without `-p`. It sets the attribute `com.apple.metadata:com_apple_backup_excludeItem` on the folder, needs no special permission (test as a user), and `tmutil isexcluded` then prints `[Excluded]`. Set it on the folder, not on the file, because an atomic write replaces the file.
- Limit: this applies to Time Machine. Other backup tools and Migration Assistant can still copy the file if they run as root. Local APFS snapshots stay on the same encrypted disk.
- Verified: `man tmutil`, the test above and patch P13 in `UPSTREAM.md`.

## 6. Lifecycle

### MP-20 Start at boot, stay alive, fail closed [likely]

- `RunAtLoad` = true and `KeepAlive` = { `SuccessfulExit`: false }. A crash starts the daemon again. launchd waits 10 s between starts by default (`ThrottleInterval`). During this time the pf rules stay in the kernel and the utun is gone, so traffic is blocked. The source agrees: the enable token is in a global list, and closing `/dev/pf` or the end of the process does not remove it (`pf_ioctl.c:341-370, 670-685`).
- Kill switch at boot: launchd has no order between jobs ("no explicit dependency model"). `com.apple.pfctl` loads `/etc/pf.conf` at boot. There is thus a short time at boot without our rules. There is a worse effect: this job **replaces the main ruleset**. If our daemon starts first and added its own anchor call to the main ruleset, that call is deleted, with no error, and the kill switch is off. `/etc/pf.conf` keeps only `anchor "com.apple/*"`. Use the child anchor `com.apple/000.ombra` (`macos-tunnel.md`, MT-19) and check the active rules again some seconds after the start. With FileVault the daemon starts only after the disk is unlocked. VERIFY (root): measure the time between the first network packet and the first pf rule.
- `SIGTERM`: if the kill switch is on, leave the pf rules. If not, remove DNS, routes and pf rules.
- At start, the daemon removes its own old DNS keys, pf anchor and enable token, then applies the correct state. Each step must be safe to repeat.
- If the kill switch is off and the tunnel is off, the daemon can exit with status 0. The XPC name starts it again on demand. This gives zero idle cost.
- Do not set `EnableTransactions`. With it, launchd sends `SIGKILL` at once to a process that has no open transaction (`man launchd.plist`). Then the `SIGTERM` clean-up does not run.
- Verified: `man launchd.plist` (`KeepAlive`, `ThrottleInterval`, `EnableTransactions`), `com.apple.pfctl.plist`, `/etc/pf.conf` and XNU source. The behaviour at boot is unverified. VERIFY (root): restart the Mac 5 times with the kill switch on and read the active rules each time.

### MP-21 Homebrew can install and remove a root daemon from our own tap [checked: code; unverified: run]

- Evidence: the official tap needs Gatekeeper checks (`docs/Acceptable-Casks.md:35`). Our own tap does not. `--no-quarantine` is gone ([brew #20755](https://github.com/Homebrew/brew/issues/20755)).
- Evidence: `uninstall` runs in a fixed order: `early_script`, `launchctl`, `quit`, `signal`, `login_item`, `kext`, `script`, `pkgutil`, `delete` (`cask/artifact/abstract_uninstall.rb`). `launchctl:` uses `sudo launchctl remove` and deletes `/Library/LaunchDaemons/<label>.plist`. `script:` accepts `sudo: true`.
- Uninstall steps: `launchctl: <label>`, `quit: <app id>`, `script:` = daemon binary with `--cleanup` (pf, DNS, routes), `pkgutil: <pkg id>`. `zap` deletes the config folder.
- An upgrade runs the uninstall steps of the old version first, so the tunnel and the kill switch are off for some seconds. Homebrew downloads before that. The README must say this.
- Homebrew keeps the user's Gatekeeper approval at an upgrade only when the signing identity is the same (`cask/quarantine/approval.rb`). Corrected: this code reads only `app` artifacts (`cask/upgrade.rb:336-342`). A cask that uses `pkg` gets no approval transfer and needs none if the installed files have no quarantine attribute. The stable identity has no function here.
- Missing in the first version: since Homebrew 6.0 a tap that is not official needs **trust**. `brew install owner/tap/ombra` trusts that one item. With the short name the user must run `brew trust` first (`docs/Tap-Trust.md`, `docs/Taps.md`). Write the full name in the README.
- `script:` stops with an error when the program is absent (`abstract_uninstall.rb`, `uninstall_script`), unless the user adds `--force`. A partly removed installation can thus block `brew uninstall`.
- Verified: Homebrew 7.0.22 source on this Mac. The run is unverified.

## 7. Gatekeeper

### MP-22 Remove the quarantine attribute from the launchd plist. If macOS 27.3 still refuses it is not known [corrected; unverified: behaviour]

- Evidence: [macOS 27 release notes](https://developer.apple.com/documentation/macos-release-notes/macos-27-release-notes), under **Resolved Issues**: "**Fixed:** `launchd` no longer supports loading `launchd` property list files with the quarantine extended attribute" (166415497). The first version of this document left out "Fixed:". In an early beta the same text was under Known Issues. It can mean that the refusal was a beta fault that is now gone, or that the refusal is now the rule. Public sources do not agree, and none shows a test on a final release. `/sbin/launchd` contains the text "Plist has the com.apple.quarantine xattr set". `launchctl error 155` prints "Refusing to execute/trust quarantined program/file".
- Evidence: this broke other tools. In BlockBlock, on **public beta 1**, the job was loaded but did not run, with no visible error. The attribute on the program file did not matter there ([issue 106](https://github.com/objective-see/BlockBlock/issues/106)); that app is notarized.
- Evidence (test): `cp`, `cp -X`, `install`, `ditto` and `ditto --noqtn` all kept the attribute on 27.3.1. Only `cat src > dst` did not.
- Implication: the postinstall script runs `xattr -d com.apple.quarantine` on the plist and the binary, then checks that the attribute is gone, then checks that the job runs.
- VERIFY (root): a quarantined, self-signed daemon binary with a clean plist.
- VERIFY (root, or a LaunchAgent with the owner's permission): a quarantined plist on 27.3.1.
- A simpler method avoids the question: the `postinstall` script writes the plist itself from a here-document, as Mullvad does. A new file in a quarantined folder had no attribute (test).
- Verified: release notes read as JSON, issue 106 read, `launchd` strings and `launchctl error 155` repeated, and all copy tests repeated with the same result (also `ditto --noqtn`, although its manual says the opposite; `tar` keeps the attribute too).

### MP-23 What the user must click [checked: assessment; unverified: pkg path]

- `spctl -a -t exec` rejects a self-signed program with or without the quarantine attribute (test). Without the attribute it still runs (test). Gatekeeper asks only for quarantined files.
- App from a DMG or a cask `app`: the first start is blocked. The user opens System Settings > Privacy & Security and clicks **Open Anyway**. This is the same as for MegaGlass.
- App from the pkg through Homebrew: one admin password for `sudo`, a "background item" notification, and probably no Gatekeeper prompt, because Installer writes the files. VERIFY (root).
- The daemon needs no TCC permission if it reads only its own folder. The app needs none.
- Verified: `spctl` results repeated for an app and a pkg (`rejected`, "no usable signature"). The pkg path stays unverified.

## 8. Findings of the second review

### MP-24 Pin the exact build with a `cdhash`, not the certificate [checked]

- The pkg installs the app and the daemon together. Thus the daemon can know the one correct app. Build order: build and sign the app, read its `cdhash`, build the daemon with this value, sign the daemon, make the pkg.
- Evidence (test, two processes): `xpc_connection_set_peer_lightweight_code_requirement` with `{"cdhash": <20 bytes>}` accepted the pinned program and refused the same identifier with another certificate, the same certificate with another identifier, and the exec race. It is public C API since macOS 14.4 (`xpc/connection.h`). It also worked for an ad-hoc signature.

| Pin | Extra sandbox rules | Old version of the app | Copy with a changed `Info.plist` | Copy with a changed resource file |
|---|---|---|---|---|
| string: identifier + leaf | `CodeSigningHelper`, `trustd` | accepted | refused | accepted |
| string: `cdhash H"…"` | `CodeSigningHelper`, and `trustd` for a certificate | refused | refused | accepted |
| lightweight: `cdhash` | none | refused | accepted | accepted |

- Implication: use the lightweight `cdhash` pin. The root process then does no certificate work, and the sandbox profile stays the smallest. A stolen signing key, a debug build or an old version cannot send commands. The accepted `Info.plist` change is harmless for a SwiftUI app without nib files (MP-26). If the project wants to close it too, use the string form with `cdhash`.
- The self-signed identity is then not necessary for the IPC. It stays useful for a stable identity in macOS dialogs.
- Cost: after an upgrade, an old app that still runs is refused. The app must quit at an upgrade (`quit:` in the cask) and must show "Start Ombra again" when the connection is refused.
- The build script must compare the value in the daemon with `codesign -dvvv` of the app in the pkg folder, and stop if they are different. Use an arm64-only app: a universal app has one hash for each architecture.
- VERIFY (launchd job): the same in the real daemon.

### MP-25 The peer check fails open if its setup fails [checked]

- Evidence (test): with a requirement string that has a syntax error, `xpc_connection_set_peer_code_signing_requirement` returned 22. The listener then **accepted each client**. An unknown key in a lightweight requirement also returns 22.
- Implication: if the return value is not 0, stop the process before the listener starts. Test this path. Do the same for `sandbox_init` during development (MP-15).

### MP-26 The attacker can use the real app, or a changed copy of it [checked: copies; likely: rest]

- Evidence (test): a copy of the signed app in another folder passes each pin. The check does not look at files in `Resources`. A copy with a changed `Info.plist` passes the lightweight pin only.
- Evidence (test): with `NSMainNibFile` in a changed `Info.plist`, an app that starts with `NSApplicationMain` tried to load the nib of the attacker ("Unable to load nib file: Evil"). A nib can call code in the pinned process. An app with the SwiftUI life cycle (`App.main()`) started normally and gave no such message.
- Rules for the app: SwiftUI life cycle, no nib or storyboard, no scripts, plug-ins or dylibs in the bundle, no URL scheme, no AppleScript dictionary, no App Intents, no commands from arguments or the environment. Each of these lets another process give commands through the pinned app.
- A process of the same user can write the `UserDefaults` of an app that has no App Sandbox. Thus the daemon is the only owner of security settings (kill switch, exit, DNS). The app shows them and does not send stored values at start.
- The App Sandbox protects the preferences and the memory of the app better. See open question 5.

### MP-27 Hardware memory tagging works for a self-signed daemon on this M5 [checked]

- Evidence: `sysctl hw.optional.arm.FEAT_MTE4` = 1. A program (ad-hoc signed, and also signed with a self-signed certificate) with hardened runtime and the entitlements `com.apple.security.hardened-process` and `com.apple.security.hardened-process.checked-allocations` got tagged pointers. macOS killed it at a use after free and at a write past the end of the block (exit 137), in C and in Rust. Without the entitlements the same errors were not found.
- Cost (rough estimate, one short test): an allocation and free of 1500 bytes takes about 27 ns, not 13 ns. Copies of 1500-byte packets are about 5 % slower.
- The official extension does not have these entitlements (`codesign -d --entitlements`).
- Implication: sign the daemon and the app with both entitlements. This is the Mac form of `memtagMode="sync"` in Ombra Android. The daemon has C and assembly code (`ring`) and `unsafe` FFI, so the gain is real. It costs no code.
- VERIFY: the speed lab with and without the entitlements. VERIFY (root): a tagged program starts as a LaunchDaemon and works in the Seatbelt profile.

### MP-28 The install path is writable by the user until root reads it [checked: modes; likely: attack]

- Evidence: the Homebrew cache and `Caskroom` belong to the user. Homebrew checks the SHA-256 when it downloads, and later runs `sudo installer` on the file in `Caskroom`. A process of the same user can change the file between these steps. `scripts/build-pkg.zsh` plus `sudo installer` has the same gap in the build folder.
- This is the same class as the `osascript` race in MP-3. The difference is only that the user does it rarely.
- Implication: each `sudo` install on a Mac with a hostile user process gives root to that process. Say this in the threat model. For the owner's own install, the script can copy the pkg to a folder of root, check the SHA-256 there, and install that copy. This needs three lines.

### MP-29 Fail closed needs a way out [likely]

- Cases with pf rules and no usable daemon: the user turns off the switch in Login Items, an upgrade stops in the middle, the pin of the app does not match, or the daemon stops at each start. The Mac then has no network, and the app cannot help.
- Implication: `sudo /Library/PrivilegedHelperTools/<label> --cleanup` must work without the launchd job, the XPC name and the config file. Write it in the app (error window) and in the README. A restart also removes the pf rules (`macos-tunnel.md`, MT-25) if the daemon does not start.
- The daemon must accept `--cleanup` only from root and must read no other argument.

---

## Comparison with the standard Obscura app (this area only)

| Point | Official app | Ombra Mac |
|---|---|---|
| Process with the tunnel | root, App Sandbox, hardened runtime, no right to change pf, routes or DNS | root, Seatbelt profile, hardened runtime, can change pf, routes and DNS: weaker (MP-14) |
| Memory tagging | not turned on | on (MP-27): better |
| Sandbox API | supported entitlement | deprecated API: weaker guarantee for the future |
| Protection of the program files | system extension, checked by Apple and by macOS | root-owned files, no notarization: weaker |
| Who can send commands | containing app through Network Extension | the one pinned build of the app through XPC: about equal |
| Command set | more than 30, account number in the status | 9, account number is write-only: better |
| Install | drag, approve the extension, VPN permission | `brew install`, admin password: similar number of steps, but the pkg runs as root and is not notarized: weaker |
| System VPN status, on-demand rules, block before start | from macOS | our own code: weaker or absent |

## Open questions

1. Does `installer` accept the unsigned pkg on 27.3, and is the payload free of quarantine? (root)
2. Do all root operations work under the Seatbelt profile? (root)
3. Answered in part: the peer check works under the profile with the lightweight `cdhash` pin (MP-24). Open: the same with a launchd job as root.
4. How long is the gap at boot before the first pf rule? (root)
5. Can a self-signed app with the App Sandbox use `temporary-exception.mach-lookup.global-name`? The official app is not sandboxed. If it works, Ombra Mac can sandbox its app.
6. Can a normal process stop the official tunnel with `scutil --nc stop`? (changes the network: the owner must do it)
7. What does System Settings show for the daemon, and does the switch there need the admin password?
8. Does launchd on 27.3.1 load a quarantined plist? (MP-22)
9. Does a pkg change the modes of `/Applications` and `/Library/*`? (MP-4, root)
10. Do the pf rules survive five restarts with the kill switch on? (MP-20, root)
11. What does memory tagging cost at full tunnel speed? (MP-27, no root: speed lab)

## Recommendations

1. **Install:** one pkg, for `sudo installer` and for a cask in the owner's tap. Rejected: `SMAppService` (notarization), DMG plus helper button (`osascript`, path race), daemon in the `.app` (admin-to-root).
2. **Files:** the layout of MP-6. The daemon is outside `/Applications`. No dylibs.
3. **IPC:** XPC Mach service, with `xpc_connection_set_peer_lightweight_code_requirement` and the `cdhash` of the app, on the listener and on each peer, before they start. Stop if it returns an error. Add the console-user check. Second choice: the string form with identifier and leaf hash. Rejected: Unix socket (exec race), TCP or gRPC.
4. **Commands:** nine typed commands. The account number is write-only. Remove the API-host and debug commands from the build.
5. **Privilege:** one root process, Seatbelt with `(deny default)`, no child processes, all root calls in one module, memory tagging entitlements. If `pfctl` is used, the profile permits only that child process. Second step if the owner wants it: the split of MP-14.
6. **Secrets:** one 0600 file in a 0700 folder, FileVault, Time Machine exclusion without `-p`. Rejected: System keychain (no gain), login keychain (no boot connect), Secure Enclave (small gain; possible later).
7. **Lifecycle:** `RunAtLoad`, restart on failure only, fail closed when the kill switch is on, exit when idle, `--cleanup` for uninstall and for recovery (MP-29), pf rules in a child anchor of `com.apple/*`.
8. **Signing:** `make-signing-identity.zsh` with a new name and `O=Ombra` in the subject. The daemon contains the `cdhash` of the app, not the leaf hash.

Draft plist (`<label>` is not decided):

```xml
<key>Label</key><string><label></string>
<key>Program</key><string>/Library/PrivilegedHelperTools/<label></string>
<key>MachServices</key><dict><key><label></key><true/></dict>
<key>RunAtLoad</key><true/>
<key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
<key>ProcessType</key><string>Interactive</string>
<key>Umask</key><string>077</string>
<key>HardResourceLimits</key><dict><key>Core</key><integer>0</integer></dict>
```

Draft Seatbelt profile (the lines above the comment are tested without root, together with the peer check of MP-24; the lines below it are not tested). It has no DNS rule, because the core does not need DNS to connect (`macos-tunnel.md`, MT-17). For the string form of the pin, add the lines of MP-15:

```scheme
(version 1)
(deny default)
(allow system-socket
  (require-all (socket-domain AF_SYSTEM) (socket-protocol 2))
  (socket-domain AF_ROUTE))
(allow network-outbound (remote ip))
(allow network-inbound (local udp))
(allow file-read* file-write* (subpath (param "STATE")))
(allow file-read-metadata)
(allow sysctl-read)
(allow mach-lookup
  (global-name "com.apple.SystemConfiguration.configd")
  (global-name "com.apple.SystemConfiguration.DNSConfiguration"))
; not tested: needs root or a launchd job
(allow file-read* file-write-data file-ioctl (literal "/dev/pf"))
(allow mach-register (global-name "<label>"))
```

### Tests that need no root

- XPC listener, peer requirement, wrong client, exec race and changed copies in two processes (done, no launchd). With a LaunchAgent (`launchctl bootstrap gui/…`, needs the owner's permission): the Mach service name.
- `KeepAlive`, demand start and idle exit with the same LaunchAgent.
- Seatbelt profile for everything except utun, pf, route and DNS writes (done).
- Signature, hardened runtime and injection checks (done). Secure Enclave as the user (done).
- Memory tagging of the real daemon binary, and its cost in the speed lab.
- An error from the pin call must stop the process (MP-25).
- pkg content, owners and modes with `lsbom` (done). `plutil -lint`, and `codesign --validate-constraint` if a constraint is used.
- Command decoder and state machine: normal unit tests with a fake transport.
