use serde::{Deserialize, Serialize};

/// High-level protocol family detected from ATR / PC/SC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProtocolFamily {
    TypeF,
    Iso7816,
    TypeAMemory,
    Iso15693,
    Unknown,
}

impl ProtocolFamily {
    pub fn label(&self) -> &'static str {
        match self {
            Self::TypeF => "JIS X 6319-4 (Type F / FeliCa)",
            Self::Iso7816 => "ISO/IEC 7816-4 (Type A / B)",
            Self::TypeAMemory => "ISO/IEC 14443-A Memory (NTAG / MIFARE)",
            Self::Iso15693 => "ISO/IEC 15693 (NFC Forum Type 5 / ICODE)",
            Self::Unknown => "Unknown",
        }
    }
}

/// Summary of the parsed PC/SC ATR.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtrSummary {
    pub raw_hex: String,
    pub family: ProtocolFamily,
    pub card_kind: String,
    pub storage_type: Option<String>,
}

/// One recorded step in the live protocol trace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TraceDirection {
    Tx,
    Rx,
    Info,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraceEntry {
    pub direction: TraceDirection,
    pub layer: String,
    pub label: String,
    pub hex: Option<String>,
    pub detail: Option<String>,
    pub duration_us: Option<u64>,
}

/// Japanese Transit IC (Suica / PASMO / ICOCA / etc.) single history entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JpTransitHistoryEntry {
    pub date: String,
    pub terminal_type: String,
    pub terminal_type_ja: String,
    pub process_type: String,
    pub process_type_ja: String,
    pub is_charge: bool,
    pub is_shopping: bool,
    pub is_bus: bool,
    pub entry_station: Option<String>,
    pub entry_station_ja: Option<String>,
    pub exit_station: Option<String>,
    pub exit_station_ja: Option<String>,
    pub entry_code: String,
    pub exit_code: String,
    pub balance_yen: u32,
    pub delta_yen: Option<i32>,
    pub region_code: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JpTransitCard {
    pub brand: String,
    pub system_code: String,
    pub idm_hex: String,
    pub balance_yen: u32,
    pub history: Vec<JpTransitHistoryEntry>,
}

/// Japanese E-Money (Rakuten Edy / nanaco / WAON) history entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JpEMoneyHistoryEntry {
    pub sequence: u32,
    pub kind: String,
    pub kind_ja: String,
    pub amount_yen: Option<i32>,
    /// Remaining balance after this transaction, if encoded in the card's history block.
    pub balance_yen: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JpEMoneyCard {
    pub brand: String,
    /// Always privacy-masked (`****-****-****-1234`); raw card numbers are never retained.
    pub card_number_masked: Option<String>,
    pub idm_hex: String,
    pub balance_yen: u32,
    pub history: Vec<JpEMoneyHistoryEntry>,
}

/// Hong Kong Octopus card (FeliCa System 0x8008).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HkOctopusCard {
    pub idm_hex: String,
    pub raw_value: u32,
    pub balance_hkd: f64,
    pub offset_used: i32,
}

