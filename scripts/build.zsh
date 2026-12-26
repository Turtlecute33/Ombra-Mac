#!/bin/zsh
# Builds the app, the daemon and the package (DESIGN §13.3, §13.5). It needs no Xcode, no root and no network.
#   scripts/build.zsh          the app, the daemon and the package build/Ombra-<version>.pkg
#   scripts/build.zsh --app    only the app: build/app.noindex/Ombra.app
#
# The product gets the self-signed identity of DESIGN D11 if this Mac has it: the identity "Ombra" in its own keychain, with the
# password in the login keychain. macOS asks before it gives this password: click Allow, not Always Allow. Without the identity
# the signature is ad hoc, which is good for a test. SIGNED=1 needs the identity (releases). SIGNED=0 never uses it (agents).
# The signature is no control: the control is the code hash of the app in the daemon.
set -euo pipefail

root=${0:A:h:h}
app=$root/build/app.noindex/Ombra.app
# The service, and the name of the daemon on the disk (DESIGN §13.2).
label=app.ombra.mac.daemon
entitlements=$root/packaging/hardening.entitlements
target=${CARGO_TARGET_DIR:-$root/daemon/target}/package
keychain=$HOME/.config/ombra-mac/signing.keychain-db
identity=(--sign -)
work=

fail() {
  print -u2 -- "build.zsh: $1"
  exit 1
}

# A value of the Info.plist of the app.
info() {
  plutil -extract "$1" raw -o - "$root/Resources/Info.plist"
}

# Takes the identity of DESIGN D11 for the next signatures.
use_identity() {
  local password
  [[ ${SIGNED:-} != 0 ]] || return 0
  if [[ ! -f $keychain ]]; then
    [[ ${SIGNED:-} != 1 ]] || fail "SIGNED=1 needs the signing identity of DESIGN D11. There is no $keychain."
    return 0
  fi
  password=$(security find-generic-password -s ombra-mac-signing -a keychain -w) || fail "No password for the signing keychain."
  identity=(--sign Ombra --keychain "$keychain")
  # On stdin: other processes can read the arguments of a process.
  print -r -- "unlock-keychain -p \"$password\" \"$keychain\"" | security -i >/dev/null
  security set-keychain-settings -lut 300 "$keychain"
}

# Signs a program or an app with the hardened runtime and memory tagging (DESIGN §13.5 steps 1 and 2).
sign() {
  local identifier=$1 file=$2
  # A downloaded copy of the repo has quarantine attributes. They must not come into the package.
  xattr -cr "$file"
  codesign --force $identity --options runtime --timestamp=none --identifier "$identifier" --entitlements "$entitlements" "$file" \
    2>"$work/log" || fail "No signature: ${file:t}. $(<"$work/log")"
  codesign --verify --strict "$file" || fail "A wrong signature: ${file:t}"
}

