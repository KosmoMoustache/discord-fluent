use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mapping {
    pub source: String,
    pub emojis: Vec<Emoji>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Emoji {
    pub glyph: String,
    pub name: String,
    pub unicode: String,
    pub status: String,
    pub variants: BTreeMap<String, String>,
    #[serde(default)]
    pub aliases: Vec<String>,
}

#[derive(Deserialize)]
struct Metadata {
    unicode: String,
    #[serde(rename = "unicodeSkintones", default)]
    unicode_skintones: Vec<String>,
}

/// Normalize code points for asset matching by removing optional FE0F selectors.
fn key(codepoints: &str) -> String {
    codepoints
        .split_whitespace()
        .filter(|c| !c.eq_ignore_ascii_case("fe0f"))
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Return the Git root only when it belongs to this checkout, not a parent repository.
fn checkout_root(path: &Path) -> Option<PathBuf> {
    let output = Command::new("git")
        .arg("-C")
        .arg(path)
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    let root = PathBuf::from(String::from_utf8(output.stdout).ok()?.trim());
    let expected = if path.file_name().is_some_and(|name| name == "assets") {
        path.parent()?
    } else {
        path
    };
    if fs::canonicalize(&root).ok()? == fs::canonicalize(expected).ok()? {
        Some(root)
    } else {
        None
    }
}

/// Resolve the checkout's commit for stable asset URLs, falling back to `main`.
fn revision(path: &Path) -> String {
    let Some(root) = checkout_root(path) else {
        return "main".to_owned();
    };
    Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "main".to_owned())
}

/// Construct an asset URL, percent-encoding each component of its relative path.
fn asset_url(base: &str, revision: &str, relative: &Path) -> String {
    let path = relative
        .components()
        .map(|c| urlencoding::encode(&c.as_os_str().to_string_lossy()).into_owned())
        .collect::<Vec<_>>()
        .join("/");
    format!("{base}/{revision}/{path}")
}

/// Accept either a repository root or its Fluent `assets` directory.
fn assets_dir(path: &Path) -> PathBuf {
    if path.join("assets").is_dir() {
        path.join("assets")
    } else {
        path.to_owned()
    }
}

/// Find the first matching asset file in a variant directory, if it exists.
fn asset_in(dir: &Path, extension: &str) -> Result<Option<PathBuf>, Box<dyn Error>> {
    if !dir.is_dir() {
        return Ok(None);
    }
    let mut files: Vec<PathBuf> = fs::read_dir(dir)?
        .map(|e| e.map(|e| e.path()))
        .collect::<Result<_, _>>()?;
    files.sort();
    Ok(files.into_iter().find(|p| {
        p.is_file()
            && p.extension()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.eq_ignore_ascii_case(extension))
    }))
}

/// Map a single Unicode skin-tone modifier to Fluent's directory name.
fn tone(codepoints: &str) -> Option<&'static str> {
    let tones: Vec<_> = codepoints
        .split_whitespace()
        .filter_map(|s| match s.to_ascii_lowercase().as_str() {
            "1f3fb" => Some("Light"),
            "1f3fc" => Some("Medium-Light"),
            "1f3fd" => Some("Medium"),
            "1f3fe" => Some("Medium-Dark"),
            "1f3ff" => Some("Dark"),
            _ => None,
        })
        .collect();
    if tones.len() == 1 {
        Some(tones[0])
    } else {
        None
    }
}

