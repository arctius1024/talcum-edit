//! `.talcum/reviews.json`: the latest AI review of each scene, and the findings
//! the author dismissed, which stay dismissed when a scene is reviewed again.

use crate::ai::Finding;
use crate::{CmdResult, META_DIR, err, write_atomic};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const REVIEWS_FILE: &str = "reviews.json";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    /// When it finished, in unix ms.
    created: u64,
    model: String,
    #[serde(default)]
    quick: bool,
    findings: Vec<Finding>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Dismissal {
    /// Scene file.
    file: String,
    category: String,
    quote: String,
    #[serde(default)]
    related_quote: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Reviews {
    version: u32,
    /// Keyed by scene file.
    #[serde(default)]
    scenes: BTreeMap<String, Review>,
    #[serde(default)]
    dismissed: Vec<Dismissal>,
}

impl Default for Reviews {
    fn default() -> Self {
        Reviews {
            version: 1,
            scenes: BTreeMap::new(),
            dismissed: Vec::new(),
        }
    }
}

/// Loads the project's reviews. An unreadable file is an error, so the frontend
/// never replaces it with an empty one.
#[tauri::command]
pub fn read_reviews(root: String) -> CmdResult<Reviews> {
    match fs::read_to_string(Path::new(&root).join(META_DIR).join(REVIEWS_FILE)) {
        Ok(text) => {
            serde_json::from_str(&text).map_err(|e| format!("{META_DIR}/{REVIEWS_FILE}: {e}"))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Reviews::default()),
        Err(e) => Err(err(e)),
    }
}

#[tauri::command]
pub fn save_reviews(root: String, reviews: Reviews) -> CmdResult<()> {
    let dir = Path::new(&root).join(META_DIR);
    fs::create_dir_all(&dir).map_err(err)?;
    let json = serde_json::to_string_pretty(&reviews).map_err(err)?;
    write_atomic(&dir.join(REVIEWS_FILE), json.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reviews_round_trip_and_unreadable_files_are_errors() {
        let dir = std::env::temp_dir().join(format!("talcum-reviews-test-{}", crate::new_id()));
        let root = dir.to_string_lossy().to_string();
        assert_eq!(read_reviews(root.clone()).unwrap(), Reviews::default());
        let reviews: Reviews = serde_json::from_value(serde_json::json!({
            "version": 1,
            "scenes": { "a.md": { "created": 5, "model": "m", "quick": true, "findings": [
                { "category": "prose", "quote": "q", "relatedQuote": null, "explanation": "e" }
            ] } },
            "dismissed": [{ "file": "a.md", "category": "prose", "quote": "q", "relatedQuote": "r" }]
        }))
        .unwrap();
        save_reviews(root.clone(), reviews.clone()).unwrap();
        assert_eq!(read_reviews(root.clone()).unwrap(), reviews);
        fs::write(dir.join(META_DIR).join(REVIEWS_FILE), "{").unwrap();
        assert!(read_reviews(root).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
