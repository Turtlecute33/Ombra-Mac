# Review: the build plan of the revised design (v2-build-plan)

2026-12-24. Checked: `DESIGN.md` §5.1, §5.3, §7, §8, §12 to §16 and `research/ui-concept.md` ("UI") against the M0 code, the core at `9e89bd8` (`core/`, clean) and SDK 27.3 of Command Line Tools.
How: by reading, plus tests as a normal user in `/private/tmp/ombra-mac-scratch/bp-check`: an external crate that calls each core item of §5.3 (check, release build, clippy, `cargo deny`), the core and its tunnel tests inside `daemon/sandbox.sb`, one Swift file with the SwiftUI and AppKit names of the concept, and a copy of the app with the new contract. No root, no network request, no window on the screen.

"D:n" is a line of `DESIGN.md`, "UI:n" a line of `ui-concept.md`, `C/` is `core/rust/obscura-core/src/`. Line counts of files that do not exist are estimates.

**Short answer.** The core part and the SDK part can be built with Command Line Tools. The plan of §16 cannot run in parallel as it is written: package A does not give a repo that builds, D needs the results of B and C, and F, G and H do not compile alone. The entries BP-1 to BP-5 must be closed before the round starts. BP-10, BP-12, BP-13 and BP-14 are the cuts. They remove about 6,000 lines and no row of the feature table.

## High

### BP-1 [high] [fixed] No package writes the log lines of the failed steps, and the code loses them
PROBLEM: E9 depends on the log: "each failed step has a line" with name and number, the first 200 characters of a `pfctl` error, and at the 60 s check the packet counter of each label that changed (D:720, D:721). No interface carries these values.
- `Machine` gives back one `Fault`, the first one (`daemon/src/machine.rs:265-274`). The later errors of the same lock are dropped. Also dropped: `let _ =` at `machine.rs:184`, `:345`, `:346`, `:408`.
- `trait System` says that a method "does not log" (`daemon/src/sys/mod.rs:228`). `Error` holds only a fixed text and a number (`sys/mod.rs:42`), so the text of `pfctl` cannot go up.
- The method list of §5.1 (D:297 to D:299) has no call that reads all label counters. T7 (`ombra-loop` stays 0) and T18 (both `ombra-dhcp` counters) need them.
- §16.1 gives `log.rs` to D, and `machine.rs` and `pf.rs` to B. Each engineer can think that the other one writes the lines. The first install then shows "Routing only" without a reason.

FIX: one rule in §5.11 and in the package text of B: the place that sees the error writes it, with `tracing::warn!` and only `step` and `code`. In `Machine` this is one helper, `fn seen<R>(&mut self, result: Result<R, Error>) -> Result<R, Error>`, around each call of `System`, also the ones with `let _`. It writes a line only if the result of this step changed, so that a fault that stays does not fill the file each 5 s. `pf.rs` writes the text of `-f`, `-E`, `-F` and `-X` itself. Add `pf_counters() -> Result<Vec<(Label, u64)>, Error>` to `System`, and use it for `tunnel_packets` too. Correct the comment at `sys/mod.rs:228`. `tracing` is in the tree already (§12).
VERIFY: a test with a subscriber that collects lines: for a fault at each call of `FakeSystem`, a line with this step exists. The same fault in ten ticks gives one line.
RESOLUTION: The rule and the helper `seen` are in §5.11, `pf_counters` is in `trait System` (§5.1), and the test is in §14.1. The package `machine` owns all of it.

