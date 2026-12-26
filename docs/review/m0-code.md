# Review: the code of M0

Reviewed: `daemon/`, `Sources/OmbraKit`, `Tests/`, `fixtures/` and `packaging/`, against `docs/DESIGN.md`, before the root probe. Nothing ran as root, and nothing changed the network of the Mac.
Method: six lenses (ABI and system calls AB, lock logic LG, IPC and Swift IP, install, files and sandbox IN, test quality TQ, simplicity SC). A second reviewer tried to disprove each finding, and gave it its final severity and fix. IDs with `V` are findings of the second reviewers.
After the fixes, a last check undid them one by one in a copy (about 100 mutations) and looked for a test that fails. IDs with CK are findings of this last check. No finding was critical or high after the second review. Tests before and after: Rust 163 and 197, Swift 30 and 32, package scripts 26 and 32, C cases of the shim 11 and 13.

VERIFY names a test. `run.sh` is `packaging/test/run.sh`, and Pn is a step of the root probe (DESIGN §15.3).

## Medium

### LG-1 [medium] [fixed] The 5 s look cannot see that `pf` is off, and the fake hides it
PROBLEM: `Machine::tick` in `machine.rs` read only sysctls. The word `pf` in `net.filter_state` stays after `pfctl -d` of another program. So the Mac could be open for up to 60 s, and the fake said the opposite.
FIX: `tick` also does the self-test for IPv4. It starts `pfctl` two times each 5 s. The fake gives the word as the kernel does. A fast `ECONNREFUSED` is not used as a proof: a router can also send a reset.
VERIFY: `a_tick_finds_that_pf_is_off_and_starts_the_lock_at_once`, and the random walk. P2 reads the sysctl after `pf` went off. T10.

### LG-3 [medium] [fixed] A fault that stays flushes all states at each 5 s tick and cuts the tunnel
PROBLEM: each fault in step 2 or 4 of the lock kept the flush planned (`machine.rs`). With a new output format of `pfctl`, each tick cut each connection in the tunnel.
FIX: two debts. `flush` is for steps 1 to 3 and ends after a flush behind closed rules. `foreign` is for a main ruleset that was not known to be good, and gives one flush when it is good again.
VERIFY: `a_fault_that_stays_does_not_cut_the_tunnel_at_each_tick`. The random walk demands a reason for each flush.

### IN-1 [medium] [fixed] `(deny default)` of version 1 leaves about 50 operations open
PROBLEM: in the profile (`sandbox.sb`), code in the daemon could write the NVRAM, and read the arguments, the environment and the open files of all processes.
FIX: a second rule denies them, with links, clones, code mapping and quotas. `kern.proc*` is closed for `sysctl`.
VERIFY: `other_processes_and_the_registry_of_this_mac_are_closed`. The same calls work before the profile.

### IN-2 [medium] [fixed] A forked child with `setsid` keeps the record lock, so each later start ends before the lock decision
PROBLEM: launchd ends only the process group of its job. A child with its own group could hold `ombrad.lock` for ever (`sandbox.sb`, `files.rs`).
FIX: the profile denies `setsid` and `setpgid`. The second part of the proposal, `SIGKILL` for the holder of the lock at a start, changes a rule of §5.2. The lead decided it after this review (see Open, 1).
VERIFY: `a_child_cannot_leave_the_process_group_of_the_daemon`.

### IN-3 [medium] [fixed] Code in the sandbox can leave a pipe, a folder or an immutable file in the state folder
PROBLEM: no later start, Disconnect, `--cleanup` or install removed such a file (`sandbox.sb`).
FIX: only normal files can be made. `STATE` and `core` cannot be made, deleted, renamed or swapped, and no mode, owner, access list, flag or attribute can change in the folder. `Files::open` makes `core` before the sandbox.
VERIFY: `the_state_folder_has_only_normal_files_and_nobody_changes_their_attributes`, `each_open_makes_the_folder_of_the_core_and_keeps_an_old_one`.

### IN-7 [medium] [fixed] Each load of the rules needs an answer of `opendirectoryd`
PROBLEM: the DHCP rules had the name `root` (`pf.rs`). Without an answer of the directory service, `pfctl` loads no rule. The profile had one more service open only for this.
FIX: `user 0` in the four rules and in the fixtures. The lookup of the service is closed.
VERIFY: `each_user_and_each_group_is_a_number_and_pfctl_needs_no_directory_service`, `the_profile_opens_these_doors_and_no_other_one`.

