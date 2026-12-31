#!/bin/sh
# Puts libaw and libaw-arena beside this checkout, at the commits the proven program is built from
# (program/VERSIONS). Run it once, then build the kit: README.md.
set -eu
cd "$(dirname "$0")"
versions=$PWD/program/VERSIONS
cd ../../..
for repo in libaw libaw-arena; do
  want=$(sed -n "s/^$repo //p" "$versions")
  if [ ! -d $repo ]; then
    git clone --quiet https://github.com/collinjackson/$repo
    git -C $repo checkout --quiet "$want"
  fi
  have=$(git -C $repo rev-parse HEAD)
  [ "$have" = "$want" ] || { echo "$PWD/$repo is at $have, and the kit needs $want. Use another parent directory." >&2; exit 1; }
  echo "$repo $have"
done
