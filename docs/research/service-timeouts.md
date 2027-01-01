# Outside calls without a time limit

We left the check out of the release. It missed a new untimed call made through a Python session in a context manager. It also could not confirm a Go timeout stored in a local variable.

The first independent exercise covered HTTP and socket operations in Rust, Python, TypeScript and Go. The prototype matched 20 of 24 examples. It missed three untimed operations and left a timed request open. After a repair all 24 matched. A second author then supplied 24 fresh examples. The revised check matched 22, including 11 of the 12 untimed calls. Both exercises gave the same results on Linux and Apple silicon.

The examples tested source recognition only. No sample contacted a service. A timeout setting alone cannot establish that an operation will finish on time.
