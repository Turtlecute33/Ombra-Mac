# Review: the root probe and the app of M0

Reviewed: `daemon/examples/`, `daemon/tests/probe_*.rs`, `scripts/`, the package form of `build.zsh`, and all views in `Sources/`, against `docs/DESIGN.md`, before the owner runs the probe with `sudo`. Nothing ran as root, and nothing changed the network of the Mac.
Method: four lenses (safety of the probe PS, value of its results PV, scripts and package SP, app AP). A second reviewer tried to disprove each finding, and gave it its final severity and fix. IDs with `V` are findings of the second reviewers. Two engineers fixed them.
A last check then ran all commands again from empty build folders, compared each system change of the three runs with the guard, and looked at all pictures. IDs with FC are findings of this last check. No finding is rejected.
The fake Mac (see below) had 44 good cases for run 1 (one of them is 36 ends by `kill -9` or Ctrl-C at different steps), 10 for run 2, and four for run 3: a good run, `kill -9` in an install, Ctrl-C and a closed window. Nothing was left in any of them. The guard test passed 30 of 30 times, 10 of them under full load.

VERIFY names a test. "Fake Mac" is the real code of a probe with false tools of macOS and a false kernel, in a scratch folder and not in the repo. "Report of the engineer" means that the last check did not repeat it. Pn is a step of the probe (DESIGN §15.3), Tn an owner test (§14.4).

## High

### PS-1 [high] [fixed] A value that cannot be read, or a difference without a command, counts as CLEAN
PROBLEM: `differences` in `clean.rs` gave no line if there was no repair command. So the guard could print CLEAN with a test job or a route still on the Mac.
FIX: each difference has at least one line, with the fallback "restart this Mac". The looks at routes and at the job give `Option`: an error is not "absent". The guard runs `bootout` and `enable` for each told job, also without a list. FC-1 and FC-2 close the same gap for the tokens.
VERIFY: `each_difference_has_a_line_for_the_owner`. Fake Mac: a list of jobs that fails, lost `/1` routes.

### PV-1 [high] [fixed] P3 passes although each load of /etc/pf.conf deletes our rules
PROBLEM: the last `Machine::lock` could end after the last of the 20 loads (`system.rs`). It then repaired the rules, and the check saw a good lock.
FIX: one more load after the good lock, a wait of 1 s, then a look at the rules, and nothing repairs them. P3.lock needs 20 good loads and rules that stay.
VERIFY: fake Mac: a load that deletes the rules gives FAIL for P3.lock, P3.a and P3.d with 0, 60 and 150 ms of delay, and a load that keeps them gives PASS.

### PV-V2 [high] [fixed] After a stop in P2 or P3, P8 does not run, so a fault of the profile looks like "the base of the lock is gone"
PROBLEM: a profile that denies `/dev/pf` to `pfctl` stopped run 1 before the step that reads the denials.
FIX: P8 runs also after a stop. The text of the stop names P8.denials and `--no-sandbox`.
VERIFY: fake Mac with a denied `/dev/pf`: P3 did not run, P8 has results, the hint is there.

## Medium

### PS-2 [medium] [fixed] P0 does not see a VPN that works with /1 routes, and the run deletes its routes
PROBLEM: `wg-quick` and OpenVPN are not in the list of `scutil --nc`, and the primary interface stays physical.
FIX: P0 also asks `route` for `1.1.1.1` and the IPv6 host, and stops if one goes into a tunnel. The helper repeats it before each step.
VERIFY: `check` on this Mac with the official app connected shows this STOP. Fake Mac: both routes stay.

### PS-3 [medium] [fixed] NOT CLEAN tells the owner to release the pf token of another program
PROBLEM: `clean.rs` compared the full list of tokens.
FIX: only our own tokens count. The state of `pf` and all other tokens belong to other programs. This also fixes PS-V2.
VERIFY: `the_texts_of_pfctl_are_read`. Fake Mac: a new token of another program.

