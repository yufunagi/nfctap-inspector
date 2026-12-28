use crate::model::{CalypsoRecord, CalypsoTransitCard};
use crate::trace::format_hex;

/// Standard Calypso Intercode / Navigo / MOBIB / OPUS AIDs.
pub const CALYPSO_AIDS: &[(&str, &[u8])] = &[
    ("Calypso (1TIC.ICA / Navigo / MOBIB)", b"1TIC.ICA"),
    ("Calypso (3TIC.ICA)", b"3TIC.ICA"),
    (
        "Calypso Transport (A0000004040125090101)",
        &[0xA0, 0x00, 0x00, 0x04, 0x04, 0x01, 0x25, 0x09, 0x01, 0x01],
    ),
];

/// Well-known EN 1545 Calypso Short File Identifiers (SFIs).
pub const CALYPSO_SFIS: &[(&str, u8, u8)] = &[
    ("Environment & Holder (SFI 0x07)", 0x07, 1),
    ("Events Log (SFI 0x08)", 0x08, 3),
    ("Contracts (SFI 0x09)", 0x09, 3),
    ("Counters (SFI 0x19)", 0x19, 1),
];

/// Summarizes an EN 1545 Calypso record (best-effort country/network extraction).
pub fn summarize_calypso_record(section: &str, record_no: u8, bytes: &[u8]) -> CalypsoRecord {
    let non_zero = bytes.iter().any(|&b| b != 0);
    let summary = if !non_zero {
        "Empty record".to_string()
    } else if section.starts_with("Environment") && bytes.len() >= 6 {
        // EN 1545 EnvVersionNumber (6 bits) + EnvCountryId (12 bits BCD) + EnvIssuerId (8 bits)
        format!(
            "{} bytes — Env Header: {:02X} {:02X} {:02X} {:02X}",
            bytes.len(),
            bytes[0],
            bytes[1],
            bytes[2],
            bytes[3]
        )
    } else {
        format!("{} bytes populated", bytes.len())
    };

    CalypsoRecord {
        section: section.to_string(),
        record_no,
        raw_hex: format_hex(bytes),
        summary,
    }
}

pub fn build_calypso_card(
    network_guess: String,
    aid: &[u8],
    uid_hex: Option<String>,
    records: Vec<CalypsoRecord>,
) -> CalypsoTransitCard {
    CalypsoTransitCard {
        network_guess,
        aid_hex: format_hex(aid),
        uid_hex,
        records,
    }
}