/// EMV Contactless Payment card (read-only public metadata).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmvApplication {
    pub aid_hex: String,
    pub label: String,
    pub priority: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmvTlvNode {
    pub tag_hex: String,
    pub name: String,
    pub value_hex: String,
    pub text_preview: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmvPaymentCard {
    pub brand: String,
    pub label: String,
    pub aid_hex: String,
    pub masked_pan: Option<String>,
    pub expiry: Option<String>,
    pub language: Option<String>,
    pub applications: Vec<EmvApplication>,
    pub tlv_entries: Vec<EmvTlvNode>,
}

/// European / International Calypso transit card (EN 1545 public records).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalypsoRecord {
    pub section: String,
    pub record_no: u8,
    pub raw_hex: String,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalypsoTransitCard {
    pub network_guess: String,
    pub aid_hex: String,
    pub uid_hex: Option<String>,
    pub records: Vec<CalypsoRecord>,
}

/// NFC Forum NDEF record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum NdefRecordKind {
    Uri {
        uri: String,
    },
    Text {
        lang: String,
        text: String,
    },
    Wifi {
        ssid: String,
        auth_type: String,
        password_masked: Option<String>,
    },
    VCard {
        raw: String,
    },
    Mime {
        mime_type: String,
        payload_preview: String,
    },
    Unknown {
        tnf: u8,
        type_name: String,
        payload_hex: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NdefTagCard {
    pub protocol: ProtocolFamily,
    pub tag_type: String,
    pub uid_or_idm_hex: String,
    pub variant: Option<String>,
    pub used_bytes: usize,
    pub capacity_bytes: Option<usize>,
    pub writable: bool,
    pub records: Vec<NdefRecordKind>,
    pub raw_ndef_hex: String,
}

/// Extracted text or custom-matched field for student ID / employee ID / generic cards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractedField {
    pub label: String,
    pub value: String,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GenericCard {
    pub protocol: ProtocolFamily,
    pub title: String,
    pub matched_profile: Option<String>,
    pub uid_or_idm_hex: String,
    pub system_codes: Vec<String>,
    pub extracted_fields: Vec<ExtractedField>,
}

/// International ISO 7816-4 transit IC card (Korea T-money/Cashbee, Singapore EZ-Link, China T-Union).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlobalTransitCard {
    pub network: String,
    pub country: String,
    pub aid_hex: String,
    pub uid_hex: Option<String>,
    pub balance_display: String,
    pub card_number_masked: Option<String>,
    pub details: Vec<(String, String)>,
}

/// MIFARE DESFire contactless smart card (read-only version & application directory).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesfireAppEntry {
    pub aid_hex: String,
    pub known_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesfireCard {
    pub uid_hex: String,
    pub hw_version: Option<String>,
    pub sw_version: Option<String>,
    pub storage_desc: Option<String>,
    pub applications: Vec<DesfireAppEntry>,
}

/// Unified decoded card profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CardProfile {
    JpTransit(JpTransitCard),
    JpEMoney(JpEMoneyCard),
    HkOctopus(HkOctopusCard),
    GlobalTransit(GlobalTransitCard),
    EmvPayment(EmvPaymentCard),
    CalypsoTransit(CalypsoTransitCard),
    Desfire(DesfireCard),
    NdefTag(NdefTagCard),
    Generic(GenericCard),
}

impl CardProfile {
    pub fn display_title(&self) -> String {
        match self {
            Self::JpTransit(c) => c.brand.clone(),
            Self::JpEMoney(c) => c.brand.clone(),
            Self::HkOctopus(_) => "Octopus (八達通)".to_string(),
            Self::GlobalTransit(c) => c.network.clone(),
            Self::EmvPayment(c) => format!("{} ({})", c.brand, c.label),
            Self::CalypsoTransit(c) => c.network_guess.clone(),
            Self::Desfire(_) => "MIFARE DESFire".to_string(),
            Self::NdefTag(c) => c
                .variant
                .as_ref()
                .map(|v| format!("NFC NDEF ({v})"))
                .unwrap_or_else(|| format!("NFC NDEF ({})", c.tag_type)),
            Self::Generic(c) => c.title.clone(),
        }
    }

    pub fn primary_id(&self) -> &str {
        match self {
            Self::JpTransit(c) => &c.idm_hex,
            Self::JpEMoney(c) => &c.idm_hex,
            Self::HkOctopus(c) => &c.idm_hex,
            Self::GlobalTransit(c) => c
                .card_number_masked
                .as_deref()
                .or(c.uid_hex.as_deref())
                .unwrap_or(&c.aid_hex),
            Self::EmvPayment(c) => c.masked_pan.as_deref().unwrap_or(&c.aid_hex),
            Self::CalypsoTransit(c) => c.uid_hex.as_deref().unwrap_or(&c.aid_hex),
            Self::Desfire(c) => &c.uid_hex,
            Self::NdefTag(c) => &c.uid_or_idm_hex,
            Self::Generic(c) => &c.uid_or_idm_hex,
        }
    }

    pub fn badge_text(&self) -> &'static str {
        match self {
            Self::JpTransit(_) => "JP TRANSIT",
            Self::JpEMoney(_) => "E-MONEY",
            Self::HkOctopus(_) => "OCTOPUS",
            Self::GlobalTransit(_) => "TRANSIT",
            Self::EmvPayment(_) => "EMV",
            Self::CalypsoTransit(_) => "CALYPSO",
            Self::Desfire(_) => "DESFIRE",
            Self::NdefTag(_) => "NDEF",
            Self::Generic(_) => "GENERIC",
        }
    }
}

/// Generated code snippets showcasing `nfctap` and comparing with `nfcpy`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeComparison {
    pub nfctap_rust: String,
    pub nfcpy_python: String,
}

/// Access / status badge for a single row in the register-map style Raw view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RawAccessKind {
    /// Successfully read plaintext / public data.
    ReadPlain,
    /// Successfully read writable area.
    ReadWrite,
    /// Skipped because encryption or mutual authentication is required.
    AuthRequired,
    /// Redacted to protect sensitive data (e.g., EMV PAN / Track 2).
    Redacted,
    /// Skipped because not queried by the active decoder or unsupported.
    Skipped,
}

