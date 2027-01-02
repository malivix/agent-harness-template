//! Compare the centres of small targets, and the nearest edge of larger ones.
use super::{BTreeMap, Deserialize, PageResult, Reason, Recording, records};

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Exception {
    None,
    Inline,
    Equivalent,
    Essential,
    UserAgent,
}

#[derive(Deserialize)]
struct Target(String, f64, f64, f64, f64, Exception);
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Targets {
    count: usize,
    targets: Vec<Target>,
}

impl Target {
    fn small(&self) -> bool {
        self.3.min(self.4) < 24.0
    }
    fn centre(&self) -> (f64, f64) {
        (self.1 + self.3 / 2.0, self.2 + self.4 / 2.0)
    }
    fn near(&self, x: f64, y: f64) -> bool {
        // Adding half a width and subtracting two centres can round an exact
        // tangent inward. Bound that error at the scale of these coordinates.
        let inside = |a: f64, b: f64, radius: f64| {
            let magnitude = x.abs().max(y.abs()).max(a.abs()).max(b.abs()).max(radius);
            (x - a).hypot(y - b) < radius - 4.0 * f64::EPSILON * magnitude
        };
        if self.small() {
            let (a, b) = self.centre();
            inside(a, b, 24.0)
        } else {
            let a = x.clamp(self.1, self.1 + self.3);
            let b = y.clamp(self.2, self.2 + self.4);
            inside(a, b, 12.0)
        }
    }
    fn valid(&self) -> bool {
        records::label(&self.0)
            && self.3 > 0.0
            && self.4 > 0.0
            && [self.1, self.2, self.3, self.4]
                .iter()
                .all(|n| n.abs() <= 1_000_000.0)
    }
}
fn cell(x: f64, y: f64) -> Result<(i32, i32), Reason> {
    // Inputs are finite bounded CSS coordinates. Floor preserves negative cells.
    let index = |v: f64| {
        (v / 24.0)
            .floor()
            .to_string()
            .parse::<i32>()
            .map_err(|_error| Reason::TooLarge)
    };
    Ok((index(x)?, index(y)?))
}
impl Targets {
    fn misses(&self) -> Result<BTreeMap<&str, bool>, Reason> {
        if self.count != self.targets.len() || self.count > 4096 {
            return Err(Reason::ReportCut);
        }
        let mut grid = BTreeMap::<_, Vec<&Target>>::new();
        let mut large = Vec::new();
        let mut answers = BTreeMap::new();
        for t in &self.targets {
            if !t.valid() || answers.insert(t.0.as_str(), false).is_some() {
                return Err(Reason::UnclearLink);
            }
            if t.small() {
                let (x, y) = t.centre();
                grid.entry(cell(x, y)?).or_default().push(t);
            } else {
                large.push(t);
            }
        }
        for t in &self.targets {
            if !t.small() || !matches!(t.5, Exception::None) {
                continue;
            }
            let (x, y) = t.centre();
            let (i, j) = cell(x, y)?;
            let nearby = (i - 1..=i + 1).any(|a| {
                (j - 1..=j + 1).any(|b| {
                    grid.get(&(a, b))
                        .is_some_and(|ts| ts.iter().any(|v| t.0 != v.0 && v.near(x, y)))
                })
            });
            if nearby || large.iter().any(|other| other.near(x, y)) {
                answers.insert(t.0.as_str(), true);
            }
        }
        Ok(answers)
    }
}
impl Recording for Targets {
    fn compare(&self, bases: &[&Self]) -> Result<Vec<PageResult>, Reason> {
        let old = bases
            .iter()
            .map(|b| b.misses())
            .collect::<Result<Vec<_>, _>>()?;
        let note = "1 means the target is undersized and crowded. Spacing uses a 24 CSS pixel circle. Declared exceptions need human review.";
        Ok(self
            .misses()?
            .into_iter()
            .map(|(name, miss)| {
                let earlier = old.iter().map(|m| m.get(name) == Some(&true));
                PageResult::binary(name, f64::from(miss), earlier, note)
            })
            .collect())
    }
}
