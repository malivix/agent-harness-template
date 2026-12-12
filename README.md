# agent-harness-template

A ready-made harness for projects where AI coding agents (Claude Code and Codex) do most of the
work. It gives a project:

- **rules with IDs**: standards for code, tests, docs, security and git, each with a named check;
- **checks that run**: one gate runner, `harness`, run by agents, git hooks and CI;
- **agent setup**: `AGENTS.md`, skills, subagents and permissions for both agents, generated
  from one policy file so the two always match;
- **autonomy**: agents work and merge alone on reversible work, and batch the rest into one owner
  queue;
- **self-improvement**: failures are logged, and repeated ones become small, reviewed harness
  changes;
- **upgrades**: a project takes new template versions without losing its own edits.

It works in any language (packs: `rust`, `python`, `typescript`, `go`) and any layout: a folder
with no git, one repo, a monorepo, or a folder of several repos.

## Quick start

### 1. Install the runner (once per machine)

You need a Rust toolchain to build it; the projects you use it on do not.

```bash
git clone https://github.com/malivix/agent-harness-template.git ~/src/agent-harness-template
```

```bash
cargo install --locked --path ~/src/agent-harness-template/runner
```

```bash
harness doctor
```

(`harness doctor` lists any missing setup; run it again inside a project after step 2.)

### 2. Add the harness to a project

Run this at the project root. It detects the language packs from the files it finds.

```bash
harness init --from ~/src/agent-harness-template --name my-project --owner @my-github-login
```

Give your own GitHub login, with or without the `@`: only that account can `/approve`. Your own
files stay, and `init` prints each thing it changes or leaves for you to settle
([guide](docs/guide/README.md#31-a-project-with-its-own-files)).

Other layouts:

| Your project | Command |
| --- | --- |
| a folder with no git | `harness init --from … --layout folder --vcs none` |
| one git repo | `harness init --from …` |
| a monorepo | `harness init --from … --layout monorepo`, then add `[[unit]]` rows to `harness/project.toml` |
| a folder of repos | `harness init --from … --layout multi-repo` at the folder, then `harness init --from …` in each repo |

To choose packs yourself, add `--packs rust,typescript`. To add one later, run
`harness upgrade --from ~/src/agent-harness-template --packs python`.

### 3. Install the pinned tools and run the checks

```bash
harness tools install
```

```bash
harness verify fast
```

Fix what fails, then commit the result.

### 4. Turn on the owner-only parts

These steps are yours; agents are not allowed to do them.

```bash
git config core.hooksPath .githooks
```

- On GitHub, protect the default branch: require the `required` CI check and a code-owner review.
  This review, with CI running the checks from the default branch, is what stops an agent from
  weakening the checks. Local hooks only catch mistakes. Without the review, `/approve` still
  gates protected paths, but a pull request that edits its own CI workflow can make `required`
  pass (ruling R-88). This repo runs that way.
- To approve a pull request that changes a protected or core path, comment `/approve` on it;
  the `owner-approval` workflow marks the head commit approved and reruns the failed CI jobs.

### 5. Hand work to agents

Start Claude Code or Codex in the project and give it a task. The agent reads `AGENTS.md`, works on
a branch, runs `harness verify fast`, opens a pull request, gets an independent review and merges
when CI is green, unless the change needs you. When it needs you, it adds the item to
`docs/owner-queue.md` and keeps working on other things. Read that file when you have time; it
holds every open question.

## Everyday commands

| Command | Use it to |
| --- | --- |
| `harness verify fast` | run the quick checks before a commit |
| `harness verify full` | run every check, as CI does |
| `harness doctor` | find setup problems |
| `harness sync` | regenerate agent config, hooks, CODEOWNERS and CI after you change `harness/` files |
| `harness upgrade --from ~/src/agent-harness-template` | take a new template version |
| `harness owner-queue list` | see what agents are waiting on |
| `harness improve` | turn repeated failures into improvement proposals |

## Learn more

- [Adoption guide](docs/guide/README.md): the full walk-through, the owner's job, upgrades and
  customization.
- [Design](docs/design.md): what the template does and why.
- [Rulings](docs/rulings.md): choices made during the build; any of them can be overruled.
- [Packs](docs/packs.md): how language support works and how to add a language.
- [Acceptance results](docs/guide/acceptance.md): what was tested and what was not.

## Status

Version 0.1.0. Built from the harness of the nexo project and tested on a copy of it, on a Python
folder with no git, a Rust and TypeScript monorepo, and a folder of repos. CI runs the `fast`
and `full` checks on every pull request and push to `main`, and the scheduled checks daily. The
fixes from two independent security reviews are merged; the gaps they left open are listed in
[docs/rulings.md](docs/rulings.md) (R-63, R-68). No project outside this repo uses it yet.

## License

No license is chosen yet. Until one is added, all rights are reserved.
