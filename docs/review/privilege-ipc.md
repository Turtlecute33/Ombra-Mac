# Review: privilege and IPC

Checked: the install, the file layout, the launchd job, the XPC pin, the commands, the Seatbelt profile, `--cleanup` and the uninstaller, against `docs/DESIGN.md` of 2026-12-23, the research, the 27.3 SDK headers and Homebrew 7.0.22.
Method: reading, and small programs as a normal user on macOS 27.3.1. "Test" means such a program. Nothing ran as root, and no launchd job was made. Line numbers "DESIGN:n" are from that version.

### PI-1 [high] [open-probe] `pfctl` without a sandbox lets an attacker in the daemon read files of the user
PROBLEM: §5.7.1 cost 2 (DESIGN:346) says that `pfctl` outside the sandbox "gives no new power". §9.1 (DESIGN:728) says that such an attacker "cannot read the home folder". Both are wrong.
- `pfctl -vnf <file>` prints each `name = value` line of any file, because it reads the line as a macro. Lines that it cannot parse give only an error, and it continues.
- Test: the profile of §9.3, text copied from the design, then `/sbin/pfctl -vnf secret.txt` with a file outside `STATE`. The output had `aws_secret_access_key = "…"`, `TOKEN = "…"` and `password = "…"`. A direct open of a file outside `STATE` was denied in the same profile.
- As root, this reads credential files, `.env` files and settings of each user. macOS privacy protection (TCC) probably still covers folders such as Documents (not tested).
- The design keeps `no-sandbox` because `pfctl` needs `/dev/pf`. This is not a reason: the design itself says that the daemon can open the firewall through `pfctl` in both cases.

FIX: Let `pfctl` inherit the profile. In §9.3 replace the last rule with:
```scheme
(allow process-exec (literal "/sbin/pfctl"))
(allow file-read* (literal "/"))
(allow file-read* file-write-data file-ioctl (literal "/dev/pf"))
(allow file-read* (literal "/private/etc/pf.conf") (subpath "/private/etc/pf.anchors"))
```
Test without root: with these rules `pfctl -o none -nvf -` and `pfctl -nf /etc/pf.conf` give exit 0, and `pfctl -vnf secret.txt` gives "Operation not permitted". The import of `system.sb` (MP-15) is not necessary: the only denied operation was `file-read-data /`.
Correct the texts of §5.7.1 (costs 1 and 2) and the comment in the profile.
Fallback, if `/dev/pf` does not work under the profile: keep `no-sandbox`, and write in §9.1 and §9.4 that this attacker can read settings files of the user.

VERIFY: Profile test in `test.zsh`: `pfctl -vnf` on a file outside `STATE` fails. P8: `-E`, `-X`, `-F states`, `-s info`, `-s labels` and an anchor load work as root under the inherited profile.

RESOLUTION: §5.7.1, §9.1 and §9.3: `pfctl` inherits the profile. A new test found that the rules also need `/private/etc/protocols`, else `pfctl` does not know `udp`. P8 proves `/dev/pf` in the child as root. The fallback and its text are in §9.3.

