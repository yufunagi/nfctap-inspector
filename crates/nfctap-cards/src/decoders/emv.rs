use crate::model::{EmvApplication, EmvPaymentCard, EmvTlvNode};
use crate::trace::{format_ascii, format_hex};

/// EMV Proximity Payment System Environment (PPSE) AID: `2PAY.SYS.DDF01`.
pub const AID_PPSE: &[u8] = b"2PAY.SYS.DDF01";

#[derive(Debug, Clone)]
pub struct TlvItem {
    pub tag: u32,
    pub constructed: bool,
    pub value: Vec<u8>,
    pub children: Vec<TlvItem>,
}

/// Parses BER-TLV encoded bytes into a tree.
pub fn parse_ber_tlv(data: &[u8]) -> Vec<TlvItem> {
    let mut items = Vec::new();
    let mut i = 0;
    while i < data.len() {
        // Skip padding bytes (0x00 or 0xFF)
        if data[i] == 0x00 || data[i] == 0xFF {
            i += 1;
            continue;
        }
        let first = data[i];
        let constructed = (first & 0x20) != 0;
        let mut tag = u32::from(first);
        i += 1;
        if (first & 0x1F) == 0x1F {
            while i < data.len() {
                let b = data[i];
                tag = (tag << 8) | u32::from(b);
                i += 1;
                if (b & 0x80) == 0 {
                    break;
                }
            }
        }
        if i >= data.len() {
            break;
        }
        let len_byte = data[i];
        i += 1;
        let len = if (len_byte & 0x80) == 0 {
            usize::from(len_byte)
        } else {
            let num_bytes = usize::from(len_byte & 0x7F);
            if num_bytes == 0 || num_bytes > 3 || i + num_bytes > data.len() {
                break;
            }
            let mut l = 0usize;
            for _ in 0..num_bytes {
                l = (l << 8) | usize::from(data[i]);
                i += 1;
            }
            l
        };
        if i + len > data.len() {
            break;
        }
        let value = data[i..i + len].to_vec();
        i += len;
        let children = if constructed {
            parse_ber_tlv(&value)
        } else {
            Vec::new()
        };
        items.push(TlvItem {
            tag,
            constructed,
            value,
            children,
        });
    }
    items
}

pub fn find_all_tags<'a>(items: &'a [TlvItem], target_tag: u32, out: &mut Vec<&'a TlvItem>) {
    for item in items {
        if item.tag == target_tag {
            out.push(item);
        }
        if !item.children.is_empty() {
            find_all_tags(&item.children, target_tag, out);
        }
    }
}

pub fn find_first_tag(items: &[TlvItem], target_tag: u32) -> Option<&TlvItem> {
    for item in items {
        if item.tag == target_tag {
            return Some(item);
        }
        if let Some(found) = find_first_tag(&item.children, target_tag) {
            return Some(found);
        }
    }
    None
}

/// Extracts candidate EMV applications from a PPSE FCI response.
pub fn parse_ppse_applications(ppse_fci: &[u8]) -> Vec<EmvApplication> {
    let tree = parse_ber_tlv(ppse_fci);
    let mut app_templates = Vec::new();
    find_all_tags(&tree, 0x61, &mut app_templates);

    let mut apps = Vec::new();
    for tmpl in app_templates {
        let Some(aid_item) = find_first_tag(&tmpl.children, 0x4F) else {
            continue;
        };
        let label = find_first_tag(&tmpl.children, 0x50)
            .map(|l| String::from_utf8_lossy(&l.value).trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| guess_emv_brand(&aid_item.value).to_string());
        let priority = find_first_tag(&tmpl.children, 0x87).and_then(|p| p.value.first().copied());
        apps.push(EmvApplication {
            aid_hex: format_hex(&aid_item.value),
            label,
            priority,
        });
    }
    apps.sort_by_key(|a| a.priority.unwrap_or(0xFF));
    apps
}

/// Builds a minimal PDOL data object list (`83 <len> <values>`) for GET PROCESSING OPTIONS.
/// Populates a benign Terminal Transaction Qualifiers (9F66) only at the exact requested offset.
pub fn build_gpo_command_data(fci: &[u8]) -> Vec<u8> {
    let tree = parse_ber_tlv(fci);
    let Some(pdol) = find_first_tag(&tree, 0x9F38) else {
        return vec![0x83, 0x00];
    };
    let mut payload = Vec::new();
    let mut i = 0;
    let bytes = &pdol.value;
    while i < bytes.len() {
        let first = bytes[i];
        let mut tag = u32::from(first);
        i += 1;
        if (first & 0x1F) == 0x1F {
            while i < bytes.len() {
                let b = bytes[i];
                tag = (tag << 8) | u32::from(b);
                i += 1;
                if (b & 0x80) == 0 {
                    break;
                }
            }
        }
        if i >= bytes.len() {
            break;
        }
        let field_len = usize::from(bytes[i]);
        i += 1;
        if payload.len() + field_len > 127 {
            break;
        }
        if tag == 0x9F66 && field_len == 4 {
            // Benign qVSDC offline-capable TTQ hint
            payload.extend_from_slice(&[0x36, 0x00, 0x00, 0x00]);
        } else {
            payload.resize(payload.len() + field_len, 0u8);
        }
    }

    let mut out = Vec::with_capacity(2 + payload.len());
    out.push(0x83);
    out.push(payload.len() as u8);
    out.extend_from_slice(&payload);
    out
}