### TQ-1 [medium] [fixed] No test sees the arguments of a `pfctl` command or the token steps of `MacSystem`
PROBLEM: an error in these lines (`pf.rs`, `sys/mod.rs`) runs as root. Without the anchor, `-F all` deletes all rules of the Mac.
FIX: a scripted `pfctl` in the tests. A test that would start the real one without `-n` stops with a panic.
VERIFY: `each_command_has_exactly_these_arguments`, `a_new_token_releases_only_another_token_and_a_clear_releases_the_last_one`.

### TQ-2 [medium] [fixed] The body of the self-test for a real packet never runs in a test
PROBLEM: a wrong address, interface or order of the counters in `pf.rs` was not found.
FIX: `test_packet` takes the connect function as a parameter. An error of `getifaddrs` stays without a test, because no test can cause it.
VERIFY: `the_self_test_reads_the_labels_before_and_after_one_packet_to_the_address_of_its_family`.

### TQ-3 [medium] [fixed] `filter_state` can be inverted or read the wrong sysctl, and the suite passes
PROBLEM: the live test in `pf.rs` only looked if there are values.
FIX: `state_from` takes the function that reads.
VERIFY: `each_sysctl_goes_to_its_own_field`.

### TQ-4 [medium] [fixed] Many lines of the sandbox profile have no test, in both directions
PROBLEM: a line of `sandbox.sb` could be missing or too wide, and only the root run would show it.
FIX: one test with real calls for the devices, files, Mach services, signals and sockets of the profile. Names in a list of permitted files stay a matter for review.
VERIFY: `the_profile_opens_these_doors_and_no_other_one`, `the_sockets_and_the_dynamic_store_of_the_daemon_work`. P8.

### TQ-5 [medium] [fixed] The live monitor test asserts almost nothing
PROBLEM: a wrong store key or pattern in `monitor.rs` was not found.
FIX: `watched()` gives the five keys and the pattern, and the test has them as literals. The live test reads one snapshot.
VERIFY: `a_change_of_five_keys_and_of_each_service_is_watched`, `the_live_choice_of_this_mac_is_never_a_tunnel`.

### TQ-6 [medium] [open] Some code runs only as root, and the probe steps did not check it
PROBLEM: no test without root finds a wrong MTU, a wrong unit of the control socket, a `dns_intact` that is always false, or a watch that never calls (`utun.rs`, `dns.rs`, `monitor.rs`).
FIX: the parts without root are in unit tests now. For the others, P1, P5 and P9 have new checks.
VERIFY: `a_route_is_ours_only_if_it_goes_to_the_open_device`, `a_result_of_0_is_an_error`. The rest is open until the probe: P1, P5, P6, P9.

### TQ-10 [medium] [fixed] The fake cannot give "no result" for one family
PROBLEM: the property test never saw a network without IPv6, so it did not find the lock at each tick of L1.
FIX: `Model.has_v6` in `fake.rs`. The random walk changes it.
VERIFY: `no_random_event_with_random_faults_opens_the_lock`, `a_result_counts_only_on_its_network_and_only_with_an_address`.

### TQ-V1 [medium] [fixed] The question for the owner of a route is tested only for the answer "other"
PROBLEM: a function in `sys/mod.rs` that always gives "ours" passed the suite. `utun_close` had no test with a device.
FIX: a test with a socket in place of the device and the loopback interface.
VERIFY: `a_route_is_ours_only_if_it_goes_to_the_open_device`.

### TQ-V2 [medium] [fixed] No test looks at the DNS keys after a Replace that failed
PROBLEM: the keys named a closed device, and no test of `machine.rs` saw it.
FIX: two assertions, together with L4.
VERIFY: `a_fault_at_each_call_of_each_way_is_reported_and_the_next_try_repairs_it`, and the random walk.

## Low

### CK-1 [low] [fixed] After another program emptied our anchor, a Replace before the next look hides it
PROBLEM: LG-4 was fixed only in `Machine::lock`. If a new config came in the 5 s before the tick, Replace loaded the rules without a flush. States from the open time stayed for ever, with `lock = ok`.
FIX: `replace` in `machine.rs` first looks if the anchor is empty. If it is, or if nobody knows, it does the full lock. The cost is one more `pfctl` for each Replace.
VERIFY: `an_anchor_that_another_program_emptied_gets_its_rules_and_one_flush` and a new event of the random walk. Both failed before.

