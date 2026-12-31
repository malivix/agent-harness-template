//! Opaque sRGB only. See <https://www.w3.org/TR/WCAG22/#dfn-relative-luminance>.
fn channels(text: &str) -> Option<[u8; 3]> {
    let lower = text.trim().to_ascii_lowercase();
    let value = lower.as_str();
    if let Some(hex) = value.strip_prefix('#') {
        if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let byte = |s| u8::from_str_radix(s, 16).ok();
        return match hex.len() {
            3 | 4 if hex.get(3..).is_some_and(|a| matches!(a, "" | "f")) => Some([
                byte(&hex[..1])? * 17,
                byte(&hex[1..2])? * 17,
                byte(&hex[2..3])? * 17,
            ]),
            6 | 8 if hex.get(6..).is_some_and(|a| matches!(a, "" | "ff")) => {
                Some([byte(&hex[..2])?, byte(&hex[2..4])?, byte(&hex[4..6])?])
            }
            _ => None,
        };
    }
    match value {
        "white" => Some([255; 3]),
        "black" => Some([0; 3]),
        "red" => Some([255, 0, 0]),
        "green" => Some([0, 128, 0]),
        "blue" => Some([0, 0, 255]),
        "gray" | "grey" => Some([128; 3]),
        _ => rgb(value
            .strip_prefix("rgb(")
            .or_else(|| value.strip_prefix("rgba("))?
            .strip_suffix(')')?),
    }
}
fn rgb(inner: &str) -> Option<[u8; 3]> {
    fn three<'a>(mut parts: impl Iterator<Item = &'a str>) -> Option<[u8; 3]> {
        let rgb = [
            parts.next()?.parse().ok()?,
            parts.next()?.parse().ok()?,
            parts.next()?.parse().ok()?,
        ];
        parts.next().is_none().then_some(rgb)
    }
    let comma = inner.contains(',');
    let (channels, alpha) = if comma && inner.matches(',').count() == 3 {
        inner.rsplit_once(',')?
    } else if !comma && inner.contains('/') {
        inner.split_once('/')?
    } else {
        (inner, "1")
    };
    let alpha = alpha.trim();
    let (value, target) = alpha.strip_suffix('%').map_or((alpha, "1"), |s| (s, "100"));
    let (integer, decimals) = value.split_once('.').unwrap_or((value, ""));
    if integer != target || !decimals.bytes().all(|b| b == b'0') {
        return None;
    }
    if comma {
        three(channels.split(',').map(str::trim))
    } else {
        three(channels.split_whitespace())
    }
}

pub(super) fn solid(value: &str) -> bool {
    channels(value).is_some()
}

fn luminance(color: &str) -> Option<f64> {
    let [red, green, blue] = channels(color)?.map(|channel| {
        let v = f64::from(channel) / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    Some(0.2126 * red + 0.7152 * green + 0.0722 * blue)
}

pub(super) fn ratio(a: &str, b: &str) -> Option<f64> {
    let (a, b) = (luminance(a)?, luminance(b)?);
    Some((a.max(b) + 0.05) / (a.min(b) + 0.05))
}
