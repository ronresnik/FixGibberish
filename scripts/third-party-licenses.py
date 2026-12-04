#!/usr/bin/env python3
"""Write THIRD_PARTY_LICENSES.md: the license texts of every crate compiled
into the FixGibberish binaries (macOS and Windows), as their MIT / Apache /
BSD / Zlib terms require when distributing binaries.

    python3 -I scripts/third-party-licenses.py
"""
import json
import pathlib
import subprocess

ROOT = pathlib.Path(__file__).resolve().parent.parent
TARGETS = ["aarch64-apple-darwin", "x86_64-apple-darwin", "x86_64-pc-windows-msvc", "aarch64-pc-windows-msvc"]
NAMES = ("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE")


def runtime_packages():
    """Packages reachable through normal (non-dev, non-build) deps on any target."""
    ids = set()
    pkgs = {}
    for target in TARGETS:
        meta = json.loads(subprocess.check_output(
            ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target], cwd=ROOT))
        pkgs.update({p["id"]: p for p in meta["packages"]})
        nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
        stack = [m for m in meta["workspace_members"] if pkgs[m]["name"] == "fixgibberish"]
        while stack:
            cur = stack.pop()
            if cur in ids:
                continue
            ids.add(cur)
            for dep in nodes[cur]["deps"]:
                if any(k["kind"] is None for k in dep["dep_kinds"]):
                    stack.append(dep["pkg"])
    members = {p["id"] for p in pkgs.values() if p["source"] is None}
    return sorted((pkgs[i] for i in ids - members), key=lambda p: (p["name"], p["version"]))


def main():
    groups = {}  # license text -> [package labels]
    unfiled = []
    for p in runtime_packages():
        folder = pathlib.Path(p["manifest_path"]).parent
        files = sorted(f for f in folder.iterdir() if f.is_file() and f.name.upper().startswith(NAMES))
        label = f"{p['name']} {p['version']} ({p.get('license') or 'see text'})"
        if p.get("repository"):
            label += f" <{p['repository']}>"
        if not files:
            unfiled.append((p, label))
        for f in files:
            groups.setdefault(f.read_text(errors="replace").strip(), []).append(label)

    # Crates published without license files: use the upstream repository's
    # license file (kept in scripts/license-overrides/, fetched from the repo).
    overrides = {"https://github.com/madsmtm/objc2": ("madsmtm-objc2-MIT.txt", "MIT")}
    for p, label in unfiled:
        name, spdx = overrides.get(p.get("repository") or "", (None, None))
        if not name or spdx not in (p.get("license") or ""):
            raise SystemExit(f"no license text for {label}")
        text = (ROOT / "scripts" / "license-overrides" / name).read_text().strip()
        groups.setdefault(text, []).append(f"{label} — used under {spdx}")

    out = ["# Third-party licenses", "",
           "FixGibberish includes the open-source components listed below, each used "
           "under its own license. Every distinct license text appears once, followed by "
           "the components it applies to. Source code for each component is available at "
           "the linked repository (this also satisfies MPL-2.0 §3.2 for unmodified files).", ""]
    for i, (text, labels) in enumerate(sorted(groups.items(), key=lambda kv: kv[1][0]), 1):
        out.append(f"## License text {i}")
        out.append("")
        out += [f"- {l}" for l in sorted(set(labels))]
        out += ["", "```text", text, "```", ""]
    (ROOT / "THIRD_PARTY_LICENSES.md").write_text("\n".join(out) + "\n")
    n = sum(len(set(v)) for v in groups.values())
    print(f"wrote THIRD_PARTY_LICENSES.md: {n} entries, {len(groups)} distinct texts")


if __name__ == "__main__":
    main()
