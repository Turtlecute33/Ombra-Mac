#!/bin/zsh
# Creates the self-signed signing identity of Ombra (DESIGN D11). The owner runs it one time. It is the script of MegaGlass with
# other names and the traps for signals. The signature is no control (DESIGN §13.5): with the same identity in each release, macOS
# shows a stable name in Login Items and perhaps keeps the login item, Touch ID and the notifications after an update (O-17).
#
# The identity goes into its own keychain (~/.config/ombra-mac/signing.keychain-db). It locks after 5 minutes and when the Mac
# sleeps. Its random password goes into the login keychain (service "ombra-mac-signing") with no trusted app: macOS asks each
# time build.zsh reads it (click Allow, not Always Allow). Keep a backup of the keychain file: after a new identity, macOS can ask
# each user for the permissions again.
set -euo pipefail
dir=$HOME/.config/ombra-mac
kc=$dir/signing.keychain-db
[[ -e $kc ]] && { print -u2 "Already exists: $kc"; exit 1 }
mkdir -p -m 700 $dir
tmp=$(mktemp -d)
trap 'rm -rf $tmp' EXIT
# Without these two lines, Ctrl-C ends zsh without the line above, and the private key stays in the temporary folder.
trap 'exit 130' INT
trap 'exit 143' TERM
pw=$(/usr/bin/openssl rand -base64 30)

# LibreSSL of macOS: `security import` reads its PKCS#12 format.
/usr/bin/openssl req -x509 -newkey rsa:3072 -nodes -days 7300 -subj "/CN=Ombra/O=Ombra" \
  -addext "basicConstraints=critical,CA:false" -addext "keyUsage=critical,digitalSignature" \
  -addext "extendedKeyUsage=critical,codeSigning" -keyout $tmp/key.pem -out $tmp/cert.pem 2>/dev/null
# The password goes on stdin, never as an argument: other processes can read the arguments of a process. A pipe, not <<<: zsh
# writes a here-string to a temporary file.
print -r -- "$pw" | /usr/bin/openssl pkcs12 -export -name Ombra -inkey $tmp/key.pem -in $tmp/cert.pem \
  -out $tmp/identity.p12 -passout stdin

# -U keeps the access list of an old item, so delete it first.
security delete-generic-password -s ombra-mac-signing -a keychain >/dev/null 2>&1 || true
{
  print -r -- "create-keychain -p \"$pw\" \"$kc\""
  print -r -- "unlock-keychain -p \"$pw\" \"$kc\""
  print -r -- "import \"$tmp/identity.p12\" -k \"$kc\" -P \"$pw\" -T /usr/bin/codesign"
  print -r -- "set-key-partition-list -S apple-tool:,apple: -s -k \"$pw\" \"$kc\""
  print -r -- "add-generic-password -T \"\" -s ombra-mac-signing -a keychain -l \"Ombra Mac signing keychain\" -w \"$pw\""
} | security -i >/dev/null
unset pw
security set-keychain-settings -lut 300 $kc
# security -i does not stop at a failed command: check the result.
identities=$(security find-identity -p codesigning $kc)
[[ $identities == *'"Ombra"'* ]] || { print -u2 "The identity was not imported"; exit 1 }
security find-generic-password -s ombra-mac-signing -a keychain >/dev/null || { print -u2 "The keychain password was not stored"; exit 1 }
print -r -- "$identities"
security lock-keychain $kc
print "Created $kc"
