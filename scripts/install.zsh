#!/bin/zsh
# Installs a package of Ombra, or removes Ombra without Homebrew (DESIGN §13.3, §6.10).
#   scripts/install.zsh <package> <sha256>
#   scripts/install.zsh --uninstall
# Take the SHA-256 from the release page or from the output of build.zsh, never from a file next to the package: a program that can
# change the package can also change that file (PI-12).
# The script runs as the user. Root starts only single programs with their full path, because a zsh of root would first read a file
# of the user (PI-2).
set -euo pipefail
setopt extended_glob

label=app.ombra.mac.daemon
daemon=/Library/PrivilegedHelperTools/$label
state='/Library/Application Support/Ombra'
# Only root can open this folder. So nobody can change the copy between the check and the install (MP-28).
copy=/private/var/root/Ombra-install.pkg

# Each error has the ways out: an older daemon can have its rules in the kernel. The words are those of the package scripts and
# of DESIGN §5.13.
fail() {
  print -u2 -r -- "install.zsh: $1
If this Mac has no internet, use one of these ways:
1. Disconnect in the menu of Ombra.
2. In Terminal: sudo /Library/PrivilegedHelperTools/app.ombra.mac.daemon --cleanup
   If this file is gone: sudo pfctl -a com.apple/000.ombra -F all
3. Turn off Ombra in System Settings > General > Login Items, then restart this Mac."
  exit 1
}

usage() {
  print -u2 -r -- "Usage: scripts/install.zsh <package> <sha256>
       scripts/install.zsh --uninstall"
  exit 64
}

install_package() {
  local package=$1 expected=${2:l} found
  [[ -f $package ]] || fail "There is no package $package."
  [[ $expected == [0-9a-f](#c64) ]] || fail "The second argument is not a SHA-256: 64 hexadecimal digits."
  # -n: no second question for the password. Without one there is no copy.
  finish() { /usr/bin/sudo -n /bin/rm -f "$copy" 2>/dev/null || true; }
  trap finish EXIT
  # After a signal in a function, zsh does not run the line above, also not with "exit". A second run of finish does no harm.
  trap 'finish; exit 130' INT
  trap 'finish; exit 143' TERM
  /usr/bin/sudo /usr/bin/install -m 0600 -- "$package" "$copy" || fail "The package cannot be copied."
  found=$(/usr/bin/sudo /usr/bin/shasum -a 256 "$copy") || fail "The copy cannot be read."
  [[ ${found%% *} == $expected ]] || fail "The package has another SHA-256: ${found%% *}. Nothing is installed."
  /usr/bin/sudo /usr/sbin/installer -pkg "$copy" -target / || fail "Installer stopped. The reason is in /var/log/install.log."
  print "Ombra is installed. Open it in the folder Applications."
}

uninstall() {
  local answer seconds=0
  /usr/bin/pgrep -qx Ombra && fail "Disconnect, then quit Ombra."
  print "This removes Ombra from this Mac and opens the leak lock."
  read -r "answer?Also delete the account number, the settings and the log of Ombra on this Mac? [y/N] " || fail "No answer."

  # bootout can return before the job is gone (PL-15). An error counts only if the job stays.
  while /bin/launchctl print "system/$label" >/dev/null 2>&1; do
    (( seconds < 15 )) || fail "The service did not end in 15 seconds."
    (( seconds > 0 )) || /usr/bin/sudo /bin/launchctl bootout "system/$label" || true
    /bin/sleep 1
    seconds=$((seconds + 1))
  done
  # Before the deletes: this program opens the lock, and it looks if the rules are gone.
  if [[ -e $daemon ]]; then
    /usr/bin/sudo /Library/PrivilegedHelperTools/app.ombra.mac.daemon --cleanup || fail "The leak lock is still on. No file is deleted."
  else
    /usr/bin/sudo /sbin/pfctl -a com.apple/000.ombra -F all || fail "The rules of the leak lock cannot be deleted."
  fi
  /usr/bin/sudo /bin/rm -rf /Applications/Ombra.app "$daemon" "$daemon.new" "/Library/LaunchDaemons/$label.plist" || fail "Files of Ombra are left."
  # An error only means that Installer does not know the package.
  /usr/bin/sudo /usr/sbin/pkgutil --forget app.ombra.mac >/dev/null 2>&1 || true
  if [[ $answer == [yY]* ]]; then
    /usr/bin/sudo /bin/rm -rf "$state" "$state.damaged" || fail "$state is still there. It has the account number."
    /usr/bin/defaults delete app.ombra.mac 2>/dev/null || true
    print "Ombra is removed."
  else
    print -r -- "Ombra is removed. The account number stays in $state, and a new install finds it."
  fi
}

(( EUID != 0 )) || fail "Do not run this script as root."
case $#:${1:-} in
  1:--uninstall) uninstall ;;
  2:*) install_package "$1" "$2" ;;
  *) usage ;;
esac