### PS-6 [medium] [fixed] A new utun of macOS with the old number gives NOT CLEAN and "restart this Mac"
PROBLEM: the guard compared only the name of the device.
FIX: a device counts only with an address of the probe (`is_own_device`). A device without an address is not seen: only a process that nobody can stop could hold one.
VERIFY: fake Mac: the same number with another address, and with ours.

### PV-2 [medium] [fixed] P5.d sends a packet that the kernel refuses before pf, so the check fails on a good system
PROBLEM: a normal socket with the physical address gets error 49 on the utun, so `ombra-src` never counts.
FIX: root sends raw packets with this address. The normal socket stays as an extra number. SKIP if the kernel refuses both. DESIGN §9.2 and T6 are corrected.
VERIFY: fake Mac, both cases. If the kernel takes the raw packet: only run 1 (P5.d).

### PV-3 [medium] [fixed] P9.sleep fails on this Mac, because another program delays each sleep by 30 s
PROBLEM: macOS waits 30 s for each program that does not answer, also if our daemon answers at once.
FIX: SKIP if only other programs timed out, with their number. The list before a run says to pull out security keys and card readers.
VERIFY: `a_sleep_that_another_program_holds_is_no_fault_of_the_daemon`.

### PV-4 [medium] [fixed] P8.tries: the pfctl part passes also when pfctl runs outside the sandbox
PROBLEM: `pfctl -vnf` ends with 1 also after a file that it can read.
FIX: only the text "Operation not permitted" without other output counts.
VERIFY: `only_a_denied_read_counts_as_denied`.

### PV-5 [medium] [fixed] P7.way says PASS and "the hint is not necessary" with only one client
PROBLEM: the rule of the design is for each of two clients (`flows.rs`).
FIX: SKIP with one client, and the text to run again with a download in Safari.
VERIFY: `one_client_alone_cannot_pass`.

### PV-6 [medium] [fixed] P7 does not check that a client has a user-space flow, so a BSD socket gives a false PASS
PROBLEM: `pf` sees a BSD socket and ends it. This says nothing about the gap of MT-39.
FIX: client 1 counts only with a new user-space flow. P7 stops if user-space networking was off before the lock, and P2.sysctl is then SKIP.
VERIFY: `a_client_without_a_user_space_flow_does_not_count`.

### PV-7 [medium] [fixed] P7.count fails if any other program keeps an old flow, and then names the wrong design change
PROBLEM: the sysctl counts the flows of all programs.
FIX: FAIL only if `skywalkctl` shows no flow at the same moment.
VERIFY: `a_flow_of_another_program_is_no_fault_of_the_count`.

### PV-9 [medium] [fixed] No second control measurement: a network fault in the run reads as a fault of the owner lookup
PROBLEM: P2.b, P2.c and P5.b had one measurement before the lock, minutes earlier.
FIX: P2.b and P5.b have three tries. A failure waits until the lock is open, and is SKIP if the control fails too.
VERIFY: fake Mac: a network that ends in P2 gives SKIP, one that fails only behind the lock gives FAIL.

### PV-10 [medium] [fixed] After a failed P10.v1, P9 uses a client that does not belong to the test daemons
PROBLEM: the app of version 2 was still there, and the daemons of P9 know only the client of version 1.
FIX: one function gives the right client. P9 starts its own daemon if version 1 does not run, and prints a line about it.
VERIFY: fake Mac of run 3 with a failed install (report of the engineer).

### PV-11 [medium] [fixed] The owner sends only the block RESULT, but the facts for a correction are above it and are not saved
PROBLEM: the raw texts were only in the window of Terminal.
FIX: `tee` writes the full output to `build/probe-<name>-run.txt`. The last text of the script names this file for a FAIL and for a last line other than CLEAN.
VERIFY: "root-probe.zsh with false programs" in `test.zsh`.

### PV-V1 [medium] [fixed] P9.delays looks for the wrong process name, so it is always PASS
PROBLEM: the power log has the name of the file, `probe-1-daemon`, and not the label.
FIX: one constant, `SLEEPER`, for the file and for the search.
VERIFY: `a_delay_of_the_daemon_is_found_also_with_a_short_name`.

