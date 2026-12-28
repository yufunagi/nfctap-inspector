use std::fmt::Write as _;
use std::time::Instant;

use crate::model::{
    RawAccessKind, RawDumpRow, RawReadTarget, RawRowDetail, TraceDirection, TraceEntry,
};

/// Helper for recording timestamped protocol frames & latencies during a card scan.
#[derive(Debug, Default)]
pub struct TraceRecorder {
    entries: Vec<TraceEntry>,
    started_at: Option<Instant>,
}

impl TraceRecorder {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            started_at: Some(Instant::now()),
        }
    }

    pub fn info(
        &mut self,
        layer: impl Into<String>,
        label: impl Into<String>,
        detail: impl Into<String>,
    ) {
        self.entries.push(TraceEntry {
            direction: TraceDirection::Info,
            layer: layer.into(),
            label: label.into(),
            hex: None,
            detail: Some(detail.into()),
            duration_us: None,
        });
    }

    pub fn tx(
        &mut self,
        layer: impl Into<String>,
        label: impl Into<String>,
        bytes: &[u8],
        detail: Option<String>,
    ) {
        self.entries.push(TraceEntry {
            direction: TraceDirection::Tx,
            layer: layer.into(),
            label: label.into(),
            hex: Some(format_hex(bytes)),
            detail,
            duration_us: None,
        });
    }

    pub fn rx(
        &mut self,
        layer: impl Into<String>,
        label: impl Into<String>,
        bytes: &[u8],
        detail: Option<String>,
        duration_us: u64,
    ) {
        self.entries.push(TraceEntry {
            direction: TraceDirection::Rx,
            layer: layer.into(),
            label: label.into(),
            hex: Some(format_hex(bytes)),
            detail,
            duration_us: Some(duration_us),
        });
    }

    pub fn err(
        &mut self,
        layer: impl Into<String>,
        label: impl Into<String>,
        detail: impl Into<String>,
        duration_us: Option<u64>,
    ) {
        self.entries.push(TraceEntry {
            direction: TraceDirection::Error,
            layer: layer.into(),
            label: label.into(),
            hex: None,
            detail: Some(detail.into()),
            duration_us,
        });
    }

    pub fn elapsed_ms(&self) -> f64 {
        self.started_at
            .map(|t| t.elapsed().as_secs_f64() * 1000.0)
            .unwrap_or(0.0)
    }

    pub fn into_entries(self) -> Vec<TraceEntry> {
        self.entries
    }
}

pub fn format_hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn format_ascii(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| {
            if (0x20..=0x7E).contains(&b) {
                b as char
            } else {
                '.'
            }
        })
        .collect()
}

/// Formats bytes in 4-byte register-map words with an 8-byte midpoint divider.
pub fn format_hex_words(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 3 + 8);
    for (i, b) in bytes.iter().enumerate() {
        if i > 0 {
            if i % 8 == 0 {
                out.push_str("  │  ");
            } else if i % 4 == 0 {
                out.push_str("  ");
            } else {
                out.push(' ');
            }
        }
        let _ = write!(&mut out, "{b:02X}");
    }
    out
}

/// Splits an arbitrary byte slice into 16-byte memory-map rows (`+0x0000`, `+0x0010`, ...).
pub fn build_memory_map_rows(
    access_label: &str,
    status: RawAccessKind,
    bytes: &[u8],
    read_target: Option<RawReadTarget>,
) -> Vec<RawDumpRow> {
    if bytes.is_empty() {
        return Vec::new();
    }
    bytes
        .chunks(16)
        .enumerate()
        .map(|(idx, chunk)| RawDumpRow {
            address: format!("+0x{:04X}", idx * 16),
            access_label: access_label.to_string(),
            status,
            hex_data: Some(format_hex_words(chunk)),
            detail: RawRowDetail::Text(format_ascii(chunk)),
            read_target: read_target.clone(),
        })
        .collect()
}
