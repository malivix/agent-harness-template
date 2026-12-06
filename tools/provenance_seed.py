"""Seed docs/provenance.toml from a nexo checkout and the standards report.

Run once per extraction: python3 -I tools/provenance_seed.py <nexo-dir> <out-file>
Every nexo item gets a row: kind, id, target, action, reason. `check` mode (later, in the
runner tests) fails when a nexo item has no row.
"""
import re, subprocess, sys, pathlib, fnmatch

nexo = pathlib.Path(sys.argv[1]); out = pathlib.Path(sys.argv[2])
report = pathlib.Path(__file__).resolve().parent.parent / ".private/research-extraction/standards.md"  # local-only input

# --- rule classes from the standards report tables -------------------------------------------
cls = {}
for line in report.read_text().splitlines():
    m = re.match(r"\| ((?:[A-Z]+)-\d+[a-z]?(?:\.[a-z0-9-]+)?) \| (\d+) \| (\w+) \| (.*?) \| (.*?) \| (GENERIC|LANG-RUST|PROJECT)[^|]*\| ?(.*?) ?\|", line)
    if m:
        cls[m.group(1)] = (m.group(3), m.group(4), m.group(6), m.group(7))

# --- rule IDs from nexo headings --------------------------------------------------------------
rules = []
for f in sorted((nexo / "docs/standards").glob("*.md")):
    for line in f.read_text().splitlines():
        m = re.match(r"#{2,4} ([A-Z]+-\d+[a-z]?)\b\s*(.*)", line)
        if m:
            rules.append((m.group(1), f.name, m.group(2)))
qm_rows = {}
for line in report.read_text().splitlines():
    if re.match(r"\| QM-\d+", line):
        c = [x.strip() for x in line.strip().strip("|").split("|")]
        qm_rows.setdefault(c[0], (c[2], c[3], c[8], c[9] if len(c) > 9 else ""))
qm = sorted(qm_rows, key=lambda i: [int(x) if x.isdigit() else x for x in re.split(r"[-.]", i)])

RUST_FILES = {"code.md", "async.md"}
def rule_row(rid, fname, title):
    status, _, klass, note = cls.get(rid, ("?", "", "?", ""))
    if status.lower().startswith("retired"):
        return "retired", "", "retired in nexo; kept as a retired ID so it is never reused (STD-01)"
    if klass == "PROJECT":
        return "drop", "", "nexo product rule" + (f": {note}" if note else "")
    if klass == "LANG-RUST":
        return "pack", f"packs/rust/standards/{fname}#{rid}", note or "Rust construct or cargo tool"
    if klass == "GENERIC":
        stage = "proposed" if status.lower().startswith("proposed") else "keep"
        return stage, f"template/docs/standards/{fname}#{rid}", note
    return "review", "", "class not found in standards report"