/// Index available Fluent asset URLs by Unicode sequence using Microsoft metadata.
/// Animated paths can also come from the Git tree when images are not checked out.
fn fluent_index(
    fluent: &Path,
    animated: &Path,
) -> Result<HashMap<String, BTreeMap<String, String>>, Box<dyn Error>> {
    let root = assets_dir(fluent);
    let animation_root = assets_dir(animated);
    if !root.is_dir() || !animation_root.is_dir() {
        return Err("Fluent asset directories do not exist; initialize the submodules".into());
    }
    let static_rev = revision(fluent);
    let animated_rev = revision(animated);
    // The animation checkout may be sparse. Its LFS pointers are enough to
    // discover upstream URLs, so the image files need not be checked out.
    let animated_files: Vec<String> = checkout_root(animated)
        .and_then(|root| {
            Command::new("git")
                .arg("-C")
                .arg(root)
                .args(["-c", "core.quotepath=false"])
                .args(["ls-tree", "-r", "--name-only", "HEAD", "--", "assets"])
                .output()
                .ok()
        })
        .filter(|output| output.status.success())
        .map(|output| {
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let mut index: HashMap<String, BTreeMap<String, String>> = HashMap::new();
    let mut directories: Vec<PathBuf> = fs::read_dir(&root)?
        .map(|e| e.map(|e| e.path()))
        .collect::<Result<_, _>>()?;
    directories.sort();
    let mut metadata_count = 0;
    for dir in directories.into_iter().filter(|p| p.is_dir()) {
        let metadata_path = dir.join("metadata.json");
        if !metadata_path.is_file() {
            continue;
        }
        let metadata: Metadata = serde_json::from_slice(&fs::read(&metadata_path)?)?;
        metadata_count += 1;
        let mut sequences = vec![metadata.unicode.clone()];
        sequences.extend(metadata.unicode_skintones);
        for sequence in sequences {
            let tones = sequence
                .split_whitespace()
                .filter(|s| {
                    matches!(
                        s.to_ascii_lowercase().as_str(),
                        "1f3fb" | "1f3fc" | "1f3fd" | "1f3fe" | "1f3ff"
                    )
                })
                .count();
            if tones > 1 {
                continue;
            }
            let tone = tone(&sequence);
            let asset_dir = tone.map(|t| dir.join(t)).unwrap_or_else(|| {
                if dir.join("Default").is_dir() {
                    dir.join("Default")
                } else {
                    dir.clone()
                }
            });
            let anim_dir = animation_root.join(dir.file_name().unwrap());
            let anim_dir = tone.map(|t| anim_dir.join(t)).unwrap_or_else(|| {
                let default_prefix = format!(
                    "assets/{}/Default/",
                    dir.file_name().unwrap().to_string_lossy()
                );
                if anim_dir.join("Default").is_dir()
                    || animated_files
                        .iter()
                        .any(|p| p.starts_with(&default_prefix))
                {
                    anim_dir.join("Default")
                } else {
                    anim_dir.clone()
                }
            });
            let mut variants = BTreeMap::new();
            for (name, folder, ext) in [
                ("three_d", "3D", "png"),
                ("color", "Color", "svg"),
                ("flat", "Flat", "svg"),
                ("high_contrast", "High Contrast", "svg"),
            ] {
                if let Some(path) = asset_in(&asset_dir.join(folder), ext)? {
                    let rel = Path::new("assets").join(path.strip_prefix(&root)?);
                    variants.insert(
                        name.to_owned(),
                        asset_url(
                            "https://raw.githubusercontent.com/microsoft/fluentui-emoji",
                            &static_rev,
                            &rel,
                        ),
                    );
                }
            }
            if let Some(path) = asset_in(&anim_dir.join("animated"), "png")? {
                let rel = Path::new("assets").join(path.strip_prefix(&animation_root)?);
                variants.insert("animated".to_owned(), asset_url("https://media.githubusercontent.com/media/microsoft/fluentui-emoji-animated", &animated_rev, &rel));
            } else {
                let relative = Path::new("assets")
                    .join(anim_dir.strip_prefix(&animation_root)?)
                    .join("animated");
                let prefix = format!("{}/", relative.to_string_lossy().replace('\\', "/"));
                if let Some(path) = animated_files
                    .iter()
                    .find(|p| p.starts_with(&prefix) && p.ends_with(".png"))
                {
                    variants.insert("animated".to_owned(), asset_url("https://media.githubusercontent.com/media/microsoft/fluentui-emoji-animated", &animated_rev, Path::new(path)));
                }
            }
            index.entry(key(&sequence)).or_default().extend(variants);
        }
    }
    if metadata_count == 0 {
        return Err("No Fluent metadata found; initialize the Fluent checkout".into());
    }
    Ok(index)
}

/// Build Fluent and Noto mappings from Unicode emoji-test data and local sources.
/// Every parsed Unicode entry is retained, even when no matching image is available.
/// Returns an error if required sources are unavailable or no entries are parsed.
pub fn create_mappings(
    emoji_test: &str,
    fluent: &Path,
    animated: &Path,
    noto: &Path,
) -> Result<(Mapping, Mapping), Box<dyn Error>> {
    let fluent_index = fluent_index(fluent, animated)?;
    let tracked = checkout_root(noto)
        .and_then(|root| {
            Command::new("git")
                .arg("-C")
                .arg(root)
                .args([
                    "ls-tree",
                    "-r",
                    "--name-only",
                    "HEAD",
                    "--",
                    "2D/svg",
                    "3D/png/128",
                ])
                .output()
                .ok()
        })
        .filter(|o| o.status.success())
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(str::to_owned)
                .collect::<HashSet<_>>()
        })
        .unwrap_or_default();
    if tracked.is_empty() && (!noto.join("2D/svg").is_dir() || !noto.join("3D/png/128").is_dir()) {
        return Err("Noto asset directories do not exist; initialize the Noto checkout".into());
    }
    let noto_rev = revision(noto);
    let mut fluent_emojis = Vec::new();
    let mut noto_emojis = Vec::new();
    for line in emoji_test.lines() {
        let Some((codepoints, rest)) = line.split_once(';') else {
            continue;
        };
        let Some((status, description)) = rest.split_once('#') else {
            continue;
        };
        let mut parts = description.split_whitespace();
        let Some(glyph) = parts.next() else { continue };
        let Some(version) = parts.next() else {
            continue;
        };
        if !version.starts_with('E') {
            continue;
        }
        let unicode = codepoints.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut emoji = Emoji {
            glyph: glyph.to_owned(),
            name: parts.collect::<Vec<_>>().join(" "),
            unicode: unicode.clone(),
            status: status.trim().to_owned(),
            variants: fluent_index
                .get(&key(&unicode))
                .cloned()
                .unwrap_or_default(),
            aliases: Vec::new(),
        };
        fluent_emojis.push(emoji.clone());
        emoji.variants.clear();
        let codes = key(&unicode)
            .split_whitespace()
            .map(|s| u32::from_str_radix(s, 16).map(|c| format!("{c:04x}")))
            .collect::<Result<Vec<_>, _>>()?
            .join("_");
        for (variant, directory, ext) in
            [("two_d", "2D/svg", "svg"), ("three_d", "3D/png/128", "png")]
        {
            let path = PathBuf::from(directory).join(format!("emoji_u{codes}.{ext}"));
            let tracked_path = path.to_string_lossy().replace('\\', "/");
            if noto.join(&path).is_file() || tracked.contains(&tracked_path) {
                emoji.variants.insert(
                    variant.to_owned(),
                    asset_url(
                        "https://raw.githubusercontent.com/googlefonts/noto-emoji",
                        &noto_rev,
                        &path,
                    ),
                );
            }
        }
        noto_emojis.push(emoji);
    }
    if fluent_emojis.is_empty() {
        return Err("No emoji records found in emoji-test data".into());
    }
    Ok((
        Mapping {
            source: "fluent".into(),
            emojis: fluent_emojis,
        },
        Mapping {
            source: "noto".into(),
            emojis: noto_emojis,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn does_not_use_parent_repository_for_nested_source() {
        let nested = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        assert!(checkout_root(&nested).is_none());
        assert_eq!(revision(&nested), "main");
    }

    #[test]
    fn maps_real_files_by_unicode_and_keeps_unmatched_records() {
        let temp =
            std::env::temp_dir().join(format!("discord-fluent-mapping-{}", std::process::id()));
        let fluent = temp.join("fluent");
        let animated = temp.join("animated");
        let noto = temp.join("noto");
        for path in [
            fluent.join("assets/Thumbs up/Default/3D"),
            fluent.join("assets/Thumbs up/Light/Color"),
            animated.join("assets/Thumbs up/Default/animated"),
            noto.join("2D/svg"),
            noto.join("3D/png/128"),
        ] {
            fs::create_dir_all(path).unwrap();
        }
        fs::write(
            fluent.join("assets/Thumbs up/metadata.json"),
            r#"{"unicode":"1f44d","unicodeSkintones":["1f44d 1f3fb"]}"#,
        )
        .unwrap();
        fs::write(
            fluent.join("assets/Thumbs up/Default/3D/thumbs_up_3d.png"),
            "",
        )
        .unwrap();
        fs::write(
            fluent.join("assets/Thumbs up/Light/Color/thumbs_up_color_light.svg"),
            "",
        )
        .unwrap();
        fs::write(
            animated.join("assets/Thumbs up/Default/animated/thumbs_up_animated.png"),
            "",
        )
        .unwrap();
        fs::write(noto.join("2D/svg/emoji_u1f44d.svg"), "").unwrap();
        let input = "1F44D ; fully-qualified # 👍 E0.6 thumbs up\n1F44D 1F3FB ; fully-qualified # 👍🏻 E1.0 thumbs up: light skin tone\n1F1EB 1F1F7 ; fully-qualified # 🇫🇷 E2.0 flag: France\n";
        let (f, n) = create_mappings(input, &fluent, &animated, &noto).unwrap();
        assert_eq!(f.emojis.len(), 3);
        assert!(f.emojis[0].variants["three_d"]
            .ends_with("assets/Thumbs%20up/Default/3D/thumbs_up_3d.png"));
        assert!(f.emojis[0].variants.contains_key("animated"));
        assert!(f.emojis[1].variants.contains_key("color"));
        assert!(!f.emojis[1].variants.contains_key("three_d"));
        assert!(f.emojis[2].variants.is_empty());
        assert!(n.emojis[0].variants.contains_key("two_d"));
        assert!(n.emojis[1].variants.is_empty());
        assert_eq!(key("2764 FE0F"), key("2764"));
        fs::remove_dir_all(temp).unwrap();
    }
}