### CK-2 [low] [fixed] A test run fails if an older run with the same process ID was aborted
PROBLEM: the temporary folders of the tests in `files.rs`, `ipc.rs` and `sandbox.rs` had the process ID in the name. An aborted run leaves them, and macOS gives the ID again. One run of the last check failed for this reason.
FIX: the names have the time in place of the ID.
VERIFY: a run with the process ID of 72 old folders passes. It had 29 failures before.

### CK-3 [low] [fixed] No test: a tick repairs routes and DNS also while the lock is broken
PROBLEM: a mutation of the last line of `Machine::tick` survived.
FIX: one more case in the test of LG-V1. The code was correct.
VERIFY: `an_error_at_one_repair_does_not_stop_the_others_and_the_next_tick_tries_again`.

### LG-2 [low] [fixed] `pf_enable` can release the token that it just got, and so turn `pf` off
PROBLEM: after `pfctl -d`, the kernel can give the old number again (`sys/mod.rs`).
FIX: the old token is released only if its number is different.
VERIFY: `a_new_token_releases_only_another_token_and_a_clear_releases_the_last_one`.

### LG-4 [low] [fixed] No flush after another program emptied our anchor
PROBLEM: flows from the open time stayed open while the lock said `ok` (`machine.rs`).
FIX: `lock` looks at the anchor before it loads. Empty: flush. An error: the debt `foreign` of LG-3. See also CK-1.
VERIFY: `an_anchor_that_another_program_emptied_gets_its_rules_and_one_flush`.

### LG-5 [low] [fixed] The rules use the name `root`
PROBLEM and FIX: the same as IN-7.
VERIFY: see IN-7.

### LG-6 [low] [fixed] No test covers the `pfctl` arguments, the token steps or the partial failures of `MacSystem`
PROBLEM and FIX: the same as TQ-1. One part has no test: `dns_publish` drops the session after an error. A test would write to the store.
VERIFY: see TQ-1. P5 for the session.

### LG-7 [low] [fixed] Four mutations of `Machine` survive
PROBLEM: two of them cut the tunnel with a flush that is not necessary.
FIX: tests. The code was correct.
VERIFY: `a_repair_keeps_lan_and_a_check_after_lan_off_does_not_flush_again`, `a_wish_after_an_unlock_locks_again_with_all_steps`, and the random walk.

### LG-8 [low] [rejected] A failed self-test with a good anchor call never leads to a repair
PROBLEM: another root program can set `skip` on the physical interface. The lock then stays `broken`.
FIX: none in the code. The state is honest, and a reload would remove rules of other programs. DESIGN §9.4 names the case and the command.
VERIFY: `a_broken_lock_does_not_stop_the_tunnel_or_its_repair` for the state.

### LG-9 [low] [fixed] `first_filter_rule` accepts a main ruleset that never runs our scrub rule
PROBLEM: without the scrub call, fragments go around the group test (`pf.rs`).
FIX: the exact scrub call of Apple must be there, with no `no scrub` before it. Other scrub lines are permitted.
VERIFY: `only_the_exact_apple_anchor_call_is_the_first_filter_rule`. P2 proves the text.

### LG-10 [low] [fixed] No test proves that `run` kills and reaps a child that is too slow
PROBLEM: a `pfctl` that lives on could load old rules later (`pf.rs`).
FIX: a test that asks for the process after the limit. The code was correct.
VERIFY: `after_the_limit_the_child_is_gone_and_no_zombie_is_left`.

### LG-11 [low] [fixed] The time limit does not stop a child that writes all the time
PROBLEM: `poll` in `pf.rs` always had new output, so the limit of 5 s never came.
FIX: `exchange` looks at the deadline in each round.
VERIFY: `a_child_that_writes_all_the_time_is_killed_at_the_limit`.

### LG-12 [low] [fixed] The contract "after an `Err` the old rules are still loaded" is false
PROBLEM: `pfctl` can change the kernel and then reach its time limit (`sys/mod.rs`).
FIX: a corrected contract. The fake can fail after its work.
VERIFY: `a_fault_at_each_call_of_each_way_is_reported_and_the_next_try_repairs_it` runs with both kinds of faults.

### LG-13 [low] [fixed] `reconcile` hides a failed Replace behind `Fault::Lock`
PROBLEM: the core would get "applied" for a config that is not applied (`machine.rs`).
FIX: a fault of the device comes first. `status().lock` shows the other one.
VERIFY: `a_device_stays_open_without_a_reader_while_the_rules_name_it`.

