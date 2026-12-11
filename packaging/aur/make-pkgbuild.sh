#!/bin/sh
# Prints the PKGBUILD of the AUR package rustbot-creator-bin (D-232), which installs the
# release tarball (D-231):
#   make-pkgbuild.sh <version> <the tarball's sha256>
# The release workflow builds it on Arch, makes its .SRCINFO and pushes both to AUR.
set -eu
version=$1
sha256=$2
cat <<PKGBUILD
# Maintainer: kotoanidev <kotoanidev@users.noreply.github.com>
# Made by packaging/aur/make-pkgbuild.sh in https://github.com/kotoanidev/rustbot-creator

pkgname=rustbot-creator-bin
pkgver=$version
pkgrel=1
pkgdesc='Make Discord bots in Rust without writing code'
arch=('x86_64')
url='https://github.com/kotoanidev/rustbot-creator'
license=('MIT OR Apache-2.0')
# The last five are opened at run time by the graphics stack.
depends=('glibc' 'libgcc' 'libxcb' 'libxkbcommon' 'libxkbcommon-x11'
         'vulkan-icd-loader' 'vulkan-driver' 'libglvnd' 'wayland' 'fontconfig')
optdepends=('gcc: build bots without the app asking to install it')
provides=('rustbot-creator')
conflicts=('rustbot-creator')
# The program is stripped already, and has no debug info to split out.
options=('!strip' '!debug')
_name="rustbot-creator-\$pkgver-x86_64-linux"
source=("\$_name.tar.gz::\$url/releases/download/v\$pkgver/\$_name.tar.gz")
sha256sums=('$sha256')

package() {
  cd "\$_name"
  install -d "\$pkgdir/usr"
  cp -r bin share "\$pkgdir/usr/"
  install -Dm644 -t "\$pkgdir/usr/share/licenses/\$pkgname" \\
    LICENSE-MIT LICENSE-APACHE THIRD-PARTY-LICENSES.txt
}
PKGBUILD
