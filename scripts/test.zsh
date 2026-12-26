#!/bin/zsh
# All checks that need no root (DESIGN §13.3, §14). One line for each check, then the count. A failed check also shows its output,
# and the exit status is then 1. Nothing here changes the network state of this Mac: pfctl only reads files (-n).
# It needs no network. The RustSec audit reads the list in the cargo home, and release.zsh gets the newest one before.
set -uo pipefail

root=${0:A:h:h}
core=$root/core/rust
deny=$core/obscura-core/deny.toml
passed=0
failed=0
skipped=0
note=
work=
skip=77 # The status of a check that cannot run on this Mac.

# Runs a command or a function of this file. $1 is the text of the line. The function can put a detail into `note`.
check() {
  local name=$1 code=0
  shift
  note=
  "$@" >"$work/log" 2>&1 || code=$?
  if (( code == 0 )); then
    passed=$((passed + 1))
    print -r -- "ok       $name${note:+ ($note)}"
  elif (( code == skip )); then
    skipped=$((skipped + 1))
    print -r -- "skipped  $name: $note"
  else
    failed=$((failed + 1))
    print -r -- "FAILED   $name (status $code)"
    tail -40 "$work/log" | sed 's/^/         /'
  fi
}

# Puts each file that git has or would add into `reply`, but not links and folders.
files() {
  local -a names=("${(0)$(git -C "$root" ls-files -coz --exclude-standard)}")
  reply=("$root"/${^names}(N.))
  (( $#reply > 0 ))
}

# True if a search with grep finds nothing. After an error of the search itself, grep ends with 2.
finds_nothing() {
  local code=0
  "$@" || code=$?
  (( code == 1 ))
}

# --- Swift ---

swift_tests() {
  swift test --package-path "$root" >"$work/swift" 2>&1
  local code=$?
  cat "$work/swift"
  note=$(sed -n 's/.*Test run with \([0-9]* tests\).* passed.*/\1/p' "$work/swift")
  (( code == 0 )) && [[ -n $note ]]
}

# This test does not run if a file is absent. So look for its own line.
info_plist_keys() {
  grep 'theListIsTheOneOfTheInfoPlist() passed' "$work/swift"
}

# --- Rust ---

in_daemon() {
  (cd "$root/daemon" && "$@")
}

# These three read the network of this Mac and need one that is not ours. With the VPN of an installed Ombra on, the primary
# service is ours (DESIGN §5.6), so they cannot run. The read of the store changes nothing.
live_tests=(
  control::tests::the_look_at_this_mac_is_not_ours
  tests::the_monitors_start_without_root_and_give_the_network_of_this_moment
  tests::the_real_core_runs_behind_the_loop_in_the_profile
)

ombra_is_on() {
  local service
  service=$(sed -n 's/.*const DNS_SERVICE: &str = "\([^"]*\)".*/\1/p' "$root"/daemon/src/sys/*.rs)
  [[ -n $service ]] || return 1
  print 'show State:/Network/Global/IPv4' | /usr/sbin/scutil | grep -q "PrimaryService : $service\$"
}

rust_tests() {
  local -a skips
  local code=0
  if ombra_is_on; then skips=(-- ${live_tests/#/--skip=}); fi
  in_daemon cargo test --offline --locked --no-fail-fast $skips >"$work/rust" 2>&1 || code=$?
  cat "$work/rust"
  note="$(sed -n 's/^test result: ok\. \([0-9]*\) passed.*/\1/p' "$work/rust" | paste -sd+ - | bc) tests"
  if (( $#skips )); then note+=", ${#live_tests} not run: the Ombra VPN of this Mac is on"; fi
  return $code
}

# It is in `cargo test`. This line shows that it really ran.
shim_test() {
  grep '^test ipc::tests::the_shim_keeps_its_contract \.\.\. ok$' "$work/rust"
}

# --- Package scripts and rules ---

package_scripts() {
  "$root/packaging/test/run.sh" >"$work/package" 2>&1
  local code=$?
  cat "$work/package"
  note=$(tail -1 "$work/package")
  (( code != 0 )) || [[ $note == *' 0 skipped' ]] || return $skip
  return $code
}
absolute_paths() {
  grep '^ok  *the_scripts_obey_the_rules_for_root$' "$work/package"
}

# A zsh script reads a file of the user first, so each process of the user could get root with it (DESIGN §13.3, PI-2).
no_zsh_for_root() {
  finds_nothing grep -rn zsh "$root/packaging"
}

# sudo starts only one of these programs, always with the full path of both. This takes each such call out of the lines on stdin.
# Then the word must not be there any more, except in the two lines of the ways out: so no form of a call can hide.
other_sudo_calls() {
  local program='(/usr/bin/install|/usr/bin/shasum|/usr/sbin/installer|/usr/sbin/pkgutil|/bin/launchctl|/bin/rm|/sbin/pfctl'
  program+='|/Library/PrivilegedHelperTools/app\.ombra\.mac\.daemon)'
  grep -vE "^[^:]*:[0-9]*:([[:space:]]*#|($ways_out[1]|$ways_out[2])\$)" |
    sed -E "s#/usr/bin/[s]udo (-- |-n )?$program( |\$)#CALL #g" | grep -w '[s]udo'
}
sudo_starts_no_shell() {
  local call word=su
  word+=do
  # DESIGN §5.13. As a command, each of the two lines is an error of zsh.
  local -a ways_out=("2. In Terminal: $word /Library/PrivilegedHelperTools/app.ombra.mac.daemon --cleanup"
    "   If this file is gone: $word pfctl -a com.apple/000.ombra -F all")
  # The check must see each of these.
  for call in "/usr/bin/$word /usr/bin/install -d /x; /usr/bin/$word /bin/zsh /tmp/a.zsh" $'\t'"$word /bin/zsh /tmp/a.zsh" \
    "env $word /bin/zsh /tmp/a.zsh" "time $word zsh" "$word launchctl bootout x" "$word ./x.sh" "/usr/bin/$word /usr/bin/installer" \
    "$ways_out[2]; x" "/usr/bin/$word -s /bin/rm x"; do
    print -r -- "x.zsh:1:$call" | other_sudo_calls || return 1
  done
  grep -nH '' "$root"/scripts/*(.) >"$work/lines" || return 1
  # Both lines are in install.zsh, so the words are the same.
  for call in $ways_out; do grep -qxF -e "$call" "$root/scripts/install.zsh" || return 1; done
  grep -q '/usr/bin/[s]udo' "$work/lines" && finds_nothing other_sudo_calls <"$work/lines"
}

# scripts/install.zsh with false programs, and with a folder of this test in the place of the one of root. `calls` gets each call of
# a false program. Only the copy, its hash and its delete really run, in the folder of the test.
install_script() {
  local mac=$work/mac programs=$work/mac/bin code hash name
  local -a removes
  # Else a call in another form would stay in the copy and start the real program.
  sudo_starts_no_shell || return 1
  mkdir -p "$programs" "$mac/root"
  sed -E -e "s#/usr/bin/([s]udo|pgrep|defaults) #$programs/\1 #g" -e "s#/bin/(launchctl|sleep) #$programs/\1 #g" \
    -e "s#/private/var/root#$mac/root#" -e "s#^daemon=/Library#daemon=$mac/Library#" "$root/scripts/install.zsh" >"$mac/install"
  if grep '/usr/bin/[s]udo' "$mac/install"; then return 1; fi
  for name in su''do pgrep defaults launchctl sleep; do
    print -r -- '#!/bin/sh
cd "${0%/bin/*}" || exit 1
echo "${0##*/} $*" >>calls
[ "$1" != -n ] || shift
[ -z "$FAULT" ] || case "${0##*/} $*" in *"$FAULT"*) exit 1 ;; esac
case "${0##*/} $*" in
  *"udo /usr/bin/install "* | *"udo /usr/bin/shasum "*) "$@" ;;
  *"udo /bin/rm -f $PWD/root/"*) "$@" ;;
  *" bootout "*) rm job ;;
  launchctl*) [ -e job ] ;;
  pgrep*) [ -e app ] ;;
