# UI proof table and text comparison (DESIGN §16.3)

Made on 2026-12-25 from `docs/research/ui-concept.md` parts 11 and 15, `docs/screenshots`, `Sources` and `Tests`, and updated after the fixes of `code-app.md`.
How: by looking at the pictures and reading the tests. A script checked that each picture, each test and each daemon test of this table exists.

## 1. Proof of each row of UI part 15

- A picture name stands for its two files, for example `17-protected` for `17-protected-light.jpg` and `17-protected-dark.jpg`.
- **no proof**: no picture and no test compares the control with the concept.

Sum: 179 rows. 178 have a proof, 1 is open: EX-187, the permission for notifications.

| Row | Feature | Proof | Note |
|---|---|---|---|
| EX-1 | Install | picture `01-loading` | The package and the README are not the app |
| EX-4 | Start view "Starting Obscura", "Loading initial app status" | pictures `01-loading`, `01-loading-vpn-was-on`; test `WordingTests.withoutAStateTheAppSaysOnlyWhatItKnows` |  |
| EX-5 | The service does not answer ("Problem initializing Tunnel Provider") | pictures `02-no-answer`, `02-no-answer-off`, `02-no-answer-missing`, `03-service-fault`; test `ServiceTextTests.theFirstCauseThatIsTrueHasItsSentenceAndItsButton` |  |
| EX-6 | Question "Open at Login" | picture `open-at-login`; test `WordingTests.theWindowShowsTheFirstPageThatIsNecessary` |  |
| EX-8 | "System Extension Update Required", "Disconnect and Update" | pictures `02-no-answer-updated`, `about`; test `ServiceTextTests.theCommandsKnowHowOmbraWasInstalled` |  |
| EX-9 | Uninstall, and the way out when nothing works | pictures `help`, `02-no-answer`; test `TextsTests.theWaysOutHaveTheirCommands` |  |
| EX-10 | Order of the first run | test `WordingTests.theWindowShowsTheFirstPageThatIsNecessary` |  |
| EX-11 | Dock app and menu bar app | test `AppDelegateTests.theDockIconIsThereOnlyWhileTheWindowIsOpen` | |
| EX-12 | One main window | picture `17-protected`; test `AppDelegateTests.theWindowHasTheFrameOfTheLastTime` | T24 step 11 has the real window |
| EX-13 | Sections Connection, Location, Account, Settings, Help, About | picture `17-protected`; test `TextsTests.theProtocolsAndTheDialogsHaveTheirWords` |  |
| EX-14 | The window opens on Connection | test `AppDelegateTests.aStartByHandOpensConnection` |  |
| EX-15 | Window title = section name; "Obscura" while logged out | pictures `07-login`, `account`, `17-protected` |  |
| EX-16 | Closing the window | tests `AppDelegateTests.onlyAStartByHandOpensTheWindow`, `AppDelegateTests.theDockIconIsThereOnlyWhileTheWindowIsOpen` | |
| EX-17 | Command-Q is "Close Window" in the app menu | test `MainMenuTests.commandQAndCommandWCloseTheWindow` | |
| EX-18 | App, Edit, View, Window and Help menus | tests `MainMenuTests.theMainMenuHasTheItemsAndTheKeysOfTheTable`, `MainMenuTests.eachItemDoesItsWork`, `MainMenuTests.onAGatePageOnlyDisconnectWorks` | |
| EX-19 | One process | tests `AppDelegateTests.aSecondStartOpensTheFirstAppAndEnds`, `AppDelegateTests.anAppThatEndsInTheseTwoSecondsIsNoFirstOne` | |
| EX-20 | Start as a login item | test `AppDelegateTests.onlyAStartByHandOpensTheWindow` | The event of a real login is an owner test |
| EX-21 | Open again from Finder, Spotlight or the Dock | test `AppDelegateTests.onlyAStartByHandOpensTheWindow` |  |
| EX-22 | Hidden sidebar while logged out or during creation | pictures `01-loading`, `02-no-answer`, `open-at-login`, `07-login`, `new-account` |  |
| EX-23 | "Light", "Dark", "System" | picture `settings` |  |
| EX-24 | Command-J changes light and dark | test `MainMenuTests.commandJChangesTheAppearance` | |
| EX-26 | Character art, pixel backgrounds, colours of the official app | pictures `17-protected`, `icons`; test `PaletteTests.eachPairOfTextAndFillCanBeRead` |  |
| EX-27 | Round button "to the top" in long lists | picture `location` |  |
| EX-28 | Text cannot be selected | pictures `location`, `help`; test `SourceTests.theNumberCannotBeSelectedAndTheOtherValuesCan` | |
| EX-33 | Launcher shortcuts "Connect", "Disconnect" | tests `NavigatorTests.theMainButtonAndTheSwitchDifferOnlyInTheChoice`, `MenuTests.eachStateHasItsRowsInTheOrderOfTheTable`, `MainMenuTests.theMainMenuHasTheItemsAndTheKeysOfTheTable`, `MainMenuTests.eachItemDoesItsWork` | |
| EX-34 | Badge on "Account" | pictures `08-no-time-expired`, `account-expires-soon`; test `AccountTextTests.theBadgeCountsTheLastTenDays` |  |
| EX-35 | Icon states | picture `icons`; test `AppDelegateTests.theIconHasTheShapeOfTheState` |  |
| EX-36 | Icon for a problem | picture `icons`; tests `NoticeTests.eachCodeHasItsTextAndItsButtons`, `AppModelTests.theNoticeOfTheLockStaysClosedUntilTheLockWorksAgainOrTheNextConnect` |  |
| EX-37 | Up and down activity in the icon, from 10 kB/s | picture `icons`; test `TrafficTests.theRateIsTheDifferenceOfTwoAnswers` |  |
| EX-38 | Accessibility text of the icon | test `GatePageTests.theLabelOfTheIconIsTheShortFormAndTheBrokenLock` | |
| EX-39 | The switch row | tests `MenuTests.eachStateHasItsRowsInTheOrderOfTheTable`, `MenuTests.withoutAStateTheMenuHasOnlyWhatWorks` |  |
| EX-40 | Status line of the row | tests `MenuTests.eachStateHasItsRowsInTheOrderOfTheTable`, `WordingTests.eachMomentHasTheWordsOfTheFirstRowThatIsTrue` |  |
| EX-41 | Text with the pointer on the row | tests `MenuTests.withThePointerTheSwitchSaysWhereItConnects`, `MenuTests.eachStateHasItsRowsInTheOrderOfTheTable` |  |
| EX-42 | Lock line in the menu | tests `MenuTests.eachStateHasItsRowsInTheOrderOfTheTable`, `WordingTests.eachResultOfTheLockHasItsWords` |  |
| EX-43 | A connect error from the menu | tests `MenuTests.eachStateHasItsRowsInTheOrderOfTheTable`, `MenuTests.eachMomentHasTheItemsOfTheTable` |  |
| EX-44 | "Connect via..." | test `MenuTests.theSubmenuHasThePinsAndTheLastChoice` |  |
| EX-45 | "Use another server in this city" in the menu | test `MenuTests.theOtherServerTheRatesAndTheSwitchesComeFromTheModel` |  |
| EX-46 | "Open Obscura Manager..." (Command-O) | test `AppDelegateTests.theStatusMenuHasOneItemForEachRowAndChangesOnlyTheOthers` |  |
| EX-47 | "Fund your account..." row | test `MenuTests.theAccountRowComesTenDaysBeforeTheEnd` |  |
| EX-48 | "Live Usage" | test `MenuTests.theOtherServerTheRatesAndTheSwitchesComeFromTheModel` |  |
| EX-49 | "Create Debug Bundle", "View Latest Debug Bundle" | picture `help`; tests `MenuTests.eachStateHasItsRowsInTheOrderOfTheTable`, `MenuTests.withoutAStateTheMenuHasOnlyWhatWorks` |  |
| EX-50 | Version line | test `MenuTests.eachStateHasItsRowsInTheOrderOfTheTable` |  |
| EX-51 | "Quit and Disconnect" | tests `AppDelegateTests.quitAndDisconnectEndsAfterTheAnswer`, `AppDelegateTests.aLockThatDoesNotOpenKeepsTheAppAndOpensConnection`, `AppDelegateTests.withoutASessionTheAppAsksBeforeItEnds`, `MainMenuTests.commandQAndCommandWCloseTheWindow`, `TextsTests.theQuestionsOfThePagesHaveTheirWords` | |
| EX-52 | Quick Settings tile | test `MenuTests.eachMomentHasTheItemsOfTheTable` |  |
| EX-53 | "Quick Connect" | picture `10-off`; tests `NavigatorTests.theMainButtonAndTheSwitchDifferOnlyInTheChoice`, `MenuTests.theSubmenuHasThePinsAndTheLastChoice` |  |
| EX-54 | Connect with the last used choice | tests `NavigatorTests.theMainButtonAndTheSwitchDifferOnlyInTheChoice`, `AppDelegateTests.theConnectAtLaunchWaitsForTheNetworkAndGoesOutOneTime`, `MainMenuTests.theItemOfTheLastChoiceConnectsToIt` | |
| EX-55 | "Cancel Connecting", "Cancel" | pictures `15-connecting`, `settings-changed`; test `MenuTests.eachStateHasItsRowsInTheOrderOfTheTable` |  |
| EX-56 | "Disconnect" | pictures `17-protected`, `location`, `account`, `settings`, `help`, `about` |  |
| EX-57 | City choice next to the connect button | pictures `10-off`, `17-protected`, `10-off-no-lists`; test `LocationsTests.theLocationMenuHasThePinsTheLastChoiceAndTheContinents` | |
| EX-58 | State words | pictures `17-protected`, `10-off`, `16-other-vpn`; tests `WordingTests.eachMomentHasTheWordsOfTheFirstRowThatIsTrue`, `WordingTests.eachRowOfTheTableHasASample` |  |
| EX-59 | Second line under the state | tests `WordingTests.eachMomentHasTheWordsOfTheFirstRowThatIsTrue`, `WordingTests.anAccountWithoutTimeSaysWhatToDo` |  |
| EX-60 | "Traffic is protected" | pictures `17-protected`, `18-old-flows`, `19-lock-not-tested`, `20-lock-broken`; test `HonestyTests.protectedIsOnlyForAGoodLockWithoutOldConnectionsAndWithoutAProblem` |  |
| EX-61 | Lock indicator | pictures `17-protected`, `19-lock-not-tested`, `20-lock-broken`, `settings-changed`; test `WordingTests.eachResultOfTheLockHasItsWords` |  |
| EX-62 | Change of the exit while connected | pictures `13-changing`, `location-changing`; test `AppModelTests.anOwnConnectWhileConnectedIsAChangeUntilTheNewPlaceWorks` |  |
| EX-63 | Offline | pictures `09-offline`, `12-offline-vpn-on` |  |
| EX-64 | "Validating Account..." | picture `10-off-validating`; test `AppModelTests.theAccountIsValidatedForTenSecondsAtMost` |  |
| EX-65 | "Manage Account" in place of connect | pictures `08-no-time-expired`, `08-no-time-not-started`, `08-no-time-payment-failed` |  |
| EX-66 | Path picture | pictures `17-protected`, `10-off`, `15-connecting`, `16-other-vpn` |  |
| EX-67 | "Check my Connection" | picture `17-protected`; tests `NavigatorTests.disconnectAndOpenWaitsForTheOpenLock`, `MainMenuTests.eachItemDoesItsWork` | |
| EX-68 | "Current Session" hh:mm:ss | pictures `17-protected`, `location`; test `TrafficTests.theSessionHasHoursMinutesAndSeconds` |  |
| EX-69 | Latency and protocol in use | picture `17-protected` |  |
| EX-70 | "Reveal server info" | pictures `location`, `location-one-server` |  |
| EX-71 | "Matches published key for {server}" | picture `location`; test `NavigatorTests.onlyALinkWithHttpsOpens` |  |
| EX-72 | Error texts | tests `NoticeTests.eachCodeHasItsTextAndItsButtons`, `MenuTests.eachStateHasItsRowsInTheOrderOfTheTable` |  |
| EX-73 | When an error shows | tests `NoticeTests.aProblemThatARetryCanFixWaitsForFiveSeconds`, `AppModelTests.aProblemThatARetryCanFixShowsAfterFiveSecondsOfErrors` |  |
| EX-74 | One-click fixes | tests `NoticeTests.eachButtonHasItsLabel`, `NavigatorTests.aFixWithACommandSendsOnlyThisCommand`, `NavigatorTests.aFixWithAPlaceOpensTheWindowThere` |  |
| EX-75 | A fix that needs a web page while the VPN connects | picture `dialog-web-page`; tests `NavigatorTests.whileConnectingEachWebPageAsksToDisconnectFirst`, `NavigatorTests.whileConnectingNoFixOpensAWebPage`, `NavigatorTests.ifTheLockDoesNotOpenNoPageOpens`, `NavigatorTests.disconnectAndOpenWaitsForARunningConnect` | |
| EX-76 | An expired account during a connect | test `AppDelegateTests.anExpiredAccountOpensAccountOneTimeForEachConnect` |  |
| EX-77 | No time limit for a connect | picture `15-connecting-no-answer`; test `AppModelTests.theHintOfASignInPageComesAfterTenSecondsInConnecting` |  |
| EX-78 | Time between tries | tests `NavigatorTests.aFixWithACommandSendsOnlyThisCommand`, `LocationsTests.aClickOnARowConnectsExceptOnTheOneInUse` | |
| EX-79 | "Now connecting to {city}" message | pictures `15-connecting`, `13-changing`; test `WordingTests.theTargetGivesThePlace` |  |
| EX-80 | Messages for results: "Error Connecting", "Success", "Failed", "Rotated", "Error Fetching Status" | pictures `account-unknown`, `account-refresh-failed`, `07-login-refused`, `notice-connect-refused`; tests `AppModelTests.theErrorOfAConnectEndsAtItsEvents`, `GatePageTests.anErrorOfTheLastCommandShowsAlsoWhenTheVPNIsOff` | |
| EX-82 | VPN wanted, but no login | picture `06-login-vpn-on`; test `AppModelTests.disconnectWorksWhileALoginWaits` |  |
| EX-83 | List of cities by continent | picture `location`; test `PlacesTests.theTreeHasTheOfficialOrder` |  |
| EX-84 | A click on a location | test `LocationsTests.aClickOnARowConnectsExceptOnTheOneInUse` | |
| EX-85 | Search | pictures `location-search`, `location-no-match`; test `PlacesTests.theSearchIgnoresCaseAndAccents` |  |
| EX-86 | Pinned cities | picture `location`; tests `MenuTests.theSubmenuHasThePinsAndTheLastChoice`, `AppModelTests.eachFunctionSendsItsCommandAndGivesItsAnswer` |  |
| EX-87 | "Last chosen" | pictures `location`, `10-off` |  |
| EX-88 | Locations that cannot be used | pictures `location-offline`, `location-no-time`; test `AppModelTests.aPlaceCanBeChosenOnlyWithANetworkAndAnAccountWithTime` |  |
| EX-89 | "No exit servers found", "Fetch list of exits" | pictures `location-loading`, `location-no-list`, `location-entry-loading`, `location-entry-no-list` |  |
| EX-90 | Refresh of the list | picture `location-no-list`; test `AppModelTests.anEmptyListIsAskedOneTimeForEachOpenWindowOrMenu` | |
| EX-91 | Choice of a country | picture `location` |  |
| EX-92 | Choice of one server | pictures `location`, `location-one-server` |  |
| EX-93 | "3 cities · 7 servers" | picture `location`; test `TextsTests.aTextWithANumberHasAFormForOne` |  |
| EX-94 | Another server in the same city | pictures `17-protected`, `15-connecting-server-down`; tests `PlacesTests.theNextServerStaysInTheCity`, `NavigatorTests.anotherServerExplainsItselfOneTime` |  |
| EX-95 | Dialog at the first use of EX-94 | picture `dialog-another-server`; test `TextsTests.theProtocolsAndTheDialogsHaveTheirWords` |  |
| EX-96 | Entry relay choice | pictures `location-entry`, `17-protected` |  |
| EX-97 | Pinned relays | picture `location-entry` |  |
| EX-98 | A chosen place that is not in the list | test `NoticeTests.eachCodeHasItsTextAndItsButtons` |  |
| EX-99 | "Data centre N · Tier N" at a server | picture `location` |  |
| EX-100 | Log in with the number | pictures `07-login`, `07-login-wrong-number`; tests `ChecksTests.theDigitsAreInGroupsOfFourWhileTheUserTypes`, `ChecksTests.aNumberWithItsCheckDigitIsGood` |  |
| EX-101 | 65 s limit of a log in | test `NoticeTests.eachErrorOfARequestHasAText` | The limit of 65 s is in the daemon |
| EX-102 | Log-in errors | picture `07-login-refused`; test `NoticeTests.eachErrorOfARequestHasAText` |  |
| EX-103 | AutoFill can save the number | test `SourceTests.theFieldForTheNumberIsNoPasswordField` | |
| EX-104 | "Terms of Service and Privacy Policy" | pictures `07-login`, `about` |  |
| EX-105 | Facts on the first page | picture `07-login` |  |
| EX-106 | "Create an Account" | picture `07-login` |  |
| EX-107 | "Start Trial" | pictures `06-login-vpn-on`, `07-login-wrong-number` |  |
| EX-108 | Referral switch | picture `07-login` |  |
| EX-109 | New number: show, copy, store | picture `new-account`; test `AccountAccessTests.aCopyCountsAsSavedOnlyUntilTheClear` | |
| EX-110 | "Please confirm that you have stored your account number somewhere secure" | picture `dialog-payment`; test `TextsTests.theQuestionsOfThePagesHaveTheirWords` | |
| EX-111 | "Done" | picture `new-account-active`; tests `AppModelTests.aPaymentThatActivatesTheNewAccountEndsItsPageOneTime`, `AppModelTests.anotherWayToAnActiveAccountKeepsThePage` |  |
| EX-112 | "Want to use an existing account instead? Go back" | pictures `new-account`, `dialog-leave-account`; test `TextsTests.theQuestionsOfThePagesHaveTheirWords` | |
| EX-113 | The creation page comes back after a restart | test `WordingTests.theWindowShowsTheFirstPageThatIsNecessary` |  |
| EX-114 | The 17 account states and texts | pictures `account`, `account-expires-soon`, `account-renewing`, `account-payment-failed`, `account-unknown`; test `AccountTextTests.eachStateOfTheAccountHasItsWords` |  |
| EX-115 | "Paid with: …" | picture `account`; test `AccountTextTests.theFundingHasAName` |  |
| EX-116 | "Refresh" | pictures `account`, `account-loading`, `account-refresh-failed`; test `SourceTests.theRequestsOfThePagesHaveTheirPlace` | |
| EX-117 | When the account is read | picture `account-unknown`; test `AppModelTests.afterThePaymentPageTheAccountIsReadEachMinuteForTenMinutes` |  |
| EX-118 | "Manage Payments" | picture `account`; test `NavigatorTests.theAccountPagesHaveTheNumberOnlyInTheFragment` |  |
| EX-119 | After the payment | test `AppModelTests.afterThePaymentPageTheAccountIsReadEachMinuteForTenMinutes` |  |
| EX-120 | "WireGuard® Configurations", "Manage Configurations" | picture `account`; test `NavigatorTests.theAccountPagesHaveTheNumberOnlyInTheFragment` |  |
| EX-121 | Account number: show, hide, copy | picture `account`; test `AccountAccessTests.onePromptOpensTheNumberForOneVisit` |  |
| EX-122 | Touch ID or password | tests `AccountAccessTests.onePromptOpensTheNumberForOneVisit`, `AccountAccessTests.afterTheEndOfAVisitTheNumberIsGoneAndTheNextUseAsks`, `AccountAccessTests.onlyAMacWithoutAPasswordGetsTheNormalDialog`, `AccountAccessTests.withAnErrorBeforeThePromptNothingOpensAndNothingIsDeleted` | The prompt of macOS itself is an owner test |
| EX-123 | Clipboard | tests `AccountAccessTests.aCopyHasTheMarksAndGoesAfterAMinute`, `AccountAccessTests.theClearDoesNotTouchANewCopyOfTheUser`, `AccountAccessTests.theNumberLeavesTheClipboardWithTheApp` |  |
| EX-124 | "Log out" | picture `dialog-log-out`; test `TextsTests.theQuestionsOfThePagesHaveTheirWords` | |
| EX-125 | What a log out resets | picture `dialog-log-out`; daemon test `a_log_out_keeps_only_strict_and_lan_and_the_hosting_rules` |  |
| EX-126 | "Delete Account" | picture `dialog-delete-account`; test `AccountAccessTests.aDeleteAsksAlsoInAVisitAndEndsIt` |  |
| EX-128 | Settings apply at once | pictures `settings`, `settings-changed`; test `ProtocolTests.eachRequestOfTheAppIsTheOneOfTheFixture` |  |
| EX-129 | "Launch Obscura VPN at login" | picture `settings`; test `ServiceTextTests.theLoginItemShowsWhatMacOSHas` | |
| EX-130 | "Automatically connect at launch" | picture `settings`; test `AppDelegateTests.theConnectAtLaunchNeedsTheSettingAndAVPNThatIsOff` |  |
| EX-131 | "Use Obscura DNS" | picture `settings` |  |
| EX-132 | Six block lists | picture `settings` |  |
| EX-133 | Note when the lists do not apply | picture `settings` |  |
| EX-134 | Help link of DNS | picture `settings`; test `NavigatorTests.whileConnectingEachWebPageAsksToDisconnectFirst` |  |
| EX-135 | "Use installed custom system DNS profile" | picture `settings` |  |
| EX-136 | Custom DNS servers | picture `settings-changed`; tests `ChecksTests.onlyAPublicAddressCanAnswer`, `ChecksTests.eachDNSProblemHasItsText` |  |
| EX-137 | Warning when a DNS profile overrides the choice | picture `settings` |  |
| EX-138 | Protocol choice; "Use TCP/TLS tunnel" | picture `settings` |  |
| EX-139 | Speed mode | picture `settings-changed` |  |
| EX-141 | No silent change of the protocol | picture `settings`; test `NoticeTests.eachButtonHasItsLabel` |  |
| EX-142 | Tunnel MTU of Speed mode | picture `settings-changed` |  |
| EX-143 | "Enable packet padding" | picture `settings` |  |
| EX-144 | "Small MTU compatibility" | picture `settings` |  |
| EX-147 | "On demand kill switch" | picture `settings` |  |
| EX-148 | "[Unstable] Enable Strict Leak Prevention" | pictures `settings`, `settings-results`, `11-cannot-connect`; tests `NoticeTests.eachCodeHasItsTextAndItsButtons`, `HonestyTests.withABrokenLockNothingSaysThatStrictModeHoldsOrThatTheLocalNetworkIsBlocked` | |
| EX-149 | Local network switch | picture `settings`; test `WordingTests.onlyALockThatWorksBlocksTheLocalNetwork` |  |
| EX-150 | "Rotate WireGuard® key" | pictures `settings`, `settings-results` | |
| EX-151 | Automatic new key | pictures `settings`, `settings-changed` |  |
| EX-152 | Relay SNI host | picture `settings-changed`; test `ChecksTests.aHostNameFollowsRFC1123` |  |
| EX-156 | "Hide details in the notification" | tests `AppDelegateTests.anErrorOfTheConnectAtLaunchGivesANotification`, `AppDelegateTests.anotherVPNGivesOneNotificationOnlyIfItComesWhileTheAppRuns` | |
| EX-160 | "Keep detailed logs" | picture `help`; tests `ProtocolTests.eachRequestOfTheAppIsTheOneOfTheFixture`, `DiagnosticsTests.theFileHasTheTwoVersionsAndTheLog` | |
| EX-161 | All traffic in the tunnel | picture `17-protected`; test `WordingTests.eachMomentHasTheWordsOfTheFirstRowThatIsTrue` |  |
| EX-162 | Local network works by default | picture `settings`; test `WordingTests.onlyALockThatWorksBlocksTheLocalNetwork` |  |
| EX-163 | Internet traffic waits during a connect | tests `HonestyTests.trafficWaitsOnlyIfSomethingHoldsIt`, `WordingTests.eachMomentHasTheWordsOfTheFirstRowThatIsTrue` |  |
| EX-164 | Leak lock in default mode | picture `popover-lock`; test `WordingTests.eachResultOfTheLockHasItsWords` |  |
| EX-165 | The lock does not work | pictures `20-lock-broken`, `15-connecting-no-lock`; test `NoticeTests.theNoticeOfABrokenLockSaysAllThatIsOpen` |  |
| EX-166 | Connections from before the connect | pictures `popover-lock`, `notice-old-flows`; test `NoticeTests.theFirstNoticeThatIsTrueWins` |  |
| EX-167 | Routes, device or DNS cannot be set | picture `20-dns-failed`; tests `NoticeTests.eachCodeHasItsTextAndItsButtons`, `HonestyTests.ifTheNetworkCanReadTheNamesNothingSaysThatTheTunnelIsGood` |  |
| EX-168 | Fault in the service | picture `03-service-fault`; test `ServiceTextTests.theLineAboutTheInternetComesFromTheLock` |  |
| EX-169 | The app ends without "Quit and Disconnect" | test `AppDelegateTests.aNormalEndSendsNoDisconnect` | |
| EX-170 | Restart of the Mac | picture `settings` |  |
| EX-171 | The daemon ends in the same boot | pictures `01-loading-vpn-was-on`, `14-reconnecting`; test `AppModelTests.aLostSessionTakesTheStateTheListsAndThePendingCommandAtOnce` |  |
| EX-172 | Log out of macOS, or change of the user | pictures `account-not-mine`, `open-at-login-vpn-on`; test `GatePageTests.whileTheVPNIsWantedEachPageHasDisconnect` | |
| EX-173 | Sleep and wake | picture `14-reconnecting` |  |
| EX-174 | Another network | pictures `17-protected`, `14-reconnecting` | The move itself is in the core |
| EX-175 | A short loss of the network | picture `12-offline-vpn-on`; test `AppModelTests.theTimeWithoutANetworkIsNoTimeOfConnecting` |  |
| EX-176 | Networks with a sign-in page | pictures `15-connecting-no-answer`, `15-connecting-no-relay`, `notice-sign-in-now`; test `NoticeTests.theNextStepOfASignInComesOnlyWhenTheVPNIsOff` |  |
| EX-177 | Another VPN app | pictures `16-other-vpn`, `location-other-vpn`; test `HonestyTests.withAnotherVPNNothingSaysThatOmbraHasTheTraffic` | |
| EX-178 | WireGuard or Tailscale devices that are not the main VPN | picture `settings` | README, "Network behaviour" |
| EX-179 | Virtual machines, containers, Internet Sharing | README | README, "Known limitations". No control |
| EX-180 | API requests go outside the tunnel | picture `about` |  |
| EX-181 | Name of the client at the API | source | No control. `daemon/src/engine.rs` |
| EX-182 | Packets with a wrong source address | daemon test `only_a_packet_with_the_tunnel_address_as_the_source_is_kept` | No control |
| EX-183 | Protection of the network process | picture `03-service-fault`; daemon test `a_fault_of_the_group_the_config_or_the_sandbox_and_three_short_runs_give_recovery_mode` | |
| EX-184 | "Automatic connect failed" | test `AppDelegateTests.anErrorOfTheConnectAtLaunchGivesANotification` | |
| EX-185 | "Obscura VPN tunnel stopped" | test `AppDelegateTests.anotherVPNGivesOneNotificationOnlyIfItComesWhileTheAppRuns` | |
| EX-186 | "Error Creating Debug Bundle" | test `DiagnosticsTests.aFileThatCannotBeSavedHasAText` | |
| EX-187 | Permission for notifications | **no proof** | Only an installed app can ask macOS. T27 step 2: the question comes at the first notification, not at the first start |
| EX-188 | No notification for connected, disconnected, reconnecting, expiry | tests `AppDelegateTests.anErrorOfTheConnectAtLaunchGivesANotification`, `AppDelegateTests.anotherVPNGivesOneNotificationOnlyIfItComesWhileTheAppRuns`, `AppDelegateTests.anExpiredAccountOpensAccountOneTimeForEachConnect` | The recorder of these tests has no other notification |
| EX-190 | "Having trouble?" | picture `help` |  |
| EX-192 | "Create Debug Bundle" | picture `help`; test `DiagnosticsTests.theFileHasTheTwoVersionsAndTheLog` | |
| EX-194 | About | picture `about` |  |
| EX-195 | "Who sees what" | picture `about` |  |
| EX-196 | "Open Source Licenses" | picture `licences` |  |
| EX-197 | Speed test tips | picture `help` |  |
| EX-198 | Donate, X, Nostr of the Ombra developer | picture `about` |  |
| EX-199 | Donation card | picture `notice-donation`; tests `AppModelTests.theDonationComesWithAnOpenWindowAndMovesItsDate`, `NavigatorTests.dismissAndTheTwoDonationFixes` |  |
| EX-202 | Language | this file | The text comparison below |
| EX-203 | Hosting providers | pictures `settings-hosting`, `settings-hosting-no-server`, `17-protected-hosting`, `location-hosting`, `dialog-hosting`, `11-cannot-connect-hosting`; tests `HostingTests.theSmallestChangeOfThePlacesGivesTheRoute`, `HostingTests.thePageHasTheCompaniesOfEachHop`, `HostingTests.aQuestionNamesTheSidesThatChangeAndTheNewPlace`, `HostingTests.aRowShowsTheCompanyWhenItIsKnown`, `HostingTests.theFixOfNoAllowedServerGoesToAnAllowedPlaceOrToTheRules` | |

## 2. The texts of UI part 11 against the code

**Result: 576 rows, no text differs.**

- 532 rows are equal to a string of `Sources/OmbraKit`, letter by letter. A script joined the lines of the Swift strings and compared them. Placeholders count as equal.
- The code puts the other 44 together from parts: place names, dates, numbers with their form for 1, the store, the funding, the `brew` command, and the rows that hold a list ("Light, Dark, System"). They differ only in the form of the placeholder or of the plural.
- Each text of `Texts.swift` is in use, and no view has a text of its own (`SourceTests.noViewHasATextOfItsOwn`).

One visible text is not in part 11: the alert "Ombra cannot start" of `BundleCheck.swift`. DESIGN §8.2 has it.
