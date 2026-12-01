#!/bin/bash
# The macOS disk image: optobench.app (the window, with the command line beside it in the
# bundle), a link to Applications and the licences.
#
#   .github/macos/dmg.sh <version> <directory of the binaries> <directory of the texts> <out.dmg>
#
# The bundle is signed ad hoc, which Apple silicon needs to run it at all; it is not
# notarised (that needs an Apple Developer ID).
set -euo pipefail

version="$1"
binaries="$2"
texts="$3"
out="$4"
here="$(cd "$(dirname "$0")" && pwd)"
work="$(mktemp -d)"
# The image is mounted outside the working directory, and only ever unmounted: its
# directory goes with rmdir, which takes nothing that is still mounted.
mount="$(mktemp -d)"
cleanup() {
  for pause in 0 1 2 4; do
    sleep "$pause"
    if ! mount | grep -qF " on $(cd "$mount" && pwd -P) "; then break; fi
    hdiutil detach "$mount" -quiet 2>/dev/null || true
  done
  if mount | grep -qF " on $(cd "$mount" && pwd -P) "; then
    hdiutil detach "$mount" -force -quiet || true
  fi
  rmdir "$mount" || true
  rm -rf "$work"
}
trap cleanup EXIT

image="$work/image"
app="$image/optobench.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$binaries/optobench-ui" "$binaries/optobench" "$app/Contents/MacOS/"

rustc --edition 2024 -O -o "$work/icon" "$here/icon.rs"
mkdir "$work/raw"
"$work/icon" "$work/raw"
python3 "$here/icon.py" "$work/raw" "$work/optobench.iconset"
iconutil --convert icns --output "$app/Contents/Resources/optobench.icns" "$work/optobench.iconset"

cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>optobench</string>
  <key>CFBundleDisplayName</key><string>optobench</string>
  <key>CFBundleIdentifier</key><string>io.github.jurjen-broeke.optobench</string>
  <key>CFBundleExecutable</key><string>optobench-ui</string>
  <key>CFBundleIconFile</key><string>optobench</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app/Contents/MacOS/optobench"
codesign --force --sign - "$app"
codesign --verify --strict --deep "$app"

ln -s /Applications "$image/Applications"
mkdir "$image/Licences"
for text in README.md CHANGELOG.md LICENSE-MIT LICENSE-APACHE ATTRIBUTION.md THIRD-PARTY-LICENSES.txt; do
  cp "$texts/$text" "$image/Licences/"
done
# The image's own volume sometimes stays busy for a moment on CI machines.
for attempt in 1 2 3; do
  hdiutil create -volname "optobench $version" -srcfolder "$image" -fs HFS+ -format UDZO -ov "$out" && break
  [ "$attempt" = 3 ] && exit 1
  sleep 5
done

# What was made: it mounts, and both binaries in it run on both architectures.
hdiutil verify "$out" -quiet
hdiutil attach "$out" -readonly -nobrowse -mountpoint "$mount" -quiet
inside="$mount/optobench.app/Contents/MacOS"
for bin in optobench optobench-ui; do
  archs="$(lipo -archs "$inside/$bin")"
  echo "$bin: $archs"
  case "$archs" in *arm64*) ;; *) echo "::error::$bin has no arm64"; exit 1 ;; esac
  case "$archs" in *x86_64*) ;; *) echo "::error::$bin has no x86_64"; exit 1 ;; esac
done
"$inside/optobench" version
codesign --verify --strict --deep "$mount/optobench.app"