### PV-V3 [medium] [fixed] Run 3 cannot separate a broken pin from a fault of the profile or of the package
PROBLEM: a reply that is absent had one text for three causes, and nobody read the denials of the test daemon.
FIX: P9.a prints the denials if a reply is absent. The checks of P10 say "the package is good, see P9.a" if only the reply is absent.
VERIFY: `a_denial_of_the_sandbox_is_read`. The real log: only run 3.

### SP-2 [medium] [fixed] cleanup depends on programs and files that it does not need
PROBLEM: a fault in a helper or in another example stopped the clean-up before `sudo`.
FIX: `cleanup` builds and copies only `probe-system`, and takes the last build if the sources do not build (also PS-12).
VERIFY: "root-probe.zsh with false programs".

### AP-1 [medium] [fixed] After Disconnect the app shows "Protected" again while the lock is already open
PROBLEM: the answer can come before the new state (`AppModel.swift`), and the old state was "Protected".
FIX: the command stays pending until the state agrees, 0.5 to 5 s. A pending disconnect never shows the solid disc.
VERIFY: `afterDisconnectTheOldStateNeverComesBack`, `withoutANewStateTheCommandEndsAfterFiveSeconds`.

### AP-2 [medium] [fixed] A double click can connect and disconnect, although DESIGN §8.4 says that it cannot
PROBLEM: the button was on again at the first answer. A held Command-Return also sent four commands in 1.6 s.
FIX: the same wait as AP-1, and `ActionButton` ignores a key that repeats.
VERIFY: `aDoubleClickIsOneCommand`. The held key: T24.

### AP-3 [medium] [fixed] With Settings open, "No answer from the Ombra service" stays after the service is back
PROBLEM: only the menu started a new try, and `ServiceView` read its text one time.
FIX: one more try when the app becomes active, and the text is read again then.
VERIFY: `theWayBackToTheAppIsOneMoreTry`. T24.

### AP-4 [medium] [fixed] Without a menu bar icon the user cannot log in: Settings has no login form
PROBLEM: the icon can be absent (UX-8), and only the menu had the form.
FIX: Settings shows `LoginView` when there is an account without a login. The field empties when the window closes.
VERIFY: picture `13-settings-login`.

### AP-V1 [medium] [fixed] The user can drag the icon out of the menu bar, and the app then ends. The next start shows no window
PROBLEM: SwiftUI ends an app whose only `MenuBarExtra` is removed.
FIX: a constant `isInserted`. A start by hand opens Settings, a start as a login item does not.
VERIFY: T24: a real drag and a real login.

### FC-1 [medium] [fixed] The guard forgets a pf token that was not given back, and prints CLEAN
PROBLEM: found in this last check. `MacSystem` ignores an error of `pfctl -X` on purpose, but `Watched` in `state.rs` then always told the guard "given back". If the profile or the time limit stops `pfctl -X`, which run 1 tests for the first time, up to five tokens keep `pf` on after CLEAN.
FIX: `tell_released` first looks if `pf` still has the token. If yes, it stays with the guard, which releases it outside the sandbox. The guard finds a told token by its number, in each format of the list.
VERIFY: fake Mac: each `pfctl -X` of the program fails. Before: CLEAN with five tokens. After: CLEAN with none, and the token of another program stays. `the_texts_of_pfctl_are_read`.

## Low

### FC-2 [low] [fixed] A later token ends the search for one that nobody could read
PROBLEM: found in this last check. `remember` in `clean.rs` removed the mark `Enabling` with the next good token, so the first one stayed on the Mac after CLEAN.
FIX: each `Enabling` waits for its own token.
VERIFY: fake Mac: one `pfctl -E` with an unknown text, later ones good. Before: one token was left.

### FC-3 [low] [fixed] plan has no order of the steps, no waits and no hosts
PROBLEM: found in this last check. `plan` listed only the changes, in the words of the kernel. It did not say that the Mac uses its real address without the VPN, that a Claude session loses the network, or which hosts get traffic. It said 20 loads of `/etc/pf.conf`, and there are 21.
FIX: `plan` prints what happens in order with each wait, each change in plain words, the hosts, and the lists "before" and "after" of the script.
VERIFY: read `scripts/root-probe.zsh plan 1`, `plan 2` and `plan 3`.