esac' >"$programs/$name"
    chmod 755 "$programs/$name"
  done
  print package >"$mac/a package"
  hash=$(/usr/bin/shasum -a 256 "$mac/a package" | cut -d ' ' -f 1)
  # $1 is the expected status, $2 a call that fails, $3 the answer. The others are the arguments of the script.
  run() {
    local expected=$1 fault=$2 answer=$3
    shift 3
    code=0
    : >"$mac/calls"
    print -r -- "$answer" | FAULT=$fault /bin/zsh -f "$mac/install" "$@" >"$mac/out" 2>&1 || code=$?
    print -r -- "--- $expected '$fault' '$answer' $*: status $code"
    cat "$mac/out" "$mac/calls"
    # No copy of the package is left, and each error has the ways out.
    [[ $code == $expected && -z $(ls "$mac/root") ]] && { (( code != 1 )) || grep -q '^3\. Turn off Ombra in ' "$mac/out"; }
  }
  installs() { grep -q '/usr/sbin/installer -pkg ' "$mac/calls"; }

  run 0 '' '' "$mac/a package" "${hash:u}" && installs || return 1
  # Without the right hash, and after an error of each step before it, Installer does not start.
  run 1 '' '' "$mac/a package" "${hash/[0-9a-f]/g}" && ! installs || return 1
  run 1 '' '' "$mac/a package" "$(print other | /usr/bin/shasum -a 256 | cut -d ' ' -f 1)" && ! installs || return 1
  run 1 '' '' "$mac/no package" "$hash" && ! installs || return 1
  run 64 '' '' "$mac/a package" && [[ ! -s $mac/calls ]] || return 1
  for name in /usr/bin/install /usr/bin/shasum; do run 1 "$name " '' "$mac/a package" "$hash" && ! installs || return 1; done
  run 1 /usr/sbin/installer '' "$mac/a package" "$hash" || return 1

  # The app runs, or the clean-up fails: nothing is deleted.
  touch "$mac/app"
  run 1 '' y --uninstall && ! grep -q '/bin/rm' "$mac/calls" || return 1
  /bin/rm "$mac/app"
  mkdir -p "$mac/Library/PrivilegedHelperTools"
  touch "$mac/job" "$mac/Library/PrivilegedHelperTools/app.ombra.mac.daemon"
  run 1 --cleanup y --uninstall && ! grep -q '/bin/rm' "$mac/calls" || return 1
  # The order: the service, the lock, the files. The folder with the account number goes away only after a "y".
  touch "$mac/job"
  run 0 '' '' --uninstall && ! grep -qF 'Application Support' "$mac/calls" || return 1
  removes=("${(@f)$(grep -oE 'bootout|--cleanup|/bin/rm|--forget' "$mac/calls")}")
  [[ $removes == 'bootout --cleanup /bin/rm --forget' ]] || return 1
  run 0 '' y --uninstall && grep -qF 'Support/Ombra.damaged' "$mac/calls" && grep -q '^defaults delete' "$mac/calls" || return 1
  # The daemon is gone, so its rules go away without it.
  /bin/rm -r "$mac/Library"
  run 0 '' '' --uninstall && grep -q '/sbin/pfctl -a com.apple/000.ombra -F all$' "$mac/calls"
}

