// @spec(SPEC-M5)
use crate::{OpsError, OpsResult};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};


static WORKTREE_SEQ: AtomicU64 = AtomicU64::new(1);


/// Worktree 结算策略（强制路径边界与规模上限）。
#[derive(Debug, Clone)]
pub struct SettlementPolicy {
    /// 若非空，则所有变更文件必须命中其中至少一个前缀。
    pub allowed_prefixes: Vec<String>,
    /// 严禁触碰的前缀（默认封锁已隔离的 `legacy/` 目录）。
    pub forbidden_prefixes: Vec<String>,
    /// 单次结算允许变更的最大文件数。
    pub max_changed_files: usize,
}


impl Default for SettlementPolicy {
    fn default() -> Self {
        Self {
            allowed_prefixes: Vec::new(),
            forbidden_prefixes: vec!["legacy/".to_string()],
            max_changed_files: 256,
        }
    }
}


/// 确定性 Diff 审计结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffAudit {
    pub changed_files: Vec<String>,
    pub diff_blake3: String,
    pub diff_bytes: usize,
}


/// 原子合并结算回执。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettlementReceipt {
    pub target_branch: String,
    pub base_commit: String,
    pub settled_commit: String,
    pub diff_audit: DiffAudit,
}


/// Git worktree 隔离结算器。
#[derive(Debug, Clone)]
pub struct WorktreeSettler {
    repo_root: PathBuf,
    worktree_base_dir: PathBuf,
    policy: SettlementPolicy,
}


impl WorktreeSettler {
    pub fn new(
        repo_root: impl Into<PathBuf>,
        worktree_base_dir: impl Into<PathBuf>,
        policy: SettlementPolicy,
    ) -> Self {
        Self {
            repo_root: repo_root.into(),
            worktree_base_dir: worktree_base_dir.into(),
            policy,
        }
    }


    /// 脏状态拦截门禁：发现任意未提交或未跟踪文件即 fail-closed。
    pub fn assert_clean(dir: &Path) -> OpsResult<()> {
        let out = run_git(dir, &["status", "--porcelain=v1", "--untracked-files=all"])?;
        if !out.trim().is_empty() {
            return Err(OpsError::DirtyWorktree {
                path: dir.to_path_buf(),
                porcelain: out,
            });
        }
        Ok(())
    }


    /// 创建隔离 Git worktree 与临时结算分支。
    pub fn open_isolated(
        &self,
        task_id: &str,
        target_branch: &str,
    ) -> OpsResult<IsolatedWorktree> {
        Self::assert_clean(&self.repo_root)?;


        let target_ref = format!("refs/heads/{target_branch}");
        let base_commit = run_git(&self.repo_root, &["rev-parse", "--verify", &target_ref])?
            .trim()
            .to_string();


        fs::create_dir_all(&self.worktree_base_dir).map_err(|source| OpsError::Io {
            context: format!("创建 worktree 基目录 {}", self.worktree_base_dir.display()),
            source,
        })?;


        let seq = WORKTREE_SEQ.fetch_add(1, Ordering::Relaxed);
        let sanitized_task: String = task_id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' })
            .collect();
        let wt_branch = format!("gift-wt/{sanitized_task}-{seq}");
        let wt_path = self.worktree_base_dir.join(format!("{sanitized_task}-{seq}"));
        let wt_path_str = wt_path.to_string_lossy().to_string();


        run_git(
            &self.repo_root,
            &["worktree", "add", "-b", &wt_branch, &wt_path_str, &base_commit],
        )?;


        Ok(IsolatedWorktree {
            repo_root: self.repo_root.clone(),
            worktree_path: wt_path,
            temp_branch: wt_branch,
            target_branch: target_branch.to_string(),
            base_commit,
            policy: self.policy.clone(),
            cleaned: false,
        })
    }
}


/// RAII 托管的隔离 Git worktree，离开作用域时自动清理临时 worktree 与临时分支。
pub struct IsolatedWorktree {
    repo_root: PathBuf,
    worktree_path: PathBuf,
    temp_branch: String,
    target_branch: String,
    base_commit: String,
    policy: SettlementPolicy,
    cleaned: bool,
}


impl IsolatedWorktree {
    pub fn path(&self) -> &Path {
        &self.worktree_path
    }


    pub fn base_commit(&self) -> &str {
        &self.base_commit
    }


