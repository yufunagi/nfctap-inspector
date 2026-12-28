use crate::decoders::{emv, generic_id, hk_octopus, jp_emoney, jp_transit, ndef};
use crate::model::{
    AtrSummary, CalypsoRecord, CalypsoTransitCard, CardProfile, GenericCard, NdefTagCard,
    ProtocolFamily, RawAccessKind, RawDumpRow, RawDumpSection, RawNote, RawReadTarget,
    RawRowDetail, ScanResult, TraceDirection, TraceEntry, WriteNdefPayload,
};
use crate::trace::{build_memory_map_rows, format_ascii, format_hex, format_hex_words};

/// Identifiers for built-in virtual demo cards (no physical NFC reader required).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DemoCardKind {
    Suica,
    RakutenEdy,
    HkOctopus,
    EmvVisa,
    NtagNdef,
    CalypsoNavigo,
    StudentId,
}

impl DemoCardKind {
    pub const ALL: &'static [DemoCardKind] = &[
        Self::Suica,
        Self::RakutenEdy,
        Self::HkOctopus,
        Self::EmvVisa,
        Self::NtagNdef,
        Self::CalypsoNavigo,
        Self::StudentId,
    ];

    pub fn label_en(&self) -> &'static str {
        match self {
            Self::Suica => "Suica (JP Transit)",
            Self::RakutenEdy => "Rakuten Edy (E-Money)",
            Self::HkOctopus => "Octopus (Hong Kong)",
            Self::EmvVisa => "Visa Contactless (EMV)",
            Self::NtagNdef => "NTAG215 (NDEF URL/Wi-Fi)",
            Self::CalypsoNavigo => "Navigo (EU Calypso)",
            Self::StudentId => "University Student ID",
        }
    }

    pub fn label_ja(&self) -> &'static str {
        match self {
            Self::Suica => "Suica（日本 交通系IC）",
            Self::RakutenEdy => "楽天Edy（電子マネー）",
            Self::HkOctopus => "Octopus（香港 八達通）",
            Self::EmvVisa => "Visa 非接触（EMV決済）",
            Self::NtagNdef => "NTAG215（NDEFタグ）",
            Self::CalypsoNavigo => "Navigo（欧州 Calypso）",
            Self::StudentId => "学生証（汎用FeliCa）",
        }
    }
}

/// Builds a realistic `ScanResult` for the chosen virtual demo card using the real decoders.
pub fn build_demo_scan(kind: DemoCardKind) -> ScanResult {
    match kind {
        DemoCardKind::Suica => demo_suica(),
        DemoCardKind::RakutenEdy => demo_edy(),
        DemoCardKind::HkOctopus => demo_octopus(),
        DemoCardKind::EmvVisa => demo_emv_visa(),
        DemoCardKind::NtagNdef => demo_ntag_ndef(),
        DemoCardKind::CalypsoNavigo => demo_calypso_navigo(),
        DemoCardKind::StudentId => demo_student_id(),
    }
}