### PS-4 [low] [fixed] NOT CLEAN does not say that the probe folder stays
PROBLEM: the owner repaired each line, and the next run then stopped at the folder.
FIX: if something is left and the folder exists, the last line names `cleanup`.
VERIFY: fake Mac, both modes.

### PS-5 [low] [fixed] With Wi-Fi off, the printed command does not bring the network back
PROBLEM: `ifconfig up` does not turn the Wi-Fi switch on, and four values gave the same line.
FIX: one line for the network. It starts with the Wi-Fi switch and the cable.
VERIFY: `each_difference_has_a_line_for_the_owner`.

### PS-7 [low] [fixed] The guard waits without a limit for a tool that does not end after SIGKILL
PROBLEM: a tool that hangs in the kernel stopped the clean-up (`process.rs`).
FIX: one more second after `SIGKILL`, then the guard goes on.
VERIFY: `a_tool_that_does_not_end_does_not_stop_the_guard`.

### PS-8 [low] [fixed] Ctrl-\ removes the last lines: the owner sees no CLEAN and no command
PROBLEM: the key ended the program that prints.
FIX: the script turns Ctrl-\ and Ctrl-Z off while the program runs, and restores the terminal after it.
VERIFY: `the_script_shows_the_last_lines_also_after_other_keys`, without `sudo`.

### PS-9 [low] [fixed] The plan says that lookups fail, but each program gets a false address
PROBLEM: an app can keep the test address.
FIX: the plan says it, and what to do if an app has no connection after CLEAN.
VERIFY: `plan 1`, `plan 2`.

### PS-10 [low] [fixed] A file name can put another command into the printed `sudo rm -rf`
PROBLEM: a name with a quote or a line end came into the command for the owner.
FIX: only letters, digits, dot, minus, underscore and space are permitted in a name.
VERIFY: `root_deletes_only_names_of_the_probe`.

### PS-11 [low] [fixed] redact() does not remove an address with a port
PROBLEM: `<address>:443` stayed in the output.
FIX: the port is removed, then the word is tested again.
VERIFY: `the_output_has_no_address_and_no_path_of_the_owner`.

### PS-12 [low] [fixed] cleanup does not work if the sources do not build
PROBLEM: after a change of the sources, the owner could not clean the Mac.
FIX: see SP-2.
VERIFY: "root-probe.zsh with false programs".

### PS-V1 [low] [fixed] cleanup before a restart compares the network of now with the network of the run
PROBLEM: another Wi-Fi or the VPN gave NOT CLEAN.
FIX: `cleanup` does not compare the network values. Only an interface that the probe turned off counts.
VERIFY: fake Mac: guard killed, then a VPN, then `cleanup`.

### PS-V2 [low] [fixed] If another program turns pf off during the run, the owner is told to turn it on for ever
PROBLEM: the state of `pf` was a value of CLEAN.
FIX: see PS-3. No text tells the owner to run `pfctl -E`.
VERIFY: fake Mac.

### PS-V3 [low] [fixed] Ctrl-Z leaves the Mac locked until the deadline, and the owner sees only "suspended"
PROBLEM: the key stopped all but the guard.
FIX: see PS-8.
VERIFY: the same test.

### PS-V4 [low] [fixed] After a failed start the last line is not CLEAN
PROBLEM: the reason came after the block of the guard.
FIX: `end` in `common/mod.rs` prints the reason, and only then ends the guard. The same defect as SP-V1.
VERIFY: `a_stop_before_the_first_step_ends_with_clean`.

### PS-V5 [low] [fixed] The output of each run starts with paths that have the user name
PROBLEM: `build.zsh` and `root-probe.zsh` printed full paths.
FIX: the lines of the probe have only the file name.
VERIFY: "root-probe.zsh with false programs" looks for the home folder. Checked in all outputs of `plan` and `check`.

### PS-V6 [low] [fixed] If the token of `pfctl -E` cannot be read, the guard releases none of them
PROBLEM: with two new tokens, the guard did not know which one is ours.
FIX: it releases each new token of a `pfctl`. P0 made sure that no other program uses `pf` rules.
VERIFY: `the_texts_of_pfctl_are_read`. Fake Mac.

