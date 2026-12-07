#!/usr/bin/env bash
# Lets the mergecraft package take over from merge-craft, its name up to 0.9.5.
#
#   take-over.sh <deb>   (changes the .deb in place)
#
# cargo-packager can name the package but can't write these fields, so the release workflow adds
# them after packaging. Breaks and Replaces let dpkg put mergecraft's files (/usr/bin/mergecraft…)
# in place of merge-craft's, and the transitional merge-craft package of the apt repository
# (packaging/apt/transitional.sh) moves apt users over with their next upgrade.
set -euo pipefail

deb=${1:?the .deb to change}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

dpkg-deb -R "$deb" "$work/pkg"
control="$work/pkg/DEBIAN/control"
[ "$(sed -n 's/^Package: //p' "$control")" = mergecraft ] || { echo "$deb isn't the mergecraft package" >&2; exit 1; }
grep -q '^Breaks:' "$control" || echo 'Breaks: merge-craft (<< 0.9.6~)' >> "$control"
grep -q '^Replaces:' "$control" || echo 'Replaces: merge-craft (<< 0.9.6~)' >> "$control"
# xz, which every dpkg reads (Ubuntu's own builds default to zstd, which older Debian can't).
dpkg-deb -Zxz --root-owner-group -b "$work/pkg" "$deb" >/dev/null
dpkg-deb -f "$deb" Package Version Breaks Replaces
