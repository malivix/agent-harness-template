# When a test reply no longer matches an API

A change to the API can leave a test using an outdated response. The check compares a literal test reply with a local OpenAPI description. It treats an unresolved operation or a computed reply as missing evidence.

An independent author prepared ten faults and twenty compatible changes in Python, TypeScript and Go. The grader required a new finding with a source location for each fault and no findings for a compatible change. Unknown results failed the trial.

The first run recognized eight faults and thirteen compatible examples. It could not decide nine cases. Four used a local Python name for the mock. The others involved integer bounds or list lengths, including a list in a Go response and an earlier version of a response.

After the repair all thirty examples matched. Another author prepared a fresh set of the same size. All thirty matched. All findings pointed to test files. Both sets produced identical results on Linux and Apple silicon. The runner read the examples as data. It made no service requests.

These examples do not measure how often real tests use a supported library or how useful a report is in practice. The check remains a weak signal.
