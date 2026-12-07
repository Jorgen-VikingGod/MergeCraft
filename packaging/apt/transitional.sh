#!/usr/bin/env bash
# Builds the transitional merge-craft package: the package's name up to 0.9.5. It holds nothing and
# depends on mergecraft, so `apt upgrade` installs mergecraft for everyone who has merge-craft, and
# mergecraft then takes over its files (packaging/deb/take-over.sh). It can be removed afterwards.
#
#   transitional.sh <version> <out-dir>   → <out-dir>/merge-craft_<version>_amd64.deb
set -euo pipefail

version=${1:?version, like 0.9.6}
out=${2:?folder for the .deb}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

mkdir -p "$work/pkg/DEBIAN" "$out"
cat > "$work/pkg/DEBIAN/control" <<CONTROL
Package: merge-craft
Version: $version
Architecture: amd64
Maintainer: Jürgen Könnemann
Depends: mergecraft (>= $version)
Section: oldlibs
Priority: optional
Homepage: https://github.com/Jorgen-VikingGod/MergeCraft
Description: transitional package for mergecraft
 MergeCraft's package is now called mergecraft. This package moves an
 installation over to it, and can be removed afterwards.
CONTROL
dpkg-deb -Zxz --root-owner-group -b "$work/pkg" "$out/merge-craft_${version}_amd64.deb" >/dev/null
echo "$out/merge-craft_${version}_amd64.deb"
