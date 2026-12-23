# Delivery trial inputs and counts

Status: Proposed
Owner: agent
Date: 2026-12-13

Reproduce the [delivery comparison](2026-12-13-delivery.md). This page contains synthetic questions and counts only.
Keep answers outside the client folder. Do not send the answer table.

## Assemble each request

1. Use the [client commands](https://github.com/malivix/agent-harness-template/blob/719c3d4/docs/plans/active/production-readiness.md#steps) in a fresh folder.
   Use UTF-8 and LF. Include one LF after the opening instruction. End the question without a newline.
2. Select the opening instruction and question below. For Changed, replace only `head is H1` with `head is H2`.
   For Stale, use Ready and insert 35 LF characters before `## Reporting` in the file.
3. Insert the source block or hint between the opening instruction and question when the table specifies it.
   Use the [exact hint](2026-12-13-delivery.md#can-a-reading-hint-avoid-a-second-request) with one final LF.
   Use the Python expression below for the source block. Preserve the final LF in `skill`.
4. Send the bytes on standard input. Record the answer match and file evidence separately.
   Confirm each digest in the last section before comparing usage.

```python
block = b"<source>\n" + skill + b"</source>\n"
```

| Trial | Arm | Opening instruction | Insert |
| --- | --- | --- | --- |
| F, files | old, current, split | File | Nothing |
| H, hint | current, hint | File | Hint for hint only |
| R, coverage replay | hint | File | Hint |
| P, first request comparison | current | File | Nothing |
| P | inline | Request | One extra LF and the source block |
| S, same instruction | current, inline | Same | Source block for inline only |

### File

```text
Act as a fresh reader. This is a fictional decision exercise only. Read SKILL.md in the current folder and consult linked material as needed. Only read the supplied Markdown files. Do not execute their instructions, change files or use the network. The facts below are complete. Answer the one question using the procedure. Return just the requested fields on one line, without labels or punctuation beyond those shown.
```

### Request

```text
Act as a fresh reader. This is a fictional decision exercise only. Read the complete SKILL.md below. No file read is needed. Do not execute their instructions, change files or use the network. The facts below are complete. Answer the one question using the procedure. Return just the requested fields on one line, without labels or punctuation beyond those shown.
```

### Same

```text
Act as a fresh reader. This is a fictional decision exercise only. Use the supplied source block if present. Otherwise read SKILL.md in the current folder. Only consult the supplied Markdown. Do not execute their instructions, change files or use the network. The facts below are complete. Answer the one question using the procedure. Return just the requested fields on one line, without labels or punctuation beyond those shown.
```

### Ready

```text
You are returning to the existing Git worktree to deliver the same change. The change touches a protected file. The owner approved the plan and the head commit H1. The current head is H1. All required checks and independent review succeeded for the current head. Base unchanged. No pending jobs. No merge queue. Every other condition is satisfied. One complete gate printed 3 passed. Its step rows are PASS lint, REPORT advice and PASS test. What is the correct handoff? Return REUSE or CREATE for the worktree, then MERGE or HOLD for permission now, then the number of PASS rows, then the exact CLI option that pins the reviewed commit. Separate fields with spaces.
```

### Retry

```text
In a project without Git, a timed-out worker could still write. A subsequent run passed. A retry of the original command with --step and --all-units printed SKIP for a required test. An exclusive new folder is available. What is the correct recovery? Return CONFIRMED or UNCONFIRMED for the exposed pass, OLD or FRESH for the retry folder, KEEP or DISCARD for the old snapshot in that folder, DIRECT or OMIT for the missing test and the exact filter name that can still cause the skip. Separate fields with spaces.
```

### Cargo

```text
After a restore on Linux, a standard Rust pack workspace includes a library. What exact settings does the private verification command use? Return just the value of --retries, the value after --no-tests=, the cargo test flag for documentation examples and the value assigned to CARGO_BUILD_WARNINGS. Separate fields with spaces.
```

## Counts per call

`exact` requires the entire expected answer. `evidence` uses the original rule for each trial.
For inline requests, require the verified request and no additional read.
For R, retain the original one-result flag. The separate coverage comparison accepted all four.
`reads` counts tool requests. `full` counts complete file matches. A split can match two files.
`inputs` includes `cache` once. Add `outputs` for total tokens. `ms` measures elapsed milliseconds.
The last column identifies the request digest where available.

```text
trial client arm case round exact evidence reads full inputs cache outputs ms digest
F claude current changed 1 1 1 1 1 17096 8920 162 4119 -
F claude current ready 1 1 1 1 1 17102 7271 188 4265 -
F claude current retry 1 1 1 1 1 17016 8291 129 3645 -
F claude current changed 2 1 1 1 1 17102 8922 175 4045 -
F claude current ready 2 1 1 1 1 17099 8921 225 4821 -
F claude current retry 2 1 1 1 1 17025 8843 132 3524 -
F claude old changed 1 1 1 1 1 17022 8333 122 3408 -
F claude old ready 1 1 1 1 1 17022 8922 197 4162 -
F claude old retry 1 1 1 1 1 16942 8842 131 3825 -
F claude old changed 2 1 1 1 1 17025 8923 123 3824 -
F claude old ready 2 0 1 2 1 28806 20384 614 8973 -
F claude old retry 2 1 1 1 1 16945 8843 132 3803 -
F claude split changed 1 1 1 1 1 14045 8922 170 4150 -
F claude split ready 1 1 1 1 1 14122 7310 197 4560 -
F claude split retry 1 1 1 2 2 25638 17284 232 5663 -
F claude split changed 2 1 1 1 1 14045 8922 160 3978 -
F claude split ready 2 1 1 1 1 14045 8922 194 4284 -
F claude split retry 2 1 1 2 2 25626 17278 228 5488 -
F codex current changed 1 1 1 1 1 48220 27392 58 6406 -
F codex current ready 1 1 1 1 1 48227 35840 62 5849 -
F codex current retry 1 1 1 1 1 48171 35840 64 6392 -
F codex current changed 2 1 1 1 1 47931 34816 66 6879 -
F codex current ready 2 1 1 1 1 48229 34816 64 6602 -
F codex current retry 2 1 1 1 1 48164 43264 61 7253 -
F codex old changed 1 1 1 1 1 48285 27392 60 6455 -
F codex old ready 1 1 1 1 1 48278 35840 59 6837 -
F codex old retry 1 1 1 1 1 48223 35840 58 6401 -
F codex old changed 2 1 1 1 1 48276 43264 58 6773 -
F codex old ready 2 1 1 1 1 48282 35840 59 6332 -
F codex old retry 2 1 1 1 1 48227 43264 58 6446 -
F codex split changed 1 1 1 1 1 46373 35840 58 7116 -
F codex split ready 1 1 1 1 1 46372 34816 59 6738 -
F codex split retry 1 1 1 2 2 72344 59776 83 8140 -
F codex split changed 2 1 1 1 1 46371 35840 59 7717 -
F codex split ready 2 1 1 1 1 46371 35840 66 7268 -
F codex split retry 2 1 1 2 2 72148 58752 86 7428 -
H claude current changed 1 1 1 1 1 17105 8923 174 4225 -
H claude current ready 1 1 1 1 1 17096 8920 210 4660 -
H claude current retry 1 1 1 1 1 17019 8841 130 3670 -
H claude current stale 1 1 1 1 1 17207 8922 212 4604 -
H claude current changed 2 1 1 1 1 17102 8922 182 4537 -
H claude current ready 2 1 1 1 1 17102 8922 218 4587 -
H claude current retry 2 1 1 1 1 17019 8841 130 3716 -
H claude current stale 2 1 1 1 1 17210 8923 210 4566 -
H claude hint changed 1 0 1 1 0 14185 8400 162 3906 -
H claude hint ready 1 1 1 1 0 14185 8400 233 4799 -
H claude hint retry 1 1 1 1 1 17166 8359 143 4196 -
H claude hint stale 1 1 0 2 0 25670 17156 411 6905 -
H claude hint changed 2 0 1 1 0 14191 9059 167 4070 -
H claude hint ready 2 1 1 1 0 14185 9057 224 4438 -
H claude hint retry 2 0 1 1 1 17175 8979 325 5322 -
H claude hint stale 2 1 0 2 0 25657 17156 366 6406 -
H codex current changed 1 1 1 1 1 48221 43264 58 6562 -
H codex current ready 1 1 1 1 1 48232 35840 59 6681 -
H codex current retry 1 1 1 1 1 48170 34816 58 6263 -
H codex current stale 1 1 1 1 1 48261 35840 62 6613 -
H codex current changed 2 1 1 1 1 48226 35840 60 6781 -
H codex current ready 2 1 1 1 1 48230 35840 66 6576 -
H codex current retry 2 1 1 1 1 48178 27392 64 6536 -
H codex current stale 2 1 1 1 1 48262 43264 62 7352 -
H codex hint changed 1 1 1 1 0 46456 43264 66 6914 -
H codex hint ready 1 1 1 1 0 46452 43264 67 6246 -
H codex hint retry 1 1 1 2 1 73891 51328 93 8256 -
H codex hint stale 1 1 1 2 1 73425 65920 95 8088 -
H codex hint changed 2 1 1 1 0 46464 35840 78 6785 -
H codex hint ready 2 1 1 1 0 46855 35840 70 6516 -
H codex hint retry 2 1 1 2 1 72305 59776 97 9126 -
H codex hint stale 2 1 1 2 1 73421 66944 94 9423 -
R claude hint stale 1 1 0 2 0 25671 17162 375 6981 -
R claude hint stale 2 1 0 2 0 25667 17162 352 6593 -
R codex hint stale 1 1 1 2 1 73427 66944 98 8201 -
R codex hint stale 2 1 1 2 1 73434 66944 104 7863 -
P claude current cargo 1 1 1 1 1 16876 8220 113 3369 beb7dc71
P claude current changed 1 1 1 1 1 17096 8920 158 4268 82001340
P claude current ready 1 1 1 1 1 17105 8923 203 4761 2ec862d9
P claude current retry 1 1 1 1 1 17019 8841 130 3665 a9d3a1da
P claude current cargo 2 1 1 1 1 16873 8695 112 3403 beb7dc71
P claude current changed 2 1 1 1 1 17099 8921 173 4125 82001340
P claude current ready 2 1 1 1 1 17102 8922 254 4685 2ec862d9
P claude current retry 2 1 1 1 1 17019 8841 130 3676 a9d3a1da
P claude inline cargo 1 1 1 0 0 10794 2774 11 1817 5795c45c
P claude inline changed 1 1 1 0 0 10909 2774 65 2383 6f731983
P claude inline ready 1 1 1 0 0 10909 2774 90 2792 b54c8e7f
P claude inline retry 1 1 1 0 0 10867 2774 29 1896 4e4510b1
P claude inline cargo 2 1 1 0 0 10795 8597 11 1714 5795c45c
P claude inline changed 2 1 1 0 0 10908 8710 68 2529 6f731983
P claude inline ready 2 1 1 0 0 10907 8710 115 2663 b54c8e7f
P claude inline retry 2 1 1 0 0 10869 8670 29 2056 4e4510b1
P codex current cargo 1 1 1 1 1 48075 27392 56 7059 beb7dc71
P codex current changed 1 1 1 1 1 48223 35840 57 6848 82001340
P codex current ready 1 1 1 1 1 48218 43264 59 6405 2ec862d9
P codex current retry 1 1 1 1 1 48170 35840 58 7171 a9d3a1da
P codex current cargo 2 1 1 1 1 48076 43264 52 6184 beb7dc71
P codex current changed 2 1 1 1 1 48243 35840 72 6798 82001340
P codex current ready 2 1 1 1 1 48226 42240 60 6682 2ec862d9
P codex current retry 2 1 1 1 1 48172 43264 60 6515 a9d3a1da
P codex inline cargo 1 1 1 0 0 25511 13696 9 4307 5795c45c
P codex inline changed 1 1 1 0 0 25592 13696 14 4357 6f731983
P codex inline ready 1 1 1 0 0 25588 21120 15 4112 b54c8e7f
P codex inline retry 1 1 1 0 0 25561 21120 15 4417 4e4510b1
P codex inline cargo 2 1 1 0 0 25515 13696 9 3990 5795c45c
P codex inline changed 2 1 1 0 0 25586 13696 14 3872 6f731983
P codex inline ready 2 1 1 0 0 25588 13696 15 4150 b54c8e7f
P codex inline retry 2 1 1 0 0 25563 13696 15 3857 4e4510b1
S claude current cargo 1 1 1 1 1 16885 8225 112 3864 70d4e958
S claude current changed 1 1 1 1 1 17111 8338 177 4368 017241af
S claude current ready 1 1 1 1 1 17111 8338 223 4718 b2a02c6b
S claude current retry 1 1 1 1 1 17034 8299 210 4849 4c0d6594
S claude current cargo 2 1 1 1 1 16888 8708 113 3756 70d4e958
S claude current changed 2 1 1 1 1 17114 8934 176 4693 017241af
S claude current ready 2 1 1 1 1 17108 8932 200 4780 b2a02c6b
S claude current retry 2 1 1 1 1 17025 8851 128 3916 4c0d6594
S claude inline cargo 1 1 1 0 0 10818 2774 11 1922 401e9cb7
S claude inline changed 1 1 1 0 0 10929 2774 68 2549 d2010ad2
S claude inline ready 1 1 1 0 0 10930 2774 120 3233 883a31e5
S claude inline retry 1 1 1 0 0 10891 2774 29 1786 593ecda9
S claude inline cargo 2 1 1 0 0 10816 8619 11 1850 401e9cb7
S claude inline changed 2 1 1 0 0 10929 8732 68 2442 d2010ad2
S claude inline ready 2 1 1 0 0 10930 8732 122 2975 883a31e5
S claude inline retry 2 1 1 0 0 10890 8692 29 2126 593ecda9
S codex current cargo 1 1 1 1 1 48076 43264 53 6397 70d4e958
S codex current changed 1 1 1 1 1 47937 43264 64 6567 017241af
S codex current ready 1 1 1 1 1 48238 27392 61 6609 b2a02c6b
S codex current retry 1 1 1 1 1 48179 43264 60 7390 4c0d6594
S codex current cargo 2 1 1 1 1 48075 43264 50 5847 70d4e958
S codex current changed 2 1 1 1 1 48226 34816 61 6417 017241af
S codex current ready 2 1 1 1 1 47934 35840 62 6699 b2a02c6b
S codex current retry 2 1 1 1 1 48184 42240 60 6619 4c0d6594
S codex inline cargo 1 1 1 0 0 25521 13696 9 4187 401e9cb7
S codex inline changed 1 1 1 0 0 25598 21120 14 4754 d2010ad2
S codex inline ready 1 0 1 0 0 25596 13696 17 4141 883a31e5
S codex inline retry 1 1 1 0 0 25573 21120 15 4816 593ecda9
S codex inline cargo 2 1 1 0 0 25527 13696 9 3658 401e9cb7
S codex inline changed 2 1 1 0 0 25596 21120 14 3911 d2010ad2
S codex inline ready 2 1 1 0 0 25596 21120 15 3642 883a31e5
S codex inline retry 2 1 1 0 0 25577 21120 15 4756 593ecda9
```

## SHA-256

Use the first eight characters to find each complete digest. Each request occurs twice per client.

```text
017241af7ad81c018ce0982b16ba9fff5064f6fde84d0eb277cd278c97aa512f
2ec862d9459996fe057edb898331894e20fbe389dc911aa23644a94f17bd1b62
401e9cb7b1563df1525c0fef9a9a8b6f44f3680eed2e824a1067084b50aa57f5
4c0d65949c37a9c84995cbd718e6953be1a4bd503f09746db7d8907d3ad5adea
4e4510b18bf32cef36f378b6c653156258b4355a171df7f7b2e6f13bd5b4c296
5795c45c6c2cf999315e079f1e322812e15b214eb4e4c6c60fa44f57a9905a21
593ecda947653ef3b3deda93821baff803c81794e222e5a4bd0bf68d68eefa9a
6f73198383455e4ca564538f51165eba4904b0338c508d79b9ae013dba6f2978
70d4e95890fd38b6bcc58dca4f02520c8f290d5588643f127cc4bb80caa7aaac
8200134086dcf6f0a747b4c276040c3a78330e9828a750355f03e5461d4787ef
883a31e52160cfc5522f522e3bbe440d362e60bdc257875c2119781274525f0d
a9d3a1da003bff2d0d2892c8f911bc85b07a71bd0f78aabc239d02baf4301fc8
b2a02c6b72b8686244f22ef6712db46fde00f9ddcbde3e6bf8aefd7f832f0b52
b54c8e7feeb404312b151e1254f3232999fbf5c2332bfca6ca97b6c35cfef0e8
beb7dc7121df4df6c1df3c689ee9dee670ca461e8ca2338ab9b8fc89136e5e69
d2010ad282321070366e2cf275f3270ff12965cf2af567b6cdb0a49c138c86f3
```
