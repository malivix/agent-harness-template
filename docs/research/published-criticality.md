# Published criticality and new dependencies

A local publication can help a reviewer see the context of a newly used project. The [comparison](../guide/project-settings.md#compare-published-project-indicators) does not grade the project. Its level stays weak.

The reader uses the [default column](https://github.com/ossf/criticality_score/blob/main/internal/scorer/default.go) in the [OpenSSF JSON output](https://github.com/ossf/criticality_score/blob/main/internal/signalio/json.go). It preserves the [five places printed by the tool](https://github.com/ossf/criticality_score/blob/main/cmd/criticality_score/main.go) when explaining a comparison, including cases where the usual four significant digits look identical.

The offline trial used synthetic publication data. A JSON projection retained the values but needed a separate mapping to link a publication to a package. Six independent examples exercised new and existing dependencies on Linux and Apple silicon. No live report was collected and no project was scored. The usefulness of a low value on real changes is unknown.
