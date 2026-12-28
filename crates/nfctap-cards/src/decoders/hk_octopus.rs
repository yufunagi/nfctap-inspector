use crate::model::HkOctopusCard;

pub const SYSTEM_OCTOPUS: u16 = 0x8008;
pub const SERVICE_OCTOPUS_BALANCE: u16 = 0x0117;

/// Standard offset for modern Octopus cards (500 => 50.0 HKD negative limit).
/// Legacy cards issued before 2017 used offset 350 (35.0 HKD).
pub const OCTOPUS_MODERN_OFFSET: i32 = 500;

/// Decodes a Hong Kong Octopus balance block (`System 0x8008`, `Service 0x0117`, block 0).
pub fn decode_octopus(idm_hex: String, block0: &[u8; 16]) -> HkOctopusCard {
    let raw_value = u32::from_be_bytes([block0[0], block0[1], block0[2], block0[3]]);
    let balance_hkd = (raw_value as i64 - i64::from(OCTOPUS_MODERN_OFFSET)) as f64 / 10.0;

    HkOctopusCard {
        idm_hex,
        raw_value,
        balance_hkd,
        offset_used: OCTOPUS_MODERN_OFFSET,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_octopus_balance() {
        let mut blk = [0u8; 16];
        // raw = 1785 -> (1785 - 500) / 10.0 = 128.5 HKD
        blk[0..4].copy_from_slice(&1785u32.to_be_bytes());
        let card = decode_octopus("01 23 45 67 89 AB CD EF".into(), &blk);
        assert!((card.balance_hkd - 128.5).abs() < 0.001);
    }
}
