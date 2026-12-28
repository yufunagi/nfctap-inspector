use std::collections::HashMap;
use std::time::Instant;

use nfctap::prelude::*;

use crate::decoders::custom_profile::CustomCardProfile;
use crate::decoders::{
    asia_transit, calypso, desfire, emv, generic_id, hk_octopus, jp_emoney, jp_transit, ndef,
};
use crate::model::{
    AtrSummary, CardProfile, GenericCard, NdefTagCard, ProtocolFamily, RawAccessKind, RawDumpRow,
    RawDumpSection, RawNote, RawReadTarget, RawRowDetail, ScanResult,
};
use crate::trace::{
    TraceRecorder, build_memory_map_rows, format_ascii, format_hex, format_hex_words,
};

/// Strictly read-only inspection & auto-decoding of any card touched on a PC/SC reader.
/// Never sends VERIFY, WRITE, UPDATE, or DECREMENT commands.
pub fn inspect_card(
    reader: String,
    atr_bytes: &[u8],
    card: Card,
    custom_profiles: &[CustomCardProfile],
) -> ScanResult {
    let mut tracer = TraceRecorder::new();
    let atr_info = parse_atr(atr_bytes);
    let family = match atr_info.kind {
        CardKind::TypeF => ProtocolFamily::TypeF,
        CardKind::Iso7816 => ProtocolFamily::Iso7816,
        CardKind::TypeAMemory => ProtocolFamily::TypeAMemory,
        CardKind::Type5 => ProtocolFamily::Iso15693,
        _ => ProtocolFamily::Unknown,
    };

    let atr_summary = AtrSummary {
        raw_hex: format_hex(atr_bytes),
        family,
        card_kind: format!("{:?}", atr_info.kind),
        storage_type: atr_info.storage_card.map(|s| format!("{s:?}")),
    };

    tracer.info(
        "PC/SC",
        "ATR Classified",
        format!("{} ({})", atr_summary.card_kind, atr_summary.raw_hex),
    );

    let mut transport_strategy = None;
    let mut raw_dump = Vec::new();

    let profile = match card {
        Card::TypeF(mut fcard) => inspect_type_f(
            &mut fcard,
            custom_profiles,
            &mut tracer,
            &mut transport_strategy,
            &mut raw_dump,
        ),
        Card::Iso7816(mut iso) => {
            transport_strategy = Some("PC/SC T=CL (ISO/IEC 7816-4)".to_string());
            inspect_iso7816(&mut iso, &mut tracer, &mut raw_dump)
        }
        Card::Type5(mut tag) => {
            transport_strategy = Some("PC/SC Part 3 Pseudo-APDU (ISO 15693 / Type 5)".to_string());
            inspect_type5(&mut tag, &mut tracer, &mut raw_dump)
        }
        Card::TypeAMemory(mut tag) => {
            transport_strategy = Some("PC/SC Part 3 Pseudo-APDU (FF B0 / FF D6)".to_string());
            let is_topaz = matches!(atr_info.storage_card, Some(StorageCardType::TopazJewel));
            inspect_type_a(&mut tag, is_topaz, &mut tracer, &mut raw_dump)
        }
        _ => CardProfile::Generic(GenericCard {
            protocol: family,
            title: "Unsupported Contactless Card".into(),
            matched_profile: None,
            uid_or_idm_hex: "-".into(),
            system_codes: Vec::new(),
            extracted_fields: Vec::new(),
        }),
    };

    let total_duration_ms = tracer.elapsed_ms();

    ScanResult {
        reader_name: reader,
        is_demo: false,
        atr: atr_summary,
        transport_strategy,
        total_duration_ms,
        profile,
        trace: tracer.into_entries(),
        raw_dump,
    }
}

