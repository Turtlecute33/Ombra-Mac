# Owner tests (DESIGN §14.4)

These tests need root, a real account, a real network or a person at the screen. No agent runs them (DESIGN §14.5). The first install
is the first test with root (E9).

## Rules

- A release needs a pass of each "Must" test, and then the yes of the owner to tag, push and update the tap.
- Write each result into `docs/research/device-test.md`. Mark numbers as estimates.
- No account number, address, network name or host name goes into the repo. Do not commit a capture or a diagnostics file.
- Save open work before a test. Keep the ways out below on screen or on paper: you need them without the internet.
- Disconnect and quit the official Obscura app before each test, except T21.
- Run a command block one line at a time, and look at each result.

## If this Mac has no internet

1. Disconnect in the menu of Ombra.
2. In Terminal: `sudo /Library/PrivilegedHelperTools/app.ombra.mac.daemon --cleanup`<br>
   If this file is gone: `sudo pfctl -a com.apple/000.ombra -F all`
3. Turn off Ombra in System Settings > General > Login Items, then restart this Mac.

## Words and commands

Set these in each new Terminal window:

```zsh
IFACE=en0                       # Wi-Fi or Ethernet: networksetup -listallhardwareports
ANCHOR=com.apple/000.ombra
LOG="/Library/Application Support/Ombra/ombrad.log"
```

| What | Command |
|---|---|
| Log of the service | `sudo cat "$LOG"`, or `sudo tail -F "$LOG"` to follow it |
| Rules of the lock | `sudo pfctl -a $ANCHOR -s rules` |
| Counters of the lock | `sudo pfctl -a $ANCHOR -s labels`. Column 1 is the label, column 3 the packets. A new load of the rules sets them to 0 |
| Service | `launchctl print system/app.ombra.mac.daemon` |

**Leak lock line:** the lock button on the Connection page ("This Mac") and the second line of the status menu.

**At the router:** a capture on another device that the traffic of the Mac goes through. The filter leaves out the relay, DHCP and
neighbour discovery. On that device, first set `MAC` to the result of `ifconfig $IFACE | awk '/ether/ {print $2}'` on the Mac, and `RELAY` to the "Relay
address" under Location > "Reveal server info". No command in this file has a word in angle brackets: zsh reads such a word as a
redirection.

```sh
tcpdump -ni br-lan "(ip or ip6) and ether host $MAC and not host $RELAY and not (udp and (port 67 or port 68 or port 546 or port 547)) and not (icmp6 and ip6[40] >= 133 and ip6[40] <= 137)"
```

## First install (about 20 minutes)

Before: disconnect and quit the official Obscura app, and turn off its on-demand switch. Save open work.

1. Install the package with `scripts/install.zsh`. Open Ombra. The page after "Loading" must be "Open at Login".

   ```zsh
   SIGNED=0 scripts/build.zsh                           # prints the SHA-256 of the package
   scripts/install.zsh build/Ombra-0.1.3.pkg "$(shasum -a 256 build/Ombra-0.1.3.pkg | cut -d' ' -f1)"
   open -a Ombra
   ```

2. Log in. Quick Connect. Read the leak lock line, and press "Check my Connection".
3. Open a page, a printer or a file server, and look at the live numbers on Connection.
4. Change the location. Turn Wi-Fi off and on. Let the Mac sleep for one minute (`pmset sleepnow`).
5. Look at the translation rules of this Mac:

   ```zsh
   sudo pfctl -s nat
   ```

   Each line must start with `nat`, `rdr` or `binat`, also as `nat-anchor` and so on, or with `no` and one of these words. No line may
   have `pass` after this word, except `pass on lo0`. With another text, Ombra says "Routing only", strict mode refuses each connect,
   and the log has `format of pfctl` or `a translation rule goes around the lock`. Keep the text for the report.
6. Start the service again while the VPN is on. This shows that `pfctl` works inside the sandbox profile with rules from before it:

   ```zsh
   sudo launchctl kickstart -k system/app.ombra.mac.daemon
   sleep 20
   sudo tail -80 "$LOG" | grep -E ' start |pf|lock|sandbox|recovery'
   ```

   After the last line with ` start `: `works step=pf_load` and `works step=pf_empty` must be there, and no line with `failed` and
   `pfctl`. The tunnel must be back, with "Leak lock on".