fn demo_suica() -> ScanResult {
    let blocks: Vec<[u8; 16]> = vec![
        // 2026-12-26: Tokyo (05-01) -> Shinjuku (25-02), bal 2,480 yen
        [
            0x16, 0x01, 0x00, 0x00, 0x35, 0x9A, 0x05, 0x01, 0x25, 0x02, 0xB0, 0x09, 0x00, 0x01,
            0x42, 0x00,
        ],
        // 2026-12-25: Shibuya (25-0E) -> Tokyo (05-01), bal 2,690 yen
        [
            0x16, 0x01, 0x00, 0x00, 0x35, 0x99, 0x25, 0x0E, 0x05, 0x01, 0x82, 0x0A, 0x00, 0x01,
            0x41, 0x00,
        ],
        // 2026-12-24: Retail purchase (POS), bal 2,900 yen
        [
            0xC7, 0x46, 0x00, 0x00, 0x35, 0x98, 0x62, 0x40, 0x00, 0x00, 0x54, 0x0B, 0x00, 0x01,
            0x40, 0x00,
        ],
        // 2026-12-22: Ticket Vending Charge, bal 3,250 yen
        [
            0x08, 0x02, 0x00, 0x00, 0x35, 0x96, 0x05, 0x01, 0x00, 0x00, 0xB2, 0x0C, 0x00, 0x01,
            0x3F, 0x00,
        ],
    ];
    let card = jp_transit::decode_jp_transit(
        jp_transit::SYSTEM_CYBERNETICS,
        "01 10 04 12 8A 9B 0C 21".into(),
        &blocks,
    )
    .unwrap();

    ScanResult {
        reader_name: "Demo Virtual Reader (SONY RC-S300)".into(),
        is_demo: true,
        atr: AtrSummary {
            raw_hex: "3B 8F 80 01 80 4F 0C A0 00 00 03 06 11 00 3B 00 00 00 00 42".into(),
            family: ProtocolFamily::TypeF,
            card_kind: "TypeF (JIS X 6319-4)".into(),
            storage_type: Some("FeliCa Standard".into()),
        },
        transport_strategy: Some("DirectEscape (CCID Transparent)".into()),
        total_duration_ms: 14.2,
        profile: CardProfile::JpTransit(card),
        trace: vec![
            TraceEntry {
                direction: TraceDirection::Info,
                layer: "PC/SC".into(),
                label: "ATR Classified".into(),
                hex: Some("3B 8F 80 01 80 4F 0C A0 00 00 03 06 11 00 3B 00 00 00 00 42".into()),
                detail: Some("Card::TypeF detected via PC/SC Part 3 ATR".into()),
                duration_us: Some(420),
            },
            TraceEntry {
                direction: TraceDirection::Tx,
                layer: "Type F".into(),
                label: "Poll (REQ) System 0x0003".into(),
                hex: Some("06 00 00 03 01 00".into()),
                detail: Some("JIS X 6319-4 Polling".into()),
                duration_us: None,
            },
            TraceEntry {
                direction: TraceDirection::Rx,
                layer: "Type F".into(),
                label: "Poll Response".into(),
                hex: Some("14 01 01 10 04 12 8A 9B 0C 21 01 01 09 01 08 17 01 4B 00 03".into()),
                detail: Some("IDm: 01 10 04 12 8A 9B 0C 21".into()),
                duration_us: Some(3800),
            },
            TraceEntry {
                direction: TraceDirection::Tx,
                layer: "Type F".into(),
                label: "Read Without Encryption (0x090F, 4 blocks)".into(),
                hex: Some(
                    "10 06 01 10 04 12 8A 9B 0C 21 01 0F 09 04 80 00 80 01 80 02 80 03".into(),
                ),
                detail: Some("Auto-chunked by nfctap::TypeFCard::read_blocks".into()),
                duration_us: None,
            },
            TraceEntry {
                direction: TraceDirection::Rx,
                layer: "Type F".into(),
                label: "4 blocks received (Status 00 00)".into(),
                hex: Some("16 01 00 00 35 9A 05 01 25 02 B0 09 00 01 42 00 ...".into()),
                detail: Some("Balance: ¥2,480".into()),
                duration_us: Some(8900),
            },
        ],
        raw_dump: vec![
            RawDumpSection {
                title: "System 0x0003 · Service 0x090F".into(),
                subtitle: Some("Cyclic R/O · Transit History (16 B / block)".into()),
                rows: blocks
                    .iter()
                    .enumerate()
                    .map(|(i, b)| RawDumpRow {
                        address: format!("BLK {i:02}"),
                        access_label: "Cyclic R/O".into(),
                        status: RawAccessKind::ReadPlain,
                        hex_data: Some(format_hex_words(b)),
                        detail: RawRowDetail::Text(format_ascii(b)),
                        read_target: Some(RawReadTarget::TypeFBlock {
                            system_code: jp_transit::SYSTEM_CYBERNETICS,
                            service_code: jp_transit::SERVICE_HISTORY,
                            block: i as u16,
                        }),
                    })
                    .collect(),
            },
            RawDumpSection {
                title: "System 0x0003 · Protected / Skipped Services".into(),
                subtitle: Some("Enumerated via Search Service Code (0x0A)".into()),
                rows: vec![
                    RawDumpRow {
                        address: "0x0088".into(),
                        access_label: "Random R/W".into(),
                        status: RawAccessKind::AuthRequired,
                        hex_data: None,
                        detail: RawRowDetail::Note(RawNote::AuthRequiredReadOnly),
                        read_target: Some(RawReadTarget::TypeFAuthService {
                            system_code: 0x0003,
                            service_code: 0x0088,
                        }),
                    },
                    RawDumpRow {
                        address: "0x0810".into(),
                        access_label: "Purse Direct".into(),
                        status: RawAccessKind::AuthRequired,
                        hex_data: None,
                        detail: RawRowDetail::Note(RawNote::AuthRequiredReadOnly),
                        read_target: Some(RawReadTarget::TypeFAuthService {
                            system_code: 0x0003,
                            service_code: 0x0810,
                        }),
                    },
                    RawDumpRow {
                        address: "0x090C".into(),
                        access_label: "Cyclic R/W".into(),
                        status: RawAccessKind::AuthRequired,
                        hex_data: None,
                        detail: RawRowDetail::Note(RawNote::AuthRequiredReadOnly),
                        read_target: Some(RawReadTarget::TypeFAuthService {
                            system_code: 0x0003,
                            service_code: 0x090C,
                        }),
                    },
                    RawDumpRow {
                        address: "0x108C".into(),
                        access_label: "Random R/W".into(),
                        status: RawAccessKind::AuthRequired,
                        hex_data: None,
                        detail: RawRowDetail::Note(RawNote::AuthRequiredReadOnly),
                        read_target: Some(RawReadTarget::TypeFAuthService {
                            system_code: 0x0003,
                            service_code: 0x108C,
                        }),
                    },
                ],
            },
        ],
    }
}

