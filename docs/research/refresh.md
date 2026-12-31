# Changes outside the recorded project

The [optional comparison](../guide/project-settings.md) reports changes described in a read-only refresh. An inventory can also identify resources outside the recorded set. Neither report establishes why a resource changed.

## Local trial

We used Terraform 1.12.2 and the local file provider 2.5.3 on Linux ARM64 and Apple silicon. The provider ran against temporary files. We compared the directory listing separately. We checked the files and starting state again after each read. We never applied a plan.

Our first generated state omitted the provider's sensitive field marker. The tool reported an update on each unchanged control, even though no values differed. The converter rejects such ambiguous updates. After restoring the marker we ran the same comparison again. The provider identified the changed or missing file in all eighty cases per system, with no false warnings. Only the directory listing found extra files. These were synthetic cases based on input sizes from four languages.

An independent author supplied ten faulty directories and twelve unchanged controls. The first Mac attempt selected the incomplete state generator and stopped before scoring. We pinned the corrected generator by digest. On both systems, each of five repetitions reported all nineteen differences with no findings on controls and no gaps. Changed file contents and missing files both appeared as removals because the provider identifies a file by its contents.

## Limits

Separate tests covered an unavailable inventory, scope and time mismatches, changes to decimal values, a volatile field, an existing ticket and competing earlier revisions. A missing inventory kept the coverage gap visible alongside a confirmed change. The runner rejected ten unsuitable answers, preserved a separate complete result on partial input and reported interrupted work.

The file test does not establish coverage of a cloud provider. No remote account, live ticket service or cloud inventory was used. Evidence remains weak.
