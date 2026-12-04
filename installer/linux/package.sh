#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo_root="$(cd "${script_dir}/../.." && pwd)"
binary=""
version=""
output="${repo_root}/dist"

usage() {
    printf '%s\n' 'Usage: bash installer/linux/package.sh --binary PATH --version VERSION [--output DIR]'
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --binary|--version|--output)
            [[ $# -ge 2 ]] || { usage >&2; exit 1; }
            case "$1" in
                --binary) binary="$2" ;;
                --version) version="$2" ;;
                --output) output="$2" ;;
            esac
            shift 2
            ;;
        -h|--help) usage; exit 0 ;;
        *) usage >&2; exit 1 ;;
    esac
done

[[ -n "${binary}" && -f "${binary}" && -x "${binary}" ]] || { echo 'An executable binary is required.' >&2; exit 1; }
[[ "${version}" =~ ^[0-9]+\.[0-9]+\.[0-9]+([+-][0-9A-Za-z.-]+)?$ ]] || { echo 'A valid release version is required.' >&2; exit 1; }
for command in readelf ldd sha256sum tar install sort; do
    command -v "${command}" >/dev/null || { echo "Missing command: ${command}" >&2; exit 1; }
done

header="$(readelf --file-header --wide "${binary}")"
[[ "${header}" == *'Advanced Micro Devices X86-64'* ]] || { echo 'The package requires an x86-64 ELF binary.' >&2; exit 1; }
symbols="$(readelf --version-info --wide "${binary}")"
glibc="$(printf '%s\n' "${symbols}" | grep -oE 'GLIBC_[0-9]+(\.[0-9]+)+' | sed 's/^GLIBC_//' | sort -Vu | tail -n 1)"
[[ -n "${glibc}" ]] || { echo 'Could not determine the binary GLIBC requirement.' >&2; exit 1; }
if [[ "$(printf '%s\n' "${glibc}" '2.35' | sort -V | tail -n 1)" != '2.35' ]]; then
    echo "GLIBC ${glibc} exceeds the Ubuntu 22.04 baseline (2.35)." >&2
    exit 1
fi
glibcxx="$(printf '%s\n' "${symbols}" | grep -oE 'GLIBCXX_[0-9]+(\.[0-9]+)+' | sed 's/^GLIBCXX_//' | sort -Vu | tail -n 1 || true)"
cxxabi="$(printf '%s\n' "${symbols}" | grep -oE 'CXXABI_[0-9]+(\.[0-9]+)+' | sed 's/^CXXABI_//' | sort -Vu | tail -n 1 || true)"
libraries="$(ldd "${binary}" 2>&1)" || { printf '%s\n' "${libraries}" >&2; exit 1; }
if [[ "${libraries}" == *'not found'* ]]; then
    printf '%s\n' "${libraries}" >&2
    exit 1
fi

mkdir -p "${output}"
output="$(cd "${output}" && pwd)"
temp_root="$(cd "${TMPDIR:-/tmp}" && pwd)"
staging="$(mktemp -d "${temp_root}/nodus-linux.XXXXXX")"
cleanup() {
    case "${staging}" in
        "${temp_root}"/nodus-linux.*) rm -rf -- "${staging}" ;;
        *) echo 'Refusing to remove an unexpected staging path.' >&2 ;;
    esac
}
trap cleanup EXIT
package="${staging}/Nodus"
mkdir -p "${package}/licenses"
install -m 755 "${binary}" "${package}/nodus"
install -m 644 "${repo_root}/LICENSE" "${package}/licenses/Nodus-MIT.txt"
cp -R "${repo_root}/resources/licenses/." "${package}/licenses/"
if [[ -d "${repo_root}/assets/fonts" ]]; then
    find "${repo_root}/assets/fonts" -type f \( -iname '*license*' -o -iname '*ofl*' \) -exec cp {} "${package}/licenses/" \;
fi
cat > "${package}/runtime-requirements.txt" <<EOF
Nodus ${version}
Architecture: x86-64
Build baseline: Ubuntu 22.04
Required GLIBC symbol version: ${glibc}
Required GLIBCXX symbol version: ${glibcxx:-none}
Required CXXABI symbol version: ${cxxabi:-none}

Build-environment shared libraries (availability is checked with ldd):
${libraries}
EOF
cat > "${package}/README.txt" <<EOF
Nodus ${version} for Linux x86-64

Extract this archive, open its Nodus directory, and run ./nodus.
The release is built on Ubuntu 22.04 and rejects GLIBC requirements newer
than 2.35. See runtime-requirements.txt for the actual symbol versions.
Other distributions require equivalent shared libraries and a working
Vulkan graphics driver. A graphical X11 or Wayland session is required.

Ubuntu 22.04 runtime dependencies:
  sudo apt install libasound2 libfontconfig1 libglib2.0-0 libssl3 libva2 \\
    libvulkan1 libwayland-client0 libx11-xcb1 libxcb1 libxcb-randr0 \\
    libxcb-xfixes0 libxcb-shape0 libxcb-xkb1 libxkbcommon0 \\
    libxkbcommon-x11-0 libzstd1 libstdc++6

The CI startup smoke test uses Xvfb and Mesa software Vulkan. It does not
establish compatibility with every distribution, display server, or GPU.
Optional Git synchronization requires Git and separately configured credentials.
Your workspace remains a folder of Markdown files. Back up notes before
testing a new release. Report problems through:
https://github.com/ANSHSINGH050404/Nodus/issues/new?template=bug_report.yml
EOF
artifact="Nodus-${version}-Linux-x86_64.tar.gz"
tar -C "${staging}" -czf "${output}/${artifact}" Nodus
(cd "${output}" && sha256sum "${artifact}" > "${artifact}.sha256")
cp "${package}/runtime-requirements.txt" "${output}/${artifact}.requirements.txt"
printf '%s\n' "${output}/${artifact}" "${output}/${artifact}.sha256" "${output}/${artifact}.requirements.txt"
