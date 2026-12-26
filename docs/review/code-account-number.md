# Review: each way of the account number in the code

2026-12-25. Checked: `daemon/src/{protocol,engine,control,files,log,ipc,cleanup,main}.rs`, `daemon/csrc/xpc_shim.c`, `Sources/OmbraKit`, the account, login, new-account and diagnostics views, `Sources/OmbraShots`, the fixture, the pictures, the log lines of the core at `9e89bd8` and of its API crate, against DESIGN §5.10, §5.11, §7.3, §8.9, §9 and UI 7.4, G4, G5.
How: in a private copy, by reading, with new tests (each request of the fixture for two users, the real core with a false service, the real `LAContext` in a sandbox) and with 46 weakenings of the code ("mutations"). Nothing ran as root, and no real service or account was used. Line numbers are from the copy: the repo changed during the review, but not in the places named here.

### AN-1 [high] [fixed] A program of the user can turn Touch ID off, and one click then shows the number or deletes the account
PROBLEM: `MacOwner.canAsk` (`Sources/Ombra/Views/Account/AccountAccess.swift:15`) drops the error of `canEvaluatePolicy`. So each error counts as "this Mac has no password", and not only `passcodeNotSet`.
- A process without special rights can make this error: it starts the app in a sandbox that refuses the Mach services of `CoreAuthentication`. The program file does not change, so the code hash is the same and the pin of the daemon passes.
- Then `use` (`:61`) shows the normal dialog "Use your account number now?", and "Continue" gives the number. `delete` (`:98`) sends `deleteAccount` with no proof at all: only its own dialog is in front.
- Who can do it: a person at an unlocked Mac with one line in Terminal, or a program with Accessibility rights. DESIGN §9.1 says that Touch ID stops exactly this click, "except on a Mac without a password". SE-9 asked which errors count, and the code does not decide it.

EVIDENCE:
- `sandbox-exec -p '(version 1)(allow default)(deny mach-lookup (global-name-regex #"^com\.apple\.CoreAuthentication"))' <program>` on this Mac, which has a password. Without the sandbox `canEvaluatePolicy` gives true. In it: false, with `NSCocoaErrorDomain 4099`. `passcodeNotSet` is `LAError -5`. The test program had the hardened runtime and the entitlements of the app.
- A test with the real `MacOwner` and the false client, in this sandbox: `question == .show`, then `proceed` gives the number, and `delete` sends `deleteAccount`. No prompt came.
- The pin: `requests_replies_and_pushes_go_through_the_shim`, which uses the real code requirement, also passes in this sandbox.
- Not tested: the full app with a root daemon.

FIX: The normal dialog comes only for `LAError.passcodeNotSet`. For each other error of `canEvaluatePolicy`, nothing opens and nothing is deleted, and the text is `Texts.authFailed`. `OwnerCheck` then needs three results (can ask, no password, error) in place of a Bool. DESIGN §8.9 and UI 7.4: "only for `passcodeNotSet`" in place of "for example".
VERIFY: Swift tests with a fake that gives an `NSCocoaErrorDomain` error: no question, no request, no `deleteAccount`, one text. T27: start the installed app with the command above, then "Show" and "Delete Account" give the error.
RESOLUTION: `OwnerCheck` has three results, and only `passcodeNotSet` gives the normal dialog. Tests `onlyAMissingPasswordTakesThePromptAway`, `withAnErrorBeforeThePromptNothingOpensAndNothingIsDeleted` and `onlyAMacWithoutAPasswordGetsTheNormalDialog`. DESIGN §8.9. T27 step 5.

### AN-2 [high] [fixed] An old `login-user` file can give the number of a new login to the user before
PROBLEM: only a complete log out deletes `login-user`. `begin` (`daemon/src/control.rs:298`) reads it also when the core has no account, and `log_in` (`:575`) does not remove it. The new user is written only after the core stored the account (`see_account`, `:614`).
- The file is old after these events: the core found a damaged `config.json` and started empty, the daemon ended between the log out of the core and `after_logout`, or the delete of the file failed.
- Then user B logs in, and one more fault comes: the daemon ends (upgrade, power, `SIGKILL`) before `see_account`, or the disk is full, so that the write of `login-user` fails. After an error, `Files::write` keeps the old file.
- After the next start, user A is the owner of the account of B: A gets the number and can delete the account. B gets `other`.
- The result is the worst one, but two faults must come together. So this is not critical.

