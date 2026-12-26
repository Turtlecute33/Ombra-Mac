# Review: the leak lock in both modes

2026-12-25. Checked: `machine.rs`, `sys/pf.rs`, `sys/mod.rs`, `sys/fake.rs`, `sys/route.rs`, `sys/utun.rs`, `sys/dns.rs`, `sys/monitor.rs`, `fixtures/pf`, and the lock parts of `control.rs` and `main.rs`, against DESIGN §4.4, §5.2, §5.3.5, §5.5 to §5.7, §5.9, §6 and §9.
How: by reading, with probe tests and 88 mutations in a private copy, `pfctl -o none -nf` on each fixture, and the public XNU source. Nothing ran as root, and nothing changed the network of the Mac. Line numbers are those of the copy. `control.rs` changed after the copy, so its later lines can be moved.

13 entries: 1 critical, 3 high, 6 medium, 3 low. The answer to the open decision is after LO-13.

### LO-1 [critical] [fixed] Strict mode with the kill switch: if no rules load at boot, the Mac is open and gets no tunnel
PROBLEM: `machine.rs:743` (`self.reload()?` in `open_device`). In strict mode, a load that fails refuses each new device, also the first one with an empty anchor.
- State: `strict` on, kill switch on, the Mac restarts. The anchor is empty. `pfctl -f` fails at each try.
- Result: no rules, no device, no route. All traffic goes direct, in clear text, until a load works. `Control` tries the placeholder at each 5 s tick, and `Machine` refuses it each time.
- Default mode is better here: its device opens, and the routes hold the traffic.
- The design says two things. §4.4.1 (row "The lock breaks later, or at a start of the daemon") and §6.2 say that the tunnel comes up, "a tunnel is better than no tunnel". §5.3.5 says that a failed load is an error of Replace in strict mode. The code follows the second one without a look at the anchor.
- The state tells the truth: `connecting`, `setupFailed`, `lock = broken`.

EVIDENCE: A script of `Control` with `strict` and `kill_switch`, a restart, and `fail(is_load, usize::MAX)`. After 1 hour: seven configs with `Err(())`, `(Connecting, Some(SetupFailed), Broken)`, `Guard::Open`, no device. The same script in default mode: `Guard::RoutingOnly` with a device. The random walk accepts it: `closed || broken` is its only demand in strict mode.
FIX: In `open_device`, after an error of the second `reload`: refuse the device only if an old device is open, or if `pf_empty()` is not `Ok(true)`. With an empty anchor and no old device, go on: the routes then hold the traffic. In a prototype, the placeholder device stays open and holds the traffic, a later real config is still refused, and all tests of `machine` and `control` pass. If row 3 of §4.4.1 also means the real tunnel, remove the condition of the old device. Correct §5.3.5 in each case.
VERIFY: The script above: `Guard::RoutingOnly` after the first config. New demand of the random walk in strict mode, after a step whose only faults are those of `pf`: not `Guard::Open` after a config.
RESOLUTION: In strict mode, `Machine` refuses a device after a failed load only if no look shows an empty anchor (`reload_or_refuse`). Tests `at_a_boot_where_no_rule_loads_the_tunnel_comes_up_in_both_modes` and `with_an_empty_anchor_a_load_that_fails_refuses_no_device_in_any_mode`. DESIGN §4.4.1, §5.3.5.

### LO-2 [high] [fixed] Default mode removes good rules 0.1 to 0.3 s after the first load that fails
PROBLEM: `machine.rs:457`. After three loads in a row that failed, `full_lock` calls `clear` if a device is open. It does not ask if the rules in the anchor fit this device.
- State: default mode, connected, `lock = ok`. Another program opens a `utun`. `pfctl -f` fails for a short time.
- `check_others` is the first load. The fast repairs of `Control` after 0.1 and 0.2 s are the second and the third one. Then the anchor is empty.
- The old rules named the present device. They stopped nothing. They only missed the new `utun` of the other program.
- A `set {"strict":true}` that fails is worse. The user asks for more protection, and the lock opens after 0.1 s.
- The design does not have this rule. §4.4.2 rule 2 says "In default mode only §5.7.6 opens it", and §9.2 says "Only a counter of `pf` removes the lock". The state says `broken`, so it does not lie.
- The random walk permits it by name (`self.failed_loads >= LOADS`), so no test can find it.

