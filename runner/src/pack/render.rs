//! Writes pack tables as TOML text in a fixed key order, and fills the unit placeholders.

/// The key order of a gate step, as `harness/gates.toml` writes it.
pub const STEP_KEYS: &[&str] = &[
    "id",
    "program",
    "args",
    "check",
    "tool",
    "env",
    "ci_env",
    "env_passthrough",
    "scope",
    "packages",
    "when_changed",
    "uses",
    "dir",
    "timeout_s",
    "defer_to_ci",
    "report_only",
    "pre_commit",
    "reuse",
    "parallel",
    "parser",
    "measure",
    "report",
    "pattern",
];

/// The key order of a quality row.
pub const ROW_KEYS: &[&str] = &[
    "qm",
    "step",
    "tier",
    "mode",
    "stage",
    "threshold",
    "direction",
    "tool",
];

/// The unit a pack is applied to: `.` and its name for the root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    /// The unit name.
    pub name: String,
    /// The unit folder, `.` for the root.
    pub path: String,
}

impl Unit {
    /// True for the root.
    #[must_use]
    pub fn is_root(&self) -> bool {
        self.path == "."
    }

    /// `text` with `{{unit}}/` (the folder prefix), `{{unit}}` and `{{unit_name}}` filled.
    #[must_use]
    pub fn fill(&self, text: &str) -> String {
        let prefix = if self.is_root() {
            String::new()
        } else {
            format!("{}/", self.path)
        };
        text.replace("{{unit}}/", &prefix)
            .replace("{{unit}}", &self.path)
            .replace("{{unit_name}}", &self.name)
    }

    /// [`Self::fill`] for a shell command: a folder with a space or another special character is
    /// one quoted word.
    #[must_use]
    pub fn fill_shell(&self, line: &str) -> String {
        let plain = |byte: u8| byte.is_ascii_alphanumeric() || b"/._-+@%:,=".contains(&byte);
        // A program reads a word that starts with `-` as an option.
        let start = if self.path.starts_with('-') { "./" } else { "" };
        let path = if self.path.bytes().all(plain) {
            format!("{start}{}", self.path)
        } else {
            format!("{start}'{}'", self.path.replace('\'', "'\\''"))
        };
        let name = self.name.clone();
        Self { name, path }.fill(line)
    }

    /// `value` with every string filled.
    #[must_use]
    pub fn fill_value(&self, value: &toml::Value) -> toml::Value {
        match value {
            toml::Value::String(text) => toml::Value::String(self.fill(text)),
            toml::Value::Array(items) => {
                toml::Value::Array(items.iter().map(|item| self.fill_value(item)).collect())
            }
            toml::Value::Table(table) => toml::Value::Table(
                table
                    .iter()
                    .map(|(key, item)| (key.clone(), self.fill_value(item)))
                    .collect(),
            ),
            other @ (toml::Value::Integer(_)
            | toml::Value::Float(_)
            | toml::Value::Boolean(_)
            | toml::Value::Datetime(_)) => other.clone(),
        }
    }
}

/// One value as inline TOML.
#[must_use]
pub fn inline(value: &toml::Value) -> String {
    match value {
        toml::Value::Table(table) => {
            let parts: Vec<String> = table
                .iter()
                .map(|(key, item)| format!("{} = {}", key_text(key), inline(item)))
                .collect();
            format!("{{ {} }}", parts.join(", "))
        }
        toml::Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(inline).collect();
            format!("[{}]", parts.join(", "))
        }
        toml::Value::String(text) => string(text),
        other @ (toml::Value::Integer(_)
        | toml::Value::Float(_)
        | toml::Value::Boolean(_)
        | toml::Value::Datetime(_)) => other.to_string(),
    }
}

/// A TOML string: a literal string when the text has a backslash and no `'`, else a basic one.
#[must_use]
pub fn string(text: &str) -> String {
    if text.contains('\\') && !text.contains('\'') && !text.contains('\n') {
        return format!("'{text}'");
    }
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn key_text(key: &str) -> String {
    if !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        key.to_owned()
    } else {
        string(key)
    }
}

/// The `key = value` lines of `table`, `order` first, then any other key in name order.
#[must_use]
pub fn lines(table: &toml::Table, order: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = order
        .iter()
        .filter_map(|key| {
            table
                .get(*key)
                .map(|value| format!("{} = {}", key_text(key), inline(value)))
        })
        .collect();
    for (key, value) in table {
        if !order.contains(&key.as_str()) {
            out.push(format!("{} = {}", key_text(key), inline(value)));
        }
    }
    out
}

/// `note` as comment lines of at most 96 characters.
#[must_use]
pub fn comment(note: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = String::from("#");
    for word in note.split_whitespace() {
        if line.len() + 1 + word.len() > 96 && line.len() > 1 {
            out.push(std::mem::replace(&mut line, String::from("#")));
        }
        line.push(' ');
        line.push_str(word);
    }
    if line.len() > 1 {
        out.push(line);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_render_inline_and_round_trip() {
        let table: toml::Table = toml::from_str(
            "id = \"a\"\nenv = { B = \"1\", A = \"x y\" }\nargs = [\"-p\", \"{packages}\"]\n\
             pattern = '^(?P<msg>\\S+)$'\ntimeout_s = 30\nreport_only = true\n",
        )
        .unwrap();
        let text = lines(&table, STEP_KEYS).join("\n");
        assert_eq!(
            text,
            "id = \"a\"\nargs = [\"-p\", \"{packages}\"]\nenv = { A = \"x y\", B = \"1\" }\n\
             timeout_s = 30\nreport_only = true\npattern = '^(?P<msg>\\S+)$'"
        );
        let back: toml::Table = toml::from_str(&text).unwrap();
        assert_eq!(back, table);
    }

    #[test]
    fn unit_fill_drops_the_root_prefix() {
        let root = Unit {
            name: "app".to_owned(),
            path: ".".to_owned(),
        };
        let web = Unit {
            name: "web".to_owned(),
            path: "apps/web".to_owned(),
        };
        assert_eq!(
            root.fill("{{unit}}/.harness/out/x.xml"),
            ".harness/out/x.xml"
        );
        assert_eq!(
            web.fill("{{unit}}/.harness/out/x.xml"),
            "apps/web/.harness/out/x.xml"
        );
        assert_eq!(
            web.fill("npm ci --prefix {{unit}} # {{unit_name}}"),
            "npm ci --prefix apps/web # web"
        );
    }

    /// The generated CI setup enters the folder of a unit, whatever its name is (OQ-007).
    #[cfg(unix)]
    #[test]
    fn a_shell_command_enters_a_folder_with_any_name() {
        let fixture = crate::fixture::Fixture::new("unit_shell_name");
        for path in [
            "apps/web",
            "my app",
            "it's\t$(x) & co",
            "-lead/web",
            "-my app",
        ] {
            fixture.write(&format!("{path}/here.txt"), "found");
            let unit = Unit {
                name: "x".to_owned(),
                path: path.to_owned(),
            };
            for line in ["cd {{unit}} && cat here.txt", "cat {{unit}}/here.txt"] {
                let output = std::process::Command::new("sh")
                    .args(["-c", &unit.fill_shell(line)])
                    .current_dir(fixture.root())
                    .output()
                    .unwrap();
                assert_eq!(output.stdout, b"found", "{path}: {output:?}");
            }
        }
        let plain = Unit {
            name: "web".to_owned(),
            path: "apps/web".to_owned(),
        };
        assert_eq!(plain.fill_shell("cd {{unit}}"), "cd apps/web");
    }
}