### BP-2 [high] [fixed] Package A cannot give "a repo that builds" with its file set
PROBLEM: A owns `fixtures/ipc.json`, `protocol.rs`, `Protocol.swift`, their tests, and types in `engine.rs`, `machine.rs` and `sys/mod.rs` (D:1578). Each user of these types belongs to another package.
- Swift: I put the new `Server`, `Settings` and `tunnel` of §7.4 into a copy. The build stops in `OmbraKit/AppModel.swift:31` (package E), before the other targets start. `Wording.swift`, `ExitMenu.swift`, `SettingsView.swift`, `AppModelTests.swift` and `WordingTests.swift` also use fields that go away. They belong to E, F and H. `OmbraShots/Scenes.swift` has the old JSON as text, so it fails only at run time.
- Rust: new methods of `System` need a body in `MacSystem` and in `FakeSystem` (`sys/fake.rs:206`, package B). New fields of `RuleSet` and `Want` break `machine.rs:260` and `:462`, `pf.rs:511`, `examples/probe/system.rs:606` and `:858`. `Settings` without `exit` breaks tests in `files.rs:379` (D). `Exit` as a server breaks `ipc.rs:361` (no owner, BP-9).

So nine packages wait for a state that A may not make, or ten engineers repair the same files.
FIX: give A all files for its step, with this result: `cargo test --no-run`, `cargo clippy --all-targets` and `swift build --build-tests` pass.
1. A deletes the old app screens and their tests at once: `MenuView`, `StatusView`, `ExitMenu`, `LoginView`, `SettingsView`, `Wording` without `ServiceText` and `WaysOut`, `WordingTests`. §8.10 replaces them anyway. `OmbraApp.swift` stays as an empty window until F.
2. New methods of `System` get their real signature, a body in the fake, and `Err(Error::new("not built", 0))` in `MacSystem`. B fills them.
3. A also writes the items of BP-3 and BP-5.

VERIFY: the three commands above on the result of A, before B to J start.
RESOLUTION: Wave 1 has three packages with all files that their step breaks: `contract`, `machine`, `app-api` (§16.2). `app-api` deletes the old screens. Because each works in its own copy, none needs a "not built" body of another one.

### BP-3 [high] [fixed] The interfaces between B, C and D exist only as sentences
PROBLEM: §8.2 gives the app a contract with signatures. The daemon has none.
- `trait Core`: "It has the calls of §5.3.2, each with typed values. The calls that wait give a future" (D:303). C and D write the two sides of it. How a slow call comes back to `Control` is not said: §4.2 says "as a task … and comes back as an event" (D:191), §5.1 says that `engine.rs` has "the task for each request" and a type `Engine` (D:276), and nothing says who starts the task.
- The event type of `Control` has only two names, `Event::Wake` (D:671) and `ReaderEnded` (D:473). Four files of three packages send events: `bridge.rs`, `engine.rs`, `monitor`, `ipc`.
- `Net` in `view(want, core, sys, net)` (D:217) is not defined and not in the list of A.
- The arguments of `lock`, `check_others`, `probe_own` and of the DNS case of `Link` are only in prose.

FIX: put one block of signatures into §5.1, and let A write it as code. Proposal:
```rust
// engine.rs. No method waits. Each slow call answers with Event::Done, so no future is in the trait.
pub trait Core {
    type Sender: Clone + Send + 'static;
    fn view(&self) -> CoreView;                       // status, account, pins, last places: typed values, no number
    fn lists(&self) -> (Vec<Server>, Vec<Relay>);
    fn target(&self, args: Option<Args>, on: Option<bool>);
    fn settings(&self, settings: &Settings);          // the push of §5.3.3 without the target
    fn pin(&self, place: &Place, on: bool);
    fn act(&self, act: Act);                          // RetryNow, ApplyConfigAgain, RotateKey, Wake, NewAccount(bool)
    fn number(&self) -> Option<AccountNumber>;
    fn traffic(&self) -> Traffic;
    fn start(&self, id: u64, call: Call);             // Login, Logout, Create, Delete, Account, Lists, Trial
    fn stop(&self, id: u64);                          // the 65 s limit, and a logout during a login
}
pub enum Event<T> {
    Request(Request, Answer), Done(u64, Result<Outcome, Code>), CoreChanged, ListsChanged,
    Config(OsNetworkConfig, T, oneshot::Sender<Result<(), ()>>), ReaderEnded, Network(Snapshot), Wake,
}
pub struct Net { pub online: bool, pub other_vpn: bool, pub dns_is_ours: Option<bool> }
```
`Engine` is then the real type of `Core`, and no second name is necessary. A trait without futures also makes the scripted type of §14.2 a list of calls.
VERIFY: C and D compile against the result of A with empty bodies. A test with the scripted type: a `Login` that never ends, then `Disconnect`, gives its reply at once.
RESOLUTION: §5.1 has the block of signatures for `protocol`, `engine`, `control`, `machine`, `bridge`, `files`, `log` and `ipc`. The trait has no future, as proposed. `Engine` stays as the name of the real type, because `Core` is the trait.

