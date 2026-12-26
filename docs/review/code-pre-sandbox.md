# Review: the root code before the sandbox, and the root scripts

2026-12-25. Checked: `main.rs`, `files.rs`, `cleanup.rs`, `sandbox.rs`, `sandbox.sb`, the file part of `log.rs`, the start of the listener (`ipc.rs`, `xpc_shim.c`), the first calls into the core, `preinstall`, `postinstall`, `run.sh`, `install.zsh` and `ombra.rb.in`, against DESIGN §5.2, §5.9, §5.11 to §5.13, §6.1, §6.9, §6.10, §9.3 and §13.
How: by reading, with probe tests and small C programs in the real profile, 62 mutations of the daemon and 22 of the package scripts, all in a private copy and as a normal user. Nothing ran as root, and nothing changed the network or launchd. Line numbers are those of the copy. `m0-probe-app.md` also has IDs with PS: cite these as "code-pre-sandbox PS-n".

10 entries: 0 critical, 2 high, 4 medium, 4 low.

### PS-1 [high] [fixed] After a damaged state folder, an install turns strict mode into default mode while the lock is on
PROBLEM: `packaging/scripts/postinstall:70-78`. If there is no good state folder and rules are loaded, the script makes a new folder with only `wanted`. An absent `settings.json` gives the defaults (`files.rs:196`): `strict` off, `lan` on.
- State: strict mode, connected. The state folder is deleted, or gets another owner (a restore, `chown -R`).
- The next start of the daemon is correct: nobody knows the settings, so it locks with the closed values (`main.rs:167-168`).
- The app shows "Service fault". The user installs again, as §5.2.1 says. The new daemon finds a wish and no settings. It loads the rules with part L (local network) and part O (other tunnels).
- So the install opens a part of the lock, and nobody asked for it. §9.2 says: no opening except by the user. N18 says: what nobody can read counts as closed.

Not critical: the internet traffic stays blocked, and only root can damage the folder.

EVIDENCE: Probe with `Stored::read` and `decide`. The damaged folder: `strict=true lan=false`, first call `PfLoad(RuleSet { tunnel: None, others: [], lan: false })`. The folder of `postinstall`: `strict=false lan=true`, first call `PfLoad(… lan: true)`. The test function `wish_is_new` of `run.sh` demands this fault: `[ "$(ls "$state")" = wanted ]`.
FIX: One more line in the block, after `wanted`: `echo '{"strict":true,"lan":false}' >"$state.new/settings.json" &&`. The user then sees the switch on, as after a damaged file. Tested in the copy: all 31 tests of `run.sh` pass with the new list of files in `wish_is_new`. Add the file to §6.1 step 4.
VERIFY: `wish_is_new` checks the text and the mode 0600 of `settings.json`. A Rust test reads the text of this line from `postinstall` and demands `strict` on and `lan` off.
RESOLUTION: `postinstall` writes the closed values. Tests `an_install_over_a_lost_state_folder_locks_with_the_closed_values` and `test_rules_and_a_damaged_folder_make_a_new_wish` (`wish_is_new`). DESIGN §6.1 step 4.

### PS-2 [high] [fixed] `pfctl` can leave the process group, so it can open the lock after an upgrade or `--cleanup`
PROBLEM: `sandbox.sb:39-41`. The profile denies the calls `setsid` and `setpgid`. But `posix_spawn` has the flags `POSIX_SPAWN_SETSID` and `POSIX_SPAWN_SETPGROUP`, and with them the kernel makes the new group itself. §9.3 and the comment in the profile say the opposite. The test `a_child_cannot_leave_the_process_group_of_the_daemon` (`sandbox.rs:479`) tries only the two calls, so it hides the defect.
- An attacker in the daemon starts `/sbin/pfctl -a com.apple/000.ombra -f -` with its own session. Its input is a TCP connection to the attacker. This socket has the group 28514, so the lock lets it pass.
- The daemon ends, and launchd ends only its group. `pfctl` waits. An upgrade with the corrected daemon, `--cleanup` and an uninstall do not find it: `cleanup.rs:87` looks for the program path of the daemon and for the owner of the record lock.
- Later the attacker sends one rule text. `pfctl` loads it as root. The lock is open, also in strict mode, under a daemon that has no fault. One such process gives one load, and there can be many. A restart ends them.
- The same process can also keep a `flock` on `ombrad.lock`. Then no later daemon gets the record lock before a restart (`files.rs:424`: the process ID is -1).