    /// 审计隔离分支 `base_commit..HEAD` 的确定性 diff：
    /// 1. 强制要求隔离 worktree 无未提交脏文件
    /// 2. 提取按字典序排序的变更路径列表并执行策略检查
    /// 3. 对规范化二进制 diff 字节流计算 BLAKE3 摘要
    pub fn audit_deterministic_diff(&self) -> OpsResult<DiffAudit> {
        WorktreeSettler::assert_clean(&self.worktree_path)?;


        let range = format!("{}..HEAD", self.base_commit);
        let raw_names = run_git_bytes(
            &self.worktree_path,
            &["diff", "--name-only", "-z", &range],
        )?;


        let mut sorted_files = BTreeSet::new();
        for chunk in raw_names.split(|b| *b == 0) {
            if chunk.is_empty() {
                continue;
            }
            let path_str = String::from_utf8_lossy(chunk).to_string();
            sorted_files.insert(path_str);
        }


        if sorted_files.len() > self.policy.max_changed_files {
            return Err(OpsError::PolicyViolation(format!(
                "变更文件数 {} 超过上限 {}",
                sorted_files.len(),
                self.policy.max_changed_files
            )));
        }


        for file in &sorted_files {
            for forbidden in &self.policy.forbidden_prefixes {
                if file.starts_with(forbidden) {
                    return Err(OpsError::PolicyViolation(format!(
                        "禁止修改隔离边界内路径: {file} (命中规则 {forbidden})"
                    )));
                }
            }
            if !self.policy.allowed_prefixes.is_empty()
                && !self
                    .policy
                    .allowed_prefixes
                    .iter()
                    .any(|p| file.starts_with(p))
            {
                return Err(OpsError::PolicyViolation(format!(
                    "路径 {file} 不在允许白名单前缀内"
                )));
            }
        }


        let changed_files: Vec<String> = sorted_files.into_iter().collect();
        let mut diff_args: Vec<&str> = vec![
            "diff",
            "--binary",
            "--no-ext-diff",
            "--no-color",
            "--no-renames",
            &range,
            "--",
        ];
        for f in &changed_files {
            diff_args.push(f.as_str());
        }


        let diff_bytes = if changed_files.is_empty() {
            Vec::new()
        } else {
            run_git_bytes(&self.worktree_path, &diff_args)?
        };
        let diff_blake3 = blake3::hash(&diff_bytes).to_hex().to_string();


        Ok(DiffAudit {
            changed_files,
            diff_blake3,
            diff_bytes: diff_bytes.len(),
        })
    }


    /// 原子合并结算：
    /// 1. 复核主仓与 worktree 均干净
    /// 2. 执行确定性 diff 校验（可选比对预期 `expected_diff_blake3`）
    /// 3. 检查目标分支未发生并发漂移后执行原子 CAS 引用更新或 fast-forward 合并
    pub fn settle_atomic(
        mut self,
        expected_diff_blake3: Option<&str>,
    ) -> OpsResult<SettlementReceipt> {
        WorktreeSettler::assert_clean(&self.repo_root)?;
        let diff_audit = self.audit_deterministic_diff()?;


        if let Some(expected) = expected_diff_blake3
            && diff_audit.diff_blake3 != expected
        {
            return Err(OpsError::DiffHashMismatch {
                expected: expected.to_string(),
                actual: diff_audit.diff_blake3,
            });
        }


        let settled_commit = run_git(&self.worktree_path, &["rev-parse", "HEAD"])?
            .trim()
            .to_string();


        let target_ref = format!("refs/heads/{}", self.target_branch);
        let current_target = run_git(&self.repo_root, &["rev-parse", "--verify", &target_ref])?
            .trim()
            .to_string();


        if current_target != self.base_commit {
            return Err(OpsError::BaseRefDrifted {
                branch: self.target_branch.clone(),
                expected: self.base_commit.clone(),
                actual: current_target,
            });
        }


        // 若主仓当前检出目标分支，采用 --ff-only 同步工作区；否则使用 git update-ref 原子 CAS 推进
        let head_symref = run_git(&self.repo_root, &["symbolic-ref", "-q", "HEAD"])
            .unwrap_or_default();
        if head_symref.trim() == target_ref {
            run_git(&self.repo_root, &["merge", "--ff-only", &settled_commit])?;
        } else {
            run_git(
                &self.repo_root,
                &["update-ref", &target_ref, &settled_commit, &self.base_commit],
            )?;
        }


        self.cleanup_now();


        Ok(SettlementReceipt {
            target_branch: self.target_branch.clone(),
            base_commit: self.base_commit.clone(),
            settled_commit,
            diff_audit,
        })
    }


