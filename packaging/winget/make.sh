#!/usr/bin/env bash
# Writes the winget manifests for a release: ./make.sh 1.0.0
# The installer must already be on the release, which must be public. Send the folder it
# prints to microsoft/winget-pkgs as a pull request (or use `wingetcreate submit`).
set -euo pipefail
version="${1:?usage: make.sh <version>}"
here="$(cd "$(dirname "$0")" && pwd)"
id="Aarush.Melo"
url="https://github.com/aarush-io/melo-desktop/releases/download/v${version}/Melo_${version}_x64-setup.exe"
sum="$(curl -fsSL "$url" | sha256sum | cut -d' ' -f1 | tr 'a-f' 'A-F')"
out="$here/manifests/a/Aarush/Melo/$version"
mkdir -p "$out"
schema="1.10.0"

cat > "$out/$id.yaml" <<YAML
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.version.$schema.schema.json
PackageIdentifier: $id
PackageVersion: $version
DefaultLocale: en-US
ManifestType: version
ManifestVersion: $schema
YAML

cat > "$out/$id.installer.yaml" <<YAML
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.installer.$schema.schema.json
PackageIdentifier: $id
PackageVersion: $version
InstallerType: nullsoft
Scope: user
InstallModes:
  - interactive
  - silent
UpgradeBehavior: install
Protocols:
  - melo
ReleaseDate: $(date -u +%Y-%m-%d)
Installers:
  - Architecture: x64
    InstallerUrl: $url
    InstallerSha256: $sum
ManifestType: installer
ManifestVersion: $schema
YAML

cat > "$out/$id.locale.en-US.yaml" <<YAML
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.defaultLocale.$schema.schema.json
PackageIdentifier: $id
PackageVersion: $version
PackageLocale: en-US
Publisher: Aarush
PublisherUrl: https://github.com/aarush-io
PackageName: Melo
PackageUrl: https://github.com/aarush-io/melo-desktop
License: GPL-3.0-only
LicenseUrl: https://github.com/aarush-io/melo-desktop/blob/main/LICENSE
ShortDescription: Play YouTube Music, Spotify and your own files in one player.
Description: Melo is a music player for your own files, YouTube Music and Spotify, with synced lyrics, an equalizer, downloads for offline listening and Melo Together for listening with friends.
Moniker: melo
Tags:
  - music
  - music-player
  - youtube-music
  - spotify
  - lyrics
ReleaseNotesUrl: https://github.com/aarush-io/melo-desktop/releases/tag/v$version
ManifestType: defaultLocale
ManifestVersion: $schema
YAML

echo "Wrote $out"
