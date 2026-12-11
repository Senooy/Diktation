#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
export MACOSX_DEPLOYMENT_TARGET=14.0
export CMAKE_OSX_DEPLOYMENT_TARGET=14.0

echo "1/3 → Construction de l'interface unifiée (ui/)…"
pnpm --dir ui install --silent || pnpm --dir ui install
pnpm --dir ui build

MLX_CACHE=$(ls -d target/release/build/*/out/build/_deps/mlx-src 2>/dev/null | head -1 || true)
if [ -n "$MLX_CACHE" ]; then
  export MLX_SRC_DIR="$MLX_CACHE"
fi

echo "2/3 → Compilation du binaire desktop Tauri v2 (release)…"
cargo build --release --locked -p diktation-desktop --features custom-protocol

if [ "$(uname -s)" = "Darwin" ]; then
  echo "3/3 → Assemblage du bundle macOS Diktation.app…"
  APP="$ROOT/Diktation.app"
  rm -rf "$APP"
  mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

  cp target/release/diktation-desktop "$APP/Contents/MacOS/Diktation"
  cp src-tauri/icons/icon.icns "$APP/Contents/Resources/AppIcon.icns"

  # Shaders Metal MLX FP16 dans Contents/Resources (requis par codesign --strict et chargé par MLX)
  METALLIB="target/release/mlx.metallib"
  if [ ! -f "$METALLIB" ]; then
    METALLIB=$(find target/release -name "mlx.metallib" -maxdepth 3 2>/dev/null | head -1 || true)
  fi
  if [ -z "$METALLIB" ] || [ ! -s "$METALLIB" ]; then
    echo "ERREUR : mlx.metallib introuvable dans target/release !" >&2
    exit 1
  fi
  cp "$METALLIB" "$APP/Contents/Resources/mlx.metallib"

  # Helper local Apple Intelligence
  if [ -f llm/main.swift ]; then
    swiftc -O -swift-version 5 -target arm64-apple-macos26.0 llm/main.swift -o "$APP/Contents/MacOS/diktation-llm" 2>/dev/null || true
  fi

  cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>fr</string>
  <key>CFBundleExecutable</key><string>Diktation</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundleIdentifier</key><string>dev.local.diktation</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>Diktation</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSAppleEventsUsageDescription</key><string>Diktation colle le texte dicté dans l'app active.</string>
  <key>NSMicrophoneUsageDescription</key><string>Diktation utilise votre microphone pour la dictée vocale et la prise de notes de réunion en local.</string>
  <key>NSCalendarsUsageDescription</key><string>Diktation affiche vos prochaines réunions dans la section À venir pour préparer vos notes en un clic.</string>
  <key>NSCalendarsFullAccessUsageDescription</key><string>Diktation affiche vos prochaines réunions dans la section À venir pour préparer vos notes en un clic.</string>
  <key>NSScreenCaptureUsageDescription</key><string>Diktation peut capturer l'audio de vos appels pour transcrire localement vos réunions.</string>
</dict>
</plist>
PLIST

  if [ -f app/updates.json ]; then
    python3 - "$APP/Contents/Info.plist" <<'PYPLIST'
import json, plistlib, sys
from pathlib import Path
config = json.loads(Path("app/updates.json").read_text())
p = Path(sys.argv[1])
info = plistlib.loads(p.read_bytes())
info.update(SUFeedURL=config["feed_url"], SUPublicEDKey=config["public_ed_key"],
            SUEnableAutomaticChecks=True, SUAutomaticallyUpdate=True,
            SUScheduledCheckInterval=86400, SUEnableSystemProfiling=False,
            SUVerifyUpdateBeforeExtraction=True, SURequireSignedFeed=True,
            CFBundleDevelopmentRegion="en", CFBundleLocalizations=["en", "fr"])
p.write_bytes(plistlib.dumps(info, sort_keys=False))
PYPLIST
  fi

  IDENTITY=${DIKTATION_SIGN_IDENTITY:-$(security find-identity -v -p codesigning 2>/dev/null | grep "Developer ID Application" | head -1 | sed -E 's/.*"([^"]+)".*/\1/' || true)}
  if [ -n "$IDENTITY" ] && [ "$IDENTITY" != "-" ]; then
    [ -f "$APP/Contents/MacOS/diktation-llm" ] && codesign --force --options runtime --timestamp --entitlements app/Diktation.entitlements --sign "$IDENTITY" --identifier dev.local.diktation.llm "$APP/Contents/MacOS/diktation-llm"
    codesign --force --options runtime --timestamp --entitlements app/Diktation.entitlements --sign "$IDENTITY" --identifier dev.local.diktation "$APP"
    codesign --verify --deep --strict "$APP"
    echo "OK → $APP (signé : $IDENTITY)"
  else
    codesign --force --deep --sign - "$APP"
    echo "OK → $APP (ad-hoc)"
  fi
else
  echo "OK → target/release/diktation-desktop"
fi
