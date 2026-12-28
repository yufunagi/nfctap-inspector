use std::collections::HashMap;
use std::path::Path;

use encoding_rs::SHIFT_JIS;
use serde::{Deserialize, Serialize};

use crate::model::ExtractedField;

/// Declarative custom card profile loaded from `profiles/*.json`.
/// Enables community-contributed student IDs, employee badges, and regional IC cards.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomCardProfile {
    pub name: String,
    pub description: Option<String>,
    /// FeliCa System Code in hex (e.g. "0x8277" or "8277")
    pub system_code: String,
    pub fields: Vec<CustomFieldRule>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomFieldRule {
    pub label: String,
    /// FeliCa Service Code in hex (e.g. "0x100B")
    pub service_code: String,
    pub block: u16,
    pub offset: usize,
    pub length: usize,
    /// "utf8" | "shift_jis" | "ascii" | "u16_le" | "u32_le" | "u32_be" | "hex"
    pub encoding: String,
}

impl CustomCardProfile {
    pub fn parsed_system_code(&self) -> Option<u16> {
        parse_hex_u16(&self.system_code)
    }

    pub fn evaluate(&self, service_blocks: &HashMap<(u16, u16), [u8; 16]>) -> Vec<ExtractedField> {
        let mut out = Vec::new();
        for rule in &self.fields {
            let Some(svc) = parse_hex_u16(&rule.service_code) else {
                continue;
            };
            let Some(block) = service_blocks.get(&(svc, rule.block)) else {
                continue;
            };
            if rule.offset + rule.length > block.len() {
                continue;
            }
            let slice = &block[rule.offset..rule.offset + rule.length];
            let value = decode_field_slice(slice, &rule.encoding);
            if !value.is_empty() {
                out.push(ExtractedField {
                    label: rule.label.clone(),
                    value,
                    source: format!("Service 0x{svc:04X} / Block {}", rule.block),
                });
            }
        }
        out
    }
}

fn parse_hex_u16(s: &str) -> Option<u16> {
    let clean = s.trim().trim_start_matches("0x").trim_start_matches("0X");
    u16::from_str_radix(clean, 16).ok()
}

fn decode_field_slice(slice: &[u8], encoding: &str) -> String {
    match encoding.to_ascii_lowercase().as_str() {
        "utf8" | "ascii" => String::from_utf8_lossy(slice)
            .trim_matches(|c: char| c == '\0' || c.is_whitespace())
            .to_string(),
        "shift_jis" | "sjis" => {
            let (cow, _, _) = SHIFT_JIS.decode(slice);
            cow.trim_matches(|c: char| c == '\0' || c.is_whitespace())
                .to_string()
        }
        "u16_le" if slice.len() >= 2 => u16::from_le_bytes([slice[0], slice[1]]).to_string(),
        "u32_le" if slice.len() >= 4 => {
            u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]).to_string()
        }
        "u32_be" if slice.len() >= 4 => {
            u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]).to_string()
        }
        _ => slice
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// Loads all `.json` custom card profiles from a directory (silently skips missing dir).
pub fn load_profiles_from_dir(dir: &Path) -> Vec<CustomCardProfile> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut profiles = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("json")
            && let Ok(text) = std::fs::read_to_string(&path)
            && let Ok(profile) = serde_json::from_str::<CustomCardProfile>(&text)
        {
            profiles.push(profile);
        }
    }
    profiles
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_custom_student_id_profile() {
        let json = r#"{
            "name": "Example University Student ID",
            "system_code": "0x8277",
            "fields": [
                { "label": "Student ID", "service_code": "0x100B", "block": 0, "offset": 0, "length": 10, "encoding": "ascii" }
            ]
        }"#;
        let profile: CustomCardProfile = serde_json::from_str(json).unwrap();
        assert_eq!(profile.parsed_system_code(), Some(0x8277));

        let mut blocks = HashMap::new();
        let mut b0 = [0u8; 16];
        b0[..10].copy_from_slice(b"2026CS0142");
        blocks.insert((0x100B, 0), b0);

        let fields = profile.evaluate(&blocks);
        assert_eq!(fields.len(), 1);
        assert_eq!(fields[0].label, "Student ID");
        assert_eq!(fields[0].value, "2026CS0142");
    }
}