The process stays in the profile, so this is no way out of the sandbox.

EVIDENCE: C programs in the real profile, as a normal user, with `pfctl -n`:
- With `SETSID`: "child HAS its own group, session NEW". With `SETPGROUP`: "child HAS its own group".
- After the end of the parent: `pfctl` lives with the parent 1 and its own group. `F_SETLK` on `ombrad.lock` gives "Resource temporarily unavailable", and `F_GETLK` gives the ID -1.
- With a TCP connection as input, the parent ended first. 2 s later the other side sent a rule. `pfctl` printed `pass quick all flags S/SA keep state label "from-the-network"`.

FIX: Add `SYS_posix_spawn` to the line `(deny syscall-unix …)`. `Command` of Rust uses `posix_spawn`, so `run` in `sys/pf.rs:306` needs an empty `pre_exec`: then `Command` uses `fork` and `execve`. The builder `pfctl` in the tests of `sandbox.rs` needs the same line. Tested in the copy: all three forms of `posix_spawn` get `EPERM`, and all tests of the daemon pass.
VERIFY: The test of the process group also starts `/sbin/pfctl` with each of the two flags and demands `EPERM`. T5 or P8: `pfctl` works in the profile as root with this change.
RESOLUTION: The profile denies `posix_spawn`, and the daemon uses `fork` and `execve`. Test `a_child_cannot_leave_the_process_group_of_the_daemon` with both flags. DESIGN §9.3, §5.7.1. The first install must show it as root (P8).

### PS-3 [medium] [fixed] A `config.json` that `check_core` refuses gives recovery mode for ever, and no text names a way out
PROBLEM: `files.rs:304-313`, `main.rs:233`. The start refuses a `core/config.json` that is larger than 16 MiB or has another owner. Nothing ever moves this file away: not "Try Again", not a new install, not `--cleanup`.
- Code in the sandbox can leave such a file: it can write any size, and perhaps also another owner (PS-4). After the attacker is gone, the VPN never starts again on this Mac.
- Disconnect works, and the Mac is not locked for ever. So this is not high.
- The only ways out are `brew uninstall --zap`, `install.zsh --uninstall` with "y", or `sudo rm`. Page G2 and the README do not say this for a service fault.
- The core has a better rule for a file that is no JSON: it renames the file and starts without an account (`persistence.rs:148`). A file of the wrong size is not better than that.
- `ombrad.lock` and `ombrad.log` with another owner have the same problem in a smaller form: no record lock and no log at each later start.

EVIDENCE: Probe: a file of 16 MiB and 1 byte. `can_start_core` is false three times, each time after `clear_starts`, which is what "Try Again" does. `postinstall` and `cleanup.rs` have no line for the folder `core`.
FIX: If `check_core` finds a file of a wrong size, owner or kind, rename it to `config-backup-refused.json` in the same folder (`renameat`, which the profile permits for a normal file), write one log line and go on. A log out deletes this name already (`delete_backups`). For `ombrad.lock` and the logs: after "wrong kind of file", delete the name and open it one more time. If the lead wants to keep the rule "the daemon never deletes a config that it cannot read", then page G2 and the README need the way out as text.
VERIFY: `the_core_gets_only_a_normal_config_of_a_normal_size` demands that the second start works and that the backup has the bytes.
RESOLUTION: The start renames the config to `config-backup-refused.json` and goes on. A wrong lock file or log loses its name. Tests `the_core_gets_only_a_normal_config_of_a_normal_size`, `a_wrong_lock_file_and_a_wrong_log_lose_their_name_and_new_ones_are_made` and `the_real_core_runs_behind_the_loop_in_the_profile`. DESIGN §5.9.

### PS-4 [medium] [fixed] The profile permits an owner, a group and an access list at the creation of a file
PROBLEM: `sandbox.sb:13`. The rule denies each change of owner, mode and access list. The call `open_extended` (`openx_np`) sets them at the creation, and then only `file-write-create` counts. §9.3 says that each change of them in `STATE` is denied (IN-3, L6).
- As root, the same call can set another user ID. The next start then refuses the file (`files.rs:339`). For `wanted` and `settings.json` this falls to the closed side and is repaired. For `config.json`, `ombrad.lock` and the logs it stays (PS-3).

