#!/usr/bin/env bash
set -euo pipefail

BIN_PATH="${1:-target/release/ohv-desktop}"
OUT_DIR="${2:-target/macos-app}"
VERSION="${3:-1.1.0}"
APP_DIR="${OUT_DIR}/OpenHinoVoice.app"

if [[ ! -f "${BIN_PATH}" ]]; then
  echo "error: binary not found: ${BIN_PATH}" >&2
  exit 1
fi

rm -rf "${APP_DIR}"
mkdir -p "${APP_DIR}/Contents/MacOS" "${APP_DIR}/Contents/Resources"

cp "${BIN_PATH}" "${APP_DIR}/Contents/MacOS/ohv-desktop"
chmod +x "${APP_DIR}/Contents/MacOS/ohv-desktop"

cat > "${APP_DIR}/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>ja</string>
  <key>CFBundleDisplayName</key>
  <string>OpenHinoVoice</string>
  <key>CFBundleExecutable</key>
  <string>ohv-desktop</string>
  <key>CFBundleIdentifier</key>
  <string>io.github.openhinovoice.desktop</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>OpenHinoVoice</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundleVersion</key>
  <string>${VERSION}</string>
  <key>LSMinimumSystemVersion</key>
  <string>13.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>NSMicrophoneUsageDescription</key>
  <string>音声入力の認識にマイクを使用します。音声は外部に送信されず、この Mac の中で処理されます。</string>
</dict>
</plist>
EOF

echo "Packaged ${APP_DIR}"