7. Disconnect. The internet must work, and `sudo pfctl -a $ANCHOR -s rules` must show no rule. If Ombra says "The lock did not open",
   wait 20 s: the service ends, macOS starts it again, and this start removes the rules. The log then has `the daemon ends`. Then look
   again.
8. Restart the Mac: the VPN must be off, and the internet must work.
9. In the status menu, "Save Diagnostics…". If a step failed, this file has the reason. If the service does not answer:
   `sudo cat "/Library/Application Support/Ombra/ombrad.log"`.

## Tests

### T1: the lock stops the physical interface (Must)

Run while disconnected first: each line must print `reached`. Then connect, wait for "Leak lock on" and run it again, in default
mode and in strict mode (Settings > "Leak Prevention").

```zsh
curl --interface $IFACE --connect-timeout 5 -sS -o /dev/null https://1.1.1.1 && echo reached || echo blocked
# Only on a network with IPv6:
curl -g -6 --interface $IFACE --connect-timeout 5 -sS -o /dev/null 'https://[2606:4700:4700::1111]' && echo reached || echo blocked
```

Pass: fails (`blocked`) while connected. No packet at the router.

### T2: the lock stays after a reload of pf (Must)

```zsh
sudo pfctl -f /etc/pf.conf
```

Then run T1 again. Pass: still blocked.

### T3: restart (Must)

1. (a) Default. "Automatically connect at launch" off. Connect, restart, log in to macOS. Then:

   ```zsh
   curl --connect-timeout 5 -sS -o /dev/null https://1.1.1.1 && echo works
   ```

2. (a) Again with "Automatically connect at launch" and "Launch Ombra at login" on.
3. (b) "On demand kill switch" on, FileVault on (`fdesetup status`). Connect. Restart 5 times with a capture at the router. One time
   without internet (router uplink off). One time in safe mode (shut down, hold the power button, select the disk, hold Shift,
   "Continue in Safe Mode").

Pass: (a) VPN off, internet works, then only the app connects. (b) Two numbers: what the router sees before the password, and the
time from the first packet to the lock (compare the capture with the times in the log).

### T4: connections from before the connect (Must)

```zsh
sysctl net.necp.nexus_flow_count                 # before the connect
```

Start a large download in Safari, and one with a `URLSession` client:

```zsh
URL='https://speed.cloudflare.com/__down?bytes=2000000000'   # or the address of another large file
nscurl -o /dev/null "$URL" &
```

Connect. Then, after 30 s:

```zsh
sysctl net.necp.nexus_flow_count
nettop -P -d -t wifi -t wired                    # bytes of each process on the physical interface
```

Do the test again with iCloud Private Relay on (System Settings > your name > iCloud > Private Relay).

Pass: "Traffic is protected." never shows while an old flow runs. Record the rate of each client on `en0` after 30 s, and if the
count goes to 0.

Also read the count three times on a quiet Mac with the VPN off, and one minute after a connect with all apps closed. A reviewer
read 4 on this Mac without an Ombra tunnel (`docs/review/code-polish.md`, HP-4). If the count is never 0, the second line of
Connection never says "Traffic is protected.", and the count needs a base value from before the connect (DESIGN §6.11, D6).

### T5: a crash and a stop of the service (Must)

Start a download (`curl -o /dev/null <URL of a large file>`). Open `ssh` to a local host in a second window. Capture at the router.

```zsh
sudo launchctl kill SIGKILL system/app.ombra.mac.daemon
sleep 90                                          # 3 short runs in one boot start the recovery mode
sudo launchctl kill SIGTERM system/app.ombra.mac.daemon
```

Pass: no packet on `en0`. The tunnel is back. The open `ssh` to the local host stays.

### T6: DNS (Must)

Connect. In a second window, keep `sudo tcpdump -ni $IFACE 'port 53 or port 853'` running during all of this test.

```zsh
scutil --dns | sed -n '/resolver #1/,/resolver #2/p'   # a DNS address of the tunnel (10.64.0.x, with a block list 100.64.0.x)
dscacheutil -q host -a name example.org
dig example.org | grep SERVER
ping -c 3 example.org
curl -6 --connect-timeout 5 -sS -o /dev/null https://example.org && echo 'IPv6 works'
```

Then turn on each block list in turn (Settings > "DNS Settings") and look up a name that it must block. Then remove the lock by hand.
Run both commands on one line, because the service puts the rules back within 5 s:

```zsh
sudo pfctl -a $ANCHOR -F all; dig example.org | grep SERVER
```