# --- files ------------------------------------------------------------------------------------
files = subprocess.run(["git", "-C", str(nexo), "ls-files"], capture_output=True, text=True, check=True).stdout.split()
FILE_RULES = [  # first match wins: (glob, action, target, reason)
    ("crates/AGENTS.md", "pack", "packs/rust/AGENTS.md", "nested map for code units"),
    ("crates/*/clippy.toml", "pack", "packs/rust/files/clippy.pure-crate.toml", "pure-crate pattern kept as one generic file"),
    ("crates/*", "drop", "", "nexo product code"),
    ("Cargo.lock", "drop", "", "nexo lockfile"),
    ("docs/product/*", "drop", "", "nexo product docs; template ships an empty product/ skeleton"),
    ("docs/architecture/*", "skeleton", "template/docs/architecture/architecture.md", "product design; template ships a skeleton"),
    ("ARCHITECTURE.md", "skeleton", "template/ARCHITECTURE.md", "product map; template ships a skeleton"),
    ("THREATS.md", "skeleton", "template/THREATS.md", "format kept, nexo threats dropped"),
    ("SECURITY.md", "generalize", "template/SECURITY.md", "owner contact comes from project.toml"),
    ("README.md", "skeleton", "template/README.md", "nexo readme; template ships a skeleton"),
    ("LICENSE-*", "drop", "", "licence is the project's choice (LIC rules stay)"),
    ("docs/decisions/_template.md", "keep", "template/docs/decisions/_template.md", "ADR format"),
    ("docs/decisions/README.md", "generalize", "template/docs/decisions/README.md", "one rule for the next ADR number (standards report 6.7)"),
    ("docs/decisions/0*", "example", "docs/guide/examples/", "nexo ADR; kept only as a format example in the guide"),
    ("docs/plans/active/.gitkeep", "keep", "template/docs/plans/active/.gitkeep", ""),
    ("docs/plans/*", "example", "template/docs/plans/_template.md", "nexo plan; format extracted into the missing plan template (report 6.1)"),
    ("docs/research/spikes/*", "example", "docs/research/nexo-spikes.md", "nexo spike; findings that justify a generic rule are cited in that rule's research note"),
    ("docs/research/tools/*", "drop", "", "nexo product competitor research"),
    ("docs/research/topics/quality-*", "keep", "template/docs/research/background/", "generic research behind the standards"),
    ("docs/research/topics/agent-harness.md", "keep", "docs/research/background/agent-harness.md", "harness research, template repo docs"),
    ("docs/research/topics/rust-quality.md", "pack", "packs/rust/docs/research/rust-quality.md", "Rust research"),
    ("docs/research/topics/ci-cache.md", "keep", "template/docs/research/background/ci-cache.md", "generic CI research"),
    ("docs/research/topics/*", "drop", "", "nexo product research"),
    ("docs/research/tools-not-adopted.md", "drop", "", "nexo product research"),
    ("docs/research/critic.md", "drop", "", "nexo product research"),
    ("docs/research/feature-matrix.md", "drop", "", "nexo product research"),
    ("docs/research/open-spikes.md", "skeleton", "template/docs/research/open-spikes.md", "format kept"),
    ("docs/superpowers/*", "drop", "", "nexo first design spec (plugin output)"),
    ("docs/quality/history.jsonl", "generalize", "template/docs/quality/history.jsonl", "written by the runner from the first ratchet (report 6.4)"),
    ("docs/standards/*", "generalize", "template/docs/standards/ + packs/rust/standards/", "split per rule; see rule rows"),
    ("docs/runbooks/*", "generalize", "template/docs/runbooks/", "commands become `harness ...`"),
    ("docs/README.md", "generalize", "template/docs/README.md", "docs index"),
    ("AGENTS.md", "generated", "template/AGENTS.md (managed section)", "values from project.toml"),
    ("CLAUDE.md", "keep", "template/CLAUDE.md", "@AGENTS.md import"),
    ("crates/AGENTS.md", "pack", "packs/rust/AGENTS.md", "nested map for code units"),
    ("xtask/AGENTS.md", "generalize", "runner/AGENTS.md", "nested map for the runner"),
    (".agents/*", "generalize", "template/.agents/", "skills and agents; `cargo xtask` becomes `harness`"),
    (".claude/rules/rust.md", "pack", "packs/rust/rules/rust.md", ""),
    (".claude/rules/crates.md", "pack", "packs/rust/rules/crates.md", ""),
    (".claude/rules/dependencies.md", "generalize", "template/.claude/rules/dependencies.md", "lockfile names per pack"),
    (".claude/rules/*", "generalize", "template/.claude/rules/", ""),
    (".claude/settings.json", "generated", "harness sync <- policy.toml", "Claude/Codex parity (agents report)"),
    (".claude/*", "keep", "template/.claude/", "symlinks to .agents"),
    (".codex/*", "generated", "harness sync <- policy.toml", "Claude/Codex parity"),
    (".githooks/*", "generated", "harness sync", "calls `harness hook`"),
    (".github/CODEOWNERS", "generated", "harness sync <- policy.toml", "one source with protected paths (report 6.6)"),
    (".github/workflows/*", "generated", "harness sync <- project.toml [ci]", "runner label, toolchain from config"),
    (".gitattributes", "keep", "template/.gitattributes", ""),
    (".gitignore", "generalize", "template/.gitignore", "adds .claude/worktrees/ (agents report)"),
    (".worktreeinclude", "keep", "template/.worktreeinclude", ""),
    (".cargo/config.toml", "pack", "packs/rust/files/.cargo/config.toml", "alias dropped; min publish age kept"),
    (".config/nextest.toml", "pack", "packs/rust/files/.config/nextest.toml", ""),
    ("Cargo.toml", "pack", "packs/rust/files/Cargo.toml.fragment", "workspace lints, profiles (+ overflow-checks, SEC-04)"),
    ("clippy.toml", "pack", "packs/rust/files/clippy.toml", "QM-11 bools mismatch resolved (configs report)"),
    ("deny.toml", "pack", "packs/rust/files/deny.toml", "layer wrappers generated from architecture.toml"),
    ("rustfmt.toml", "pack", "packs/rust/files/rustfmt.toml", ""),
    ("rust-toolchain.toml", "pack", "packs/rust/files/rust-toolchain.toml", "version from project.toml"),
    ("supply-chain/*", "pack", "packs/rust/files/supply-chain/", ""),
    ("harness/gates.toml", "seed", "packs/*/pack.toml [[gates]] -> harness/gates.toml", "steps split per pack"),
    ("harness/quality.toml", "seed", "packs/*/pack.toml [[quality]]", "rows split per pack"),
    ("harness/tools.toml", "seed", "packs/*/pack.toml [[tools]]", ""),
    ("harness/protected.toml", "generalize", "harness/policy.toml [protected]", "merged into the policy file"),
    ("harness/architecture.toml", "pack", "packs/rust/harness/architecture.toml", "layer model; units generalize later"),
    ("harness/allowlist.toml", "generalize", "harness/dependencies.toml", "read by no code today; template checks it (xtask report)"),
    ("harness/components.toml", "generalize", "harness/components.toml", "read by no code today; kept as data"),
    ("harness/milestones.toml", "generalize", "harness/milestones.toml", "accept command, patterns in project.toml"),
    ("xtask/src/*", "generalize", "runner/src/", "engine extracted; policy constants to project.toml"),
    ("xtask/tests/*", "generalize", "runner/tests/", "tests on nexo files become fixtures"),
    ("xtask/*", "generalize", "runner/", ""),
]
def file_row(p):
    for g, a, t, r in FILE_RULES:
        if fnmatch.fnmatch(p, g):
            return a, t, r
    return "review", "", "no rule"