EVIDENCE: Probe in `machine.rs`: before, `Closed` and `lock: Ok`; after `check_others`, `Closed`, and the rules name the present device; after tick 2, the anchor is empty and the guard is `RoutingOnly`. Script of `Control`: open after 300 ms. With `set {"strict":true}`: reply `lockFailed`, open after 100 ms.
FIX: See "The open decision".
VERIFY: Both scripts: the anchor still has its rules after 60 s. `old_rules_that_cannot_be_replaced_go_away_only_in_default_mode_and_only_after_three_loads` still passes. The random walk accepts a removal after failed loads only if the rules in the model do not name the current device.
RESOLUTION: The rule of "The open decision" is in the code: only rules that do not have the present device for certain go away, after the 3.8 s of the five fast repairs. Tests `no_failed_load_removes_rules_that_do_not_stop_the_vpn`, `rules_that_name_the_device_stay_for_as_long_as_no_load_works` and `old_rules_that_cannot_be_replaced_go_away_only_in_default_mode_and_only_after_the_five_fast_repairs`. DESIGN §5.7.6 point 4.

### LO-3 [high] [fixed] Rules that load before the profile can stay for ever if `pfctl` does not work in the profile
PROBLEM: `main.rs:105` locks before `main.rs:113` enters the sandbox. All later runs of `pfctl` are in the profile. That `pfctl` can change `pf` there is not proven (P8, O-5).
- State: default mode, the wish is on, and the daemon starts again after a crash or an upgrade. The rules without part U load. Then each `pfctl` in the profile fails.
- Result: the device opens, but the last rule blocks its packets. The three failed loads call `clear`, and `clear` fails too. The Mac has no internet, and the state is `connected` with `lock = broken`, so the app says "Routing only".
- Disconnect does not help: `unlockFailed`, and the rules stay. The end of §6.17 promises that the Mac works after Disconnect in each row.
- The first install does not show it, because the wish is off at the first start. It comes at the first upgrade or crash with the VPN on.

EVIDENCE: Script of `Control`: connect, crash, then a fault for each call of `pf` after `decide`. With a model that keeps `pf` on after a clear that failed (LO-4): after 1 hour `(Connected, None, Broken)`, `Guard::Closed`, rules without a tunnel part; `disconnect` gives `UnlockFailed`. The tests of the profile run only `pfctl -n`. One more test opens `/dev/pf` in the profile as a normal user and looks at the kind of the refusal. No test can do an `ioctl` of `pf` there without root.
FIX: Use the start as the repair, as in §5.12. After `Fault::Unlock` in `turn_off`, and if `wanted` is deleted, `Control` sends its reply and ends the process. The next start finds no wish and empties the anchor before the profile. Do this one time only, so that it is no loop. For the time with the wish on: if `clear` fails in default mode with rules that do not fit the device, end the process one time with a mark in the state folder. The next start in default mode then empties the anchor and loads no rules.
VERIFY: The script above: after `disconnect` the control task ends, and after the next start the anchor is empty. First install: connect, `sudo launchctl kickstart -k system/app.ombra.mac.daemon`, then look for lines of `pf_load` and `pf_empty` in the log, and disconnect.
RESOLUTION: The daemon ends one time, and the next start empties the anchor before the sandbox, also with the wish on (the file `open-start`). Tests `rules_that_stop_the_vpn_and_cannot_go_away_end_the_daemon_one_time_and_the_next_start_removes_them`, `a_disconnect_that_cannot_remove_the_rules_ends_the_daemon_and_the_next_start_removes_them` and `with_the_mark_of_this_boot_a_start_in_default_mode_only_empties_the_anchor`. DESIGN §5.2 step 4, §5.7.4, §5.12. The first install must show it as root (step 6 of `LIVE-TESTS.md`).

