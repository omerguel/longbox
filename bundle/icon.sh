#!/bin/sh
# Compiles AppIcon.icon after a change in Icon Composer. It needs Xcode. The results are in the
# repository, so a build of the app does not need it.
set -eu
cd "$(dirname "$0")"
out=$(mktemp -d)
trap 'rm -r "$out"' EXIT
xcrun actool AppIcon.icon --compile "$out" --app-icon AppIcon --platform macosx \
    --minimum-deployment-target 14.0 --output-partial-info-plist "$out/info.plist" > /dev/null
cp "$out/Assets.car" "$out/AppIcon.icns" .
"$(xcode-select -p)/../Applications/Icon Composer.app/Contents/Executables/ictool" AppIcon.icon --export-image \
    --output-file ../docs/icon.png --platform macOS --rendition Default --width 256 --height 256 --scale 1 > /dev/null
