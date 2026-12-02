#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# Gift (giftc, gift-verifier & gift-ops) one-line installer
# for Linux and macOS (POSIX sh).
# Verifies immutable GitHub Release assets and SHA-256 before installing.
#
# Environment overrides:
#   GIFT_VERSION      Release tag (required for a prerelease or mirror; defaults to the latest GitHub release)
#   GIFT_REPO         GitHub owner/repo (default: sec-platform/gift)
#   GIFT_INSTALL_DIR  Destination directory (default: $HOME/.local/bin)
#   GIFT_RELEASE_URL  Optional HTTPS base URL overriding GitHub Releases download path

set -eu

tmp_dir=""
tmp_dst=""

cleanup() {
    rc=$?
    trap - EXIT INT TERM
    if [ -n "${tmp_dst:-}" ]; then
        rm -f "$tmp_dst"
    fi
    if [ -n "${tmp_dir:-}" ]; then
        rm -rf "$tmp_dir"
    fi
    exit "$rc"
}

main() {
    repo="${GIFT_REPO:-sec-platform/gift}"
    validate_repo "$repo"

    version="${GIFT_VERSION:-}"
    if [ -z "${GIFT_RELEASE_URL:-}" ]; then
        command -v gh >/dev/null 2>&1 || die "Install and authenticate GitHub CLI to access $repo."
        if [ -z "$version" ]; then
            version="$(gh release view -R "$repo" --json tagName --jq .tagName)" ||
                die "No accessible published release was found in $repo."
        fi
    elif [ -z "$version" ]; then
        die "Set GIFT_VERSION to the release tag when using GIFT_RELEASE_URL."
    fi
    case "$version" in
        v*) ;;
        *) version="v${version}" ;;
    esac
    validate_version "$version"

    install_dir="${GIFT_INSTALL_DIR:-${HOME}/.local/bin}"
    while [ "$install_dir" != "/" ]; do
        case "$install_dir" in
            */) install_dir="${install_dir%/}" ;;
            *) break ;;
        esac
    done

    target="$(detect_target)"
    archive="gift-${version}-${target}.tar.gz"

    tmp_dir="$(mktemp -d 2>/dev/null || mktemp -d -t gift-install)"
    trap cleanup EXIT
    trap 'exit 130' INT
    trap 'exit 143' TERM

    printf 'Installing giftc, gift-verifier, and gift-ops %s (%s)...\n' "$version" "$target"
    if [ -n "${GIFT_RELEASE_URL:-}" ]; then
        base_url="${GIFT_RELEASE_URL%/}"
        validate_https_url "$base_url"
        download_file "${base_url}/SHA256SUMS" "${tmp_dir}/SHA256SUMS"
        download_file "${base_url}/${archive}" "${tmp_dir}/${archive}"
    else
        gh release download "$version" -R "$repo" -p SHA256SUMS -p "$archive" -D "$tmp_dir"
        gh release verify-asset "$version" "${tmp_dir}/SHA256SUMS" -R "$repo"
        gh release verify-asset "$version" "${tmp_dir}/${archive}" -R "$repo"
    fi

    verify_sha256 "${tmp_dir}/SHA256SUMS" "${tmp_dir}/${archive}" "$archive"
    if [ -n "${GIFT_RELEASE_URL:-}" ]; then
        verify_cosign_if_available "$base_url" "$tmp_dir" "$archive" "$repo" "$version"
    fi

    extract_dir="${tmp_dir}/extract"
    mkdir -p "$extract_dir"
    tar -xzf "${tmp_dir}/${archive}" -C "$extract_dir"

    if [ -L "$install_dir" ]; then
        die "Refusing to install into symlinked directory: ${install_dir}"
    fi
    mkdir -p "$install_dir"

    for bin_name in giftc gift-verifier gift-ops; do
        src_bin="${extract_dir}/${bin_name}"
        dst_bin="${install_dir}/${bin_name}"

        if [ -L "$src_bin" ]; then
            die "Refusing to install symlinked binary '${bin_name}' from archive ${archive}."
        fi
        if [ ! -f "$src_bin" ]; then
            die "Archive ${archive} did not contain expected binary '${bin_name}'."
        fi
        if [ -L "$dst_bin" ]; then
            die "Refusing to overwrite symlink at destination: ${dst_bin}"
        fi

        tmp_dst="$(mktemp "${install_dir}/.${bin_name}.tmp.XXXXXX")"
        cp "$src_bin" "$tmp_dst"
        chmod 0755 "$tmp_dst"
        mv -f "$tmp_dst" "$dst_bin"
        tmp_dst=""
        printf 'Installed %s to %s\n' "$bin_name" "$dst_bin"
    done

    print_path_guidance "$install_dir"
}