### BP-4 [high] [fixed] Package D is not parallel, and it is the largest risk in one hand
PROBLEM: D "needs A. Tests with `FakeSystem` and a scripted `Core`" (D:1581). This is not sufficient.
- The scripts of §14.2 run the real `Machine`: "the lock fails at a connect (default: connected with `broken`, strict: `lockFailed` and wish off)", "strict on while connected, with a good and a bad lock", "the DNS service is not primary after 5 s". These need the two modes, the DNS case and the new faults of `FakeSystem` from B. The replies need `view` from C.
- D holds `main`, `control`, `files`, `log` and `cleanup`: all code before the sandbox, the wish, and each command. The estimate is 850 + 1400 lines. The M0 modules with the same kind of logic have more tests for each line: `machine` 3.0 (1272 to 423), `files` 2.4 (634 to 264), `monitor` 2.3 (285 to 123). With these numbers D has 2000 to 2500 lines of tests.

FIX: two packages with disjoint files.
- **D1**, parallel with B and C: `files.rs`, `log.rs`, `cleanup.rs`. They need only A.
- **D2**, after B and C: `main.rs`, `control.rs`. Its engineer can review B and C first.

Write the order in §16 as steps: A. Then B, C, D1, E, F, I (scripts). Then D2, G, H. Then I (pictures), J, K. "B to J at the same time" (D:1571) goes away: J waits for the pictures of I, and I waits for the pages of G and H.
VERIFY: the row "Needs" of each package names each file whose behaviour its tests use.
RESOLUTION: `state` (files, log, cleanup) runs in wave 2, `control` (main, control) in wave 3 after `core` and `state`. The estimates of the tests are higher (§16.2).

### BP-5 [high] [fixed] F, G, H and the picture tool do not compile alone
PROBLEM: all views are in one target, so one absent type stops all four packages.
- `RootView` and `Sidebar` (F) name each page of G and H. No package makes empty pages first. §16.1 says only that F lands `Navigator` first (D:1590).
- `Navigator.swift` and `Preferences.swift` are in `Sources/Ombra/App/` (D:1072). The pages use them: tabs and selection of Location, `accountAction`, `settingsPart`, the theme, `donateAfter`. `ombra-shots` sees only `UI` and `Views` through two links (`Sources/OmbraShots/UI`, `Views`; `Package.swift` says why). So it does not compile as soon as one page uses `Navigator`, and the pictures of §16.3 do not exist.

FIX: `Navigator` and `Preferences` go to `OmbraKit` (both have no view, and tests can read them). E lands them with the signatures of §8.2. F first lands the empty structs `LoadingPage`, `LoginItemPage`, `ServiceView`, `LoginView`, `NewAccountView`, `ConnectionView`, `LocationView`, `AccountView`, `SettingsView`, `HelpView` and `AboutView` in the files of §8.1. From then on G and H own these files.
VERIFY: `swift build --build-tests` and `swift build --product ombra-shots` pass directly after the first step of E and of F.
RESOLUTION: `Navigator` and `Preferences` are in `OmbraKit`, and `app-api` lands an empty struct for each page in wave 1 (§8.1, §16.2).

## Medium