EVIDENCE: two scripts with the real `Files` and the scripted core, users 501 (old) and 502 (new).
- End before `Done`: `accountNumber` of 501 gives `Number`, the one of 502 gives `other`.
- Write error: `login` replies `saveFailed`, the file still has `501`. After one restart, 501 gets `Number`, and its `deleteAccount` starts `Call::Delete`.

FIX: An account of the core and an owner exist together, or nobody is the owner. (1) `begin`: if the core has no account, set the user to `None` and delete the file. (2) `log_in`: delete the file before `Core::start`. If this fails, reply `saveFailed` and start nothing. A delete also works on a full disk. Each fault after it leaves nobody, which is the closed side.
VERIFY: The two scripts as tests of `control.rs`: `other` for both users after the restart. `a_new_account_whose_file_failed_keeps_its_page_and_shows_its_number` must still pass.
RESOLUTION: The file goes away at a start without an account and before each login. Test `an_old_user_never_owns_the_account_of_a_new_login`. DESIGN §5.9, §6.15.

### AN-3 [medium] [fixed] After a failed log out, the number stays on the disk, and the app hides this and has no second "Log out"
PROBLEM: DESIGN §5.10 and CI-4: after `saveFailed` the number is still on the disk, the app says it, and "Log out" can be used again. The app does not do this.
- The core has no account in memory after the error, so the next state has `loggedIn: false`, and the window goes to Login (`Sources/OmbraKit/Wording.swift`, `page = .login`). The error text is a value of `AccountView` (`:13`, `:187`) and goes away with it. `NewAccountView` ("Leave") has the same fault.
- Only these two pages send `logout`. So no control can repeat it, also after the user made space.
- The text would also be wrong: "Failed to log out. Ombra could not save the account on this Mac."
- At the next start of the daemon the account is back, and no user is stored. The page then says "Another user of this Mac logged in to this account", which is not true.
- The user believes that the number left this Mac, for example before a sale.

EVIDENCE: Real core, folder without write permission: `Logout` gives `SaveFailed`, `logged_in` is false, and the number is in `config.json`. It is still there 1 s after the disk works again. The next start has `logged_in: true` and the number. Swift test: after the reply and the state, `page` is `login` and `notice` is nil.
FIX: The daemon already accepts a `logout` without an account. So the model keeps the failed log out until a `logout` or a `login` works, and Login shows it: "The account number is still on this Mac. Free some space, then log out again." with the button "Log out". If no user is stored, `accountNotMine` needs a second text.
VERIFY: Swift test: `saveFailed`, then the state without a login: the page Login has the text and the button, and a second `logout` ends both. T14 with a full disk.
RESOLUTION: The page Log In shows the failed log out with "Log out", also for an account without a stored user. Tests `aLogOutThatCannotDeleteTheNumberStaysUntilOneWorks`, `anAccountEndsTheTextOfTheFailedLogOut` and `after_a_log_out_that_failed_each_user_can_log_out_again_also_after_a_new_start`. DESIGN §5.10. T14 step 5.

### AN-4 [medium] [fixed] No check fails if the pages stop hiding the number, or if the real prompt is gone
PROBLEM: `AccountAccessTests` tests the object with a fake owner. The connection to the page and to macOS has no test, although DESIGN §9.2 calls these rules tested. T27, the only test with a real prompt, is "Record" and not "Must", so a release does not need it.
EVIDENCE: `swift test` passes with each of these changes, one at a time:
- `MacOwner.ask` returns without a prompt. `MacOwner.canAsk` is always false.
- `AccountView` without `.onDisappear { access.end() }`, without `appLeft()`, without the end at the lock of the screen, without the end when the display sleeps (`AccountView.swift:76-84`).
- `AccountView` shows the number controls without `account.mine` (`:29`).
- `NewAccountView` without `.onDisappear { number = nil }` (`:64`).
- `LoginView` without `.onDisappear { number = "" }` (`:118`), and without the clear after `invalidAccount` (`:144`).
- The copy without `.currentHostOnly` (`AccountAccess.swift:159`), so it can go to other devices.

