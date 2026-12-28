use std::collections::HashMap;
use std::path::Path;
use std::sync::{OnceLock, RwLock};

use encoding_rs::SHIFT_JIS;

#[derive(Debug, Clone)]
pub struct StationInfo {
    pub company_ja: String,
    pub line_ja: String,
    pub station_ja: String,
    pub station_en: String,
}

impl StationInfo {
    pub fn display_ja(&self) -> String {
        if self.line_ja.is_empty() {
            format!("{} ({})", self.station_ja, self.company_ja)
        } else {
            format!("{} ({} {})", self.station_ja, self.company_ja, self.line_ja)
        }
    }

    pub fn display_en(&self) -> String {
        if self.station_en.is_empty() {
            self.display_ja()
        } else {
            format!("{} ({})", self.station_en, self.company_ja)
        }
    }
}

type StationMap = HashMap<(u8, u8, u8), StationInfo>;

static STATION_DB: OnceLock<RwLock<StationMap>> = OnceLock::new();

const STATIONS_TSV: &str = include_str!("../data/stations_compact.tsv");

fn db() -> &'static RwLock<StationMap> {
    STATION_DB.get_or_init(|| {
        let mut map = HashMap::new();
        parse_builtin_tsv(STATIONS_TSV, &mut map);
        RwLock::new(map)
    })
}

fn parse_builtin_tsv(text: &str, map: &mut HashMap<(u8, u8, u8), StationInfo>) {
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 7 {
            continue;
        }
        let Some(area) = parse_u8_hex(parts[0]) else {
            continue;
        };
        let Some(line_code) = parse_u8_hex(parts[1]) else {
            continue;
        };
        let Some(sta_code) = parse_u8_hex(parts[2]) else {
            continue;
        };
        map.insert(
            (area, line_code, sta_code),
            StationInfo {
                company_ja: parts[3].to_string(),
                line_ja: parts[4].to_string(),
                station_ja: parts[5].to_string(),
                station_en: parts[6].to_string(),
            },
        );
    }
}

/// Loads an external `StationCode.csv` / `StationCode.tsv` (UTF-8 or Shift-JIS, hex or decimal)
/// and merges entries into the runtime station dictionary.
/// Returns the number of station entries loaded.
pub fn load_external_station_file(path: &Path) -> Result<usize, String> {
    let bytes =
        std::fs::read(path).map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
    let text = match std::str::from_utf8(&bytes) {
        Ok(s) => s.to_string(),
        Err(_) => {
            let (cow, _, _) = SHIFT_JIS.decode(&bytes);
            cow.into_owned()
        }
    };
    let count = load_external_station_str(&text);
    Ok(count)
}

/// Parses an external `StationCode.csv` / `.tsv` string into the global station DB.
pub fn load_external_station_str(text: &str) -> usize {
    let mut loaded = 0usize;
    let Ok(mut guard) = db().write() else {
        return 0;
    };

    let mut is_decimal = false;
    for (idx, raw_line) in text.lines().enumerate() {
        let line = raw_line.trim().trim_start_matches('\u{FEFF}');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let sep = if line.contains('\t') { '\t' } else { ',' };
        let parts: Vec<&str> = line
            .split(sep)
            .map(|s| s.trim().trim_matches('"'))
            .collect();
        if parts.len() < 6 {
            continue;
        }
        if idx == 0 && (parts[0].contains("地区") || parts[0].eq_ignore_ascii_case("area")) {
            if parts[0].contains("10進") || parts[1].contains("10進") {
                is_decimal = true;
            }
            continue;
        }

        let parsed = if is_decimal {
            (
                parts[0].parse::<u8>().ok(),
                parts[1].parse::<u8>().ok(),
                parts[2].parse::<u8>().ok(),
            )
        } else {
            (
                parse_u8_hex(parts[0]),
                parse_u8_hex(parts[1]),
                parse_u8_hex(parts[2]),
            )
        };

        let (Some(area), Some(line_code), Some(sta_code)) = parsed else {
            continue;
        };

        let station_en = parts.get(6).copied().unwrap_or("").to_string();
        let entry = StationInfo {
            company_ja: parts[3].to_string(),
            line_ja: parts[4].to_string(),
            station_ja: parts[5].to_string(),
            station_en,
        };
        // Keep existing English name if already present in built-in compact DB
        guard
            .entry((area, line_code, sta_code))
            .and_modify(|existing| {
                if existing.station_ja.is_empty() {
                    *existing = entry.clone();
                }
            })
            .or_insert(entry);
        loaded += 1;
    }

    loaded
}

/// Automatically searches standard locations (`StationCode.csv`, `data/StationCode.csv`,
/// executable sibling `StationCode.csv`, etc.) and loads the first matching dictionary.
pub fn autoload_external_stations() -> Option<(String, usize)> {
    let mut candidates = vec![
        std::path::PathBuf::from("StationCode.csv"),
        std::path::PathBuf::from("StationCode.tsv"),
        std::path::PathBuf::from("data/StationCode.csv"),
        std::path::PathBuf::from("data/StationCode.tsv"),
    ];
    if let Ok(exe) = std::env::current_exe()
        && let Some(parent) = exe.parent()
    {
        candidates.push(parent.join("StationCode.csv"));
        candidates.push(parent.join("StationCode.tsv"));
        candidates.push(parent.join("data").join("StationCode.csv"));
    }

    for path in candidates {
        if path.is_file()
            && let Ok(count) = load_external_station_file(&path)
            && count > 0
        {
            return Some((path.display().to_string(), count));
        }
    }
    None
}

fn parse_u8_hex(s: &str) -> Option<u8> {
    let clean = s.trim().trim_start_matches("0x").trim_start_matches("0X");
    u8::from_str_radix(clean, 16).ok()
}

/// Looks up a Japanese transit IC station by `(area_code, line_code, station_code)`.
pub fn lookup_station(area: u8, line_code: u8, station_code: u8) -> Option<StationInfo> {
    db().read()
        .ok()?
        .get(&(area, line_code, station_code))
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_tokyo_and_shinjuku() {
        let tokyo = lookup_station(0, 0x05, 0x01).expect("Tokyo station");
        assert_eq!(tokyo.station_ja, "東京");
        assert_eq!(tokyo.station_en, "Tokyo");

        let shinjuku = lookup_station(0, 0x25, 0x02).expect("Shinjuku station");
        assert_eq!(shinjuku.station_ja, "新宿");
        assert_eq!(shinjuku.station_en, "Shinjuku");
    }

    #[test]
    fn loads_external_hex_csv_station_codes() {
        let sample = "地区コード(16進),線区コード(16進),駅順コード(16進),会社名,線区名,駅名\n\
                      2,9f,27,阪急電鉄,京都本,長岡天神\n\
                      2,9f,2d,阪急電鉄,京都本,桂\n";
        let n = load_external_station_str(sample);
        assert_eq!(n, 2);
        let sta = lookup_station(2, 0x9F, 0x27).expect("Nagaoka-Tenjin");
        assert_eq!(sta.station_ja, "長岡天神");
        assert_eq!(sta.company_ja, "阪急電鉄");
    }
}