Pass: our server first. No port 53 on `en0`. Record if IPv6 works, and port 53 without the lock.

### T7: network changes and sleep (Must)

1. Wi-Fi to another Wi-Fi. Wi-Fi to Ethernet.
2. Sleep for 30 minutes (`pmset sleepnow`). Then one night.
3. On a test router, directly after a connect, drop the relay for 30 s:

   ```sh
   iptables -I FORWARD -d "$RELAY" -j DROP; sleep 30; iptables -D FORWARD -d "$RELAY" -j DROP
   ```

After each step:

```zsh
sudo pfctl -a $ANCHOR -s labels | awk '$1 == "ombra-loop" { print "loop packets:", $3 }'
```

Pass: the tunnel is back in seconds, the exit address stays with Stealth as a rule (look with "Check my Connection"), no leak at the
router, `ombra-loop` stays 0. In the 30 s the leak lock line stays "Leak lock on".

For the sleep of step 2 (core patch P65, PF-38), with `ping 1.1.1.1` in a terminal before the sleep: record the time from the open
lid to the first answer, after 10 minutes of sleep and after more than 20 minutes. After more than 20 minutes without a wake, the
detailed log must have the line `Gd4mWq8Z` at the wake, and the connect must start in the same second. After 10 minutes the
tunnel must come back with no new connect, if the relay still has it. If the line `Gd4mWq8Z` comes and the old tunnel would still
work (a ping from another device shows the same exit address a moment before), record it: then the limit is too short.

For the fixed address of the QUIC socket (core patch P74, DESIGN §16.9), after a connect on each network of step 1 and after
each wake of step 2. No root is necessary:

```zsh
netstat -anv -p udp | grep app.ombra.mac      # the fourth column is the local address of the tunnel socket
```

Pass: the local address is an address of this Mac with a port, and not `*` with a port. The column after it, the peer, is `*.*`.
The leak lock line stays "Leak lock on" (the test "own packets" of DESIGN §5.7.6 sends from the same kind of socket). A local
address `*` is no fault by itself: the kernel told no address for the interface at that moment.

`ombrad.log` has only the ID of a warning or an error of the core. So the two lines of the core for this socket are only in
the detailed log ("Keep detailed logs" in Settings): `Bf6pWz2R` with `fixed_address=true` for each new socket, and `Hn4dQs7V`
for each move that the core made by itself, after a change of the address that the daemon did not tell. Record each one:

```zsh
sudo grep -c 'Hn4dQs7V' "/Library/Application Support/Ombra/detailed.log"
```

### T8: a new Wi-Fi while connected (Record)

Run `ping 1.1.1.1` and join another Wi-Fi.

Record: the time to the first handshake (until `ping` answers again). With the fixed address (P74), the packets of the old
socket stop at the change, until the daemon tells the new network or the core sees the new address (1 s at most).

### T9: devices of the local network (Must for default mode)

Try AirDrop, AirPlay, Handoff, a printer, a file server share that was open before the connect, a media server that apps find by
themselves, iMessage, FaceTime and the App Store:

1. In default mode.
2. With "Allow local network access" off.
3. In strict mode.

Pass: in default mode all work, and the open file server does not disconnect. For 2 and 3: a list of what stops.

### T10: another program turns pf off (Must)

This test also turns `pf` off for other programs. Restart the Mac after the test.

1. (a) While connected:

   ```zsh
   sudo pfctl -d; sleep 10; sudo pfctl -s info | head -1        # "Status: Enabled"
   ```

2. (b) Run this for one minute, in default mode, and then connect again. Do the same in strict mode.

   ```zsh
   for i in {1..60}; do sudo pfctl -d; sleep 1; done
   ```

Pass: (a) repaired in 10 s. (b) Default: "Routing only", the internet works, a connect works. Strict: the connect fails with "Strict
mode is on, and the leak lock does not work." (`lockFailed`). After the loop, "Leak lock on" comes back by itself.

### T11: speed, CPU, ping and memory (Record)

Lock on. Change one value for each series (protocol, padding, MTU). Use your own `iperf3` server if you can.

```zsh
pid=$(launchctl print system/app.ombra.mac.daemon | awk '$1 == "pid" {print $3}')
iperf3 -c "$SERVER" -P 4          # SERVER is your iperf3 server. Upload at full speed; add -R for download, -b 500M for 500 Mbit/s
ping -c 30 1.1.1.1                 # idle, and during a transfer
ps -o cputime= -p $pid             # before and after 1 GB
footprint -p Ombra                 # after the start, with the menu open, 1 minute after the window closes
sudo footprint $pid
sudo powermetrics --samplers tasks -i 600000 -n 1 | grep -iE '^name|ombra'   # wakeups in 10 idle minutes
```

