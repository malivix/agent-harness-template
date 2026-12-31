# Proposed deletion of stateful resources

The [saved plan check](../guide/project-settings.md) reads proposed changes. It cannot say whether an operation ran, whether a backup exists or how much data would be lost.

## What we measured

We used Terraform 1.12.2 on Linux ARM64 and Apple silicon with the built-in terraform_data resource, local synthetic state and refresh disabled. We never applied a plan. The JSON gave the identity and action for all 20 pairs in each of four sets of input sizes. Those sizes came from changes in Rust, Go, Python and TypeScript. The plans themselves were synthetic.

The first independent sample exposed a problem. The prior state in the JSON reported the new address for a moved resource. The reader now uses the old address to compare the starting values. It rejects duplicate addresses before and after that conversion. It still reports a replacement at the proposed address.

A second author supplied a fresh sample. Each sample contained ten faulty proposals and twelve controls. We generated new plans for both revisions five times per sample on each system. Each run found all thirteen unapproved actions in the original sample and all fifteen in the fresh sample. No control produced a finding. Repeats used the same scenarios.

## Limits

The initial example pair for checking the reporting tool differed only in project settings. A tool that always reported the same problem passed. We changed the pair so its reports differ under one policy. Both systems then rejected all ten unsuitable replies, including the constant answer. A missing step stayed open alongside a confirmed finding. Interrupted output did not count.

Tests with two to four best merge bases kept earlier findings separate from new ones. A synthetic owner decision cleared just the matching action. The service supplying a plan must establish the scope of the operation and authenticate the owner. We did not test a live owner service, external providers, remote state or deployments. Evidence remains weak.
