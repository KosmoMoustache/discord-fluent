//! Filter the Unicode mappings against the latest Discord export.
use std::collections::{BTreeSet, HashMap};
use std::error::Error;
use std::io::{Error as IoError, ErrorKind};

use serde::Deserialize;

use crate::data::Mapping;

#[derive(Deserialize)]
struct Export {
    emojis: Vec<DiscordEmoji>,
    #[serde(rename = "nameToEmoji")]
    name_to_emoji: HashMap<String, usize>,
    #[serde(rename = "surrogateToEmoji")]
    surrogate_to_emoji: HashMap<String, usize>,
}

#[derive(Deserialize)]
struct DiscordEmoji {
    names: Vec<String>,
    surrogates: String,
}

/// Remove optional FE0F selectors while preserving skin tones and ZWJ sequences.
fn normalize(glyph: &str) -> String {
    glyph.chars().filter(|c| *c != '\u{fe0f}').collect()
}

/// Retain emoji present in the Discord export and attach their names and aliases.
/// Returns an error if the export is invalid or references nonexistent entries.
pub fn create_supported(mapping: &Mapping, export: &str) -> Result<Mapping, Box<dyn Error>> {
    let export: Export = serde_json::from_str(export)?;
    if export.emojis.is_empty() {
        return Err(
            IoError::new(ErrorKind::InvalidData, "Discord export contains no emojis").into(),
        );
    }
    let mut aliases: Vec<BTreeSet<String>> = export
        .emojis
        .iter()
        .map(|emoji| emoji.names.iter().cloned().collect())
        .collect();
    let mut by_glyph: HashMap<String, BTreeSet<usize>> = HashMap::new();
    for (index, emoji) in export.emojis.iter().enumerate() {
        if emoji.surrogates.is_empty() {
            return Err(
                IoError::new(ErrorKind::InvalidData, "Discord emoji has empty surrogates").into(),
            );
        }
        by_glyph
            .entry(normalize(&emoji.surrogates))
            .or_default()
            .insert(index);
    }
    for (name, index) in export.name_to_emoji {
        aliases
            .get_mut(index)
            .ok_or_else(|| IoError::new(ErrorKind::InvalidData, "invalid nameToEmoji index"))?
            .insert(name);
    }
    for (glyph, index) in export.surrogate_to_emoji {
        if index >= export.emojis.len() {
            return Err(
                IoError::new(ErrorKind::InvalidData, "invalid surrogateToEmoji index").into(),
            );
        }
        by_glyph.entry(normalize(&glyph)).or_default().insert(index);
    }
    let mut result = mapping.clone();
    result.emojis = mapping
        .emojis
        .iter()
        .filter_map(|emoji| {
            let indices = by_glyph.get(&normalize(&emoji.glyph))?;
            let mut supported = emoji.clone();
            let mut all: BTreeSet<String> = supported.aliases.into_iter().collect();
            for index in indices {
                all.extend(aliases[*index].iter().cloned());
            }
            supported.aliases = all.into_iter().collect();
            Some(supported)
        })
        .collect();
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Emoji;
    use std::collections::BTreeMap;

    fn emoji(glyph: &str) -> Emoji {
        Emoji {
            glyph: glyph.into(),
            name: String::new(),
            unicode: String::new(),
            status: String::new(),
            variants: BTreeMap::new(),
            aliases: vec![],
        }
    }

    #[test]
    fn preserves_skin_tones_and_all_discord_aliases() {
        // Shape of build/emojis.json, including separate tone entries and index maps.
        let input = r#"{"emojis":[{"names":["wave"],"surrogates":"👋"},{"names":["wave_tone1"],"surrogates":"👋🏻"},{"names":["heart"],"surrogates":"❤️"}],"nameToEmoji":{"wave":0,"waving_hand":0,"wave_tone1":1,"wave::skin-tone-1":1,"heart":2},"surrogateToEmoji":{"👋":0,"👋🏻":1,"❤":2,"❤️":2}}"#;
        let mapping = Mapping {
            source: "test".into(),
            emojis: vec![emoji("👋"), emoji("👋🏻"), emoji("❤"), emoji("😀")],
        };
        let supported = create_supported(&mapping, input).unwrap();
        assert_eq!(supported.emojis.len(), 3);
        assert!(supported.emojis[0].aliases.contains(&"waving_hand".into()));
        assert!(!supported.emojis[0].aliases.contains(&"wave_tone1".into()));
        assert!(supported.emojis[1]
            .aliases
            .contains(&"wave::skin-tone-1".into()));
        assert_eq!(supported.emojis[2].aliases, vec!["heart"]);
    }

    #[test]
    fn rejects_invalid_indices() {
        let input = r#"{"emojis":[{"names":["wave"],"surrogates":"👋"}],"nameToEmoji":{"wave":9},"surrogateToEmoji":{"👋":0}}"#;
        let mapping = Mapping {
            source: "test".into(),
            emojis: vec![],
        };
        assert!(create_supported(&mapping, input).is_err());
    }
}