fn demo_edy() -> ScanResult {
    let mut attr = [0u8; 16];
    attr[2..10].copy_from_slice(&[0x30, 0x01, 0x42, 0x88, 0x19, 0x20, 0x77, 0x41]);
    let mut bal = [0u8; 16];
    bal[0..4].copy_from_slice(&4820u32.to_le_bytes());
    let mut h0 = [0u8; 16];
    h0[0] = 0x20;
    h0[2..4].copy_from_slice(&88u16.to_be_bytes());
    h0[8..12].copy_from_slice(&380u32.to_be_bytes());
    h0[12..16].copy_from_slice(&4820u32.to_be_bytes());
    let mut h1 = [0u8; 16];
    h1[0] = 0x02;
    h1[2..4].copy_from_slice(&87u16.to_be_bytes());
    h1[8..12].copy_from_slice(&5000u32.to_be_bytes());
    h1[12..16].copy_from_slice(&5200u32.to_be_bytes());

    let card = jp_emoney::decode_edy(
        "01 12 33 44 55 66 77 88".into(),
        Some(&attr),
        &bal,
        &[h0, h1],
    );

    ScanResult {
        reader_name: "Demo Virtual Reader (SONY RC-S300)".into(),
        is_demo: true,
        atr: AtrSummary {
            raw_hex: "3B 8F 80 01 80 4F 0C A0 00 00 03 06 11 00 3B 00 00 00 00 42".into(),
            family: ProtocolFamily::TypeF,
            card_kind: "TypeF (JIS X 6319-4)".into(),
            storage_type: Some("FeliCa Standard".into()),
        },
        transport_strategy: Some("DirectEscape (CCID Transparent)".into()),
        total_duration_ms: 11.6,
        profile: CardProfile::JpEMoney(card),
        trace: vec![
            TraceEntry {
                direction: TraceDirection::Tx,
                layer: "Type F".into(),
                label: "Poll System 0xFE00".into(),
                hex: Some("06 00 FE 00 00 00".into()),
                detail: Some("Common Area (Edy / nanaco / WAON)".into()),
                duration_us: None,
            },
            TraceEntry {
                direction: TraceDirection::Rx,
                layer: "Type F".into(),
                label: "Read Service 0x1317 (Edy Balance)".into(),
                hex: Some(format_hex(&bal)),
                detail: Some("Balance: ¥4,820".into()),
                duration_us: Some(6400),
            },
        ],
        raw_dump: vec![
            RawDumpSection {
                title: "System 0xFE00 · Rakuten Edy".into(),
                subtitle: Some("Plaintext E-Money Services (16 B / block)".into()),
                rows: vec![
                    RawDumpRow {
                        address: "0x1317:00".into(),
                        access_label: "Balance R/O".into(),
                        status: RawAccessKind::ReadPlain,
                        hex_data: Some(format_hex_words(&bal)),
                        detail: RawRowDetail::Text(format_ascii(&bal)),
                        read_target: Some(RawReadTarget::TypeFBlock {
                            system_code: 0xFE00,
                            service_code: 0x1317,
                            block: 0,
                        }),
                    },
                    RawDumpRow {
                        address: "0x170F:00".into(),
                        access_label: "History R/O".into(),
                        status: RawAccessKind::ReadPlain,
                        hex_data: Some(format_hex_words(&h0)),
                        detail: RawRowDetail::Text(format_ascii(&h0)),
                        read_target: Some(RawReadTarget::TypeFBlock {
                            system_code: 0xFE00,
                            service_code: 0x170F,
                            block: 0,
                        }),
                    },
                    RawDumpRow {
                        address: "0x170F:01".into(),
                        access_label: "History R/O".into(),
                        status: RawAccessKind::ReadPlain,
                        hex_data: Some(format_hex_words(&h1)),
                        detail: RawRowDetail::Text(format_ascii(&h1)),
                        read_target: Some(RawReadTarget::TypeFBlock {
                            system_code: 0xFE00,
                            service_code: 0x170F,
                            block: 1,
                        }),
                    },
                ],
            },
            RawDumpSection {
                title: "System 0xFE00 · Protected / Skipped Services".into(),
                subtitle: Some("Enumerated via Search Service Code (0x0A)".into()),
                rows: vec![
                    RawDumpRow {
                        address: "0x110A".into(),
                        access_label: "Random R/O".into(),
                        status: RawAccessKind::AuthRequired,
                        hex_data: None,
                        detail: RawRowDetail::Note(RawNote::AuthRequiredReadOnly),
                        read_target: Some(RawReadTarget::TypeFAuthService {
                            system_code: 0xFE00,
                            service_code: 0x110A,
                        }),
                    },
                    RawDumpRow {
                        address: "0x1314".into(),
                        access_label: "Purse Dec".into(),
                        status: RawAccessKind::AuthRequired,
                        hex_data: None,
                        detail: RawRowDetail::Note(RawNote::AuthRequiredReadOnly),
                        read_target: Some(RawReadTarget::TypeFAuthService {
                            system_code: 0xFE00,
                            service_code: 0x1314,
                        }),
                    },
                ],
            },
        ],
    }
}

