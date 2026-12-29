#!/usr/bin/env bash
# Makes the .deb and the AppImage of a built program:
#
#     packaging/linux/package.sh target/release/rusty-rdc 0.8.0 dist
#
# Needs dpkg-dev, squashfs-tools and curl. build.yml runs it on the oldest Ubuntu we support: a program only runs with
# the C library it was linked with, or a newer one.
set -euo pipefail

program="$(realpath "$1")"
version="$2"
mkdir -p "$3"
out="$(realpath "$3")"
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# The start of an AppImage. It mounts the rest, and needs no library of the system.
RUNTIME_VERSION=20251108
RUNTIME_SHA256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d

# The same files in both, under the folder $1.
files() {
  install -Dm755 "$program" "$1/usr/bin/rusty-rdc"
  strip --strip-unneeded "$1/usr/bin/rusty-rdc"
  install -Dm644 "$here/rusty-rdc.desktop" "$1/usr/share/applications/rusty-rdc.desktop"
  install -Dm644 "$here/rusty-rdc.xml" "$1/usr/share/mime/packages/rusty-rdc.xml"
  for size in 256 512; do
    install -Dm644 "$root/crates/app/assets/icon/rusty-rdc-$size.png" \
      "$1/usr/share/icons/hicolor/${size}x$size/apps/rusty-rdc.png"
  done
  install -Dm644 "$root/crates/app/assets/icon/connection-file.svg" \
    "$1/usr/share/icons/hicolor/scalable/mimetypes/application-x-rrdp.svg"
}

deb() {
  local folder="$work/deb" package="$out/rusty-rdc-$version-linux-x64.deb"
  files "$folder"
  local doc="$folder/usr/share/doc/rusty-rdc"
  install -Dm644 "$root/LICENSE" "$doc/copyright"
  cat "$root/NOTICE" >> "$doc/copyright"
  mkdir -p "$folder/usr/share/man/man1"
  gzip -9n < "$here/rusty-rdc.1" > "$folder/usr/share/man/man1/rusty-rdc.1.gz"
  chmod 644 "$folder/usr/share/man/man1/rusty-rdc.1.gz"

  # What the program is linked with. It opens Vulkan by itself, so that is not in the list.
  mkdir -p "$work/shlibs/debian"
  printf 'Source: rusty-rdc\n\nPackage: rusty-rdc\nArchitecture: amd64\n' > "$work/shlibs/debian/control"
  local libraries
  libraries="$(cd "$work/shlibs" && dpkg-shlibdeps -O "$folder/usr/bin/rusty-rdc" | sed 's/^shlibs:Depends=//')"

  mkdir "$folder/DEBIAN"
  cat > "$folder/DEBIAN/control" <<CONTROL
Package: rusty-rdc
Version: ${version/-/\~}
Architecture: amd64
Maintainer: The RUSTY-RDC contributors <noreply@github.com>
Installed-Size: $(du -sk --exclude DEBIAN "$folder" | cut -f1)
Depends: $libraries, libvulkan1, xdg-utils
Recommends: mesa-vulkan-drivers | vulkan-icd, xdg-desktop-portal, gnome-keyring | org.freedesktop.secrets, xwayland
Section: net
Priority: optional
Homepage: https://github.com/SimplementJohn/RUSTY-RDC
Description: Remote Desktop client for Windows computers
 RUSTY-RDC connects to Windows computers with RDP. It opens .rdp files, keeps
 servers as cards, and shows several sessions with a dock at the edge of the
 screen.
 .
 It is not affiliated with Microsoft.
CONTROL
  (cd "$folder" && find usr -type f -print0 | sort -z | xargs -0 md5sum > DEBIAN/md5sums)
  # The menus and the kinds of files are refreshed by the triggers of the packages that own them.
  dpkg-deb --root-owner-group -Zxz --build "$folder" "$package"
}

app_image() {
  local folder="$work/AppDir" image="$out/rusty-rdc-$version-linux-x64.AppImage"
  files "$folder"
  # Every desktop has the others: they are on the list of the AppImage project of what not to bring along.
  local library
  for library in $(ldd "$folder/usr/bin/rusty-rdc" | awk '{print $3}' | grep -E '/lib(xkbcommon|xkbcommon-x11|xcb-xkb)\.so'); do
    install -Dm644 "$library" "$folder/usr/lib/$(basename "$library")"
  done
  cp "$folder/usr/share/icons/hicolor/256x256/apps/rusty-rdc.png" "$folder/rusty-rdc.png"
  ln -s rusty-rdc.png "$folder/.DirIcon"
  cp "$here/rusty-rdc.desktop" "$folder/rusty-rdc.desktop"
  cat > "$folder/AppRun" <<'RUN'
#!/bin/sh
here="$(dirname "$(readlink -f "$0")")"
# Of the three libraries here, ours are used rather than those of the system.
export LD_LIBRARY_PATH="${LD_LIBRARY_PATH:+$LD_LIBRARY_PATH:}$here/usr/lib"
exec "$here/usr/bin/rusty-rdc" "$@"
RUN
  chmod 755 "$folder/AppRun"
  curl --proto '=https' --tlsv1.2 --retry 5 -fsSL -o "$work/runtime" \
    "https://github.com/AppImage/type2-runtime/releases/download/$RUNTIME_VERSION/runtime-x86_64"
  echo "$RUNTIME_SHA256  $work/runtime" | sha256sum -c -
  mksquashfs "$folder" "$work/files" -root-owned -noappend -comp zstd -Xcompression-level 19 -quiet -no-progress
  cat "$work/runtime" "$work/files" > "$image"
  chmod 755 "$image"
}

deb
app_image
ls -l "$out"
