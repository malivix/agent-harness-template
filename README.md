# agent-harness-template

A harness that lets coding agents work alone and still deliver checked changes.
`harness`, a Rust program, installs project instructions, checks and CI workflows. Claude Code and Codex share them.

**Status:** version 0.3.0, experimental. Try it in a disposable project first. See the [open risks](docs/plans/active/next-steps.md).

```mermaid
flowchart LR
    template[This template and its packs] -->|harness init, upgrade| project[Your project]
    project --> text[Agent instructions and skills]
    project --> gates[Checks and limits]
    project -->|harness sync| ci[CI workflows and permissions]
    text --> agent[Agent]
    agent --> verify[harness verify]
    gates --> verify
    ci --> verify
    verify --> required[CI: required]
    required --> merge[Merge]
```

The agent edits, tests, opens the pull request, gets a review and merges without asking. The owner decides limits, dependencies and releases.

## Install

You need Git and [rustup](https://rustup.rs). To skip the build, [install a release](RELEASE.md) in place of these commands.

```sh
git clone https://github.com/malivix/agent-harness-template.git ~/src/agent-harness-template
(cd ~/src/agent-harness-template/runner && cargo install --locked --path . --bin harness)
export HARNESS_TEMPLATE_DIR="$HOME/src/agent-harness-template"
```

## Quick start

At the root of your project, on its default branch:

```sh
harness init --name my-project --owner @my-github-login
harness tools install --tier fast
harness verify fast
```

Expect `0 failed, 0 unknown`. `init` finds the languages, keeps your files and lists what needs attention. For a folder without Git, add `--layout folder --vcs none`.

Next, follow [the owner's job](docs/guide/README.md#5-the-owners-job) to protect the default branch. To use only the instruction text, without the runner, see the [text-only start](docs/guide/text-only-start.md).

## Everyday commands

| Task | Command |
| --- | --- |
| Start a change in its own worktree | `harness workon feat/<name>` |
| Check before handover | `harness verify fast` |
| Repeat one step | `harness verify fast --step <id>` |
| Run the slower checks | `harness verify full` |
| Check tools and Git settings | `harness doctor` |
| Regenerate or compare generated files | `harness sync`, `harness sync --check` |
| Preview an upgrade | `harness upgrade --check` |
| Add a language or standards pack | `harness upgrade --packs python` |
| See decisions that wait for the owner | `harness owner-queue list` |
| Stop on a wrong spec | `harness blocked "<reason>"` |

## Learn more

- [Adoption guide](docs/guide/README.md), [language packs](docs/packs.md) and [CI tools](docs/guide/ci-tools.md)
- [Design](docs/design.md) and [rulings](docs/rulings.md)
- [What the experiments established](docs/research/findings.md)
- [Changelog](CHANGELOG.md) and [releases](RELEASE.md)

## License

The owner has not selected a license. All rights reserved.
