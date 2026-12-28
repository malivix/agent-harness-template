# Migrations

`harness upgrade` runs each `migrations/<version>.toml` whose version is above the project's
`harness/harness.lock` `template_version` and at most the new template's `VERSION`, in version
order, before it plans the file actions. A migration handles what a digest compare cannot see:
a file that moved, a key that moved in a local file, and template files that a pack now
installs. Status: **Proposed** format.

```toml
version = 1

# Moves a project file and its lock row. Skipped when `from` is missing or `to` exists.
[[rename]]
from = "docs/standards/old-name.md"
to = "docs/standards/new-name.md"

# Moves one key of a TOML file the project owns, with its value text. `from` and `to` are
# `<table>.<key>`; a top-level key has no table part. Skipped when `from` is missing.
[[move_key]]
file = "harness/project.toml"
from = "docs.old_key"
to = "paths.new_key"

# Adds the pack to `packs` of harness/project.toml when the lock holds `held` as a template
# file, so the upgrade keeps those files. Name a file that no later template gave every project. Unlike the steps above,
# it runs on every upgrade, whatever the versions: it only adds a pack, and once the pack owns
# the files the step no longer applies.
[[adopt_pack]]
pack = "standards"
held = "docs/standards/README.md"
```

Removing a pack is not supported: taking its name out of `packs` in `harness/project.toml`
changes nothing, because the lock keeps the pack, so its files stay and keep their updates.

Run an upgrade that adopts a pack with a runner that reads the step. A runner from before the
step (rulings R-342, R-343) plans the moved files as dropped: it leaves those that the
project's docs link outside the lock and removes the unedited rest. `harness upgrade --packs
<pack>` with a current runner then adds the removed files and takes them all back into the lock.

A runner built between the packs-standards change (R-342) and the packs-docs change (R-343) classes a moved local file as a pack file and replaces a file the project had before `init` (restore it from git), so run the upgrade with a runner that has the `as_local` fix.

`agents-md-sections.txt` lists every text that the template shipped for the sections of `AGENTS.md` below the managed block. An upgrade replaces a section that still holds one of them.

`local-files.txt` lists every text that the template shipped for a file of class local that it no longer ships. An upgrade removes such a file while it still holds one of them, and no other local file.

`harness upgrade --check` lists the migrations it would run and changes nothing.
