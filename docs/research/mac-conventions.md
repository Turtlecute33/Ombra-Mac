# Ombra Mac: Mac app conventions (MC)

1. The owner builds Mac apps with SwiftPM and Command Line Tools (CLT) only, signs with a stable self-signed identity, and ships a DMG plus a Homebrew cask.
2. The flow works on this Mac. One point changed: SDK 27.3 needs a small alias for `@State`.
3. No owner Mac app has a privileged helper, a LaunchDaemon, a `.pkg` or a `postflight`. Ombra Mac is the first.
4. `SMAppService.daemon` is not available (it needs notarization). Use a classic LaunchDaemon in `/Library`, installed with administrator rights.
5. The same identity can sign the daemon. The daemon can then check the app by identifier plus certificate hash.

Paths: **MG** = `~/Documents/Github/Mega/MegaGlass/macos`, **NX** = `~/Documents/Github/NotallyXYZ/mac`, **TF** = `~/Documents/Github/TextFix`, **SDK** = `/Library/Developer/CommandLineTools/SDKs/MacOSX27.3.sdk`.
Probes ran on 2026-12-23 in a scratch folder under `/private/tmp`. The folder is deleted.

## Findings

### MC-1 The Mac rules file is `MG/CLAUDE.md`
**Evidence**
- `MG/CLAUDE.md:7-12`: native, minimal, fast, "No telemetry, no analytics, no crash reporter, no update check."
- `:19-22`: "a signed `.app` in a DMG, plus a Homebrew cask". "**Ask before** you tag, push, run `gh release` or update the tap."
- `:32-42`: SwiftPM only, `swift-tools-version: 6.2`, Swift 6, `.defaultIsolation(MainActor.self)` plus two upcoming features.
- `:44-45`: logic in a testable core target. `:96-101`: zero third-party Swift dependencies by default, never Sparkle.
- `TF/CLAUDE.md` is the same file (`diff -q` finds no difference).

**Implication** Copy it to `Ombra-Mac/CLAUDE.md` with an `AGENTS.md` symlink. Add project overrides: macOS 27 only, arm64 only, root daemon in Rust, `.pkg` install (MC-12), where the sandbox does not apply (MC-18).

### MC-2 Build flow without Xcode
**Evidence** `MG/scripts/build-app.sh` (owner reference; it first builds the native dependencies):
1. `set -euo pipefail`; go to the repo root.
2. Set `SDKROOT` to `MacOSX26.5.sdk` if it exists and Xcode is absent (`:15-17`). See MC-4.
3. `BIN=$(swift build -c release --show-bin-path)/MegaGlass`; `swift build -c release` (`:19-22`).
4. Make the icon if absent: `swift scripts/make-icon.swift Resources/AppIcon.icns` (CoreGraphics, then `iconutil -c icns`).
5. Bundle in `build/app.noindex/<App>.app`: `Contents/MacOS/<exe>`, `Contents/Info.plist`, `Contents/Resources/{AppIcon.icns,LICENSE.txt,ThirdPartyNotices.txt}` (`:30-37`).
6. `strip -x` on the executable (`:38`).
7. Sign (`:41-69`): `codesign --force --options runtime --timestamp=none --sign <name> --keychain <kc> <app>`, then `codesign --verify --strict`. Without identity: `--sign -`.
8. Print the size (`:83`). Run `lsregister -u` on the build copy (`:85-88`). `--install` does `ditto` to `/Applications`, then `lsregister -f` (`:91-99`).

- `NX/build-app.sh` adds `PkgInfo` (`:38`), `--triple arm64-apple-macosx26.0` (`:27`) and `--entitlements` (`:60-61`). `MG/CLAUDE.md:46-48` also asks for `PkgInfo`; MG's script does not write it.
- Hardened runtime is the `codesign --options runtime` flag, not an Info.plist key. Built apps show `flags=0x10000(runtime)`.
- Info.plist keys in `MG/Resources/Info.plist`: `CFBundle{DevelopmentRegion,DisplayName,Executable,IconFile,Identifier,InfoDictionaryVersion,Name,PackageType,ShortVersionString,Version}`, `LSApplicationCategoryType`, `LSMinimumSystemVersion`, `NSHighResolutionCapable`, `NSHumanReadableCopyright`, `NSPrincipalClass`, `NSSupportsAutomaticTermination`.
- `LSUIElement` is only in `TF/src/TextFixMac/Resources/Info.plist:30-31`.
- Release: `-c release`, `strip -x`, `-Osize` for menu bar agents (`MG/CLAUDE.md:105-106`; `TF/src/TextFixMac/Package.swift:16-20`).
- On this Mac: `lsregister` exists at the path in the script; `make-icon.swift` runs; `hdiutil create -fs APFS -format ULFO` and `hdiutil verify` succeed.

