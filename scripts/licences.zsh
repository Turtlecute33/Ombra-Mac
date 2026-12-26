#!/bin/zsh
# Makes Resources/Licences/ for the page "Open Source Licences" (DESIGN §13.3, EX-196). Run it after each change of a crate:
# test.zsh compares the folder with a new one. It starts from core/scripts/rust-notices.zsh and never downloads: it reads the
# sources that `cargo fetch --locked` put into the cargo home. It needs python3 of Command Line Tools.
#   scripts/licences.zsh [folder]
# One .txt file for each licence text. The file name is the title in the list. The first line has the crates that use the text,
# then comes an empty line, then the text. Each crate of the daemon is in at least one file.
set -euo pipefail

root=${0:A:h:h}
folder=${1:-$root/Resources/Licences}
target=aarch64-apple-darwin

work=$(/usr/bin/mktemp -d)
trap '/bin/rm -rf -- "${work:?}"' EXIT
# Without these two lines, a signal ends zsh without the line above.
trap 'exit 130' INT
trap 'exit 143' TERM
export RUSTUP_AUTO_INSTALL=0

# cargo reads the pinned compiler from this folder.
cd "$root/daemon"
# The crates in the daemon: the normal dependencies for this target. Build scripts, build tools and macros are not in it.
cargo tree -e normal,no-proc-macro --target $target --prefix none --format '{p}' --locked --offline | sed 's/ (\*)$//' | sort -u \
  >"$work/tree"
cargo metadata --format-version 1 --locked --offline --filter-platform $target >"$work/metadata"

mkdir "$work/new"
python3 - "$root" "$work/tree" "$work/metadata" "$work/new" <<'EOF'
import json, os, re, sys
from collections import Counter, defaultdict

root, tree_path, metadata_path, out = sys.argv[1:]

# The programs of this repo and of the core. Their crates have no licence file of their own, or one of the texts below.
OWN = {
    "Ombra": (["Ombra"], ["ombrad"], os.path.join(root, "LICENSE")),
    "Obscura VPN core": ([], ["obscuravpn-client", "obscuravpn-api"], os.path.join(root, "core/rust/LICENSE")),
}
# The source of this crate has no licence file. Its Cargo.toml says MIT and names this author.
MIT_AUTHORS = {"dispatch": "Steven Sheldon"}
MIT = """MIT License

Copyright (c) {}

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE."""
LICENCE_FILE = re.compile(r"(?i)^(licen[cs]e|copying|copyright|notice|unlicense)")
CHECKOUTS = os.path.join(os.path.realpath(os.environ.get("CARGO_HOME") or os.path.expanduser("~/.cargo")), "git", "checkouts")

def die(message):
    sys.exit(f"licences.zsh: {message}")

def terms(expression):
    """The top-level AND terms of an SPDX expression, each as the list of its words."""
    found, depth = [[]], 0
    for word in re.findall(r"\(|\)|[^\s()]+", expression.replace("/", " OR ")):
        depth += (word == "(") - (word == ")")
        if word == "AND" and depth == 0:
            found.append([])
        else:
            found[-1].append(word)
    return found

def is_apache(package):
    """Apache-2.0 is an option for the full crate. A crate with an AND in brackets always gets its own texts."""
    return all("AND" not in term and re.search(r"Apache-2\.0(?! WITH)", " ".join(term)) for term in terms(package["license"] or ""))

def licence_files(package):
    folder = os.path.realpath(os.path.dirname(package["manifest_path"]))
    if package.get("license_file"):
        return [os.path.join(folder, package["license_file"])]
    # A git dependency can keep its licence at the root of its repository.
    relative = os.path.relpath(folder, CHECKOUTS)
    top = folder if relative.startswith("..") else os.path.join(CHECKOUTS, *relative.split(os.sep)[:2])
    while True:
        names = sorted(n for n in os.listdir(folder) if LICENCE_FILE.match(n) and os.path.isfile(os.path.join(folder, n)))
        if names or folder == top:
            return [os.path.join(folder, n) for n in names]
        folder = os.path.dirname(folder)

