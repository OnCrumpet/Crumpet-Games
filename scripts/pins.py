#!/usr/bin/env python3
"""Which Crumpet Fetch and Crumpet Kit this repository is built from: one of each, from our
own repositories, and not older than before?

    python3 scripts/pins.py             beside origin's main (CI, on every pull request)
    python3 scripts/pins.py --release   beside the newest release, before one is made

Every pull request that needs something new there names a commit of its own, and whoever
merges settles the clash by hand: that is where an older one can come back without a word.

Cargo.lock is what a build goes by, so that is what is compared, and Cargo.toml has to name
the same commit. Always an error: two different ones, one from a folder or from somebody
else's copy, one missing, and what cannot be looked up. A warning on a pull request and an
error for a release: a commit that is not merged there yet, one that lacks what was there
before, and a branch in place of a tag or a commit. (On a push to main there is nothing to
compare with but itself, so an older one shows only on its pull request.)
"""
import argparse
import os
import re
import subprocess
import sys
import tempfile
import tomllib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NAMES = {"crumpet-fetch": "Crumpet Fetch", "crumpet-kit": "Crumpet Kit"}
OURS = "https://github.com/OnCrumpet"
# A library that Crumpet Fetch carries a mended copy of, so a build has to take it from there.
CARRIED = "librqbit-tracker-comms"
VERSION = re.compile(r"v(\d+)\.(\d+)\.(\d+)([-.][0-9A-Za-z.]+)?")


class Unknown(Exception):
    """Something that could not be looked up. Never taken as good."""


def run(*args, cwd):
    """Git's answer, whatever it was. A connection that hangs is given up."""
    # Inside a hook, git names the repository it runs for in GIT_DIR and the like, and every
    # command here would go to that one, wherever it is started.
    around = {name: value for name, value in os.environ.items()
              if name not in ("GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_COMMON_DIR", "GIT_OBJECT_DIRECTORY",
                              "GIT_ALTERNATE_OBJECT_DIRECTORIES", "GIT_PREFIX", "GIT_NAMESPACE")}
    try:
        return subprocess.run(["git", *args], cwd=cwd, capture_output=True, text=True, timeout=180, env=around)
    except subprocess.TimeoutExpired as late:
        raise Unknown(f"git {' '.join(args)} did not answer") from late


def git(*args, cwd):
    asked = run(*args, cwd=cwd)
    if asked.returncode != 0:
        raise Unknown(f"git {' '.join(args)} failed: {asked.stderr.strip()}")
    return asked.stdout


def whose(crate):
    """Which of the two repositories a crate of this name comes from."""
    if crate == "crumpet-kit":
        return "crumpet-kit"
    ours = crate in ("crumpet-fetch", CARRIED) or crate.startswith("crumpet-fetch-")
    return "crumpet-fetch" if ours else None


def is_ours(address, repo, ours):
    return re.fullmatch(re.escape(f"{ours}/{repo}") + r"(\.git)?/?", address, re.I) is not None


def locked(text, ours):
    """What a Cargo.lock builds: the commits of each, and what is not from our repositories."""
    commits, strange = {}, []
    for package in tomllib.loads(text).get("package", []):
        repo = whose(package["name"])
        if not repo:
            continue
        source = package.get("source", "")
        address = re.fullmatch(r"git\+([^?#]+)(\?[^#]*)?#([0-9a-f]{40})", source)
        if address and is_ours(address[1], repo, ours):
            commits.setdefault(repo, set()).add(address[3])
        else:
            strange.append(f"{package['name']} is built from {source or 'a folder'}, not from {NAMES[repo]}'s repository")
    return commits, strange


def named(text, ours):
    """What a Cargo.toml names, wherever in it: {"crumpet-fetch": {("tag", "v0.10.8")}}."""
    found = {}

    def look(table):
        for value in table.values():
            if not isinstance(value, dict):
                continue
            address = value.get("git")
            for repo in NAMES:
                if isinstance(address, str) and is_ours(address, repo, ours):
                    how = next((how for how in ("rev", "tag", "branch") if how in value), "branch")
                    found.setdefault(repo, set()).add((how, str(value.get(how, "main"))))
            look(value)

    look(tomllib.loads(text))
    return found


def fixed(how, name):
    """Does it stay the same commit? Cargo takes a branch's name as a `rev` too."""
    if how == "rev":
        return re.fullmatch(r"[0-9a-f]{7,40}", name) is not None
    return how == "tag" and re.fullmatch(r"[0-9A-Za-z][0-9A-Za-z._+-]*", name) is not None