fn demo_octopus() -> ScanResult {
    let mut blk = [0u8; 16];
    blk[0..4].copy_from_slice(&2145u32.to_be_bytes());
    let card = hk_octopus::decode_octopus("01 16 80 08 55 44 33 22".into(), &blk);

    ScanResult {
        reader_name: "Demo Virtual Reader (ACS ACR1252U)".into(),
        is_demo: true,
        atr: AtrSummary {
            raw_hex: "3B 8F 80 01 80 4F 0C A0 00 00 03 06 11 00 3B 00 00 00 00 42".into(),
            family: ProtocolFamily::TypeF,
            card_kind: "TypeF (JIS X 6319-4)".into(),
            storage_type: Some("FeliCa Standard".into()),
        },
        transport_strategy: Some("CcidTransparent (FF C2)".into()),
        total_duration_ms: 9.8,
        profile: CardProfile::HkOctopus(card),
        trace: vec![
            TraceEntry {
                direction: TraceDirection::Tx,
                layer: "Type F".into(),
                label: "Poll System 0x8008 (Octopus)".into(),
                hex: Some("06 00 80 08 00 00".into()),
                detail: None,
                duration_us: None,
            },
            TraceEntry {
                direction: TraceDirection::Rx,
                layer: "Type F".into(),
                label: "Read Service 0x0117 Block 0".into(),
                hex: Some(format_hex(&blk)),
                detail: Some("Balance: HK$164.5".into()),
                duration_us: Some(5200),
            },
        ],
        raw_dump: vec![
            RawDumpSection {
                title: "System 0x8008 · Service 0x0117".into(),
                subtitle: Some("Purse R/O · Octopus Balance".into()),
                rows: vec![RawDumpRow {
                    address: "BLK 00".into(),
                    access_label: "Purse R/O".into(),
                    status: RawAccessKind::ReadPlain,
                    hex_data: Some(format_hex_words(&blk)),
                    detail: RawRowDetail::Text(format_ascii(&blk)),
                    read_target: Some(RawReadTarget::TypeFBlock {
                        system_code: 0x8008,
                        service_code: 0x0117,
                        block: 0,
                    }),
                }],
            },
            RawDumpSection {
                title: "System 0x8008 · Protected / Skipped Services".into(),
                subtitle: Some("Enumerated via Search Service Code (0x0A)".into()),
                rows: vec![
                    RawDumpRow {
                        address: "0x0110".into(),
                        access_label: "Purse Direct".into(),
                        status: RawAccessKind::AuthRequired,
                        hex_data: None,
                        detail: RawRowDetail::Note(RawNote::AuthRequiredReadOnly),
                        read_target: Some(RawReadTarget::TypeFAuthService {
                            system_code: 0x8008,
                            service_code: 0x0110,
                        }),
                    },
                    RawDumpRow {
                        address: "0x0114".into(),
                        access_label: "Purse Dec".into(),
                        status: RawAccessKind::AuthRequired,
                        hex_data: None,
                        detail: RawRowDetail::Note(RawNote::AuthRequiredReadOnly),
                        read_target: Some(RawReadTarget::TypeFAuthService {
                            system_code: 0x8008,
                            service_code: 0x0114,
                        }),
                    },
                ],
            },
        ],
    }
}