fn inspect_type_f(
    fcard: &mut PcscTypeFCard,
    custom_profiles: &[CustomCardProfile],
    tracer: &mut TraceRecorder,
    transport_strategy: &mut Option<String>,
    raw_dump: &mut Vec<RawDumpSection>,
) -> CardProfile {
    let t0 = Instant::now();
    let mut session = match fcard.begin_session() {
        Ok(s) => s,
        Err(e) => {
            tracer.err(
                "Type F",
                "begin_session() failed",
                e.to_string(),
                Some(t0.elapsed().as_micros() as u64),
            );
            return CardProfile::Generic(GenericCard {
                protocol: ProtocolFamily::TypeF,
                title: "Type F Card (Session Error)".into(),
                matched_profile: None,
                uid_or_idm_hex: "-".into(),
                system_codes: Vec::new(),
                extracted_fields: Vec::new(),
            });
        }
    };

    let strat = format!("{:?}", session.active_strategy());
    *transport_strategy = Some(strat.clone());
    tracer.info("Type F", "Session Opened", format!("Strategy: {strat}"));

    tracer.tx(
        "Type F",
        "Poll (0xFFFF)",
        &[0x06, 0x00, 0xFF, 0xFF, 0x01, 0x00],
        Some("Wildcard polling with SystemCode request".into()),
    );
    let t_poll = Instant::now();
    let initial_poll = match session.poll(
        SystemCode::WILDCARD,
        RequestCode::SystemCode,
        TimeSlot::Slots1,
    ) {
        Ok(p) => {
            tracer.rx(
                "Type F",
                "Poll Response",
                p.picc_id.as_bytes(),
                Some(format!("IDm: {}", p.picc_id)),
                t_poll.elapsed().as_micros() as u64,
            );
            p
        }
        Err(e) => {
            tracer.err(
                "Type F",
                "Poll failed",
                e.to_string(),
                Some(t_poll.elapsed().as_micros() as u64),
            );
            return CardProfile::Generic(GenericCard {
                protocol: ProtocolFamily::TypeF,
                title: "Type F Card (Poll Failed)".into(),
                matched_profile: None,
                uid_or_idm_hex: "-".into(),
                system_codes: Vec::new(),
                extracted_fields: Vec::new(),
            });
        }
    };

    let idm_hex = format_hex(initial_poll.picc_id.as_bytes());
    let default_sc = match initial_poll.request_data {
        Some(RequestData::SystemCode(sc)) => Some(sc),
        _ => None,
    };

    let system_codes: Vec<SystemCode> = match session.request_system_codes() {
        Ok(codes) if !codes.is_empty() => {
            tracer.info(
                "Type F",
                "Request System Code (0x0C)",
                codes
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", "),
            );
            codes
        }
        _ => default_sc.into_iter().collect(),
    };
    let sc_u16s: Vec<u16> = system_codes.iter().map(|s| s.raw()).collect();

    // 1. Japanese Transit IC (0x0003 Cybernetics / 0x865E SAPICA)
    for &target_sc in &[jp_transit::SYSTEM_CYBERNETICS, jp_transit::SYSTEM_SAPICA] {
        if sc_u16s.contains(&target_sc)
            && session
                .poll(
                    SystemCode::new(target_sc),
                    RequestCode::None,
                    TimeSlot::Slots1,
                )
                .is_ok()
        {
            let indices: Vec<u16> = (0..20).collect();
            let t_rd = Instant::now();
            if let Ok(blocks) = session.read_blocks(jp_transit::SERVICE_HISTORY, &indices) {
                tracer.rx(
                    "Type F",
                    format!("read_blocks(0x090F, {} blocks)", blocks.len()),
                    blocks.first().map(|b| b.as_slice()).unwrap_or(&[]),
                    Some(format!("System 0x{target_sc:04X}")),
                    t_rd.elapsed().as_micros() as u64,
                );
                raw_dump.push(RawDumpSection {
                    title: format!("System 0x{target_sc:04X} · Service 0x090F"),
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
                                system_code: target_sc,
                                service_code: jp_transit::SERVICE_HISTORY,
                                block: i as u16,
                            }),
                        })
                        .collect(),
                });
                append_type_f_skipped_services(
                    &mut session,
                    target_sc,
                    &[jp_transit::SERVICE_HISTORY],
                    &sc_u16s,
                    raw_dump,
                );
                if let Some(card) =
                    jp_transit::decode_jp_transit(target_sc, idm_hex.clone(), &blocks)
                {
                    return CardProfile::JpTransit(card);
                }
            }
        }
    }

    // 2. Hong Kong Octopus (0x8008)
    if sc_u16s.contains(&hk_octopus::SYSTEM_OCTOPUS)
        && session
            .poll(
                SystemCode::new(hk_octopus::SYSTEM_OCTOPUS),
                RequestCode::None,
                TimeSlot::Slots1,
            )
            .is_ok()
    {
        let t_rd = Instant::now();
        if let Ok(blocks) = session.read_blocks(hk_octopus::SERVICE_OCTOPUS_BALANCE, &[0])
            && let Some(b0) = blocks.first()
        {
            tracer.rx(
                "Type F",
                "Read Octopus Balance (0x0117)",
                b0,
                None,
                t_rd.elapsed().as_micros() as u64,
            );
            raw_dump.push(RawDumpSection {
                title: "System 0x8008 · Service 0x0117".into(),
                subtitle: Some("Purse R/O · Octopus Balance (16 B / block)".into()),
                rows: vec![RawDumpRow {
                    address: "BLK 00".into(),
                    access_label: "Purse R/O".into(),
                    status: RawAccessKind::ReadPlain,
                    hex_data: Some(format_hex_words(b0)),
                    detail: RawRowDetail::Text(format_ascii(b0)),
                    read_target: Some(RawReadTarget::TypeFBlock {
                        system_code: hk_octopus::SYSTEM_OCTOPUS,
                        service_code: hk_octopus::SERVICE_OCTOPUS_BALANCE,
                        block: 0,
                    }),
                }],
            });
            append_type_f_skipped_services(
                &mut session,
                hk_octopus::SYSTEM_OCTOPUS,
                &[hk_octopus::SERVICE_OCTOPUS_BALANCE],
                &sc_u16s,
                raw_dump,
            );
            return CardProfile::HkOctopus(hk_octopus::decode_octopus(idm_hex, b0));
        }
    }

    // 3. Japanese E-Money on Common Area (0xFE00: Edy / nanaco / WAON)
    if sc_u16s.contains(&jp_emoney::SYSTEM_COMMON_FE00)
        && session
            .poll(
                SystemCode::new(jp_emoney::SYSTEM_COMMON_FE00),
                RequestCode::None,
                TimeSlot::Slots1,
            )
            .is_ok()
    {
        // Try Rakuten Edy
        let t_rd = Instant::now();
        if let Ok(bal) = session.read_blocks(jp_emoney::EDY_SERVICE_BALANCE, &[0])
            && let Some(b0) = bal.first()
        {
            tracer.rx(
                "Type F",
                "Read Edy Balance (0x1317)",
                b0,
                Some("System 0xFE00".into()),
                t_rd.elapsed().as_micros() as u64,
            );
            let attr = session
                .read_blocks(jp_emoney::EDY_SERVICE_ATTR, &[0])
                .ok()
                .and_then(|v| v.into_iter().next());
            let t_hist = Instant::now();
            let hist = session
                .read_blocks(jp_emoney::EDY_SERVICE_HISTORY, &[0, 1, 2, 3, 4, 5])
                .unwrap_or_default();
            if let Some(first_h) = hist.first() {
                tracer.rx(
                    "Type F",
                    format!("Read Edy History (0x170F, {} blocks)", hist.len()),
                    first_h,
                    None,
                    t_hist.elapsed().as_micros() as u64,
                );
            }
            push_emoney_raw_sections(
                "Rakuten Edy",
                jp_emoney::EDY_SERVICE_ATTR,
                attr.as_ref(),
                jp_emoney::EDY_SERVICE_BALANCE,
                b0,
                jp_emoney::EDY_SERVICE_HISTORY,
                &hist,
                raw_dump,
            );
            append_type_f_skipped_services(
                &mut session,
                jp_emoney::SYSTEM_COMMON_FE00,
                &[
                    jp_emoney::EDY_SERVICE_ATTR,
                    jp_emoney::EDY_SERVICE_BALANCE,
                    jp_emoney::EDY_SERVICE_HISTORY,
                ],
                &sc_u16s,
                raw_dump,
            );
            return CardProfile::JpEMoney(jp_emoney::decode_edy(idm_hex, attr.as_ref(), b0, &hist));
        }

        // Try nanaco
        let t_rd = Instant::now();
        if let Ok(bal) = session.read_blocks(jp_emoney::NANACO_SERVICE_BALANCE, &[0])
            && let Some(b0) = bal.first()
        {
            tracer.rx(
                "Type F",
                "Read nanaco Balance (0x5597)",
                b0,
                Some("System 0xFE00".into()),
                t_rd.elapsed().as_micros() as u64,
            );
            let idb = session
                .read_blocks(jp_emoney::NANACO_SERVICE_ID, &[0])
                .ok()
                .and_then(|v| v.into_iter().next());
            let t_hist = Instant::now();
            let hist = session
                .read_blocks(jp_emoney::NANACO_SERVICE_HISTORY, &[0, 1, 2, 3, 4])
                .unwrap_or_default();
            if let Some(first_h) = hist.first() {
                tracer.rx(
                    "Type F",
                    format!("Read nanaco History (0x564F, {} blocks)", hist.len()),
                    first_h,
                    None,
                    t_hist.elapsed().as_micros() as u64,
                );
            }
            push_emoney_raw_sections(
                "nanaco",
                jp_emoney::NANACO_SERVICE_ID,
                idb.as_ref(),
                jp_emoney::NANACO_SERVICE_BALANCE,
                b0,
                jp_emoney::NANACO_SERVICE_HISTORY,
                &hist,
                raw_dump,
            );
            append_type_f_skipped_services(
                &mut session,
                jp_emoney::SYSTEM_COMMON_FE00,
                &[
                    jp_emoney::NANACO_SERVICE_ID,
                    jp_emoney::NANACO_SERVICE_BALANCE,
                    jp_emoney::NANACO_SERVICE_HISTORY,
                ],
                &sc_u16s,
                raw_dump,
            );
            return CardProfile::JpEMoney(jp_emoney::decode_nanaco(
                idm_hex,
                idb.as_ref(),
                b0,
                &hist,
            ));
        }

        // Try WAON
        let t_rd = Instant::now();
        if let Ok(bal) = session.read_blocks(jp_emoney::WAON_SERVICE_BALANCE, &[0])
            && let Some(b0) = bal.first()
        {
            tracer.rx(
                "Type F",
                "Read WAON Balance (0x6817)",
                b0,
                Some("System 0xFE00".into()),
                t_rd.elapsed().as_micros() as u64,
            );
            let idb = session
                .read_blocks(jp_emoney::WAON_SERVICE_ID, &[0])
                .ok()
                .and_then(|v| v.into_iter().next());
            let t_hist = Instant::now();
            let hist = session
                .read_blocks(jp_emoney::WAON_SERVICE_HISTORY, &[0, 1, 2])
                .unwrap_or_default();
            if let Some(first_h) = hist.first() {
                tracer.rx(
                    "Type F",
                    format!("Read WAON History (0x680B, {} blocks)", hist.len()),
                    first_h,
                    None,
                    t_hist.elapsed().as_micros() as u64,
                );
            }
            push_emoney_raw_sections(
                "WAON",
                jp_emoney::WAON_SERVICE_ID,
                idb.as_ref(),
                jp_emoney::WAON_SERVICE_BALANCE,
                b0,
                jp_emoney::WAON_SERVICE_HISTORY,
                &hist,
                raw_dump,
            );
            append_type_f_skipped_services(
                &mut session,
                jp_emoney::SYSTEM_COMMON_FE00,
                &[
                    jp_emoney::WAON_SERVICE_ID,
                    jp_emoney::WAON_SERVICE_BALANCE,
                    jp_emoney::WAON_SERVICE_HISTORY,
                ],
                &sc_u16s,
                raw_dump,
            );
            return CardProfile::JpEMoney(jp_emoney::decode_waon(idm_hex, idb.as_ref(), b0, &hist));
        }
    }

    // 4. NFC Forum Type 3 NDEF Tag (FeliCa Lite-S / 0x12FC)
    if sc_u16s.contains(&ndef::SYSTEM_NDEF_TYPE3)
        && session
            .poll(
                SystemCode::new(ndef::SYSTEM_NDEF_TYPE3),
                RequestCode::None,
                TimeSlot::Slots1,
            )
            .is_ok()
    {
        let t_aib = Instant::now();
        if let Ok(aib) = session.read_blocks(ndef::SERVICE_NDEF_TYPE3_READ, &[0])
            && let Some(b0) = aib.first()
        {
            tracer.rx(
                "Type F",
                "Read Type 3 AIB (0x000B, BLK 00)",
                b0,
                None,
                t_aib.elapsed().as_micros() as u64,
            );
            let nlen =
                ((usize::from(b0[11])) << 16) | ((usize::from(b0[12])) << 8) | usize::from(b0[13]);
            let block_count = nlen.div_ceil(16).min(16);
            if nlen > 0 && block_count > 0 {
                let idxs: Vec<u16> = (1..=(block_count as u16)).collect();
                let t_data = Instant::now();
                if let Ok(data_blocks) = session.read_blocks(ndef::SERVICE_NDEF_TYPE3_READ, &idxs) {
                    tracer.rx(
                        "Type F",
                        format!("Read Type 3 NDEF ({} blocks)", data_blocks.len()),
                        data_blocks.first().map(|b| b.as_slice()).unwrap_or(&[]),
                        Some(format!("{nlen} bytes")),
                        t_data.elapsed().as_micros() as u64,
                    );
                    let mut raw = Vec::with_capacity(nlen);
                    let mut dump_rows = vec![RawDumpRow {
                        address: "BLK 00".into(),
                        access_label: "AIB".into(),
                        status: RawAccessKind::ReadPlain,
                        hex_data: Some(format_hex_words(b0)),
                        detail: RawRowDetail::Text(format!("NDEF len={nlen} B")),
                        read_target: Some(RawReadTarget::TypeFBlock {
                            system_code: ndef::SYSTEM_NDEF_TYPE3,
                            service_code: ndef::SERVICE_NDEF_TYPE3_READ,
                            block: 0,
                        }),
                    }];
                    for (i, b) in data_blocks.iter().enumerate() {
                        raw.extend_from_slice(b);
                        dump_rows.push(RawDumpRow {
                            address: format!("BLK {:02}", i + 1),
                            access_label: "NDEF".into(),
                            status: RawAccessKind::ReadPlain,
                            hex_data: Some(format_hex_words(b)),
                            detail: RawRowDetail::Text(format_ascii(b)),
                            read_target: Some(RawReadTarget::TypeFBlock {
                                system_code: ndef::SYSTEM_NDEF_TYPE3,
                                service_code: ndef::SERVICE_NDEF_TYPE3_READ,
                                block: (i + 1) as u16,
                            }),
                        });
                    }
                    raw.truncate(nlen);
                    raw_dump.push(RawDumpSection {
                        title: "System 0x12FC · Type 3 NDEF (0x000B)".into(),
                        subtitle: Some("FeliCa Lite-S / Type 3 NDEF".into()),
                        rows: dump_rows,
                    });
                    append_type_f_skipped_services(
                        &mut session,
                        ndef::SYSTEM_NDEF_TYPE3,
                        &[ndef::SERVICE_NDEF_TYPE3_READ],
                        &sc_u16s,
                        raw_dump,
                    );
                    let records = ndef::parse_ndef_message(&raw);
                    return CardProfile::NdefTag(NdefTagCard {
                        protocol: ProtocolFamily::TypeF,
                        tag_type: "NFC Forum Type 3 (FeliCa Lite-S)".into(),
                        uid_or_idm_hex: idm_hex,
                        variant: Some("FeliCa Type 3".into()),
                        used_bytes: raw.len(),
                        capacity_bytes: Some(usize::from(u16::from_be_bytes([b0[3], b0[4]])) * 16),
                        writable: b0[10] == 0x01,
                        records,
                        raw_ndef_hex: format_hex(&raw),
                    });
                }
            }
        }
    }

    // 5. Generic / Student ID / Custom Profile fallback: enumerate unauthenticated services
    let mut collected_for_text: Vec<(String, Vec<u8>)> = Vec::new();
    let mut block_map: HashMap<(u16, u16), [u8; 16]> = HashMap::new();
    let mut matched_profile_name = None;

    for &sc in &system_codes {
        if session
            .poll(sc, RequestCode::None, TimeSlot::Slots1)
            .is_err()
        {
            raw_dump.push(RawDumpSection {
                title: format!("System {sc}"),
                subtitle: Some("Poll failed".into()),
                rows: vec![RawDumpRow {
                    address: format!("{sc}"),
                    access_label: "System".into(),
                    status: RawAccessKind::Skipped,
                    hex_data: None,
                    detail: RawRowDetail::Note(RawNote::SystemPollFailed),
                    read_target: None,
                }],
            });
            continue;
        }
        let entries = match session.list_services() {
            Ok(e) => e,
            Err(_) => {
                raw_dump.push(RawDumpSection {
                    title: format!("System {sc}"),
                    subtitle: Some("Service Enumeration (0x0A) Unavailable".into()),
                    rows: vec![RawDumpRow {
                        address: "0x0A".into(),
                        access_label: "SearchSvc".into(),
                        status: RawAccessKind::Skipped,
                        hex_data: None,
                        detail: RawRowDetail::Note(RawNote::SearchServiceUnsupported),
                        read_target: None,
                    }],
                });
                continue;
            }
        };
        let mut rows = Vec::new();
        for entry in entries {
            if let SearchServiceEntry::Service(svc) = entry {
                let svc_raw = svc.raw();
                let ac = svc.access_control();
                let ac_label = format_access_control(ac);
                if svc.validate_plain_read().is_ok() {
                    let status = if ac.map(|a| a.is_writable()).unwrap_or(false) {
                        RawAccessKind::ReadWrite
                    } else {
                        RawAccessKind::ReadPlain
                    };
                    let mut read_any = false;
                    for blk in 0..8u16 {
                        match session.read(svc, &[blk]) {
                            Ok(blks) if !blks.is_empty() => {
                                read_any = true;
                                let b = blks[0];
                                block_map.insert((svc_raw, blk), b);
                                let src = format!("Service 0x{svc_raw:04X} / Block {blk}");
                                rows.push(RawDumpRow {
                                    address: format!("0x{svc_raw:04X}:{blk:02}"),
                                    access_label: ac_label.into(),
                                    status,
                                    hex_data: Some(format_hex_words(&b)),
                                    detail: RawRowDetail::Text(format_ascii(&b)),
                                    read_target: Some(RawReadTarget::TypeFBlock {
                                        system_code: sc.raw(),
                                        service_code: svc_raw,
                                        block: blk,
                                    }),
                                });
                                collected_for_text.push((src, b.to_vec()));
                            }
                            _ => break,
                        }
                    }
                    if !read_any {
                        rows.push(RawDumpRow {
                            address: format!("0x{svc_raw:04X}"),
                            access_label: ac_label.into(),
                            status: RawAccessKind::Skipped,
                            hex_data: None,
                            detail: RawRowDetail::Note(RawNote::PlainReadEmpty),
                            read_target: Some(RawReadTarget::TypeFPlainService {
                                system_code: sc.raw(),
                                service_code: svc_raw,
                            }),
                        });
                    }
                } else {
                    rows.push(RawDumpRow {
                        address: format!("0x{svc_raw:04X}"),
                        access_label: ac_label.into(),
                        status: RawAccessKind::AuthRequired,
                        hex_data: None,
                        detail: RawRowDetail::Note(RawNote::AuthRequiredReadOnly),
                        read_target: Some(RawReadTarget::TypeFAuthService {
                            system_code: sc.raw(),
                            service_code: svc_raw,
                        }),
                    });
                }
            }
        }
        if !rows.is_empty() {
            raw_dump.push(RawDumpSection {
                title: format!("System {sc} · Service Register Map"),
                subtitle: Some("Enumerated via Search Service Code (0x0A)".into()),
                rows,
            });
        }
    }

    let (mut extracted_fields, _) = generic_id::extract_readable_strings(&collected_for_text);

    // Check user-supplied custom profiles (`profiles/*.json`)
    for prof in custom_profiles {
        if let Some(target_sc) = prof.parsed_system_code()
            && sc_u16s.contains(&target_sc)
        {
            let custom_fields = prof.evaluate(&block_map);
            if !custom_fields.is_empty() {
                matched_profile_name = Some(prof.name.clone());
                extracted_fields = custom_fields;
                break;
            }
        }
    }

    let title = matched_profile_name
        .clone()
        .unwrap_or_else(|| "Generic FeliCa / ID Card".to_string());

    CardProfile::Generic(GenericCard {
        protocol: ProtocolFamily::TypeF,
        title,
        matched_profile: matched_profile_name,
        uid_or_idm_hex: idm_hex,
        system_codes: sc_u16s.iter().map(|s| format!("0x{s:04X}")).collect(),
        extracted_fields,
    })
}