### LO-4 [high] [fixed] The test model hides a tunnel that our own rules stop
PROBLEM: Two gaps together let LO-3 and LO-5 pass all tests.
- `fake.rs:374`: `pf_clear` always sets `pf_enabled` to false, also after a fault. In `MacSystem::pf_clear` the release is a second run of `pfctl`. If the flush fails, the release can fail too. Then `pf` stays on with the closed rules, and the token is lost. The fake reports an open Mac in place of a blocked one.
- `Guard::Closed` does not look at the names in the rules. In default mode, no rule of the random walk asks if the anchor lets the present device work while `lock` is `broken`. It asks only for a device and for routes.

EVIDENCE: With the present fake, the script of LO-3 ends with `Guard::RoutingOnly`, which looks good. With one changed line (`pf` goes off only if the clear worked) it ends with `Guard::Closed`. All 133 tests of `machine` and `control`, with the probes, pass in both forms, so no test looks at this.
FIX: `pf_clear` of the fake: after a planned fault, `pf_enabled` stays, or is random in the walk. Add one demand in default mode after `settle`, and after a number of ticks with a fault that stays: the anchor is empty, or `pf` is off, or part U names the current device.
VERIFY: The new demand fails with the present code in the cases of LO-3 and LO-5.
RESOLUTION: After a fault of `pf_clear`, `pf` stays on in the fake, and the random walk demands that no rule stops the present device for longer than the fast repairs. Tests `a_planned_fault_hits_the_nth_call_or_a_kind_of_call` and `no_random_event_with_random_faults_breaks_a_rule_of_the_lock_in_any_mode`. DESIGN §14.1.

### LO-5 [medium] [fixed] If the self-test cannot pass, nobody finds that the rules stop the VPN
PROBLEM: `machine.rs:586`: the test of the own packets runs only if the IPv4 self-test is `Ok`. `test_answers` needs the same list of counters.
- State: default mode. The kernel does not match the daemon by its group (O-2). At the same time the self-test is always `Broken`, for example because `pfctl -s labels` has another format (P2), or because a firewall program holds the test packet.
- Result: the rules are closed and block the daemon itself. The relay is never reached. Default mode never removes the rules, because no counter proves the fault. E4 says that a broken lock is no condition to connect.
- Both assumptions are open until the first install, so one wrong text of `pfctl` and one wrong match are sufficient.

EVIDENCE: Probe with `own = Broken` and `probe = Broken`: after 1000 minutes of ticks and checks, the rules are there, the guard is `Closed`, `lock` is `Broken`, and `probe_own` ran 0 times.
FIX: In default mode, a lock that is not proven protects nothing that the app promises. So: if the self-test is `Broken` after the five fast repairs, and the core is not connected in this time, use `vpn_is_stopped` with its waits of 1, 5 and 30 minutes. A hostile network cannot cause this: with closed rules, `Broken` comes only from `pf` or `pfctl` on this Mac, and a network without a route gives `NoResult`. If the lead does not want this, §6.17 needs a row that says it.
VERIFY: The probe above: the anchor is empty after the repairs. A second test: `NoResult` for 60 s never removes the rules.
RESOLUTION: A broken self-test for 3.8 s without a tunnel counts as a failed test in default mode. Tests `rules_without_a_proof_go_away_in_default_mode_if_the_core_finds_no_relay` and `rules_without_a_proof_stop_a_connect_only_for_some_seconds_in_default_mode`. DESIGN §5.7.6 point 3.

### LO-6 [medium] [fixed] After one hang, a slow `pfctl` can never work again
PROBLEM: `pf.rs:298`. After one run that came to the 5 s limit, each next run has only 500 ms, until one ends by itself. A `pfctl` that needs 0.6 s is killed each time, so none ends by itself, and the short limit stays.
- This can come on a Mac under heavy load, or directly after a wake.
- Default mode: three loads fail, and the lock opens (LO-2). Strict mode: a connect gets `lockFailed`.
- Disconnect: both tries of `unlock` have the short limit. The rules stay, and the reply is `unlockFailed`. With the wish off no timer runs, so the Mac has no internet until the user clicks again.