### PV-8 [low] [fixed] P2.f and P2.e use a counter that each blocked packet of the Mac raises
PROBLEM: `ombra-out` also grows by other programs.
FIX: P2.f sends a TCP SYN in two fragments to the self-test address and counts `ombra-test4`. P2.e stays: it also looks at the counter of the permitted DHCP packets.
VERIFY: fake Mac without reassembly: FAIL. The real fragments: only run 1.

### PV-12 [low] [fixed] A step that ends early gives FAIL to the next check with a fallback that does not fit
PROBLEM: the text named a wrong design change.
FIX: the number -99 and "the step ended early, see the line above". The sleep step has its own name, P9s.
VERIFY: fake Mac of run 3 (report of the engineer).

### PV-13 [low] [fixed] P5 has no UDP echo, and P4 does not say which route is wrong
PROBLEM: one number stood for five routes, and a lookup without an answer had two causes.
FIX: P4 prints 1, 0 or -1 for each route. P5.a prints the growth of `ombra-tun-in`, so an echo is not necessary.
VERIFY: fake Mac with one wrong route.

### PV-V4 [low] [fixed] P9.wake waits for the line "slept" and not for "wake"
PROBLEM: a short wake with a dark screen gave a false FAIL.
FIX: only the wake message ends the wait. The limit does not count the sleep.
VERIFY: fake Mac of run 3 with a late message (report of the engineer).

### PV-V5 [low] [fixed] P7 (a) does not check that the network still works
PROBLEM: a network fault read as "the lock ends the old flows".
FIX: one connect with the group at the end of each window. Without a network, a closed client is no result.
VERIFY: `a_closed_client_is_a_result_only_with_a_network`.

### PV-V6 [low] [fixed] P5.dns-out counts queries that the probe itself causes
PROBLEM: questions from before the publish were in the number.
FIX: only the time of the lookup in P5.a counts. The total is a second number.
VERIFY: fake Mac.

### PV-V7 [low] [fixed] P2.b, P2.c and P5.b print no label counter, so their result cannot name the cause
PROBLEM: an owner lookup that failed and a lost packet looked the same.
FIX: the growth of `ombra-out`, `ombra-in` and the failed lookups.
VERIFY: fake Mac with a failed owner lookup.

### SP-1 [low] [fixed] After a failed copy, `run` still starts the probe as root
PROBLEM: `set -e` has no effect in a function that is called with `||`.
FIX: a failed `mktemp` or `cp` ends the script before `sudo` and leaves no folder.
VERIFY: "root-probe.zsh with false programs".

### SP-3 [low] [fixed] After a stop before the first change, the owner is told to run a command that nobody printed
PROBLEM: each last line other than CLEAN had the same advice.
FIX: each end before the first change says "Nothing was changed", and the script explains it.
VERIFY: `an_end_before_the_first_change_says_so`.

### SP-4 [low] [fixed] The check "sudo starts no shell" passes four forms of a forbidden call
PROBLEM: the check looked for wrong calls, and there are many forms.
FIX: `test.zsh` takes each permitted call out, and then the word must not be there. It also tests itself with seven wrong calls.
VERIFY: the check itself.

### SP-5 [low] [fixed] The scripts and the daemon in the package belong to user 501
PROBLEM: `pkgutil --flatten` takes the owner of this Mac.
FIX: `cpio` with the owner 0:0 and `xar --distribution`. The build stops for another owner.
VERIFY: `build.zsh`. That Installer accepts this form: only P10.

### SP-6 [low] [fixed] The package contains the account name of the person who builds it
PROBLEM: the table of the package had the name and the ID.
FIX: `xar --distribution` leaves them out, and the build stops if one is there.
VERIFY: `build.zsh`, both packages.

### SP-7 [low] [fixed] The check "package scripts use absolute paths" knows only 17 program names
PROBLEM: a new program without a path was not found, and ran on this Mac in the test.
FIX: the copies in the test have `PATH=/nowhere`.
VERIFY: `the_scripts_obey_the_rules_for_root`, and each other test of `run.sh`.

