#!/bin/sh
# Tests of preinstall and postinstall without root (DESIGN §6.1, §13.3). The scripts run with a temporary folder as their
# root. Stub programs in it record each call. The tests do not change this Mac.
set -u
[ "$(/usr/bin/id -u)" -gt 0 ] || { echo "Do not run this test as root."; exit 1; }

scripts=$(cd "$(dirname "$0")/../scripts" && pwd -P)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
root="$work/a root" # The space tests the quotes.
state="$root/Library/Application Support/Ombra"
plists="$root/Library/LaunchDaemons"
helpers="$root/Library/PrivilegedHelperTools"
label=app.ombra.mac.daemon
skip=77 # The status of a test that cannot run on this Mac.

# One stub for each program. $0 is the temporary root and the path of the real program.
#   calls    each call, one line           fail     the first line is the start of the next call that fails
#   job      launchd has the job           linger   seconds until a stopped job is gone
#   disabled the job is disabled           foreign  paths that do not belong to root
#   rules    the stdout of pfctl           errors   the stderr of pfctl
cat >"$work/stub" <<'EOF'
#!/bin/sh
PATH=/usr/bin:/bin:/usr/sbin:/sbin
name=${0##*/}
root=${0%/bin/*} root=${root%/sbin/*} root=${root%/usr}
cd "$root" || exit 1
echo "$name $*" >>calls
if [ -s fail ]; then
  read -r next <fail
  case "$name $*" in "$next"*) sed -i '' 1d fail; exit 1 ;; esac
fi
eval "last=\${$#}"
case $name in
  uname) cat arch ;;
  sw_vers) cat version ;;
  chown) ;;
  pfctl) cat rules; cat errors >&2 ;;
  stat)
    out=$(/usr/bin/stat "$@") || exit 1
    grep -qxF "$last" foreign || out=$(echo "$out" | sed "s/:$(id -u)/:0/")
    echo "$out" ;;
  sleep)
    [ ! -s linger ] || { left=$(($(cat linger) - $1)); echo "$left" >linger; [ "$left" -gt 0 ] || rm -f job; } ;;
  launchctl)
    case $1 in
      bootout) [ -e job ] || exit 3; [ -s linger ] || rm job ;;
      print) [ -e job ] || exit 113 ;;
      enable) rm -f disabled ;;
      bootstrap) [ ! -e disabled ] || exit 119; [ ! -e job ] || exit 5; plutil -lint -s "$3" && touch job ;;
    esac ;;
  *) exec "${0#"$root"}" "$@" ;;
esac
EOF
chmod 755 "$work/stub"

# A Mac with macOS 27.3.1, no Ombra and no rules.
new_root() {
  rm -rf "$root"
  mkdir -p "$root/bin" "$root/sbin" "$root/usr/bin" "$root/usr/sbin" "$root/Applications" "$plists" "${state%/*}" "$root/pkg"
  chmod 755 "$plists" "${state%/*}"
  for program in $(grep -ohE '\$root(/usr)?/s?bin/[a-z_]+' "$scripts/preinstall" "$scripts/postinstall" | sort -u); do
    program=${program#"\$root"}
    [ -x "$program" ] || { echo "macOS has no $program"; exit 1; }
    ln -s "$work/stub" "$root$program"
  done
  # In the copies, a program without its full path does not start. So the test finds each such name, and nothing runs on this Mac.
  for script in preinstall postinstall; do
    sed 's|^PATH=.*|PATH=/nowhere|' "$scripts/$script" >"$root/pkg/$script"
    chmod 755 "$root/pkg/$script"
  done
  echo "new daemon" >"$root/pkg/$label"
  echo arm64 >"$root/arch"
  echo 27.3.1 >"$root/version"
  : >"$root/rules"
  : >"$root/errors"
  : >"$root/foreign"
}

# The new daemon with its owner and mode, as preinstall leaves it for postinstall.
after_preinstall() {
  [ -d "$helpers" ] || mkdir -m 755 "$helpers"
  echo "new daemon" >"$helpers/$label.new"
  chmod 755 "$helpers/$label.new"
}

# The same Mac with an older version that runs.
old_version() {
  [ -d "$helpers" ] || mkdir -m 755 "$helpers"
  echo "old daemon" >"$helpers/$label"
  mkdir -m 700 "$state"
  touch "$root/job" "$state/wanted" "$state/starts" "$state/settings.json"
}

run() {
  : >"$root/calls"
  status=0
  env -i OMBRA_PKG_TEST=1 OMBRA_PKG_ROOT="$root" "$root/pkg/$1" >"$root/out" 2>&1 || status=$?
  # In each test: no script opens the lock, and each program has its full path.
  if grep '^pfctl' "$root/calls" | grep -vxq 'pfctl -a com.apple/000.ombra -s rules'; then return 1; fi
  if grep 'not found' "$root/out"; then return 1; fi
}
called() { grep -q "^$1" "$root/calls"; }
absent() { [ ! -e "$1" ] && [ ! -L "$1" ]; }
mode() { [ "$(stat -f %Lp "$2")" = "$1" ]; }
works() { run "$1" && [ "$status" = 0 ]; }
stops() {
  run "$1"
  [ "$status" = 1 ]
  ways_out
}
ways_out() {
  grep -q '^The installation of Ombra stopped: ' "$root/out"
  grep -qx '1. Disconnect in the menu of Ombra.' "$root/out"
  grep -qx "2. In Terminal: sudo /Library/PrivilegedHelperTools/$label --cleanup" "$root/out"
  grep -qx '   If this file is gone: sudo pfctl -a com.apple/000.ombra -F all' "$root/out"
  grep -qx '3. Turn off Ombra in System Settings > General > Login Items, then restart this Mac.' "$root/out"
}
launchctl_calls() { sed -n "s|$root||;/^launchctl/p;/^sleep/p" "$root/calls"; }

# --- preinstall ---
test_a_first_install_passes_the_checks() {
  works preinstall
  called "launchctl bootout system/$label"
  mode 755 "$helpers"
  called "chown root:wheel $helpers\$"
  absent "$helpers/$label"
  absent "$state"
}
# A full disk must stop the install before the old daemon is gone (code-pre-sandbox PS-10).
test_preinstall_writes_the_new_daemon_next_to_the_old_one() {
  old_version
  echo "half of an older inst" >"$helpers/$label.new"
  works preinstall
  cmp "$root/pkg/$label" "$helpers/$label.new"
  mode 755 "$helpers/$label.new"
  called "chown root:wheel $helpers/$label.new\$"
  grep -qx "old daemon" "$helpers/$label"
}
test_preinstall_works_with_a_relative_path() {
  mkdir -p "$root/other/pkg"
  echo "wrong daemon" >"$root/other/pkg/$label"
  (cd "$root/pkg" && OMBRA_PKG_TEST=1 OMBRA_PKG_ROOT="$root" ./preinstall)
  cmp "$root/pkg/$label" "$helpers/$label.new"
  (cd "$root" && OMBRA_PKG_TEST=1 OMBRA_PKG_ROOT="$root" CDPATH="$root/other" pkg/preinstall)
  cmp "$root/pkg/$label" "$helpers/$label.new"
}
test_an_old_daemon_is_stopped_after_the_checks() {
  old_version
  works preinstall
  absent "$root/job"
  # Before it only the checks, and the write of the new daemon (code-pre-sandbox PS-10).
  [ "$(grep -v '^ls\|^stat\|^sw_vers\|^uname\|^wc\|^dirname\|^rm -f\|^cat\|^chown\|^chmod' "$root/calls" | head -1)" = \
    "launchctl bootout system/$label" ]
  [ "$(sed -n '/^launchctl/,$p' "$root/calls" | grep -vc '^launchctl\|^sleep')" = 0 ]
}
# $1 makes the fault.
refused() {
  new_root
  old_version
  "$1"
  stops preinstall
  [ ! -s "$root/fail" ]
  if called launchctl; then return 1; fi
  [ -e "$root/job" ]
  absent "$helpers/$label.new"
}
intel() { echo x86_64 >"$root/arch"; }
old_macos() { echo 26.9 >"$root/version"; }
no_version() { echo >"$root/version"; }
localized() { mkdir "$root/Applications/Ombra.localized"; }
localized_link() { ln -s /nowhere "$root/Applications/Ombra.localized"; }
no_plists() { rmdir "$plists"; }
plists_link() { mv "$plists" "$root/real"; ln -s "$root/real" "$plists"; }
plists_file() { rmdir "$plists"; touch "$plists"; }
plists_group() { chmod 775 "$plists"; }
plists_others() { chmod 757 "$plists"; }
plists_foreign() { echo "$plists" >"$root/foreign"; }
helpers_link() { rm -r "$helpers"; ln -s /nowhere "$helpers"; }
helpers_file() { rm -r "$helpers"; touch "$helpers"; }
helpers_group() { chmod 775 "$helpers"; }
helpers_foreign() { echo "$helpers" >"$root/foreign"; }
# stat does not show an access list.
helpers_acl() { chmod +a 'group:staff allow add_file,delete_child' "$helpers"; }
# Who can rename the state folder can turn the wish off.
support_group() { chmod 775 "${state%/*}"; }
support_others() { chmod 757 "${state%/*}"; }
support_foreign() { echo "${state%/*}" >"$root/foreign"; }
no_daemon() { rm "$root/pkg/$label"; }
daemon_link() { rm "$root/pkg/$label"; ln -s /bin/cat "$root/pkg/$label"; }
unreadable_daemon() { chmod 000 "$root/pkg/$label"; }
no_delete() { echo "rm -f $helpers" >"$root/fail"; }
full_disk() { echo cat >"$root/fail"; }
no_owner() { echo "chown root:wheel $helpers/" >"$root/fail"; }
no_mode() { echo "chmod 0755" >"$root/fail"; }
test_each_failed_check_leaves_the_old_daemon_running() {
  for fault in intel old_macos no_version localized localized_link no_plists plists_link plists_file plists_group \
    plists_others plists_foreign helpers_link helpers_file helpers_group helpers_foreign helpers_acl support_group \
    support_others support_foreign; do
    echo "$fault"
    refused "$fault"
  done
}
# The last check (code-pre-sandbox PS-10). Before it, a full disk stopped postinstall, after Installer wrote the new app.
test_a_new_daemon_that_cannot_be_written_leaves_the_old_one_running() {
  for fault in no_daemon daemon_link unreadable_daemon no_delete full_disk no_owner no_mode; do
    echo "$fault"
    refused "$fault"
    grep -qx "old daemon" "$helpers/$label"
  done
}
test_a_new_helper_folder_that_is_not_ready_stops_preinstall() {
  for fault in "mkdir -m 0755 $helpers" "chown root:wheel $helpers"; do
    echo "$fault"
    new_root
    echo "$fault" >"$root/fail"
    stops preinstall
    [ ! -s "$root/fail" ]
    if called launchctl; then return 1; fi
    absent "$helpers/$label.new"
  done
}
test_preinstall_waits_until_the_job_is_gone() {
  touch "$root/job"
  echo 3 >"$root/linger"
  works preinstall
  [ "$(grep -c '^sleep 1$' "$root/calls")" = 3 ]
  absent "$root/job"
}
test_a_job_that_does_not_end_in_15_seconds_stops_preinstall() {
  touch "$root/job"
  echo 100 >"$root/linger"
  stops preinstall
  [ "$(grep -c '^sleep 1$' "$root/calls")" = 15 ]
  absent "$helpers/$label.new"
  new_root
  touch "$root/job"
  echo 15 >"$root/linger"
  works preinstall
}

# --- postinstall ---
test_a_first_install_writes_the_files_and_starts_the_job() {
  works preinstall
  works postinstall
  cmp "$root/pkg/$label" "$helpers/$label"
  mode 755 "$helpers"
  mode 755 "$helpers/$label"
  mode 644 "$plists/$label.plist"
  called "chown root:wheel $plists/$label.plist.new"
  absent "$helpers/$label.new"
  absent "$plists/$label.plist.new"
  absent "$state"
  launchctl_calls >"$root/order"
  cmp "$root/order" - <<EOF
launchctl enable system/$label
launchctl bootstrap system /Library/LaunchDaemons/$label.plist
launchctl print system/$label
EOF
}
test_the_plist_is_the_one_of_the_design() {
  after_preinstall
  works postinstall
  plutil -lint -s "$plists/$label.plist"
  # DESIGN §13.2.
  cmp "$plists/$label.plist" - <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>app.ombra.mac.daemon</string>
  <key>Program</key><string>/Library/PrivilegedHelperTools/app.ombra.mac.daemon</string>
  <key>MachServices</key><dict><key>app.ombra.mac.daemon</key><true/></dict>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>ProcessType</key><string>Interactive</string>
  <key>Umask</key><string>077</string>
  <key>HardResourceLimits</key><dict><key>Core</key><integer>0</integer></dict>
</dict></plist>
EOF
}
test_an_upgrade_keeps_the_state_and_starts_with_a_count_of_0() {
  old_version
  works preinstall
  works postinstall
  cmp "$root/pkg/$label" "$helpers/$label"
  [ -e "$state/wanted" ]
  [ -e "$state/settings.json" ]
  absent "$state/starts"
  absent "$state.damaged"
}
test_a_disabled_service_starts() {
  after_preinstall
  touch "$root/disabled"
  works postinstall
  [ -e "$root/job" ]
}
test_a_linked_state_folder_is_moved_aside() {
  after_preinstall
  mkdir "$root/target" "$state.damaged"
  touch "$root/target/starts" "$state.damaged/old"
  ln -s "$root/target" "$state"
  works postinstall
  [ -L "$state.damaged" ]
  [ -e "$root/target/starts" ]
  absent "$state"
}
test_a_file_or_a_foreign_folder_is_moved_aside() {
  after_preinstall
  touch "$state"
  works postinstall
  [ -f "$state.damaged" ]
  absent "$state"
  new_root
  after_preinstall
  old_version
  rm "$root/job"
  echo "$state" >"$root/foreign"
  works postinstall
  [ -e "$state.damaged/wanted" ]
  absent "$state"
}
# Before code-pre-sandbox PS-1, the new folder had only `wanted`, and the daemon took the default mode for a lost strict mode.
wish_is_new() {
  mode 700 "$state"
  mode 600 "$state/wanted"
  mode 600 "$state/settings.json"
  # The closed values. The Rust test `an_install_over_a_lost_state_folder_locks_with_the_closed_values` reads this line with the code
  # of the daemon.
  [ "$(cat "$state/settings.json")" = '{"strict":true,"lan":false}' ]
  # One line, as the daemon writes it. So the wish ends at a restart.
  sysctl -n kern.bootsessionuuid | cmp - "$state/wanted"
  [ -s "$state/wanted" ]
  [ "$(ls "$state")" = "settings.json
wanted" ]
  called "chown -R root:wheel $state.new"
  absent "$state.new"
}
test_rules_and_a_damaged_folder_make_a_new_wish() {
  after_preinstall
  echo "block drop in quick all" >"$root/rules"
  ln -s /nowhere "$state"
  works postinstall
  [ -L "$state.damaged" ]
  wish_is_new
}
test_rules_without_a_folder_make_a_new_wish() {
  after_preinstall
  echo "block drop in quick all" >"$root/rules"
  works postinstall
  wish_is_new
}
# pfctl ends with 0 also after a read that failed.
test_an_unknown_error_of_pfctl_is_not_taken_as_no_rules() {
  for error in 'pfctl: DIOCGETRULES: Resource busy' 'some new line'; do
    echo "$error"
    new_root
    after_preinstall
    ln -s /nowhere "$state"
    echo "$error" >"$root/errors"
    stops postinstall
    if called launchctl; then return 1; fi
    absent "$state"
  done
}
test_the_known_lines_of_pfctl_mean_no_rules() {
  after_preinstall
  printf '%s\n' 'No ALTQ support in kernel' 'ALTQ related functions disabled' 'pfctl: DIOCGETRULES: Invalid argument' >"$root/errors"
  works postinstall
  absent "$state"
}
test_a_good_folder_without_a_wish_stays_so() {
  after_preinstall
  echo "block drop in quick all" >"$root/rules"
  mkdir -m 700 "$state"
  works postinstall
  [ -z "$(ls "$state")" ]
}
test_a_failed_bootstrap_is_tried_again_after_2_seconds() {
  after_preinstall
  echo "launchctl bootstrap" >"$root/fail"
  works postinstall
  launchctl_calls >"$root/order"
  cmp "$root/order" - <<EOF
launchctl enable system/$label
launchctl bootstrap system /Library/LaunchDaemons/$label.plist
sleep 2
launchctl bootstrap system /Library/LaunchDaemons/$label.plist
launchctl print system/$label
EOF
}
test_two_failed_bootstraps_print_the_ways_out() {
  after_preinstall
  old_version
  rm "$root/job"
  printf 'launchctl bootstrap\nlaunchctl bootstrap\n' >"$root/fail"
  stops postinstall
  [ "$(grep -c '^launchctl bootstrap' "$root/calls")" = 2 ]
  [ -e "$state/wanted" ]
}
test_a_job_that_is_not_there_after_the_start_is_an_error() {
  after_preinstall
  echo "launchctl print" >"$root/fail"
  stops postinstall
}
test_postinstall_without_the_file_of_preinstall_changes_nothing() {
  old_version
  rm "$root/job"
  stops postinstall
  grep -qx "old daemon" "$helpers/$label"
  ln -s /bin/cat "$helpers/$label.new"
  stops postinstall
  grep -qx "old daemon" "$helpers/$label"
  if called launchctl; then return 1; fi
}
# The shell writes a here-document to a file, and this can fail.
test_a_plist_text_that_cannot_be_read_stops_before_the_start() {
  after_preinstall
  sed -i '' 's|^write 0644 "$plist" |&</nowhere |' "$root/pkg/postinstall"
  grep -q '</nowhere' "$root/pkg/postinstall"
  stops postinstall
  if called launchctl; then return 1; fi
}
# An old daemon refuses the new app. So the new one comes first, and an error after it leaves the two that belong together
# (code-pre-sandbox PS-10).
test_each_failed_write_stops_before_the_start() {
  for fault in "mv -fh $helpers" "rm -f $plists" "cat" "chown root:wheel $plists" "chmod 0644" "mv -fh $plists"; do
    echo "$fault"
    new_root
    after_preinstall
    old_version
    rm "$root/job"
    echo "$fault" >"$root/fail"
    stops postinstall
    [ ! -s "$root/fail" ]
    if called launchctl; then return 1; fi
    absent "$helpers/$label.new"
    absent "$plists/$label.plist.new"
    case $fault in *"$helpers"*) name=old ;; *) name=new ;; esac
    grep -qx "$name daemon" "$helpers/$label"
  done
}
test_a_failed_new_wish_stops_before_the_start() {
  for fault in "rm -rf $state.damaged" "mv $state $state.damaged" pfctl "rm -rf $state.new" "mkdir -m 0700" sysctl "chown -R" \
    "mv $state.new"; do
    echo "$fault"
    new_root
    after_preinstall
    echo "block drop in quick all" >"$root/rules"
    ln -s /nowhere "$state"
    echo "$fault" >"$root/fail"
    stops postinstall
    [ ! -s "$root/fail" ]
    if called launchctl; then return 1; fi
    # The next install still sees that a wish is missing.
    [ ! -d "$state" ]
    cmp "$root/pkg/$label" "$helpers/$label"
  done
}

# --- both ---
# With this limit, no program and no shell can write to a file.
test_a_full_disk_still_prints_the_ways_out() {
  for script in preinstall postinstall; do
    new_root
    [ "$script" = preinstall ] || after_preinstall
    (
      trap '' XFSZ
      ulimit -f 0
      env -i OMBRA_PKG_TEST=1 OMBRA_PKG_ROOT="$root" "$root/pkg/$script" 2>&1 || echo "status $?"
    ) | cat >"$root/out"
    grep -qx 'status 1' "$root/out"
    ways_out
    absent "$helpers/$label.new"
    absent "$plists/$label.plist"
  done
}
# $1 is the script, $2 the answer of id, $3 the marker. Prints the prefix that the script uses.
prefix() {
  {
    sed -n '/^root=$/,/^fi$/p' "$scripts/$1" | sed "s|/usr/bin/id|$work/id|"
    echo 'echo "prefix=$root"'
  } >"$work/hook"
  grep -q "$work/id -u" "$work/hook"
  printf '#!/bin/sh\n%s\n' "$2" >"$work/id"
  chmod 755 "$work/id"
  env -i OMBRA_PKG_TEST="$3" OMBRA_PKG_ROOT=/evil /bin/sh -u "$work/hook" 2>/dev/null
}
test_root_ignores_the_test_folder() {
  for script in preinstall postinstall; do
    [ "$(prefix "$script" 'echo 501' 1)" = prefix=/evil ]
    [ "$(prefix "$script" 'echo 0' 1)" = prefix= ]
    [ "$(prefix "$script" 'exit 1' 1)" = prefix= ]
    [ "$(prefix "$script" 'echo 501' '')" = prefix= ]
    [ "$(grep -c OMBRA_ "$scripts/$script")" = 2 ]
  done
}
test_the_scripts_obey_the_rules_for_root() {
  for script in preinstall postinstall; do
    [ "$(head -1 "$scripts/$script")" = '#!/bin/sh' ]
    grep -qx 'PATH=/usr/bin:/bin:/usr/sbin:/sbin' "$scripts/$script"
  done
  # An update: `run` finds a program without its full path. The other tests do the same for the other ways through the scripts.
  old_version
  works preinstall
  works postinstall
  for part in '/^root=$/,/^fi$/p' '/^fail() {$/,/^}$/p'; do
    [ "$(sed -n "$part" "$scripts/preinstall")" = "$(sed -n "$part" "$scripts/postinstall")" ]
  done
}
test_the_entitlements_are_a_correct_plist() {
  file="$scripts/../hardening.entitlements"
  plutil -lint -s "$file"
  for key in hardened-process hardened-process.checked-allocations; do
    [ "$(/usr/libexec/PlistBuddy -c "Print :com.apple.security.$key" "$file")" = true ]
  done
}
test_shellcheck_has_no_warning() {
  command -v shellcheck >/dev/null || return "$skip"
  shellcheck "$scripts/preinstall" "$scripts/postinstall"
}

count=0
failed=0
skipped=0
for name in $(sed -n 's/^test_\([a-z0-9_]*\)() {$/\1/p' "$0"); do
  new_root
  (set -ex; "test_$name") >"$work/log" 2>&1
  case $? in
    0) echo "ok      $name" ;;
    "$skip")
      echo "SKIPPED $name: a program is not installed"
      skipped=$((skipped + 1)) ;;
    *)
      echo "FAILED  $name"
      tail -15 "$work/log"
      failed=$((failed + 1)) ;;
  esac
  count=$((count + 1))
done
echo "$count tests, $failed failed, $skipped skipped"
# A test with another form of its first line does not run.
[ "$failed" = 0 ] && [ "$count" = "$(grep -c '^test_' "$0")" ]