### BP-6 [medium] [fixed] The repo has no commit, so ten engineers have no base and no way back
PROBLEM: `git log` says that `main` has no commit. Only `.gitmodules` and `core` are in the index. All of M0 is not in git. In this state there is no diff for the reviews of §16.3, no worktree for a package (`git worktree` needs a commit), and no way back after the deletes of B, F and H. In one shared folder, each half-written file of one package stops the build of all others, and all wait for the lock of `.build` and `daemon/target`.
FIX: before the round, the lead makes one local commit of M0 (no push, §17 D10). Then one worktree or one copy for each package, with its own `target` and `.build`. A cold build of the core takes about 1 minute for `cargo check` and 1.5 GB of disk with a release build (measured here). If no commit is permitted, use APFS copies (`cp -c -R`), and only the files of the package come back.
VERIFY: `git diff --stat <base>` of each package shows only its own files.
RESOLUTION: §16.1: one local commit or an APFS copy as the base, and one worktree or copy for each package.

### BP-7 [medium] [fixed] `set {"sniHost":null}` cannot reach the daemon
PROBLEM: null means "default" (D:991, UI:684), and an absent field means "no change" (§7.4.2). With `serde`, `Option<String>` gives `None` for both [tested]. Swift does not write a nil field at all, so the app sends `{"cmd":"set"}` [tested]. That has no field and is refused. A user who set a wrong SNI host cannot remove it, except with a log out. The fixture test hides it: `ProtocolTests.swift` removes each null before it compares ("null fields go away").
FIX: the empty string is the default, in the command, in the state and in `settings.json`: `sniHost: String`, default `""`. The daemon gives the core `None` for it. No second `Option` and no own coder. Then no field of `set` has null: write this as a rule in §7.4.
VERIFY: a fixture example with `"sniHost":""`. A script of `Control`: set a host, then the empty string. The core gets `set_sni_relay(None)`.
RESOLUTION: N17: `sniHost` is a text, `""` is the default, and no field of `set` is null (§7.4, the fixture has `setDefaultSni` and `onlyNull`).

### BP-8 [medium] [fixed] The end condition asks for pictures that the tool cannot make
PROBLEM: §16.3 point 3: "each row of the feature table has its control in the pictures, light and dark". `OmbraShots/Shots.swift` draws a borderless window with `cacheDisplay`, and its comment says that a menu, a tooltip and the menu bar are not in a picture. I tested the method with a `NavigationSplitView`, a toolbar and `.searchable`:
- Borderless, as now: no title, no short state, no main action, no search field. The selected tab and the selected sidebar row are blocks without a text.
- Titled, with the frame view of the window: title, subtitle, "Disconnect" and the search field are there. The sidebar is white.

Not possible in either way: the icon and the status menu (EX-33, EX-35 to EX-51), the main menu (EX-18), dialogs, popovers, notifications (EX-184, EX-185).
FIX: two proofs in place of one.
1. Pictures of the pages, with the titled method for the toolbar and the borderless one for the sidebar. `ShotView` gives the pages, not the window.
2. For menus, dialogs and notifications: a test. `StatusMenu` makes its items from a value of the kit (`[MenuRow]`), and the main menu uses the same list for the VPN items. The test compares the list with UI 5.2 for the states of UI 3.1.

Write in point 3 which rows have which proof, and put the look of the menu into T24.
VERIFY: a table in the report: row, picture or test. No row is empty.
RESOLUTION: §16.3 point 3 has two proofs: pictures of the pages, and a test of `[MenuRow]`, dialogs and texts. The look of the menu is in T24.

### BP-9 [medium] [fixed] Files without an owner, and the profile test has no writer
PROBLEM: "Each file has one owner" (D:1574). These have none: `daemon/src/{ipc,sandbox}.rs`, `sandbox.sb`, `csrc/`, `sys/{cf,route,utun,power}.rs`, `build.rs`, `.cargo/config.toml`, `Tests/OmbraKitTests/{Fakes,AppDelegateTests}.swift`, and `DESIGN.md` itself (§13.1 moves texts out of it).
- The tests of `ipc.rs` do not compile after the new contract (`ipc.rs:361`, BP-2), and nobody may repair them.
- "The loopback lab of the core runs in the profile" (D:1244, §14.1) has no writer. The lab is `#[cfg(test)]` in the core (`C/lib.rs:46-50`), so no test of the daemon can call it. Its tests are `ignored` and measure speed for minutes.

