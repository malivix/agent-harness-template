# Project name

Describe the project and its users in one sentence.

## Start here

Read [AGENTS.md](AGENTS.md) before you make a change.

## Check the harness

1. Run `harness doctor`. Check the tool versions. Look for `doctor: ok`.
2. Run `harness check-harness`. Look for `harness: ok`.
3. Run `harness verify`. Look for `verify passed` in the last line. Read which checks only CI runs.

At a workspace root, check the count after `workspace: PASS`. Zero runs give no evidence.

## More

The project documentation scaffolding (architecture map, security policy, threat model, ADR and plan templates, runbooks, layout and improvement guides) is the opt-in docs pack. Add it with `harness upgrade --packs docs`.

The rule files behind the rule IDs (CODE, TEST, HAR, QM and others) are the opt-in standards pack. Add them with `harness upgrade --packs standards`.