EVIDENCE: In the real profile, as a normal user: `openx_np` with an access list `deny read,delete`: made, and `ls -le` shows the entry. With the group `staff` in a folder of `wheel`: made. Another user ID needs root: not proven. The test `the_state_folder_has_only_normal_files_and_nobody_changes_their_attributes` changes only files that exist.
FIX: Add `SYS_open_extended` and `SYS_umask_extended` to the same `(deny syscall-unix …)` line as in PS-2. Tested in the copy: both creations get `EPERM`, and all tests of the daemon pass.
VERIFY: The test above also calls `openx_np` with an access list and with a group.
RESOLUTION: The profile denies `open_extended` and `umask_extended`. Test `the_state_folder_has_only_normal_files_and_nobody_changes_their_attributes`. DESIGN §9.3.

### PS-5 [medium] [fixed] The daemon trusts a state folder with an access list
PROBLEM: `files.rs:99-106`. `Files::open` looks at the kind, the owner and the mode. An access list goes before the mode, and nobody looks for it. `preinstall` looks at the parent folder only (IN-9), and its repair text (`chmod -N` on the parent) leaves the list on our folder.
- An administrator gives a user an entry on `/Library/Application Support` and all enclosed items, for example with `chmod -R +a`. Our folder and its files get the entry too, and new files inherit it.
- This user needs no root to read the account number and the token in `core/config.json`, to delete `wanted` (the lock opens at the next start), and to change the text of `settings.json` in place. The owner stays root, so the safe open accepts the file.

EVIDENCE: Probe: an entry with `file_inherit` on the state folder. `Files::open` is `Ok`, and a new `wanted` has the inherited entry `allow read,write,execute`. A folder with mode 000 and an access list: `ls` and `rm` of a file in it work.
FIX: In `Files::open`, next to the `fchmod`: clear the list with `acl_set_fd_np(fd, <empty list>, ACL_TYPE_EXTENDED)`. This works on a descriptor (tested). It must run before the sandbox. One extern line, and no question before it: to clear an absent list does no harm.
VERIFY: `a_wrong_mode_is_repaired_and_the_wish_stays` also adds an entry with `chmod +a` and demands that `ls -lde` prints one line after the open.
RESOLUTION: `Files::open` deletes the list. Test `a_wrong_mode_is_repaired_and_the_wish_stays`. DESIGN §5.2 step 3.

### PS-6 [medium] [fixed] No test fails if `main` drops the result of the sandbox, or if the profile opens launchd, IOKit or the kernel controls
PROBLEM: 15 of the 62 mutations pass all tests, and one of these has the same behaviour as the code. One more did not build. The important ones:

| Weakening | Effect |
|---|---|
| `main.rs:121`: `[group, sandbox]` becomes `[group, Ok(())]` | After a failed sandbox the core reads the network as root without a profile (F10) |
| `main.rs:99`: an error of `setgid` is lost | No recovery mode, and `pf` does not know the daemon |
| `main.rs:101`: the owner 0 becomes 501 | The folder of a user counts as good |
| Profile: `(allow job-creation)` is added | launchd takes a job from the daemon: a way out of the sandbox |
| Profile: `(allow iokit-open)`, `(allow network-outbound)` or each `control-name`, without a filter | All user clients, all unix sockets of root, all kernel controls |
| Profile: `(allow sysctl-write)` or `file-read-xattr` is added | Kernel settings, attributes of all files |
| Profile: `file-map-executable dynamic-code-generation` or `fs-quota* fs-snapshot-mount system-memorystatus-control` is deleted | The second rule of IN-1 without a guard |

The other three are `O_EXCL` and the `fsync` of a new file, which a comment in `write` names, and the `umask`, which has no effect because each open has its mode.

EVIDENCE: The mutations ran one by one with all tests of the daemon. The test `the_profile_opens_these_doors_and_no_other_one` tries 5 files, 3 Mach names, one signal and one TCP listener. launchd asks for `job-creation` before it takes a job of a root process (read in the program file of macOS 27.3.1).
FIX: Two small tests.
1. The source test of `main.rs:299` also demands the texts `Stored::read(folder, 0)`, `else { Err(Error::last("setgid")) }` and `[group, sandbox]`.
2. In a child in the profile, ask `sandbox_check(getpid(), name, 0)` for each operation name of `libsandbox`, and compare the open ones with an exact list. Today there are 34. A second list holds pairs of an operation and a value for the rules with a filter.

VERIFY: Each line of the table, one by one: a test fails.
RESOLUTION: Tests `the_profile_opens_exactly_these_operations_and_these_values` and `the_lock_decision_comes_before_the_listener_and_the_sandbox_before_the_network`. DESIGN §9.3.

