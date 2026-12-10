//! Generate Discord CSS from the mappings filtered in stage two.
use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::path::Path;

use crate::data::{Emoji, Mapping};

/// Escape a value for use inside a quoted CSS string.
fn css_string(value: &str) -> String {
    let mut escaped = String::new();
    for c in value.chars() {
        match c {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            c if c.is_control() => escaped.push_str(&format!("\\{:x} ", c as u32)),
            _ => escaped.push(c),
        }
    }
    escaped
}

/// Build Discord image selectors from a glyph and its supported aliases.
fn selectors(emoji: &Emoji) -> String {
    let mut glyphs = BTreeSet::new();
    glyphs.insert(emoji.glyph.clone());
    glyphs.insert(emoji.glyph.chars().filter(|c| *c != '\u{fe0f}').collect());
    let mut selectors: Vec<_> = glyphs
        .into_iter()
        .map(|glyph| format!("img[alt=\"{}\"]", css_string(&glyph)))
        .collect();
    selectors.extend(emoji.aliases.iter().map(|alias| {
        format!(
            "img[data-type=\"emoji\"][data-name=\":{}:\"]",
            css_string(alias)
        )
    }));
    selectors.join(", ")
}

/// Generate rules for an image variant, using the fallback when it is missing.
fn styles(mapping: &Mapping, variant: &str, fallback: Option<&str>) -> String {
    let mut result = String::new();
    for emoji in &mapping.emojis {
        let url = emoji
            .variants
            .get(variant)
            .or_else(|| fallback.and_then(|key| emoji.variants.get(key)));
        let Some(url) = url else { continue };
        result.push_str(&format!(
            "{} {{ content: url(\"{}\"); }}\n",
            selectors(emoji),
            css_string(url)
        ));
    }
    result
}

/// Write all Fluent and Noto stylesheets from Discord-supported mappings.
pub fn generate(fluent: &Mapping, noto: &Mapping, out: &Path) -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(out)?;
    for (filename, mapping, variant, fallback) in [
        ("fluent_default.css", fluent, "three_d", None),
        ("fluent_3d.css", fluent, "three_d", None),
        ("fluent_color.css", fluent, "color", None),
        ("fluent_flat.css", fluent, "flat", None),
        ("fluent_high_contrast.css", fluent, "high_contrast", None),
        ("fluent_animated.css", fluent, "animated", Some("three_d")),
        ("noto_2d.css", noto, "two_d", None),
        ("noto_3d.css", noto, "three_d", None),
    ] {
        fs::write(out.join(filename), styles(mapping, variant, fallback))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn css_uses_supported_aliases_and_falls_back_to_3d() {
        let mapping = Mapping {
            source: "test".into(),
            emojis: vec![Emoji {
                glyph: "❤️".into(),
                name: "heart".into(),
                unicode: "2764 FE0F".into(),
                status: "fully-qualified".into(),
                variants: BTreeMap::from([(
                    "three_d".into(),
                    "https://example.test/heart.png".into(),
                )]),
                aliases: vec!["heart".into()],
            }],
        };
        let animated = styles(&mapping, "animated", Some("three_d"));
        assert!(animated.contains("img[alt=\"❤️\"]"));
        assert!(animated.contains("img[alt=\"❤\"]"));
        assert!(animated.contains("img[data-type=\"emoji\"][data-name=\":heart:\"]"));
        assert!(animated.contains("url(\"https://example.test/heart.png\")"));
        assert!(styles(&mapping, "three_d", None)
            .contains("content: url(\"https://example.test/heart.png\")"));
        assert!(styles(&mapping, "flat", None).is_empty());
    }
}