die() {
    printf 'Error: %s\n' "$1" >&2
    exit 1
}

contains_newline() {
    nl='
'
    cr="$(printf '\r')"
    case "$1" in
        *"$nl"*|*"$cr"*) return 0 ;;
        *) return 1 ;;
    esac
}

validate_version() {
    ver="$1"
    if contains_newline "$ver"; then
        die "Invalid GIFT_VERSION: newline characters are forbidden."
    fi
    case "$ver" in
        *..*|*/*|*\\*)
            die "Invalid GIFT_VERSION '${ver}': path traversal characters are forbidden."
            ;;
    esac
    if ! printf '%s\n' "$ver" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+([-.][0-9A-Za-z.]+)?$'; then
        die "Invalid GIFT_VERSION '${ver}': expected a SemVer tag such as v1.2.3."
    fi
}

validate_repo() {
    r="$1"
    if contains_newline "$r"; then
        die "Invalid GIFT_REPO: newline characters are forbidden."
    fi
    case "$r" in
        *..*|*\\*)
            die "Invalid GIFT_REPO '${r}': path traversal characters are forbidden."
            ;;
    esac
    if ! printf '%s\n' "$r" | grep -Eq '^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$'; then
        die "Invalid GIFT_REPO '${r}': expected '<owner>/<repo>'."
    fi
}

validate_https_url() {
    u="$1"
    if contains_newline "$u"; then
        die "Invalid GIFT_RELEASE_URL: newline characters are forbidden."
    fi
    case "$u" in
        https://*) ;;
        *)
            die "Invalid GIFT_RELEASE_URL '${u}': must use https://."
            ;;
    esac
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
        curl --proto '=https' --proto-redir '=https' --tlsv1.2 \
            --connect-timeout 30 --max-time 300 -fsSL "$url" -o "$dest"
    elif command -v wget >/dev/null 2>&1; then
        wget --https-only --secure-protocol=TLSv1_2 --timeout=30 --tries=3 -qO "$dest" "$url"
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

verify_cosign_if_available() {
    base_url="$1"
    tmp_dir="$2"
    archive_name="$3"
    repo="$4"
    ver="$5"

    if ! command -v cosign >/dev/null 2>&1; then
        printf 'Note: cosign not found on PATH; skipping optional .sigstore.json bundle verification.\n'
        return 0
    fi

    escaped_repo="$(printf '%s' "$repo" | sed 's/[.[\*^$+?(){}|]/\\&/g')"
    escaped_ver="$(printf '%s' "$ver" | sed 's/[.[\*^$+?(){}|]/\\&/g')"
    cert_identity_re="^https://github\\.com/${escaped_repo}/\\.github/workflows/release\\.yml@refs/tags/${escaped_ver}$"
    oidc_issuer="https://token.actions.githubusercontent.com"

    for artifact in SHA256SUMS "$archive_name"; do
        bundle_name="${artifact}.sigstore.json"
        bundle_path="${tmp_dir}/${bundle_name}"
        download_file "${base_url}/${bundle_name}" "$bundle_path"
        cosign verify-blob \
            --bundle "$bundle_path" \
            --certificate-identity-regexp "$cert_identity_re" \
            --certificate-oidc-issuer "$oidc_issuer" \
            "${tmp_dir}/${artifact}" >/dev/null
        printf 'Verified Cosign bundle for %s\n' "$artifact"
    done
}

print_path_guidance() {
    dir="$1"
    case ":${PATH:-}:" in
        *":${dir}:"*)
            printf 'PATH already includes %s. Run `giftc --version`, `gift-verifier --help`, or `gift-ops --help` to verify.\n' "$dir"
            ;;
        *)
            printf '\nAdd %s to your PATH:\n' "$dir"
            printf '  export PATH="%s:$PATH"\n\n' "$dir"
            printf 'To persist this, append the line above to ~/.profile, ~/.bashrc, or ~/.zshrc,\n'
            printf 'then restart your shell and run `giftc --version`, `gift-verifier --help`, or `gift-ops --help`.\n'
            ;;
    esac
}

main "$@"
