#!/usr/bin/env python3
"""Playtest an oink bundle through the CLI and audit story reachability.

The driver runs `oink run BUNDLE --seed N --choices ... --plain` per walk.
It asserts exit 0, empty stderr, expected text, and the ending line when
the walk must end. A seed search tries seeds until a wanted outcome appears.
The audit parses story.ink: every divert target exists, every knot is
reachable from the start, and every listed section has a reachable knot.

Walk file schema:
{
  "walks": [
    {"name": "load", "choices": null},
    {"name": "main", "seed": 7, "choices": [1, 2],
     "expect": ["text"], "forbid": ["text"], "expect_end": true,
     "search": {"expect": "outcome text", "seeds": 40}}
  ],
  "audit": {"knot_prefix": "section_", "sections": ["1", "2"]}
}

choices null runs with empty stdin: a load check. search overrides seed.
During a fight, scripted picks resolve the engine action menu, and the
placeholder choice consumes no pick.
"""
from __future__ import annotations

import argparse
import json
import re
import shutil
import subprocess
import sys
from pathlib import Path

THE_END = "~ La tua vita e la tua missione terminano qui ~"
KNOT = re.compile(r"^===\s+([A-Za-z_]\w*)\s*===\s*$", re.MULTILINE)
DIVERT = re.compile(r"->\s*(END|DONE|[A-Za-z_]\w*)")


def resolve_binary(explicit: str | None):
    repo_root = Path(__file__).resolve().parents[4]
    if explicit:
        return [explicit], None
    found = shutil.which("oink")
    if found:
        return [found], None
    debug = repo_root / "target" / "debug" / "oink"
    if debug.is_file():
        return [str(debug)], None
    return ["cargo", "run", "-q", "-p", "oink-cli", "--"], repo_root


def run_once(cmd, bundle: Path, seed, choices, cwd):
    args = list(cmd) + ["run", str(bundle), "--plain"]
    if choices is not None:
        args += ["--choices", ",".join(str(c) for c in choices)]
    if seed is not None:
        args += ["--seed", str(seed)]
    return subprocess.run(
        args, capture_output=True, text=True,
        stdin=subprocess.DEVNULL, timeout=180, cwd=cwd,
    )


def check_walk(walk: dict, proc) -> list[str]:
    problems = []
    if proc.returncode != 0:
        problems.append(f"exit {proc.returncode}: {proc.stderr.strip()[:400]}")
    if proc.stderr.strip():
        problems.append(f"stderr: {proc.stderr.strip()[:400]}")
    for want in walk.get("expect", []):
        if want not in proc.stdout:
            problems.append(f"missing text: {want!r}")
    for bad in walk.get("forbid", []):
        if bad in proc.stdout:
            problems.append(f"forbidden text: {bad!r}")
    if walk.get("expect_end") and not proc.stdout.rstrip().endswith(THE_END):
        problems.append("no ending line")
    return problems


def run_walk(cmd, bundle: Path, walk: dict, cwd):
    search = walk.get("search")
    if search:
        limit = int(search.get("seeds", 40))
        for seed in range(1, limit + 1):
            proc = run_once(cmd, bundle, seed, walk.get("choices"), cwd)
            if search["expect"] in proc.stdout and not check_walk(walk, proc):
                return seed, []
        return None, [f"seed search 1..{limit} never produced {search['expect']!r}"]
    seed = walk.get("seed")
    proc = run_once(cmd, bundle, seed, walk.get("choices"), cwd)
    return seed, check_walk(walk, proc)


def audit(story: Path, spec: dict) -> dict:
    text = story.read_text(encoding="utf-8")
    matches = list(KNOT.finditer(text))
    start_block = text[:matches[0].start()] if matches else text
    # Ink does not enter the first knot on its own. The opening must hold
    # flow content or a divert, so parse only what the start block diverts to.
    edges = {"$start": set(DIVERT.findall(start_block))}
    for i, match in enumerate(matches):
        end = matches[i + 1].start() if i + 1 < len(matches) else len(text)
        edges[match.group(1)] = set(DIVERT.findall(text[match.end():end]))
    names = set(edges) - {"$start"}
    missing = sorted(
        {t for targets in edges.values() for t in targets
         if t not in names and t not in {"END", "DONE"}}
    )
    reach: set[str] = set()
    stack = ["$start"]
    while stack:
        node = stack.pop()
        if node in reach:
            continue
        reach.add(node)
        stack.extend(edges.get(node, ()))
    unreachable = sorted(names - reach)
    prefix = spec.get("knot_prefix", "section_")
    sections = spec.get("sections", [])
    missing_sections = [s for s in sections if f"{prefix}{s}" not in names]
    unreachable_sections = [
        s for s in sections
        if f"{prefix}{s}" in names and f"{prefix}{s}" not in reach
    ]
    return {
        "ok": not (missing or unreachable or missing_sections or unreachable_sections),
        "knots": len(names),
        "reachable": len(names & reach),
        "missing_targets": missing,
        "unreachable_knots": unreachable,
        "missing_sections": missing_sections,
        "unreachable_sections": unreachable_sections,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bundle", type=Path)
    parser.add_argument("--walks", type=Path, required=True)
    parser.add_argument("--bin", help="path to the oink binary")
    parser.add_argument("--audit-only", action="store_true")
    args = parser.parse_args()
    if not args.bundle.is_dir():
        sys.exit(f"bundle is not a directory: {args.bundle}")
    spec = json.loads(args.walks.read_text(encoding="utf-8"))
    cmd, cwd = resolve_binary(args.bin)
    failures = 0
    if not args.audit_only:
        for walk in spec.get("walks", []):
            seed, problems = run_walk(cmd, args.bundle, walk, cwd)
            label = f"seed {seed}" if seed is not None else "no seed"
            print(f"{'FAIL' if problems else 'PASS'} {walk['name']} ({label})")
            for problem in problems:
                print(f"    {problem}")
                failures += 1
    if spec.get("audit"):
        report = audit(args.bundle / "story.ink", spec["audit"])
        print(json.dumps(report, indent=2))
        if not report["ok"]:
            failures += 1
    print(f"{failures} failure(s)")
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()