**Implication** Use the same flow. Info.plist: the keys above plus `LSUIElement`=true, `LSMinimumSystemVersion`=27.0, `NSSupportsSuddenTermination`=false. No URL schemes, no usage strings.

### MC-3 CLT only: SwiftUI builds, but SwiftUI macros do not
**Evidence**
- `swift --version`: 6.4.4. `xcode-select -p`: CommandLineTools. SDKs: `27.3` (default) and `26.5`.
- CLT macro plugins: only `libObservationMacros`, `libSwiftMacros`, `testing/libTestingMacros`.
- Probe on SDK 27.3, `.macOS("27.0")`: `MenuBarExtra`, `Settings`, `@Observable`, `@Bindable`, `glassEffect`, `GlassEffectContainer`, `SMAppService`, `Synchronization.Mutex` build.
- The same probe with `@State` fails: `plugin for module 'SwiftUIMacros' not found`. `@Entry` fails the same way.
- The SDK 27.3 SwiftUI interfaces also declare the `Animatable*` macros in `SwiftUIMacros`.
- A menu bar probe binary is 134 KB, 90 KB after `strip -x`.

**Implication** No `@State` (as written), `@Entry`, `@Animatable`, `#Preview`. `@Observable` and Swift Testing are fine.

### MC-4 A type alias gives view state on SDK 27.3. Do not pin SDK 26.5
**Evidence**
- `typealias ViewState = SwiftUI.State` then `@ViewState private var on = false` builds on SDK 27.3 (probe).
- The struct stays public: `@frozen @propertyWrapper public struct State<Value>` (SDK 27.3 `SwiftUICore` swiftinterface:19794).
- `@SwiftUI::State` does not help. It still selects the macro.
- SDK 26.5 with `@State` and target `macos27.0` also builds. But the compiler gets `-target-sdk-version 26.5` (verbose build), so macOS 27 APIs are absent.
- `vtool -show-build` shows `sdk 27.0` for both builds. Do not use it to see which SDK you used.
- Apple macOS 27 release notes (SwiftUI): the new `@State` macro stops the re-evaluation of the initial value on each view re-instantiation. The old wrapper evaluates it each time.

**Implication** Do not copy the `SDKROOT=…26.5` lines. Use SDK 27.3 and the alias in one file. Keep initial values cheap; keep the model in the app delegate.
**VERIFY** Run the signed app on this Mac and check that `@ViewState` updates the view. A build does not prove runtime behaviour.

### MC-5 Swift Testing runs with CLT and needs no flags now
**Evidence**
- `swift test` passed 2 tests (one with `arguments:`) on SDK 27.3 and on 26.5 with no extra flags.
- `-plugin-path …/plugins/testing` (`NX/test.sh:7`) and `-load-plugin-library` (`MG/scripts/test.sh:10-16`) also pass. They are not necessary on 6.4.4.
- `MG/scripts/test.sh` also sets `CLANG_MODULE_CACHE_PATH` under `TMPDIR` and states "Never reads the saved MEGA session".
- `swift test` also builds the executable target. So a raw `@State` on SDK 27.3 also breaks the tests (inference).
- `ld: warning: search path '…/CommandLineTools/Developer/…' not found` appears. It is harmless.

**Implication** `scripts/test.sh`: `swift test` plus `cargo test --locked --offline` for each Rust crate. Tests use mocks, no network, no root, no real account (`MG/CLAUDE.md:154-157`).