    fn cleanup_now(&mut self) {
        if self.cleaned {
            return;
        }
        self.cleaned = true;
        let wt_str = self.worktree_path.to_string_lossy().to_string();
        let _ = run_git(&self.repo_root, &["worktree", "remove", "--force", &wt_str]);
        let _ = run_git(&self.repo_root, &["worktree", "prune"]);
        let _ = run_git(&self.repo_root, &["branch", "-D", &self.temp_branch]);
    }
}


impl Drop for IsolatedWorktree {
    fn drop(&mut self) {
        self.cleanup_now();
    }
}


fn run_git(dir: &Path, args: &[&str]) -> OpsResult<String> {
    let bytes = run_git_bytes(dir, args)?;
    Ok(String::from_utf8_lossy(&bytes).to_string())
}


fn run_git_bytes(dir: &Path, args: &[&str]) -> OpsResult<Vec<u8>> {
    let output = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .map_err(|source| OpsError::Io {
            context: format!("执行 git {}", args.join(" ")),
            source,
        })?;


    if !output.status.success() {
        return Err(OpsError::GitCommandFailed {
            cmd: format!("git {}", args.join(" ")),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        });
    }
    Ok(output.stdout)
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::TestTempDir as TempDir;


    fn init_test_repo() -> (TempDir, PathBuf) {
        let tmp = TempDir::new().expect("tempdir");
        let repo = tmp.path().join("repo");
        fs::create_dir_all(&repo).expect("mkdir");
        run_git(&repo, &["init", "-b", "main"]).expect("git init");
        run_git(&repo, &["config", "core.autocrlf", "false"]).expect("autocrlf");
        run_git(&repo, &["config", "user.name", "Gift Ops Test"]).expect("user.name");
        run_git(&repo, &["config", "user.email", "ops@gift.local"]).expect("user.email");
        fs::write(repo.join("README.md"), b"init\n").expect("write");
        run_git(&repo, &["add", "README.md"]).expect("add");
        run_git(&repo, &["commit", "-m", "initial"]).expect("commit");
        (tmp, repo)
    }


    #[test]
    fn dirty_repo_is_blocked_and_clean_worktree_settles_atomically() {
        let (tmp, repo) = init_test_repo();
        let wt_dir = tmp.path().join("worktrees");
        let settler = WorktreeSettler::new(&repo, &wt_dir, SettlementPolicy::default());


        // 1. 脏状态拦截
        fs::write(repo.join("untracked.tmp"), b"dirty").expect("dirty");
        let dirty_err = settler.open_isolated("job-1", "main").err().expect("must fail");
        assert!(matches!(dirty_err, OpsError::DirtyWorktree { .. }));
        fs::remove_file(repo.join("untracked.tmp")).expect("clean");


        // 2. 隔离执行与原子结算
        let wt = settler.open_isolated("job-2", "main").expect("open wt");
        fs::create_dir_all(wt.path().join("crates")).expect("mkdir");
        fs::write(wt.path().join("crates/ops.txt"), b"pure-rust\n").expect("write");
        run_git(wt.path(), &["add", "crates/ops.txt"]).expect("add");
        run_git(wt.path(), &["commit", "-m", "add ops artifact"]).expect("commit");


        let audit = wt.audit_deterministic_diff().expect("audit");
        assert_eq!(audit.changed_files, vec!["crates/ops.txt".to_string()]);


        let receipt = wt
            .settle_atomic(Some(&audit.diff_blake3))
            .expect("atomic settle");
        assert_ne!(receipt.base_commit, receipt.settled_commit);
        assert_eq!(
            fs::read_to_string(repo.join("crates/ops.txt")).expect("read"),
            "pure-rust\n"
        );
    }


    #[test]
    fn forbidden_legacy_prefix_is_rejected() {
        let (tmp, repo) = init_test_repo();
        let wt_dir = tmp.path().join("worktrees");
        let settler = WorktreeSettler::new(&repo, &wt_dir, SettlementPolicy::default());


        let wt = settler.open_isolated("job-3", "main").expect("open wt");
        fs::create_dir_all(wt.path().join("legacy/sec-ts-control-plane")).expect("mkdir");
        fs::write(
            wt.path().join("legacy/sec-ts-control-plane/hack.ts"),
            b"export {};",
        )
        .expect("write");
        run_git(wt.path(), &["add", "."]).expect("add");
        run_git(wt.path(), &["commit", "-m", "touch legacy"]).expect("commit");


        let err = wt.audit_deterministic_diff().unwrap_err();
        assert!(matches!(err, OpsError::PolicyViolation(_)));
    }
}