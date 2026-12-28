use crate::model::{JpTransitCard, JpTransitHistoryEntry};
use crate::station_db::lookup_station;

pub const SYSTEM_CYBERNETICS: u16 = 0x0003;
pub const SYSTEM_SAPICA: u16 = 0x865E;
pub const SERVICE_HISTORY: u16 = 0x090F;

/// Decodes up to 20 16-byte Cybernetics transit history blocks into a `JpTransitCard`.
pub fn decode_jp_transit(
    system_code: u16,
    idm_hex: String,
    blocks: &[[u8; 16]],
) -> Option<JpTransitCard> {
    let mut entries = Vec::new();
    for block in blocks {
        if block.iter().all(|&b| b == 0) {
            continue;
        }
        entries.push(decode_history_block(block));
    }
    if entries.is_empty() {
        return None;
    }

    // Calculate delta_yen between consecutive entries (newest first).
    for i in 0..entries.len() {
        if i + 1 < entries.len() {
            let curr = entries[i].balance_yen as i32;
            let prev = entries[i + 1].balance_yen as i32;
            entries[i].delta_yen = Some(curr - prev);
        }
    }

    let balance_yen = entries[0].balance_yen;
    let region = entries[0].region_code;
    let all_zero_balance = entries.iter().all(|e| e.balance_yen == 0);
    let brand = guess_brand(system_code, region, all_zero_balance);

    Some(JpTransitCard {
        brand: brand.to_string(),
        system_code: format!("0x{system_code:04X}"),
        idm_hex,
        balance_yen,
        history: entries,
    })
}

pub fn decode_history_block(b: &[u8; 16]) -> JpTransitHistoryEntry {
    let terminal = b[0];
    let process = b[1];
    let raw_date = u16::from_be_bytes([b[4], b[5]]);
    let year = 2000 + ((raw_date >> 9) & 0x7F);
    let month = (raw_date >> 5) & 0x0F;
    let day = raw_date & 0x1F;
    let date = if month > 0 && day > 0 {
        format!("{year:04}-{month:02}-{day:02}")
    } else {
        "-".to_string()
    };

    let entry_line = b[6];
    let entry_sta = b[7];
    let exit_line = b[8];
    let exit_sta = b[9];
    let balance_yen = u32::from(u16::from_le_bytes([b[10], b[11]]));
    let region_code = b[15];

    let (terminal_en, terminal_ja) = terminal_label(terminal);
    let (process_en, process_ja, is_charge, is_shopping, is_bus) = process_label(process);

    let (entry_station, entry_station_ja, exit_station, exit_station_ja) = if is_shopping {
        // For shopping/vending, bytes 6..8 store packed HH:MM:SS time on many cards.
        let hh = (entry_line >> 3) & 0x1F;
        let mm = ((entry_line & 0x07) << 3) | ((entry_sta >> 5) & 0x07);
        let time_label = if hh < 24 && mm < 60 {
            Some(format!("{hh:02}:{mm:02}"))
        } else {
            None
        };
        (time_label.clone(), time_label, None, None)
    } else if is_bus {
        // For bus fares (0x0D / 0x0F), bytes 6..8 are 16-bit bus operator code and bytes 8..10 are stop code.
        let op_code = u16::from_be_bytes([entry_line, entry_sta]);
        let stop_code = u16::from_be_bytes([exit_line, exit_sta]);
        (
            Some(format!("Bus Operator 0x{op_code:04X}")),
            Some(format!("バス事業者 0x{op_code:04X}")),
            Some(format!("Stop 0x{stop_code:04X}")),
            Some(format!("停留所 0x{stop_code:04X}")),
        )
    } else {
        let entry_area = (region_code >> 6) & 0x03;
        let exit_area = (region_code >> 4) & 0x03;
        let en_info = lookup_station(entry_area, entry_line, entry_sta);
        let ex_info = lookup_station(exit_area, exit_line, exit_sta);
        (
            en_info.as_ref().map(|s| s.display_en()),
            en_info.as_ref().map(|s| s.display_ja()),
            ex_info.as_ref().map(|s| s.display_en()),
            ex_info.as_ref().map(|s| s.display_ja()),
        )
    };

    JpTransitHistoryEntry {
        date,
        terminal_type: terminal_en.to_string(),
        terminal_type_ja: terminal_ja.to_string(),
        process_type: process_en.to_string(),
        process_type_ja: process_ja.to_string(),
        is_charge,
        is_shopping,
        is_bus,
        entry_station,
        entry_station_ja,
        exit_station,
        exit_station_ja,
        entry_code: format!("{entry_line:02X}-{entry_sta:02X}"),
        exit_code: format!("{exit_line:02X}-{exit_sta:02X}"),
        balance_yen,
        delta_yen: None,
        region_code,
    }
}

