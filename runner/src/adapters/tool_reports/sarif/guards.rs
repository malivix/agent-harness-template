//! A guard report needs evidence that Clippy checked this lint on Rust code.
use super::{Fact, NOT_EXAMINED, Reason, Seen, Value, fact, is_open, list, text_at};
use std::path::Path;

const LINT: &str = "clippy::await_holding_lock";

fn rust_file(location: &Value) -> bool {
    if location.get("uriBaseId").is_some() {
        return false;
    }
    let Some(uri) = text_at(location, "/uri") else {
        return false;
    };
    let path = Path::new(uri);
    path.extension().is_some_and(|ext| ext == "rs")
        && !uri.contains([':', '\\', '%'])
        && uri.split('/').all(|c| !matches!(c, "" | "." | ".."))
}

fn examined(run: &Value) -> bool {
    list(run, "/artifacts").any(|item| {
        if list(item, "/roles")
            .filter_map(Value::as_str)
            .any(|s| NOT_EXAMINED.contains(&s))
        {
            return false;
        }
        item.get("location").is_some_and(rust_file)
    })
}

fn rule<'a>(item: &'a Value, driver: &'a Value) -> Result<&'a str, Reason> {
    let mut found = None;
    let mut record = |id: &'a str| {
        if id.is_empty() || found.replace(id).is_some_and(|previous| previous != id) {
            return Err(Reason::UnknownForm);
        }
        Ok(())
    };
    if item.pointer("/rule/toolComponent").is_some() {
        return Err(Reason::UnknownForm);
    }
    for field in ["/ruleId", "/rule/id"] {
        if let Some(value) = item.pointer(field) {
            record(value.as_str().ok_or(Reason::UnknownForm)?)?;
        }
    }
    for field in ["/ruleIndex", "/rule/index"] {
        let Some(value) = item.pointer(field) else {
            continue;
        };
        if value.as_i64() == Some(-1) {
            continue;
        }
        let index = value.as_u64().ok_or(Reason::UnknownForm)?;
        record(text_at(driver, &format!("/rules/{index}/id")).ok_or(Reason::UnknownForm)?)?;
    }
    found.ok_or(Reason::UnknownForm)
}

fn enabled(config: &Value) -> bool {
    config.is_object()
        && config
            .get("enabled")
            .is_none_or(|v| v == &Value::Bool(true))
        && config
            .get("level")
            .is_none_or(|v| matches!(v.as_str(), Some("warning" | "error" | "note")))
}

fn declared(driver: &Value) -> Result<bool, Reason> {
    let mut known = false;
    for descriptor in list(driver, "/rules").filter(|d| text_at(d, "/id") == Some(LINT)) {
        if descriptor
            .get("defaultConfiguration")
            .is_some_and(|v| !enabled(v))
        {
            return Err(Reason::NothingShown);
        }
        known = true;
    }
    Ok(known)
}

fn check_invocations(run: &Value, driver: &Value) -> Result<(), Reason> {
    let mut invocations = list(run, "/invocations").peekable();
    if invocations.peek().is_none() {
        return Err(Reason::ToolFailed);
    }
    for call in invocations {
        if call.get("executionSuccessful") != Some(&Value::Bool(true)) {
            return Err(Reason::ToolFailed);
        }
        let Some(overrides) = call.get("ruleConfigurationOverrides") else {
            continue;
        };
        for change in overrides.as_array().ok_or(Reason::UnknownForm)? {
            let descriptor = change.get("descriptor").ok_or(Reason::UnknownForm)?;
            let target = serde_json::json!({"rule":descriptor});
            if rule(&target, driver)? == LINT && !change.get("configuration").is_some_and(enabled) {
                return Err(Reason::NothingShown);
            }
        }
    }
    Ok(())
}

fn guard(result: &Value) -> Result<Fact, Reason> {
    if !result
        .pointer("/locations/0/physicalLocation/artifactLocation")
        .is_some_and(rust_file)
    {
        return Err(Reason::UnknownForm);
    }
    let hit = fact(
        result,
        LINT,
        "Clippy reports a lock guard held across await.",
    );
    if hit.line.unwrap_or_default() == 0 {
        return Err(Reason::UnknownForm);
    }
    Ok(hit)
}

pub(super) fn read(runs: &[Value]) -> Result<Seen, Reason> {
    let mut seen = Seen::default();
    let mut checked = false;
    for run in runs {
        let driver = run.pointer("/tool/driver").ok_or(Reason::UnknownForm)?;
        if !text_at(driver, "/name").is_some_and(|name| name.eq_ignore_ascii_case("clippy")) {
            continue;
        }
        check_invocations(run, driver)?;
        let known = declared(driver)?;
        let results = run
            .get("results")
            .and_then(Value::as_array)
            .ok_or(Reason::ToolFailed)?;
        let mut active = false;
        for result in results.iter().filter(|r| is_open(r)) {
            if rule(result, driver)? == LINT {
                seen.facts.push(guard(result)?);
                active = true;
            }
        }
        if !(active || known && examined(run)) {
            return Err(Reason::NothingShown);
        }
        checked = true;
    }
    if !checked {
        return Err(Reason::NothingShown);
    }
    Ok(seen)
}
