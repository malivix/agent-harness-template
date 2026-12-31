# Which combinations still compile?

On 31 December 2026 the optional [build comparison](../guide/project-settings.md#check-the-builds-for-each-target) met the medium evidence rule for repeated builds.

An independent author supplied five faulty changes and four clean changes for each of Rust, Go and TypeScript. We fixed the scoring program before opening the examples. Each example had two options. The previous revision had to compile with neither option, each alone and both together. The changed revision had to fail in exactly the combinations the author named. We checked the public report and the profile from `harness verify builds measures`.

| Compiler | Options | What ran |
| --- | --- | --- |
| Rust | Two conditional features | Compile a library to metadata for the host target |
| Go | Two build tags | Build a package for the host without C bindings |
| TypeScript | Strict null checks and implicit any checks | Check types for ES2020 without emitting JavaScript |

We started with fresh source files for every invocation. No compiled program ran. On both Apple silicon and Linux ARM64 the check identified all 24 failing combinations out of 108 in each of five repetitions. All 15 faults appeared every time. The 12 clean examples produced no warning in 60 trials per system.

Separate signed histories with two, three and four best merge bases tested the comparison using simulated compiler reports. A failure present at one earlier revision stayed out of the list of new problems. A missing result or differing target list left only the affected comparisons open. The package size check still reported a file over budget.

Each system rejected ten faulty replies. These included empty, late, cut, incomplete and missing answers, the wrong revision or request, an extra item, an always-positive reply and a reused answer for distinct examples. An interrupted answer stayed open. A partial reply identified the missing combination and preserved the confirmed failure.

## Limits

Five repetitions test consistency. They give only five distinct faults per compiler. These small examples cannot predict rates on ordinary projects. The study did not test linking, runtime behavior, installation of cross compilers or the accuracy of reports from other build services. The project supplies a trusted build function and is responsible for matching the compiler, source and options to the report.
