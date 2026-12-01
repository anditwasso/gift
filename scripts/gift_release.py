#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Validate Gift release inputs and publish an audited GitHub release draft."""

import argparse
import hashlib
import json
import os
import re
import subprocess
import tempfile
import tomllib
from pathlib import Path


ROOT = Path(__file__).resolve().parent.parent
RELEASE_WORKFLOW = ".github/workflows/release.yml"
SIGNING_VARIABLE = "GIFT_RELEASE_ALLOWED_SIGNERS"
SIGNER = "gift-release"
PROVENANCE = "build-provenance.json"
SUMS = "SHA256SUMS"
SIGNATURE = "SHA256SUMS.sig"
TARGETS = (
    "x86_64-unknown-linux-gnu.tar.gz",
    "aarch64-unknown-linux-gnu.tar.gz",
    "aarch64-apple-darwin.tar.gz",
    "x86_64-pc-windows-msvc.zip",
)
VERSION = re.compile(r"v(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)", re.ASCII)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def output(*command, stdin=None):
    return subprocess.run(
        command, cwd=ROOT, input=stdin, check=True, stdout=subprocess.PIPE
    ).stdout.decode("utf-8").strip()


def git(*args):
    return output("git", *args)


def api(endpoint):
    return json.loads(output("gh", "api", endpoint))


def repository():
    return os.environ.get("GITHUB_REPOSITORY") or output(
        "gh", "repo", "view", "--json", "nameWithOwner", "--jq", ".nameWithOwner"
    )


def workspace_version(commit):
    cargo = tomllib.loads(git("show", f"{commit}:Cargo.toml"))
    return "v" + cargo["workspace"]["package"]["version"]


def release_version(tag):
    require(VERSION.fullmatch(tag), f"Expected a stable SemVer tag, got {tag!r}")
    return tag


def trusted_signers(repo):
    if os.environ.get("GITHUB_ACTIONS") == "true":
        value = os.environ.get(SIGNING_VARIABLE, "")
    else:
        value = output("gh", "variable", "get", SIGNING_VARIABLE, "--repo", repo)
    require(value.strip(), f"Set the repository variable {SIGNING_VARIABLE} before tagging")
    return value.strip() + "\n"


def verify_source(repo, tag, signers, *, remote):
    release_version(tag)
    ref = f"refs/tags/{tag}"
    tag_object = git("rev-parse", "--verify", ref)
    if remote:
        require(
            git("ls-remote", "--refs", "origin", ref) == f"{tag_object}\t{ref}",
            f"Local tag differs from the published tag {tag}",
        )
    require(git("cat-file", "-t", tag_object) == "tag", f"{tag} must be an annotated tag")
    raw_tag = git("cat-file", "tag", tag_object)
    lines = raw_tag.splitlines()
    require(
        len(lines) >= 3
        and lines[1] == "type commit"
        and lines[2] == f"tag {tag}"
        and "-----BEGIN SSH SIGNATURE-----" in lines,
        f"{tag} must directly sign a commit with an authorized SSH key",
    )
    git("-c", f"gpg.ssh.allowedSignersFile={signers}", "verify-tag", tag_object)
    commit = git("rev-parse", f"{tag_object}^{{commit}}")
    require(workspace_version(commit) == tag, "Tag differs from the workspace version")
    git("merge-base", "--is-ancestor", commit, "refs/remotes/origin/main")
    result = api(
        f"repos/{repo}/actions/workflows/ci.yml/runs"
        f"?branch=main&event=push&status=success&head_sha={commit}&per_page=1"
    )
    require(
        any(run["head_sha"] == commit and run["conclusion"] == "success"
            for run in result["workflow_runs"]),
        "A successful main CI run for the exact commit is required",
    )
    return commit, tag_object