/// Structured, localizable reason / note for a Raw register-map row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RawNote {
    AuthRequiredReadOnly,
    PlainServiceNotQueried,
    SearchServiceUnsupported,
    SecondarySystemNotQueried,
    SystemPollFailed,
    PlainReadEmpty,
    EmvRecordRedacted,
    EmvAccessDenied,
    EmvGpoDeclined,
    EmvSelectFailed(String),
    EmvPinNeverSent,
    OtherFilesSkippedReadOnly,
    CalypsoRecordUnavailable(String),
    CalypsoSamAuthSkipped,
    IsoPublicAidNotMatched,
    IsoPrivateAppSkipped,
    TypeAConfigSkipped,
    TypeAAuthRequired,
    TypeAProtectedOrEnd,
}

/// Detail column content for a Raw register-map row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RawRowDetail {
    /// Raw ASCII preview or dynamic metadata (e.g. `NDEF len=42 B`).
    Text(String),
    /// Structured note localized by the UI layer.
    Note(RawNote),
}

/// Identifies how to generate a targeted read snippet when clicking a row in the Raw register map.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RawReadTarget {
    /// Type F (FeliCa) single-block read (System Code + Service Code + Block index).
    TypeFBlock {
        system_code: u16,
        service_code: u16,
        block: u16,
    },
    /// Type F (FeliCa) encrypted / auth-required service (existence check + auth note).
    TypeFAuthService { system_code: u16, service_code: u16 },
    /// Type F (FeliCa) unqueried plaintext service (reads block 0).
    TypeFPlainService { system_code: u16, service_code: u16 },
    /// ISO/IEC 7816-4 SELECT AID (with FCI).
    Iso7816SelectAid { label: String, aid: Vec<u8> },
    /// ISO/IEC 7816-4 READ RECORD (SELECT AID + SFI + record number).
    Iso7816Record {
        aid: Vec<u8>,
        sfi: u8,
        record_no: u8,
    },
    /// ISO/IEC 7816-4 Type 4 NDEF EF READ BINARY.
    Iso7816Binary {
        aid: Vec<u8>,
        fid: u16,
        offset: u16,
        length: usize,
    },
    /// Type A Memory (NTAG / Ultralight) 4-byte page read.
    TypeAPage { page: u16 },
    /// Type A NDEF read (`read_ndef()`).
    TypeANdef,
    /// ISO/IEC 15693 (NFC Forum Type 5) block read via PC/SC Part 3 (`FF B0`).
    Iso15693Block { block: u16 },
}

/// One structured row in a register-map / memory-map style Raw dump.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawDumpRow {
    /// Address, block index, service code, SFI/record, or page number (e.g. `BLK 00`, `0x0088`, `+0x0000`).
    pub address: String,
    /// Access control or field type label (e.g. `Cyclic R/O`, `Random R/W`, `Purse`, `FCI`).
    pub access_label: String,
    /// Status kind controlling badge & row highlight.
    pub status: RawAccessKind,
    /// Formatted hex bytes (4-byte grouped words) or `None` when skipped/redacted.
    pub hex_data: Option<String>,
    /// ASCII preview or localizable note / skip reason.
    pub detail: RawRowDetail,
    /// Optional target metadata enabling click-to-generate focused read code for this row.
    pub read_target: Option<RawReadTarget>,
}

/// Raw low-level memory / service dump section (register-map style).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawDumpSection {
    pub title: String,
    pub subtitle: Option<String>,
    pub rows: Vec<RawDumpRow>,
}

/// Complete scan output delivered from `nfctap-cards` to the UI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScanResult {
    pub reader_name: String,
    pub is_demo: bool,
    pub atr: AtrSummary,
    pub transport_strategy: Option<String>,
    pub total_duration_ms: f64,
    pub profile: CardProfile,
    pub trace: Vec<TraceEntry>,
    pub raw_dump: Vec<RawDumpSection>,
}

/// Structured outcome of a queued NDEF write operation (localized by the UI).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NdefWriteOutcome {
    Written { bytes: usize },
    NotWritableTag,
    Failed(String),
}

/// Events emitted by the background PC/SC watcher service.
#[derive(Debug, Clone)]
pub enum InspectorEvent {
    ReadersUpdated(Vec<String>),
    CardScanned(Box<ScanResult>),
    NdefWriteFinished { outcome: NdefWriteOutcome },
    WatcherError(String),
}

/// Payload for writing an NDEF message to an NTAG / Type 2 tag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WriteNdefPayload {
    Uri(String),
    Text { lang: String, text: String },
    Wifi { ssid: String, password: String },
}