fn demo_emv_visa() -> ScanResult {
    let ppse: Vec<u8> = vec![
        0x6F, 0x20, 0xA5, 0x1E, 0xBF, 0x0C, 0x1B, 0x61, 0x19, 0x4F, 0x07, 0xA0, 0x00, 0x00, 0x00,
        0x03, 0x10, 0x10, 0x50, 0x0B, b'V', b'I', b'S', b'A', b' ', b'C', b'R', b'E', b'D', b'I',
        b'T', 0x87, 0x01, 0x01,
    ];
    let rec: Vec<u8> = vec![
        0x70, 0x15, 0x5A, 0x08, 0x45, 0x32, 0x01, 0x99, 0x88, 0x77, 0x42, 0x42, 0x5F, 0x24, 0x03,
        0x29, 0x10, 0x31, 0x5F, 0x2D, 0x02, b'e', b'n',
    ];
    let apps = emv::parse_ppse_applications(&ppse);
    let card = emv::build_emv_card(
        &[0xA0, 0x00, 0x00, 0x00, 0x03, 0x10, 0x10],
        apps,
        &[ppse.clone(), rec],
    );

    ScanResult {
        reader_name: "Demo Virtual Reader (ISO 7816-4)".into(),
        is_demo: true,
        atr: AtrSummary {
            raw_hex: "3B 88 80 01 4A 43 4F 50 76 32 34 31 5E".into(),
            family: ProtocolFamily::Iso7816,
            card_kind: "Iso7816 (Type A / B)".into(),
            storage_type: None,
        },
        transport_strategy: Some("PC/SC T=CL (ISO/IEC 7816-4)".into()),
        total_duration_ms: 18.4,
        profile: CardProfile::EmvPayment(card),
        trace: vec![
            TraceEntry {
                direction: TraceDirection::Tx,
                layer: "ISO 7816".into(),
                label: "SELECT PPSE (2PAY.SYS.DDF01)".into(),
                hex: Some("00 A4 04 00 0E 32 50 41 59 2E 53 59 53 2E 44 44 46 30 31 00".into()),
                detail: Some("Read-only public payment directory".into()),
                duration_us: None,
            },
            TraceEntry {
                direction: TraceDirection::Rx,
                layer: "ISO 7816".into(),
                label: "PPSE FCI (SW 90 00)".into(),
                hex: Some(format_hex(&ppse)),
                detail: Some("Found 1 application: VISA CREDIT".into()),
                duration_us: Some(6100),
            },
            TraceEntry {
                direction: TraceDirection::Tx,
                layer: "ISO 7816".into(),
                label: "SELECT AID A0000000031010 + GPO + READ RECORD".into(),
                hex: Some("00 A4 04 00 07 A0 00 00 00 03 10 10 00".into()),
                detail: Some("PAN automatically masked for privacy".into()),
                duration_us: None,
            },
        ],
        raw_dump: vec![
            RawDumpSection {
                title: "EMV PPSE FCI (2PAY.SYS.DDF01)".into(),
                subtitle: Some(format!("{} bytes · BER-TLV", ppse.len())),
                rows: build_memory_map_rows(
                    "FCI",
                    RawAccessKind::ReadPlain,
                    &ppse,
                    Some(RawReadTarget::Iso7816SelectAid {
                        label: "PPSE (2PAY.SYS.DDF01)".into(),
                        aid: emv::AID_PPSE.to_vec(),
                    }),
                ),
            },
            RawDumpSection {
                title: "EMV Protected / Redacted Areas".into(),
                subtitle: Some("Privacy & Read-Only Guard".into()),
                rows: vec![
                    RawDumpRow {
                        address: "SFI 01 #1".into(),
                        access_label: "23 B".into(),
                        status: RawAccessKind::Redacted,
                        hex_data: None,
                        detail: RawRowDetail::Note(RawNote::EmvRecordRedacted),
                        read_target: Some(RawReadTarget::Iso7816Record {
                            aid: vec![0xA0, 0x00, 0x00, 0x00, 0x03, 0x10, 0x10],
                            sfi: 0x01,
                            record_no: 1,
                        }),
                    },
                    RawDumpRow {
                        address: "PIN / AC".into(),
                        access_label: "Private".into(),
                        status: RawAccessKind::AuthRequired,
                        hex_data: None,
                        detail: RawRowDetail::Note(RawNote::EmvPinNeverSent),
                        read_target: None,
                    },
                ],
            },
        ],
    }
}

