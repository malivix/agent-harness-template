# Project name

Describe the project and its users in one sentence.

## Start here

Read [AGENTS.md](AGENTS.md) before you make a change. For the first installation, use the [installation procedure](docs/runbooks/install-harness.md).

## Check the harness

1. Run `harness doctor`. Check the tool versions and the Git hook status. Look for `doctor: ok`.
2. Run `harness check-harness`. Look for `harness: ok`.
3. Run `harness verify fast`. For the full tier, run `harness verify full`.
4. Check for `0 failed, 0 unknown` in each summary. Identify the steps that did not run.

At a [workspace root](docs/layouts.md#multi-repo-workspace), check the count after `workspace: PASS`. Zero runs give no evidence.

## More

- [Architecture map](ARCHITECTURE.md)
- [How to report a vulnerability](SECURITY.md)
- [Threat model](THREATS.md)
- [Design, plans and standards](docs/README.md)

The rule files behind the rule IDs (CODE, TEST, HAR, QM and others) are the opt-in standards pack. Add them with `harness upgrade --packs standards`.