FIX: B gets all of `daemon/src/sys/`, `ipc.rs`, `sandbox.rs`, `sandbox.sb`, `csrc/`, `build.rs`. E gets `Tests/`, except the tests of F. The lead owns `DESIGN.md`.
The profile test is small: build the core's own test binary with `cargo test --manifest-path core/rust/obscura-core/Cargo.toml --lib --no-run --offline --locked` and `CARGO_TARGET_DIR` outside the submodule, then run the filter `quicwg::` with `sandbox-exec`. I did this: 27 tests pass in the profile (QUIC, UDP and TCP/TLS tunnels). They need two more lines: one that permits this binary, and `(allow network-inbound (local tcp "localhost:*"))` for the test relay. Write these two lines in `test.zsh`, not in `sandbox.sb`. Owner: I.
VERIFY: the check in `test.zsh` passes, and `git -C core status --short` is empty after it.
RESOLUTION: Each file has an owner in §16.2. The tunnel tests of the core in the profile are in §13.3 with their two lines, owner `package`.

### BP-10 [medium] [fixed] Cut: the root probe is larger than the daemon that ships
PROBLEM: after the delete of run 3, the probe still has 5,575 lines (`examples/probe` without run 3, `tests/probe_guard.rs`, `scripts/root-probe.zsh`). The product code of the daemon in M0 is about 3,300 lines. E9 says that the probe is no gate, §15.1 says that it is for a fault "which the log does not explain", and no row of the feature table needs it. The cost is now: `system.rs`, `clean.rs`, `state.rs` and `mod.rs` of the probe use `Machine`, `RuleSet` and `TunConfig`, so B must rewrite them for the two modes. P0 must change (§16.2 item 9). `pub` items stay in the product only for it (D:301). Each `clippy --all-targets` and `cargo test` compiles it.
With BP-1 the log names the step that fails, and T1, T2, T4 to T7 and T22 test the same assumptions as P1 to P8 on the real daemon.
FIX: delete it in package A, after the commit of BP-6, so that it stays in the history. Delete `pub` on `Machine.sys`, `MacSystem::token`, `pf::{load_text, main_rules}` and the checks in `test.zsh`. Keep from §15.3 only the column "If it fails", as a table in `docs/LIVE-TESTS.md` next to the test that shows the fault. For P7, T4 records `net.necp.nexus_flow_count` with one command. If the first install shows a fault that the log does not explain, take the one step that is necessary from the history.
Lost: a test of `pf` and routes without the core and without a login. If the lead keeps it: keep only `system.rs` with the guard, and delete run 2.
VERIFY: `test.zsh` passes without the probe. `grep -rn "for the probe" daemon/src` finds nothing.
RESOLUTION: N11: the probe is deleted in step 0, after the base. §15 keeps the column "If it fails" with the test that shows the fault. T4 reads the flow count.

### BP-11 [medium] [fixed] `AppModel.perform(_ fix:)` is in the kit, but most fixes need the app
PROBLEM: §8.2 puts `perform` into `AppModel` (`OmbraKit`, "no view") and then says that `Navigator` does the fixes that open a place. Of the eight cases only `.send` and `.disconnectToSignIn` are commands. `.account`, `.settings` and `.help` need `Navigator`. `.vpnSettings` and `.copyUpdateCommand` need AppKit. `.saveDiagnostics` needs the save panel of H. So E and F each write half of one function, and three surfaces (page, status menu, main menu) can call the wrong half. The cases of `AccountAction` and `SettingsPart` are not named.
FIX: one entry, `Navigator.perform(_ fix: Fix)`. `Navigator` holds the model and a closure `openWindow`, which `AppDelegate` sets. `AppModel` has no `perform`. Name the cases in §8.2: `AccountAction { payments, configurations }`, `SettingsPart { general, dns, protocol, leakPrevention, network, appearance, advanced }`.
VERIFY: a test in the kit: each code of UI 4.4 gives a `Fix`, and `perform` gives the expected command, section or closure.
RESOLUTION: `Navigator.perform` is the only way of a fix, with the closures of `Navigator.Actions`. All cases are named (§8.2).