/// Extracts `(sfi, first_record, last_record)` entries from a GPO response (Format 1 `80` or Format 2 `77`/`94`).
pub fn extract_afl_entries(gpo_resp: &[u8]) -> Vec<(u8, u8, u8)> {
    let tree = parse_ber_tlv(gpo_resp);
    let afl_bytes: Option<&[u8]> = if let Some(afl) = find_first_tag(&tree, 0x94) {
        Some(afl.value.as_slice())
    } else if let Some(fmt1) = find_first_tag(&tree, 0x80) {
        if fmt1.value.len() >= 6 {
            Some(&fmt1.value[2..])
        } else {
            None
        }
    } else {
        None
    };

    let Some(bytes) = afl_bytes else {
        return Vec::new();
    };
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| (c[0] >> 3, c[1], c[2]))
        .filter(|&(sfi, first, last)| sfi > 0 && first > 0 && last >= first)
        .collect()
}

/// Builds an `EmvPaymentCard` from collected TLV responses (FCI + GPO + READ RECORDs).
pub fn build_emv_card(
    aid: &[u8],
    applications: Vec<EmvApplication>,
    all_tlv_blobs: &[Vec<u8>],
) -> EmvPaymentCard {
    let mut parsed_items = Vec::new();
    for blob in all_tlv_blobs {
        parsed_items.extend(parse_ber_tlv(blob));
    }

    let brand = guess_emv_brand(aid).to_string();
    let label = find_first_tag(&parsed_items, 0x50)
        .or_else(|| find_first_tag(&parsed_items, 0x9F12))
        .map(|t| String::from_utf8_lossy(&t.value).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| brand.clone());

    let language = find_first_tag(&parsed_items, 0x5F2D)
        .map(|t| String::from_utf8_lossy(&t.value).trim().to_string())
        .filter(|s| !s.is_empty());

    let (masked_pan, expiry_from_track2) = extract_masked_pan_and_expiry(&parsed_items);
    let expiry = find_first_tag(&parsed_items, 0x5F24)
        .and_then(|t| format_yymmdd(&t.value))
        .or(expiry_from_track2);

    let mut tlv_entries = Vec::new();
    flatten_tlv_for_display(&parsed_items, &mut tlv_entries);

    EmvPaymentCard {
        brand,
        label,
        aid_hex: format_hex(aid),
        masked_pan,
        expiry,
        language,
        applications,
        tlv_entries,
    }
}

fn extract_masked_pan_and_expiry(items: &[TlvItem]) -> (Option<String>, Option<String>) {
    if let Some(pan_item) = find_first_tag(items, 0x5A) {
        let digits: String = pan_item
            .value
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<String>()
            .trim_end_matches('F')
            .to_string();
        return (mask_pan(&digits), None);
    }

    // Fallback: Track 2 Equivalent Data (tag 0x57): PAN 'D' YYMM ...
    if let Some(t2) = find_first_tag(items, 0x57) {
        let hex: String = t2.value.iter().map(|b| format!("{b:02X}")).collect();
        if let Some((pan_part, rest)) = hex.split_once('D') {
            let exp = if rest.len() >= 4 {
                Some(format!("20{}/{}", &rest[0..2], &rest[2..4]))
            } else {
                None
            };
            return (mask_pan(pan_part), exp);
        }
    }

    (None, None)
}

pub fn mask_pan(digits: &str) -> Option<String> {
    let clean: String = digits.chars().filter(|c| c.is_ascii_digit()).collect();
    if clean.len() < 8 {
        return None;
    }
    let last4 = &clean[clean.len() - 4..];
    Some(format!("•••• •••• •••• {last4}"))
}

fn format_yymmdd(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 2 {
        return None;
    }
    let yy = format!("{:02X}", bytes[0]);
    let mm = format!("{:02X}", bytes[1]);
    Some(format!("20{yy}/{mm}"))
}

