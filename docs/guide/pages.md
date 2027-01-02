# Check a recorded page

A trusted test can supply a report to `harness adapter browser`. The reader never starts a browser or visits a site. Choose the reports in an explicit measures step. Ordinary verification needs no page tools. Use synthetic pages and opaque labels. Keep screen captures and raw reports private.

Each report covers one browser, one viewport and all the declared states for its question. Record the full commit ID for the checked revision and for each best merge base. The runner matches states by name. Give a separate name to each task and state combination. A missing, extra or unsettled state, a different browser build, a changed viewport or an incomplete export leaves the comparison open. A test must set `complete` only after it has visited every declared state. The runner cannot detect an omission repeated in every recording.

For example, in `run.targets.json` replace the two revision placeholders and set the browser label to the exact build and settings used in the test.

```json
{
  "format": 1, "producer": "page_test", "version": "1", "complete": true,
  "head": {
    "revision": "HEAD_ID", "complete": true, "browser": "chromium_159",
    "viewport": [640, 480], "scale": 1,
    "states": [{
      "state": "home", "settled": true,
      "observation": {"count": 2, "targets": [
        ["save", 0, 0, 16, 16, "none"], ["next", 16, 0, 16, 16, "none"]
      ]}
    }]
  },
  "bases": [{
    "revision": "BASE_ID", "complete": true, "browser": "chromium_159",
    "viewport": [640, 480], "scale": 1,
    "states": [{
      "state": "home", "settled": true,
      "observation": {"count": 2, "targets": [
        ["save", 0, 0, 16, 16, "none"], ["next", 24, 0, 16, 16, "none"]
      ]}
    }]
  }]
}
```

State and element IDs use up to 128 ASCII letters, digits or underscores. The viewport is in CSS pixels. Use the same positive integer device scale and rendering settings. The reader accepts up to 128 states and 4,096 results per report. The file limit is 8 MiB.

## Target size

Record each visible interactive target after layout and transforms. Supply its stable ID, left, top, width, height in CSS pixels, then one of `none`, `inline`, `equivalent`, `essential` or `user_agent`. Human reviewers must confirm exceptions. A box narrower or shorter than 24 pixels needs space. The reader checks a circle of radius 12 at its centre against the other small targets’ circles and the larger rectangles. Tangency passes. Exempt targets still occupy space. A value of 1 flags an undersized crowded control. A missing earlier target had no violation.

## Automatic accessibility findings

In `run.accessibility.json` use an observation like `{"engine":"axe_4_14_1_rules1","count":1,"issues":[["image-alt","icon"]]}`. Pin the engine version and rule selection in the label. Record each rule and stable element ID once per state. Rule IDs also allow hyphens. Map element paths to the same ID when a control moves and use distinct IDs for repeated controls. A result is new when the same state, rule and element did not occur in any base. This comparison covers only the supplied automatic results. It cannot certify accessibility.

## Keyboard tasks

In `run.keys.json` supply a single recorded task per state.

```json
{"task":"save","goal":true,"exit":"next","count":3,
 "steps":[["Tab","go",true],["Enter","go",true],["Tab","next",true]]}
```

Record each key, the resulting focused element and whether focus was visible. The reader accepts single ASCII letters and digits, Tab, ShiftTab, Enter, Space, Escape, the four Arrow keys, Home, End, PageUp, PageDown, Delete and Backspace. Record at least two steps. The last Tab or ShiftTab must move focus from another control to the declared exit. Check the goal in the test and record its result even when it fails. Keep the key sequence and exit constant. An interrupted recording is incomplete. A passing result says nothing about other ways through the page.

## Recorded flashes

Use numeric samples only in `run.flash.json`. Record an array of positive integer region shares in `areas` totalling 100 percent of one assumed ten-degree field. Each entry in `samples` is a time in milliseconds and an array of relative luminances in thousandths, one per region. Start at zero, with the same `interval_ms` of 1 to 50 between samples, and cover at least a second. Keep the same duration and cadence at every revision.

The reader pairs opposing changes of at least 100 thousandths with the darker reading below 800. Each transition counts once. It counts simultaneous completions over at least one quarter of the field and reports the peak in a one-second window. This approximation depends on the field, sampling and grouping. It does not cover red flashes.

## Picture comparison

In `run.pixels.json` supply `width`, `height` and row-major `pixels` as packed RGB integers. Record `stable` only after a repeat capture matches with the same fonts, time and animations fixed. Use the same `tolerance` from 0 to 255 on both sides. A difference must exceed it on at least one channel. Small edge changes can be ignored this way. The reader skips matching groups of 16 pixels and reports the count and share of pixels that differ from the closest base.

Record `expected` from the agreed task list. Only a change expected in every base is exempt. Changing this flag solely on the new page grants no exemption. Save a separate report for each rendering setup and keep captures small enough for the file limit.

## Estimated task time

In `run.actions.json` specify the task, whether it is frequent, pointing coefficients, time per key and a list of operators.

```json
{"task":"save","frequent":true,"count":4,"a_ms":100,"b_ms":100,"key_ms":200,
 "ops":[["M"],["K",2],["H"],["P",48,16]]}
```

Preparation M adds 1,350 ms and a device transfer H adds 400 ms. K takes the number of keys. P takes distance and width in the same unit and adds `a_ms + b_ms × log2(1 + distance / width)`. An explicit `["wait",120]` adds 120 ms. Compare only with the same assumptions and task frequency. Rare tasks show estimates without a mark.

## Page load, interaction and layout

Use `run.vitals.json`. Set `source` to `lab` or `field`, `device` to `desktop` or `mobile`, and `count` to the length of `views`. Keep classes separate and use only anonymized, authorized numerical observations. Each view has this shape.

```json
{"lcp_ms":2200,"interactions":[[1,80],[1,120],[2,64]],
 "shifts":[[100,0.03,false],[200,0.08,true]]}
```

Record the final largest contentful paint time in milliseconds. Use a local interaction number and a duration in milliseconds for each event. Keep the longest event per positive number and discard one of the slowest interactions per 50, up to nine. For layout shifts record time in milliseconds, shift value and the browser's recent-input flag. Skip recent inputs. Use the largest session total, starting another session after a gap of at least one second or five seconds from its start.

The reader adds shift fractions in decimal, keeping up to 30 places, then takes the nearest-rank 75th percentile across at least four eligible views per reading. Missing interactions leave that reading open without discarding the other two. The default good boundaries are 2,500 ms for paint, 200 ms for interaction and 0.1 for layout shift. A laboratory result cannot tell you what real visitors experienced.

## Lighthouse

In `run.lighthouse.json` the observation holds the performance report fields from a single load. Export only `lighthouseVersion`, `categories.performance.score`, any `runtimeError` and the relevant `audits`. Remove URLs and page details. Keep each audit's ID, score, display mode, numeric value and unit. Use identical versions and loading conditions.

The reader shows first contentful paint, speed index, largest contentful paint and total blocking time in milliseconds, layout shift as a fraction and the tool's performance score out of 100. A skipped or missing audit leaves the report open. The runner compares each reading with the last twenty for the same state, browser label, viewport, scale and Lighthouse version in the available history. There is no automatic cutoff for a score change.
