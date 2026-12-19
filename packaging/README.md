# Packaging

The release workflow builds the Windows installer, the macOS app and the Linux deb, rpm
and AppImage for each `v*` tag. Two stores take those builds from the release:

- **Flatpak** (`flatpak/`): `flatpak/update.sh 1.0.0` points the manifest at that
  release's .deb and its checksum. Build and install it locally with
  `flatpak-builder --user --install --force-clean build flatpak/in.melo.Melo.yml`.
  For Flathub, the manifest and `linux/in.melo.Melo.metainfo.xml` go in a new
  `flathub/in.melo.Melo` repository through Flathub's submission pull request.
- **winget** (`winget/`): `winget/make.sh 1.0.0` writes the three manifests for that
  release's installer. Check them with `winget validate <folder>` and
  `winget install --manifest <folder>`, then send the folder to `microsoft/winget-pkgs`.

Both need the release to be public, because they download the files from it.

Only the AppImage, the Windows installer and the macOS app update themselves. The deb,
rpm, Flatpak and winget copies get new versions from their package manager.
