# Running setup a second time

On 31 December 2026 we checked whether [repeated setup](../guide/project-settings.md#check-whether-setup-changes-anything-the-second-time) reports changes that persist after the first pass. An independent author wrote ten faults and twelve controls before seeing the implementation. We fixed the scoring rule before reading the examples.

The same job ran twice in a fresh directory for each example and revision. We repeated the experiment in five separate offline Linux containers and in five rounds on Apple silicon. The Mac used temporary directories on the host. The test job performed real file operations and reported simulated restart events. We compared the raw files and mode bits separately from the helper.

Both hosts identified every fault in all five repetitions. None of the twelve controls produced a warning. A rename counted as a removal and an addition. A repeated restart was quiet only when declared in advance. The results also covered a file that became empty, a repeated append, two files exchanging contents and a change to an executable bit.

An earlier tool comparison found that directory diff missed executable bit changes. Git identified the modified file using the first directory. Our initial scorer expected the second directory. We checked the recorded paths again with the correct convention, keeping the original results.

Separate tests covered two to four merge bases, changed settings, missing results, interrupted runs and two reports sharing a work limit. The evidence remains weak. We did not exercise a live service, an operating system installer or a separate Mac system image. The result depends on the setup service reporting its complete state.