# The template of the Homebrew cask.
cask() {
  /usr/bin/ruby -c "$root/packaging/ombra.rb.in"
}

pf_rules() {
  local file count=0
  for file in "$root"/fixtures/pf/*; do
    /sbin/pfctl -o none -nf "$file" || return 1
    count=$((count + 1))
  done
  note="$count files"
}

plists() {
  local -a reply
  files || return 1
  reply=(${(M)reply:#*.(plist|entitlements)})
  note="$#reply files"
  plutil -lint -- $reply
}

# --- Searches ---

# Another program could then take packets of the relay socket (DESIGN §9.2).
no_shared_port() {
  finds_nothing grep -rniE 'reuse_?port' "$root"/daemon/{src,csrc,build.rs} $core
}

# The name comes from the user who runs this script. It is not in the repo, also not here.
no_personal_data() {
  local name=${HOME:t}
  local -a reply
  files && finds_nothing grep -HnaiF -e "$HOME" -- $reply || return 1
  if grep -qixF -e "$name" /usr/share/dict/words; then
    note="only the path of the home folder: its name is a normal word"
  else
    finds_nothing grep -HnaiwF -e "$name" -- $reply
  fi
}

# The research cites such lines of other projects.
no_open_work() {
  local -a reply
  files && finds_nothing grep -HnaE '[T]ODO|[F]IXME' -- ${reply:#$root/docs/research/*}
}

# --- The core and the crates ---

# Name and version of each crate of a lock file.
crates() {
  awk '/^name = / { name = $3 } /^version = / { print name, $3 }' "$1" | LC_ALL=C sort -u
}

# Each crate of the daemon is in the lock file of the core with the same version, because that file has the security updates (UD-10).
same_crates() {
  crates "$root/daemon/Cargo.lock" | grep -v '^"ombrad" ' >"$work/ours" && crates "$core/obscura-core/Cargo.lock" >"$work/theirs" &&
    [[ -s $work/ours && -s $work/theirs ]] && LC_ALL=C comm -23 "$work/ours" "$work/theirs" >"$work/other" || return 1
  cat "$work/other"
  note="$(wc -l <"$work/ours" | tr -d ' ') crates"
  [[ ! -s $work/other ]]
}

# The tunnel tests of the core (QUIC, UDP and TCP/TLS over loopback) in the profile of the daemon (DESIGN §13.3, BP-9). Two lines more
# are only here: one starts the test program, one is for its test relay.
core_tunnels() {
  local program target=${CARGO_TARGET_DIR:-$root/daemon/target}/core
  # In daemon/, for the pinned compiler. The target folder is outside the submodule.
  # The features of the core in daemon/Cargo.toml: another build would test another socket.
  in_daemon cargo test --manifest-path "$core/obscura-core/Cargo.toml" --target-dir "$target" --lib --no-run --offline --locked \
    --features relay-pq,connected-udp --message-format=json-render-diagnostics >"$work/build" || return 1
  program=$(sed -n 's/.*"executable":"\([^"]*\)".*/\1/p' "$work/build")
  [[ -x $program ]] || return 1
  in_profile() { sandbox-exec -f "$1" -D "STATE=$work/state" -D SERVICE=app.ombra.test "$program" "$2"; }
  { cat "$root/daemon/sandbox.sb" && print -r -- "(allow process-exec file-read* file-map-executable (literal \"$program\"))"; } \
    >"$work/client.sb"
  { cat "$work/client.sb" && print -r -- '(allow network-inbound (local tcp "localhost:*"))'; } >"$work/relay.sb"
  # Without the second line, the relay for TCP/TLS cannot listen. So the profile is really on.
  if in_profile "$work/client.sb" quicwg::tests::tcp_tls_round_trips >"$work/denied" 2>&1; then
    print "The test relay does not need its line: the profile is open or not on."
    return 1
  fi
  grep -q 'Operation not permitted' "$work/denied" || { cat "$work/denied"; return 1; }
  in_profile "$work/relay.sb" quicwg:: >"$work/tunnels" 2>&1
  local code=$?
  cat "$work/tunnels"
  note="$(sed -n 's/^test result: ok\. \([0-9]*\) passed.*/\1/p' "$work/tunnels") tests"
  (( code == 0 )) && [[ $note == [1-9]* ]]
}