### BP-12 [medium] [fixed] Cut: `Strings.swift` with a test against a research file. The estimates of the kit are too low
PROBLEM: part 11 of the concept has 449 keys. "One constant or function for each key" (D:1085) cannot be 380 lines (D:1066): it is about 550 with the 68 texts that have a value or a form for 1.
- The test "against part 11 of the concept file" (D:1489) needs a parser for Markdown and exceptions: `rates`, `continents`, `stores`, `themes` and `fundings` hold lists, `fundDays` holds "(1: in 1 day)", `checked` holds "(for example: …)", `authReason` holds "(macOS makes the sentence)".
- It also makes two sources for each text, against the rule of §13.1 ("a file is the source of its text"). Each later change of a word needs two edits and has no gain.
- G and H need a key of E for each label.

FIX: a text that depends on a state, or that two places use, stays in the kit (states, notices, errors, account, lock, ways out: about 190 keys, an estimate). A label that one view uses is a literal in this view, as in M0 (`SettingsView.swift`, `Text("Allow local network")`). Delete the test. After the round, part 11 gets the sentence "The code is the source". K compares the texts one time by reading. This removes about 350 lines and the parser.
Correct the other numbers too: kit about 1,900 after this cut, tests of D as in BP-4.
VERIFY: a test that each `Code` and each state has a text stays. A search finds no key that is used in one file only.
RESOLUTION: N19: state texts in the kit, labels of one view in the view, no `Strings.swift` and no test against the concept file. After the round the code is the source (UI part 11).

## Low

### BP-13 [low] [fixed] Cut: one type for the two choices
PROBLEM: `ExitChoice` and `EntryChoice` (§7.4.1) are equal except for the name of the last field (`server`, `relay`). The core has the same two shapes (`C/exit_selection.rs:11`, `C/relay_selection.rs:37`, "Same JSON shape as `ExitSelector`"). Two types mean two checks, two coders, two sets of tests, two texts for a choice and two trees in Rust and Swift.
FIX: one `Place = {} | {"country"} | {"country","city"} | {"id"}` in both languages. Its position in the message says which list it means. `Places` in the kit builds one tree from a small protocol (`id`, `country`, `city`, `name`) for `Server` and `Relay`, and one row view serves both sides of Location. The `pin` command then has `side` and `place`.
VERIFY: the same test table runs for both lists.
RESOLUTION: N16: one type `Place` in both languages, the protocol `Host`, one tree, `pin` with `side` and `place` (§5.1, §7.4.1, §8.2).

### BP-14 [low] [fixed] The first question of package C has its answer, and some parts of it can go
PROBLEM: "C starts with one question: does `daemon/` build and link with the core as a dependency, offline, with LTO?" (D:1591), with a fallback that copies the manifest. The answer is yes (see "Checked and sound"). Two other points are not in the plan:
- "A paused tokio clock" (§14.2) needs the tokio feature `test-util`. The core asks for `full`, and `full` does not have it.
- `daemon/deny.toml` would be a second list of exceptions, which must follow the one of the core.

FIX: delete the fallback. Add `[dev-dependencies] tokio = { version = "=<the locked one>", features = ["test-util"] }`. Use `cargo deny --config ../core/rust/obscura-core/deny.toml`: this gives "advisories ok" for `aarch64-apple-darwin` with the crates of the daemon [tested, offline]. It also reports `pin-project-lite` as yanked, as in the Ombra repo.
VERIFY: `test.zsh`, checks "cargo deny" and "equal crate versions".
RESOLUTION: The fallback is deleted, `tokio` has `test-util` for the tests (§12), and `cargo deny` uses the list of the core (§13.4).