fn guess_brand(system_code: u16, region: u8, all_zero_balance: bool) -> &'static str {
    if system_code == SYSTEM_SAPICA {
        return "SAPICA";
    }
    match (region >> 6) & 0x03 {
        0 => "Suica / PASMO",
        1 => "TOICA / manaca",
        2 if all_zero_balance => "PiTaPa (Postpaid) / ICOCA",
        2 => "ICOCA / PiTaPa",
        3 => "SUGOCA / nimoca / Kitaca",
        _ => "JP Transit IC",
    }
}

fn terminal_label(code: u8) -> (&'static str, &'static str) {
    match code {
        0x03 => ("Fare Adjustment", "精算機"),
        0x05 => ("Bus / Tram", "車載端末"),
        0x07 | 0x08 | 0x12 => ("Ticket Vending", "券売機"),
        0x16 => ("Ticket Gate", "自動改札機"),
        0x17 => ("Simple Gate", "簡易改札機"),
        0x18 | 0x19 => ("Station Office", "窓口端末"),
        0x1A => ("Ticket Gate (Exit)", "改札端末"),
        0x1B => ("Mobile Phone", "モバイル端末"),
        0x1C => ("Transfer Gate", "乗継精算機"),
        0x1D => ("Transfer Gate", "連絡改札機"),
        0x1F => ("Simple Deposit", "簡易入金機"),
        0xC7 | 0xC8 => ("POS / Retail", "物販端末"),
        0xCE => ("Vending Machine", "自販機"),
        _ => ("Terminal", "端末"),
    }
}

fn process_label(code: u8) -> (&'static str, &'static str, bool, bool, bool) {
    match code {
        0x01 => ("Fare Payment", "運賃支払", false, false, false),
        0x02 => ("Charge / Top-up", "チャージ", true, false, false),
        0x03 | 0x04 => ("Ticket Purchase", "磁気券購入", false, false, false),
        0x05 => ("Fare Adjustment", "精算", false, false, false),
        0x06 => ("Window Exit", "窓出", false, false, false),
        0x07 => ("New Issue", "新規発行", true, false, false),
        0x08 => ("Window Deduction", "窓口控除", false, false, false),
        0x0D | 0x0F => ("Bus / Tram Fare", "バス運賃", false, false, true),
        0x14 | 0x15 => ("Auto Charge", "オートチャージ", true, false, false),
        0x46 => ("Retail Purchase", "物販", false, true, false),
        0x48 => ("Point Charge", "特典チャージ", true, false, false),
        0x49 => ("Cash Deposit", "レジ入金", true, true, false),
        0x4A => ("Retail Cancel", "物販取消", true, true, false),
        0xC6 => ("Cash Top-up", "現金併用物販", false, true, false),
        _ => ("Transaction", "利用", false, false, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_suica_rail_and_charge_blocks() {
        // Date: 2026-12-20 -> year=26 (0b0011010), month=12 (0b1100), day=20 (0b10100)
        // raw_date = (26 << 9) | (12 << 5) | 20 = 0x3594
        let rail_block: [u8; 16] = [
            0x16, 0x01, 0x00, 0x00, 0x35, 0x94, // gate, fare, date
            0x05, 0x01, // entry: Tokyo (0x05, 0x01)
            0x25, 0x02, // exit: Shinjuku (0x25, 0x02)
            0xB0, 0x04, // balance: 1200 yen (0x04B0 LE)
            0x00, 0x00, 0x2A, // seq: 42
            0x00, // region: Kanto
        ];
        let prev_block: [u8; 16] = [
            0x08, 0x02, 0x00, 0x00, 0x35, 0x93, // vending, charge, 2026-12-19
            0x05, 0x01, 0x00, 0x00, 0x84, 0x05, // balance: 1412 yen (0x0584 LE)
            0x00, 0x00, 0x29, 0x00,
        ];

        let card = decode_jp_transit(
            SYSTEM_CYBERNETICS,
            "01 02 03 04 05 06 07 08".into(),
            &[rail_block, prev_block],
        )
        .expect("decoded");
        assert_eq!(card.balance_yen, 1200);
        assert_eq!(card.history.len(), 2);
        assert_eq!(card.history[0].date, "2026-12-20");
        assert_eq!(card.history[0].delta_yen, Some(-212));
        assert!(
            card.history[0]
                .entry_station_ja
                .as_deref()
                .unwrap()
                .contains("東京")
        );
        assert!(
            card.history[0]
                .exit_station_ja
                .as_deref()
                .unwrap()
                .contains("新宿")
        );
        assert!(card.history[1].is_charge);
    }
}