def q(s): return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'
lines = ["# Provenance: every nexo item and where it went. Generated by tools/provenance_seed.py,",
         "# then edited by hand. Actions: keep, generalize, pack, generated, seed, skeleton, example,",
         "# proposed, retired, drop, review. `review` must reach zero before S7.", ""]
for p in files:
    a, t, r = file_row(p)
    lines += ["[[file]]", f"path = {q(p)}", f"action = {q(a)}", f"target = {q(t)}", f"reason = {q(r)}", ""]
for rid, fname, title in rules:
    a, t, r = rule_row(rid, fname, title)
    lines += ["[[rule]]", f"id = {q(rid)}", f"title = {q(title)}", f"action = {q(a)}", f"target = {q(t)}", f"reason = {q(r)}", ""]
for rid in qm:
    status, summary, klass, note = qm_rows[rid]
    klass = klass.split()[0] if klass else "?"
    a = {"GENERIC": "keep", "LANG-RUST": "pack", "PROJECT": "drop"}.get(klass, "review")
    if "retired" in status.lower(): a = "retired"
    elif "never" in status.lower(): a = "retired"
    tgt = {"keep": "template/docs/standards/quality-measures.md", "pack": "packs/rust/standards/quality-measures.md"}.get(a, "")
    lines += ["[[measure]]", f"id = {q(rid)}", f"action = {q(a)}", f"target = {q(tgt)}", f"reason = {q(note)}", ""]