# The list of RustSec in the cargo home, for each of the two checks below.
advisories() {
  local -a list=(${CARGO_HOME:-$HOME/.cargo}/advisory-dbs/advisory-db-*(N/))
  if (( $#list == 0 )); then
    note="no advisory database. Get it with: cd daemon; cargo deny fetch db"
    return $skip
  fi
  note="list of $(git -C "$list[1]" log -1 --format=%cs)"
}

# Only the crates of the Mac build, with the exceptions of the core. There is no second list (DESIGN §13.4).
audit() {
  advisories || return
  in_daemon cargo deny --offline --locked --target aarch64-apple-darwin --config "$deny" check --hide-inclusion-graph advisories
}

# cargo-deny does not see the copy of quinn-proto, because the lock file has no source for it. So a crate that has only this
# dependency takes the same version from crates.io, as in core/scripts/audit-rust.zsh.
audit_quinn_proto() {
  local version crate=$work/quinn-proto-audit
  version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$core/quinn-proto/Cargo.toml" | head -1)
  [[ -n $version ]] || return 1
  advisories || return
  note="$version, $note"
  mkdir -p "$crate/src" && : >"$crate/src/lib.rs" && cp "$root/daemon/rust-toolchain.toml" "$crate/" || return 1
  print -r -- "[package]
name = \"quinn-proto-audit\"
version = \"0.0.0\"
edition = \"2024\"

[dependencies]
quinn-proto = { version = \"=$version\", default-features = false }" >"$crate/Cargo.toml"
  (cd "$crate" && cargo generate-lockfile --quiet --offline &&
    cargo deny --offline --locked --target aarch64-apple-darwin --config "$deny" check --hide-inclusion-graph advisories)
}

# The page "Open Source Licences" shows the crates of this build (BP-15).
licences() {
  "$root/scripts/licences.zsh" "$work/licences" >"$work/count" && diff -r "$work/licences" "$root/Resources/Licences" || return 1
  note=$(<"$work/count")
}

# Nobody changes a file in the submodule (DESIGN §13.1), and it has the commit of the index of this repo.
clean_core() {
  local changed
  changed=$(git -C "$root/core" status --porcelain) && [[ -z $changed ]] || { print -r -- "$changed"; return 1; }
  git -C "$root" submodule status core | tee "$work/pin"
  grep -q '^ ' "$work/pin"
}

# ---

if (( EUID == 0 )); then
  print -u2 "test.zsh: Do not run this script as root."
  exit 1
fi
# Without a link in the path: the profile needs this.
work=$(/usr/bin/mktemp -d) || exit 1
work=${work:A}
finish() {
  /bin/rm -rf -- "${work:?}"
}
trap finish EXIT
# After a signal in a function, zsh does not run the line above, also not with "exit". A second run of finish does no harm.
trap 'finish; exit 130' INT
trap 'finish; exit 143' TERM
# rustup must not download a toolchain by itself (DESIGN §13.4).
export RUSTUP_AUTO_INSTALL=0

check "swift test" swift_tests
check "Info.plist has the keys of BundleCheck" info_plist_keys

check "cargo fmt --check" in_daemon cargo fmt --check
check "cargo test, with the profile test" rust_tests
check "C test of the XPC shim" shim_test
check "cargo clippy" in_daemon cargo clippy --offline --locked --all-targets -- -D warnings

check "package scripts" package_scripts
check "package scripts use absolute paths" absolute_paths
check "no zsh in packaging/" no_zsh_for_root
# In two parts, because this check finds the word.
check 'su''do starts no shell' sudo_starts_no_shell
check "install.zsh with false programs" install_script
check "syntax of the cask" cask
check "pfctl -n on fixtures/pf" pf_rules
check "plutil -lint" plists

check "no SO_REUSEPORT in the daemon and the core" no_shared_port
check "no personal data" no_personal_data
check "no open work in the text" no_open_work

check "equal crate versions in both lock files" same_crates
check "tunnel tests of the core in the profile" core_tunnels
check "cargo deny" audit
check "cargo deny for the copy of quinn-proto" audit_quinn_proto
check "licence texts of the crates" licences
# Last: also the checks above change nothing in it.
check "the submodule core/ is clean" clean_core

print -r -- "$((passed + failed + skipped)) checks: $passed ok, $failed failed, $skipped skipped"
(( failed == 0 ))