#[allow(clippy::too_many_arguments)]
fn push_emoney_raw_sections(
    brand: &str,
    id_svc: u16,
    id_block: Option<&[u8; 16]>,
    bal_svc: u16,
    bal_block: &[u8; 16],
    hist_svc: u16,
    hist_blocks: &[[u8; 16]],
    raw_dump: &mut Vec<RawDumpSection>,
) {
    let mut rows = Vec::new();
    rows.push(RawDumpRow {
        address: format!("0x{bal_svc:04X}:00"),
        access_label: "Balance R/O".into(),
        status: RawAccessKind::ReadPlain,
        hex_data: Some(format_hex_words(bal_block)),
        detail: RawRowDetail::Text(format_ascii(bal_block)),
        read_target: Some(RawReadTarget::TypeFBlock {
            system_code: jp_emoney::SYSTEM_COMMON_FE00,
            service_code: bal_svc,
            block: 0,
        }),
    });
    if let Some(idb) = id_block {
        rows.push(RawDumpRow {
            address: format!("0x{id_svc:04X}:00"),
            access_label: "Attr/ID R/O".into(),
            status: RawAccessKind::ReadPlain,
            hex_data: Some(format_hex_words(idb)),
            detail: RawRowDetail::Text(format_ascii(idb)),
            read_target: Some(RawReadTarget::TypeFBlock {
                system_code: jp_emoney::SYSTEM_COMMON_FE00,
                service_code: id_svc,
                block: 0,
            }),
        });
    }
    for (i, hb) in hist_blocks.iter().enumerate() {
        rows.push(RawDumpRow {
            address: format!("0x{hist_svc:04X}:{i:02}"),
            access_label: "History R/O".into(),
            status: RawAccessKind::ReadPlain,
            hex_data: Some(format_hex_words(hb)),
            detail: RawRowDetail::Text(format_ascii(hb)),
            read_target: Some(RawReadTarget::TypeFBlock {
                system_code: jp_emoney::SYSTEM_COMMON_FE00,
                service_code: hist_svc,
                block: i as u16,
            }),
        });
    }
    raw_dump.push(RawDumpSection {
        title: format!("System 0xFE00 · {brand}"),
        subtitle: Some("Plaintext E-Money Services (16 B / block)".into()),
        rows,
    });
}