EVIDENCE: `run_again` with the flag set and a child that needs 0.8 s: five of five runs end with `ETIMEDOUT` after 504 ms. The present test uses this child only after `/usr/bin/false` reset the flag.
FIX: Limit the sequence and not each run: one time budget of about 10 s for a lock or an unlock, and each run gets the rest of it, at least 500 ms. Smaller: double the short limit after each run that comes to it, up to 5 s.
VERIFY: The probe above: the second or the third run works.
RESOLUTION: All runs of one call of `Machine` have 10 s together, and each run has 500 ms at least. Tests `the_runs_of_one_sequence_have_10_seconds_together_and_each_one_has_half_a_second` and `each_call_that_runs_pfctl_first_starts_its_time_limit`. DESIGN §5.7.1.

### LO-7 [medium] [fixed] The IGMP rule of part L is never used
PROBLEM: `fixtures/pf/default.conf:54` is `pass quick inet proto igmp … allow-opts`, and it comes after the address rules of part L. All rules are `quick`, so the first match decides.
- An IGMPv3 report goes to 224.0.0.22. The rule in line 49 (`224.0.0.0/24`, `239.0.0.0/8`) takes it first, and this rule has no `allow-opts`.
- A query of the router comes from a private address. The `pass in` rule takes it first, also without `allow-opts`.
- `pf` then drops the packet, because it has an IP option (Router Alert).
- Result: on a network whose switch or access point watches IGMP, groups in 239.0.0.0/8 stop, for example the discovery of media servers. mDNS (224.0.0.251) is in the range that such devices usually always send, so AirPlay and printers can hide the fault in T9.

EVIDENCE: `pfctl -o none -nvf` shows the order. `pf.conf(5)`: with `quick` "evaluation of subsequent rules is skipped", and `allow-opts` counts for the rule that matched. XNU `pf.c:10123`: a pass with `ip_hl > 5` and without `allow_opts` in the rule or the state becomes `PF_DROP`.
FIX: Move the IGMP rule to the start of part L, before the rule for ports 53 and 853. Change DESIGN §5.7.3 and the fixtures that have part L.
VERIFY: A test of the order: the line with `proto igmp` is before the first line with `224.0.0.0/24`. T9: a group in 239.0.0.0/8 on a network with IGMP snooping.
RESOLUTION: The IGMP rule is the first one of part L. Test `the_rule_for_group_membership_is_the_first_one_of_the_local_network`. DESIGN §5.7.3. T9 has a media server.

### LO-8 [medium] [fixed] No test for the kernel values in the 5 s look
PROBLEM: `machine.rs:311`. §5.7.5 says that a wrong value of the two sysctls starts the lock at once. The code does it, but no test looks. If `enable_netagent` goes back to 1, programs get new user-space flows that `pf` does not see, and the packet test still passes. Without this branch, the state says `ok` for up to 60 s while new flows leave the Mac.
EVIDENCE: Mutation `if filter || true`: all tests pass. A probe shows that the present code is correct: `netagent_off = Some(false)` in a tick gives `Fault::Lock(filter state)` and `Broken`.
FIX: Only the test.
VERIFY: New test: a connected machine, `filter = {pf: true, netagent_off: false, nexus_flows: 0}`, one `tick`: `Broken`, and one load. It fails with the mutation.
RESOLUTION: Test `a_tick_finds_that_the_kernel_gives_user_space_flows_and_starts_the_lock_at_once`.

### LO-9 [medium] [fixed] No test holds the two rules of the real `utun_open`
PROBLEM: `sys/mod.rs:472`. The fake has its own copy of this logic, so the real one can be wrong.
- If the old device is dropped in place of kept, N13 is gone: the routes disappear at each connect and each exit change, and without a lock the traffic goes direct in this time.
- If the error of `configure` is lost, a device without an address counts as good.

EVIDENCE: Mutations `self.device = Some(device)` and `let _ = utun::configure(…)`: all tests pass. The other device methods have tests with a socket in the place of the device.
FIX: Move the part after `utun::open()` into a method that takes the open device and a function for `configure`. A test then gives it a socket.
VERIFY: Test: after a second open, `old` is the first device; after an error of `configure`, `device` and `old` are the same as before. Both mutations fail. First install: `route -n monitor` during an exit change (T22 (b)).
RESOLUTION: `MacSystem::adopt` takes the two functions as arguments. Test `a_new_device_keeps_the_old_one_and_an_error_changes_nothing`.