FIX: Move the list of the notifications that end a visit into `AccountAccess` (it gets the notification centres as arguments, as `NumberClipboard` does), and test it there. For the lines that must stay in a view or in `MacOwner`, one source test looks for each line, as `theNumberCannotBeSelected` does. Make T27 "Must".
VERIFY: Each change above makes one test fail.
RESOLUTION: The events are in `AccountAccess`. Tests `eachEventOutsideOfThePageEndsTheVisit`, `withoutOtherValuesTheVisitUsesMacOS`, `thePromptIsTheOneOfMacOS` and `eachPageForgetsTheNumber`. T27 is "Must".

### AN-5 [medium] [fixed] No test has a change of the user while a login runs
PROBLEM: a login takes up to 65 s. In this time another user can come to the screen, and the app of this user sends `hello`. The code is correct: `login_by` keeps the user of the command (`control.rs:579`, `:619`). But if a later change takes the user of the last request, the second user becomes the owner and gets the number, and all tests pass.
EVIDENCE: `self.login_user = self.user` in `see_account`: 389 tests pass. A new script (login of 501, `hello` of 502, then `Done`) passes now and fails with this change: the file has `502`.
FIX: Add this script to `control.rs`, also for `createAccount`.
VERIFY: It fails with the change above.
RESOLUTION: Test `a_change_of_the_user_during_a_login_does_not_change_the_owner`. DESIGN §5.10.

### AN-6 [low] [fixed] The test for "never selectable" looks at three files, but the setting also comes from each view around them
PROBLEM: `.textSelection` goes down to each `Text` inside a view. `theNumberCannotBeSelected` (`AccountAccessTests.swift:297`) reads only `AccountView`, `AccountAccess` and `NewAccountView`. One line in `RootView` or `pageForm()` makes the number selectable, and SE-8 is back.
EVIDENCE: `.textSelection(.enabled)` in `RootView` after `.tint`: all tests pass. A small program shows that SwiftUI then adds an `AppKitTextInteractionView` for a `Text` that has no own modifier.
FIX: Set `.textSelection(.disabled)` in `NumberText`, which then does not depend on the views around it. The test searches all of `Sources/Ombra` and permits only the three files that need it (`LicencesView`, `ServerInfo`, `ServiceView`).
VERIFY: The change above makes the test fail.
RESOLUTION: `NumberText` has `.textSelection(.disabled)`. Test `theNumberCannotBeSelectedAndTheOtherValuesCan` reads all of `Sources/Ombra`. DESIGN §8.9.

### AN-7 [low] [fixed] No test fails if the daemon logs the text of a message
PROBLEM: DESIGN §5.11 forbids IPC text in a log. A line `tracing::info!(text = …)` with the full message goes into `ombrad.log`, because `text` is in `WORDS` (`daemon/src/log.rs`). The second net hides 20 digits in a row, so the test with the number stays green. It does not hide a number with a missing digit, or one in groups.
EVIDENCE: the message as `text` in `on_message` (`daemon/src/ipc.rs`), and the wrong message as `text` in `Request::decode`: all tests pass for both.
FIX: Only `sys/pf.rs` can use the field `text`. The source test `each_message_of_the_daemon_is_a_fixed_text` checks it.
VERIFY: Both changes make this test fail.
RESOLUTION: Test `each_message_of_the_daemon_is_a_fixed_text` permits the field `text` only in `sys/pf.rs`. DESIGN §5.11.

### AN-8 [low] [fixed] "Try Again" on the page of a new account can put the number into a closed page
PROBLEM: UI 7.4: an answer after the window closed is dropped. `load` looks at `Task.isCancelled`. SwiftUI cancels only the task of `.task`. The button starts its own `Task { await load() }` (`NewAccountView.swift:49`), which nobody cancels. If the window closes before the answer, `number` is set again after `.onDisappear` set it to nil, and it stays there while the window is closed.
EVIDENCE: by reading. A small program shows that a closed `Window` calls `.onDisappear` and that SwiftUI keeps the scene.
FIX: The button changes a counter, and the page uses `.task(id: counter) { await load() }`.
VERIFY: No `Task {` around `load()` in this file. T28: close the window during the wait.
RESOLUTION: "Try Again" changes a counter, and the page uses `.task(id:)`. Test `eachPageForgetsTheNumber`.

