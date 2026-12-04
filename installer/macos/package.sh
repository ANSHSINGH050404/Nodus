#!/usr/bin/env bash
#
# Build Nodus.app and macOS distribution artifacts.
#
# Usage:
#   installer/macos/package.sh --binary target/release/nodus --version 0.2.0
#
# Options:
#   --binary PATH      Mach-O executable to bundle (required)
#   --version VERSION  CFBundleShortVersionString, for example 0.2.0 (required)
#   --output DIR       Artifact directory (default: dist)
#   --identity NAME    Developer ID Application identity (default: env)
#   --no-dmg           Skip DMG creation
#   --no-zip           Skip ZIP creation
#   -h, --help         Show this help
#
# Optional environment:
#   NODUS_MACOS_SIGN_IDENTITY    Developer ID Application identity for codesign
#   NODUS_MACOS_APPLE_ID         Apple ID for notarytool
#   NODUS_MACOS_TEAM_ID          Apple Developer Team ID for notarytool
#   NODUS_MACOS_NOTARY_PASSWORD  App-specific password for notarytool
#
# Without a signing identity the bundle is ad-hoc signed so it can run locally,
# but it is not distributable through Gatekeeper. Without notary credentials the
# script skips notarization. A release workflow should provide both.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"

BINARY=""
VERSION=""
OUTPUT="${ROOT}/dist"
IDENTITY="${NODUS_MACOS_SIGN_IDENTITY:-}"
CREATE_DMG=1
CREATE_ZIP=1

usage() {
    cat <<'EOF'
Build Nodus.app and macOS distribution artifacts.

Usage:
  installer/macos/package.sh --binary target/release/nodus --version 0.2.0

Options:
  --binary PATH      Mach-O executable to bundle (required)
  --version VERSION  CFBundleShortVersionString, for example 0.2.0 (required)
  --output DIR       Artifact directory (default: dist)
  --identity NAME    Developer ID Application identity (default: env)
  --no-dmg           Skip DMG creation
  --no-zip           Skip ZIP creation
  -h, --help         Show this help

Optional environment:
  NODUS_MACOS_SIGN_IDENTITY    Developer ID Application identity for codesign
  NODUS_MACOS_APPLE_ID         Apple ID for notarytool
  NODUS_MACOS_TEAM_ID          Apple Developer Team ID for notarytool
  NODUS_MACOS_NOTARY_PASSWORD  App-specific password for notarytool

Without a signing identity the bundle is ad-hoc signed so it can run locally,
but it is not distributable through Gatekeeper. Without notary credentials the
script skips notarization. A release workflow should provide both.
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --binary)
            BINARY="${2:?--binary requires a path}"
            shift 2
            ;;
        --version)
            VERSION="${2:?--version requires a value}"
            shift 2
            ;;
        --output)
            OUTPUT="${2:?--output requires a directory}"
            shift 2
            ;;
        --identity)
            IDENTITY="${2:?--identity requires a value}"
            shift 2
            ;;
        --no-dmg)
            CREATE_DMG=0
            shift
            ;;
        --no-zip)
            CREATE_ZIP=0
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "error: unknown option: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
done

if [[ "$(uname -s)" != "Darwin" ]]; then
    echo "error: macOS packaging requires Darwin (codesign, ditto, and hdiutil)" >&2
    exit 1
fi

if [[ -z "${BINARY}" ]]; then
    echo "error: --binary is required" >&2
    exit 2
fi
if [[ ! -f "${BINARY}" ]]; then
    echo "error: binary not found: ${BINARY}" >&2
    exit 1
fi
if [[ -z "${VERSION}" ]]; then
    echo "error: --version is required" >&2
    exit 2
fi
if [[ ! "${VERSION}" =~ ^[0-9]+(\.[0-9]+)*$ ]]; then
    echo "error: version must contain only numeric dot-separated components: ${VERSION}" >&2
    exit 2
fi

BINARY="$(cd "$(dirname "${BINARY}")" && pwd)/$(basename "${BINARY}")"
OUTPUT="$(mkdir -p "${OUTPUT}" && cd "${OUTPUT}" && pwd)"

APP="${OUTPUT}/Nodus.app"
INFO_PLIST="${APP}/Contents/Info.plist"

ARCHS="$(lipo -archs "${BINARY}" 2>/dev/null || true)"
if [[ "${ARCHS}" == *arm64* && "${ARCHS}" == *x86_64* ]]; then
    ARCH_LABEL="universal"
elif [[ "${ARCHS}" == *arm64* ]]; then
    ARCH_LABEL="arm64"
elif [[ "${ARCHS}" == *x86_64* ]]; then
    ARCH_LABEL="x86_64"
else
    ARCH_LABEL="unknown"
fi

CLEANUP_PATHS=()
cleanup() {
    local path
    for path in ${CLEANUP_PATHS[@]+"${CLEANUP_PATHS[@]}"}; do
        [[ -n "${path}" ]] && rm -rf "${path}"
    done
}
trap cleanup EXIT

echo "Packaging Nodus ${VERSION} (${ARCH_LABEL})"
echo "  binary: ${BINARY}"
echo "  bundle: ${APP}"

rm -rf "${APP}"
mkdir -p "${APP}/Contents/MacOS" "${APP}/Contents/Resources"

cp "${BINARY}" "${APP}/Contents/MacOS/Nodus"
chmod 755 "${APP}/Contents/MacOS/Nodus"
cp "${SCRIPT_DIR}/Info.plist" "${INFO_PLIST}"
cp "${ROOT}/resources/nodus.icns" "${APP}/Contents/Resources/Nodus.icns"
mkdir -p "${APP}/Contents/Resources/licenses"
cp "${ROOT}/LICENSE" "${APP}/Contents/Resources/licenses/Nodus-MIT.txt"
cp -R "${ROOT}/resources/licenses/." "${APP}/Contents/Resources/licenses/"
printf 'APPL????' > "${APP}/Contents/PkgInfo"

