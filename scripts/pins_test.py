#!/usr/bin/env python3
"""Tests of pins.py, with made-up repositories in a temporary folder and no network.

    python3 scripts/pins_test.py
"""
import os
import subprocess
import tempfile
import unittest
from unittest import mock

import pins


def git(*args, cwd):
    set_up = ["-c", "user.name=T", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false",
              "-c", "tag.gpgsign=false", "-c", "init.defaultBranch=main"]
    return subprocess.run(["git", *set_up, *args], cwd=cwd, check=True, capture_output=True, text=True).stdout.strip()


class Pins(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.at = folder.name
        self.ours = f"file://{self.at}/ours"
        self.commits = {}
        for repo in pins.NAMES:
            there = os.path.join(self.at, "ours", repo)
            os.makedirs(there)
            git("init", "--quiet", cwd=there)
            git("config", "uploadpack.allowAnySHA1InWant", "true", cwd=there)
            git("config", "uploadpack.allowFilter", "true", cwd=there)
            self.commits[repo] = [self.commit(there, str(n)) for n in range(3)]
            git("tag", "v2", cwd=there)
            git("checkout", "--quiet", "-b", "work", cwd=there)
            self.commits[repo].append(self.commit(there, "unmerged"))
            git("checkout", "--quiet", "main", cwd=there)
        self.origin = os.path.join(self.at, "origin")
        os.makedirs(self.origin)
        git("init", "--quiet", cwd=self.origin)
        self.root = self.origin
        self.name(1)
        self.save("v1.0.0")
        self.root = os.path.join(self.at, "root")
        git("clone", "--quiet", self.origin, self.root, cwd=self.at)

    def commit(self, there, says):
        git("commit", "--quiet", "--allow-empty", "-m", says, cwd=there)
        return git("rev-parse", "HEAD", cwd=there)

    def save(self, tag=None):
        git("add", "--all", cwd=self.root)
        git("commit", "--quiet", "--allow-empty", "-m", "saved", cwd=self.root)
        if tag:
            git("tag", tag, cwd=self.root)

    def name(self, which, toml=None, lock=None, patch=""):
        """Names the commit `which` of both; `toml` or `lock` says otherwise for Crumpet Fetch."""
        fetch, kit = (self.commits[repo][which] for repo in ("crumpet-fetch", "crumpet-kit"))
        toml = toml or f'git = "{self.ours}/crumpet-fetch", rev = "{fetch}"'
        lock = lock or [f'source = "git+{self.ours}/crumpet-fetch?rev={fetch}#{fetch}"']
        with open(os.path.join(self.root, "Cargo.toml"), "w", encoding="utf-8") as file:
            file.write(f'[workspace.dependencies]\ncrumpet-fetch = {{ {toml} }}\n'
                       f'crumpet-kit = {{ git = "{self.ours}/crumpet-kit", rev = "{kit}" }}\n{patch}')
        with open(os.path.join(self.root, "Cargo.lock"), "w", encoding="utf-8") as file:
            for n, source in enumerate(lock):
                file.write(f'[[package]]\nname = "crumpet-fetch{"-install" * n}"\nversion = "1.0.0"\n{source}\n')
            file.write(f'[[package]]\nname = "crumpet-kit"\nversion = "1.0.0"\n'
                       f'source = "git+{self.ours}/crumpet-kit?rev={kit}#{kit}"\n')

    def source(self, which):
        commit = self.commits["crumpet-fetch"][which]
        return f'source = "git+{self.ours}/crumpet-fetch?rev={commit}#{commit}"'

    def check(self, release=False):
        _, wrong, doubts = pins.check(self.root, release, self.ours)
        return " | ".join(wrong), " | ".join(doubts)

    def test_the_same_and_a_newer_one_are_fine(self):
        self.assertEqual(self.check(), ("", ""))
        self.name(2)
        self.assertEqual(self.check(), ("", ""))
        self.assertEqual(self.check(release=True), ("", ""))

    def test_an_older_one_is_told(self):
        self.name(0)
        self.save()
        for release in (False, True):
            wrong, doubts = self.check(release)
            self.assertEqual(wrong, "")
            self.assertIn("Crumpet Fetch", doubts)
            self.assertIn("lacks what is in", doubts)

    def test_an_unmerged_one_is_told(self):
        self.name(3)
        self.assertIn("not on its main yet", self.check()[1])

    def test_two_different_ones_are_wrong(self):
        self.name(2, lock=[self.source(2), self.source(1)])
        self.assertIn("more than one Crumpet Fetch", self.check()[0])

    def test_a_folder_a_copy_and_none_are_wrong(self):
        for lock in (["dependencies = []"], [self.source(2).replace("/ours/", "/theirs/")]):
            self.name(2, lock=lock)
            self.assertIn("not from Crumpet Fetch's repository", self.check()[0])
        self.name(2, lock=[""])
        with open(os.path.join(self.root, "Cargo.lock"), encoding="utf-8") as file:
            without = file.read().replace('"crumpet-fetch"', '"other"')
        with open(os.path.join(self.root, "Cargo.lock"), "w", encoding="utf-8") as file:
            file.write(without)
        self.assertIn("has no Crumpet Fetch", self.check()[0])

    def test_the_library_fetch_carries_comes_from_there(self):
        self.name(2)
        with open(os.path.join(self.root, "Cargo.lock"), "a", encoding="utf-8") as file:
            file.write(f'[[package]]\nname = "{pins.CARRIED}"\nversion = "1.0.0"\n'
                       'source = "registry+https://github.com/rust-lang/crates.io-index"\n')
        self.assertIn(f"{pins.CARRIED} is built from registry", self.check()[0])

    def test_a_lock_that_builds_something_else_is_wrong(self):
        self.name(2, lock=[self.source(3)])
        self.assertIn("but Cargo.lock builds", self.check()[0])
        self.name(1, toml=f'git = "{self.ours}/crumpet-fetch", tag = "v2"')
        self.assertIn("names Crumpet Fetch v2, but", self.check()[0])

    def test_a_branch_is_told_however_it_is_named(self):
        for how in ('branch = "main"', 'rev = "refs/heads/main"', 'rev = "--upload-pack=x"'):
            self.name(2, toml=f'git = "{self.ours}/crumpet-fetch", {how}')
            self.assertIn("which can change", self.check()[1])

    def test_what_cannot_be_looked_up_is_not_good(self):
        gone = "a" * 40
        self.name(2, toml=f'git = "{self.ours}/crumpet-fetch", rev = "{gone}"',
                  lock=[f'source = "git+{self.ours}/crumpet-fetch?rev={gone}#{gone}"'])
        with self.assertRaises(pins.Unknown):
            self.check()

    def test_a_release_is_compared_with_the_newest_other_one(self):
        self.assertIsNone(pins.newest_release(self.origin, self.origin))  # v1.0.0 is this very commit
        self.root = self.origin
        for tag in ("v1.0.0-beta.1", "v0.9.9", "v1.10.0-beta.10", "v1.10.0-beta.9"):
            self.save(tag)
        self.save()
        self.assertEqual(pins.newest_release(self.root, self.origin), "v1.10.0-beta.10")
        self.save("v1.10.0")
        self.save()
        self.assertEqual(pins.newest_release(self.root, self.origin), "v1.10.0")

    def test_the_history_here_is_left_whole(self):
        self.save()
        self.save()
        with mock.patch.dict(os.environ, GIT_DIR=os.path.join(self.root, ".git")):  # as in a hook
            self.check()
        self.assertEqual(git("rev-parse", "--is-shallow-repository", cwd=self.root), "false")
        self.assertEqual(git("rev-list", "--count", "HEAD", cwd=self.root), "3")


if __name__ == "__main__":
    unittest.main()