retired_qm = {"QM-30","QM-110","QM-31","QM-32","QM-62","QM-83","QM-154","QM-155","QM-156","QM-157",
    "QM-158","QM-159","QM-99","QM-104","QM-101","QM-102","QM-106","QM-108.listed","QM-111","QM-112","QM-207"}
for rid in sorted(retired_qm - set(qm)):
    lines += ["[[measure]]", f"id = {q(rid)}", 'action = "retired"', 'target = "template/docs/standards/quality-measures.md (retired table)"',
              'reason = "retired in nexo; ID never reused"', ""]
lines += ["[[measure]]", 'id = "QM-115..QM-129, QM-187"', 'action = "retired"', 'target = ""', 'reason = "never used in nexo; template keeps the gap"', ""]

# --- engine items, agent items and resolutions -------------------------------------------------
ITEMS = [
 # (kind, id, action, target, reason)
 ("command","verify","generalize","harness verify","tiers, merge-base core run; cargo metadata becomes an optional package provider"),
 ("command","check-harness","generalize","harness check-harness","lints the harness files"),
 ("command","check","keep","harness check <id>",""),
 ("command","doctor","generalize","harness doctor","toolchain probes from project.toml; adds drift, agent parity, runner pin"),
 ("command","tools install","generalize","harness tools install","install kinds cargo, binary, npm, pipx, go"),
 ("command","pinned","keep","harness pinned","re-injects Safety and Done after compaction"),
 ("command","workon","generalize","harness workon [<repo>] <type>/<name>","multi-repo aware; no-git falls back to a snapshot"),
 ("command","commit-msg","keep","harness commit-msg",""),
 ("command","blocked","keep","harness blocked","also the headless ask-means-deny record"),
 ("command","ratchet update","keep","harness ratchet update",""),
 ("command","bench","generalize","harness bench","harness benchmark per HAR-15"),
 ("command","accept","generalize","harness accept <milestone>","test runner from the pack, not nextest only"),
 ("command","hook","generalize","harness hook <name>","format and lint hooks driven by pack rules"),
 ("command","evidence (named, missing)","drop","","referenced in doc comments only; removed by owner (bc22ba3)"),
 ("command","gen (named in API-10, missing)","review","","owner question: build it or drop the rule text"),
 ("check","unsafe-scope","pack","packs/rust","QM-33; syn-based"),
 ("check","commits","generalize","core","QM-91; types, trailers, code globs from project.toml"),
 ("check","fails-first","generalize","core + per-pack test-run matcher","QM-213; Rust version in packs/rust"),
 ("check","agents-md","generalize","core","QM-96; limits and sections from project.toml"),
 ("check","links","generalize","core","QM-82; doc scope and extensions from project.toml"),
 ("check","test-integrity","generalize","core (test lists) + packs/rust (syn)","QM-40 family"),
 ("check","protected-diff","generalize","core","QM-108 family; CORE_PATHS to policy.toml with a compiled floor"),
 ("step","fmt","pack","packs/rust",""),("step","clippy","pack","packs/rust",""),("step","test","pack","packs/rust","each pack has its own test step"),
 ("step","doctest","pack","packs/rust",""),("step","test-all","pack","packs/rust",""),("step","deps-policy","pack","packs/rust","+ advisories in CI (configs report)"),
 ("step","diff-coverage","pack","packs/rust","generic lcov parser for other packs"),
 ("hook","format","generalize","harness hook format","per-glob rules from packs; edition read from manifest"),
 ("hook","clippy","generalize","harness hook lint","per-glob rules from packs"),
 ("hook","test-runs","generalize","harness hook test-runs","added to Codex too (agents report)"),
 ("hook","pinned (PostCompact)","generalize","harness hook pinned","added to Claude too"),
 ("hook","doctor (SessionStart)","keep","harness hook doctor",""),
 ("skill","address-pr-comments","generalize","template/.agents/skills","allow `gh api` in policy (agents report)"),
 ("skill","debug-a-failure","keep","template/.agents/skills",""),
 ("skill","review-change","generalize","template/.agents/skills","default branch from project.toml, not origin/main"),
 ("skill","ship-a-change","generalize","template/.agents/skills","autonomy tiers decide merge"),
 ("skill","write-docs","generalize","template/.agents/skills","one ADR numbering rule"),
 ("skill","write-test","keep","template/.agents/skills",""),
 ("agent","reviewer","keep","template/.agents/agents",""),
 ("agent","fresh-reader","keep","template/.agents/agents","WR-14"),
 # Proposed resolutions of docs-versus-repo disagreements (standards report section 6)
 ("resolution","6.1 plan template missing","proposed","template/docs/plans/_template.md","create it from DOC-05 plus the optional sections"),
 ("resolution","6.2 DOC-02 header forms","proposed","template/docs/standards/docs.md","one header form: Status, Owner, Date lines"),
 ("resolution","6.3 plan sections beyond DOC-05","proposed","template/docs/standards/docs.md","DOC-05 lists required and optional sections"),
 ("resolution","6.4 empty protected history.jsonl","proposed","runner","runner writes it from the first ratchet run"),
 ("resolution","6.5 section number gaps","proposed","template/docs/standards/","renumber in the template; no nexo anchors to keep"),
 ("resolution","6.6 CODEOWNERS vs protected.toml","proposed","harness sync","both generated from policy.toml"),
 ("resolution","6.7 ADR numbering","proposed","template/docs/decisions/README.md","next number = highest file number + 1"),
 ("resolution","6.8 README milestone","proposed","","nexo-only; nothing to carry"),
 ("resolution","6.9 citations of retired IDs","proposed","template/docs/standards/","drop the citations"),
 ("resolution","6.10 no scheduled step for QM-82","proposed","packs/core [[scheduled]]","ship a scheduled link check"),
 ("resolution","6.11 Unmet today notes","proposed","packs/rust","template starts compliant: overflow-checks, ranged pins, blocking bans"),
 ("resolution","6.12 xtask gen and QM-92","proposed","","owner question; QM-92 gets a row"),
 ("resolution","6.13 SECURITY.md contact","proposed","template/SECURITY.md","from project.toml [owner] contact"),
 ("resolution","6.14 missing harness files","proposed","","protected list names only files that exist; doctor reports others"),
 ("resolution","6.15 M1 harness defects","proposed","runner","fix each in the runner (see design D-8)"),
 ("resolution","cfg: CARGO_BUILD_WARNINGS only in gates.toml","proposed","packs/rust","also in .cargo/config.toml [build] warnings"),
 ("resolution","cfg: QM-11 bools 1 vs clippy 0","proposed","packs/rust/files/clippy.toml","follow the doc (1) unless the owner says 0"),
 ("resolution","cfg: nexo-sandbox lint table copy","proposed","packs/rust","test that copied lint tables equal the root"),
 ("resolution","agents: deny-list mismatch","proposed","harness sync","generated from one policy, parity test"),
 ("resolution","agents: hooksPath off by default","proposed","harness init","init sets core.hooksPath (owner-run step)"),
 ("resolution","agents: .claude/worktrees ignore","proposed","template/.gitignore",""),
]
for kind, iid, a, t, r in ITEMS:
    lines += ["[[item]]", f"kind = {q(kind)}", f"id = {q(iid)}", f"action = {q(a)}", f"target = {q(t)}", f"reason = {q(r)}", ""]
out.write_text("\n".join(lines))
from collections import Counter
print("files", len(files), Counter(file_row(p)[0] for p in files))
print("rules", len(rules), Counter(rule_row(*r)[0] for r in rules))
print("measures", len(qm), Counter((qm_rows[i][0], qm_rows[i][2].split()[0] if qm_rows[i][2] else "?") for i in qm))
