#!/usr/bin/env bash
set -euo pipefail

# Gift Extreme Binary-Size Release Builder (L1 + L2 + L3 + L4)
# L1: [profile.release] opt-level="z", lto="fat", codegen-units=1, panic="abort", strip="symbols"
# L2: default-features=false surgical dependency pruning across all 5 external-dep Tier-2 crates (16 industrial wheels)
# L3: host-arch default Cranelift (--features cranelift-cross for on-demand 3-arch cross-compiler)
# L4: --gc-sections + post-link ELF section strip + optional nightly build-std + optional UPX

TARGET_DIR="${CARGO_TARGET_DIR:-target}"
EXTRA_RUSTFLAGS="-C link-arg=-Wl,--gc-sections"
BUILD_ARGS=(--release -p giftc -p gift-ops -p gift-verifier)

if [[ "${GIFT_CRANELIFT_CROSS:-0}" == "1" ]]; then
  BUILD_ARGS+=(--features giftc/cranelift-cross)
fi

if [[ "${GIFT_NIGHTLY_BUILD_STD:-0}" == "1" ]]; then
  RUSTFLAGS="${EXTRA_RUSTFLAGS}" cargo +nightly build "${BUILD_ARGS[@]}" \
    -Z build-std=std,panic_abort \
    -Z build-std-features=panic_immediate_abort \
    --target "$(rustc -vV | awk '/host:/ {print $2}')"
else
  RUSTFLAGS="${EXTRA_RUSTFLAGS}" cargo build "${BUILD_ARGS[@]}"
fi

OUT_DIR="${TARGET_DIR}/release"
for bin in giftc gift-ops gift-verifier; do
  if [[ -f "${OUT_DIR}/${bin}" ]]; then
    strip --strip-all --remove-section=.comment --remove-section=.note.gnu.build-id "${OUT_DIR}/${bin}" 2>/dev/null || true
    if command -v upx >/dev/null 2>&1 && [[ "${GIFT_USE_UPX:-0}" == "1" ]]; then
      upx --best --lzma "${OUT_DIR}/${bin}" || true
    fi
  fi
done

ls -lh "${OUT_DIR}/giftc" "${OUT_DIR}/gift-ops" "${OUT_DIR}/gift-verifier"
