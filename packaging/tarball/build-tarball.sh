#!/bin/sh
# Builds the tarball (D-231) from target/release/rustbot-creator and THIRD-PARTY-LICENSES.txt.
# Run it from the repository's root on Ubuntu 22.04, so the program needs only glibc 2.35.
# The AUR package installs it too (D-232). Prints the tarball's path.
set -eu
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
app=io.github.kotoanidev.RustBotCreator
name="rustbot-creator-$version-x86_64-linux"
out="$PWD/target/tarball"
root="$out/$name"

rm -rf -- "${root:?}" "$out/$name.tar.gz"
# A prefix, as under /usr or ~/.local.
install -Dm755 target/release/rustbot-creator "$root/bin/rustbot-creator"
strip --strip-unneeded "$root/bin/rustbot-creator"
install -Dm644 "packaging/linux/$app.desktop" "$root/share/applications/$app.desktop"
install -Dm644 "packaging/linux/$app.metainfo.xml" "$root/share/metainfo/$app.metainfo.xml"
install -Dm644 "packaging/linux/$app.svg" "$root/share/icons/hicolor/scalable/apps/$app.svg"
install -Dm644 -t "$root" LICENSE-MIT LICENSE-APACHE THIRD-PARTY-LICENSES.txt \
    packaging/tarball/INSTALL.txt

tar -C "$out" --owner=0 --group=0 --numeric-owner -czf "$out/$name.tar.gz" "$name"
echo "$out/$name.tar.gz"