### PS-7 [low] [fixed] `--cleanup` can report success although the wish is on again
PROBLEM: `cleanup.rs:46-56`. Step 1 deletes `wanted`, step 2 ends the daemon. Between them the daemon still runs. At the end of its lock decision it writes `wanted` (`main.rs:198`), and a `connect` does the same. Then the command says "done" three times and ends with 0. launchd starts the daemon, which finds the wish and locks the Mac again.
- The time between the steps is short: one `fsync` and a look at all processes. But a user runs this command when the daemon starts again and again.
- The comment at line 30 promises exit 0 only if the next start finds no wish.

EVIDENCE: Probe: a write of `wanted` directly after the first line. Result: `good=true`, four good lines, `wish at the next start=true`.
FIX: Call `forget` again after `stop`, and use both results. One line, tested in the copy: the probe gives no wish, and all other tests pass.
VERIFY: The probe as a test next to `first_the_wish_goes_then_each_daemon_ends_then_the_lock_opens`.
RESOLUTION: The command deletes the wish again after the end of the daemon. Test `a_wish_that_the_daemon_stores_before_its_end_goes_too`. DESIGN §5.13.

### PS-8 [low] [fixed] Without the folder `core`, the daemon starts and can never store an account
PROBLEM: `files.rs:110` ignores the result of `mkdirat` and writes no line. `check_core` (`files.rs:307`) then takes an absent folder as good. In the profile nobody can make the folder.
- State: a full disk at the first start, or a person deletes `core` while the daemon runs.
- Each log in gives `saveFailed` until the process ends. There is no recovery mode, so the app has no "Try Again". The comment at line 109 says that `check_core` finds a wrong folder.
- For the state folder itself, IN-8 corrected the same fault.

EVIDENCE: Probe with the real core in the profile, after a delete of `core`: `can_start_core` is true, `Engine::new` works, `create_dir_all` gives `EPERM`, the log has `kohLaih0` ("could not create config directory"), and no `config.json` is there.
FIX: In `check_core`, an absent folder is an error, and only an absent `config.json` is good. "Try Again" then starts a new process, and this makes the folder.
VERIFY: `the_core_gets_only_a_normal_config_of_a_normal_size` demands an `Err` without the folder.
RESOLUTION: An absent folder `core` is an error of `check_core`. Test `the_core_gets_only_a_normal_config_of_a_normal_size`. DESIGN §5.2.1, §5.9.

### PS-9 [low] [fixed] A damaged `settings.json` turns the kill switch off if the user is disconnected
PROBLEM: `files.rs:207-209`. For a damaged file, `wanted` tells the kill switch. If the wish is off, there is no `wanted`, and the switch goes to off. `strict` and `lan` go to the closed side in the same case.
- The user had the switch on, connects again and restarts the Mac. The Mac is open after the restart.
- Only a log line tells it. The switch in Settings shows off.
- §5.9 names no side for this case: "a bad field gives its default".

EVIDENCE: Probe: `kill_switch` and `strict` on, no wish, then the text `{`. Result: `strict=true kill_switch=false`.
FIX: A decision of the lead. The closed side: without `wanted`, a bad `killSwitch` is on, as `strict`. It costs little, because it has an effect only after a new connect. If the default stays, write this case into §5.9.
VERIFY: `a_damaged_settings_file_does_not_end_the_kill_switch` also runs with the wish off.
RESOLUTION: Without the UUID of a boot in `wanted`, a bad `killSwitch` is on. Test `a_damaged_settings_file_does_not_end_the_kill_switch`. DESIGN §5.9.

### PS-10 [low] [fixed] A failed write in `postinstall` leaves the new app with the old daemon
PROBLEM: `postinstall:91`. The daemon is written after Installer wrote the new app. A disk that is full at this moment stops the script. The old plist and the old daemon are still there.
- After a restart launchd starts the old daemon. Its pin refuses the new app (the case of PL-13).
- With the kill switch on, the old daemon locks and connects, and no app can disconnect it. The first way out in the error text, "Disconnect in the menu", does not work. The ways 2 and 3 work.