Measure the wakeups connected and disconnected. Also copy a large file to a file server with the VPN on and off.

Before core patch C2 (the connected QUIC socket) goes on again (PF-32): 5 full uploads in turn on Wi-Fi, with the feature
`"connected-udp"` in `daemon/Cargo.toml` and without it. Record the speed, the CPU time for 1 GB, the ping during the upload, and the
numbers `flow control` and `early` of `netstat -qq -I en0`.
The LAN lab of the Ombra repo makes this comparison first, without the real relay and with the home server as the far end:
`LAB_REPEATS=1 LAB_FEATURES=connected-udp scripts/lab.zsh ab -r HEAD 5 lab::bench::bench_padding` there (`docs/research/measure.md`
of that repo). It has no utun and no `pf`, so it does not replace the test with the app.
Its first result (2026-12-27, PF-37): at the fixed rates the client needs 21 to 43 % less CPU with the connected socket, and the ping
during a full upload is the same. But in that run the counters `flow control` and `early` of `netstat -qq -I en0` did not change:
the far end was the limit, not the queue of the Mac. So the question of PF-32 is still open, and this test with the app decides.

The limit of the window on a link whose rate changes (core patch P64, PF-36). It is off. For this test, build one package with
`"delay-cap-dips"` in the features of the core in `daemon/Cargo.toml` and one without it. Then 60 s of upload on Wi-Fi with
`ping -i 0.2 -c 300 1.1.1.1` beside it, 5 runs for each package in turn (`scripts/bench.zsh ab` of the Ombra repo does it). Record the
speed and the ping p50 and p95 during the upload. The lab model gives 30 ms in place of 41 to 48 ms on a link of 300 Mbit/s with
dips, with the same rate, and 24 % less rate on a link with a random delay of up to 30 ms. So do the same on the worst link that you
use, for example a phone as the modem. The feature can go on only if no link loses rate.

The line behind the queues of the kernel (PF-34, PF-35): on an uplink of 50 Mbit/s or less (a phone as the modem, or a limit in the
router), 60 s of upload with `ping -i 0.2 -c 300 1.1.1.1` beside it, 5 runs. Record the speed and the ping p50 and p95, idle and during
the upload. After it, `ombrad.log` must have no line with `UTUN_OPT_MAX_PENDING_PACKETS`: the kernel took each new limit. On a fast
uplink, compare 16 and 64 as `MAX_PENDING` in `daemon/src/sys/utun.rs`: speed, CPU time for 1 GB and ping.

Against the official app: the same city, the same time, 5 or more runs in turn, one app connected at a time. Record download, upload,
ping under load, and the CPU time of `ombrad` against the official extension for 1 GB. Before each run of the official app, choose
"Quit and Disconnect" in Ombra and check that `sudo pfctl -a $ANCHOR -s rules` shows no rule.

After a crash of the service (HP-2): with "Share Mac Analytics" off, end the service one time with `sudo kill -ABRT $pid` while
logged in, and search the new report in `/Library/Logs/DiagnosticReports` for the 20 digits of the account number
(`sudo grep -c "$NUMBER" <file>`, with the number typed and not in the history of the shell). Record 0 or not 0.

Pass: numbers. No speed text goes into the README before this comparison.

### T13: the handshake with the relay (Record)

One connect with Stealth and one with TCP/TLS, each with a capture:

```zsh
sudo tcpdump -ni $IFACE -w /tmp/ombra-t13.pcap host "$RELAY"    # RELAY is the "Relay address" of Location. End with Control-C
```

In Wireshark, filter `tls.handshake.type == 2` and read the group of the key share. Then `sudo rm /tmp/ombra-t13.pcap`.

Pass: the group `0x11EC` in both ServerHello messages (core patch C1). With X25519 the relay does not have the new group: the tunnel is
good, but the texts about a post-quantum handshake must change.

### T14: the ways back to the internet (Must)

1. Connect. Run `--cleanup` while the service runs, then while it is stopped. The internet must work after each one:

   ```zsh
   sudo /Library/PrivilegedHelperTools/app.ombra.mac.daemon --cleanup
   sudo launchctl bootout system/app.ombra.mac.daemon
   sudo /Library/PrivilegedHelperTools/app.ombra.mac.daemon --cleanup
   sudo launchctl bootstrap system /Library/LaunchDaemons/app.ombra.mac.daemon.plist
   ```

