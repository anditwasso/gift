#!/usr/bin/env bash
set -euo pipefail


# 遗留 TypeScript 控制面物理隔离脚本（清单 #4）
# 功能：
# 1. 将根目录 src/、tests/、package.json、tools/documentation/ 隔离至 legacy/sec-ts-control-plane/
# 2. 幂等更新 .gitignore 隔离区规则
# 3. 原子生成 BOUNDARY_MANIFEST.json（含路径映射与 SHA-256 校验和）
# 4. 执行根目录整洁度门禁校验


DRY_RUN=0
REPO_ROOT=""


while [[ $# -gt 0 ]]; do
  case "$1" in
    --dry-run)
      DRY_RUN=1
      shift
      ;;
    --repo-root)
      REPO_ROOT="${2:?--repo-root 需要目录路径}"
      shift 2
      ;;
    -h|--help)
      echo "用法: $0 [--dry-run] [--repo-root <path>]"
      exit 0
      ;;
    *)
      echo "未知参数: $1" >&2
      exit 2
      ;;
  esac
done


if [[ -z "$REPO_ROOT" ]]; then
  if git rev-parse --show-toplevel >/dev/null 2>&1; then
    REPO_ROOT="$(git rev-parse --show-toplevel)"
  else
    REPO_ROOT="$(pwd)"
  fi
fi


cd "$REPO_ROOT"


LEGACY_DIR="legacy/sec-ts-control-plane"
MANIFEST_FILE="BOUNDARY_MANIFEST.json"
GITIGNORE_FILE=".gitignore"


# 待物理隔离的遗留 TS 控制面路径列表
LEGACY_TARGETS=(
  "src"
  "tests"
  "package.json"
  "tools/documentation"
)


sha256_path() {
  local target="$1"
  if command -v sha256sum >/dev/null 2>&1; then
    if [[ -f "$target" ]]; then
      sha256sum "$target" | awk '{print $1}'
    elif [[ -d "$target" ]]; then
      (cd "$target" && find . -type f | LC_ALL=C sort | xargs -r sha256sum | sha256sum | awk '{print $1}')
    else
      echo "absent"
    fi
  else
    if [[ -f "$target" ]]; then
      shasum -a 256 "$target" | awk '{print $1}'
    elif [[ -d "$target" ]]; then
      (cd "$target" && find . -type f | LC_ALL=C sort | xargs -r shasum -a 256 | shasum -a 256 | awk '{print $1}')
    else
      echo "absent"
    fi
  fi
}


is_git_tracked() {
  git rev-parse --is-inside-work-tree >/dev/null 2>&1 && git ls-files --error-unmatch "$1" >/dev/null 2>&1
}


echo "[gift-ops] 仓库根目录: $REPO_ROOT"
echo "[gift-ops] 目标隔离目录: $LEGACY_DIR (dry_run=$DRY_RUN)"


if [[ "$DRY_RUN" -eq 0 ]]; then
  mkdir -p "$LEGACY_DIR"
fi


declare -a MANIFEST_ENTRIES=()


for rel in "${LEGACY_TARGETS[@]}"; do
  dest="${LEGACY_DIR}/${rel}"
  status="absent"


  if [[ -e "$rel" ]]; then
    if [[ -e "$dest" ]]; then
      echo "[ERROR] 目标路径已存在，拒绝覆盖: $dest" >&2
      exit 1
    fi
    if [[ "$DRY_RUN" -eq 1 ]]; then
      echo "[DRY-RUN] 将迁移: $rel -> $dest"
      status="would_migrate"
    else
      mkdir -p "$(dirname "$dest")"
      if is_git_tracked "$rel"; then
        git mv "$rel" "$dest"
      else
        mv "$rel" "$dest"
      fi
      echo "[OK] 已隔离: $rel -> $dest"
      status="migrated"
    fi
  elif [[ -e "$dest" ]]; then
    echo "[SKIP] 已在隔离区中: $dest"
    status="already_isolated"
  else
    echo "[WARN] 根目录与隔离区均未发现: $rel"
    status="absent"
  fi


  digest="dry_run"
  if [[ "$DRY_RUN" -eq 0 && -e "$dest" ]]; then
    digest="$(sha256_path "$dest")"
  fi
  MANIFEST_ENTRIES+=("    {\"legacy_source\": \"${rel}\", \"isolated_path\": \"${dest}\", \"status\": \"${status}\", \"sha256\": \"${digest}\"}")
done


# 清理空的 tools/ 目录（若仅包含 documentation）
if [[ "$DRY_RUN" -eq 0 && -d "tools" ]] && [[ -z "$(ls -A "tools")" ]]; then
  rmdir "tools"
  echo "[OK] 已移除空目录: tools/"
fi


