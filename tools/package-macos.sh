#!/usr/bin/env bash
# Paket macOS: AllInMarkdown.app universal (Intel + Apple Silicon) di dalam .dmg.
# Biner kedua arsitektur harus sudah dibangun.
set -euo pipefail
cd "$(dirname "$0")/.."
ver="$(sed -n 's/^version = "\(.*\)"/\1/p' crates/app/Cargo.toml | head -1)"
t="${CARGO_TARGET_DIR:-target}"
out=dist
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
app="$work/dmg/AllInMarkdown.app/Contents"
mkdir -p "$out" "$app/MacOS" "$app/Resources/translate"
for b in AllInMarkdown allinmd-cli; do
  lipo -create -output "$app/MacOS/$b" "$t/aarch64-apple-darwin/release/$b" "$t/x86_64-apple-darwin/release/$b"
  chmod 755 "$app/MacOS/$b"
done
cp translate/*.json "$app/Resources/translate/"

# .icns dari satu gambar besar
set_="$work/icon.iconset"
mkdir -p "$set_"
for n in 16 32 128 256 512; do
  sips -z $n $n crates/app/icon1024.png --out "$set_/icon_${n}x$n.png" >/dev/null
  sips -z $((n * 2)) $((n * 2)) crates/app/icon1024.png --out "$set_/icon_${n}x$n@2x.png" >/dev/null
done
iconutil -c icns "$set_" -o "$app/Resources/AllInMarkdown.icns"

cat > "$app/Info.plist" <<E
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>AllInMarkdown</string>
  <key>CFBundleDisplayName</key><string>AllInMarkdown</string>
  <key>CFBundleIdentifier</key><string>studio.pandu.allinmarkdown</string>
  <key>CFBundleExecutable</key><string>AllInMarkdown</string>
  <key>CFBundleIconFile</key><string>AllInMarkdown</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$ver</string>
  <key>CFBundleVersion</key><string>$ver</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSHumanReadableCopyright</key><string>© 2026 Pandu Studio</string>
  <key>CFBundleDocumentTypes</key><array>
    <dict>
      <key>CFBundleTypeName</key><string>Markdown document</string>
      <key>CFBundleTypeRole</key><string>Editor</string>
      <key>LSHandlerRank</key><string>Alternate</string>
      <key>LSItemContentTypes</key><array><string>net.daringfireball.markdown</string></array>
      <key>CFBundleTypeExtensions</key><array><string>md</string><string>markdown</string><string>mdown</string><string>mkd</string></array>
    </dict>
    <dict>
      <key>CFBundleTypeName</key><string>Text and PDF</string>
      <key>CFBundleTypeRole</key><string>Editor</string>
      <key>LSHandlerRank</key><string>None</string>
      <key>LSItemContentTypes</key><array><string>public.text</string><string>com.adobe.pdf</string></array>
    </dict>
  </array>
  <key>UTImportedTypeDeclarations</key><array><dict>
    <key>UTTypeIdentifier</key><string>net.daringfireball.markdown</string>
    <key>UTTypeDescription</key><string>Markdown document</string>
    <key>UTTypeConformsTo</key><array><string>public.plain-text</string></array>
    <key>UTTypeTagSpecification</key><dict>
      <key>public.filename-extension</key><array><string>md</string><string>markdown</string><string>mdown</string><string>mkd</string></array>
    </dict>
  </dict></array>
</dict></plist>
E
plutil -lint "$app/Info.plist"
# tanda tangan ad-hoc: wajib agar berjalan di Apple Silicon (bukan notarisasi Apple)
codesign --force --sign - "$app/MacOS/allinmd-cli"
codesign --force --deep --sign - "$work/dmg/AllInMarkdown.app"
codesign --verify --deep --strict "$work/dmg/AllInMarkdown.app"
ln -s /Applications "$work/dmg/Applications"
hdiutil create -quiet -volname "AllInMarkdown $ver" -srcfolder "$work/dmg" -ov -format UDZO "$out/AllInMarkdown-$ver-macos-universal.dmg"
ls -la "$out"
