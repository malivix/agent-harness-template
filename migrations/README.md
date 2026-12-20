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

# Adds the pack to `packs` of harness/project.toml when the lock holds one of the pack's
# install paths as a template file, so the upgrade keeps those files. Unlike the steps above,
# it runs on every upgrade, whatever the versions: it only adds a pack, and once the pack owns
# the files the step no longer applies.
[[adopt_pack]]
pack = "standards"
```

`harness upgrade --check` lists the migrations it would run and changes nothing.