### PI-2 [high] [fixed] Root scripts in zsh run `~/.zshenv` as root
PROBLEM: §13.3 lists zsh scripts, and `install.zsh`, `uninstall.zsh` and `root-probe.zsh` need `sudo`. §13.1 does not give the language of `preinstall` and `postinstall`.
- `#!/bin/zsh` always reads `$HOME/.zshenv`. Test: a script with `#!/bin/zsh` ran the `.zshenv` of a test `HOME`. The same script with `#!/bin/zsh -f`, and a `#!/bin/sh` script, did not.
- The default `sudoers` of macOS keeps `HOME` (community sources; the file is not readable without root). Homebrew runs `installer` with `sudo -E` (`system_command.rb:382`), so it also asks to keep the environment.
- Thus each process of the user can write `~/.zshenv` and get root at the next `sudo` script. This is the class of [CVE-2024-27822](https://khronokernel.com/macos/2024/06/03/CVE-2024-27822.html): package scripts with a zsh shebang ran `~/.zshenv` as root. Apple corrected Installer in macOS 14.5. This does not cover our own `sudo` scripts.

FIX: Add to §13.3:
1. `preinstall` and `postinstall` are `#!/bin/sh`, set `PATH=/usr/bin:/bin:/usr/sbin:/sbin`, and use absolute paths.
2. No zsh script runs as root. The scripts run as the user and call `sudo` only for single system programs with absolute paths.
3. A script that must run as root (the clean-up part of the probe) starts with `#!/bin/zsh -f`, and stops if `HOME` is not the home of root.

VERIFY: `test.zsh` reads the first line of each package script and searches `scripts/` for `sudo` with a path of the repo. P10: a `.zshenv` that writes a marker file does not run during the install of the test package.

RESOLUTION: §13.3, "Rules for root". P10 has the `.zshenv` test.

### PI-3 [high] [fixed] `brew upgrade` opens the lock and forgets the wish of the user
PROBLEM: §6.9 (DESIGN:555) and D8 accept that `brew upgrade` runs `--cleanup`. This deletes `wanted` and all rules. It breaks F5 ("until the user disconnects") and goal 1.
- Many users run `brew upgrade` for all packages at once. The lock then opens without a question. After the upgrade all traffic uses the normal network until the user sees the icon.
- Homebrew cannot help: it skips only `signal` at an upgrade (`abstract_uninstall.rb`, `UPGRADE_REINSTALL_SKIP_DIRECTIVES`), and `uninstall_script` does not tell the script that this is an upgrade.
- D8 compares only "opens" with "keeps the rules". A third way is cheap.

FIX: The cask calls `--cleanup --package`. It does the same steps, but if `wanted` was on, it first writes a file `relock` with the boot session UUID and the time. `postinstall` makes `wanted` again before `launchctl bootstrap`, if `relock` is from this boot and less than 10 minutes old. It always deletes `relock`. The open time is then the seconds of the install, not "until the user looks".
- For a real uninstall the file has no effect, because no daemon and no `postinstall` read it.
- §5.2 step 1 and MP-29 permit only `--cleanup`: add this one form. The recovery command of the user stays `--cleanup` and never writes `relock`.
- Change §6.9, §6.10, D8 and the README text. The README must still name the open seconds.

VERIFY: Unit test of `cleanup` with and without `wanted`. Owner test T15 also with `brew upgrade` from a local tap: the Mac is locked again without a click, and the open time is written down.

RESOLUTION: §6.9, D8. The problem is fixed in another way: the cask runs no `--cleanup`. Reason against the marker file: some open seconds are sufficient for user-space flows that `pf` does not see later (MT-39). The marker file is the alternative in D8.

### PI-4 [medium] [fixed] A changed copy of the app passes the pin and accepts selectors from Apple events
PROBLEM: §2.2 (DESIGN:78) and §7.3 use the lightweight `cdhash` pin. MP-26 says that a changed `Info.plist` is "harmless for a SwiftUI app without nib files". This is wrong.
- Test: a SwiftUI app with `NSApplicationDelegateAdaptor`, hardened runtime, no nib. The copy had two new keys (`NSAppleScriptEnabled`, `OSAScriptingDefinition`) and one file `evil.sdef`. Both had the same `cdhash`. In the copy, an Apple event with a free code called `terminate:` in the process. In the original, the event gave error -1708.
- An `.sdef` file can name any method and key path of the objects below `NSApp`. So §8.3 ("no AppleScript") does not hold for the copy. The way from there to the Disconnect button is not tested.
- Limit: a sender in another process probably needs the Automation permission for the copy. The test sent the event inside the process. A `GURL` event (the type of `open`) did not reach the definition.
- §9.1 says that a process of the same user "cannot send commands". The exact claim is: "cannot send its own messages".

FIX: Add to §8: before the app starts SwiftUI and opens the XPC session, `main` compares `Bundle.main.infoDictionary` with a list of permitted key names that is compiled into the program. An unknown key ends the app. The pin protects this code, because it is part of the `cdhash`. In the test, the dictionary in memory showed both new keys. Read the dictionary in memory, not the file: an attacker can change the file back after the start. No key that names a class, a nib, a storyboard or a script file may be in the list. About 10 lines.
The string form `cdhash H"…"` also refuses the copy (MP-24), but it adds two Mach lookups to the root process. Do not use it for this.
Correct the row of §9.1.

VERIFY: Build check: the list is equal to the keys of `Resources/Info.plist` plus the keys that macOS adds. Owner test T16: a copy with one more key ends before it connects.

RESOLUTION: §8.2 `BundleCheck`, §9.1, §13.4, T16.

### PI-5 [medium] [fixed] The daemon cannot stop a `pfctl` that hangs
PROBLEM: §5.7.1 says "Limit: 5 s, then kill and error". The profile of §9.3 has no `signal` rule.
- Test: under the profile, `kill(child, SIGKILL)` for a waiting `pfctl` gave `EPERM`. The result was the same when `pfctl` inherits the profile.
- The main thread then waits for the child and does nothing else. It cannot answer `disconnect`, cannot do the self-test, and cannot apply a config.

FIX: Add `(allow signal (target children))` to §9.3. Test: `kill` then works, with and without `no-sandbox`. Also say in §5.7.1 that the wait for the child has a limit after the kill, and that a failed kill is an error in the log and not a longer wait.

VERIFY: Profile test in `test.zsh`: a sandboxed helper starts `pfctl -nf -` with an open pipe and kills it. P8 repeats it as root.

RESOLUTION: §9.3 (`signal` rule) and §5.7.1 (limit after the kill). Tested again with the full profile.

### PI-6 [medium] [fixed] Files are opened before the sandbox, and links in the state folder are not refused
PROBLEM: §5.2 opens the lock file and the log (steps 4 and 5) and writes `pf-token` (step 6) before the sandbox (step 7). §5.9 refuses a link only for the folder itself.
- An attacker who controls the daemon in the sandbox can write in `STATE`. Test: under the profile, `symlink("/etc/hosts", STATE/ln)` and `chmod(STATE, 0755)` work.
- The attacker replaces `ombrad.log` with a link to a system file and ends the process. launchd starts the daemon again. Step 5 then opens and appends to that file as root, outside the sandbox. The same is possible with `--cleanup`, which has no sandbox.
- So a fault that the sandbox must hold can damage system files.

FIX:
1. §5.9: open each file relative to the descriptor of the folder with `openat`, `O_NOFOLLOW` and `O_CLOEXEC`. A temporary file also gets `O_EXCL`. After the open, check with `fstat`: normal file, owner root, one link.
2. §5.2: move the log start after the sandbox. Keep the few earlier messages in memory.
3. §9.3: add `(deny file-write-create (vnode-type SYMLINK))` and `(deny file-write-mode file-write-owner file-write-acl (literal (param "STATE")))`. Test: create, write, `fsync`, record lock and `rename` still work. The link and the mode change of the folder are denied.

VERIFY: Unit tests in `files`: a link in place of each file of §5.9 gives an error and does not touch the target. Profile test for point 3.

RESOLUTION: §5.9 "Safe open", §5.2 step 7, and the two `deny` rules of §9.3. Tested again with the full profile.

### PI-7 [medium] [fixed] A wrong mode of the state folder leaves the Mac open at boot
PROBLEM: §5.2 step 4 stops the daemon if owner or mode of the folder are not `root` and 0700. The lock comes later, in step 6. After a restart there are no rules. If the mode is 0755, the daemon ends each 10 s, no lock is loaded, and all traffic leaves the Mac.
- This contradicts §5.9: "`wanted` cannot be read for another reason than not found: treat it as on".
- A restored backup, a migration or a `chmod -R` by an administrator can cause it. The app then shows only `mismatch` with "Ombra was updated".

FIX: Rule for §5.2: "No check may end the daemon before the lock decision." In step 4:
- The folder is a real folder of root with a wrong mode: set 0700, write a log line, and continue.
- The folder is a link or has another owner: do not trust its content. Load the lock with no tunnel part, then stop with status 1.
- The folder is absent: the wish is off.
- Another process has the record lock: stop, because that process owns the rules.

VERIFY: Unit tests with `FakeSystem` for the four cases. The call list must have `pf_load` before the end in the second case. Owner: `sudo chmod 755` on the folder with the lock on, then restart. T1 passes.

RESOLUTION: §5.2, table of step 3. A link or another owner gives recovery mode and not an exit, so that Disconnect works (OR-1).

### PI-8 [medium] [fixed] Four copies of the app, also from another user, take all connections
PROBLEM: §7.6 permits 4 peers. §7.3 checks the console user only for each message, not at the connection.
- Each copy of the signed app passes the pin (MP-26). Another local user can start the program, for example through a remote login (not tested). Its messages get `notAllowed`, but its connection stays and uses one of the 4 places.
- Four such processes keep the app of the owner out. The app then shows `mismatch`, and the user cannot disconnect without `sudo`.
- The design also has no check for a push. After a fast user switch, the app of the first user is still registered and gets the state, the exit city and the account dates of the session of the second user.

FIX: In §7.3 and §7.6:
1. At a new peer: compare `xpc_connection_get_euid` with the owner of `/dev/console`. If they are different, cancel the connection. Do not count it.
2. A fifth peer replaces the oldest one. The new peer is not refused.
3. Before each push, do the same check. If it fails, cancel that peer.

The app already connects again after 1, 2, 4 and 10 s (§8.2), so it returns after the user switches back.

VERIFY: Unit tests of `Peers` with a fake console owner: foreign peer, fifth peer, owner change before a push. Owner test T16 with a second user and 5 copies.

RESOLUTION: §7.3 point 4. The shim checks the console owner for a new peer, each message and each push, and closes the peer. With this, no peer limit is necessary, so the "fifth peer" rule is not there (SM-9).

### PI-9 [medium] [fixed] `login` can replace the account while the tunnel is up
PROBLEM: §7.4 permits `logout` only while `unlocked`. It has no such rule for `login`.
- The core accepts a login over an existing one: `manager.rs:244-257` calls `set_account_id`. For a different number, `client_state.rs:258-283` makes a new config without the old settings and with the tunnel off.
- So one `login` does the same as `logout` and a login to another account, during a connection. The user sees no question. If the number belongs to an attacker, that person can delete the account or use its device slots, and the VPN stops.
- F6 makes the number write-only, so the app cannot show that the account is a different one.

FIX: §7.4: `login` only when no login exists. Else the reply is `alreadyLoggedIn`. Add this code to §7.5. A login while `wanted` is on stays permitted if there is no login, because the first setup needs it. To change the account, the user must disconnect, log out and log in.

VERIFY: Row in the table test of `state`: `login` with an existing login gives the error and no call to the core, in each phase.

RESOLUTION: §7.4: `login` only when no account exists. The code is `other`, because the app does not offer the command in this state (SM-8).

### PI-10 [medium] [fixed] A message without a reply context stops the root daemon
PROBLEM: §7.2 says that `ombra_xpc_reply` "sends and releases, exactly one time". It does not say what happens without a reply object.
- `xpc_dictionary_create_reply` returns NULL when the sender did not ask for a reply. Test: the function gave NULL, and `xpc_connection_send_message` with it ended the process (exit 133).
- `XPCSession.send(message:)` without a reply handler sends such a message. One wrong call in the app, or a changed copy of the app, thus stops the daemon again and again.
- The contract also does not name the other events of a handler. `XPC_TYPE_ERROR` comes to the same block, and `xpc_dictionary_get_string` returns NULL for another type (test).

FIX: Write the contract of the shim in §7.2:
1. Handle only `XPC_TYPE_DICTIONARY`. Each other type closes the peer.
2. If `xpc_dictionary_create_reply` gives NULL: drop the message. Do not call Rust.
3. If `m` is not a string, is empty or has more than 4096 bytes: the shim answers `badRequest` itself. Read the length with `xpc_string_get_length`.
4. `json` is valid only during `on_message`.

VERIFY: A C test with an anonymous listener in one process: no reply context, no `m`, a number in `m`, 4097 bytes, other keys. The process stays alive after each one. It needs no root and no launchd.

RESOLUTION: §7.2, the contract of the shim, and the C test in §14.1.

### PI-11 [medium] [fixed] The cut for the later split is at the wrong place
PROBLEM: §5.1 (DESIGN:206) says: "A later split into two processes (F10) cuts at this trait", which is `trait System`.
- With this cut, `Control`, `State`, `wanted` and the IPC stay in the same process as the core. The root process only does what `pf_release` and `pf_load` tell it.
- An attacker in the network process can then still open the lock. This is the exact weakness that MP-14 wants to remove. The split would cost a process and give almost nothing.

FIX: Change §5.1: "A later split cuts between `Control` and the core. The root part keeps `Control`, `State`, `Files`, `ipc` and `sys`. The part without root has `Engine`, `Bridge` and the core. Only these cross the cut: settings and status, the network config with its reply, and the `utun` descriptor." `Bridge` already sends a message to `Control` for each config (§5.3), so version 1 needs no new code. Add the rule that `engine.rs` and `bridge.rs` never call `System`.

VERIFY: A test searches `engine.rs` and `bridge.rs` for `sys::` and `System`. Only the read and write functions of the `utun` descriptor are permitted.

RESOLUTION: §5.1, "Cut for a later split", with the search test.

### PI-12 [medium] [fixed] `install.zsh` checks a hash that the attacker can also change
PROBLEM: §13.3 says that `install.zsh` copies the package to a folder of root and "checks the SHA-256 there". It does not say where the correct hash comes from.
- The script, `SHA256SUMS` and the package are in the same folder of the user. A process that can replace the package can also replace the hash or the script. The check then gives a false feeling of safety.
- For the cask the hash is in the tap, which also belongs to the user. Homebrew also runs its own file `cask/utils/rmdir.sh` with `sudo` at an uninstall (`cask/pkg.rb`, `RMDIR_SH`), and that file belongs to the user.
- §9.4 point 8 has the general limit, but §13.3 does not agree with it.

FIX: Keep it honest and small:
1. The owner gives the hash as an argument, copied from the release page or from the output of the build. Without the argument the script stops.
2. The script runs as the user. It calls `sudo` for `/usr/bin/install` into a new folder of root, for `/usr/bin/shasum` on that copy, and for `/usr/sbin/installer` on that copy (see PI-2).
3. §9.4 point 8 gets this sentence: "On a Mac with a hostile process of the user, no install with `sudo` or Homebrew is safe."

VERIFY: Script test with a wrong hash and with no hash: it stops before `installer`. The owner reads the three `sudo` lines one time.

RESOLUTION: §13.3, `install.zsh` with the hash as an argument, and §9.1 / §9.4 item 12.

### PI-13 [low] [fixed] `preinstall` stops the daemon before it checks if the install can continue
PROBLEM: §6.1 step 2 does `bootout` first and then stops with an error if `/Applications/Ombra.localized` exists.
- `/Applications` has mode 0775 and group `admin`, so each process of an administrator user can make this folder. The upgrade then fails after the daemon is stopped.
- With the lock on, the Mac has closed rules and no daemon. The app shows only a lost service. The same state occurs when `postinstall` fails at `bootstrap`.

FIX: §6.1: do all checks first. `bootout` is the last step of `preinstall`. Each script that ends with an error prints the recovery command of §5.13. If `bootstrap` fails, `postinstall` tries one more time after 2 s and then ends with status 1.

VERIFY: P10: make the folder `.localized` for the dummy app before the test install. The test job must still run after the failed install.

RESOLUTION: §6.1. All checks come first, `bootout` is last. P10 and T15 test a failed install.

### PI-14 [low] [fixed] The package can set a wrong mode on `/Library/PrivilegedHelperTools`
PROBLEM: §13.5 step 4 builds with `--root <stage>`. The entry `.` of the package gets the mode of the stage folder, and `PackageInfo` has `overwrite-permissions="true"`.
- Test: with a stage from `mktemp -d`, `lsbom` shows `. 40700 0/0`. With a stage of mode 0755 it shows `40755`. If Installer applies this entry (not tested), it changes a folder that other products use.
- The design trusts the parent folders without a check. If another installer left one of them writable for a group, a user process can replace the root binary. On this Mac the modes are correct.

FIX: `build-pkg.zsh` sets the stage to 0755 and stops if `lsbom` does not show `.` as `40755 0/0`. `preinstall` stops if `/Library/PrivilegedHelperTools` or `/Library/LaunchDaemons` is a link, is not owned by root, or is writable for group or others. An absent `PrivilegedHelperTools` is correct: the package makes it.

VERIFY: Build check with `lsbom`. P10 already compares the modes before and after. Add the case "folder absent" only if the owner has a second Mac or a virtual machine.

RESOLUTION: §6.1 step 2 checks the parent folders. The package has no payload in `/Library` any more, so the stage folder cannot set a mode (§13.5).

### PI-15 [low] [fixed] The test job of the probe can survive a restart
PROBLEM: §15.1 says "if it is not `CLEAN`, restart the Mac". This removes `pf` rules, but not a launchd job. P9 installs a root job "with the plist keys of §13.2", so with `RunAtLoad` and `KeepAlive`, in "a new root-owned folder". The place of the plist is not given.
- If the terminal closes or the Mac stops during P9 and the plist is in `/Library/LaunchDaemons`, a test program runs as root at each boot. The watchdog of §15.2 only cleans `pf`.

FIX: §15.3 P9: the plist is in the folder of the probe, never in `/Library/LaunchDaemons`. `launchctl bootstrap system <path>` loads it only until the next restart. The watchdog also runs `launchctl bootout` for the test job. The script handles `HUP` and `TERM` in the same way as Ctrl-C. P0 stops if the test job or its folder exists.

VERIFY: Read the script before the run. The owner closes the terminal window one time during P9: after 15 minutes `launchctl print system/app.ombra.mac.probe` finds nothing.

RESOLUTION: §15.2: fixed probe folder, never `/Library/LaunchDaemons`, the guard removes the job, P0 stops if something is left.

### PI-16 [low] [fixed] A normal uninstall keeps the account number, and nothing says so
PROBLEM: §6.10: only `--zap` deletes the state folder. After `brew uninstall --cask ombra`, the account number, the token and the WireGuard key stay in `/Library/Application Support/Ombra/core/config.json`. The user cannot see the folder without `sudo`. The design does not plan a text about this.

FIX: Keep the behaviour, because a new install must find the login again. Add one sentence to §6.10, the README and the `caveats` of the cask: "Log out first, or use `brew uninstall --zap`, to delete the account number from this Mac." `uninstall.zsh` asks one time if it must delete the folder.

VERIFY: Owner test after T14: `sudo ls` of the folder after a logout and after `--zap`.

RESOLUTION: §5.10, §13.3 (question of `--uninstall`), §13.6 (`caveats`), §13.7.

## Checked and sound
- The pin calls exist with these names: `xpc_connection_set_peer_lightweight_code_requirement` is public C API since macOS 14.4 (`xpc/connection.h`). The header says that it fails at once for a bad requirement, and that a listener drops requests that do not agree.
- The pin on the listener and on each peer together works, so it is not the "more than once" error of the header (test).
- The exit on a result other than 0 is necessary and sufficient. An empty dictionary, an unknown key and a string value gave 22, and then each client was accepted. A hash of 0 or 19 bytes, a zero hash and a wrong hash gave 0, and the client was refused (test, 12 cases, one process, no launchd).
- `xpc_connection_get_euid` gives the user at the time of the connection (`xpc/connection.h`). This is correct for the console check.
- The profile is really deny-default. `/sbin/route` and a read of `/etc/hosts` are denied. It also refuses set-user-ID bits: `chmod 4755` in `STATE` gave mode 0755, so an attacker cannot leave a root program there (test).
- The dynamic-store read and `IORegisterForSystemPower` return valid objects under the profile as a normal user (test). P9 must still show the callback as root.
- `Umask` as the string `077` is octal, and the plist needs no other key (`man launchd.plist`).
- `/Library/LaunchDaemons` and `/Library/PrivilegedHelperTools` are `root:wheel` 0755, and `/Library/Application Support` is `root:admin` 0755 on this Mac. A normal user cannot put a file there first.
- Homebrew does not delete `/Library/PrivilegedHelperTools` or `/Applications` with the package: both are in its list of protected folders (`cask/macos.rb`).
- `--cleanup` before the sandbox and without launchd, XPC or a parser is the correct order. The uninstall order of Homebrew (`launchctl`, `quit`, `script`, `pkgutil`) runs it while the binary still exists.
- Secrets in a 0600 file and no unified log: no local path without root reads them, except through PI-1 and PI-6.