fn format_access_control(ac: Option<AccessControl>) -> &'static str {
    match ac {
        Some(AccessControl::RandomReadWrite { .. }) => "Random R/W",
        Some(AccessControl::RandomReadOnly { .. }) => "Random R/O",
        Some(AccessControl::CyclicReadWrite { .. }) => "Cyclic R/W",
        Some(AccessControl::CyclicReadOnly { .. }) => "Cyclic R/O",
        Some(AccessControl::PurseDirect { .. }) => "Purse Direct",
        Some(AccessControl::PurseCashbackDecrement { .. }) => "Purse Cashback/Dec",
        Some(AccessControl::PurseDecrement { .. }) => "Purse Dec",
        Some(AccessControl::PurseReadOnly { .. }) => "Purse R/O",
        None => "Unknown",
    }
}

/// Enumerates services in the currently polled Type F system via Search Service Code (0x0A)
/// and records any encrypted / auth-required services (and secondary systems) that were skipped.
fn append_type_f_skipped_services<T: nfctap::core::type_f::TypeFTransport>(
    session: &mut TypeFCard<T>,
    polled_sc: u16,
    read_services: &[u16],
    all_system_codes: &[u16],
    raw_dump: &mut Vec<RawDumpSection>,
) {
    let mut skipped_rows = Vec::new();
    match session.list_services() {
        Ok(entries) => {
            for entry in entries {
                if let SearchServiceEntry::Service(svc) = entry {
                    let raw = svc.raw();
                    if read_services.contains(&raw) {
                        continue;
                    }
                    let ac_label = format_access_control(svc.access_control());
                    if svc.validate_plain_read().is_err() {
                        skipped_rows.push(RawDumpRow {
                            address: format!("0x{raw:04X}"),
                            access_label: ac_label.into(),
                            status: RawAccessKind::AuthRequired,
                            hex_data: None,
                            detail: RawRowDetail::Note(RawNote::AuthRequiredReadOnly),
                            read_target: Some(RawReadTarget::TypeFAuthService {
                                system_code: polled_sc,
                                service_code: raw,
                            }),
                        });
                    } else {
                        skipped_rows.push(RawDumpRow {
                            address: format!("0x{raw:04X}"),
                            access_label: ac_label.into(),
                            status: RawAccessKind::Skipped,
                            hex_data: None,
                            detail: RawRowDetail::Note(RawNote::PlainServiceNotQueried),
                            read_target: Some(RawReadTarget::TypeFPlainService {
                                system_code: polled_sc,
                                service_code: raw,
                            }),
                        });
                    }
                }
            }
        }
        Err(_) => {
            skipped_rows.push(RawDumpRow {
                address: "0x0A".into(),
                access_label: "SearchSvc".into(),
                status: RawAccessKind::Skipped,
                hex_data: None,
                detail: RawRowDetail::Note(RawNote::SearchServiceUnsupported),
                read_target: None,
            });
        }
    }

    for &other_sc in all_system_codes {
        if other_sc != polled_sc {
            skipped_rows.push(RawDumpRow {
                address: format!("SYS {other_sc:04X}"),
                access_label: "System".into(),
                status: RawAccessKind::Skipped,
                hex_data: None,
                detail: RawRowDetail::Note(RawNote::SecondarySystemNotQueried),
                read_target: None,
            });
        }
    }

    if !skipped_rows.is_empty() {
        raw_dump.push(RawDumpSection {
            title: format!("System 0x{polled_sc:04X} · Protected / Skipped Services"),
            subtitle: Some("Enumerated via Search Service Code (0x0A)".into()),
            rows: skipped_rows,
        });
    }
}

