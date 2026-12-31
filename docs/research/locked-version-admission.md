# Which versions entered the lock file?

The [optional comparison](../guide/project-settings.md#check-a-version-as-it-enters-a-lock-file) checks whether an external version appears for the first time in a lock file or changes source. An owner-approved record supplies the publication day and whether the expected source is explicit or implicit. The check inherits the existing medium level for new dependencies. We have no estimate yet of how often the new warnings help.

An offline comparison with Syft 1.58.0 found each version in forty synthetic inputs per language. The inventory output did not answer the admission question. The examples used reduced version changes from public edits and planted changes with fictional names. No package code ran.

The first independent examples exposed a gap for earlier locks with a version header and no package tables. The reader now distinguishes recognized headers from malformed tables. A fresh set of three faults and three controls per language passed on Linux and Apple silicon. The checks covered Rust, Go, Python and TypeScript. These trials used synthetic publication records. They did not validate a real index, download archives or measure the time spent on default verification.