### LG-V1 [low] [fixed] A repair that fails one time is not tried again for up to 60 s
PROBLEM: the status stayed good with a lost route or DNS key (`machine.rs`).
FIX: the flag `lost`: the next tick tries again.
VERIFY: `an_error_at_one_repair_does_not_stop_the_others_and_the_next_tick_tries_again`.

### LG-V2 [low] [fixed] More mutations survive, two of them in the self-test
PROBLEM: no test for two DNS servers, for a lock after an unlock, and for an error of the counters.
FIX: tests. The code was correct.
VERIFY: `each_dns_server_has_its_route_and_its_look`, `rules_that_did_not_load_load_again_also_with_a_device`, and the test of TQ-2.

### LG-V3 [low] [fixed] The property test never asks if a flush was necessary
PROBLEM: the fake also accepted a flush in front of open rules (`fake.rs`).
FIX: such a flush does not end the old states. The walk demands a reason for each flush.
VERIFY: `no_random_event_with_random_faults_opens_the_lock`.

### IN-4 [low] [fixed] A failed read of the rules counts as "no rules", and the install then opens the lock
PROBLEM: `pfctl` ends with 0 also after a read that failed (`postinstall`).
FIX: a second look at both outputs. Only three known lines mean "no rules". Else the install stops.
VERIFY: `run.sh`: `an_unknown_error_of_pfctl_is_not_taken_as_no_rules`, `the_known_lines_of_pfctl_mean_no_rules`. P10 proves the three lines as root.

### IN-5 [low] [fixed] An error of a here-document is not seen, and a full disk removes the help text
PROBLEM: the shell writes a here-document to a file (`preinstall`, `postinstall`).
FIX: `fail` uses one `echo`. Each write has its own `|| fail`.
VERIFY: `run.sh`: `a_full_disk_still_prints_the_ways_out`, `a_plist_text_that_cannot_be_read_stops_before_the_start`.

### IN-6 [low] [fixed] The parent of the state folder is not checked
PROBLEM: a user who can write there can rename the state folder and turn the wish off (`preinstall`).
FIX: the check of the other folders also runs for it. The message names the repair command.
VERIFY: `run.sh`: `each_failed_check_leaves_the_old_daemon_running`.

### IN-8 [low] [fixed] A state folder that could not be made stays an error until the process ends
PROBLEM: after the sandbox no folder can be made (`files.rs`), so each Connect failed until a restart.
FIX: a failed `mkdir` is an error of `Files::open` with the step `NO_FOLDER`: the wish is off, and the daemon goes to recovery mode. "Try again" starts a new process. The same change as SC-V1.
VERIFY: `an_absent_folder_that_cannot_be_made_is_the_one_error_with_the_wish_off_and_the_next_start_makes_it`.

### IN-9 [low] [fixed] `check_folder` does not see an access list that lets a user write
PROBLEM: the mode of a folder does not show an access list (`preinstall`).
FIX: `ls -lde` must print exactly one line.
VERIFY: `run.sh`: `each_failed_check_leaves_the_old_daemon_running`, case `helpers_acl`.

### IN-10 [low] [fixed] Each `pfctl` run writes 14 denials to the system log
PROBLEM: step P8 of the probe could never pass.
FIX: `no-report` for the harmless questions (`sandbox.sb`), and an exact list of permitted lines in P8.
VERIFY: by hand with `log show`: 0 lines for one run. P8.

### IN-V1 [low] [fixed] A wrong file with the name `starts` stops the count for ever
PROBLEM: a crash loop never reached recovery mode (`files.rs`).
FIX: such a file counts as 0 and is replaced.
VERIFY: `a_wrong_file_with_the_name_starts_counts_as_0_and_is_replaced`.

### IN-V2 [low] [fixed] The core opens `core/config.json` without the safe open
PROBLEM: a pipe or a very large file can stop the start before `Control` runs.
FIX: `Files::check_core`. `main` must call it before `Manager::new` in M1.
VERIFY: `the_core_gets_only_a_normal_config_of_a_normal_size`. The call itself is a test of `main` in M1.

### IN-V3 [low] [fixed] The result 0 of the sandbox call is taken as proof
PROBLEM: the function is not public. If macOS keeps only its name, the daemon has no sandbox and nobody knows it (`sandbox.rs`).
FIX: after the call, an open of `/sbin/pfctl` must give `EPERM`.
VERIFY: `a_missing_parameter_or_function_is_an_error`.

