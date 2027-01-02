//! The simulated observations put the calibration error in context at this sample size.
use super::{Answers, BTreeMap, MeasureId, NAME, Reason, View, tool_reports};
use crate::measures::Crossing;
pub(super) const ROW: MeasureId = MeasureId("calibration-error");
type Payload = ([u32; 6], String, f64, bool, Vec<f64>);

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    for fact in tool_reports::observations(view, out, ROW, NAME.0)? {
        let (name, place) = tool_reports::named_place(fact)?;
        let (settings, metric, limit, beyond, old): Payload =
            serde_json::from_str(tool_reports::payload(view, fact)?)
                .map_err(|_error| Reason::UnknownForm)?;
        if old.len() != tool_reports::expected_bases(view) {
            return Err(Reason::NoBaseReport);
        }
        let [rows, bins, occupied, draws, seed, percentile] = settings;
        let detail = match metric.as_str() {
            "ECE" => {
                out.simulated_result(
                    ROW,
                    &place,
                    if beyond {
                        Crossing::Beyond
                    } else {
                        Crossing::Within
                    },
                );
                out.completed_test(
                    ROW,
                    name,
                    BTreeMap::from([
                        ("rows", rows as usize),
                        ("bins", bins as usize),
                        ("occupied", occupied as usize),
                        ("seed", seed as usize),
                        ("draws", draws as usize),
                        ("percentile", percentile as usize),
                    ]),
                );
                format!(
                    "Weighted absolute calibration error. {occupied} of {bins} bins occupied. Simulated percentile {percentile} was {limit:.6} with seed {seed}."
                )
            }
            "Brier" => {
                out.informational_by_default(ROW, &place);
                "Mean squared error of the predicted probabilities.".into()
            }
            "expected ECE" => {
                out.informational_by_default(ROW, &place);
                format!(
                    "Mean calibration error over {draws} simulations at the same probabilities."
                )
            }
            _ => return Err(Reason::UnknownForm),
        };
        out.explain(ROW, &place, format!("{rows} predictions. {detail}"));
        out.value(
            ROW,
            place,
            tool_reports::series(fact.value, old),
            super::Rests::OnPlace,
        );
    }
    Ok(())
}
