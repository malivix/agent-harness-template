# Spelling of new package requirements

The [optional spelling check](../guide/project-settings.md) asks for a manual reading of a new dependency. A short name can be close to another word by chance. We have no estimate of how often a real warning will be useful. The evidence stays weak.

## Comparison

We gave Syft a package inventory for twenty pairs in each of Rust, Go, Python and TypeScript. It read every name. Neither the inventories nor the Rust Cargo Deny bans check produced spelling reports. Python's difflib matched our sample words with an exact membership guard. It did not supply the required edit distance or a location in the manifest.

The runner's edit distance matched strsim 0.11.1 on all 132,496 ordered pairs from words of zero through five letters over a three-letter alphabet. We used the library only to check the calculation. It is not a runner dependency.

## Independent cases

An independent author supplied three spelling mistakes and three controls per language. We placed the synthetic declarations and locks next to unrelated source files without running that code. Linux ARM64 and Apple silicon both reported each expected declaration and line, with no warning on the controls.

A separate command trial used a current list, a stale list, a missing registry, an exact spelling, a missing file and a larger list. Date comparisons continued to report when the dictionary was unavailable. The trial used synthetic data. It did not measure the completeness, reliability or popularity rankings of any public registry.
