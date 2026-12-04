#!/usr/bin/env bash
# Build FixGibberish.app and a drag-to-install .dmg.
#
#   scripts/bundle-macos.sh                 # native arch, ad-hoc signed
#   UNIVERSAL=1 scripts/bundle-macos.sh     # arm64 + x86_64
#   CODESIGN_IDENTITY="Developer ID Application: …" NOTARY_PROFILE=myprofile \
#       UNIVERSAL=1 scripts/bundle-macos.sh # signed + notarized for distribution
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
DIST=dist
APP="$DIST/FixGibberish.app"
IDENTITY="${CODESIGN_IDENTITY:--}"
rm -rf "$APP" "$DIST/dmg" && mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

if [[ "${UNIVERSAL:-0}" == 1 ]]; then
    for t in aarch64-apple-darwin x86_64-apple-darwin; do
        cargo build --release -p fixgibberish --target "$t"
    done
    lipo -create -output "$APP/Contents/MacOS/fixgibberish" \
        target/aarch64-apple-darwin/release/fixgibberish target/x86_64-apple-darwin/release/fixgibberish
else
    cargo build --release -p fixgibberish
    cp target/release/fixgibberish "$APP/Contents/MacOS/fixgibberish"
fi

cp LICENSE.md THIRD_PARTY_LICENSES.md "$APP/Contents/Resources/"
sed "s/__VERSION__/$VERSION/g" packaging/macos/Info.plist > "$APP/Contents/Info.plist"
plutil -lint "$APP/Contents/Info.plist" >/dev/null

# App icon: render once, then let sips/iconutil produce every size.
ICONSET="$DIST/AppIcon.iconset"
rm -rf "$ICONSET" && mkdir -p "$ICONSET"
cargo run -q --release -p fixgibberish --example gen_icon -- "$DIST/icon_1024.png"
for s in 16 32 128 256 512; do
    sips -z $s $s "$DIST/icon_1024.png" --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
    sips -z $((s*2)) $((s*2)) "$DIST/icon_1024.png" --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns"
rm -rf "$ICONSET"

SIGN_ARGS=(--force --options runtime --sign "$IDENTITY")
[[ "$IDENTITY" != "-" ]] && SIGN_ARGS+=(--timestamp)
codesign "${SIGN_ARGS[@]}" "$APP"
codesign --verify --strict "$APP"

mkdir -p "$DIST/dmg" && cp -R "$APP" "$DIST/dmg/" && ln -s /Applications "$DIST/dmg/Applications"
cp LICENSE.md "$DIST/dmg/License.md"
cp packaging/README-macOS.txt "$DIST/dmg/Read Me First.txt"
DMG="$DIST/FixGibberish-macOS.dmg"
rm -f "$DMG"
hdiutil create -quiet -volname "FixGibberish" -srcfolder "$DIST/dmg" -ov -format UDZO "$DMG"
rm -rf "$DIST/dmg"
[[ "$IDENTITY" != "-" ]] && codesign --force --sign "$IDENTITY" --timestamp "$DMG"

if [[ -n "${NOTARY_PROFILE:-}" ]]; then
    xcrun notarytool submit "$DMG" --keychain-profile "$NOTARY_PROFILE" --wait
    xcrun stapler staple "$DMG"
fi

echo "Built $APP and $DMG"