fn inspect_iso7816(
    iso: &mut PcscIso7816Card,
    tracer: &mut TraceRecorder,
    raw_dump: &mut Vec<RawDumpSection>,
) -> CardProfile {
    let uid_hex = iso
        .transmit(&CommandApdu::new(0xFF, 0xCA, 0x00, 0x00).with_le(0))
        .ok()
        .filter(|v| !v.is_empty())
        .map(|v| format_hex(&v));

    // 1. Try EMV PPSE (`2PAY.SYS.DDF01`)
    tracer.tx(
        "ISO 7816",
        "SELECT PPSE (2PAY.SYS.DDF01)",
        emv::AID_PPSE,
        None,
    );
    let t_ppse = Instant::now();
    if let Ok(ppse_fci) = iso.select_aid_with_fci(emv::AID_PPSE) {
        tracer.rx(
            "ISO 7816",
            "PPSE FCI",
            &ppse_fci,
            Some("EMV Contactless card detected".into()),
            t_ppse.elapsed().as_micros() as u64,
        );
        raw_dump.push(RawDumpSection {
            title: "EMV PPSE FCI (2PAY.SYS.DDF01)".into(),
            subtitle: Some(format!("{} bytes · BER-TLV", ppse_fci.len())),
            rows: build_memory_map_rows(
                "FCI",
                RawAccessKind::ReadPlain,
                &ppse_fci,
                Some(RawReadTarget::Iso7816SelectAid {
                    label: "PPSE (2PAY.SYS.DDF01)".into(),
                    aid: emv::AID_PPSE.to_vec(),
                }),
            ),
        });

        let apps = emv::parse_ppse_applications(&ppse_fci);
        if let Some(first_app) = apps.first() {
            let aid_bytes: Vec<u8> = first_app
                .aid_hex
                .split_whitespace()
                .filter_map(|s| u8::from_str_radix(s, 16).ok())
                .collect();
            let mut blobs = vec![ppse_fci];
            let mut emv_notes = Vec::new();

            tracer.tx(
                "ISO 7816",
                format!("SELECT AID ({})", first_app.aid_hex),
                &aid_bytes,
                None,
            );
            let t_app = Instant::now();
            if let Ok(app_fci) = iso.select_aid_with_fci(&aid_bytes) {
                tracer.rx(
                    "ISO 7816",
                    "Application FCI",
                    &app_fci,
                    Some(first_app.label.clone()),
                    t_app.elapsed().as_micros() as u64,
                );
                raw_dump.push(RawDumpSection {
                    title: format!("EMV Application FCI ({})", first_app.aid_hex),
                    subtitle: Some(format!("{} bytes · BER-TLV", app_fci.len())),
                    rows: build_memory_map_rows(
                        "App FCI",
                        RawAccessKind::ReadPlain,
                        &app_fci,
                        Some(RawReadTarget::Iso7816SelectAid {
                            label: first_app.label.clone(),
                            aid: aid_bytes.clone(),
                        }),
                    ),
                });
                let gpo_data = emv::build_gpo_command_data(&app_fci);
                blobs.push(app_fci);

                let gpo_cmd = CommandApdu::new(0x80, 0xA8, 0x00, 0x00)
                    .with_data(&gpo_data)
                    .with_le(0);
                let t_gpo = Instant::now();
                match iso.transmit(&gpo_cmd) {
                    Ok(gpo_resp) => {
                        let afl = emv::extract_afl_entries(&gpo_resp);
                        tracer.rx(
                            "ISO 7816",
                            "GET PROCESSING OPTIONS",
                            &gpo_resp,
                            Some(format!("{} AFL entries", afl.len())),
                            t_gpo.elapsed().as_micros() as u64,
                        );
                        blobs.push(gpo_resp);
                        for (sfi, first_rec, last_rec) in afl.into_iter().take(4) {
                            for rec in first_rec..=last_rec.min(first_rec + 3) {
                                let p2 = (sfi << 3) | 0x04;
                                let read_rec = CommandApdu::new(0x00, 0xB2, rec, p2).with_le(0);
                                match iso.transmit(&read_rec) {
                                    Ok(r) => {
                                        emv_notes.push(RawDumpRow {
                                            address: format!("SFI {sfi:02X} #{rec}"),
                                            access_label: format!("{} B", r.len()),
                                            status: RawAccessKind::Redacted,
                                            hex_data: None,
                                            detail: RawRowDetail::Note(RawNote::EmvRecordRedacted),
                                            read_target: Some(RawReadTarget::Iso7816Record {
                                                aid: aid_bytes.clone(),
                                                sfi,
                                                record_no: rec,
                                            }),
                                        });
                                        blobs.push(r);
                                    }
                                    Err(_) => {
                                        emv_notes.push(RawDumpRow {
                                            address: format!("SFI {sfi:02X} #{rec}"),
                                            access_label: "Record".into(),
                                            status: RawAccessKind::AuthRequired,
                                            hex_data: None,
                                            detail: RawRowDetail::Note(RawNote::EmvAccessDenied),
                                            read_target: Some(RawReadTarget::Iso7816Record {
                                                aid: aid_bytes.clone(),
                                                sfi,
                                                record_no: rec,
                                            }),
                                        });
                                    }
                                }
                            }
                        }
                    }
                    Err(_) => {
                        emv_notes.push(RawDumpRow {
                            address: "GPO/AFL".into(),
                            access_label: "80 A8".into(),
                            status: RawAccessKind::Skipped,
                            hex_data: None,
                            detail: RawRowDetail::Note(RawNote::EmvGpoDeclined),
                            read_target: None,
                        });
                    }
                }
            } else {
                emv_notes.push(RawDumpRow {
                    address: "AID".into(),
                    access_label: "00 A4".into(),
                    status: RawAccessKind::AuthRequired,
                    hex_data: None,
                    detail: RawRowDetail::Note(RawNote::EmvSelectFailed(first_app.aid_hex.clone())),
                    read_target: None,
                });
            }

            emv_notes.push(RawDumpRow {
                address: "PIN / AC".into(),
                access_label: "Private".into(),
                status: RawAccessKind::AuthRequired,
                hex_data: None,
                detail: RawRowDetail::Note(RawNote::EmvPinNeverSent),
                read_target: None,
            });
            raw_dump.push(RawDumpSection {
                title: "EMV Protected / Redacted Areas".into(),
                subtitle: Some("Privacy & Read-Only Guard".into()),
                rows: emv_notes,
            });

            return CardProfile::EmvPayment(emv::build_emv_card(&aid_bytes, apps, &blobs));
        }
    }

    // 2. Try NFC Forum Type 4 NDEF Tag (`D2 76 00 00 85 01 01`)
    let t_t4 = Instant::now();
    if iso.select_aid_with_fci(ndef::AID_NDEF_TYPE4).is_ok() {
        let select_cc = CommandApdu::new(0x00, 0xA4, 0x00, 0x0C).with_data(&[0xE1, 0x03]);
        if iso.transmit(&select_cc).is_ok()
            && let Ok(cc) = iso.read_binary(0, 15)
        {
            tracer.rx(
                "ISO 7816",
                "Read Type 4 CC (EF E103)",
                &cc,
                None,
                t_t4.elapsed().as_micros() as u64,
            );
            let fid = ndef::parse_type4_ndef_fid_from_cc(&cc).unwrap_or(0xE104);
            let fid_bytes = fid.to_be_bytes();
            let select_ndef = CommandApdu::new(0x00, 0xA4, 0x00, 0x0C).with_data(&fid_bytes);
            if iso.transmit(&select_ndef).is_ok()
                && let Ok(hdr) = iso.read_binary(0, 2)
                && hdr.len() == 2
            {
                let nlen = usize::from(u16::from_be_bytes([hdr[0], hdr[1]])).min(512);
                let t_bin = Instant::now();
                if let Ok(data) = iso.read_binary(2, nlen) {
                    tracer.rx(
                        "ISO 7816",
                        format!("Read Type 4 NDEF (EF 0x{fid:04X})"),
                        &data,
                        Some(format!("{} bytes", data.len())),
                        t_bin.elapsed().as_micros() as u64,
                    );
                    let mut rows = vec![RawDumpRow {
                        address: "EF E103".into(),
                        access_label: "CC".into(),
                        status: RawAccessKind::ReadPlain,
                        hex_data: Some(format_hex_words(&cc)),
                        detail: RawRowDetail::Text(format_ascii(&cc)),
                        read_target: Some(RawReadTarget::Iso7816Binary {
                            aid: ndef::AID_NDEF_TYPE4.to_vec(),
                            fid: 0xE103,
                            offset: 0,
                            length: 15,
                        }),
                    }];
                    rows.extend(build_memory_map_rows(
                        "NDEF",
                        RawAccessKind::ReadPlain,
                        &data,
                        Some(RawReadTarget::Iso7816Binary {
                            aid: ndef::AID_NDEF_TYPE4.to_vec(),
                            fid,
                            offset: 2,
                            length: data.len(),
                        }),
                    ));
                    rows.push(RawDumpRow {
                        address: "OTHER EF".into(),
                        access_label: "Protected".into(),
                        status: RawAccessKind::Skipped,
                        hex_data: None,
                        detail: RawRowDetail::Note(RawNote::OtherFilesSkippedReadOnly),
                        read_target: None,
                    });
                    raw_dump.push(RawDumpSection {
                        title: format!("Type 4 NDEF · EF 0x{fid:04X}"),
                        subtitle: Some(format!("{} bytes payload", data.len())),
                        rows,
                    });
                    let records = ndef::parse_ndef_message(&data);
                    return CardProfile::NdefTag(NdefTagCard {
                        protocol: ProtocolFamily::Iso7816,
                        tag_type: "NFC Forum Type 4 (ISO 7816-4)".into(),
                        uid_or_idm_hex: uid_hex.unwrap_or_else(|| "-".into()),
                        variant: Some("ISO 7816 Type 4".into()),
                        used_bytes: data.len(),
                        capacity_bytes: None,
                        writable: false,
                        records,
                        raw_ndef_hex: format_hex(&data),
                    });
                }
            }
        }
    }

    // 3. Try European / International Calypso Transit Cards
    for &(label, aid) in calypso::CALYPSO_AIDS {
        let t_cal = Instant::now();
        if let Ok(fci) = iso.select_aid_with_fci(aid) {
            tracer.rx(
                "ISO 7816",
                format!("SELECT Calypso ({label})"),
                &fci,
                None,
                t_cal.elapsed().as_micros() as u64,
            );
            let mut records = Vec::new();
            let mut dump_rows = Vec::new();
            let mut skipped_rows = Vec::new();
            for &(section, sfi, max_rec) in calypso::CALYPSO_SFIS {
                let mut any_in_sfi = false;
                for rec_no in 1..=max_rec {
                    let p2 = (sfi << 3) | 0x04;
                    let cmd = CommandApdu::new(0x00, 0xB2, rec_no, p2).with_le(0);
                    let t_rec = Instant::now();
                    if let Ok(bytes) = iso.transmit(&cmd)
                        && !bytes.is_empty()
                    {
                        any_in_sfi = true;
                        tracer.rx(
                            "ISO 7816",
                            format!("READ RECORD SFI 0x{sfi:02X} #{rec_no}"),
                            &bytes,
                            Some(section.into()),
                            t_rec.elapsed().as_micros() as u64,
                        );
                        dump_rows.push(RawDumpRow {
                            address: format!("SFI {sfi:02X} #{rec_no}"),
                            access_label: "EN 1545".into(),
                            status: RawAccessKind::ReadPlain,
                            hex_data: Some(format_hex_words(&bytes)),
                            detail: RawRowDetail::Text(section.into()),
                            read_target: Some(RawReadTarget::Iso7816Record {
                                aid: aid.to_vec(),
                                sfi,
                                record_no: rec_no,
                            }),
                        });
                        records.push(calypso::summarize_calypso_record(section, rec_no, &bytes));
                    }
                }
                if !any_in_sfi {
                    skipped_rows.push(RawDumpRow {
                        address: format!("SFI {sfi:02X}"),
                        access_label: "EN 1545".into(),
                        status: RawAccessKind::AuthRequired,
                        hex_data: None,
                        detail: RawRowDetail::Note(RawNote::CalypsoRecordUnavailable(
                            section.into(),
                        )),
                        read_target: Some(RawReadTarget::Iso7816Record {
                            aid: aid.to_vec(),
                            sfi,
                            record_no: 1,
                        }),
                    });
                }
            }
            if !dump_rows.is_empty() {
                raw_dump.push(RawDumpSection {
                    title: format!("Calypso Public Records ({label})"),
                    subtitle: Some("ISO/IEC 7816-4 READ RECORD".into()),
                    rows: dump_rows,
                });
            }
            skipped_rows.push(RawDumpRow {
                address: "SAM".into(),
                access_label: "Secure".into(),
                status: RawAccessKind::AuthRequired,
                hex_data: None,
                detail: RawRowDetail::Note(RawNote::CalypsoSamAuthSkipped),
                read_target: None,
            });
            raw_dump.push(RawDumpSection {
                title: "Calypso Protected / Skipped Files".into(),
                subtitle: Some("Read-Only Inspection".into()),
                rows: skipped_rows,
            });
            return CardProfile::CalypsoTransit(calypso::build_calypso_card(
                label.to_string(),
                aid,
                uid_hex,
                records,
            ));
        }
    }

    // 4. Try Korea T-money / Cashbee (ISO 7816-4, KS X 6924)
    for &(label, aid) in asia_transit::KOREA_TRANSIT_AIDS {
        let t_kr = Instant::now();
        if iso.select_aid_with_fci(aid).is_ok() {
            let bal_cmd = CommandApdu::new(0x90, 0x4C, 0x00, 0x00).with_le(4);
            if let Ok(bal) = iso.transmit(&bal_cmd)
                && let Some(card) =
                    asia_transit::decode_korea_transit(label, aid, uid_hex.clone(), &bal)
            {
                tracer.rx(
                    "ISO 7816",
                    format!("GET BALANCE ({label})"),
                    &bal,
                    Some(card.balance_display.clone()),
                    t_kr.elapsed().as_micros() as u64,
                );
                raw_dump.push(RawDumpSection {
                    title: format!("{label} · Balance Response (90 4C)"),
                    subtitle: Some("ISO/IEC 7816-4 KS X 6924".into()),
                    rows: build_memory_map_rows(
                        "Balance",
                        RawAccessKind::ReadPlain,
                        &bal,
                        Some(RawReadTarget::Iso7816SelectAid {
                            label: label.into(),
                            aid: aid.to_vec(),
                        }),
                    ),
                });
                return CardProfile::GlobalTransit(card);
            }
        }
    }

    // 5. Try Singapore EZ-Link (CEPAS 2.0)
    let t_sg = Instant::now();
    if iso
        .select_aid_with_fci(asia_transit::AID_EZLINK_CEPAS)
        .is_ok()
    {
        let purse_cmd = CommandApdu::new(0x90, 0x32, 0x03, 0x00).with_le(0);
        if let Ok(purse) = iso.transmit(&purse_cmd)
            && let Some(card) = asia_transit::decode_ezlink_cepas(
                asia_transit::AID_EZLINK_CEPAS,
                uid_hex.clone(),
                &purse,
            )
        {
            tracer.rx(
                "ISO 7816",
                "GET PURSE (EZ-Link CEPAS)",
                &purse,
                Some(card.balance_display.clone()),
                t_sg.elapsed().as_micros() as u64,
            );
            raw_dump.push(RawDumpSection {
                title: "EZ-Link CEPAS 2.0 · Purse Data (90 32)".into(),
                subtitle: Some(format!("{} bytes", purse.len())),
                rows: build_memory_map_rows(
                    "Purse",
                    RawAccessKind::ReadPlain,
                    &purse,
                    Some(RawReadTarget::Iso7816SelectAid {
                        label: "EZ-Link CEPAS".into(),
                        aid: asia_transit::AID_EZLINK_CEPAS.to_vec(),
                    }),
                ),
            });
            return CardProfile::GlobalTransit(card);
        }
    }

    // 6. Try China T-Union (交通联合) / PBOC Transit
    for &(label, aid) in asia_transit::CHINA_TRANSIT_AIDS {
        let t_cn = Instant::now();
        if iso.select_aid_with_fci(aid).is_ok() {
            let bal_cmd = CommandApdu::new(0x80, 0x5C, 0x00, 0x02).with_le(4);
            if let Ok(bal) = iso.transmit(&bal_cmd) {
                let info = iso
                    .transmit(&CommandApdu::new(0x00, 0xB0, 0x95, 0x00).with_le(0))
                    .ok();
                if let Some(card) = asia_transit::decode_china_transit(
                    label,
                    aid,
                    uid_hex.clone(),
                    &bal,
                    info.as_deref(),
                ) {
                    tracer.rx(
                        "ISO 7816",
                        format!("PBOC GET BALANCE ({label})"),
                        &bal,
                        Some(card.balance_display.clone()),
                        t_cn.elapsed().as_micros() as u64,
                    );
                    raw_dump.push(RawDumpSection {
                        title: format!("{label} · Balance Response (80 5C)"),
                        subtitle: Some("ISO/IEC 7816-4 PBOC / T-Union".into()),
                        rows: build_memory_map_rows(
                            "Balance",
                            RawAccessKind::ReadPlain,
                            &bal,
                            Some(RawReadTarget::Iso7816SelectAid {
                                label: label.into(),
                                aid: aid.to_vec(),
                            }),
                        ),
                    });
                    return CardProfile::GlobalTransit(card);
                }
            }
        }
    }

    // 7. Try MIFARE DESFire native-wrapped commands (`90 60` GetVersion / `90 6A` GetApplicationIDs)
    if let Some(profile) = inspect_desfire_via_iso7816(
        iso,
        uid_hex.clone().unwrap_or_else(|| "-".into()),
        tracer,
        raw_dump,
    ) {
        return profile;
    }

    raw_dump.push(RawDumpSection {
        title: "ISO/IEC 7816-4 Probe Map".into(),
        subtitle: Some("Public AID Discovery".into()),
        rows: vec![
            RawDumpRow {
                address: "PUBLIC".into(),
                access_label: "AID".into(),
                status: RawAccessKind::Skipped,
                hex_data: None,
                detail: RawRowDetail::Note(RawNote::IsoPublicAidNotMatched),
                read_target: None,
            },
            RawDumpRow {
                address: "PRIVATE".into(),
                access_label: "PIN/Auth".into(),
                status: RawAccessKind::AuthRequired,
                hex_data: None,
                detail: RawRowDetail::Note(RawNote::IsoPrivateAppSkipped),
                read_target: None,
            },
        ],
    });

    CardProfile::Generic(GenericCard {
        protocol: ProtocolFamily::Iso7816,
        title: "ISO/IEC 7816-4 Smart Card".into(),
        matched_profile: None,
        uid_or_idm_hex: uid_hex.unwrap_or_else(|| "-".into()),
        system_codes: Vec::new(),
        extracted_fields: Vec::new(),
    })
}

