"""Run locked desktop Cargo commands with a build cache shared by this clone's worktrees."""
import argparse
import hashlib
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]


def environment():
    env = os.environ.copy()
    env["VIBE_WORKTREE"] = str(ROOT)
    if not any(env.get(key) for key in ("CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR", "CARGO_BUILD_BUILD_DIR")):
        try:
            common = subprocess.check_output(
                ["git", "rev-parse", "--path-format=absolute", "--git-common-dir"],
                cwd=ROOT, stderr=subprocess.DEVNULL,
            ).strip()
        except (OSError, subprocess.CalledProcessError):
            return env  # Source archive without Git metadata. Keep a local target.
        clone = hashlib.sha256(Path(os.fsdecode(common)).resolve().as_posix().encode()).hexdigest()[:16]
        default = Path.home() / ("Library/Caches" if sys.platform == "darwin" else ".cache")
        cache = Path(env.get("LOCALAPPDATA") or env.get("XDG_CACHE_HOME") or default)
        env["CARGO_BUILD_BUILD_DIR"] = str(cache / "Vibe" / clone)
    return env


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, usage="%(prog)s COMMAND [cargo options] [-- test filters]")
    parser.add_argument("command", choices=("check", "build", "run", "test", "clippy"))
    # argparse drops a leading -- from REMAINDER. Pass it through to libtest.
    args = parser.parse_args(sys.argv[1:2])
    raise SystemExit(subprocess.call(["cargo", args.command, "--locked", *sys.argv[2:]],
                                     cwd=ROOT, env=environment()))