fn flatten_tlv_for_display(items: &[TlvItem], out: &mut Vec<EmvTlvNode>) {
    for item in items {
        if item.constructed {
            flatten_tlv_for_display(&item.children, out);
        } else {
            // Redact raw PAN / Track2 in TLV table for privacy
            let is_sensitive = matches!(item.tag, 0x5A | 0x57 | 0x9F6B);
            let value_hex = if is_sensitive {
                "[MASKED FOR PRIVACY]".to_string()
            } else {
                format_hex(&item.value)
            };
            let text_preview = if is_sensitive {
                None
            } else {
                let ascii = format_ascii(&item.value);
                if ascii.chars().filter(|&c| c != '.').count() >= 3 {
                    Some(ascii)
                } else {
                    None
                }
            };
            out.push(EmvTlvNode {
                tag_hex: format!("{:X}", item.tag),
                name: emv_tag_name(item.tag).to_string(),
                value_hex,
                text_preview,
            });
        }
    }
}

pub fn guess_emv_brand(aid: &[u8]) -> &'static str {
    if aid.starts_with(&[0xA0, 0x00, 0x00, 0x00, 0x03]) {
        "Visa"
    } else if aid.starts_with(&[0xA0, 0x00, 0x00, 0x00, 0x04]) {
        "Mastercard"
    } else if aid.starts_with(&[0xA0, 0x00, 0x00, 0x00, 0x65]) {
        "JCB"
    } else if aid.starts_with(&[0xA0, 0x00, 0x00, 0x00, 0x25]) {
        "American Express"
    } else if aid.starts_with(&[0xA0, 0x00, 0x00, 0x01, 0x52]) {
        "Discover"
    } else if aid.starts_with(&[0xA0, 0x00, 0x00, 0x03, 0x33]) {
        "UnionPay"
    } else {
        "EMV Contactless"
    }
}

fn emv_tag_name(tag: u32) -> &'static str {
    match tag {
        0x4F => "Application Identifier (AID)",
        0x50 => "Application Label",
        0x57 => "Track 2 Equivalent Data",
        0x5A => "Application PAN",
        0x5F24 => "Application Expiration Date",
        0x5F25 => "Application Effective Date",
        0x5F28 => "Issuer Country Code",
        0x5F2D => "Language Preference",
        0x82 => "Application Interchange Profile (AIP)",
        0x84 => "Dedicated File (DF) Name",
        0x87 => "Application Priority Indicator",
        0x94 => "Application File Locator (AFL)",
        0x9F12 => "Application Preferred Name",
        0x9F38 => "PDOL",
        0x9F4D => "Log Entry",
        _ => "EMV Data Element",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ppse_and_masks_pan() {
        // Minimal PPSE FCI with Visa AID A0000000031010 and label "VISA CREDIT"
        let ppse: Vec<u8> = vec![
            0x6F, 0x20, // FCI Template (32 bytes)
            0xA5, 0x1E, // FCI Proprietary (30 bytes)
            0xBF, 0x0C, 0x1B, // FCI Issuer Discretionary Data (27 bytes)
            0x61, 0x19, // Application Template (25 bytes)
            0x4F, 0x07, 0xA0, 0x00, 0x00, 0x00, 0x03, 0x10, 0x10, // AID (9 bytes)
            0x50, 0x0B, b'V', b'I', b'S', b'A', b' ', b'C', b'R', b'E', b'D', b'I',
            b'T', // Label (13 bytes)
            0x87, 0x01, 0x01, // Priority (3 bytes)
        ];
        let apps = parse_ppse_applications(&ppse);
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].label, "VISA CREDIT");
        assert_eq!(apps[0].aid_hex, "A0 00 00 00 03 10 10");

        // Record with PAN 4111 1111 1111 4242 and expiry 2029/08
        let rec = vec![
            0x70, 0x10, 0x5A, 0x08, 0x41, 0x11, 0x11, 0x11, 0x11, 0x11, 0x42, 0x42, 0x5F, 0x24,
            0x03, 0x29, 0x08, 0x31,
        ];
        let card = build_emv_card(
            &[0xA0, 0x00, 0x00, 0x00, 0x03, 0x10, 0x10],
            apps,
            &[ppse, rec],
        );
        assert_eq!(card.brand, "Visa");
        assert_eq!(card.masked_pan.as_deref(), Some("•••• •••• •••• 4242"));
        assert_eq!(card.expiry.as_deref(), Some("2029/08"));
        // Verify raw PAN is masked in TLV list
        let pan_node = card.tlv_entries.iter().find(|n| n.tag_hex == "5A").unwrap();
        assert_eq!(pan_node.value_hex, "[MASKED FOR PRIVACY]");
    }
}