def source():
    commit = git("rev-parse", "HEAD")
    tag = release_version(workspace_version(commit))
    tag_object = ""
    if os.environ["GITHUB_EVENT_NAME"] == "push":
        require(os.environ["GITHUB_REF"] == f"refs/tags/{tag}", "Tag differs from workspace version")
        with tempfile.TemporaryDirectory() as temp:
            signers = Path(temp) / "allowed_signers"
            signers.write_text(trusted_signers(repository()), encoding="utf-8")
            verified_commit, tag_object = verify_source(repository(), tag, signers, remote=False)
            require(verified_commit == commit, "The checked-out revision differs from the signed tag")
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
        print(f"version={tag}\ncommit={commit}\ntag_object={tag_object}", file=out)


def artifact_names(tag):
    return sorted([*(f"gift-{tag}-{target}" for target in TARGETS), f"gift-{tag}.cdx.json"])


def digest(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def manifest(folder, names):
    return "".join(f"{digest(folder / name)}  {name}\n" for name in sorted(names))


def bundle(folder, tag, commit, tag_object):
    paths = artifact_names(release_version(tag))
    require(workspace_version(commit) == tag, "Build version differs from workspace version")
    require(sorted(path.name for path in folder.iterdir()) == paths, "Unexpected release asset set")
    repo = repository()
    provenance = {
        "repository": repo,
        "commit": commit,
        "version": tag,
        "tag_object": tag_object,
        "ref": os.environ["GITHUB_REF"],
        "workflow": RELEASE_WORKFLOW,
        "run_id": int(os.environ["GITHUB_RUN_ID"]),
        "run_attempt": int(os.environ["GITHUB_RUN_ATTEMPT"]),
        "sha256": {name: digest(folder / name) for name in paths},
    }
    (folder / PROVENANCE).write_text(json.dumps(provenance, indent=2) + "\n", encoding="utf-8")
    (folder / SUMS).write_bytes(manifest(folder, [*paths, PROVENANCE]).encode("utf-8"))


def verify_bundle(folder, repo, tag, commit, tag_object, run_id, run_attempt):
    paths = artifact_names(tag)
    require(
        (folder / SUMS).read_bytes() == manifest(folder, [*paths, PROVENANCE]).encode("utf-8"),
        "Release checksum manifest is incomplete or inconsistent",
    )
    record = json.loads((folder / PROVENANCE).read_text(encoding="utf-8"))
    expected = {
        "repository": repo, "commit": commit, "version": tag, "ref": f"refs/tags/{tag}",
        "workflow": RELEASE_WORKFLOW, "tag_object": tag_object,
        "run_id": run_id, "run_attempt": run_attempt,
        "sha256": {name: digest(folder / name) for name in paths},
    }
    require(all(record.get(key) == value for key, value in expected.items()),
            "Build provenance does not match the exact signed tag and run")


def existing_release(repo, tag):
    pages = json.loads(output("gh", "api", f"repos/{repo}/releases?per_page=100", "--paginate", "--slurp"))
    releases = [release for page in pages for release in page if release["tag_name"] == tag]
    require(len(releases) <= 1, "Multiple releases were returned for the same tag")
    return releases[0] if releases else None


def verify_draft(repo, tag, folder, signers, names, *, published):
    release = existing_release(repo, tag)
    require(release is not None and release["draft"] != published, "Unexpected release state")
    require(sorted(item["name"] for item in release["assets"]) == sorted(names),
            "GitHub release has missing or unexpected assets")
    if published:
        require(release.get("immutable") is True, "Published release is not immutable")
    output("gh", "release", "download", tag, "-R", repo, "-p", "*", "-D", str(folder))
    output("ssh-keygen", "-Y", "verify", "-f", str(signers), "-I", SIGNER, "-n", "gift-release",
           "-s", str(folder / SIGNATURE), stdin=(folder / SUMS).read_bytes())


def publish(tag, run_id, key):
    repo = repository()
    git("fetch", "--no-tags", "origin", "+refs/heads/main:refs/remotes/origin/main")
    setting = f"repos/{repo}/immutable-releases"
    with tempfile.TemporaryDirectory() as temp:
        folder = Path(temp)
        signers = folder / "allowed_signers"
        signers.write_text(trusted_signers(repo), encoding="utf-8")
        commit, tag_object = verify_source(repo, tag, signers, remote=True)
        run = api(f"repos/{repo}/actions/runs/{run_id}")
        require(
            run["path"].split("@", 1)[0] == RELEASE_WORKFLOW and run["event"] == "push"
            and run["head_branch"] == tag and run["head_sha"] == commit
            and run["conclusion"] == "success" and run["head_repository"]["full_name"] == repo,
            "A successful tagged release workflow run from this repository is required",
        )
        run_attempt = run["run_attempt"]
        build = folder / "build"
        output("gh", "run", "download", str(run_id), "-R", repo, "-n", f"gift-release-{tag}", "-D", str(build))
        verify_bundle(build, repo, tag, commit, tag_object, run_id, run_attempt)
        names = [*artifact_names(tag), PROVENANCE, SUMS, SIGNATURE]
        release = existing_release(repo, tag)
        if release is None:
            output("gh", "release", "create", tag, "-R", repo, "--draft", "--verify-tag",
                   "--title", f"Gift {tag}", "--generate-notes")
            release = existing_release(repo, tag)
        require(release is not None, "Cannot read the release draft")
        if release["draft"]:
            present = {item["name"] for item in release["assets"]}
            require(present <= set(names), "Release draft contains unexpected assets")
            if SIGNATURE not in present:
                require(key is not None, "Provide an authorized local SSH signing key with --key")
                output("ssh-keygen", "-Y", "sign", "-f", str(key), "-n", "gift-release", str(build / SUMS))
                output("ssh-keygen", "-Y", "verify", "-f", str(signers), "-I", SIGNER, "-n", "gift-release",
                       "-s", str(build / SIGNATURE), stdin=(build / SUMS).read_bytes())
            missing = [str(build / name) for name in names if name not in present]
            if missing:
                output("gh", "release", "upload", tag, *missing, "-R", repo)
            draft = folder / "draft"
            verify_draft(repo, tag, draft, signers, names, published=False)
            verify_bundle(draft, repo, tag, commit, tag_object, run_id, run_attempt)
            require(digest(draft / SUMS) == digest(build / SUMS), "Draft differs from the verified build")
            require(api(setting)["enabled"] is True, "Enable immutable releases. The draft is intact.")
            require(verify_source(repo, tag, signers, remote=True) == (commit, tag_object),
                    "The release tag moved")
            output("gh", "release", "edit", tag, "-R", repo, "--draft=false")
        published = folder / "published"
        verify_draft(repo, tag, published, signers, names, published=True)
        verify_bundle(published, repo, tag, commit, tag_object, run_id, run_attempt)
        require(digest(published / SUMS) == digest(build / SUMS), "Published assets differ from the verified build")
        require(verify_source(repo, tag, signers, remote=True) == (commit, tag_object),
                "The published tag differs from the verified source")
        print(f"Verified immutable release {repo} {tag} at {commit}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("source")
    pack = sub.add_parser("bundle")
    pack.add_argument("folder", type=Path)
    pack.add_argument("tag")
    pack.add_argument("commit")
    pack.add_argument("tag_object")
    ship = sub.add_parser("publish")
    ship.add_argument("tag")
    ship.add_argument("run_id", type=int)
    ship.add_argument("--key", type=lambda path: Path(path).expanduser().resolve())
    args = parser.parse_args()
    try:
        if args.command == "source":
            source()
        elif args.command == "bundle":
            bundle(args.folder, args.tag, args.commit, args.tag_object)
        else:
            publish(args.tag, args.run_id, args.key)
    except (OSError, subprocess.CalledProcessError, ValueError) as error:
        parser.exit(1, f"Gift release gate: {error}\n")


if __name__ == "__main__":
    main()