### LO-10 [medium] [fixed] A translation rule with `pass` goes around the lock, and nothing shows it any more
PROBLEM: `pf.rs:240` reads only `pfctl -s rules`. A `nat pass` or `rdr pass` rule in the main ruleset ends the check before the filter rules. `lock` stays `ok`, because the test packet does not match such a rule.
- LK-12 knows this for guests. Its resolution was that step P2 of the probe prints such rules. The probe is deleted (N11), so no code and no log line looks now.
- LK-12 does not name the other direction. `rdr pass on en0 … -> 127.0.0.1` is a normal line of developers in `/etc/pf.conf`. In strict mode, the local network then reaches this service, and the answers leave on `en0`.
- The severity is not critical, because root made the rule, and only the traffic that it names passes.

EVIDENCE: `pf.conf(5)`: "packets matching the translation rule are passed without inspecting the filter rules". XNU `pf.c:5255`: `if (nr->natpass) r = NULL`. `pfctl -o none -nvf -` accepts both forms. `pfctl(8)` shows them only with `-s nat`.
FIX: In step 4 of the lock, also read `pfctl -s nat`. A line that starts with `nat pass`, `rdr pass` or `binat pass` and is not `on lo0` is a fault of the lock with its own fixed text. Do not load `/etc/pf.conf` again for it. Rules inside other anchors stay a limit for T23.
VERIFY: Parser tests with both lines and with the stock output. `the_first_lock_runs_its_six_steps_in_order` has the new look.
RESOLUTION: Step 4 of the lock reads `pfctl -s nat`. Tests `only_a_translation_with_pass_that_is_not_on_loopback_goes_around_the_lock` and `a_translation_rule_that_goes_around_the_lock_is_a_broken_lock_and_nobody_loads_the_main_ruleset_again`. DESIGN §5.7.4, §9.4 item 6.

### LO-11 [low] [fixed] While `pfctl -f` fails, each tick flushes all states of the Mac
PROBLEM: `machine.rs:491` and `:508`. A flush behind rules that did not load does not count, so it stays planned. Each 5 s tick then runs `pfctl -F states` in front of an open anchor. This ends nothing of ours, but it cuts the states of other programs, for example the address translation of Internet Sharing and of virtual machines. It is LG-3 again, for step 1.
EVIDENCE: Probe: 12 ticks with a load that fails: 12 flushes, 12 clears, 12 loads. The test for LG-3 does not have the load in its list of faults, and the random walk permits each flush while `lock` is `Broken`.
FIX: `if self.flush && self.failed_loads < 2`. The first lock keeps all its steps (LK-3), and the later ones do not flush. In a prototype all tests pass, and the probe has 0 flushes.
VERIFY: `a_fault_that_stays_does_not_cut_the_tunnel_at_each_tick` with `is_load` in its list.
RESOLUTION: Test `a_fault_that_stays_does_not_cut_the_tunnel_at_each_tick`, now also with a load that fails. DESIGN §5.7.4 step 3.

### LO-12 [low] [fixed] Part O follows only the notifications of the store
PROBLEM: `Machine::check` does not compare the other tunnel devices. Only `Event::Network` calls `check_others`. If a notification does not come, if `monitor::watch` failed at the start, or if `if_nameindex` failed one time during a load, another tunnel stays blocked in default mode until the next change. O-8 is open, and §6.17 says that the 60 s check covers it. For part O it does not.
EVIDENCE: Probe: a new `utun3` without a notification, then 20 checks in 20 minutes: part O is still empty.
FIX: Call `check_others` in `check`, before the repair of the routes.
VERIFY: The probe: `utun3` is in the rules after one check.
RESOLUTION: Test `a_check_finds_a_new_utun_of_another_program_without_a_notification`. DESIGN §5.7.5.

### LO-13 [low] [fixed] Three more weakenings that no test finds
PROBLEM: These changes pass all tests:
1. `set_interface` keeps `own_failed` (`machine.rs:380`). In strict mode, `blocked` from the old network then stays on a network that gives no result.
2. `go_back` closes the new device before it loads the rules without part U (`machine.rs:772`). For this time the rules name a closed device, and another program can get its number (MT-26).
3. An error of `has_v6` counts as "no address" (`pf.rs:446`). An IPv6 test that cannot run then goes away without a word, and `lock` can be `ok`.

