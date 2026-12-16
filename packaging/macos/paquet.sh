#!/bin/sh
# Fabrique « Papillon PC.app » dans une image disque. Non signé par Apple.
set -eu
cd "$(dirname -- "$0")/../.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
work=target/paquet
app="$work/image/Papillon PC.app"
rm -rf "$work"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$work/papillon.iconset" dist
cp target/release/papillon-pc "$app/Contents/MacOS/"
for size in 16 32 128 256 512; do
    sips -z $size $size packaging/macos/icone-1024.png --out "$work/papillon.iconset/icon_${size}x$size.png" >/dev/null
    double=$((size * 2))
    sips -z $double $double packaging/macos/icone-1024.png --out "$work/papillon.iconset/icon_${size}x$size@2x.png" >/dev/null
done
iconutil -c icns "$work/papillon.iconset" -o "$app/Contents/Resources/papillon.icns"
sed "s/VERSION/$version/" packaging/macos/Info.plist >"$app/Contents/Info.plist"
codesign --force --sign - "$app"
ln -s /Applications "$work/image/Applications"
hdiutil create -volname "Papillon PC" -srcfolder "$work/image" -ov -format UDZO "dist/Papillon-PC-$version-macOS-$(uname -m).dmg"
