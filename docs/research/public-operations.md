# Public API descriptions and monitoring records

Two optional checks compare files supplied by the project. One compares the public operations recorded by the build with an OpenAPI document. The other checks whether each matching operation has recorded metrics, logs and traces. Neither check measures what a running service does.

The blind trial used synthetic public descriptions and unrelated source files. The first check matched all ten discrepancies and twenty compatible changes. The second matched all three losses of instrumentation and three compatible changes. The results were identical on Linux and Apple silicon. A fault had to give a new finding with a location and a worse result. A control had to give a clear result.

A separate command trial introduced a discrepancy and removed a log from another operation. The first version reported the discrepancy but left the entire monitoring result unknown. The repaired version reports the missing log and keeps the separate uncertainty visible. Both hosts reproduced the repair and all the original examples still matched.

Both checks remain weak. They depend on the project to supply a current public description. They do not infer coverage from the source code or verify delivery of monitoring events.
