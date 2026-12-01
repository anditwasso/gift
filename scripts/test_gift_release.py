# SPDX-License-Identifier: MPL-2.0
"""Exercise the release gate with real Git objects and disposable signing keys."""

import os
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import gift_release as release


class ReleaseGateTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        root_patch = patch.object(release, "ROOT", self.root)
        root_patch.start()
        self.addCleanup(root_patch.stop)
        release.git("init", "-b", "main")
        release.git("config", "user.name", "Release fixture")
        release.git("config", "user.email", "fixture@example.invalid")
        release.git("config", "commit.gpgSign", "false")
        release.git("config", "gpg.format", "ssh")
        self.tag = "v0.2.1"
        (self.root / "Cargo.toml").write_text(
            '[workspace.package]\nversion = "0.2.1"\n', encoding="utf-8"
        )
        release.git("add", "Cargo.toml")
        release.git("commit", "-m", "Fixture release commit")
        self.commit = release.git("rev-parse", "HEAD")
        release.git("update-ref", "refs/remotes/origin/main", self.commit)
        self.key = self.root / "release-key"
        self.signers = self.root / "signers"
        subprocess.run(
            ["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", str(self.key)], check=True
        )
        public_key = self.key.with_suffix(".pub").read_text(encoding="utf-8")
        self.signers.write_text(f"gift-release {public_key}", encoding="utf-8")
        release.git("config", "user.signingkey", self.key.as_posix())
        self.run = {"workflow_runs": [{"head_sha": self.commit, "conclusion": "success"}]}

    def signed_tag(self, tag):
        release.git("tag", "-s", tag, "-m", "Signed fixture")

    def verify_tag(self, tag):
        return release.verify_source("fixture/gift", tag, self.signers, remote=False)

    def test_signed_main_commit_with_exact_ci(self):
        self.signed_tag(self.tag)
        with patch.object(release, "api", return_value=self.run):
            self.assertEqual(self.verify_tag(self.tag), (self.commit, release.git("rev-parse", self.tag)))

    def test_unsigned_tag(self):
        release.git("tag", "-a", self.tag, "-m", "Unsigned fixture")
        with self.assertRaisesRegex(ValueError, "authorized SSH key"):
            self.verify_tag(self.tag)

    def test_untrusted_signature(self):
        self.signed_tag(self.tag)
        self.signers.write_text("", encoding="utf-8")
        with self.assertRaises(subprocess.CalledProcessError):
            self.verify_tag(self.tag)

    def test_version_mismatch(self):
        self.signed_tag("v0.2.2")
        with self.assertRaisesRegex(ValueError, "workspace version"):
            self.verify_tag("v0.2.2")

    def test_non_main_commit(self):
        release.git("commit", "--allow-empty", "-m", "Unmerged fixture")
        self.signed_tag(self.tag)
        with self.assertRaises(subprocess.CalledProcessError):
            self.verify_tag(self.tag)

    def test_missing_exact_ci(self):
        self.signed_tag(self.tag)
        with patch.object(release, "api", return_value={"workflow_runs": []}):
            with self.assertRaisesRegex(ValueError, "exact commit"):
                self.verify_tag(self.tag)

    def test_missing_or_modified_asset(self):
        files = self.root / "dist"
        files.mkdir()
        names = release.artifact_names(self.tag)
        tag_object = "1" * 40
        for name in names[:-1]:
            (files / name).write_bytes(name.encode("utf-8"))
        with self.assertRaisesRegex(ValueError, "Unexpected release asset set"):
            release.bundle(files, self.tag, self.commit, tag_object)
        (files / names[-1]).write_bytes(b"fixture")
        with patch.object(os, "environ", {
            **os.environ,
            "GITHUB_REPOSITORY": "fixture/gift",
            "GITHUB_REF": f"refs/tags/{self.tag}",
            "GITHUB_RUN_ID": "12",
            "GITHUB_RUN_ATTEMPT": "1",
        }):
            release.bundle(files, self.tag, self.commit, tag_object)
        release.verify_bundle(files, "fixture/gift", self.tag, self.commit, tag_object, 12, 1)
        with self.assertRaisesRegex(ValueError, "Build provenance"):
            release.verify_bundle(files, "fixture/gift", self.tag, self.commit, "2" * 40, 12, 1)
        with self.assertRaisesRegex(ValueError, "Build provenance"):
            release.verify_bundle(files, "fixture/gift", self.tag, self.commit, tag_object, 12, 2)
        (files / names[-1]).write_bytes(b"modified")
        with self.assertRaisesRegex(ValueError, "checksum manifest"):
            release.verify_bundle(files, "fixture/gift", self.tag, self.commit, tag_object, 12, 1)


if __name__ == "__main__":
    unittest.main()