### IN-V4 [low] [fixed] The serial number of the Mac stays readable in the profile
PROBLEM: `iokit-get-properties` was open (`sandbox.sb`).
FIX: denied.
VERIFY: `other_processes_and_the_registry_of_this_mac_are_closed`.

### IP-1 [low] [fixed] The fake client does not behave like `XPCClient`
PROBLEM: it lost a reply if two commands waited, and it took commands without a session (`Fakes.swift`).
FIX: each waiting reply has its command. A send without a session gives nil.
VERIFY: `theFakeClientEndsCommandsAsTheRealOne`, `aDisconnectGetsItsAnswerWhileALoginWaits`.

### IP-2 [low] [fixed] No test checks that five commands refuse an unknown field
PROBLEM: a variant without braces in `protocol.rs` accepts each field.
FIX: a test for each command of the fixture. The code was correct.
VERIFY: `each_command_refuses_an_unknown_field`.

### IP-3 [low] [fixed] `Request::decode` accepts a JSON list as a command
PROBLEM: `serde` reads a tagged enum also from a list, and finds no unknown field there (`protocol.rs`).
FIX: the text must start with `{`.
VERIFY: `a_text_that_is_not_one_object_is_refused`.

### IP-4 [low] [fixed] A wrong `OMBRA_APP_CDHASH` gives a daemon that has no listener
PROBLEM: the build showed no error (`ipc.rs`).
FIX: an assert at compile time.
VERIFY: `a_hash_has_exactly_40_hexadecimal_digits`, and by hand: the build stops for a wrong form.

### IP-5 [low] [fixed] The test of the reply contract waits for ever when a reply is lost
PROBLEM: the call of libxpc has no time limit (`ipc.rs`).
FIX: it runs in its own thread, and the test waits at most 10 s.
VERIFY: `requests_replies_and_pushes_go_through_the_shim` fails after 10 s with a lost reply.

### IP-V1 [low] [fixed] Step P9 (c) of the probe cannot be done
PROBLEM: no argument of `ipc::listen` gives a pin error.
FIX: DESIGN §15.3: (c) is a daemon with the hash of another program. (d) is a name that launchd does not know.
VERIFY: `the_shim_keeps_its_contract` has the pin errors. P9.

### AB-1 [low] [fixed] Nothing connects an `ioctl` number with the size of its argument
PROBLEM: a wrong pair reads outside the struct as root (`utun.rs`).
FIX: `Request<T>` gives each number the type of its argument.
VERIFY: the compiler: a wrong pair does not build.

### AB-2 [low] [fixed] No test proves that the DNS session asks for session keys
PROBLEM: without the option, the keys stay after a crash (`cf.rs`).
FIX: there is one constructor, and it always sets the option.
VERIFY: `each_session_asks_for_session_keys`. P6 proves that `configd` removes the keys.

### AB-3 [low] [fixed] No test calls `power::watch`
PROBLEM: the linker did not check two of the three IOKit functions (`power.rs`).
FIX: a test starts the watch without root.
VERIFY: `a_watch_starts_without_root_and_macos_takes_an_answer_on_its_port`.

### AB-4 [low] [fixed] The size limit of the shim has no twin
PROBLEM: the C test followed the macro of `xpc_shim.c`.
FIX: a `_Static_assert` with 4096 in `test_shim.c`.
VERIFY: `the_shim_keeps_its_contract`.

### AB-5 [low] [fixed] The route socket and the self-test socket do not have `FD_CLOEXEC`
PROBLEM: `pfctl` would get a route socket of root (`route.rs`, `pf.rs`).
FIX: one shared `socket` in `sys/mod.rs`.
VERIFY: `no_child_gets_the_route_socket`, `the_control_socket_does_not_wait_and_no_child_gets_it`.

### AB-6 [low] [fixed] The lengths for the kernel are literals
PROBLEM: a changed buffer in `utun.rs` keeps the old length.
FIX: `size(&value)`.
VERIFY: no test is necessary. The length comes from the value.

### AB-V1 [low] [fixed] Nothing proves that the answer to a sleep message reaches macOS
PROBLEM: without the answer, each sleep waits 30 s (`power.rs`).
FIX: the test answers on the port of the watch, and macOS takes it.
VERIFY: `a_watch_starts_without_root_and_macos_takes_an_answer_on_its_port`. P9 for a real sleep.