plutil -replace CFBundleShortVersionString -string "${VERSION}" "${INFO_PLIST}"
plutil -replace CFBundleVersion -string "${VERSION}" "${INFO_PLIST}"
plutil -lint "${INFO_PLIST}" >/dev/null

# Stale extended attributes can invalidate signatures.
xattr -cr "${APP}"

if [[ -n "${IDENTITY}" ]]; then
    echo "Signing with: ${IDENTITY}"
    codesign --force --options runtime --timestamp --sign "${IDENTITY}" "${APP}"
    SIGNED=1
else
    echo "warning: no signing identity; creating an ad-hoc signed bundle" >&2
    codesign --force --sign - "${APP}"
    SIGNED=0
fi
codesign --verify --deep --strict --verbose=2 "${APP}"

NOTARY_APPLE_ID="${NODUS_MACOS_APPLE_ID:-}"
NOTARY_TEAM_ID="${NODUS_MACOS_TEAM_ID:-}"
NOTARY_PASSWORD="${NODUS_MACOS_NOTARY_PASSWORD:-}"
NOTARY_VALUES_SET=0
for value in "${NOTARY_APPLE_ID}" "${NOTARY_TEAM_ID}" "${NOTARY_PASSWORD}"; do
    [[ -n "${value}" ]] && NOTARY_VALUES_SET=$((NOTARY_VALUES_SET + 1))
done

NOTARIZED=0
if [[ "${NOTARY_VALUES_SET}" -gt 0 ]]; then
    if [[ "${NOTARY_VALUES_SET}" -ne 3 ]]; then
        echo "error: notarization requires NODUS_MACOS_APPLE_ID, NODUS_MACOS_TEAM_ID, and NODUS_MACOS_NOTARY_PASSWORD" >&2
        exit 1
    fi
    if [[ "${SIGNED}" -ne 1 ]]; then
        echo "error: notarization requires a Developer ID Application signing identity" >&2
        exit 1
    fi

    NOTARY_DIR="$(mktemp -d "${TMPDIR:-/tmp}/nodus-notary.XXXXXX")"
    CLEANUP_PATHS+=("${NOTARY_DIR}")
    NOTARY_ZIP="${NOTARY_DIR}/Nodus.zip"
    echo "Submitting ${APP} for notarization"
    ditto -c -k --keepParent "${APP}" "${NOTARY_ZIP}"
    NOTARY_RESULT="$(xcrun notarytool submit "${NOTARY_ZIP}" \
        --apple-id "${NOTARY_APPLE_ID}" \
        --team-id "${NOTARY_TEAM_ID}" \
        --password "${NOTARY_PASSWORD}" \
        --wait \
        --output-format json)"
    printf '%s\n' "${NOTARY_RESULT}"
    if ! printf '%s\n' "${NOTARY_RESULT}" | grep -Eq '"status"[[:space:]]*:[[:space:]]*"Accepted"'; then
        echo "error: notarization was not accepted" >&2
        exit 1
    fi
    xcrun stapler staple "${APP}"
    xcrun stapler validate "${APP}"
    spctl --assess --type execute --verbose=4 "${APP}"
    NOTARIZED=1
else
    echo "warning: notarization credentials not set; skipping notarization" >&2
fi

ARTIFACTS=()

if [[ "${CREATE_DMG}" -eq 1 ]]; then
    DMG="${OUTPUT}/Nodus-${VERSION}-macOS-${ARCH_LABEL}.dmg"
    STAGING_DIR="$(mktemp -d "${TMPDIR:-/tmp}/nodus-dmg.XXXXXX")"
    CLEANUP_PATHS+=("${STAGING_DIR}")
    ditto "${APP}" "${STAGING_DIR}/Nodus.app"
    ln -s /Applications "${STAGING_DIR}/Applications"
    rm -f "${DMG}"
    hdiutil create -quiet -volname "Nodus ${VERSION}" -srcfolder "${STAGING_DIR}" -ov -format UDZO "${DMG}"
    if [[ "${SIGNED}" -eq 1 ]]; then
        codesign --force --timestamp --sign "${IDENTITY}" "${DMG}"
        codesign --verify "${DMG}"
    fi
    hdiutil verify "${DMG}" >/dev/null
    ARTIFACTS+=("${DMG}")
fi

if [[ "${CREATE_ZIP}" -eq 1 ]]; then
    ZIP="${OUTPUT}/Nodus-${VERSION}-macOS-${ARCH_LABEL}.zip"
    rm -f "${ZIP}"
    ditto -c -k --sequesterRsrc --keepParent "${APP}" "${ZIP}"
    ARTIFACTS+=("${ZIP}")
fi

for artifact in ${ARTIFACTS[@]+"${ARTIFACTS[@]}"}; do
    (cd "${OUTPUT}" && shasum -a 256 "$(basename "${artifact}")" > "$(basename "${artifact}").sha256")
done

echo
if [[ "${NOTARIZED}" -eq 1 ]]; then
    echo "Signed and notarized."
elif [[ "${SIGNED}" -eq 1 ]]; then
    echo "Signed, but not notarized."
else
    echo "Ad-hoc signed only; this build will not pass Gatekeeper on other Macs."
fi
for artifact in ${ARTIFACTS[@]+"${ARTIFACTS[@]}"}; do
    echo "  ${artifact}"
    echo "  ${artifact}.sha256"
done
