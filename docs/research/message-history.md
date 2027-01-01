# Checking changes to messages

The check compares writer and reader schemas in the directions the project declares. These trials used synthetic declarations and unrelated public source files from four languages. No service ran. The same examples ran on Linux and Apple silicon. Each new set came from an independent author who saw the question and input format. The grader required a new finding for each fault and no findings for a compatible change. An unknown result did not pass.

The first set matched 81 of 90 examples. Nine Protobuf examples needed local type resolution, including nested messages, enums and maps. All nine were unknown. The reader now follows local declarations. The replay matched all 90 examples.

A fresh set matched 88 of 90 examples. In both exceptions a closed object in the earlier release already rejected a field in a retained version. The runner correctly marked the older conflict as old. In one example the new version also changed the field type and the runner reported a new conflict. The grader rejected both because it allowed only new findings for a fault and no findings for a control. We kept the original grading rule and lowered the target level.

Avro decisions came from the Python reference reader applied to the exact ordered schema pairs. The test supplied those observations to the unit directly. Separate tests covered the saved report reader. The JSON comparison covered only simple constraints and the Protobuf comparison covered self-contained messages. None of these trials measures the frequency of mistakes in real projects.

A separate set for the medium level matched 28 of 30. Two faults were found alongside existing conflicts. One involved an Avro array and the other involved JSON choices. Both results fell short of the fixed grading rule. A new combination of versions can repeat an older conflict even if only a document title changed. Treat the results as leads for review.

All six examples for the weak level matched on both platforms. The check remains weak.
