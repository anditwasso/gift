#!/usr/bin/env bash
set -euo pipefail


# ==============================================================================
# Gift v2.7 安全验证与一键打包流水线（沙盒防崩铁律版）
# ==============================================================================


# 铁律 1：锁定单核编译、单线程测试、关闭 debuginfo 并使用 bfd 链接器防 OOM
export CARGO_BUILD_JOBS=1
export RUST_TEST_THREADS=1
export RUSTFLAGS="-C debuginfo=0 -C link-arg=-fuse-ld=bfd"
export CARGO_INCREMENTAL=0


REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${REPO_ROOT}"


STAMP="$(date +%Y%m%d_%H%M%S)"
DIST_DIR="${REPO_ROOT}/dist"
ZIP_NAME="gift_v27_clean_snapshot_${STAMP}.zip"
ZIP_PATH="${DIST_DIR}/${ZIP_NAME}"
MIN_FREE_KB=$((2 * 1024 * 1024)) # 至少保留 2 GiB 可用磁盘


log() {
  printf '[%s] %s\n' "$(date +%H:%M:%S)" "$*"
}


# ------------------------------------------------------------------------------
# Step 1: 先执行 df -h 磁盘与内存巡检
# ------------------------------------------------------------------------------
log "Step 1/5: 巡检沙盒磁盘与内存资源 (df -h)..."
df -h "${REPO_ROOT}"
if command -v free >/dev/null 2>&1; then
  free -h
fi


AVAIL_KB="$(df -Pk "${REPO_ROOT}" | awk 'NR==2 {print $4}')"
if [[ "${AVAIL_KB}" -lt "${MIN_FREE_KB}" ]]; then
  echo "错误：可用磁盘空间不足 (${AVAIL_KB} KiB < ${MIN_FREE_KB} KiB)，中止流水线以防沙盒崩溃。" >&2
  exit 1
fi


# ------------------------------------------------------------------------------
# Step 2: 零 unsafe 静态审计门禁
# ------------------------------------------------------------------------------
log "Step 2/5: 执行零 unsafe 静态审计..."
if grep -rn --include='*.rs' -E '(^|[^a-zA-Z0-9_])unsafe\s*(\{|fn|impl|trait)' \
  crates/gift-kernel-checker/src/wire_codecs.rs \
  crates/gift-cli/tests/gate65_to_gate72_v28_e2e.rs; then
  echo "错误：在门禁或 Wire 编解码器中检测到违禁 unsafe 代码！" >&2
  exit 1
fi
log "零 unsafe 审计通过。"


# ------------------------------------------------------------------------------
# Step 3: 先打干净 ZIP 快照（排除 target/.git/dist），再进入重负载测试
# ------------------------------------------------------------------------------
log "Step 3/5: 生成干净源码 ZIP 快照 -> ${ZIP_PATH}"
mkdir -p "${DIST_DIR}"
rm -f "${ZIP_PATH}" "${ZIP_PATH}.sha256"


if command -v zip >/dev/null 2>&1; then
  zip -rq "${ZIP_PATH}" . \
    -x "target/*" ".git/*" "dist/*" "*.swp" "*.tmp" ".DS_Store"
else
  python3 - "${REPO_ROOT}" "${ZIP_PATH}" <<'PYEOF'
import os, sys, zipfile
root, out_zip = sys.argv[1], sys.argv[2]
exclude_dirs = {"target", ".git", "dist", "__pycache__"}
with zipfile.ZipFile(out_zip, "w", compression=zipfile.ZIP_DEFLATED) as zf:
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames[:] = sorted(d for d in dirnames if d not in exclude_dirs)
        for fn in sorted(filenames):
            if fn.endswith((".swp", ".tmp")) or fn == ".DS_Store":
                continue
            full = os.path.join(dirpath, fn)
            rel = os.path.relpath(full, root)
            zf.write(full, rel)
PYEOF
fi


if command -v sha256sum >/dev/null 2>&1; then
  sha256sum "${ZIP_PATH}" > "${ZIP_PATH}.sha256"
  log "ZIP SHA-256: $(cat "${ZIP_PATH}.sha256")"
fi


# ------------------------------------------------------------------------------
# Step 4: 串行执行 Wire 协议编解码器测试与 gate65–gate72 端到端门禁
# ------------------------------------------------------------------------------
log "Step 4/5: 串行运行 wire_codecs 单元测试..."
cargo test -p gift-kernel-checker --lib wire_codecs -- --test-threads=1 --nocapture


log "Step 4/5: 串行运行 gate65–gate72 完整端到端门禁..."
cargo test -p gift-cli --test gate65_to_gate72_v28_e2e -- --test-threads=1 --nocapture


# ------------------------------------------------------------------------------
# Step 5: 收尾巡检与产物报告
# ------------------------------------------------------------------------------
log "Step 5/5: 验证完成，复核磁盘余量..."
df -h "${REPO_ROOT}"
log "全部门禁 (wire_codecs + gate65..gate72) 通过，干净快照已就绪：${ZIP_PATH}"