### TQ-7 [low] [fixed] Names that Rust, Swift and the package scripts share are written three times
PROBLEM: a different service name or anchor was not found.
FIX: one test compares them.
VERIFY: `the_names_are_the_ones_of_the_package_and_of_the_app`, and each call of `pfctl` in `run.sh`.

### TQ-8 [low] [fixed] Three behaviours of `Machine` have no test
PROBLEM: one flush after LAN off, LAN in a repair by the tick, and the order of the faults.
FIX: tests for the first two. The third part wanted the opposite order of LG-13 and is rejected.
VERIFY: `a_repair_keeps_lan_and_a_check_after_lan_off_does_not_flush_again`.

### TQ-9 [low] [fixed] The tests with the name "is killed" pass if the child is never killed
PROBLEM and FIX: the same as LG-10.
VERIFY: see LG-10.

### TQ-11 [low] [fixed] No test sees the answer to a sleep message
PROBLEM: `power.rs` could answer with a wrong number or not at all.
FIX: the watch has the answer function as a field, and the test has a recorder.
VERIFY: `only_the_wake_message_calls_the_closure_and_each_sleep_message_gets_one_answer`.

### TQ-12 [low] [fixed] The size test of the shim uses the constant that it must check
PROBLEM and FIX: the same as AB-4.
VERIFY: see AB-4.

### TQ-13 [low] [fixed] The shellcheck test reports `ok` when shellcheck is not installed
PROBLEM: the result of `run.sh` was not true.
FIX: the word `SKIPPED` and a count.
VERIFY: the last line of `run.sh`.

### TQ-14 [low] [fixed] The test of `has_v6` depends on the IPv6 state of the Mac
PROBLEM: without IPv6, a function that ignores the interface passed (`pf.rs`).
FIX: a question for the loopback address, which only `lo0` has.
VERIFY: `an_interface_without_a_global_ipv6_address_has_no_ipv6_result`.

### TQ-15 [low] [fixed] The test of the wrong requests passes with an empty list
PROBLEM: nobody counted the examples (`protocol.rs`).
FIX: the test demands 12.
VERIFY: `each_wrong_request_of_the_fixture_gets_its_code`.

### TQ-16 [low] [fixed] Time limits, `fsync` and close-on-exec have no test
PROBLEM: mutations of them survived (`files.rs`, `pf.rs`, `sys/mod.rs`).
FIX: tests for what a test can see. `fsync` and `O_EXCL` have a comment: only a power failure or a race shows them.
VERIFY: `no_child_process_gets_a_descriptor`, `the_sleep_waits`, `the_test_connect_ends_after_200_ms_without_an_answer`.

### TQ-V3 [low] [fixed] Some tests demand the behaviour that L1, L2 and L3 change
PROBLEM: the old tests of `machine.rs` had single repairs and sample addresses.
FIX: they changed together with the code.
VERIFY: the tests of L1 to L3 below.

### TQ-V4 [low] [fixed] The debounce test goes around the callback of `configd`
PROBLEM: a callback that does nothing passed (`cf.rs`).
FIX: the test calls the real callback. A test for `sc`.
VERIFY: `all_changes_in_the_delay_give_one_call_and_a_later_change_gives_one_more`, `a_result_of_0_is_an_error`.

### TQ-V5 [low] [fixed] The helper `denied` cannot tell the profile from a normal file mode
PROBLEM: it also accepted `EACCES` (`sandbox.rs`).
FIX: only `EPERM`.
VERIFY: all tests of the profile.

### TQ-V6 [low] [fixed] No test gives the listener an error event
PROBLEM: the shim ignored the end of its listener, and no test saw it.
FIX: two new cases in `test_shim.c`, together with L5.
VERIFY: `the_shim_keeps_its_contract` (13 cases).

### TQ-V7 [low] [fixed] `run.sh` reports success if it finds no test
PROBLEM: a test with another form of its first line did not run.
FIX: the script compares the two counts.
VERIFY: the last line of `run.sh`.

### TQ-V8 [low] [fixed] No test for an error when `postinstall` makes the helper folder
PROBLEM: the script could go on without the folder.
FIX: a test. The code was correct.
VERIFY: `run.sh`: `a_new_helper_folder_that_is_not_ready_stops_before_the_start`.

