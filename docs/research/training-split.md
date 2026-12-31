# Training before a split

The [optional Python check](../guide/project-settings.md#keep-test-rows-out-of-training) looks for fits that use data before the train and test split. Local text search and linting found individual calls in both faulty and safe examples. They did not identify which value reached the split. The comparison used synthetic pairs based on public code shapes. It did not establish a fault in an actual project.

A separate author supplied three faulty scripts and three controls. All six matched the expected result in a public source tree on Linux ARM64 and Apple silicon. The runner read the source as text. It never executed the scripts. A separate command check confirmed the reported fit location in a Python script, a fit restricted to training rows, and a notebook where execution order differed from display order.

The sample comparison remained open in every case. The runner has no dataset input for this check yet. No row contents were collected. The result is a weak signal and its usefulness in real changes remains unmeasured.