def newest_release(root, origin):
    """The newest version's tag, leaving out the one that is being made from this commit."""
    here = git("rev-parse", "HEAD", cwd=root).strip()
    tags = {}
    for line in git("ls-remote", "--tags", origin, cwd=root).splitlines():
        commit, _, tag = line.partition("\trefs/tags/")
        # An annotated tag comes twice, the second time with the commit it stands for.
        tags[tag.removesuffix("^{}")] = commit
    order = []
    for tag, commit in tags.items():
        version = VERSION.fullmatch(tag)
        if version and commit != here:
            # 1.0.0 comes after 1.0.0-beta.10, and that after 1.0.0-beta.9.
            rest = [(part.isdigit(), int(part) if part.isdigit() else 0, part)
                    for part in re.findall(r"\d+|[A-Za-z]+", version[4] or "")]
            order.append((tuple(int(n) for n in version.groups()[:3]), version[4] is None, rest, tag))
    return max(order)[3] if order else None


def check(root, release=False, ours=OURS):
    """What there is to say, what is wrong, and what is an error only for a release."""
    said, wrong, doubts = [], [], []

    def read(path):
        with open(os.path.join(root, path), encoding="utf-8") as file:
            return file.read()

    commits, strange = locked(read("Cargo.lock"), ours)
    wrong += strange
    names = {}
    for path in git("ls-files", "Cargo.toml", "*/Cargo.toml", cwd=root).splitlines():
        for repo, some in named(read(path), ours).items():
            names.setdefault(repo, set()).update(some)

    with tempfile.TemporaryDirectory() as scratch:
        # Fetched beside this repository, not into it: a shallow fetch would cut off the
        # history of whoever runs this by hand.
        origin = git("remote", "get-url", "origin", cwd=root).strip()
        if release:
            tag = newest_release(root, origin)
            before, ref = tag, f"refs/tags/{tag}"
        else:
            before, ref = "main", "refs/heads/main"
        earlier = {}
        if before:
            past = os.path.join(scratch, "past")
            git("init", "--quiet", past, cwd=root)
            git("fetch", "--quiet", "--depth=1", origin, ref, cwd=past)
            earlier, _ = locked(git("show", "FETCH_HEAD:Cargo.lock", cwd=past), ours)

        for repo, name in NAMES.items():
            built = sorted(commits.get(repo, ()))
            if not built:
                if not any(name in line for line in strange):
                    wrong.append(f"Cargo.lock has no {name}: is it named another way now?")
                continue
            if len(built) > 1:
                wrong.append(f"more than one {name} is built in: {', '.join(built)}")
                continue
            mine = built[0]

            # The commits alone, without what is in them: enough to tell older from newer.
            there = os.path.join(scratch, repo)
            git("clone", "--quiet", "--bare", "--filter=tree:0", f"{ours}/{repo}", there, cwd=scratch)

            def commit(which):
                asked = run("rev-parse", "--quiet", "--verify", f"{which}^{{commit}}", cwd=there)
                if asked.returncode != 0:  # on no branch there: a pull request's, still to be had by name
                    git("fetch", "--quiet", "--filter=tree:0", "origin", which, cwd=there)
                    asked = run("rev-parse", "--verify", f"{which}^{{commit}}", cwd=there)
                if asked.returncode != 0:
                    raise Unknown(f"{name} has no {which}")
                return asked.stdout.strip()

            def holds(newer, older):
                asked = run("merge-base", "--is-ancestor", older, newer, cwd=there)
                if asked.returncode not in (0, 1):
                    raise Unknown(f"cannot compare {older} and {newer} of {name}: {asked.stderr.strip()}")
                return asked.returncode == 0

            commit(mine)
            if not names.get(repo):
                wrong.append(f"no Cargo.toml names {name}'s repository, though Cargo.lock has it")
            for how, which in sorted(names.get(repo, ())):
                if not fixed(how, which):
                    doubts.append(f"Cargo.toml names {name} by {how} {which}, which can change: name a tag or a commit")
                elif commit(f"refs/tags/{which}" if how == "tag" else which) != mine:
                    wrong.append(f"Cargo.toml names {name} {which}, but Cargo.lock builds {mine}")
            if not holds("main", mine):
                doubts.append(f"{name} {mine} is not on its main yet")
            was = sorted(earlier.get(repo, ()))
            for old in was:
                if not holds(mine, commit(old)):
                    doubts.append(f"{name} {mine} lacks what is in {old}, which {before} has")
            said.append(f"{name}: {mine}; " + (f"{before} has {', '.join(was)}" if was else "nothing earlier to compare with"))
    return said, wrong, doubts


def main():
    asks = argparse.ArgumentParser(description="Is this built from one, no older, Crumpet Fetch and Crumpet Kit?")
    asks.add_argument("--release", action="store_true", help="compare with the newest release, and let nothing pass")
    release = asks.parse_args().release
    try:
        said, wrong, doubts = check(ROOT, release)
    except (Unknown, OSError, tomllib.TOMLDecodeError) as why:
        said, wrong, doubts = [], [str(why)], []
    print("\n".join(said))
    for line in wrong + (doubts if release else []):
        print(f"::error file=Cargo.toml::{line}")
    for line in [] if release else doubts:
        print(f"::warning file=Cargo.toml::{line}")
    sys.exit(1 if wrong or (release and doubts) else 0)


if __name__ == "__main__":
    main()
