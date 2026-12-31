//! Evaluate local declarations and explicitly scoped theme tokens, without a DOM.
use super::{Answers, Arc, HashMap, Input, LineRange, Path, Place, Reason, StyleRule, Text, View};
use std::collections::BTreeMap;

type Vars<'a> = HashMap<&'a str, &'a str>;
#[derive(Default)]
struct Themes<'a> {
    base: Vars<'a>,
    variants: BTreeMap<&'a str, Vars<'a>>,
}

fn theme(selector: &str) -> Option<&str> {
    if let Some(media) = selector.strip_prefix("@media")
        && let Some(condition) = media.trim().strip_suffix(":root")
        && let Some(inner) = condition
            .trim()
            .strip_prefix('(')
            .and_then(|v| v.strip_suffix(')'))
        && let Some((key, value)) = inner.split_once(':')
        && key.trim() == "prefers-color-scheme"
        && matches!(value.trim(), "dark" | "light")
    {
        return Some(value.trim());
    }
    if let Some(name) = selector.strip_prefix('.')
        && matches!(name, "light" | "dark")
    {
        return Some(name);
    }
    let s = selector.strip_prefix(":root").unwrap_or(selector);
    let name = s
        .strip_prefix("[data-theme=")?
        .strip_suffix(']')?
        .trim_matches(['\'', '"']);
    (!name.is_empty()
        && name.len() <= 48
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'))
    .then_some(name)
}
fn variable(s: &str) -> Option<&str> {
    s.strip_prefix("var(")?
        .strip_suffix(')')
        .map(str::trim)
        .filter(|s| s.starts_with("--"))
}
fn priority(value: &str) -> Option<&str> {
    let (body, flag) = value.rsplit_once('!')?;
    flag.trim()
        .eq_ignore_ascii_case("important")
        .then_some(body.trim())
}

fn declarations(rule: &StyleRule) -> impl Iterator<Item = (&str, &str)> {
    let values = rule
        .entries
        .iter()
        .map(|e| (e.name.as_str(), e.value.reveal().trim()));
    let ordinary = values.clone().filter(|(_, v)| priority(v).is_none());
    ordinary.chain(values.filter_map(|(name, v)| Some((name, priority(v)?))))
}

impl<'a> Themes<'a> {
    fn collect(rules: &[&'a StyleRule]) -> Self {
        let mut themes = Self::default();
        for rule in rules {
            let vars = if rule.selector == ":root" {
                &mut themes.base
            } else if let Some(key) = theme(&rule.selector) {
                themes.variants.entry(key).or_default()
            } else {
                continue;
            };
            for (key, v) in declarations(rule) {
                if key.starts_with("--") {
                    vars.insert(key, v);
                }
            }
        }
        themes
    }
    fn each(&self) -> impl Iterator<Item = (&str, &Vars<'a>)> {
        std::iter::once(("default", &self.base))
            .chain(self.variants.iter().map(|(name, v)| (*name, v)))
    }
}

struct Palette<'a, 'b> {
    base: &'b Vars<'a>,
    variant: &'b Vars<'a>,
    local: &'b Vars<'a>,
}
impl<'a> Palette<'a, '_> {
    fn resolve(&self, value: &'a str) -> Option<&'a str> {
        let mut current = value;
        // Bound long alias chains, including cycles. Unresolved expressions stay open.
        for _ in 0..64 {
            let Some(name) = variable(current) else {
                return Some(current);
            };
            current = self
                .local
                .get(name)
                .or_else(|| self.variant.get(name))
                .or_else(|| self.base.get(name))?;
        }
        None
    }
    fn colors(&self, a: &'a str, b: &'a str) -> Option<(&'a str, &'a str)> {
        Some((self.resolve(a)?, self.resolve(b)?))
    }
}

#[derive(Default)]
struct Rule<'a> {
    ink: Option<&'a str>,
    paper: Option<&'a str>,
    vars: Vars<'a>,
    opacity: Option<&'a str>,
    background: Option<&'a str>,
    pixels: Option<f64>,
    bold: bool,
}

impl<'a> Rule<'a> {
    fn read(rule: &'a StyleRule) -> Self {
        let mut pair = Self::default();
        for (key, v) in declarations(rule) {
            match key.to_ascii_lowercase().as_str() {
                "color" => pair.ink = Some(v),
                "background" => {
                    pair.background = Some(v);
                    pair.paper = Some(v);
                }
                "background-color" => pair.paper = Some(v),
                "background-image" => pair.background = Some(v),
                "opacity" => pair.opacity = Some(v),
                "font-weight" => {
                    pair.bold = v == "bold" || v.parse::<u16>().is_ok_and(|n| n >= 700);
                }
                "font-size" => {
                    pair.pixels = v
                        .strip_suffix("px")
                        .and_then(|n| n.parse().ok())
                        .or_else(|| {
                            v.strip_suffix("pt")?
                                .parse::<f64>()
                                .ok()
                                .map(|pt| pt * 4. / 3.)
                        });
                }
                _ if key.starts_with("--") => {
                    pair.vars.insert(key, v);
                }
                _ => (),
            }
        }
        pair
    }

    fn opaque(&self, palette: &Palette<'a, '_>) -> bool {
        if self.opacity.is_some_and(|v| v.parse::<f64>() != Ok(1.)) {
            return false;
        }
        self.background.is_none_or(|value| {
            palette
                .resolve(value)
                .is_some_and(|v| v == "none" || super::color::solid(v))
        })
    }

    fn text(&self) -> Text {
        let minimum = if self.bold { 14. * 4. / 3. } else { 24. };
        Text {
            large: self.pixels.is_some_and(|p| p >= minimum),
            aaa: false,
        }
    }
}
fn disabled(selector: &str) -> bool {
    selector.split(',').all(|s| {
        let s = s.trim_end();
        s.ends_with(":disabled") || s.ends_with("[disabled]")
    })
}

// Only bare HTML names are conclusive here. A class named .hr, generated
// content and a list that also selects text still need the text comparison.
fn only_breaks(selector: &str) -> bool {
    selector.split(',').all(|part| {
        ["hr", "br", "wbr"]
            .iter()
            .any(|tag| part.trim().eq_ignore_ascii_case(tag))
    })
}

pub(super) fn measure(
    view: &View<'_>,
    path: &Arc<Path>,
    input: &Input<'_>,
    out: &mut Answers<'_>,
) -> Result<(), Reason> {
    let themes = Themes::collect(&input.rules);
    let empty = Vars::new();
    for (i, pair) in input.pairs.iter().enumerate() {
        let ink = format!("var({})", pair.foreground);
        let paper = format!("var({})", pair.background);
        let text = Text {
            large: pair.large,
            aaa: pair.aaa,
        };
        for (name, variant) in themes.each() {
            view.work().draw(1)?;
            let colors = Palette {
                base: &themes.base,
                variant,
                local: &empty,
            }
            .colors(&ink, &paper);
            let place = Place::lines(path, LineRange::one(1)).named(&format!(
                "{} #{} ({name})",
                pair.name,
                i + 1
            ));
            super::show(out, place, colors, Some(text));
        }
    }
    if !input.changed {
        return Ok(());
    }
    for (index, rule) in input.rules.iter().enumerate() {
        if disabled(&rule.selector) {
            continue;
        }
        let pair = Rule::read(rule);
        let Some(ink) = pair.ink else {
            continue;
        };
        let paper = pair.paper.unwrap_or_default();
        let varies = variable(ink).is_some()
            || variable(paper).is_some()
            || pair.background.and_then(variable).is_some();
        let selected = theme(&rule.selector);
        let text = (!only_breaks(&rule.selector)).then(|| pair.text());
        for (name, variant) in themes.each() {
            view.work().draw(1)?;
            if selected.map_or(!varies && name != "default", |only| only != name) {
                continue;
            }
            let palette = Palette {
                base: &themes.base,
                variant,
                local: if rule.selector == ":root" {
                    &empty
                } else {
                    &pair.vars
                },
            };
            let colors = if pair.opaque(&palette) {
                palette.colors(ink, paper)
            } else {
                None
            };
            let place = Place::lines(path, LineRange::one(rule.line))
                .named(&format!("rule {} ({name})", index + 1));
            super::show(out, place, colors, text);
        }
    }
    Ok(())
}