2. Connect. Turn off the service in Login Items. Restart. Then turn it on again.
3. Connect. Move the app to the Trash. Restart. Then put it back.
4. Log out in Ombra. Then look for a number in the folder of the service:

   ```zsh
   sudo grep -rlwE '[0-9]{20}' "/Library/Application Support/Ombra" || echo 'no number'
   ```

5. Log in. Then stop each write in the folder of the core, and log out:

   ```zsh
   sudo chflags uchg "/Library/Application Support/Ombra/core"
   ```

   The page Log In must say that the number can still be on this Mac. Then run the command below, press "Log out" there, and do step 4
   again: `no number`.

   ```zsh
   sudo chflags nouchg "/Library/Application Support/Ombra/core"
   ```

Pass: the internet is back each time. The texts of the app are correct. The folder has no number after a log out that worked.

### T15: a new package while connected (Must)

The second package needs a higher `CFBundleVersion` in `Resources/Info.plist`. Do not commit it.

1. Connect. Keep the app open. Install the new package with `scripts/install.zsh <package> <sha256>`.
2. Connect. Then make the folder that stops an install, and install again:

   ```zsh
   sudo mkdir /Applications/Ombra.localized
   scripts/install.zsh build/Ombra-0.1.3.pkg "$(shasum -a 256 build/Ombra-0.1.3.pkg | cut -d' ' -f1)"     # the install must fail
   sudo rmdir /Applications/Ombra.localized
   ```

Pass: the tunnel is back without a click. The failed install does not stop the tunnel. The old app shows "Ombra was updated."

### T16: copies of the app and other users (Must)

```zsh
cp -R /Applications/Ombra.app /tmp/Ombra-signed.app
codesign --force --sign - --identifier app.ombra.mac.copy /tmp/Ombra-signed.app
cp -R /Applications/Ombra.app /tmp/Ombra-key.app
/usr/libexec/PlistBuddy -c 'Add :OmbraTest string x' /tmp/Ombra-key.app/Contents/Info.plist
pkill -x Ombra; open /tmp/Ombra-signed.app      # "No answer from the Ombra service"
pkill -x Ombra; open /tmp/Ombra-key.app         # it shows one alert and ends
rm -rf /tmp/Ombra-signed.app /tmp/Ombra-key.app
```

Then, while connected, use a second user and the guest user at the screen (fast user switching).

Then log in to Ombra as the guest, with the account of T28. End the guest session, and start a new one. macOS can give both sessions the
same user ID. Record if the new guest sees the number.

Pass: the copies are refused. The VPN stays, and the user at the screen can stop it. The other users see no number, no payment page
and no "Delete Account".

With "Keep detailed logs" on (HP-1): as the second user, the switch in Help is off with its reason, "Save Diagnostics…" has no check
box, and the saved file has no address and no place.

### T17: the DNS keys come back (Must)

```zsh
sudo killall configd; sleep 1; printf 'list State:/Network/Service/6F6D6272-616D-4163-8A6E-6F6D62726164/.*\n' | scutil
```

Pass: the DNS keys are back in about 1 s (the list has the keys `IPv4`, `IPv6` and `DNS`).

### T18: DHCP with the lock on (Must)

```zsh
ipconfig getpacket $IFACE | grep lease_time                  # seconds, in hexadecimal
ipconfig getifaddr $IFACE                                    # the address before
sudo pfctl -a $ANCHOR -s labels | grep '^ombra-dhcp'         # column 3 is the packets
```

Stay connected for more than half of the lease time, on the same network and with the same settings. Then keep the Mac idle for 10
minutes and send it a push message (for example an iMessage).

Pass: the address stays, both `ombra-dhcp` counters go up. If not: remove `user 0` from the DHCP rules and add the gap to DESIGN §9.4.

### T19: Homebrew install, upgrade and uninstall (Must)

Make two packages (T15). Make a local tap, copy `packaging/ombra.rb.in` to it as `Casks/ombra.rb`, and fill in the version, the
SHA-256 and a `file://` URL:

```zsh
brew tap-new --no-git ombra-test/local
tap="$(brew --repository ombra-test/local)"; mkdir -p "$tap/Casks"
cp packaging/ombra.rb.in "$tap/Casks/ombra.rb"      # then fill it in
brew install --cask ombra-test/local/ombra
# Connect. Put the second version into the cask. Then:
brew upgrade --cask ombra-test/local/ombra
brew uninstall --cask ombra            # while connected. Then restart
brew install --cask ombra-test/local/ombra
brew uninstall --zap --cask ombra
brew untap ombra-test/local
ls -ld /Applications/Ombra.app /Library/PrivilegedHelperTools/app.ombra.mac.daemon{,.new} \
  /Library/LaunchDaemons/app.ombra.mac.daemon.plist "/Library/Application Support/Ombra"    # each: No such file
```

Keep a capture at the router during the upgrade.

Pass: no leak in the upgrade, the tunnel is back, the internet is back after the restart and after `--zap`, no file of DESIGN §13.2
is left.

### T20: a network with a sign-in page (Record)

1. Join the network new. Then, another time, wake the Mac with an old session.
2. Connect. After the hint, choose "Disconnect to Sign In" and open `http://captive.apple.com`.
3. Connect again. Remove only the lock while you join again, and look for the sign-in window of macOS:

   ```zsh
   networksetup -setairportpower $IFACE off; networksetup -setairportpower $IFACE on
   for i in {1..20}; do sudo pfctl -a $ANCHOR -F all; sleep 1; done
   ```

Record: the time to the hint. Does the page open after Disconnect? Does the macOS window open if only the lock opens (O-12)?

### T21: other VPN apps (Must)

1. Connect Ombra, then connect the official Obscura app. Then the other order.
2. Use Tailscale or a WireGuard device in default mode and in strict mode. `scutil --nwi` shows which interface is first.

Pass: the text and the notification show. No "protected" with a false resolver. Tailscale works in default mode.

### T22: hostile routes from a router (Must for part a)

A test router sends DHCP option 121 and a router advertisement with a DNS server. OpenWrt, for option 121:

```sh
uci add_list dhcp.lan.dhcp_option="121,0.0.0.0/1,$ROUTER,128.0.0.0/1,$ROUTER,1.1.1.1/32,$ROUTER"     # ROUTER is the LAN address of the router
uci commit dhcp && service dnsmasq restart
```

Join the network again and connect. `route -n get 1.1.1.1 | grep interface` must show a `utun`. Remove the option after the test.

1. (a) With the lock: `curl -sS -o /dev/null https://1.1.1.1; dig example.org`.
2. (b) Remove the lock by hand (`sudo pfctl -a $ANCHOR -F all`), run `route -n monitor` in a second window, and change the exit.

Pass: (a) the router sees only the relay, DHCP and local traffic. (b) Record what leaves, for the README.

### T23: virtual machines, containers, Internet Sharing (Record)

On the Mac, then in a guest with shared network, in a container, and on a device that uses Internet Sharing:

```sh
curl -sS https://1.1.1.1/cdn-cgi/trace | grep '^ip='
docker run --rm curlimages/curl -sS https://1.1.1.1/cdn-cgi/trace | grep '^ip='     # a container
```

Record only "exit address", "real address" or "no connection".

Pass: it works with the exit address. If not: the README says it. If it shows the real address: a fault of the lock.

### T24: the app (Must)

1. Do each row of UI part 2.2 and 2.3 (`docs/research/ui-concept.md`).
2. Command-Q must only close the window. Test it also after you give "Quit and Disconnect" the key Command-Q:

   ```zsh
   defaults write app.ombra.mac NSUserKeyEquivalents -dict "Quit and Disconnect" "@q"
   pkill -x Ombra; open -a Ombra
   defaults delete app.ombra.mac NSUserKeyEquivalents
   ```

3. Turn off the menu bar icon in System Settings > Menu Bar, then open Ombra from Finder.
4. A start at login: no window.
5. The largest text size (System Settings > Accessibility > Display).
6. Hold Command-Return in the window: it must send one command only.
7. Look at the icon and the menu.
8. Close the window, then "Save Diagnostics…" from the menu.
9. Open and close "Advanced" (Settings) and "Speed test tips" (Help): with a click, with the keyboard and with VoiceOver.
10. Look at the section Location: is there a hard line or a band behind a title, before you scroll, while the list moves, and in a
    search? Since build 10 the titles are rows of the list, so there must be none. Use the arrow keys from the first row to the last
    one: the selection must go over each title to the next place. Click a place in light mode: its name must stay dark.