### AN-9 [low] [fixed] The Swift types show the number in their debug text
PROBLEM: in Rust, `AccountNumber` hides itself (DESIGN §5.10). In the app the number is a `String` in `Request.Fields.account` and `DaemonMessage.number` (`Sources/OmbraKit/Protocol.swift`). So one `print`, `NSLog`, `dump` or a `fatalError` with such a value writes it to the system log or to a crash report. Nothing does this now, and no test looks for it.
EVIDENCE: `"\(Request.login(account: …))"` and `"\(DaemonMessage(number: …))"` contain the full number. With an `NSLog` of the answer in `AppModel.accountNumber`, all tests pass.
FIX: A small `AccountNumber` type in `Protocol.swift` with a hidden `description`, `debugDescription` and `customMirror`. A source test: no `print`, `NSLog`, `Logger`, `os_log` or `dump` in `Sources/Ombra` and `Sources/OmbraKit`.
VERIFY: A test like `the_account_number_is_not_in_the_debug_text` for both types.
RESOLUTION: The type `AccountNumber` of the kit hides its digits. Tests `theAccountNumberIsNotInTheTextOfAMessage` and `theAppWritesNoLog`. DESIGN §8.2.

## Not proven

- **The owner is only a user ID.** macOS gives each guest session the same ID, and it can give the ID of a deleted user to a new one. The next person would then be the owner. No test here: it needs a second user. T16 must have it: log in as the guest, end the session, start a new guest session. If the number shows, never store the guest as the owner.
- **Clipboard history of macOS and of other programs.** The marks are only an agreement between programs. I found no proof that the history of macOS 27 obeys them. T28 must look at it.
- A crash or a `kill -9` of the app in the 60 s after a copy leaves the number in the clipboard. Nothing clears it at the next start.
- A minimized window does not end the visit while Ombra stays the active app. The picture in the Dock can show the number for up to 2 minutes. Screen recording and screen sharing also see it. The design says nothing about both.
- The raw text of a service error can hold what the app sent. In `detailed.log` the second net hides 20 digits in a row, but not a number in groups. No real answer of the service was seen.
- The pin, the user ID and Touch ID with the installed, signed app and launchd.
- DESIGN §8.9 permits the number in the fragment of the two links to `obscura.com`. The task of this review says "never in a URL". The code obeys the design.

## Checked and sound

- **Daemon, outputs:** all requests of the fixture, for the owner, another user and no login: 260 replies, pushes and debug texts and 66 log lines have no 6 digits in a row of the number, except the one reply to `accountNumber`. The real core with a service that repeats the number in its errors: 396 raw lines of all levels have no 5 digits in a row of it, and no token. One warning of the API crate (`Oroo1Xah`) has the error text of the service: the short log keeps only its ID.
- The debug text of the core type `AccountId` shows the first three digits, and its `Display` shows all. No line of the core uses either one. DESIGN §5.11 says "hide": correct the sentence.
- **Files:** only `core/config.json` has the number. A damaged config leaves no copy, and a normal log out deletes it. `login-user` that is absent, `+501`, a link or not readable is nobody.
- **Peer:** the user ID comes from the connection and not from the message. The shim tests the console for each new peer, message, reply and push. An unknown or closed peer gets no answer.
- **Panic and crash:** the hook writes only the place, the core dump limit is 0, and a test finds a change of it.
- **App:** cancel, error, lockout, a late answer, the 2 minutes, another app in front and the end of the visit during the prompt are correct in `AccountAccess`. There is one window and one `AccountAccess`. The menus have no number and go through the same prompt. A closed window ends the visit (small SwiftUI program). The model does not keep the answer. The hidden number has no digits for VoiceOver.
- **Clipboard:** marks, the change count before the clear, a second copy, a copy of the user in between, and the end of the app. `NSSupportsSuddenTermination` is false.
- **Diagnostics:** two lines of the app and the text of the daemon. The detailed log needs the check box each time.
- **Pictures and texts:** only the number of the fixture, and in the picture of a wrong number the same digits with a wrong last one. The tests also use the made-up numbers of Ombra Android.
- **Mutations:** 28 of 46 make a test fail, for example no user check for the number or for the delete, no stored user means each user, the number in `hello`, a debug text with the number, no second net, no pin, no console check, `mine` always true, no prompt, the number after the visit, a late answer, delete without a prompt, a copy without the mark. 2 of the other 18 change nothing for the user (the old user stays in memory after a log out, or is set too early: `is_owner` also needs a login). The other 16 are in AN-4 (11), AN-7 (2), AN-5, AN-6 and AN-9.