/// Inspects an ISO/IEC 15693 (NFC Forum Type 5) tag via `nfctap::PcscType5Card`.
fn inspect_type5(
    tag: &mut PcscType5Card,
    tracer: &mut TraceRecorder,
    raw_dump: &mut Vec<RawDumpSection>,
) -> CardProfile {
    let t_uid = Instant::now();
    let uid_hex = tag
        .uid()
        .map(|u| {
            let h = format_hex(&u);
            tracer.rx(
                "Type 5",
                "uid()",
                &u,
                Some(format!("UID: {h}")),
                t_uid.elapsed().as_micros() as u64,
            );
            h
        })
        .unwrap_or_else(|_| "-".into());

    let cc = tag.read_cc().ok();
    if let Some(ref c) = cc {
        tracer.info(
            "Type 5",
            "read_cc()",
            format!(
                "{} B user memory (cc_len={}, writable={}, magic=0x{:02X})",
                c.user_memory_bytes,
                c.cc_len,
                c.is_writable(),
                c.magic
            ),
        );
    }

    let t_ndef = Instant::now();
    if let Ok(raw_ndef) = tag.read_ndef() {
        tracer.rx(
            "Type 5",
            "read_ndef()",
            &raw_ndef,
            Some(format!(
                "{} bytes (order={:?})",
                raw_ndef.len(),
                tag.active_block_order()
            )),
            t_ndef.elapsed().as_micros() as u64,
        );
        // Also populate block-level Raw register map for click-to-code inspection
        let total_blocks = cc
            .map(|c| (c.cc_len + raw_ndef.len() + 3).div_ceil(4).min(32) as u16)
            .unwrap_or(16);
        let mut rows = Vec::new();
        for blk in 0..total_blocks {
            if let Ok(data) = tag.read_block(blk, 4) {
                rows.push(RawDumpRow {
                    address: format!("BLK {blk:02X}"),
                    access_label: if blk == 0 {
                        "Type 5 CC".into()
                    } else {
                        "NDEF".into()
                    },
                    status: if blk > 0 && cc.map(|c| c.is_writable()).unwrap_or(false) {
                        RawAccessKind::ReadWrite
                    } else {
                        RawAccessKind::ReadPlain
                    },
                    hex_data: Some(format_hex_words(&data)),
                    detail: RawRowDetail::Text(format_ascii(&data)),
                    read_target: Some(RawReadTarget::Iso15693Block { block: blk }),
                });
            } else {
                break;
            }
        }
        raw_dump.push(RawDumpSection {
            title: "ISO/IEC 15693 · Type 5 NDEF Memory Map".into(),
            subtitle: Some(format!("4 B/block · {} bytes NDEF", raw_ndef.len())),
            rows,
        });
        let records = ndef::parse_ndef_message(&raw_ndef);
        return CardProfile::NdefTag(NdefTagCard {
            protocol: ProtocolFamily::Iso15693,
            tag_type: "NFC Forum Type 5 (ISO 15693)".into(),
            uid_or_idm_hex: uid_hex,
            variant: Some("ISO 15693 / Type 5".into()),
            used_bytes: raw_ndef.len(),
            capacity_bytes: cc.map(|c| c.user_memory_bytes),
            writable: cc.map(|c| c.is_writable()).unwrap_or(false),
            records,
            raw_ndef_hex: format_hex(&raw_ndef),
        });
    }

    // Fallback: dump first 32 readable blocks
    let mut rows = Vec::new();
    let mut text_blocks = Vec::new();
    for blk in 0..32u16 {
        match tag.read_block(blk, 4) {
            Ok(data) if !data.is_empty() => {
                rows.push(RawDumpRow {
                    address: format!("BLK {blk:02X}"),
                    access_label: "4 B".into(),
                    status: RawAccessKind::ReadPlain,
                    hex_data: Some(format_hex_words(&data)),
                    detail: RawRowDetail::Text(format_ascii(&data)),
                    read_target: Some(RawReadTarget::Iso15693Block { block: blk }),
                });
                text_blocks.push((format!("Block 0x{blk:02X}"), data));
            }
            _ => break,
        }
    }
    raw_dump.push(RawDumpSection {
        title: "ISO/IEC 15693 Memory Block Map".into(),
        subtitle: Some("4 bytes / block".into()),
        rows,
    });
    let (fields, _) = generic_id::extract_readable_strings(&text_blocks);
    CardProfile::Generic(GenericCard {
        protocol: ProtocolFamily::Iso15693,
        title: "ISO/IEC 15693 Tag (Type 5)".into(),
        matched_profile: None,
        uid_or_idm_hex: uid_hex,
        system_codes: Vec::new(),
        extracted_fields: fields,
    })
}

