//! Versioned destination profiles (checklist 1.06). A profile is data: each rule has a stable id, its source and the
//! date it was checked, the measurement method, units, comparator, severity and repair guidance. The built-in ACX
//! profile is `profiles/acx.json`; its version is pinned in every report. A person can save a copy with other limits,
//! which is then labelled custom everywhere it appears.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Source {
    pub url: Option<String>,
    pub quote: String,
    /// When the source was last checked (YYYY-MM-DD); None when it has not been confirmed.
    pub verified: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProfileSource {
    pub title: String,
    pub url: String,
    pub verified: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    File,
    Book,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CheckKind {
    /// Measured by the program.
    Machine,
    /// Needs a person to listen; never passes on its own.
    Listening,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Outside the limit means the file will be refused.
    Fail,
    /// Outside the limit is worth fixing but is not a refusal.
    Warning,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Comparator {
    None,
    Equals { value: serde_json::Value },
    AtMost { value: f64 },
    AtLeast { value: f64 },
    Between { min: f64, max: f64 },
    /// Below `recommended_min` is a warning (a recommendation); above `max` takes the rule's severity.
    Spacing { recommended_min: f64, max: f64 },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Rule {
    pub id: String,
    pub scope: Scope,
    pub check: CheckKind,
    pub title: String,
    pub requirement: String,
    pub source: Source,
    pub method: String,
    pub units: Option<String>,
    pub comparator: Comparator,
    pub severity: Severity,
    pub guidance: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Profile {
    pub id: String,
    pub version: String,
    pub name: String,
    pub destination: String,
    /// True for a copy a person made; reports say so.
    pub custom: bool,
    pub label: Option<String>,
    /// For a custom copy: the profile and version it was made from.
    pub based_on: Option<String>,
    pub measurement_version: String,
    pub sources: Vec<ProfileSource>,
    /// What the destination asks of the cover picture (checklist 7.09), if anything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<CoverRules>,
    pub rules: Vec<Rule>,
}

/// The cover picture's requirements. Measured from the picture's own bytes; what it shows is for a person to look at.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CoverRules {
    pub source: Source,
    /// Outside a requirement: fail, or warning while the source is not confirmed.
    pub severity: Severity,
    /// "jpeg", "png", "tiff".
    pub formats: Vec<String>,
    pub min_pixels: u32,
    pub square: bool,
    /// RGB of at least 24 bits: 8 or more each of red, green and blue (not CMYK or greyscale).
    pub rgb_24bit: bool,
    /// The lowest resolution the file may give itself, if there is one.
    #[serde(default)]
    pub min_dpi: Option<u32>,
    pub max_megabytes: f64,
    /// What a person checks by looking.
    pub look: Vec<String>,
}

impl Profile {
    /// The built-in ACX profile.
    pub fn acx() -> Self {
        serde_json::from_str(include_str!("../profiles/acx.json")).expect("the built-in ACX profile is valid")
    }

    pub fn from_json(text: &str) -> Result<Self, String> {
        let p: Profile = serde_json::from_str(text).map_err(|e| format!("not a valid profile: {e}"))?;
        let mut seen = std::collections::HashSet::new();
        for r in &p.rules {
            if !seen.insert(&r.id) {
                return Err(format!("the profile lists rule {} twice", r.id));
            }
        }
        Ok(p)
    }

    pub fn rule(&self, id: &str) -> Option<&Rule> {
        self.rules.iter().find(|r| r.id == id)
    }

    /// A copy a person can change, labelled custom and remembering what it came from.
    pub fn custom_copy(&self, label: &str) -> Self {
        let mut p = self.clone();
        p.custom = true;
        p.label = Some(label.to_string());
        p.based_on = Some(format!("{} {}", self.id, self.version));
        p
    }

    /// How the profile is named in a report: "ACX (Audible) 2026.12.22", or with "custom: <label>".
    pub fn display_name(&self) -> String {
        match (&self.custom, &self.label) {
            (true, Some(l)) => format!("{} {} (custom: {l}, based on {})", self.name, self.version, self.based_on.as_deref().unwrap_or("?")),
            (true, None) => format!("{} {} (custom)", self.name, self.version),
            _ => format!("{} {}", self.name, self.version),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_acx_profile_is_complete() {
        let p = Profile::acx();
        assert_eq!(p.measurement_version, crate::analysis::MEASUREMENT_VERSION, "profile and engine must agree");
        assert!(!p.custom);
        for r in &p.rules {
            assert!(r.id.starts_with("acx."), "{}", r.id);
            assert!(!r.guidance.is_empty() && !r.requirement.is_empty() && !r.title.is_empty(), "{}", r.id);
            if r.source.url.is_some() {
                assert!(r.source.verified.is_some(), "{} has a source but no verification date", r.id);
            }
        }
        // Round trip, and every rule id unique.
        let back = Profile::from_json(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(back, p);
        assert_eq!(p.rule("acx.file.rms").unwrap().comparator, Comparator::Between { min: -23.0, max: -18.0 });
    }

    #[test]
    fn a_custom_copy_says_so() {
        let c = Profile::acx().custom_copy("Partner handoff");
        assert!(c.custom);
        assert_eq!(c.based_on.as_deref(), Some("acx 2026.12.22"));
        assert!(c.display_name().contains("custom: Partner handoff"));
    }

    #[test]
    fn duplicate_rule_ids_are_refused() {
        let mut p = Profile::acx();
        p.rules.push(p.rules[0].clone());
        assert!(Profile::from_json(&serde_json::to_string(&p).unwrap()).is_err());
    }
}
