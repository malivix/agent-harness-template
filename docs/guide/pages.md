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

Record each key, the resulting focused element and whether focus was visible. Use key events only. The last Tab or ShiftTab must land on the declared exit. Check the goal in the test and record its result even when it fails. Keep the key sequence and exit constant. An interrupted recording is incomplete. A passing result says nothing about other ways through the page.
