#!/usr/bin/env bash
# Paket Linux / ChromeOS (.deb dan .tar.gz).
#   tools/package-linux.sh <target> <arsitektur-deb>
#   contoh: tools/package-linux.sh x86_64-unknown-linux-gnu amd64
set -euo pipefail
cd "$(dirname "$0")/.."
target="$1"
arch="$2"
ver="$(sed -n 's/^version = "\(.*\)"/\1/p' crates/app/Cargo.toml | head -1)"
bin="${CARGO_TARGET_DIR:-target}/$target/release"
out=dist
root="$(mktemp -d)"
trap 'rm -rf "$root"' EXIT
mkdir -p "$out"

install -Dm755 "$bin/AllInMarkdown" "$root/usr/bin/allinmarkdown"
install -Dm755 "$bin/allinmd-cli" "$root/usr/bin/allinmd-cli"
for f in translate/*.json; do install -Dm644 "$f" "$root/usr/share/allinmarkdown/translate/$(basename "$f")"; done
install -Dm644 crates/app/icon256.png "$root/usr/share/icons/hicolor/256x256/apps/allinmarkdown.png"
install -Dm644 crates/app/icon64.png "$root/usr/share/icons/hicolor/64x64/apps/allinmarkdown.png"
install -Dm644 tools/allinmarkdown.desktop "$root/usr/share/applications/allinmarkdown.desktop"
mkdir -p "$root/usr/share/doc/allinmarkdown"
printf 'AllInMarkdown\nCopyright 2026 Pandu Studio\n' > "$root/usr/share/doc/allinmarkdown/copyright"

# .tar.gz portabel: jalankan bin/allinmarkdown dari folder mana pun
name="AllInMarkdown-$ver-linux-$arch"
stage="$(mktemp -d)"
mkdir -p "$stage/$name/bin" "$stage/$name/share"
cp "$root/usr/bin/"* "$stage/$name/bin/"
cp -r "$root/usr/share/allinmarkdown" "$root/usr/share/applications" "$root/usr/share/icons" "$stage/$name/share/"
tar -C "$stage" -czf "$out/$name.tar.gz" "$name"
rm -rf "$stage"

mkdir -p "$root/DEBIAN"
cat > "$root/DEBIAN/control" <<E
Package: allinmarkdown
Version: $ver
Architecture: $arch
Maintainer: Pandu Studio <piterpicek@users.noreply.github.com>
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Depends: libc6 (>= 2.35), libgcc-s1, libgl1, libegl1, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxrandr2, libxkbcommon0, libxkbcommon-x11-0, xdg-utils
Recommends: zenity | xdg-desktop-portal, fonts-dejavu-core, fonts-noto-cjk
Section: editors
Priority: optional
Description: Native Markdown reader and editor
 Reads and edits Markdown as a finished document, converts PDF to Markdown
 and works as a light text and code editor. 100% offline.
 Idea and development: Pandu Studio.
E
cat > "$root/DEBIAN/postinst" <<'E'
#!/bin/sh
set -e
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q /usr/share/applications || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
E
cp "$root/DEBIAN/postinst" "$root/DEBIAN/postrm"
chmod 755 "$root/DEBIAN/postinst" "$root/DEBIAN/postrm"
dpkg-deb --build --root-owner-group "$root" "$out/allinmarkdown_${ver}_$arch.deb"
ls -la "$out"