# The code hash of a signed program or app: 40 hexadecimal digits.
code_hash() {
  local hash
  hash=$(codesign -dvvv "$1" 2>&1 | sed -n 's/^CDHash=//p') || true
  [[ $hash == [0-9a-f](#c40) ]] || fail "No code hash: ${1:t}"
  print -r -- "$hash"
}

# The checks of one program (DESIGN §13.5 step 5, §9.2).
check_program() {
  local file=$1 name=${1:t} minos libraries flags
  minos=$(otool -l "$file" | sed -n 's/^ *minos //p')
  [[ $minos == 27.0 ]] || fail "$name: minos is '$minos' and not 27.0."
  if LC_ALL=C grep -qaF -e "$HOME" -e "$root" "$file"; then fail "$name has a path of this Mac in it."; fi
  libraries=$(otool -L "$file" | sed '1d; s/^[[:space:]]*//' | grep -vE '^(/usr/lib/|/System/Library/Frameworks/)' || true)
  [[ -z $libraries ]] || fail "$name uses a library that is not of macOS: $libraries"
  flags=$(codesign -dv "$file" 2>&1 | sed -n 's/.* flags=\([^ ]*\).*/\1/p')
  [[ $flags == *runtime* ]] || fail "$name has no hardened runtime."
  [[ $(codesign -d --entitlements - --xml "$file" 2>/dev/null) == *hardened-process.checked-allocations* ]] ||
    fail "$name has no memory tagging."
}

# The compiler leaves out each part that `main` does not reach. So a daemon without the API host of the core, the anchor of the
# lock or the sandbox call is a stub (DESIGN §13.5 step 5).
check_parts() {
  local text
  for text in v1.api.prod.obscura.net com.apple/000.ombra sandbox_init_with_parameters; do
    LC_ALL=C grep -qaF -e "$text" "$1" || fail "The daemon is a stub: \"$text\" is not in it. There is no package."
  done
}

build_app() {
  local program contents=$app/Contents
  # Not --quiet: this also hides the errors of the compiler.
  if ! swift build --package-path "$root" -c release --product Ombra -Xswiftc -Osize >"$work/log" 2>&1; then
    cat "$work/log" >&2
    fail "The app does not build."
  fi
  program=$(swift build --package-path "$root" -c release --show-bin-path)/Ombra
  # Spotlight does not look into a folder whose name ends in .noindex. Else it shows two copies of the app.
  /bin/rm -rf -- "${app:?}"
  mkdir -p "$contents/MacOS" "$contents/Resources"
  /bin/cp "$program" "$contents/MacOS/Ombra"
  strip -x "$contents/MacOS/Ombra"
  /bin/cp "$root/Resources/Info.plist" "$contents/"
  plutil -lint -s "$contents/Info.plist"
  print -n 'APPL????' >"$contents/PkgInfo"
  /bin/cp "$root/Resources/AppIcon.icns" "$contents/Resources/"
  # The list of "Open Source Licences". licences.zsh makes the files, test.zsh checks them.
  mkdir "$contents/Resources/Licences"
  /bin/cp "$root"/Resources/Licences/*.txt "$contents/Resources/Licences/"
  chmod -R go-w,go+rX "$app"
  sign "$(info CFBundleIdentifier)" "$app"
  check_program "$contents/MacOS/Ombra"
  # The build copy is not an installed app. An error only means that macOS did not know it.
  /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -u "$app" 2>/dev/null || true
  print -r -- "$app  $(du -sk "$app" | cut -f 1) KB, program $(stat -f %z "$contents/MacOS/Ombra") bytes  cdhash $(code_hash "$app")"
}

# The daemon $2 for the app with the hash $1. No path of this Mac comes into the program.
build_daemon() {
  (
    cd "$root/daemon"
    export RUSTUP_AUTO_INSTALL=0 OMBRA_APP_CDHASH=$1 CARGO_TARGET_DIR=$target
    # One argument for each line, because a path can have a space.
    export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=/home"$'\x1f'"--remap-path-prefix=$root=/ombra"
    cargo build --release --offline --locked --quiet --bin ombrad
  ) || fail "The daemon does not build. If a crate is missing: cd daemon; cargo fetch --locked"
  /bin/cp "$target/release/ombrad" "$2"
  strip -x "$2"
  chmod 755 "$2"
  sign "$label" "$2"
  check_program "$2"
  check_parts "$2"
  print -r -- "daemon  $(stat -f %z "$2") bytes  cdhash $(code_hash "$2")"
}

# One component package $3 of the version $2 from the app and the folder of the scripts $1, with the daemon in it (DESIGN §13.5
# steps 3 to 5).
make_package() {
  local scripts=$1 version=$2 package=$3
  local parts=$work/parts finished=$work/finished.pkg listing file hash owners table
  # pkgbuild also packs the attributes, as entries with "._" before the name. macOS puts com.apple.provenance on each new file of
  # some programs, and nobody can remove it. It has no effect. Another one, for example quarantine, must not be in the package.
  if xattr -r "$app" "$scripts" | grep -v ': com.apple.provenance$'; then fail "A file of the package has an attribute."; fi
  pkgbuild --quiet --component "$app" --install-location /Applications --scripts "$scripts" --identifier "$(info CFBundleIdentifier)" \
    --version "$version" "$work/first.pkg" || fail "pkgbuild does not work."
  pkgutil --expand "$work/first.pkg" "$parts"
  # Else Installer keeps a newer app and writes an older daemon, and the pin then refuses the app (PL-13).
  /usr/bin/perl -0pi -e 's|<bundle-version>.*?</bundle-version>|<bundle-version/>|s' "$parts/PackageInfo"
  # Not pkgutil --flatten: it takes the owner of each file on this Mac. The scripts and the daemon would then belong to the first
  # user of the other Mac until root starts them (MP-28), and the table of the package would have the name of this account.
  (cd "$parts/Scripts" && print -rl -- . ./{preinstall,postinstall,"$label"} | cpio -o --quiet --format odc -R 0:0 | gzip -n) \
    >"$work/scripts.gz"
  /bin/rm -rf -- "${parts:?}/Scripts"
  /bin/mv "$work/scripts.gz" "$parts/Scripts"
  (cd "$parts" && xar --distribution --compression none -cf "$finished" Bom PackageInfo Payload Scripts)
  /bin/rm -rf -- "${parts:?}" "$work/first.pkg"

  # From here on: only the finished file.
  table=$(xar --dump-toc=/dev/stdout -f "$finished")
  if print -r -- "$table" | grep -E '<(user|group|uid|gid)>'; then fail "The package has the account of this Mac in it."; fi
  mkdir "$parts"
  xar -C "$parts" -xf "$finished" Scripts
  owners=$(gunzip -c <"$parts/Scripts" | cpio -itvn --quiet | awk '{ print $3 "/" $4 }' | sort -u)
  [[ $owners == 0/0 ]] || fail "The scripts of the package do not belong to root: $owners"
  /bin/rm -rf -- "${parts:?}"
  pkgutil --expand-full "$finished" "$parts"
  [[ $(grep -c '<bundle-version' "$parts/PackageInfo") == 1 ]] && grep -q '<bundle-version/>' "$parts/PackageInfo" ||
    fail "The package has a version check."
  # Path, mode and owner of each entry. "." has the mode 0, so the install changes no folder of macOS (PL-13).
  listing=$(lsbom "$parts/Bom" | cut -f 1-3 | sed $'s|/\\._\\([^/\t]*\t\\)|/\\1|')
  [[ $(print -r -- "$listing" | head -1) == $'.\t0\t0/0' ]] || fail "The package changes the mode of /Applications."
  if print -r -- "$listing" | sed 1d | grep -vE $'^\\./Ombra\\.app(/[^\t]*)?\t(40755|100755|100644)\t0/0$'; then
    fail "An entry of the package is not in the app, or has a wrong mode or owner."
  fi
  for file in preinstall postinstall "$label"; do
    [[ -f $parts/Scripts/$file && ! -L $parts/Scripts/$file && -x $parts/Scripts/$file ]] || fail "The package has no $file."
  done
  # Its own line: in an argument, the stop of code_hash has no effect, and each file has an empty hash in it.
  hash=$(code_hash "$parts/Payload/Ombra.app")
  /usr/bin/xxd -p "$parts/Scripts/$label" | tr -d '\n' | grep -qF "$hash" || fail "The daemon does not have the hash of the app."
  codesign --verify --strict "$parts/Payload/Ombra.app" "$parts/Scripts/$label" || fail "A signature in the package is wrong."
  /bin/mv -f "$finished" "$package"
}

# The app, the daemon with the hash of this app, and the package (DESIGN §13.5).
build_package() {
  local scripts=$work/scripts version hash package
  # First: after each error below there is no package of an earlier build.
  /bin/rm -f -- "$root"/build/Ombra-*.pkg(N)
  use_identity
  version=$(info CFBundleShortVersionString)
  [[ $(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/daemon/Cargo.toml") == $version ]] ||
    fail "The versions in Resources/Info.plist and daemon/Cargo.toml are not equal."
  package=$root/build/Ombra-$version.pkg
  build_app
  hash=$(code_hash "$app")
  mkdir "$scripts"
  /bin/cp "$root"/packaging/scripts/{preinstall,postinstall} "$scripts/"
  chmod 755 "$scripts"/*
  xattr -c "$scripts"/*
  # preinstall looks for the daemon under this name (DESIGN §13.5 step 3).
  build_daemon "$hash" "$scripts/$label"
  make_package "$scripts" "$version" "$package"
  print -r -- "$package  $(stat -f %z "$package") bytes"
  print -r -- "SHA-256 $(/usr/bin/shasum -a 256 "$package" | cut -d ' ' -f 1)"
}

(( EUID != 0 )) || fail "Do not run this script as root."
if [[ ${SIGNED:-} != (|0|1) ]]; then
  print -u2 "build.zsh: SIGNED is 0, 1 or not set."
  exit 64
fi
if (( $# > 1 )) || [[ ${1:-} != (|--app) ]]; then
  print -u2 "Usage: scripts/build.zsh [--app]"
  exit 64
fi
setopt extended_glob
work=$(/usr/bin/mktemp -d)
finish() {
  [[ "$identity" == '--sign -' ]] || security lock-keychain "$keychain"
  /bin/rm -rf -- "${work:?}"
}
trap finish EXIT
# After a signal in a function, zsh does not run the line above, also not with "exit". A second run of finish does no harm.
trap 'finish; exit 130' INT
trap 'finish; exit 143' TERM

if [[ ${1:-} == --app ]]; then
  use_identity
  build_app
else
  build_package
fi
