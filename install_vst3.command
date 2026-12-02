#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
PLUGIN_NAME="QIVI 6176.vst3"
CRATE_NAME="qivi_6176"

FORCE_BUILD=0
SYSTEM_INSTALL=0

for arg in "$@"; do
    case "$arg" in
        --build)
            FORCE_BUILD=1
            ;;
        --system)
            SYSTEM_INSTALL=1
            ;;
        *)
            echo "Unknown option: $arg"
            echo "Usage: $(basename "$0") [--build] [--system]"
            exit 1
            ;;
    esac
done

SOURCE_BUNDLE=""

if [[ "$FORCE_BUILD" -eq 1 ]]; then
    if [[ ! -f "$SCRIPT_DIR/Cargo.toml" ]]; then
        echo "Error / Loi: Cargo.toml not found in $SCRIPT_DIR (cannot --build)."
        exit 1
    fi
    echo "Building $PLUGIN_NAME (release)..."
    (cd "$SCRIPT_DIR" && cargo xtask bundle "$CRATE_NAME" --release)
    SOURCE_BUNDLE="$SCRIPT_DIR/target/bundled/$PLUGIN_NAME"
elif [[ -d "$SCRIPT_DIR/$PLUGIN_NAME" ]]; then
    SOURCE_BUNDLE="$SCRIPT_DIR/$PLUGIN_NAME"
elif [[ -d "$SCRIPT_DIR/target/bundled/$PLUGIN_NAME" ]]; then
    SOURCE_BUNDLE="$SCRIPT_DIR/target/bundled/$PLUGIN_NAME"
elif [[ -f "$SCRIPT_DIR/Cargo.toml" ]]; then
    echo "Bundle not found yet. Building $PLUGIN_NAME (release)..."
    (cd "$SCRIPT_DIR" && cargo xtask bundle "$CRATE_NAME" --release)
    SOURCE_BUNDLE="$SCRIPT_DIR/target/bundled/$PLUGIN_NAME"
else
    echo "Error / Loi: Could not find '$PLUGIN_NAME' next to this script or in target/bundled/."
    exit 1
fi

if [[ ! -d "$SOURCE_BUNDLE" ]]; then
    echo "Error / Loi: Expected VST3 bundle not found at: $SOURCE_BUNDLE"
    exit 1
fi

if [[ "$SYSTEM_INSTALL" -eq 1 ]]; then
    TARGET_DIR="/Library/Audio/Plug-Ins/VST3"
    SUDO_CMD="sudo"
else
    TARGET_DIR="$HOME/Library/Audio/Plug-Ins/VST3"
    SUDO_CMD=""
fi

TARGET_BUNDLE="$TARGET_DIR/$PLUGIN_NAME"

echo "Installing: $SOURCE_BUNDLE"
echo "Target    : $TARGET_BUNDLE"

$SUDO_CMD mkdir -p "$TARGET_DIR"
$SUDO_CMD rm -rf "$TARGET_BUNDLE"
$SUDO_CMD cp -R "$SOURCE_BUNDLE" "$TARGET_BUNDLE"

# Strip Gatekeeper quarantine flags and verify/apply ad-hoc signature so macOS DAWs load cleanly.
$SUDO_CMD xattr -cr "$TARGET_BUNDLE"
if ! codesign --verify --deep "$TARGET_BUNDLE" 2>/dev/null; then
    echo "Applying ad-hoc codesign to $TARGET_BUNDLE..."
    $SUDO_CMD codesign --force --deep --sign - "$TARGET_BUNDLE"
fi

echo ""
echo "================================================================="
echo "Da cai dat thanh cong / Successfully installed:"
echo "  $TARGET_BUNDLE"
echo "Vui long khoi dong lai hoac rescan VST3 trong DAW cua ban."
echo "Please restart or rescan VST3 plug-ins in your DAW."
echo "================================================================="