fn demo_ntag_ndef() -> ScanResult {
    let raw_ndef = ndef::encode_ndef_message(&WriteNdefPayload::Uri(
        "https://github.com/yufunagi/nfctap".into(),
    ));
    let records = ndef::parse_ndef_message(&raw_ndef);
    let card = NdefTagCard {
        protocol: ProtocolFamily::TypeAMemory,
        tag_type: "NFC Forum Type 2 (NTAG)".into(),
        uid_or_idm_hex: "04 A3 2F 1A 9C 62 80".into(),
        variant: Some("NTAG215".into()),
        used_bytes: raw_ndef.len(),
        capacity_bytes: Some(504),
        writable: true,
        records,
        raw_ndef_hex: format_hex(&raw_ndef),
    };

    ScanResult {
        reader_name: "Demo Virtual Reader (PC/SC Part 3)".into(),
        is_demo: true,
        atr: AtrSummary {
            raw_hex: "3B 8F 80 01 80 4F 0C A0 00 00 03 06 03 00 03 00 00 00 00 68".into(),
            family: ProtocolFamily::TypeAMemory,
            card_kind: "TypeAMemory".into(),
            storage_type: Some("MIFARE Ultralight / NTAG".into()),
        },
        transport_strategy: Some("PC/SC Part 3 Pseudo-APDU (FF B0 / FF D6)".into()),
        total_duration_ms: 7.5,
        profile: CardProfile::NdefTag(card),
        trace: vec![
            TraceEntry {
                direction: TraceDirection::Tx,
                layer: "Type A".into(),
                label: "GET UID (FF CA 00 00 00)".into(),
                hex: Some("FF CA 00 00 00".into()),
                detail: None,
                duration_us: None,
            },
            TraceEntry {
                direction: TraceDirection::Rx,
                layer: "Type A".into(),
                label: "read_cc() -> NTAG215 (504 bytes, R/W)".into(),
                hex: Some("E1 10 3E 00".into()),
                detail: Some("Capability Container page 0x03".into()),
                duration_us: Some(2800),
            },
            TraceEntry {
                direction: TraceDirection::Rx,
                layer: "Type A".into(),
                label: "read_ndef() -> URI Record".into(),
                hex: Some(format_hex(&raw_ndef)),
                detail: Some("https://github.com/yufunagi/nfctap".into()),
                duration_us: Some(3900),
            },
        ],
        raw_dump: vec![RawDumpSection {
            title: "Type 2 NDEF Memory Map".into(),
            subtitle: Some(format!("{} bytes payload · NTAG215", raw_ndef.len())),
            rows: {
                let mut rows = build_memory_map_rows(
                    "NDEF",
                    RawAccessKind::ReadWrite,
                    &raw_ndef,
                    Some(RawReadTarget::TypeANdef),
                );
                rows.push(RawDumpRow {
                    address: "PG 82..86".into(),
                    access_label: "Config".into(),
                    status: RawAccessKind::AuthRequired,
                    hex_data: None,
                    detail: RawRowDetail::Note(RawNote::TypeAConfigSkipped),
                    read_target: Some(RawReadTarget::TypeAPage { page: 0x82 }),
                });
                rows
            },
        }],
    }
}