11. Change the size and the place of the window. Choose "Quit and Disconnect", then open Ombra again.
12. The layout of UI part 0, which no agent could run with the service:
    - Open the window after the first install of this package: it has the first size (920 x 700), not the size of an older
      layout. Make it as small as it goes. On each of the four tabs, the tabs and the round button stay in the toolbar, and
      Connection shows its two columns with no part below the edge.
    - Do it again with an account that has 10 days or less: the tab is "Account •", and Connection has the words.
    - Connection: click the large control while off. It connects to the exit that the route card shows. Click it again: it
      disconnects. While it connects, a part of a ring turns around it.
    - Location: Command-F, type a city, Return connects to the first result, Escape clears the field. Go through the list with
      the arrow keys: the selected row has the colour of the app, and Return chooses it.
    - Location: the list has one row for each country. Click the arrow of a country: its cities show. Click the pin of a city:
      the city comes to "Pinned". Click a country: Ombra connects to a city of it. Right and Left open and close the rows.
    - Settings: open each of the five pages and go back with "Settings" at its top and with Escape. "Help" and "About Ombra"
      open, and "Settings" at their top goes back.
    - The menu of the menu bar icon has no "Live Usage".
    - Reduce Motion, Reduce Transparency and Increase Contrast (System Settings > Accessibility): each text can be read, and
      the ring does not turn.

Pass: as in the tables. Command-Q never disconnects. The file is there and no window opened. Step 9 works in each of the three ways.
After step 11 the window has the same size and place. In step 12 nothing leaves the toolbar, and each page of Settings opens and
closes.

### T25: DNS profiles (Must)

With a DNS profile (for example NextDNS) and without one: choose "Use installed custom system DNS profile", then "Use Obscura DNS"
with the profile. Capture port 53 and 853 at the router.

```zsh
scutil --dns | sed -n '/resolver #1/,/resolver #2/p'
dscacheutil -q host -a name example.org
```

Pass: record who answers, and port 53 at the router. No plain DNS at the router.

### T26: Speed mode (Must)

Choose "Speed" and connect on two networks. Then end a connection in three ways: Disconnect; a crash and then Disconnect; a log
out. After each one, look at the list of configurations on the web page (Account > "Manage Configurations"). The command for the
crash:

```zsh
sudo launchctl kill SIGKILL system/app.ombra.mac.daemon
```

Pass: it connects, and no tunnel is left.

### T27: Touch ID, notifications and the login item (Must)

Use the signed app. The owner makes the identity one time and keeps a backup of `~/.config/ombra-mac/`:

```zsh
scripts/make-signing-identity.zsh
SIGNED=1 scripts/build.zsh
scripts/install.zsh build/Ombra-0.1.3.pkg "$(shasum -a 256 build/Ombra-0.1.3.pkg | cut -d' ' -f1)"
```

1. Account: "Show", "Copy", "Manage Payments". Cancel one prompt. Show the number, then click another app.
2. "Automatic connect failed": "Automatically connect at launch" on, another VPN on, then quit and open Ombra. The question of macOS
   for the permission must come at this first notification, and not at the first start of Ombra.
3. "Ombra tunnel stopped": connect Ombra, then connect another VPN.
4. "Launch Ombra at login": log out of macOS and log in.
5. A program without rights must not turn Touch ID off (AN-1). Do this step only with an account that you can lose, for example the one
   of T28. Choose "Quit and Disconnect", then start Ombra in a sandbox that stops the prompt:

   ```zsh
   sandbox-exec -p '(version 1)(allow default)(deny mach-lookup (global-name-regex #"^com\.apple\.CoreAuthentication"))' \
     /Applications/Ombra.app/Contents/MacOS/Ombra
   ```

   "Show" and "Delete Account" must give an error. No number shows, and the account stays.
6. Install a newer signed build and do the steps 1 to 4 again.

Pass: they work, or the other way of DESIGN §6.17 shows. After a cancel nothing opens, and the number hides. Step 5 gives the error two
times.

### T28: the account (Must)

Start without a login. Delete only the account that this test makes.

1. "Create an Account" with the referral switch on. "Copy Account Number". Wait 60 s: the check mark of "I saved my account number"
   goes off.
2. Press Command-A, then Command-C. Then look at the types on the clipboard, and after 60 s at its size:

   ```zsh
   osascript -e 'clipboard info'
   swift -e 'import AppKit; print(NSPasteboard.general.types ?? [])'    # the marks for secrets
   sleep 60; pbpaste | wc -c                                             # 0
   ```

   Look also at the clipboard history of macOS, if it is on: record if it keeps the number.

