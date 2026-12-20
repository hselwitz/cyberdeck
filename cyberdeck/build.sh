#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PWD/.cyberdeck/bin:$PATH"
mkdir -p .cyberdeck
if [[ ! -x .cyberdeck/bin/bun ]]; then
  npm install --prefix .cyberdeck bun@1.4.4
  mkdir -p .cyberdeck/bin
  ln -s ../node_modules/.bin/bun .cyberdeck/bin/bun
fi
export OPENCODE_RUNE_WINDOW_TITLE=Cyberdeck OPENCODE_RUNE_BUNDLE_ID=dev.cyberdeck.desktop
export OPENCODE_RUNE_URL_SCHEME=cyberdeck OPENCODE_RUNE_VERSION=0.5.0
cli=packages/cli/dist/cli-darwin-arm64/bin/opencode
if [[ ${1:-} != --desktop-only || ! -x $cli ]]; then
  bun install --frozen-lockfile
  (cd packages/cli && OPENCODE_VERSION=2.6.4 bun run build --single --skip-install --skip-web-ui)
fi
# Keep local debug builds small while allowing explicit Cargo overrides.
(
  cd packages/desktop
  export CARGO_INCREMENTAL="${CARGO_INCREMENTAL:-0}"
  export CARGO_PROFILE_DEV_DEBUG="${CARGO_PROFILE_DEV_DEBUG:-0}"
  cargo build --locked -p opencode-desktop
)
app="$PWD/.cyberdeck/Cyberdeck.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" .cyberdeck/Cyberdeck.iconset
res="$app/Contents/Resources"
swift cyberdeck/icon.swift .cyberdeck/Cyberdeck.iconset
# The desktop launcher checks this exact filename before applying its development Dock icon.
iconutil -c icns .cyberdeck/Cyberdeck.iconset -o "$res/icon.icns"
cp -f packages/desktop/target/debug/opencode-desktop "$app/Contents/MacOS/Cyberdeck"
cp -f "$cli" "$res/opencode-cli"
echo 2.6.4 > "$res/opencode-cli.version"
cp LICENSE packages/desktop/apps/desktop/assets/fonts/JetBrainsMono-LICENSE.txt packages/desktop/THIRD_PARTY_NOTICES.md "$res/"
cp packages/desktop/LICENSE "$res/Desktop-LICENSE"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Cyberdeck</string>
<key>CFBundleDisplayName</key><string>Cyberdeck</string>
<key>CFBundleExecutable</key><string>Cyberdeck</string>
<key>CFBundleIdentifier</key><string>$OPENCODE_RUNE_BUNDLE_ID</string>
<key>CFBundleVersion</key><string>$OPENCODE_RUNE_VERSION</string>
<key>CFBundleShortVersionString</key><string>$OPENCODE_RUNE_VERSION</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleIconFile</key><string>icon.icns</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSMicrophoneUsageDescription</key><string>Dictate a prompt in Cyberdeck.</string>
<key>NSCameraUsageDescription</key><string>Scan a server pairing code.</string>
<key>CFBundleURLTypes</key><array><dict><key>CFBundleURLSchemes</key><array><string>cyberdeck</string></array></dict></array>
</dict></plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
echo "$app"