fn demo_calypso_navigo() -> ScanResult {
    let card = CalypsoTransitCard {
        network_guess: "Calypso (1TIC.ICA / Navigo / MOBIB)".into(),
        aid_hex: "31 54 49 43 2E 49 43 41".into(),
        uid_hex: Some("08 4A 91 C2".into()),
        records: vec![
            CalypsoRecord {
                section: "Environment & Holder (SFI 0x07)".into(),
                record_no: 1,
                raw_hex: "04 25 00 01 1A 20 00 00 00 00 00 00 00 00 00 00".into(),
                summary: "16 bytes — Env Header: 04 25 00 01 (FR / Ile-de-France)".into(),
            },
            CalypsoRecord {
                section: "Events Log (SFI 0x08)".into(),
                record_no: 1,
                raw_hex: "1B 42 80 10 00 00 03 01 00 00 00 00 00 00 00 00".into(),
                summary: "16 bytes populated (Metro validation)".into(),
            },
        ],
    };

    ScanResult {
        reader_name: "Demo Virtual Reader (ISO 7816-4)".into(),
        is_demo: true,
        atr: AtrSummary {
            raw_hex: "3B 8F 80 01 80 5A 0A 01 02 20 03 11 03 53 52 46 82 90 00 22".into(),
            family: ProtocolFamily::Iso7816,
            card_kind: "Iso7816 (Type B / Calypso)".into(),
            storage_type: None,
        },
        transport_strategy: Some("PC/SC T=CL (ISO/IEC 7816-4)".into()),
        total_duration_ms: 15.1,
        profile: CardProfile::CalypsoTransit(card),
        trace: vec![
            TraceEntry {
                direction: TraceDirection::Tx,
                layer: "ISO 7816".into(),
                label: "SELECT AID 1TIC.ICA".into(),
                hex: Some("00 A4 04 00 08 31 54 49 43 2E 49 43 41 00".into()),
                detail: Some("EN 1545 Calypso Intercode".into()),
                duration_us: None,
            },
            TraceEntry {
                direction: TraceDirection::Rx,
                layer: "ISO 7816".into(),
                label: "READ RECORD SFI 0x07 #1".into(),
                hex: Some("04 25 00 01 1A 20 00 00 00 00 00 00 00 00 00 00".into()),
                detail: Some("Environment & Holder".into()),
                duration_us: Some(4700),
            },
        ],
        raw_dump: vec![
            RawDumpSection {
                title: "Calypso EN 1545 Public Records".into(),
                subtitle: Some("ISO/IEC 7816-4 READ RECORD".into()),
                rows: vec![
                    RawDumpRow {
                        address: "SFI 07 #1".into(),
                        access_label: "EN 1545".into(),
                        status: RawAccessKind::ReadPlain,
                        hex_data: Some(
                            "04 25 00 01  1A 20 00 00  │  00 00 00 00  00 00 00 00".into(),
                        ),
                        detail: RawRowDetail::Text("Environment & Holder".into()),
                        read_target: Some(RawReadTarget::Iso7816Record {
                            aid: b"1TIC.ICA".to_vec(),
                            sfi: 0x07,
                            record_no: 1,
                        }),
                    },
                    RawDumpRow {
                        address: "SFI 08 #1".into(),
                        access_label: "EN 1545".into(),
                        status: RawAccessKind::ReadPlain,
                        hex_data: Some(
                            "1B 42 80 10  00 00 03 01  │  00 00 00 00  00 00 00 00".into(),
                        ),
                        detail: RawRowDetail::Text("Events Log".into()),
                        read_target: Some(RawReadTarget::Iso7816Record {
                            aid: b"1TIC.ICA".to_vec(),
                            sfi: 0x08,
                            record_no: 1,
                        }),
                    },
                ],
            },
            RawDumpSection {
                title: "Calypso Protected / Skipped Files".into(),
                subtitle: Some("Read-Only Inspection".into()),
                rows: vec![RawDumpRow {
                    address: "SAM".into(),
                    access_label: "Secure".into(),
                    status: RawAccessKind::AuthRequired,
                    hex_data: None,
                    detail: RawRowDetail::Note(RawNote::CalypsoSamAuthSkipped),
                    read_target: None,
                }],
            },
        ],
    }
}