### BP-15 [low] [fixed] The licence files have a maker and a reader, but no format
PROBLEM: I makes `Resources/Licences/` ("one text for each licence with the crates that use it", D:1372), and H writes `LicencesView` with "a list at the left, full text at the right" (UI 9.3). The names, the form of the crate list and the order are not said. The Ombra repo has a script for exactly this work, `core/scripts/rust-notices.zsh` (groups equal texts, finds texts of git crates, works offline). The plan does not name it.
FIX: the format: one `.txt` file for each text, the file name is the title in the list, the first line is the list of crates, then an empty line, then the text. `licences.zsh` starts as a copy of `rust-notices.zsh` with the target `aarch64-apple-darwin` and `daemon/` as its folder.
VERIFY: `LicencesView` in the picture tool shows each file. The number of crates in all files is equal to the number in `cargo tree -e normal,no-proc-macro`.
RESOLUTION: The format and the source script are in §13.3.

## Checked and sound

- **Each core call of §5.3 exists, is public, and has the shape of the table.** A crate outside the core compiles with all of them: `Manager::new`, `maybe_update_exits`, `maybe_update_relays`, `subscribe`, `traffic_stats`, `login`, `logout`, `delete_account`, `get_account_info`, `use_referral_code`, `get_service_status`, `wake`, `run_on_client_state` (`C/manager.rs:202`, `228`, `232`, `236`, `240`, `244`, `259`, `279`, `283`, `291`, `295`, `415`, `452`). `borrow`, `subscribe`, both cached lists, `set_pinned_exits`, `set_feature_flag`, `set_tunnel_target_state`, `set_sni_relay`, `set_in_new_account_flow`, `set_dns_content_block`, `refresh_os_network_config`, `set_wg_key_max_age`, `rotate_wg_key` (`C/client_state.rs:205`, `209`, `302`, `306`, `310`, `316`, `322`, `349`, `361`, `378`, `444`, `1097`, `1142`). `retry_connect_now` (`C/tunnel_state.rs:630`), `delete_backups` (`C/config/persistence.rs:176`), the `Os` trait, `PacketBuffer`, `QuicWgConnPacketSender::send` (`C/quicwg.rs:382`), `version_bytes` (`C/config/cached.rs:46`). `DnsContentBlock` from JSON works.
- **Cargo.** The `[patch]` path, the copied lock file (530 crates in place of 567: only the GTK crates go away, no version changes), `--locked --offline`, toolchain 1.100.1, the three crate types. Release with LTO: about 2 minutes on this Mac. The stripped program with the core has 6.3 MB. It links only Security, CoreFoundation, libiconv and libSystem. With the flags of `build.zsh`, no home path is in it. Clippy with `-D warnings` does not fail for the one warning of the core (an import that is not used).
- **The core in the profile.** `Manager::new`, two changes, a log out and the write of `core/config.json` work inside `sandbox.sb` without a new line. So the line "never together in one process before the first install" (§18) can go, except for the part as root.
- **SwiftUI without macros.** One file with these names compiles for macOS 27.0 with the settings of `Package.swift`: `Window` with `defaultLaunchBehavior(.suppressed)`, `restorationBehavior(.disabled)`, `windowResizability`, `windowToolbarStyle`, `commands`; `NavigationSplitView`, `searchable(isPresented:placement:)`, `searchFocused`, `safeAreaBar`, `.pickerStyle(.tabs)` (new in macOS 27), `ContentUnavailableView`, `navigationSubtitle`, `onKeyPress`, `accessibilityActions`, `.glassProminent`; `NSMenuItem` `subtitle`, `badge`, `sectionHeader`; `LAContext`, `UNUserNotificationCenter`, `statusForLegacyPlist(at:)`, `.currentHostOnly`. In the interface files only `State`, `Entry`, `Animatable`, `AnimatableIgnored`, `Preview` and `Previewable` are macros. `@Bindable`, `@FocusState` and `@Observable` work. The behaviour at run time stays a question of §8.11.
- **What stays from M0** (§8.10) is correct: `DaemonClient`, `DaemonLink`, `BundleCheck`, `Theme` and the package scripts need no new design. The XPC shim needs no change for the new commands.
- `build.zsh` and `packaging/` need only the changes that §16.1 names. `test.zsh` starts its three core checks by itself, because `core/` exists now.