### TQ-V9 [low] [fixed] No test for a `pfctl` list that stops in the middle
PROBLEM: half a list could count as the full list (`pf.rs`).
FIX: each unknown error text is also tested with lines on stdout. The code was correct.
VERIFY: `a_read_that_failed_with_exit_0_is_an_error_and_not_an_empty_text`.

### SC-1 [low] [fixed] The LAN switch has its own second lock path
PROBLEM: this path forgot a flush after a fault (`machine.rs`).
FIX: it is deleted. A LAN switch is a full lock.
VERIFY: `lan_off_with_a_broken_lock_flushes_one_time`, `lan_off_flushes_the_states_and_lan_on_does_not`.

### SC-2 [low] [fixed] The library crate hides dead root code and puts the test double into the product
PROBLEM: in a library, each `pub` item counts as used.
FIX: `lib.rs` is deleted. The probe takes five modules with `#[path]`. `fake.rs` is only in a test build.
VERIFY: a skeleton of the probe builds, links the shim and runs. The release binary has no text of the fake.

### SC-3 [low] [fixed] `cf.rs`: a reader that nobody calls, a converter that only tests use, two constructors
PROBLEM: unsafe code without a user.
FIX: deleted, or moved into the tests.
VERIFY: `the_live_store_answers_reads_without_root`.

### SC-4 [low] [fixed] `Snapshot` and `Service` copy the store values into a second set of types
PROBLEM: about 40 lines with no gain (`monitor.rs`).
FIX: `Snapshot` holds the store map.
VERIFY: `a_store_without_our_keys_or_with_values_of_a_wrong_type_gives_no_choice_and_no_vpn`.

### SC-5 [low] [fixed] The packet helpers of the bridge are in the root module
PROBLEM: the rule of F10 needed an exception that no text had.
FIX: the code stays in `utun.rs`. DESIGN §5.1 names the four permitted items.
VERIFY: a test in M1 searches `bridge.rs` and `engine.rs`.

### SC-6 [low] [fixed] Three modules each make their own socket, socket address and sysctl read
PROBLEM: `FD_CLOEXEC` was missing in two of them (AB-5).
FIX: one function each in `sys/mod.rs`, with asserts for the layouts.
VERIFY: `the_test_connect_works_on_loopback_for_both_families`, `a_message_has_the_bytes_that_a_c_program_makes_with_the_structs_of_the_sdk`.

### SC-7 [low] [fixed] `RouteOwner` has three values, but the daemon reads only one
PROBLEM: more code than necessary in the trait.
FIX: `route_is_ours -> Result<bool, Error>`.
VERIFY: `a_route_is_ours_only_if_it_goes_to_the_open_device`.

### SC-8 [low] [fixed] Public items without a user, and an open parameter at the security boundary
PROBLEM: the caller of `ipc::listen` could give another console path.
FIX: the path is a private constant. Other items are private or deleted.
VERIFY: `the_names_are_the_ones_of_the_package_and_of_the_app`.

### SC-9 [low] [fixed] Comments that are wrong or repeat the code
PROBLEM: some comments did not agree with the code.
FIX: corrected.
VERIFY: review.

### SC-10 [low] [fixed] No step of the design removes the code that only the probe uses
PROBLEM: this code would stay in the root process.
FIX: each such item has the words "for the probe". Row M2 of DESIGN §16 has the search.
VERIFY: the search in M2.

### SC-11 [low] [fixed] The design text must follow the code
PROBLEM: signatures, line counts and rules of DESIGN were old.
FIX: DESIGN is equal to the code of this review. The rule text and the profile are equal to the files.
VERIFY: a comparison of both texts with `fixtures/pf/tun-lan.conf` and `daemon/sandbox.sb`.

### SC-V1 [low] [fixed] A `Files` value without a folder is a half-made object
PROBLEM: each function had a special case for it (`files.rs`).
FIX: `Files` always has a real folder. See IN-8.
VERIFY: see IN-8.

### SC-V2 [low] [fixed] `Machine.sys` and `Machine.link` are public
PROBLEM: nothing enforced the rule that only `Machine` uses `System`.
FIX: `link` is private. `sys` stays public for the probe, with the words of SC-10.
VERIFY: the compiler, and the search in M2.

## Lead decisions