fn inspect_desfire_via_iso7816(
    iso: &mut PcscIso7816Card,
    uid_hex: String,
    tracer: &mut TraceRecorder,
    raw_dump: &mut Vec<RawDumpSection>,
) -> Option<CardProfile> {
    let t0 = Instant::now();
    let ver = iso.transmit_desfire(0x60, &[]).ok()?;
    if ver.len() < 14 {
        return None;
    }
    let hw_part = &ver[..7];
    let sw_part = &ver[7..14];
    tracer.rx(
        "DESFire",
        "transmit_desfire(0x60) GetVersion",
        &ver,
        Some("MIFARE DESFire detected".into()),
        t0.elapsed().as_micros() as u64,
    );

    let t_apps = Instant::now();
    let app_bytes = iso.transmit_desfire(0x6A, &[]).unwrap_or_default();
    if !app_bytes.is_empty() {
        tracer.rx(
            "DESFire",
            format!("transmit_desfire(0x6A) ({} apps)", app_bytes.len() / 3),
            &app_bytes,
            None,
            t_apps.elapsed().as_micros() as u64,
        );
    }

    let card = desfire::build_desfire_card(uid_hex, Some(hw_part), Some(sw_part), &app_bytes);
    let mut rows = vec![RawDumpRow {
        address: "HW VER".into(),
        access_label: "90 60".into(),
        status: RawAccessKind::ReadPlain,
        hex_data: Some(format_hex_words(hw_part)),
        detail: RawRowDetail::Text(
            card.storage_desc
                .clone()
                .unwrap_or_else(|| "DESFire HW".into()),
        ),
        read_target: None,
    }];
    if !app_bytes.is_empty() {
        rows.extend(build_memory_map_rows(
            "App IDs",
            RawAccessKind::ReadPlain,
            &app_bytes,
            None,
        ));
    }
    raw_dump.push(RawDumpSection {
        title: "MIFARE DESFire Directory (90 60 / 90 6A)".into(),
        subtitle: Some(format!(
            "{} public application IDs",
            card.applications.len()
        )),
        rows,
    });
    Some(CardProfile::Desfire(card))
}