EVIDENCE: `each_failed_write_stops_before_the_start` in `run.sh` demands the text "old daemon" in the helper folder after a failed write. Installer runs `postinstall` after the payload (§6.1).
FIX: `preinstall` has the daemon next to it too. As the last check before `bootout`, it writes `$helper_dir/$label.new`. `postinstall` only sets owner and mode and renames it. A full disk then stops the install while the old app, the old daemon and its job are complete. If this is too much text, add one sentence to the error text: "Then install again. Until then the app cannot use the service."
VERIFY: `each_failed_check_leaves_the_old_daemon_running` with a fault at `cat`.
RESOLUTION: `preinstall` writes the new daemon before `bootout`, and `postinstall` only renames it. Tests `test_a_new_daemon_that_cannot_be_written_leaves_the_old_one_running` and `test_each_failed_write_stops_before_the_start`. DESIGN §6.1.

## Not proven
- All root steps of the profile (P8) and the pin with a real launchd job (P9), as in §9.3.
- PS-2 as root: the load by a `pfctl` whose daemon is gone, and that launchd does not end a process with another group. The flags and the life of the process are proven.
- `file-graft` and `file-ungraft` stay open in the profile. They are for system images with a signature of Apple. If the kernel asks for an entitlement too is not known. To deny both costs nothing: add them to the second rule.
- `/Applications/Ombra.app` as a link of an administrator process before an install: what Installer does with it is not known. The daemon and the plist are not in this folder.
- `installer -target` with another disk: the scripts never read `$3`, so the daemon would go to the running system and the app to the other disk.
- The name of a process whose file was replaced: `proc_pidpath` still gives the old path (tested). After a delete of the file it gives nothing, so step 2 of `--cleanup` then finds the daemon only by its record lock.

## Checked and sound
- **Order.** Nothing before the lock decision can end the process: no `?`, no `unwrap`, no exit. The only wait is 2 s for an older daemon. A holder of the record lock with another program path gets no signal.
- **Each file before the sandbox** (`wanted`, `settings.json`, `ombrad.lock`, `ombrad.log`, `ombrad.new`): a link, a hard link, a pipe, a folder, another owner and a file of 1 TiB are refused or cut at 16 KiB, and the target is not touched. The checks run on the descriptor. Mutations of `O_NOFOLLOW`, `O_CLOEXEC`, `O_NONBLOCK`, link count, kind, owner and both limits are caught.
- **What code in the profile can prepare.** Tried in the real profile: link, hard link, clone, pipe, socket, device, new folder, delete, rename and swap of `core`, `mount`, `chroot`, flags, attributes, a file outside. All are denied. A file with the bits `setuid` and `setgid` loses them. `sandbox_check` also denies snapshots, quotas, `reboot`, kernel extensions, host ports and tasks of other processes.
- **launchd.** The operations `job-creation` and `forbidden-launchd-operation` are closed in the profile, and launchd asks for them before a root process can load or change a job.
- **The table of the wish, row by row** (§5.9): absent, this boot, another boot, `always`, empty, damaged, no UTF-8, a link, no access, no boot ID. Each one falls to its side, each reverse mutation is caught, and the right line comes after the lock. A failed delete of an old line changes nothing. The order of the two writes of the kill switch is correct in both directions.
- **The table of the folder** (§5.2 step 3): all five rows. A wrong folder gives the closed values, and only a failed `mkdir` gives "off".
- **Recovery mode.** Disconnect, `log` and "Try Again" work without a core and without a state folder. Three short runs give recovery mode, also with a damaged `starts`.
- **Exits of `main`.** 64 and 77 change nothing. Status 1 (no hash, pin error, end of the listener) comes after the lock decision, writes its reason and leaves the rules and the wish. Status 0 only after "Try Again".
- **`--cleanup`.** It never sends a signal to 0, -1, 1 or itself. It deletes only `wanted`, `starts` and an old `Ombra.damaged`, follows no link, and does not make an absent folder.
- **The first call into the core** comes after the sandbox. At its start the core touches only `config.json`, `.tmp*` and `config-backup-*` in `core`, all in the profile.
- **The listener.** It is not active after an error of the pin call, and the mutation is caught. Before the sandbox only the pinned app reaches the decoder.
- **Package scripts.** Each program has its full path, each variable has quotes, and `PATH` is fixed. The test folder has no effect for root. A user can write to no folder that they use. `mv -fh`, the second look at `pfctl`, the boot ID, and `bootout` as the last step are correct. All 22 mutations are caught. The package has no relocation and no owner other than root.
- **`install.zsh`.** Root starts only single system programs and our daemon. The hash is checked on a copy that only root can change, and the same copy is installed. A failed `--cleanup` stops before the first delete.
- **The cask.** It opens no lock at an upgrade. `--zap` flushes only our anchor.