def read_text(path):
    with open(path, encoding="utf-8") as file:
        return "\n".join(line.rstrip() for line in file.read().replace("\r\n", "\n").split("\n")).strip("\n")

def base(path):
    return os.path.basename(path)

packages = defaultdict(list)
for package in json.load(open(metadata_path))["packages"]:
    packages[(package["name"], package["version"])].append(package)
crates = []
for line in open(tree_path).read().splitlines():
    name, version = line.split(" ")[:2]
    found = packages[(name, version.removeprefix("v"))]
    if len(found) != 1:
        die(f"{name} {version}: {len(found)} packages in cargo metadata")
    crates.append(found[0])
crates.sort(key=lambda p: (p["name"], p["version"]))
label = lambda package: f"{package['name']} {package['version']}"

# Title: (crates, text).
pages = {}
own = set()
for title, (names, members, path) in OWN.items():
    # Our own version is not in the line. Else each release would change this file.
    names = names + [p["name"] if p["name"] == "ombrad" else label(p) for p in crates if p["name"] in members]
    pages[title] = (names, read_text(path))
    own.update(members)

apache, texts, files = [], Counter(), {}
rest = [package for package in crates if package["name"] not in own]
for package in rest:
    files[label(package)] = found = licence_files(package)
    if is_apache(package):
        apache.append(label(package))
        texts.update(read_text(f) for f in found if "apache" in base(f).lower())
        files[label(package)] = [f for f in found if base(f).upper().startswith("NOTICE")]
    else:
        files[label(package)] = [f for f in found if "apache" not in base(f).lower()]
# The copies differ only in their last lines. The most common one is the text of the Apache Software Foundation.
pages["Apache License 2.0"] = (apache, texts.most_common(1)[0][0])

groups = defaultdict(list)
for package in rest:
    paths = files[label(package)]
    if not paths and package["license"] == "MIT" and package["authors"] == [MIT_AUTHORS.get(package["name"])]:
        groups[MIT.format(package["authors"][0])].append((package["name"], label(package), "LICENSE"))
        continue
    if not paths and label(package) not in apache:
        # Some crates do not package their licence file: use the one of a crate from the same repository.
        donor = next((p for p in rest if package["repository"] and p["repository"] == package["repository"] and files[label(p)]), None)
        if donor is None:
            die(f"{label(package)} ({package['license']}) has no licence file in its source. Add its text by hand")
        paths = files[label(donor)]
    for path in paths:
        groups[read_text(path)].append((package["name"], label(package), base(path)))

for text, users in groups.items():
    names = list(dict.fromkeys(name for name, _, _ in users))
    title = names[0] + (f" and {len(names) - 1} more" if len(names) > 1 else "")
    # A crate with more than one text: the name of the file makes the titles different.
    if sum(users[0][1] in [u[1] for u in other] for other in groups.values()) > 1:
        title += f", {users[0][2]}"
    if title.lower() in (t.lower() for t in pages):
        die(f"two texts have the title {title}")
    pages[title] = ([crate for _, crate, _ in users], text)

listed = {crate for names, _ in pages.values() for crate in names} - {"Ombra", "ombrad"}
missing = {label(p) for p in crates if p["name"] != "ombrad"} ^ listed
if missing:
    die(f"these crates are not in the list one time or more: {sorted(missing)}")
for title, (names, text) in pages.items():
    if not text or not re.fullmatch(r"[A-Za-z0-9 ._,-]+", title):
        die(f"no text or a wrong file name: {title}")
    with open(os.path.join(out, title + ".txt"), "w", encoding="utf-8") as file:
        file.write(", ".join(names) + "\n\n" + text + "\n")
print(f"{len(pages)} licence texts of {len(crates)} crates")
EOF

# An old text goes away, too.
mkdir -p "$folder"
/bin/rm -f -- "$folder"/*.txt(N)
/bin/mv "$work"/new/*.txt "$folder/"
