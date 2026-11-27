#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# Gift (giftc) one-line installer for Linux and macOS (POSIX sh).
# Verifies SHA-256 against release SHA256SUMS before extracting.
#
# Environment overrides:
#   GIFT_VERSION      Release tag to install (default: v0.1.0)
#   GIFT_REPO         GitHub owner/repo (default: gift-lang/gift)
#   GIFT_INSTALL_DIR  Destination directory (default: $HOME/.local/bin)
#   GIFT_RELEASE_URL  Optional base URL overriding GitHub Releases download path

set -eu

main() {
    version="${GIFT_VERSION:-v0.1.0}"
    case "$version" in
        v*) ;;
        *) version="v${version}" ;;
    esac

    repo="${GIFT_REPO:-gift-lang/gift}"
    install_dir="${GIFT_INSTALL_DIR:-${HOME}/.local/bin}"

    target="$(detect_target)"
    archive="giftc-${version}-${target}.tar.gz"

    if [ -n "${GIFT_RELEASE_URL:-}" ]; then
        base_url="${GIFT_RELEASE_URL%/}"
    else
        base_url="https://github.com/${repo}/releases/download/${version}"
    fi

    archive_url="${base_url}/${archive}"
    sums_url="${base_url}/SHA256SUMS"

    tmp_dir="$(mktemp -d 2>/dev/null || mktemp -d -t giftc-install)"
    trap 'rm -rf "$tmp_dir"' EXIT INT TERM

    printf 'Installing giftc %s (%s)...\n' "$version" "$target"
    download_file "$sums_url" "${tmp_dir}/SHA256SUMS"
    download_file "$archive_url" "${tmp_dir}/${archive}"

    verify_sha256 "${tmp_dir}/SHA256SUMS" "${tmp_dir}/${archive}" "$archive"

    extract_dir="${tmp_dir}/extract"
    mkdir -p "$extract_dir"
    tar -xzf "${tmp_dir}/${archive}" -C "$extract_dir"

    if [ ! -f "${extract_dir}/giftc" ]; then
        die "Archive ${archive} did not contain expected binary 'giftc'."
    fi

    mkdir -p "$install_dir"
    cp "${extract_dir}/giftc" "${install_dir}/giftc"
    chmod 0755 "${install_dir}/giftc"

    printf 'Installed giftc to %s/giftc\n' "$install_dir"
    print_path_guidance "$install_dir"
}

die() {
    printf 'Error: %s\n' "$1" >&2
    exit 1
}

detect_target() {
    os="$(uname -s)"
    arch="$(uname -m)"

    case "$os" in
        Linux)
            case "$arch" in
                x86_64|amd64)
                    printf '%s\n' "x86_64-unknown-linux-gnu"
                    ;;
                aarch64|arm64)
                    printf '%s\n' "aarch64-unknown-linux-gnu"
                    ;;
                *)
                    die "Unsupported Linux architecture: ${arch}. Supported: x86_64, aarch64."
                    ;;
            esac
            ;;
        Darwin)
            case "$arch" in
                arm64|aarch64)
                    printf '%s\n' "aarch64-apple-darwin"
                    ;;
                *)
                    die "Unsupported macOS architecture: ${arch}. Supported: arm64 (Apple Silicon)."
                    ;;
            esac
            ;;
        *)
            die "Unsupported operating system: ${os}. Supported: Linux, macOS (use scripts/install.ps1 on Windows)."
            ;;
    esac
}

download_file() {
    url="$1"
    dest="$2"

    if command -v curl >/dev/null 2>&1; then
        curl --proto '=https' --tlsv1.2 -fsSL "$url" -o "$dest"
    elif command -v wget >/dev/null 2>&1; then
        wget --https-only --secure-protocol=TLSv1_2 -qO "$dest" "$url"
    else
        die "Neither 'curl' nor 'wget' is available. Please install one and retry."
    fi
}

compute_sha256() {
    file_path="$1"

    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$file_path" | awk '{print $1}'
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$file_path" | awk '{print $1}'
    else
        die "Neither 'sha256sum' nor 'shasum' is available to verify archive integrity."
    fi
}

verify_sha256() {
    sums_file="$1"
    archive_path="$2"
    archive_name="$3"

    expected="$(awk -v target="$archive_name" '
        {
            name = $2
            sub(/^\*/, "", name)
            if (name == target) {
                print tolower($1)
                exit
            }
        }
    ' "$sums_file")"

    if [ -z "$expected" ]; then
        die "No SHA-256 entry found for ${archive_name} in SHA256SUMS."
    fi

    actual="$(compute_sha256 "$archive_path" | tr 'A-F' 'a-f')"
    if [ "$actual" != "$expected" ]; then
        die "SHA-256 mismatch for ${archive_name}: expected ${expected}, got ${actual}."
    fi

    printf 'Verified SHA-256 for %s (%s)\n' "$archive_name" "$actual"
}

print_path_guidance() {
    dir="$1"
    case ":${PATH:-}:" in
        *":${dir}:"*)
            printf 'PATH already includes %s. Run `giftc --version` or `giftc doctor` to verify.\n' "$dir"
            ;;
        *)
            printf '\nAdd %s to your PATH:\n' "$dir"
            printf '  export PATH="%s:$PATH"\n\n' "$dir"
            printf 'To persist this, append the line above to ~/.profile, ~/.bashrc, or ~/.zshrc,\n'
            printf 'then restart your shell and run `giftc --version` or `giftc doctor`.\n'
            ;;
    esac
}

main "$@"
