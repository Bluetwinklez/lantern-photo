#!/usr/bin/env bash
# Modified from upstream by Bluetwinklez (renamed for Lantern); see NOTICE.
# Stage the Lantern Photo Nightly-only handoff for the Arch packager.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
source_tree="$1"
work="$2"
destination="$3"
basename="$4"
stage="$work/$basename"

mkdir -p "$work"
cp -R "$source_tree" "$stage"
mkdir "$stage/bin/.lantern-photo-nightly"
mv "$stage/bin/lantern-photo" "$stage/bin/.lantern-photo-nightly/lantern-photo"
cp "$here/nightly-arch-launch.sh" "$stage/bin/lantern-photo"
chmod 755 "$stage/bin/lantern-photo"
tar -C "$work" -czf "$destination/$basename.tar.gz" "$basename"
echo "wrote $destination/$basename.tar.gz"