fn inspect_type_a(
    tag: &mut PcscTypeAMemoryCard,
    is_topaz: bool,
    tracer: &mut TraceRecorder,
    raw_dump: &mut Vec<RawDumpSection>,
) -> CardProfile {
    let t_uid = Instant::now();
    let uid_hex = tag
        .uid()
        .map(|u| {
            let h = format_hex(&u);
            tracer.rx(
                "Type A",
                "uid()",
                &u,
                Some(format!("UID: {h}")),
                t_uid.elapsed().as_micros() as u64,
            );
            h
        })
        .unwrap_or_else(|_| "-".into());

    let cc = tag.read_cc().ok();
    if let Some(ref c) = cc {
        tracer.info(
            "Type A",
            "read_cc()",
            format!(
                "{:?} ({} bytes user memory)",
                c.variant, c.user_memory_bytes
            ),
        );
    }

    let t_ndef = Instant::now();
    if let Ok(raw_ndef) = tag.read_ndef() {
        tracer.rx(
            "Type A",
            "read_ndef()",
            &raw_ndef,
            Some(format!("{} bytes", raw_ndef.len())),
            t_ndef.elapsed().as_micros() as u64,
        );
        let mut rows = build_memory_map_rows(
            "NDEF",
            RawAccessKind::ReadWrite,
            &raw_ndef,
            Some(RawReadTarget::TypeANdef),
        );
        rows.push(RawDumpRow {
            address: "CFG/PWD".into(),
            access_label: "Config".into(),
            status: RawAccessKind::AuthRequired,
            hex_data: None,
            detail: RawRowDetail::Note(RawNote::TypeAConfigSkipped),
            read_target: None,
        });
        raw_dump.push(RawDumpSection {
            title: "Type 2 NDEF Memory Map".into(),
            subtitle: Some(format!("{} bytes payload", raw_ndef.len())),
            rows,
        });
        let records = ndef::parse_ndef_message(&raw_ndef);
        return CardProfile::NdefTag(NdefTagCard {
            protocol: ProtocolFamily::TypeAMemory,
            tag_type: "NFC Forum Type 2 (NTAG / Ultralight)".into(),
            uid_or_idm_hex: uid_hex,
            variant: cc.as_ref().map(|c| format!("{:?}", c.variant)),
            used_bytes: raw_ndef.len(),
            capacity_bytes: cc.as_ref().map(|c| c.user_memory_bytes),
            writable: cc
                .as_ref()
                .map(|c| (c.raw[3] & 0x0F) == 0x00)
                .unwrap_or(true),
            records,
            raw_ndef_hex: format_hex(&raw_ndef),
        });
    }

    // Fallback: dump first 32 readable pages (also supports NFC Forum Type 1 Topaz / Jewel NDEF)
    let mut rows = Vec::new();
    let mut text_blocks = Vec::new();
    let mut full_mem = Vec::new();
    let mut stopped_at: Option<u16> = None;
    for page in 0..32u16 {
        match tag.read_blocks(page, 4) {
            Ok(data) if !data.is_empty() => {
                rows.push(RawDumpRow {
                    address: format!("PG {page:02X}"),
                    access_label: "4 B".into(),
                    status: RawAccessKind::ReadPlain,
                    hex_data: Some(format_hex_words(&data)),
                    detail: RawRowDetail::Text(format_ascii(&data)),
                    read_target: Some(RawReadTarget::TypeAPage { page }),
                });
                full_mem.extend_from_slice(&data);
                text_blocks.push((format!("Page 0x{page:02X}"), data));
            }
            _ => {
                stopped_at = Some(page);
                break;
            }
        }
    }

    // NFC Forum Type 1 (Topaz / Jewel): CC (`E1 ...`) typically starts at byte offset 8 (block 1)
    if is_topaz && full_mem.len() >= 14 && full_mem[8] == 0xE1 {
        let cap = usize::from(full_mem[10]).saturating_add(1) * 8;
        let writable = full_mem[11] == 0x00;
        if let ndef::TlvNdefScan::Found(raw_ndef) = ndef::extract_tlv_ndef_payload(&full_mem[12..])
        {
            raw_dump.push(RawDumpSection {
                title: "Type 1 (Topaz / Jewel) NDEF Memory Map".into(),
                subtitle: Some(format!("{} bytes payload", raw_ndef.len())),
                rows,
            });
            let records = ndef::parse_ndef_message(&raw_ndef);
            return CardProfile::NdefTag(NdefTagCard {
                protocol: ProtocolFamily::TypeAMemory,
                tag_type: "NFC Forum Type 1 (Topaz / Jewel)".into(),
                uid_or_idm_hex: uid_hex,
                variant: Some("Topaz / Jewel".into()),
                used_bytes: raw_ndef.len(),
                capacity_bytes: Some(cap),
                writable,
                records,
                raw_ndef_hex: format_hex(&raw_ndef),
            });
        }
    }
    if let Some(p) = stopped_at {
        if p == 0 {
            rows.push(RawDumpRow {
                address: "SECTORS".into(),
                access_label: "Auth".into(),
                status: RawAccessKind::AuthRequired,
                hex_data: None,
                detail: RawRowDetail::Note(RawNote::TypeAAuthRequired),
                read_target: None,
            });
        } else {
            rows.push(RawDumpRow {
                address: format!("PG {p:02X}+"),
                access_label: "Protected".into(),
                status: RawAccessKind::AuthRequired,
                hex_data: None,
                detail: RawRowDetail::Note(RawNote::TypeAProtectedOrEnd),
                read_target: None,
            });
        }
    }
    if !rows.is_empty() {
        raw_dump.push(RawDumpSection {
            title: "Type A Memory Page Map".into(),
            subtitle: Some("4 bytes / page".into()),
            rows,
        });
    }
    let (fields, _) = generic_id::extract_readable_strings(&text_blocks);

    CardProfile::Generic(GenericCard {
        protocol: ProtocolFamily::TypeAMemory,
        title: cc
            .as_ref()
            .map(|c| format!("Type A Tag ({:?})", c.variant))
            .unwrap_or_else(|| "Type A Memory Tag".into()),
        matched_profile: None,
        uid_or_idm_hex: uid_hex,
        system_codes: Vec::new(),
        extracted_fields: fields,
    })
}
