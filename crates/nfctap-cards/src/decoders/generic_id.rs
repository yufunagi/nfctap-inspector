use encoding_rs::SHIFT_JIS;

use crate::model::ExtractedField;

/// Extracts human-readable strings (UTF-8 / Shift-JIS / ASCII) from plaintext card blocks,
/// useful for inspecting Japanese university student IDs, employee badges, and custom FeliCa/Type A tags.
pub fn extract_readable_strings(
    blocks: &[(String, Vec<u8>)],
) -> (Vec<ExtractedField>, Vec<String>) {
    let mut fields = Vec::new();
    let mut strings = Vec::new();

    for (source, bytes) in blocks {
        if bytes.iter().all(|&b| b == 0 || b == 0xFF) {
            continue;
        }
        // Trim trailing NUL / 0xFF / spaces
        let trimmed = trim_padding(bytes);
        if trimmed.len() < 3 {
            continue;
        }

        // Try UTF-8 first, then Shift-JIS
        let decoded = if let Ok(s) = std::str::from_utf8(trimmed) {
            clean_printable(s)
        } else {
            let (cow, _, had_errors) = SHIFT_JIS.decode(trimmed);
            if !had_errors {
                clean_printable(&cow)
            } else {
                extract_ascii_runs(trimmed)
            }
        };

        if decoded.chars().count() < 3 {
            continue;
        }

        if !strings.contains(&decoded) {
            strings.push(decoded.clone());
        }

        // Heuristic field classification for student/employee IDs
        if let Some(label) = classify_candidate(&decoded) {
            fields.push(ExtractedField {
                label: label.to_string(),
                value: decoded,
                source: source.clone(),
            });
        }
    }

    (fields, strings)
}

fn trim_padding(bytes: &[u8]) -> &[u8] {
    let start = bytes
        .iter()
        .position(|&b| b != 0x00 && b != 0xFF && b != b' ')
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|&b| b != 0x00 && b != 0xFF && b != b' ')
        .map(|i| i + 1)
        .unwrap_or(start);
    &bytes[start..end]
}

fn clean_printable(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .filter(|c| !c.is_control() && *c != '\u{FFFD}')
        .collect();
    cleaned.trim().to_string()
}

fn extract_ascii_runs(bytes: &[u8]) -> String {
    let mut best = String::new();
    let mut current = String::new();
    for &b in bytes {
        if (0x20..=0x7E).contains(&b) {
            current.push(b as char);
        } else {
            if current.trim().len() > best.len() {
                best = current.trim().to_string();
            }
            current.clear();
        }
    }
    if current.trim().len() > best.len() {
        best = current.trim().to_string();
    }
    best
}

fn classify_candidate(s: &str) -> Option<&'static str> {
    let trimmed = s.trim();
    // Typical Japanese university student ID / employee ID pattern: 6-14 alphanumeric chars with digits
    let is_id_like = (6..=14).contains(&trimmed.len())
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-')
        && trimmed.chars().any(|c| c.is_ascii_digit());
    if is_id_like {
        return Some("ID / Number Candidate");
    }
    // Contains Katakana / Kanji (possible name or affiliation)
    let has_cjk = trimmed
        .chars()
        .any(|c| ('\u{30A0}'..='\u{30FF}').contains(&c) || ('\u{4E00}'..='\u{9FFF}').contains(&c));
    if has_cjk && trimmed.chars().count() >= 2 {
        return Some("Text / Name Candidate");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_shift_jis_and_student_id() {
        let (sjis_name, _, _) = SHIFT_JIS.encode("山田 太郎");
        let blocks = vec![
            (
                "Service 0x100B / Block 0".into(),
                b"2026CS0142\0\0\0\0\0\0".to_vec(),
            ),
            ("Service 0x100B / Block 1".into(), sjis_name.into_owned()),
        ];
        let (fields, strings) = extract_readable_strings(&blocks);
        assert!(strings.contains(&"2026CS0142".to_string()));
        assert!(strings.contains(&"山田 太郎".to_string()));
        assert_eq!(fields.len(), 2);
    }
}
