#!/usr/bin/env bash
set -euo pipefail

install_posh_tui() (
    local destination=$1 repo=RayenBHK/posh-tui asset os cpu tag metadata
    local stage='' url expected actual reported
    trap 'if [[ -n $stage ]]; then rm -rf -- "$stage"; fi' EXIT
    trap 'exit 130' INT
    trap 'exit 143' TERM

    os=$(uname -s)
    cpu=$(uname -m)
    case "$os" in
        Linux) os=linux ;;
        Darwin) os=macos ;;
        *) printf 'Unsupported OS: %s
' "$os" >&2; exit 1 ;;
    esac
    case "$cpu" in
        x86_64) ;;
        aarch64|arm64) cpu=aarch64 ;;
        *) printf 'Unsupported architecture: %s
' "$cpu" >&2; exit 1 ;;
    esac
    asset="posh-tui-$cpu-$os"

    if command -v sha256sum >/dev/null 2>&1; then
        checksum=(sha256sum)
    elif command -v shasum >/dev/null 2>&1; then
        checksum=(shasum -a 256)
    else
        printf 'Install sha256sum or shasum to verify the download.
' >&2
        exit 1
    fi
    local -a curl_args=(-fsSL --connect-timeout 5 --max-time 120)
    metadata=$(curl "${curl_args[@]}" "https://api.github.com/repos/$repo/releases/latest")
    tag=$(printf '%s
' "$metadata" | sed -nE 's/^[[:space:]]*"tag_name":[[:space:]]*"([^"]+)".*$/\1/p')
    if [[ ! $tag =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
        printf 'Could not determine a valid release tag.
' >&2
        exit 1
    fi

    mkdir -p -- "$destination" || exit 1
    stage=$(mktemp -d "$destination/.posh-tui.XXXXXXXX") || exit 1
    url="https://github.com/$repo/releases/download/$tag"
    curl "${curl_args[@]}" "$url/$asset" -o "$stage/$asset" || exit 1
    curl "${curl_args[@]}" "$url/checksums.txt" -o "$stage/checksums.txt" || exit 1
    expected=$(awk -v asset="$asset" '
        $2 == asset || $2 == "*" asset { count++; digest = $1; if (NF != 2) invalid = 1 }
        END { if (count != 1 || invalid || length(digest) != 64 || digest ~ /[^[:xdigit:]]/) exit 1; print tolower(digest) }
    ' "$stage/checksums.txt") || { printf 'Missing or malformed checksum for %s
' "$asset" >&2; exit 1; }
    actual=$("${checksum[@]}" "$stage/$asset") || exit 1
    if [[ ${actual%% *} != "$expected" ]]; then
        printf 'Checksum mismatch for %s
' "$asset" >&2
        exit 1
    fi
    chmod +x "$stage/$asset" || exit 1
    reported=$("$stage/$asset" --version) || exit 1
    if [[ $reported != "posh-tui ${tag#v}" ]]; then
        printf 'Expected posh-tui %s, got %s
' "${tag#v}" "$reported" >&2
        exit 1
    fi
    if [[ -d $destination/posh-tui ]]; then
        printf 'Installation path is a directory: %s/posh-tui
' "$destination" >&2
        exit 1
    fi
    mv -f -- "$stage/$asset" "$destination/posh-tui" || exit 1
    printf 'Installed %s/posh-tui
' "$destination"
    case ":${PATH:-}:" in
        *":$destination:"*) printf 'Run posh-tui to get started.
' ;;
        *) printf 'Add %s to your shell PATH.
' "$destination" ;;
    esac
)

if [[ ${BASH_SOURCE[0]:-} == "$0" || ${BASH_SOURCE[0]:-} == '' ]]; then
    install_posh_tui "$HOME/.local/bin"
fi
