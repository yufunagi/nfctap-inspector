use crate::model::GlobalTransitCard;
use crate::trace::format_hex;

/// Korea T-money / Cashbee / EZL AIDs (ISO/IEC 7816-4).
pub const KOREA_TRANSIT_AIDS: &[(&str, &[u8])] = &[
    (
        "T-money (Korea)",
        &[0xD4, 0x10, 0x00, 0x00, 0x03, 0x00, 0x01],
    ),
    (
        "Cashbee / EZL (Korea)",
        &[0xD4, 0x10, 0x00, 0x00, 0x14, 0x00, 0x01],
    ),
    (
        "Cashbee / Rail+ (Korea)",
        &[0xD4, 0x10, 0x65, 0x09, 0x90, 0x00, 0x30],
    ),
];

/// Singapore EZ-Link CEPAS 2.0 AID.
pub const AID_EZLINK_CEPAS: &[u8] = &[0xA0, 0x00, 0x00, 0x03, 0x41, 0x01, 0x01];

/// China T-Union (交通联合) & PBOC transit AIDs.
pub const CHINA_TRANSIT_AIDS: &[(&str, &[u8])] = &[
    (
        "China T-Union (交通联合)",
        &[0xA0, 0x00, 0x00, 0x06, 0x32, 0x01, 0x01, 0x05],
    ),
    (
        "China T-Union (Ext)",
        &[0xA0, 0x00, 0x00, 0x06, 0x32, 0x01, 0x01, 0x06],
    ),
    (
        "Beijing Yikatong (PBOC)",
        &[0x91, 0x56, 0x00, 0x00, 0x14, 0x01, 0x00, 0x01],
    ),
];

/// Decodes Korea T-money / Cashbee GET BALANCE (`90 4C 00 00 04`) response.
pub fn decode_korea_transit(
    network: &str,
    aid: &[u8],
    uid_hex: Option<String>,
    balance_bytes: &[u8],
) -> Option<GlobalTransitCard> {
    if balance_bytes.len() < 4 {
        return None;
    }
    let krw = u32::from_be_bytes([
        balance_bytes[0],
        balance_bytes[1],
        balance_bytes[2],
        balance_bytes[3],
    ]);
    Some(GlobalTransitCard {
        network: network.to_string(),
        country: "South Korea".to_string(),
        aid_hex: format_hex(aid),
        uid_hex,
        balance_display: format!("₩{}", format_int(krw)),
        card_number_masked: None,
        details: vec![
            ("Protocol".into(), "ISO/IEC 7816-4 (KS X 6924)".into()),
            ("Balance Command".into(), "90 4C 00 00 04".into()),
        ],
    })
}

/// Decodes Singapore EZ-Link CEPAS 2.0 GET PURSE (`90 32 03 00 00`) response.
pub fn decode_ezlink_cepas(
    aid: &[u8],
    uid_hex: Option<String>,
    purse_bytes: &[u8],
) -> Option<GlobalTransitCard> {
    if purse_bytes.len() < 16 {
        return None;
    }
    // Bytes 2..5: 24-bit signed big-endian balance in SGD cents
    let raw = ((i32::from(purse_bytes[2])) << 16)
        | ((i32::from(purse_bytes[3])) << 8)
        | i32::from(purse_bytes[4]);
    let cents = if (raw & 0x0080_0000) != 0 {
        raw | !0x00FF_FFFF
    } else {
        raw
    };
    let sgd = cents as f64 / 100.0;

    // Bytes 8..16: 8-byte BCD Card Application Number (CAN)
    let can_full: String = purse_bytes[8..16]
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect();
    let can_masked = if can_full.len() >= 4 {
        Some(format!(
            "•••• •••• •••• {}",
            &can_full[can_full.len() - 4..]
        ))
    } else {
        None
    };

    Some(GlobalTransitCard {
        network: "EZ-Link (CEPAS)".to_string(),
        country: "Singapore".to_string(),
        aid_hex: format_hex(aid),
        uid_hex,
        balance_display: format!("S${sgd:.2}"),
        card_number_masked: can_masked,
        details: vec![
            ("Protocol".into(), "ISO/IEC 7816-4 (CEPAS 2.0)".into()),
            ("Purse Version".into(), format!("0x{:02X}", purse_bytes[0])),
            ("Purse Status".into(), format!("0x{:02X}", purse_bytes[1])),
        ],
    })
}

/// Decodes China T-Union / PBOC GET BALANCE (`80 5C 00 02 04`) response.
pub fn decode_china_transit(
    network: &str,
    aid: &[u8],
    uid_hex: Option<String>,
    balance_bytes: &[u8],
    info_file: Option<&[u8]>,
) -> Option<GlobalTransitCard> {
    if balance_bytes.len() < 4 {
        return None;
    }
    let fen = u32::from_be_bytes([
        balance_bytes[0],
        balance_bytes[1],
        balance_bytes[2],
        balance_bytes[3],
    ]);
    let cny = fen as f64 / 100.0;

    let mut details = vec![
        ("Protocol".into(), "ISO/IEC 7816-4 (PBOC / T-Union)".into()),
        ("Balance Command".into(), "80 5C 00 02 04".into()),
    ];
    let mut card_number_masked = None;

    if let Some(info) = info_file
        && info.len() >= 20
    {
        let card_no: String = info[10..20]
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<String>()
            .trim_start_matches('0')
            .to_string();
        if card_no.len() >= 4 {
            card_number_masked = Some(format!("•••• •••• •••• {}", &card_no[card_no.len() - 4..]));
        }
        if info.len() >= 28 {
            let valid_from = format!(
                "{:02X}{:02X}-{:02X}-{:02X}",
                info[20], info[21], info[22], info[23]
            );
            let valid_until = format!(
                "{:02X}{:02X}-{:02X}-{:02X}",
                info[24], info[25], info[26], info[27]
            );
            details.push(("Validity".into(), format!("{valid_from} ~ {valid_until}")));
        }
    }

    Some(GlobalTransitCard {
        network: network.to_string(),
        country: "China".to_string(),
        aid_hex: format_hex(aid),
        uid_hex,
        balance_display: format!("¥{cny:.2} CNY"),
        card_number_masked,
        details,
    })
}

fn format_int(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (idx, ch) in s.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_tmoney_ezlink_and_tunion() {
        let tm = decode_korea_transit(
            "T-money (Korea)",
            KOREA_TRANSIT_AIDS[0].1,
            None,
            &12500u32.to_be_bytes(),
        )
        .unwrap();
        assert_eq!(tm.balance_display, "₩12,500");

        let mut purse = [0u8; 16];
        purse[0] = 0x02;
        purse[2..5].copy_from_slice(&[0x00, 0x05, 0xDC]); // 1500 cents = S$15.00
        purse[8..16].copy_from_slice(&[0x10, 0x00, 0x12, 0x34, 0x56, 0x78, 0x90, 0x12]);
        let ez = decode_ezlink_cepas(AID_EZLINK_CEPAS, None, &purse).unwrap();
        assert_eq!(ez.balance_display, "S$15.00");
        assert_eq!(
            ez.card_number_masked.as_deref(),
            Some("•••• •••• •••• 9012")
        );

        let tu = decode_china_transit(
            "China T-Union (交通联合)",
            CHINA_TRANSIT_AIDS[0].1,
            None,
            &4280u32.to_be_bytes(),
            None,
        )
        .unwrap();
        assert_eq!(tu.balance_display, "¥42.80 CNY");
    }
}
