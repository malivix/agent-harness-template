//! Session and transaction-local lock wait settings for one migration file.

use super::{Reason, Steps, end};

#[derive(Default)]
pub(super) struct Timeout {
    session: bool,
    local: Option<bool>,
    pub(super) transaction: bool,
}

impl Timeout {
    pub(super) fn bounded(&self) -> bool {
        self.local.unwrap_or(self.session)
    }

    pub(super) fn setting(&mut self, at: &mut Steps<'_, '_>) -> Result<bool, Reason> {
        if at.eat(&["begin"]) || at.eat(&["start", "transaction"]) {
            at.eat(&["transaction"]);
            if self.transaction {
                return Err(Reason::UnknownForm);
            }
            self.transaction = true;
        } else if at.eat_any(&["commit", "end"]) {
            if !self.transaction {
                return Err(Reason::UnknownForm);
            }
            self.transaction = false;
            self.local = None;
        } else if at.eat(&["set"]) {
            let local = at.eat(&["local"]);
            if !local {
                at.eat(&["session"]);
            }
            if !at.eat(&["lock_timeout"]) || !(at.eat_sign("=") || at.eat(&["to"])) {
                return Err(Reason::UnknownForm);
            }
            let value = at.peek().ok_or(Reason::UnknownForm)?.text;
            at.bump();
            let limit = bounded(value)?;
            if local {
                if self.transaction {
                    self.local = Some(limit);
                }
            } else {
                self.session = limit;
                self.local = None;
            }
        } else if at.eat(&["reset", "lock_timeout"]) {
            self.session = false;
            self.local = None;
        } else {
            return Ok(false);
        }
        end(at)?;
        Ok(true)
    }
}

fn bounded(value: &str) -> Result<bool, Reason> {
    if value.eq_ignore_ascii_case("default") {
        return Ok(false);
    }
    let raw = value
        .strip_prefix('\'')
        .and_then(|v| v.strip_suffix('\''))
        .unwrap_or(value)
        .trim();
    let digits = raw.bytes().take_while(u8::is_ascii_digit).count();
    let n = raw[..digits]
        .parse::<u64>()
        .map_err(|_parse| Reason::UnknownForm)?;
    let unit = match raw[digits..].trim() {
        "" | "ms" => 1,
        "s" => 1000,
        "min" => 60_000,
        "h" => 3_600_000,
        "d" => 86_400_000,
        _ => return Err(Reason::UnknownForm),
    };
    if n.saturating_mul(unit) > 2_147_483_647 {
        return Err(Reason::UnknownForm);
    }
    Ok(n > 0)
}