# 幂等更新 .gitignore 隔离区规则
update_gitignore() {
  local start_marker="# >>> GIFT_LEGACY_TS_ISOLATION >>>"
  local end_marker="# <<< GIFT_LEGACY_TS_ISOLATION <<<"
  local block
  block="$(cat <<'EOF'
# >>> GIFT_LEGACY_TS_ISOLATION >>>
# 遗留 TS 控制面物理隔离区构建产物与依赖封锁
/node_modules/
/legacy/sec-ts-control-plane/node_modules/
/legacy/sec-ts-control-plane/dist/
/legacy/sec-ts-control-plane/.tsbuildinfo
/legacy/sec-ts-control-plane/coverage/
# <<< GIFT_LEGACY_TS_ISOLATION <<<
EOF
)"


  if [[ "$DRY_RUN" -eq 1 ]]; then
    echo "[DRY-RUN] 将更新 $GITIGNORE_FILE 中的 GIFT_LEGACY_TS_ISOLATION 规则块"
    return 0
  fi


  touch "$GITIGNORE_FILE"
  local tmp_gi="${GITIGNORE_FILE}.gift.tmp"
  awk -v s="$start_marker" -v e="$end_marker" '
    $0 == s { skip = 1; next }
    $0 == e { skip = 0; next }
    !skip { print }
  ' "$GITIGNORE_FILE" > "$tmp_gi"


  if [[ -s "$tmp_gi" ]]; then
    printf '\n%s\n' "$block" >> "$tmp_gi"
  else
    printf '%s\n' "$block" > "$tmp_gi"
  fi
  mv "$tmp_gi" "$GITIGNORE_FILE"
  echo "[OK] 已更新 $GITIGNORE_FILE"
}


update_gitignore


# 原子生成 BOUNDARY_MANIFEST.json
write_boundary_manifest() {
  local generated_at
  if [[ -n "${SOURCE_DATE_EPOCH:-}" ]]; then
    generated_at="$(date -u -d "@${SOURCE_DATE_EPOCH}" +"%Y-%m-%dT%H:%M:%SZ" 2>/dev/null || echo "1970-01-01T00:00:00Z")"
  else
    generated_at="$(date -u +"%Y-%m-%dT%H:%M:%SZ")"
  fi


  local entries_json=""
  local i
  for ((i = 0; i < ${#MANIFEST_ENTRIES[@]}; i++)); do
    if ((i > 0)); then
      entries_json+=$',\n'
    fi
    entries_json+="${MANIFEST_ENTRIES[$i]}"
  done


  if [[ "$DRY_RUN" -eq 1 ]]; then
    echo "[DRY-RUN] 将生成 $MANIFEST_FILE"
    return 0
  fi


  local tmp_manifest=".${MANIFEST_FILE}.tmp.$$"
  cat > "$tmp_manifest" <<EOF
{
  "schema_version": "gift.boundary-manifest.v1",
  "generated_at_utc": "${generated_at}",
  "active_control_plane": {
    "language": "rust-2024",
    "crate": "crates/gift-ops"
  },
  "legacy_quarantine": {
    "root": "${LEGACY_DIR}",
    "read_only_frozen": true,
    "blocked_in_worktree_policy": true
  },
  "isolated_entries": [
${entries_json}
  ]
}
EOF
  mv "$tmp_manifest" "$MANIFEST_FILE"
  echo "[OK] 已原子写入 $MANIFEST_FILE"
}


write_boundary_manifest


# 根目录整洁度门禁校验
verify_root_cleanliness() {
  if [[ "$DRY_RUN" -eq 1 ]]; then
    echo "[DRY-RUN] 跳过实际门禁断言（预演完成）"
    return 0
  fi


  local violations=0
  for rel in "${LEGACY_TARGETS[@]}"; do
    if [[ -e "$rel" ]]; then
      echo "[GATE-FAIL] 根目录仍存在未隔离的遗留 TS 路径: $rel" >&2
      violations=$((violations + 1))
    fi
  done


  if [[ ! -f "$MANIFEST_FILE" ]]; then
    echo "[GATE-FAIL] 缺少 $MANIFEST_FILE" >&2
    violations=$((violations + 1))
  elif command -v python3 >/dev/null 2>&1; then
    if ! python3 -m json.tool "$MANIFEST_FILE" >/dev/null 2>&1; then
      echo "[GATE-FAIL] $MANIFEST_FILE JSON 格式无效" >&2
      violations=$((violations + 1))
    fi
  fi


  if ((violations > 0)); then
    echo "[GATE-FAIL] 根目录整洁度校验失败（共 $violations 项违规）" >&2
    exit 1
  fi


  echo "[GATE-PASS] 根目录整洁度校验通过：遗留 TS 控制面已物理隔离至 $LEGACY_DIR"
}


verify_root_cleanliness