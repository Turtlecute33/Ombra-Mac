#!/bin/zsh
# Publishes a release (DESIGN §13.6): all checks, the signed package, the tag, the GitHub release and the Homebrew cask. Only the
# owner runs it, after all "Must" tests of docs/LIVE-TESTS.md. It asks before the first step that other people can see.
# First set the version in Resources/Info.plist (with CFBundleVersion + 1) and in daemon/Cargo.toml, and commit.
#   scripts/release.zsh 0.1.0
# If only the last step failed, start it again: with the release on GitHub it writes only the cask.
set -euo pipefail

version=${1:?Usage: scripts/release.zsh <version>}
repo=Turtlecute33/Ombra-Mac
tap=Turtlecute33/homebrew-tap
tag=v$version
package=Ombra-$version.pkg

fail() {
  print -u2 -r -- "release.zsh: $1"
  exit 1
}

# $1 is what comes next. Without the version as the answer, the script stops.
ask() {
  local answer=
  read -r "answer?$1 Type $version to go on: " || true
  [[ $answer == $version ]] || fail "Stopped. Nothing more is published."
}

# Also a changed file in core/, or another commit of it, is a line here.
check_tree() {
  [[ -z $(git status --porcelain) ]] || fail "The tree is not clean. Commit the changes first."
}

publish() {
  check_tree
  [[ $(plutil -extract CFBundleShortVersionString raw -o - Resources/Info.plist) == $version ]] ||
    fail "Resources/Info.plist has another version."
  [[ -z $(git tag --list $tag) ]] || fail "The tag $tag is there already."
  # Else nobody can get the core of this release.
  git -C core fetch --quiet origin
  [[ -n $(git -C core branch --remotes --contains HEAD) ]] || fail "The commit of core/ is not on GitHub."
  # test.zsh uses no network, so it takes the list of RustSec that is here.
  (cd daemon && RUSTUP_AUTO_INSTALL=0 cargo deny --config ../core/rust/obscura-core/deny.toml fetch db)
  scripts/test.zsh | tee "$work/test"
  [[ $(tail -1 "$work/test") == *' 0 failed, 0 skipped' ]] || fail "A check did not run."
  SIGNED=1 scripts/build.zsh
  check_tree
  (cd build && /usr/bin/shasum -a 256 $package >SHA256SUMS && cat SHA256SUMS)

  ask "Next: the tag $tag, a push to GitHub, the release and the cask."
  git tag -a $tag -m "Ombra $version"
  git push --quiet origin HEAD $tag
  # install.zsh needs the hash of this page (PI-12).
  gh release create $tag build/$package build/SHA256SUMS -R $repo --verify-tag --title "Ombra $version" --generate-notes \
    --notes "macOS 27, Apple silicon. SHA-256 of $package: \`$(cut -d ' ' -f 1 build/SHA256SUMS)\`"
}

# Writes the full cask from packaging/ombra.rb.in, so each change of it comes into the tap.
update_cask() {
  local cask=$work/tap/Casks/ombra.rb sha
  # The hash of the file that users download, not of the local build.
  mkdir "$work/release"
  gh release download $tag -R $repo -D "$work/release"
  (cd "$work/release" && /usr/bin/shasum -a 256 -c SHA256SUMS)
  sha=$(/usr/bin/shasum -a 256 "$work/release/$package" | cut -d ' ' -f 1)
  gh repo clone $tap "$work/tap" -- --quiet --depth 1
  mkdir -p ${cask:h}
  sed -e "s/<version>/$version/" -e "s/<sha256>/$sha/" packaging/ombra.rb.in >$cask
  /usr/bin/ruby -c $cask >/dev/null
  git -C "$work/tap" add Casks/ombra.rb
  if git -C "$work/tap" diff --cached --quiet; then
    print "The cask is already at $version."
  else
    git -C "$work/tap" commit --quiet -m "ombra $version"
    git -C "$work/tap" push --quiet
    print "The cask is now at $version ($sha)."
  fi
}

(( EUID != 0 )) || fail "Do not run this script as root."
[[ $version == <->.<->.<-> ]] || fail "$version is not a version, for example 0.1.0."
cd "${0:A:h:h}"
work=$(/usr/bin/mktemp -d)
finish() {
  /bin/rm -rf -- "${work:?}"
}
trap finish EXIT
# After a signal in a function, zsh does not run the line above, also not with "exit". A second run of finish does no harm.
trap 'finish; exit 130' INT
trap 'finish; exit 143' TERM

if gh release view $tag -R $repo >/dev/null 2>&1; then
  ask "The release $tag is on GitHub. Next: only the cask."
else
  publish
fi
update_cask