| ID | Decision | Where | Test |
|---|---|---|---|
| L1 | A test result counts for its family and its network. A family without an address does not count | `Machine::{set_interface, status, self_test}`, `Probe::NoAddress` | `a_result_counts_only_on_its_network_and_only_with_an_address`, `an_interface_without_a_global_ipv6_address_has_no_ipv6_result` |
| L2 | The check asks for the four exact `/1` routes and each DNS host route | `Machine::{destinations, check_routes}` | `a_check_repairs_lost_routes_and_lost_dns_keys` |
| L3 | The limit counts repair rounds | `Machine::{add_routes, may_repair}` | `a_replace_with_four_foreign_routes_is_one_repair_and_the_fourth_one_in_60_s_closes_the_device` |
| L4 | A failed Replace withdraws the DNS service | `Machine::replace` | `a_fault_at_each_call_of_each_way_is_reported_and_the_next_try_repairs_it`, the random walk |
| L5 | The end of the listener is reported, and the caller ends the process with status 1 | `xpc_shim.c`, `ipc::listen(…, on_invalid)`. The exit is code of `main` in M1 | `the_shim_keeps_its_contract`, `requests_replies_and_pushes_go_through_the_shim` |
| L6 | The profile denies flags and attributes on the state folder | `sandbox.sb`, `Files::open` | `the_state_folder_has_only_normal_files_and_nobody_changes_their_attributes` |
| L7 | Replaced after this review: another VPN is primary if the primary interface is a tunnel and the primary service is not ours. The first decision compared the name of our last utun | `monitor::other_vpn(snapshot)` | `only_a_primary_tunnel_of_another_service_is_another_vpn`, `after_a_disconnect_our_old_entry_is_no_other_vpn_but_a_vpn_with_our_number_is` |
| L8 | Items for the probe | `MacSystem::token`, `pf::{load_text, labels, main_rules}` | `each_command_has_exactly_these_arguments`, `a_new_token_releases_only_another_token_and_a_clear_releases_the_last_one` |
| L9 | `preinstall` stops if the old job is there after 15 s | `packaging/scripts/preinstall` | `run.sh`: `a_job_that_does_not_end_in_15_seconds_stops_preinstall` |
| L10 | After an error of Replace: first the rules without part U, then the device closes | `Machine::close_device` | `a_device_stays_open_without_a_reader_while_the_rules_name_it`, the random walk |

For each row, the last check undid the change in a copy, and the named test failed.

## Open

**Decisions of the lead**
1. IN-2, second part: decided. The daemon does not end if another process holds `ombrad.lock`. It sends `SIGKILL` only to a holder with the path of our own binary, and goes on in each case. The text is in DESIGN §5.2, the code is a part of M1.
2. L7, side effect (another VPN with the number of our last utun was not found): decided and fixed. `other_vpn` compares `PrimaryService` with the ID of our DNS service.

**Code of M1**
3. `main`: status 1 for a pin error, a build without the hash, and `on_invalid`. `Files::check_core` before the core. The line `#![allow(dead_code)]` goes away.
4. `Control`: look at `status().lock` after each call, because a result has only one fault. Call `set_interface` only if `choose` gives another result.

**Only the root probe can prove it**
5. P2: the real text of `pfctl -E`, `-s rules` and `-s labels`, and the two exact lines of Apple. If a line is different, the lock is always `broken` and Connect is refused. That is safe, but the product does not work.
6. P2: `net.filter_state` keeps the word `pf` while `pf` is off. The kernel evaluates our anchor, also after a reload (P3).
7. P1: MTU, prefix and unit of a real device. P4: route writes, the delete of a foreign route, the address of the route after Replace.
8. P5, P6: `dns_publish`, `dns_intact`, `dns_withdraw` and `monitor::watch` with real writes. The session after an error of a write has no test (LG-6).
9. P8: `/dev/pf`, the utun connect and all root calls in the new profile.
10. P9: the pin with a real launchd job, the end of a listener without a name in the plist, a real sleep and wake, and if the line `process-info-codesignature` can go.
11. P10: `pfctl` as root writes no stderr line other than the three known ones. Else each install without a state folder stops.

**Only the owner can prove it**
12. T10: `pf` turned off while connected. T11: the idle cost of the self-test each 5 s. T18: DHCP renewal with `user 0`.

**Limits that stay**
13. After one failed look at the main ruleset or at our anchor, the lock flushes the states one time. Nobody knows then which rules made states.
14. If another program gets the number of our old token, our release can remove its token. Our own token keeps `pf` on.
15. No test can see `fsync`, `O_EXCL`, an error of `getifaddrs`, or a listener error other than "invalid" (the shim ignores it).
