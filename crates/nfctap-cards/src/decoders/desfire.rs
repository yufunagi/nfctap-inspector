use crate::model::{DesfireAppEntry, DesfireCard};

/// Parses a 3-byte-per-entry DESFire `GetApplicationIDs` (`90 6A 00 00 00`) response.
pub fn parse_desfire_app_ids(bytes: &[u8]) -> Vec<DesfireAppEntry> {
    bytes
        .as_chunks::<3>()
        .0
        .iter()
        .map(|chunk| {
            // DESFire transmits 24-bit AIDs in little-endian order
            let aid_u32 =
                u32::from(chunk[0]) | (u32::from(chunk[1]) << 8) | (u32::from(chunk[2]) << 16);
            DesfireAppEntry {
                aid_hex: format!("0x{aid_u32:06X}"),
                known_name: known_desfire_app_name(aid_u32).map(ToString::to_string),
            }
        })
        .collect()
}

/// Parses the 7-byte hardware info part 1 from `GetVersion` (`90 60 00 00 00`).
pub fn parse_desfire_hw_info(part1: &[u8]) -> (Option<String>, Option<String>) {
    if part1.len() < 6 {
        return (None, None);
    }
    let hw_ver = format!("{}.{}", part1[3], part1[4]);
    let storage = decode_storage_size(part1[5]);
    (Some(hw_ver), Some(storage))
}

/// Parses the 7-byte software info part 2 from `GetVersion` (`90 AF 00 00 00`).
pub fn parse_desfire_sw_info(part2: &[u8]) -> Option<String> {
    if part2.len() < 5 {
        return None;
    }
    Some(format!("{}.{}", part2[3], part2[4]))
}

pub fn build_desfire_card(
    uid_hex: String,
    hw_part: Option<&[u8]>,
    sw_part: Option<&[u8]>,
    app_bytes: &[u8],
) -> DesfireCard {
    let (hw_version, storage_desc) = hw_part.map(parse_desfire_hw_info).unwrap_or((None, None));
    let sw_version = sw_part.and_then(parse_desfire_sw_info);
    let applications = parse_desfire_app_ids(app_bytes);

    DesfireCard {
        uid_hex,
        hw_version,
        sw_version,
        storage_desc,
        applications,
    }
}

fn decode_storage_size(code: u8) -> String {
    let exp = code >> 1;
    let bytes = 1usize.checked_shl(u32::from(exp)).unwrap_or(0);
    if bytes >= 1024 {
        format!("{} KB", bytes / 1024)
    } else if bytes > 0 {
        format!("{bytes} B")
    } else {
        format!("Code 0x{code:02X}")
    }
}

fn known_desfire_app_name(aid: u32) -> Option<&'static str> {
    match aid {
        0x000001 | 0x000002 => Some("NFC Forum Type 4 NDEF"),
        0x9011F2 => Some("Clipper (San Francisco Bay Area)"),
        0x3010F2 => Some("ORCA (Seattle / Puget Sound)"),
        0x0011F2 => Some("Myki (Melbourne)"),
        0x314553 => Some("Opal (Sydney)"),
        0xF53000 | 0xF53001 => Some("PRESTO (Toronto / Ontario)"),
        0x004078 => Some("HSL (Helsinki)"),
        0x004253 => Some("AT HOP (Auckland)"),
        0x000321 => Some("Leap Card (Dublin)"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_desfire_version_and_apps() {
        let hw = [0x04, 0x01, 0x01, 0x01, 0x00, 0x18, 0x05]; // 4 KB (0x18 >> 1 = 12 => 4096 B)
        let sw = [0x04, 0x01, 0x01, 0x01, 0x04, 0x18, 0x05];
        // Clipper AID 0x9011F2 in little-endian: F2 11 90
        let apps = [0xF2, 0x11, 0x90];
        let card = build_desfire_card("04 11 22 33 44 55 66".into(), Some(&hw), Some(&sw), &apps);
        assert_eq!(card.hw_version.as_deref(), Some("1.0"));
        assert_eq!(card.sw_version.as_deref(), Some("1.4"));
        assert_eq!(card.storage_desc.as_deref(), Some("4 KB"));
        assert_eq!(card.applications.len(), 1);
        assert_eq!(card.applications[0].aid_hex, "0x9011F2");
        assert!(
            card.applications[0]
                .known_name
                .as_deref()
                .unwrap()
                .contains("Clipper")
        );
    }
}