EVIDENCE: Mutations 13, 61 and 70 of the run.
FIX: One assertion for each: `blocked` is false after `set_interface`; the order `PfLoad`, `UtunClose` in the test for the first device that fails; a parameter for the look at the addresses in `self_test`.
VERIFY: The three mutations fail.
RESOLUTION: Three new assertions: in `strict_mode_keeps_rules_that_stop_the_vpn_and_says_blocked`, `after_an_error_of_the_first_device_or_of_the_reader_no_device_and_no_dns_key_is_left` and `an_interface_without_a_global_ipv6_address_has_no_ipv6_result`.

## The open decision
**The finding is still true** (LO-2). It is also faster than reported: with the repairs of `Control`, the lock opens after 0.1 to 0.3 s, and not after two ticks.

**The proposal is correct, but not complete.** "The last loaded rules" must be the rules that are in the anchor for certain. After a time limit nobody knows if the old or the new rules are there (LG-12). So the rule is:

> Strict mode: never. Default mode: remove the rules after failed loads only if a device is open and it is not certain that the rules in the anchor have the part U of this device (name and both addresses).

- How: a field `named: Option<Option<Tunnel>>`. A load that works sets it to its part U. A load that fails with the same part U changes nothing. A load that fails with another part U sets it to `None`, "not known". The condition in line 457 gets `&& self.named != Some(present)`.
- Why it is right: only rules without this device stop the VPN, and E4 permits a removal only for this. Rules that only miss a new foreign `utun`, or have an old value of `lan`, still hold the internet traffic. The state says `broken`, and each tick tries again.
- For the case that stays, three loads are too few, because they are 0.3 s. Use the five fast repairs as the limit (about 4 s). The traffic waits in this time, as at each exit change.
- The design needs the rule: a point 3 in §5.7.6, and rule 2 of §4.4.2 and the row of §9.2 must name it.
- Evidence: a prototype with the field (and still three loads) passes all 134 tests of `machine` and `control`, with the probes. Both scripts of LO-2 stay `Closed` for 60 s, and the test for old rules that cannot be replaced still passes.

## Not proven
- A `pfctl` that does not end 1 s after `SIGKILL` is dropped without a `wait` (`pf.rs:322`). Each later run can leave one more process until the daemon ends. I could not make such a child without root.
- A `pfctl -f` that always changes the kernel and then comes to its limit: default mode then loads and clears at each tick, so the lock opens and closes. The rule above does not cover it. A look at the anchor after a time limit would.
- After an error of `Link::attach`, the old device is closed already. Without a lock, traffic goes direct until the next tick, 5 s at most. The error needs a lack of descriptors or memory.
- The formats of `-E`, `-s rules` and `-s labels`, and the DHCP rules with `user 0`, need root (P2, T18).

## Checked and sound
- The five fixtures pass `/sbin/pfctl -o none -nf` with exit 0 and are equal to the text of `pf.rs`. In strict mode only loopback, the tunnel with its address, the group of the daemon, DHCP of root and neighbour discovery pass.
- Part L: private and link-local ranges in both directions, without a state. Ports 53 and 853 are blocked before it. Part U is before part O, so our device never gets the open rule.
- No path gives `Lock::Ok` without a passed self-test: each failed load sets a fault, and a full lock, a network change, a removal and an unlock reset the results. All mutations of these steps are caught, or change nothing.
- Strict mode: only `unlock` removes the rules. A connect without a result, with a failure or with `blocked` is refused. A failed `set` goes back.
- A lookup by group in XNU finds a UDP socket that is not connected, by its wildcard search.
- Tokens: a lost token does no harm, and the kernel limit is far away. After `pfctl -d` the same number is not released.
- Pipes and the time limit of one run: both outputs are read at the same time, and a child that is killed leaves no zombie.
- A `utun` number that is used again: with a fake that gives the lowest free number, all tests of `machine` pass.
- Mutations: 88 ran and 80 were caught. Two of the other eight change nothing (`vpn_is_stopped` keeps the test results; a strict `set` drops `lan`). The six others are in LO-8, LO-9 and LO-13.