### SP-8 [low] [fixed] In run 3, root takes programs from a folder of the user during the full run
PROBLEM: another process of the user could change a daemon before root starts it.
FIX: the daemons and the plist go into the folder of root before the first install. The hash line is gone. MP-28 stays for the time before the start.
VERIFY: fake Mac of run 3: the folder of the user goes away after the start.

### SP-9 [low] [fixed] After a stop of SIGNED=1, an older ad-hoc package stays in build/
PROBLEM: the owner could publish the wrong file. Another value of `SIGNED` counted as unset.
FIX: the build deletes old packages first. `SIGNED` permits only 0, 1 or no value.
VERIFY: by hand (report of the engineer).

### SP-10 [low] [fixed] Ctrl-C ends build.zsh without its exit function
PROBLEM: temporary folders stayed, and the signing keychain could stay open.
FIX: traps for INT and TERM that call `finish` themselves, in `build.zsh` and `test.zsh`.
VERIFY: by hand (report of the engineer).

### SP-11 [low] [fixed] The last check of the hash passes if the hash of the packed app cannot be read
PROBLEM: an empty text is in each file.
FIX: the hash is read in its own statement, so an error stops the build.
VERIFY: a copy with an app without a signature stops (report of the engineer).

### SP-12 [low] [fixed] The check "guard of the root probe" does not see if the guard stays in the session of the main program
PROBLEM: without `setsid`, all tests passed.
FIX: `Session::start` in `probe_guard.rs` asks for the session of the guard.
VERIFY: without `setsid`, nine tests fail (report of the engineer).

### SP-V1 [low] [fixed] After an error between Begin and the first step, the last line is not CLEAN
PROBLEM: see PS-V4.
FIX: see PS-V4.
VERIFY: the same test. Fake Mac: a sandbox that does not start.

### AP-5 [low] [fixed] The TimelineView of Settings ticks each minute after the window is closed
PROBLEM: SwiftUI keeps the closed window and its views.
FIX: `WhileShown` takes the view away while the window is closed. The window itself stays in memory: SwiftUI has no way to release it (DESIGN §8.3).
VERIFY: a test app with a tick each second (report of the engineer).

### AP-6 [low] [fixed] The status panel puts an opaque fill over the glass, so the glass is hidden
PROBLEM: the comment in `Theme.swift` said the opposite.
FIX: the comments and DESIGN §8.4 say that only the edge of the glass is visible. The look stays: a translucent fill makes the contrast test false.
VERIFY: all pictures: the edge is clean.

### AP-7 [low] [fixed] The brew commands end with a full stop that looks like a part of the command
PROBLEM: a copy of the line gives a wrong name to Homebrew.
FIX: `ServiceText.reinstall` ends with the command. The text of `tooOld` stays: it is a sentence that nobody can select.
VERIFY: `theCommandForHomebrewHasNothingAfterIt`.

### AP-8 [low] [fixed] Four texts are wrong in the state in which they show
PROBLEM: "use TCP/TLS" also came in TCP/TLS, way 1 also without a state, and an old version stayed after a loss.
FIX: three conditions in the app. For the texts in the phase `off`: a rule for the daemon in DESIGN §7.4, its test comes in M1.
VERIFY: `useTcpTlsComesOnlyWithThePortalTextAndOnlyInStealth`, `aLostSessionTakesTheStateAndThePendingCommandAtOnce`.

### AP-9 [low] [fixed] In recovery mode Settings shows switches that can only fail
PROBLEM: the service refuses each setting without an account.
FIX: the section Connection shows only with an account.
VERIFY: picture `14-settings-service-fault`.

### AP-10 [low] [fixed] After 10 s in "Connecting" the menu grows, and "Use TCP/TLS" comes to the place of "Settings"
PROBLEM: the long text was above the main button.
FIX: the portal text is below Disconnect and directly above its own button.
VERIFY: pictures 2 and 5: Disconnect is in the same place.

