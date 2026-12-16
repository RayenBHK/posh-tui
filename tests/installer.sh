#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
source ./install.sh

fixture=$(mktemp -d)
trap 'rm -rf -- "$fixture"' EXIT
# Use the same executable that the release rehearsal will package when supplied.
if [[ $# == 1 ]]; then
    cp "$1" "$fixture/binary"
else
    printf '#!/bin/bash\nprintf "posh-tui 0.4.2\\n"\n' > "$fixture/binary"
fi
fixture_tag=v0.4.2
if [[ $# == 1 ]]; then
    fixture_tag="v$("$1" --version | cut -d' ' -f2)"
fi
if command -v sha256sum >/dev/null; then
    digest=$(sha256sum "$fixture/binary")
else
    digest=$(shasum -a 256 "$fixture/binary")
fi
digest=$(printf '%s\n' "$digest" | cut -d' ' -f1)
destination="$fixture/install bin"
mkdir -p "$destination"
uname() {
    case $1 in -s) printf '%s\n' "$mock_os";; -m) printf '%s\n' "$mock_cpu";; esac
}
curl() {
    [[ $1 == -fsSL && $2 == --connect-timeout && $4 == --max-time ]] || return 99
    local url=$6
    printf '%s\n' "$url" >> "$fixture/requests"
    case "$url" in
        https://api.github.com/repos/RayenBHK/posh-tui/releases/latest)
            printf '{\n  "tag_name": "%s"\n}\n' "$fixture_tag" ;;
        "https://github.com/RayenBHK/posh-tui/releases/download/$fixture_tag/$fixture_asset")
            cp "$fixture/binary" "$8"
            case $scenario in bad_binary) printf 'bad\n' >> "$8";; interrupted) return 18;; esac ;;
        "https://github.com/RayenBHK/posh-tui/releases/download/$fixture_tag/checksums.txt")
            case $scenario in
                missing) printf '%s  unrelated\n' "$digest" > "$8" ;;
                duplicate) printf '%s  %s\n%s  %s\n' "$digest" "$fixture_asset" "$digest" "$fixture_asset" > "$8" ;;
                malformed) printf 'no-digest  %s\n' "$asset" > "$8" ;;
                *) printf '%s  %s\n' "$digest" "$fixture_asset" > "$8" ;;
            esac ;;
        *) printf 'Unexpected URL %s\n' "$url" >&2; return 22 ;;
    esac
}
scenario=ok
while read -r mock_os mock_cpu fixture_asset; do
    grep -Fq "artifact: $fixture_asset" .github/workflows/release.yml
    install_posh_tui "$destination"
    cmp "$fixture/binary" "$destination/posh-tui"
done <<'TARGETS'
Linux x86_64 posh-tui-x86_64-linux
Linux aarch64 posh-tui-aarch64-linux
Linux arm64 posh-tui-aarch64-linux
Darwin x86_64 posh-tui-x86_64-macos
Darwin arm64 posh-tui-aarch64-macos
Darwin aarch64 posh-tui-aarch64-macos
TARGETS

printf prior > "$fixture/prior"
cp "$fixture/prior" "$destination/replacement"
mv -f "$destination/replacement" "$destination/posh-tui"
for scenario in bad_binary interrupted missing duplicate malformed; do
    set +e
    (set -e; install_posh_tui "$destination") > "$fixture/output" 2>&1
    status=$?
    set -e
    if [[ $status == 0 ]]; then
        printf 'Installation unexpectedly succeeded for %s\n' "$scenario" >&2
        exit 1
    fi
    cmp "$fixture/prior" "$destination/posh-tui"
    [[ -z $(find "$destination" -name '.posh-tui.*' -print) ]]
done
saved_tag=$fixture_tag
fixture_tag=v999.0.0
if install_posh_tui "$destination" >/dev/null 2>&1; then exit 1; fi
cmp "$fixture/prior" "$destination/posh-tui"
fixture_tag=$saved_tag
function command() {
    if [[ $* == '-v sha256sum' || $* == '-v shasum' ]]; then return 1; fi
    builtin command "$@"
}
if install_posh_tui "$destination" >/dev/null 2>&1; then exit 1; fi
unset -f command
cmp "$fixture/prior" "$destination/posh-tui"
mock_os=FreeBSD
if install_posh_tui "$destination"; then exit 1; fi
mock_os=Linux
mock_cpu=i686
if install_posh_tui "$destination"; then exit 1; fi
printf 'Installer fixtures passed\n'
