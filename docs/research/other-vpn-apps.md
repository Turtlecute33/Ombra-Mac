# Other VPN apps, and the official app after 1.189 (OV)

Date: 2027-01-01. The owner asked which features and optimizations of other VPN apps are useful for Ombra Mac, and if Ombra has all of the official app.
Method: two agents read the source and the release notes of Mullvad (2026-12-30), IVPN 3.17.1, Proton VPN (2026-10-21) and Windscribe 2.26.9. The lead read the official app and its API library, and checked OV-3, OV-4, OV-5 and OV-7 in our code.
Nothing was run or measured. Nothing of this list is in the code: the owner took none of it for 0.1.2. Ask before you build one.

## The official app
- After v1.189 (`5b695de`) there are two commits until `4f15b77`: support for iPad, and the small app icon in the About window of macOS. Ombra does not have this fault: it uses a copy of the icon in the menu. So `upstream-delta.md` and DESIGN §3 stay valid.
- **OV-1. The API library** went from `f7578b5` to `f8e034d`. New: relays can have an IPv6 address. The official client does not use it yet. When it does, Ombra can work in a network with only IPv6 (DESIGN §1.1, "Worse").
- **OV-2. Still open from before, each one a change of the Ombra repo:** a proof of work of 60 s at account creation and newer root certificates of the API (EX-201), and the network error messages of macOS in Speed mode (EX-140). Both are small. The post-quantum exit tunnel (EX-145) is large, and it is off by default in the official app.

## Useful
| ID | What | Other app | Ombra today | Size and risk |
|---|---|---|---|---|
| OV-3 | After "Disconnect to Sign In", Ombra connects again by itself, for example after 5 minutes | IVPN has a pause with a timer (`daemon/service/service.go:651-735`) | The user must remember to connect (DESIGN §6.12) | Small, only the app. No new control. The time can end before the sign-in |
| OV-4 | A torrent program can use all the states of the lock. New connections then fail until old ones end | Windscribe had this fault and set a limit of 100000 (2.26.3, #2102) | `max 4500` for each of IPv4 and IPv6 (LK-14). UDP states live for 300 s | Small, but a change of the lock. Measure first with `pfctl -s info` during a torrent |
| OV-5 | DHCP for guests of a virtual machine and of Internet Sharing | Mullvad has rules for a DHCP server (`firewall/macos.rs:741-762`) | The first packet of a guest comes from 0.0.0.0, and no rule of part L takes it. So a guest probably gets no address | One rule. First T23: a guest with an address can maybe go around the lock through a rule of Apple with `nat pass` (LK-12) |
| OV-6 | A notification on an open Wi-Fi while the VPN is off, with "Connect" | Proton (`WiFiSecurityMonitor.swift`), without the permission for the location (not tested on macOS 27) | Nothing | Medium: one new switch. It works only while the app runs |
| OV-7 | AirDrop and Handoff with "Allow local network access" off | Windscribe always permits `awdl` and `llw` | The lock stops them, and the text of the switch does not say it | Smallest way: one sentence in the text. A rule would open this Mac to devices near it |
| OV-8 | The sign-in check of macOS can delay the new network after a wake or on a new Wi-Fi | Mullvad answers the check with a local resolver | Known (MT-14) | Only if T8 shows more than about 5 s |

## Not useful
- **Trusted Wi-Fi networks** (IVPN, Windscribe): a false network with the same name turns the VPN off, and it needs the permission for the location.
- **No internet while the VPN is off** (Mullvad, Proton, Windscribe): against the rule that Disconnect always frees the Mac (E9).
- **Recent places** (Mullvad, Proton): pins and the last place are sufficient, and it stores a history.
- **Latency in the list** (Windscribe): it contacts each relay.
- **All Apple traffic into the tunnel with NAT** (IVPN): for a fault of macOS 14.6 to 15.1. The lock blocks such traffic.
- **Search for the MTU with pings** (Windscribe): the core finds the packet size by itself.
- **Flush of the DNS cache** (Mullvad): known (LK-15). It waits for T6, because it makes the sandbox weaker.

No agent found an optimization of speed or battery in these apps that Ombra does not have. The data path of Mullvad (GotaTun) was not read.
