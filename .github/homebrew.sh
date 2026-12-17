#!/bin/sh
# Packs a release for Homebrew. Usage, from the top of the repo, with
# Undertone.app and Undertone.zip in FOLDER: .github/homebrew.sh 1.2.3 FOLDER
#
# It makes a bottle, Homebrew's format for prebuilt packages. Without one,
# Homebrew wants up-to-date developer tools even when nothing needs building.
# It also makes a copy of the formula that installs this version.
set -eu
version=$1
folder=$2
releases=https://github.com/ChefControl/undertone/releases/download

keg=$(mktemp -d)
trap 'rm -rf "$keg"' EXIT
mkdir -p "$keg/undertone/$version/bin"
cp "$folder/Undertone.app/Contents/MacOS/undertone" "$keg/undertone/$version/bin/"
cp README.md LICENSE-MIT LICENSE-APACHE "$keg/undertone/$version/"

# The app is universal, so one bottle fits all Macs.
bottle=$folder/undertone-$version.all.bottle.tar.gz
COPYFILE_DISABLE=1 tar -czf "$bottle" -C "$keg" undertone

sum() { shasum -a 256 "$1" | cut -d ' ' -f 1; }
sed -E \
  -e "s|$releases/v[0-9.]+|$releases/v$version|" \
  -e "s|^  sha256 \"[^\"]*\"|  sha256 \"$(sum "$folder/Undertone.zip")\"|" \
  -e "s|all: \"[^\"]*\"|all: \"$(sum "$bottle")\"|" \
  Formula/undertone.rb > "$folder/undertone.rb"
