#!/usr/bin/env bash
# Points the Flatpak manifest at a release: ./update.sh 1.0.0
set -euo pipefail
version="${1:?usage: update.sh <version>}"
here="$(cd "$(dirname "$0")" && pwd)"
url="https://github.com/aarush-io/melo-desktop/releases/download/v${version}/Melo_${version}_amd64.deb"
sum="$(curl -fsSL "$url" | sha256sum | cut -d' ' -f1)"
sed -i -E \
  -e "s#^(\s+url: ).*\.deb\$#\1${url}#" \
  -e "s#^(\s+sha256: ).*\$#\1${sum}#" \
  "$here/in.melo.Melo.yml"
echo "Manifest now builds Melo ${version} (${sum})."
