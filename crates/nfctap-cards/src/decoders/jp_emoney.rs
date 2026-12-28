use crate::model::{JpEMoneyCard, JpEMoneyHistoryEntry};

pub const SYSTEM_COMMON_FE00: u16 = 0xFE00;

// Rakuten Edy
pub const EDY_SERVICE_ATTR: u16 = 0x110B;
pub const EDY_SERVICE_BALANCE: u16 = 0x1317;
pub const EDY_SERVICE_HISTORY: u16 = 0x170F;

// nanaco
pub const NANACO_SERVICE_ID: u16 = 0x558B;
pub const NANACO_SERVICE_BALANCE: u16 = 0x5597;
pub const NANACO_SERVICE_HISTORY: u16 = 0x564F;

// WAON
pub const WAON_SERVICE_ID: u16 = 0x684F;
pub const WAON_SERVICE_BALANCE: u16 = 0x6817;
pub const WAON_SERVICE_HISTORY: u16 = 0x680B;

/// Decodes Rakuten Edy blocks (`attr`, `balance`, `history`).
pub fn decode_edy(
    idm_hex: String,
    attr_block: Option<&[u8; 16]>,
    balance_block: &[u8; 16],
    history_blocks: &[[u8; 16]],
) -> JpEMoneyCard {
    let balance_yen = u32::from_le_bytes([
        balance_block[0],
        balance_block[1],
        balance_block[2],
        balance_block[3],
    ]);

    let card_number_masked = attr_block.map(|b| mask_card_number(&format_bcd_grouped(&b[2..10])));

    let mut history = Vec::new();
    for b in history_blocks {
        if b.iter().all(|&x| x == 0) {
            continue;
        }
        let kind_code = b[0];
        let seq = u32::from(u16::from_be_bytes([b[2], b[3]]));
        let amount = u32::from_be_bytes([b[8], b[9], b[10], b[11]]) as i32;
        let bal = u32::from_be_bytes([b[12], b[13], b[14], b[15]]);
        let (kind, kind_ja, signed_amount) = match kind_code {
            0x02 => ("Charge", "チャージ", amount),
            0x04 => ("Gift Charge", "Edyギフト", amount),
            0x20 => ("Payment", "支払い", -amount),
            _ => ("Transaction", "利用", -amount),
        };
        history.push(JpEMoneyHistoryEntry {
            sequence: seq,
            kind: kind.to_string(),
            kind_ja: kind_ja.to_string(),
            amount_yen: Some(signed_amount),
            balance_yen: Some(bal),
        });
    }

    JpEMoneyCard {
        brand: "Rakuten Edy".to_string(),
        card_number_masked,
        idm_hex,
        balance_yen,
        history,
    }
}

/// Decodes nanaco blocks (`id`, `balance`, `history`).
pub fn decode_nanaco(
    idm_hex: String,
    id_block: Option<&[u8; 16]>,
    balance_block: &[u8; 16],
    history_blocks: &[[u8; 16]],
) -> JpEMoneyCard {
    let balance_yen = u32::from_le_bytes([
        balance_block[0],
        balance_block[1],
        balance_block[2],
        balance_block[3],
    ]);
    let card_number_masked = id_block.map(|b| mask_card_number(&format_bcd_grouped(&b[0..8])));

    let mut history = Vec::new();
    for (idx, b) in history_blocks.iter().enumerate() {
        if b.iter().all(|&x| x == 0) {
            continue;
        }
        let kind_code = b[0];
        let amount = u32::from_be_bytes([b[1], b[2], b[3], b[4]]) as i32;
        let bal = u32::from_be_bytes([b[5], b[6], b[7], b[8]]);
        let (kind, kind_ja, signed_amount) = match kind_code {
            0x47 => ("Payment", "支払い", -amount),
            0x6F | 0x70 => ("Charge", "チャージ", amount),
            0x83 => ("Point Exchange", "ポイント交換", amount),
            _ => ("Transaction", "利用", -amount),
        };
        history.push(JpEMoneyHistoryEntry {
            sequence: (idx + 1) as u32,
            kind: kind.to_string(),
            kind_ja: kind_ja.to_string(),
            amount_yen: Some(signed_amount),
            balance_yen: Some(bal),
        });
    }

    JpEMoneyCard {
        brand: "nanaco".to_string(),
        card_number_masked,
        idm_hex,
        balance_yen,
        history,
    }
}

/// Decodes WAON blocks (`id`, `balance`, `history`).
pub fn decode_waon(
    idm_hex: String,
    id_block: Option<&[u8; 16]>,
    balance_block: &[u8; 16],
    history_blocks: &[[u8; 16]],
) -> JpEMoneyCard {
    let balance_yen = u32::from(u16::from_le_bytes([balance_block[0], balance_block[1]]));
    let card_number_masked = id_block.map(|b| mask_card_number(&format_bcd_grouped(&b[0..8])));

    let mut history = Vec::new();
    for (idx, b) in history_blocks.iter().enumerate() {
        if b.iter().all(|&x| x == 0) {
            continue;
        }
        let kind_code = b[1];
        let (kind, kind_ja) = match kind_code {
            0x04 => ("Payment", "支払い"),
            0x0C | 0x10 => ("Charge", "チャージ"),
            0x18 => ("Auto Charge", "オートチャージ"),
            _ => ("Transaction", "利用"),
        };
        history.push(JpEMoneyHistoryEntry {
            sequence: (idx + 1) as u32,
            kind: kind.to_string(),
            kind_ja: kind_ja.to_string(),
            amount_yen: None,
            balance_yen: None,
        });
    }

    JpEMoneyCard {
        brand: "WAON".to_string(),
        card_number_masked,
        idm_hex,
        balance_yen,
        history,
    }
}

fn format_bcd_grouped(bytes: &[u8]) -> String {
    let digits: String = bytes.iter().map(|b| format!("{b:02X}")).collect();
    digits
        .as_bytes()
        .chunks(4)
        .map(|c| std::str::from_utf8(c).unwrap_or(""))
        .collect::<Vec<_>>()
        .join("-")
}

fn mask_card_number(full: &str) -> String {
    let parts: Vec<&str> = full.split('-').collect();
    if parts.len() >= 4 {
        format!("****-****-****-{}", parts[parts.len() - 1])
    } else {
        "****".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_edy_balance_and_history() {
        let mut attr = [0u8; 16];
        attr[2..10].copy_from_slice(&[0x12, 0x34, 0x56, 0x78, 0x90, 0x12, 0x34, 0x56]);
        let mut bal = [0u8; 16];
        bal[0..4].copy_from_slice(&3500u32.to_le_bytes());
        let mut hist = [0u8; 16];
        hist[0] = 0x20; // payment
        hist[2..4].copy_from_slice(&12u16.to_be_bytes());
        hist[8..12].copy_from_slice(&450u32.to_be_bytes());
        hist[12..16].copy_from_slice(&3500u32.to_be_bytes());

        let card = decode_edy("01 12 22 33 44 55 66 77".into(), Some(&attr), &bal, &[hist]);
        assert_eq!(card.brand, "Rakuten Edy");
        assert_eq!(card.balance_yen, 3500);
        assert_eq!(
            card.card_number_masked.as_deref(),
            Some("****-****-****-3456")
        );
        assert_eq!(card.history[0].amount_yen, Some(-450));
    }
}