3. Pay. Record the time until the account is active. Click on the Ombra window.
4. Log out, log in, "Delete Account".
5. Save diagnostics to the Desktop. Then:

   ```zsh
   grep -cE '([0-9][ -]*){20}' ~/Desktop/'Ombra Diagnostics.txt'          # 0
   ```

Pass: each page of UI part 7 and G5. The clipboard has the marks and is empty after 60 s. After the payment the page ends by itself.
The number is in no diagnostics file.

### T29: hosting providers (Must)

The names come from a table in the core, and nobody compared it with the real servers yet. A server whose company is not known fits no
rule.

1. Open Settings > "Hosting Providers". Look at both lists: they must have companies. Record how many relays and servers have "no known
   provider".
2. Turn on "Different providers for entry and exit". Connect with Stealth, then with Speed.
3. Exclude the company of the exit in use. Ombra must connect again to an exit of another company, or ask before it changes your
   location.
4. Turn all rules off at the end.

Pass: it connects with both protocols, and the route card shows two different companies in step 2. If Ombra says "Ombra got no server
that your hosting provider rules allow.", the table does not know the relay or the Speed endpoint: record it.

## Platform assumptions (DESIGN §15)

A wrong assumption has a behaviour at run time (DESIGN §6.17). This table has the change of the design. If the log and the tests do
not explain a fault, write a small root test for the one step that is necessary. The root probe of M0 is deleted (N11).

| ID | Assumption | A fault shows in | Change of the design |
|---|---|---|---|
| P1 | `utun`: unit 0, MTU, addresses, header, 64 waiting packets | Log: `connect of the utun`, `UTUN_OPT_MAX_PENDING_PACKETS`, `SIOCAIFADDR` | Only the option fails: remove it, one packet for each wakeup. Else there is no VPN |
| P2 | The kernel evaluates our anchor. The group rule matches TCP and UDP. The texts of `-E`, `-s rules`, `-s nat` and `-s labels` and both sysctls are as in the parsers. DHCP rules, fragments | T1, T2, T18. Log: `self-test`, `format of pfctl`, `filter state`, `probe_own` | Group: use a table of relay and API addresses, loaded before the tunnel becomes active. Then each program can reach these addresses outside the tunnel, and §9.4 must say it. A text is different: correct the parser. Sysctls do not change: the lock cannot stop new user-space flows, so "protected" goes away from all texts |
| P3 | `pfctl -f /etc/pf.conf` keeps our rules | T2, T3 | An own line in `/etc/pf.conf`, or a check each second in the first minute after a boot |
| P4 | The four `/1` routes and the host route win over foreign ones with the same prefix. The scoped route stays. Two devices at one time work, and no old address stays after Replace | T5, T7, T22. Log: `route_add`, `limit of route repairs` | Scoped lookup: add a scoped default route and keep it current, as Mullvad does (about 80 lines). Two devices fail: close the old one first, and §9.4 item 2 names the gap for each connect |
| P5 | Our DNS service answers first, the bound socket keeps its route, `ombra-loop` and `ombra-src` count, keys are repaired without a loop | T6, T17. `dnsFailed`, `noRelay` | DNS: the variants without `InterfaceName`, with `PrefixLength` 125, with `SupplementalMatchOrders`. If each fails: the Mullvad method, which changes the DNS of each service and needs a backup file (about 250 lines). Old names answer: §5.6, last point |
| P6 | After `kill -9`: device, routes and keys are gone, the rules stay | T5 | Keys stay: remove them at the start (15 lines). Rules go away: §1.1 loses its row about a crash |
| P7 | The number of old user-space flows goes down to 0 | T4, with `sysctl net.necp.nexus_flow_count` before and after the connect | §6.11 and D6 |
| P8 | All root calls work in the sandbox profile, also `/dev/pf` in the child, which the daemon starts with `fork` and `execve` | First install, step 6. Log: `EPERM` (code 1) at a step, `pfctl` lines after the start, or recovery mode | Add the narrowest rule. `/dev/pf` does not work in the child: the fallback of §9.3 |

## Not tested by agents (DESIGN §14.5)

Each action with root, each real relay, login, account creation, speed on a real link, sleep, network change, the installed package,
Touch ID, notifications, and the look of the signed app on the screen of the owner. Each report must name these parts as not tested.
