# Comparing repeated builds

On 31 December 2026 we tested [the build comparison](../guide/project-settings.md#check-whether-two-builds-produce-identical-files) with generated ZIP and TAR packages. An independent author supplied five faults and twelve repeatable changes. We fixed the scoring rule before reading the recipes.

Two offline Linux containers ran the packaging code under different unprivileged user IDs. Each build used a fresh directory and its actual start time. Each pair of recipes had an earlier version that produced identical output. We compared the raw files byte by byte, then checked the per-file values and warnings from the runner on Linux ARM64 and Apple silicon.

All five repetitions identified the build time in a payload, a build directory digest, an owner ID, a high-resolution timestamp and a user ID in an archive comment. Each of the twelve repeatable changes stayed quiet in every repetition. These included a fixed change in archive order, a fixed modification time, different compression, padding, a hard link and a new manifest. No archive was extracted.

Separate simulated reports checked two, three and four common ancestors. A missing comparison left that file open. A package that already differed at one earlier revision produced no new warning. A separate size warning for the same file remained visible.

We did not build under two native macOS users. The Mac reader checked the same Linux packages. The evidence remains weak. These checks cover the reported build conditions and cannot establish reproducibility on other machines or explain the cause of a difference.
