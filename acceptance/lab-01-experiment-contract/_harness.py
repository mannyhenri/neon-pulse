"""Shared helpers for the LAB-01 acceptance tests (stdlib only, Python 3.8+).

Conventions these tests rely on:
- The CLI is built with `cargo build --release -p neon-lab` and lives at target/release/neon-lab.
- neon-lab and ./run.sh resolve contract/, schema/ and results/ relative to the current
  working directory (the repo root), so tests can run them inside a throwaway copy of the repo.
"""
import hashlib
import json
import os
import re
import shutil
import subprocess
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
BIN = REPO / "target" / "release" / "neon-lab"
CSV_HEADER = "run_id,epic,host,git_rev,started_at,metric,value,unit"
HEX40 = re.compile(r"[0-9a-f]{40}")
HEX64 = re.compile(r"[0-9a-f]{64}")
RFC3339 = re.compile(r"\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d+)?(Z|[+-]\d{2}:\d{2})")


class Result:
    def __init__(self, cp):
        self.returncode = cp.returncode
        self.out = (cp.stdout or "") + (cp.stderr or "")


def run(args, cwd, timeout=600):
    cp = subprocess.run(
        [str(a) for a in args], cwd=str(cwd), capture_output=True, text=True, timeout=timeout
    )
    return Result(cp)


def build():
    r = run(["cargo", "build", "--release", "-p", "neon-lab"], REPO, timeout=1800)
    assert r.returncode == 0, "cargo build --release -p neon-lab failed:\n" + r.out
    assert BIN.is_file(), "missing binary " + str(BIN)


def lab_copy(testcase, src=REPO):
    """Copy the working tree (minus .git, target and caches) into a temp git repo."""
    src = Path(src)
    dst = Path(tempfile.mkdtemp(prefix="neonlab-ac-")) / "repo"
    testcase.addCleanup(shutil.rmtree, str(dst.parent), True)

    def ignore(d, names):
        d = Path(d)
        skip = {n for n in names if n in ("__pycache__", "node_modules")}
        if d == src:
            skip |= {n for n in names if n in (".git", "target")}
        return skip

    shutil.copytree(str(src), str(dst), ignore=ignore, symlinks=True)
    os.symlink(str(REPO / "target"), str(dst / "target"))
    for cmd in (
        ["git", "init", "-q"],
        ["git", "add", "-A"],
        ["git", "-c", "user.name=acceptance", "-c", "user.email=acceptance@localhost",
         "-c", "commit.gpgsign=false", "commit", "-q", "-m", "acceptance snapshot"],
    ):
        r = run(cmd, dst, timeout=120)
        assert r.returncode == 0, " ".join(cmd) + " failed:\n" + r.out
    return dst


def records(root, epic):
    d = Path(root) / "results" / "metrics" / epic
    return set(d.glob("*.json")) if d.is_dir() else set()


def single_new_record(testcase, root, epic, before):
    new = sorted(records(root, epic) - before)
    testcase.assertEqual(len(new), 1, "expected exactly one new %s record, got %r" % (epic, new))
    return new[0], json.loads(new[0].read_text())


def metric(testcase, record, name):
    found = [m for m in record.get("metrics", []) if isinstance(m, dict) and m.get("name") == name]
    testcase.assertEqual(len(found), 1, "metric %s not found exactly once in %r" % (name, record.get("metrics")))
    m = found[0]
    testcase.assertIsInstance(m.get("value"), (int, float))
    testcase.assertNotIsInstance(m.get("value"), bool)
    return m


def find_strings(obj, key):
    """All string values stored under `key`, or in a metric entry whose name is `key`."""
    out = []
    if isinstance(obj, dict):
        for k, v in obj.items():
            if k == key and isinstance(v, str):
                out.append(v)
        if obj.get("name") == key:
            out += [v for k, v in obj.items() if k != "name" and isinstance(v, str)]
        for v in obj.values():
            out += find_strings(v, key)
    elif isinstance(obj, list):
        for v in obj:
            out += find_strings(v, key)
    return out


def all_strings(obj):
    if isinstance(obj, str):
        return [obj]
    if isinstance(obj, dict):
        return [s for v in obj.values() for s in all_strings(v)]
    if isinstance(obj, list):
        return [s for v in obj for s in all_strings(v)]
    return []


def load_toml(path):
    text = Path(path).read_text()
    try:
        import tomllib
        return tomllib.loads(text)
    except ImportError:
        pass
    # Minimal fallback for flat tables with string/int/float/bool values.
    data = {}
    table = data
    for line in text.splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        m = re.fullmatch(r"\[([A-Za-z0-9_.\-]+)\]", line)
        if m:
            table = data
            for part in m.group(1).split("."):
                table = table.setdefault(part, {})
            continue
        m = re.match(r'([A-Za-z0-9_\-]+)\s*=\s*("(?:[^"\\]|\\.)*"|[^#\s]+)', line)
        if not m:
            continue
        raw = m.group(2)
        if raw.startswith('"'):
            val = json.loads(raw)
        elif raw in ("true", "false"):
            val = raw == "true"
        else:
            try:
                val = int(raw)
            except ValueError:
                try:
                    val = float(raw)
                except ValueError:
                    val = raw
        table[m.group(1)] = val
    return data


def sha256_file(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()
