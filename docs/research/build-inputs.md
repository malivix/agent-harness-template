# Which files did the build need?

On 31 December 2026 we checked [build inputs](../guide/project-settings.md#check-which-files-a-build-uses) on Linux ARM64 and Apple silicon. Rust dependency files, Go source lists, TypeScript file lists and Python ZIP inventories each named the required project file in all twenty synthetic examples per language on each host. None listed the unused control. These records cover the tested steps.

We then removed one file from a fresh copy. The Rust, Go and TypeScript builds failed and identified the missing input. The Python ZIP command returned success in every case even though the required archive member disappeared. An omission test must check what the build produced.

An independent author supplied five changes with an undeclared or unused file and twelve controls. We fixed the scoring rule before reading the examples. A trusted packaging step recorded each actual read of synthetic content, keeping toolchain and intermediate files separate. In five repetitions per host the runner named each changed step and file correctly and reported no control. The experiment used one instrumented builder. It did not trace arbitrary processes on either platform.

A separate test varied two to four best merge bases. It checked changes in archive contents, missing reports, conflicting declarations and a pre-existing problem. The comparison remains weak because a build service must classify the inputs correctly and an omission trial can establish only the effects of the removals it tried.
