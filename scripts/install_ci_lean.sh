#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
set -euo pipefail

version=v4.4.0
archive=elan-x86_64-unknown-linux-gnu.tar.gz
expected=0e8250aa2be86c7af929ade68db617af9edc8b9ccf6eaf5ece228250d0d032e2
tmp_dir="$(mktemp -d)"
trap 'rm -rf "$tmp_dir"' EXIT

for attempt in 1 2 3; do
    if gh release download "$version" --repo leanprover/elan --pattern "$archive" --dir "$tmp_dir" --clobber; then
        break
    fi
    if [[ "$attempt" == 3 ]]; then
        exit 1
    fi
    sleep "$attempt"
done
printf '%s  %s\n' "$expected" "$tmp_dir/$archive" | sha256sum -c -
tar -xzf "$tmp_dir/$archive" -C "$tmp_dir"
"$tmp_dir/elan-init" -y --default-toolchain "$(tr -d '\r\n' < proofs/lean4/lean-toolchain)"
printf '%s\n' "$HOME/.elan/bin" >> "$GITHUB_PATH"