### MC-6 Conventions for the Rust part come from Ombra Android
**Evidence**
- `~/Documents/Github/android/Ombra/scripts/build-rust.zsh`: `--frozen` (`:116`), `RUSTUP_AUTO_INSTALL=0`, `--remap-path-prefix` (`:95-104`), fail if `$HOME` is in the binary (`:138`), strip, print size and SHA-256.
- `rust/obscura-core/Cargo.toml`: release `lto = true`, `codegen-units = 1`, `panic = "abort"`; `[patch.crates-io] quinn-proto = { path = "../quinn-proto" }`.
- Cargo reads `[patch]` and profiles only from the root manifest of the workspace ([overrides](https://doc.rust-lang.org/cargo/reference/overriding-dependencies.html), [profiles](https://doc.rust-lang.org/cargo/reference/profiles.html)). A daemon crate that depends on the core **loses the quinn-proto patch** unless it repeats it.
- `rust-toolchain.toml` pins 1.89.0 (installed). `rustc +1.89.0 --print target-cpus` ends at `apple-m4`. 1.99.1 and stable know `apple-m5`.
- Swift probe: the build path is in the binary before `strip -x` and absent after it. Installed MG, NX, TF binaries contain no `$HOME`.
- Scripts to reuse: `audit-rust.zsh` (cargo-deny plus a second check for the patched crate) and `rust-notices.zsh`. Change the target to `aarch64-apple-darwin`.

**Implication** `scripts/build-rust.zsh` for Mac: same controls, `aarch64-apple-darwin` only, and the `$HOME` check on **both** binaries. Repeat `[patch]`, `[profile.release]` in the daemon manifest. To use `-C target-cpu=apple-m5`, raise the pin.
**VERIFY** `cargo tree -i quinn-proto` in the daemon crate shows the local path, not crates.io.

### MC-7 Signing identity scheme
**Evidence** `MG/scripts/make-signing-identity.zsh` (run once):
- Creates `~/.config/megaglass/` (0700) and keychain `macos-signing.keychain-db` in it. It refuses to overwrite.
- Random password from `openssl rand -base64 30`. RSA 3072, 20 years, `CN=MegaGlass`, `CA:false`, EKU `codeSigning` (`:19-24`).
- Imports with `-T /usr/bin/codesign`, sets the partition list, auto-lock 300 s and on sleep (`:33-40`).
- The password goes to the login Keychain item `megaglass-macos-signing` with `-T ""` (no trusted app) (`:37`). All `security` commands go to `security -i` on stdin, never as arguments.
- The build finds the keychain by fixed path, reads the password with `security find-generic-password` (macOS asks; click Allow, not Always Allow), unlocks, signs with `--keychain`, and locks on exit (`build-app.sh:50-60`).
- Keychain absent: ad-hoc signature. With `SIGNED=1` the build stops with an error (`:61-64`). `release.zsh:13` sets `SIGNED=1`.
- `TF/make-signing-identity.zsh` adds two good steps: delete `key.pem` at once (`:45`), restore the keychain search list (`:49,59`). Do not copy `NX/tools/make-signing-identity.zsh`: it passes the password in arguments and sets no lock timeout.
- This Mac: `security find-identity -p codesigning` shows 0 identities in the search list. Owner apps in `/Applications` carry their own self-signed names. I did not read `~/.config`.

**Implication** New identity `Ombra` in `~/.config/ombra-mac/`. Back it up. A new identity breaks the daemon pin (MC-8). An agent cannot sign without a human click, so agents build ad-hoc and the owner builds releases.

### MC-8 The same identity can sign the daemon, and it gives a stable requirement
**Evidence**
- `codesign -d -r-` on the installed MG app: `identifier "app.megaglass.MegaGlass" and certificate leaf = H"<40 hex>"`. NX has the same form. `TeamIdentifier=not set`.
- `codesign --verify -R='<that requirement>'` passes. A wrong leaf hash fails. `anchor trusted` fails, and `spctl --assess` says `rejected`. So the pin works without trust in the certificate.
- Ad-hoc probe: the requirement is `cdhash H"…"` and changes with each build.
- Ad-hoc probe of a nested helper: sign `Contents/Helpers/<bin>` first with `--identifier <id>`, then the bundle. `codesign --verify --deep --strict` passes, and fails after one appended byte.
- A certificate is not tied to one identifier. So a second executable gets `identifier "<daemon id>" and certificate leaf = H"<same hash>"`.
- Peer identity APIs exist in SDK 27.3: `LOCAL_PEERTOKEN` (`usr/include/sys/un.h:93`), `kSecGuestAttributeAudit` (`SecCode.h`), `xpc_connection_set_peer_code_signing_requirement` (`xpc/connection.h`).

**Implication** Daemon: on each connection, take the audit token (not the PID) and check `identifier "app.ombra.mac" and certificate leaf = H"…"`. Bake the hash in at build time. No `get-task-allow`, no `disable-library-validation`. Anyone who holds the signing key passes the check.
**VERIFY** With the real identity: sign a daemon with `--identifier app.ombra.mac.daemon`, run `codesign -d -r-`, and test one accepted and one rejected (ad-hoc) client.

### MC-9 Root code must not run from the app bundle
**Evidence**
- `/Applications` is `root:admin`, mode 0775. The installed MG app bundle and its `Contents/MacOS` are owned by the logged-in user.
- `/Library/LaunchDaemons` and `/Library/PrivilegedHelperTools` are `root:wheel` 0755.

**Implication** A LaunchDaemon that runs `…/Ombra.app/Contents/…` lets any process of the user replace a root binary. Install the daemon to `/Library/PrivilegedHelperTools/app.ombra.mac.daemon` and the plist to `/Library/LaunchDaemons/`, both `root:wheel`. If a script copies the daemon, copy to a root-owned staging folder first, then verify the copy with `codesign --verify -R=…`, then move it.

### MC-10 `SMAppService.daemon` is out. Use a classic LaunchDaemon
**Evidence** SDK `ServiceManagement.framework/Headers/SMAppService.h:54-58`:
> "Apps that contain LaunchDaemons must be notarized. Legacy LaunchDaemons installed in /Library/LaunchDaemons will continue to be bootstrapped without explicit approval in System Settings since writing to /Library is protected with filesystem permissions."

Notarization needs a paid Developer account (`MG/CLAUDE.md:119-123`: "Notarization is only an optional path").

**Implication** The installer writes the plist and runs `launchctl bootstrap system …`. The daemon holds the kill switch, so it must start at boot (`RunAtLoad`, `KeepAlive`). `SMAppService.mainApp` stays valid for the login item of the menu bar app (MC-17).

### MC-11 macOS 27 refuses a quarantined launchd plist
**Evidence**
- [macOS 27 release notes](https://developer.apple.com/documentation/macos-release-notes/macos-27-release-notes), Launch Daemons and Agents: "`launchd` no longer supports loading `launchd` property list files with the quarantine extended attribute. (166415497)".
- A third-party report on a beta: after removal from the plist only, the daemon started ([BlockBlock #106](https://github.com/objective-see/BlockBlock/issues/106)).
- The installed owner apps have `com.apple.quarantine`. A plain copy from the bundle or DMG can carry it.

**Implication** The installer must create the plist without the attribute (write it, or `cp -X`, or `xattr -c`) and then check with `xattr`. Clear it on the daemon binary too.
**VERIFY** Install from a downloaded DMG; `xattr -l` on both files; `launchctl print system/<label>`; reboot.

### MC-12 No precedent for a privileged install. A `.pkg` is the smallest safe path
**Evidence**
- The three casks in the owner tap (`megaglass`, `notallyxyz`, `textfix`) have `app`, `zap`, and one `uninstall quit`. **None has `pkg`, `installer`, `preflight` or `postflight`.**
- A search of Swift, shell, C and plist files in `~/Documents/Github` finds no `LaunchDaemon`, `SMJobBless`, `SMAppService.daemon`, `PrivilegedHelperTools` or Network Extension. `TF/…/LoginItem.swift:7` states "no launch agent plist and no elevation anywhere".
- `pkgbuild` works with CLT: an unsigned package with a `postinstall` built, and `lsbom` shows `root:wheel` for the payload. `pkgbuild --analyze` lists no `BundleIsRelocatable` key.
- Cask syntax has `pkg` plus `uninstall launchctl:/pkgutil:/quit:` (Homebrew `docs/Cask-Cookbook.md`).

| Option | For | Against |
|---|---|---|
| A. `.pkg` in the DMG, cask `pkg` + `uninstall` | one password; `brew upgrade` updates app and daemon together; app can be `root:wheel` | deviation from "DMG + `app`"; unsigned package |
| B. App runs an admin script at first start | keeps the cask `app` stanza | root script comes from a user-writable bundle; app and daemon versions can differ |
| C. User runs `sudo` script | smallest code | breaks `MG/CLAUDE.md:19-20` |

**Implication** Recommend A. Keep `preinstall`/`postinstall` short (`bootout`, `bootstrap`). The kill switch must stay closed during an upgrade.
**VERIFY** (a) Install from a local tap: does `installer` accept the unsigned package, and do installed files have no quarantine? (b) Does a double-clicked package from a downloaded DMG get "Open Anyway" on macOS 27? (c) Set `BundleIsRelocatable` false with `--component-plist`, so that Installer cannot move the app to a build copy.

### MC-13 Release flow
**Evidence** `MG/scripts/release.zsh`:
- `./scripts/release.zsh <version>`; clean tree (`:9`); version equals `CFBundleShortVersionString` in the committed `Info.plist` (`:10-11`); `SIGNED=1` build (`:13`).
- Stage folder: app, `/Applications` link, licences. `hdiutil create -fs APFS -format ULFO`, `hdiutil verify` (`:18-27`).
- `shasum -a 256 … > SHA256SUMS` (`:28`); `git tag`, `git push`, `gh release create … --generate-notes` (`:31-38`); `update-tap.zsh` (`:39`). `--latest=false` is only for the multi-platform MG repo.
- `update-tap.zsh`: downloads the **published** asset and hashes it (`:13-14`), writes the whole cask from a template (`version`, `sha256`, `url`, `name`, `desc`, `homepage`, `livecheck`, `depends_on`, `app`, `zap`), commits `"<cask> <version>"`, pushes.
- `NotallyXYZ/release.zsh:24-31` also checks the version with a regular expression. `TF/update-tap.zsh:17` verifies a CI attestation.
- README: brew first, then DMG, then Done → System Settings → Privacy & Security → Open Anyway (`MG/README.md:63-66`).

**Implication** Same script. Tag `v<version>`, `strategy :github_latest`. Cask: `depends_on arch: :arm64`, `depends_on macos: :golden_gate` (Homebrew maps it to 27, comparator `>=`). `uninstall` removes the job, plist and helper; `zap` removes the daemon state folder, preferences and caches. Ask the owner before tag, push, release or tap.

### MC-14 The stable identity also keeps the update approval
**Evidence** Homebrew here: `cask/upgrade.rb:336-361` inherits the user's quarantine approval only when the new app matches the old designated requirement (`extend/os/mac/cask/quarantine.rb`). `MG/CLAUDE.md:117-118` states the same goal. This path is for `app` artifacts, not for `pkg`.
**Implication** Sign each release with the same identity.

### MC-15 UI patterns to copy (menu bar app)
| Pattern | Best example |
|---|---|
| `@main App`, `@NSApplicationDelegateAdaptor` | `MG/Sources/MegaGlass/App/MegaGlassApp.swift:3-8` |
| `MenuBarExtra` + `.menuBarExtraStyle(.window)`, dynamic label | `…/MegaGlassApp.swift:53-67` |
| Status symbol by state; panel 320 pt wide | `…/Features/MenuBar/MenuBarView.swift:3-16, 88-89` |
| Open a window from the menu: `openWindow` + `NSApp.activate()` | `…/MenuBarView.swift:69-74` |
| `.glassProminent` primary, `.glass` others, Quit button | `…/MenuBarView.swift:69-86` |
| Glass helper `glassPanel(cornerRadius:)` | `…/UI/Components.swift:197-202` |
| Fixed-width live numbers, `.monospacedDigit()` | `…/UI/Components.swift:168, 181-195` |
| `@Observable` model, `@ObservationIgnored`, `@Environment` + `@Bindable` | `…/App/AppModel.swift:39-40, 69-77`; `…/SettingsView.swift:25` |
| `Settings { TabView { Tab } }` + `Form.formStyle(.grouped)` | `…/Features/Settings/SettingsView.swift:5-18, 71` |
| One brand colour and `.tint` | `…/UI/Components.swift:5`; `…/UI/RootView.swift:28` |
| Solid fill below tinted glass (colour has meaning) | `NX/Sources/NotallyXYZ/Support/Theme.swift:49-57` |
| Ask before quit while work runs | `…/MegaGlassApp.swift:111-121` |

**Implication** `MenuBarExtra(.window)` is the whole UI, plus `Settings`. For the connected state, use a symbol change and text, not colour alone. Put a solid fill below a status tint, because glass loses its tint when inactive (`MG/CLAUDE.md:66-67`).

### MC-16 Accessibility: the examples are partial
**Evidence**
- Good: Reduce Motion (`MG/…/UI/RootView.swift:5,33`), labels and values on custom controls (`…/UI/Components.swift:80-82, 174-176`).
- A search of the three apps finds **no** `accessibilityReduceTransparency`. `MG/CLAUDE.md:76-78` requires it for custom glass and tint fills.

**Implication** Write it new: in `glassPanel`, use a solid fill when Reduce Transparency is on. Add `.help()`, `accessibilityLabel`, and keyboard shortcuts (`:26`).

### MC-17 Agent behaviour: no Dock icon, one instance, login item
**Evidence**
- `TF/src/TextFixMac/Sources/TextFix/main.swift:4-25`: single instance check, `.accessory`, plus `LSUIElement` in the plist.
- `MG/…/MegaGlassApp.swift:139-179`: `flock` instance lock. `:106-109`: no quit after the last window.
- `TF/…/Core/LoginItem.swift:11-47`: `SMAppService.mainApp`, handles `.requiresApproval`, explains the `/Applications` failure. `MG/…/SettingsView.swift:22, 43-51` is the SwiftUI form.

**Implication** Copy `LoginItem`. A short instance check as in TF is sufficient. Quit of the app must not stop the tunnel or the kill switch: the daemon owns them.

### MC-18 Secrets, sandbox and storage rules need project overrides
**Evidence**
- `MG/CLAUDE.md:124-125`: secrets in Keychain generic passwords, `ThisDeviceOnly`. Helper: `MG/Sources/MegaGlass/Engine/AppPaths.swift:105` (`enum Keychain`, `SecItemUpdate` then `SecItemAdd`). TF deletes then adds, so a foreign item with an open ACL cannot receive the key (`TF/…/Keychain.swift:67-97`).
- `:26-33` of `AppPaths.swift`: private folders 0700.
- `MG/CLAUDE.md:116-117`: "App Sandbox by default… If the app cannot use the sandbox, write the reason in the README." NX is sandboxed (3 entitlements). MG is not (`MG/README.md:155`). TF has no entitlements.
- The Ombra core keeps `config.json` in a `config_dir` and can seal it with a 256-bit key from the host (`rust/UPSTREAM.md`, P13).
- `NX/…/Crypto/Seal.swift`: CryptoKit AES-GCM, HKDF, padding.

**Implication** The root daemon cannot rely on the user's login keychain (boot start, no user session). It keeps state in a root-only folder (0700, files 0600) and gives the core its keys. The Swift app stores no secret and does no crypto: it sends the account number once over IPC and wipes it. `Seal.swift` is not needed.
**VERIFY** (a) Can a sandboxed, ad-hoc signed app connect to a unix socket outside its container, or look up the daemon's Mach service? If only a temporary-exception entitlement allows it, decide and write the reason. (b) System keychain or 0600 file for the daemon key.

### MC-19 Precedents for architectures and foreign binaries
**Evidence**
- arm64 only: MG (`depends_on arch: :arm64`). Universal: NX (`NotallyXYZ/release.zsh:30`, `UNIVERSAL=1`), TF (`build-mac.sh:25`).
- Non-Swift code: MG builds pinned C/C++ libraries from source with patches and notices, and links them statically (`MG/Package.swift`, `MG/CLAUDE.md:98-100`). **No owner Mac app bundles a second executable.** Ombra Android bundles a Rust `.so`.
- macOS 27 runs only on Apple silicon (third-party pages, for example [this overview](https://www.starryhope.com/linux/intel-mac-after-tahoe-26-where-next/); no Apple page checked).

**Implication** arm64 only. No `lipo`. The daemon does not need to be inside the `.app`: the package can install it directly (MC-9, MC-12).

### MC-20 "Will it be worse than the standard app?" Packaging evidence
**Evidence** `/Applications/Obscura VPN.app` 1.189: universal, 49 MB, macOS 13+, Developer ID, notarized and stapled, a packet-tunnel system extension with NetworkExtension and system-extension entitlements. Ombra Mac can have none of the Apple-granted items.

**Implication** Honest answer, from this research only:
- **Worse for install and trust:** a Gatekeeper warning or manual approval, an administrator password, no Apple malware scan, a self-made root daemon, updates only with `brew upgrade`.
- **More risk:** routes, DNS, kill switch, sleep/wake and network changes are new code. The official app gets part of that from Network Extension. (Likely, not measured.)
- **Not necessarily worse:** the tunnel core is the same code base (a patched copy of upstream commit `85ef7e2`; the official 1.189 can be newer). Speed and stability are **unverified** until an A/B test on this Mac.
- **Better on the owner's goals:** smaller, fewer features, no update check.

### MC-21 Licences permit reuse
**Evidence** Upstream `obscuravpn-client/LICENSE` and `Ombra/rust/LICENSE`: GPL-3.0, "Copyright (C) 2026 Sovereign Engineering Inc." Ombra and the Mullvad app: GPL-3.0. `MG/CLAUDE.md:169`: GPL-3.0.
**Implication** Licence Ombra Mac GPL-3.0. Keep the notices. Record each copied file and its source in `rust/UPSTREAM.md`. Add "not affiliated" to the README.

### MC-22 Proposed repo skeleton
```
Ombra-Mac/
  CLAUDE.md  AGENTS.md -> CLAUDE.md  README.md  LICENSE  .gitignore
  Package.swift              # tools 6.2, .macOS("27.0"), no dependencies
  Sources/OmbraCore/         # IPC codec, state model; no UI
  Sources/OmbraMac/{App,Features,UI}/   # MenuBarExtra, Settings, ViewState alias
  Tests/OmbraCoreTests/
  rust/obscura-core/         # from Ombra, with its patch log
  rust/quinn-proto/          # patched copy
  rust/ombrad/               # daemon: utun, routes, DNS, pf, IPC, peer check;
                             # repeats [patch] and [profile.release]
  rust/UPSTREAM.md
  Resources/   Info.plist  AppIcon.icns  app.ombra.mac.daemon.plist  ThirdPartyNotices.txt
  installer/   preinstall  postinstall  uninstall.zsh  components.plist
  scripts/     build-rust.zsh  build-app.sh  build-pkg.zsh  test.sh  make-icon.swift
               make-signing-identity.zsh  release.zsh  update-tap.zsh
               audit-rust.zsh  rust-notices.zsh
  docs/        DESIGN.md  research/  review/  LIVE-TESTS.md  banner.png
```
`.gitignore`: `.build/ .swiftpm/ build/ target/ *.xcodeproj .DS_Store *.p12 *.pem *.key *.keychain-db .env*` (from `MG/.gitignore` and `TF/.gitignore`).
**Implication** `build-app.sh` calls `build-rust.zsh`, so one command builds all. `docs/` follows the owner's research → DESIGN → review pattern.

## Open questions
1. Owner: is a `.pkg` inside the DMG (cask `pkg`) accepted instead of drag-to-Applications (MC-12)?
2. Share the Rust core with Ombra Android (submodule or path), or keep a second copy? A copy drifts.
3. Can the menu bar app use the App Sandbox with the chosen IPC (MC-18)?
4. Is the GitHub repo public? The cask needs public release assets.
5. Raise the Rust pin above 1.89.0 for `apple-m5` (MC-6)? Measure the gain first.
6. Another VPN product can have its own LaunchDaemon and `utun` on the same Mac. Which coexistence behaviour is wanted with the kill switch?

## Recommendations
1. Build on SDK 27.3 with the `ViewState` alias. arm64, macOS 27.0, `-Osize` for the app, zero Swift dependencies.
2. Classic LaunchDaemon in root-owned paths, installed by a `.pkg` through the cask; plist without quarantine.
3. One self-signed identity for app, daemon and releases. Refuse an ad-hoc install build (`SIGNED=1`).
4. Daemon checks each client by audit token against identifier + certificate hash.
5. Keep all secrets and state in the daemon. The app is a thin, replaceable view.
6. Copy the Rust build controls of Ombra Android, and repeat `[patch]` in the daemon manifest.
7. Release flow as MG, plus `audit-rust.zsh` and notices. Ask before publishing.
8. First spike: package install, daemon start after reboot, peer check, sandbox test. These are the unproven points.