fn demo_student_id() -> ScanResult {
    let (sjis_name, _, _) = encoding_rs::SHIFT_JIS.encode("山田 太郎");
    let raw_blocks = vec![
        (
            "Service 0x100B / Block 0".into(),
            b"2026CS0142\0\0\0\0\0\0".to_vec(),
        ),
        ("Service 0x100B / Block 1".into(), sjis_name.into_owned()),
        (
            "Service 0x100B / Block 2".into(),
            b"Faculty of Eng. ".to_vec(),
        ),
    ];
    let (fields, _) = generic_id::extract_readable_strings(&raw_blocks);
    let card = GenericCard {
        protocol: ProtocolFamily::TypeF,
        title: "University Student ID (FeliCa)".into(),
        matched_profile: Some("Example University Student ID (profiles/*.json)".into()),
        uid_or_idm_hex: "01 2E 44 55 66 77 88 99".into(),
        system_codes: vec!["0x8277".into()],
        extracted_fields: fields,
    };

    ScanResult {
        reader_name: "Demo Virtual Reader (SONY RC-S300)".into(),
        is_demo: true,
        atr: AtrSummary {
            raw_hex: "3B 8F 80 01 80 4F 0C A0 00 00 03 06 11 00 3B 00 00 00 00 42".into(),
            family: ProtocolFamily::TypeF,
            card_kind: "TypeF (JIS X 6319-4)".into(),
            storage_type: Some("FeliCa Standard".into()),
        },
        transport_strategy: Some("DirectEscape (CCID Transparent)".into()),
        total_duration_ms: 12.0,
        profile: CardProfile::Generic(card),
        trace: vec![
            TraceEntry {
                direction: TraceDirection::Info,
                layer: "Type F".into(),
                label: "Request System Code (0x0C) -> 0x8277".into(),
                hex: Some("82 77".into()),
                detail: Some("Matched custom profile & plaintext Shift-JIS/ASCII services".into()),
                duration_us: Some(3200),
            },
            TraceEntry {
                direction: TraceDirection::Rx,
                layer: "Type F".into(),
                label: "Search Service Code (0x0A) -> 0x100B (Plain Read)".into(),
                hex: Some("0B 10".into()),
                detail: Some("Extracted 3 readable blocks".into()),
                duration_us: Some(5400),
            },
        ],
        raw_dump: vec![RawDumpSection {
            title: "System 0x8277 · Service Register Map".into(),
            subtitle: Some("Enumerated via Search Service Code (0x0A)".into()),
            rows: raw_blocks
                .iter()
                .enumerate()
                .map(|(i, (_, b))| RawDumpRow {
                    address: format!("0x100B:{i:02}"),
                    access_label: "Random R/O".into(),
                    status: RawAccessKind::ReadPlain,
                    hex_data: Some(format_hex_words(b)),
                    detail: RawRowDetail::Text(format_ascii(b)),
                    read_target: Some(RawReadTarget::TypeFBlock {
                        system_code: 0x8277,
                        service_code: 0x100B,
                        block: i as u16,
                    }),
                })
                .chain([
                    RawDumpRow {
                        address: "0x1008".into(),
                        access_label: "Random R/W".into(),
                        status: RawAccessKind::AuthRequired,
                        hex_data: None,
                        detail: RawRowDetail::Note(RawNote::AuthRequiredReadOnly),
                        read_target: Some(RawReadTarget::TypeFAuthService {
                            system_code: 0x8277,
                            service_code: 0x1008,
                        }),
                    },
                    RawDumpRow {
                        address: "0x1048".into(),
                        access_label: "Purse Direct".into(),
                        status: RawAccessKind::AuthRequired,
                        hex_data: None,
                        detail: RawRowDetail::Note(RawNote::AuthRequiredReadOnly),
                        read_target: Some(RawReadTarget::TypeFAuthService {
                            system_code: 0x8277,
                            service_code: 0x1048,
                        }),
                    },
                ])
                .collect(),
        }],
    }
}
