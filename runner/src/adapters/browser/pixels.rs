//! Compare matched RGB images. Only counts and fractions leave the reader.
use super::{Deserialize, PageResult, Reason, Recording};
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Image {
    width: u32,
    height: u32,
    stable: bool,
    expected: bool,
    tolerance: u8,
    pixels: Vec<u32>,
}
impl Image {
    fn validate(&self, head: &Self) -> Result<(), Reason> {
        let n = self
            .width
            .checked_mul(self.height)
            .ok_or(Reason::TooLarge)?;
        if !self.stable
            || n == 0
            || self.pixels.len() != n as usize
            || self.pixels.iter().any(|p| *p > 0x00ff_ffff)
        {
            return Err(Reason::ReportCut);
        }
        if self.width != head.width
            || self.height != head.height
            || self.tolerance != head.tolerance
        {
            return Err(Reason::UnclearLink);
        }
        Ok(())
    }
    fn differences(&self, other: &Self) -> usize {
        let changed = |(a, b): (&u32, &u32)| {
            a.to_be_bytes()
                .into_iter()
                .zip(b.to_be_bytes())
                .any(|(x, y)| x.abs_diff(y) > self.tolerance)
        };
        self.pixels
            .chunks(16)
            .zip(other.pixels.chunks(16))
            .filter(|(a, b)| a != b)
            .map(|(a, b)| a.iter().zip(b).filter(|pair| changed(*pair)).count())
            .sum()
    }
}
impl Recording for Image {
    fn compare(&self, bases: &[&Self]) -> Result<Vec<PageResult>, Reason> {
        self.validate(self)?;
        let mut counts = Vec::new();
        for prior in bases {
            prior.validate(self)?;
            counts.push(self.differences(prior));
        }
        let count = counts.iter().min().ok_or(Reason::NoBaseReport)?;
        let total = self.pixels.len();
        let share = f64::from(u32::try_from(*count).map_err(|_error| Reason::TooLarge)?)
            / f64::from(self.width * self.height);
        let planned = bases.iter().all(|b| b.expected);
        let note = format!(
            "{count} of {total} pixels ({share:.6}) differ from the closest base beyond {} channel levels. Expected in every base: {planned}.",
            self.tolerance
        );
        Ok(vec![PageResult::binary(
            "unexpected page",
            f64::from(*count > 0 && !planned),
            bases.iter().map(|_| false),
            &note,
        )])
    }
}