### AP-11 [low] [fixed] If the daemon hangs in a disconnect, the menu says "Disconnecting" for ever and shows no way out
PROBLEM: a command without an answer had no limit.
FIX: after 15 s the ways 2 and 3 show. The session stays.
VERIFY: `withoutAnAnswerForFifteenSecondsTheWaysOutShow`, picture `10-disconnect-hangs`.

### AP-12 [low] [fixed] The login item is not registered if the login already exists or if its answer is lost
PROBLEM: a locked Mac then has no icon after a restart.
FIX: a line in the menu while the wish is on. The app registers nothing by itself: this could change a choice of the user.
VERIFY: picture `11-login-item-off`. T19b.

### AP-13 [low] [fixed] The old-connections sentence shows twice, and "TCP/TLS" breaks across two lines
PROBLEM: the hint and the detail had the same sentence.
FIX: a short hint in "Connected" without a problem. The portal text has the full width now.
VERIFY: `theHintIsThereWhileOldFlowsAreOpenAndTheWishIsOn`, picture 3.

### AP-V2 [low] [fixed] Connect in Settings does not say that the Mac loses its internet outside the tunnel
PROBLEM: only the menu had the notice.
FIX: it is the footer of the first section.
VERIFY: picture `12-settings-off`.

### AP-V3 [low] [fixed] If Disconnect fails, the same sentences are on the screen two times
PROBLEM: the problem and the command error have the same code.
FIX: a code that is on the screen does not show again.
VERIFY: `theTextOfACodeIsOnTheScreenOneTime`.

### AP-V4 [low] [fixed] No code makes Escape close the menu, although DESIGN §8.4 lists this key
PROBLEM: the window of a `MenuBarExtra` ignores the key.
FIX: a hidden button with `.cancelAction` that calls `dismiss()`.
VERIFY: a test app (report of the engineer). A real click: T24.

### AP-V5 [low] [fixed] After a crash of the service, the icon shows "off" for up to 15 s, while the Mac is locked
PROBLEM: "Checking" had one icon.
FIX: with the last wish on: the blocked icon, and "This Mac can be without internet."
VERIFY: `withoutAStateTheIconKeepsTheWish`.

### AP-V6 [low] [fixed] The Settings window is 752 pt high and cannot get smaller
PROBLEM: it does not fit on a MacBook with "Larger Text".
FIX: 500 x 720 pt, resizable down to 400 pt of content. The form scrolls.
VERIFY: a test app (report of the engineer). The display setting itself: T24.

## Open

Not fixed:
1. AP-8: the test that the daemon sends only `serviceFault`, `unlockFailed` or null in the phase `off`. `view` comes in M1.
2. MP-28 stays: a hostile program of the user can change the files between the build and the start as root. The script prints it.
3. The probe has a small gap in run 3: after a `kill -9` in the moment before `installd` makes its first file, the clean-up does not wait for this install. `cleanup` removes what then comes.
4. Pictures 4, 10 and 11 have one transparent row of pixels at the top, and a switch that is on is grey. Both come from the tool that makes the pictures. In Settings, two sentences say "in Settings" (pictures 12 and 13), and picture 15 shows the ways out two times.

Only the owner can prove, with the three runs of the probe:
5. Each step as root: `pf`, `utun`, routes, DNS keys, `launchd`, sleep, and the clean-up of the guard on the real system.
6. The script with the real `sudo`: the password in a pipeline, Ctrl-C, the Return key of runs 2 and 3, and the keys that are off.
7. If the kernel takes a raw packet with a foreign source (P5.d) and TCP fragments (P2.f). If not, these checks are SKIP.
8. If Installer accepts the new form of the package, if it removes the owner 0:0, and if macOS lets root delete the test app (P10).
9. The names in the power log and in the sandbox log, and which wake messages come (P9s, P8, P9.a).

Only the owner can prove, with the app on a real Mac:
10. T24: Escape, the drag of the icon, a start by hand, a login, "Larger Text", the service off and on, a held key.
11. T19b: what macOS keeps of the login item after an uninstall without `--zap`.
12. If a window at each start by hand is right. If not: remove the two lines with `start` in `applicationDidFinishLaunching`, and write in the README that a second open shows Settings.
