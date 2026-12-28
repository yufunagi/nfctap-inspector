use crate::model::{NdefRecordKind, WriteNdefPayload};
use crate::trace::format_hex;

/// NFC Forum NDEF Type 4 Tag Application AID (`D2 76 00 00 85 01 01`).
pub const AID_NDEF_TYPE4: &[u8] = &[0xD2, 0x76, 0x00, 0x00, 0x85, 0x01, 0x01];

/// NFC Forum Type 3 Tag (FeliCa Lite-S) NDEF System Code (`0x12FC`) and Service (`0x000B`).
pub const SYSTEM_NDEF_TYPE3: u16 = 0x12FC;
pub const SERVICE_NDEF_TYPE3_READ: u16 = 0x000B;

/// NFC Forum URI Identifier Code table (RTD-URI 1.0).
const URI_PREFIXES: &[&str] = &[
    "",
    "http://www.",
    "https://www.",
    "http://",
    "https://",
    "tel:",
    "mailto:",
    "ftp://anonymous:anonymous@",
    "ftp://ftp.",
    "ftps://",
    "sftp://",
    "smb://",
    "nfs://",
    "ftp://",
    "dav://",
    "news:",
    "telnet://",
    "imap:",
    "rtsp://",
    "urn:",
    "pop:",
    "sip:",
    "sips:",
    "tftp:",
    "btspp://",
    "btl2cap://",
    "btgoep://",
    "tcpobex://",
    "irdaobex://",
    "file://",
    "urn:epc:id:",
    "urn:epc:tag:",
    "urn:epc:pat:",
    "urn:epc:raw:",
    "urn:epc:",
    "urn:nfc:",
];

/// Parses a raw NFC Forum NDEF message into structured records.
pub fn parse_ndef_message(data: &[u8]) -> Vec<NdefRecordKind> {
    let mut records = Vec::new();
    let mut i = 0;

    while i < data.len() {
        let header = data[i];
        i += 1;
        let me = (header & 0x40) != 0;
        let sr = (header & 0x10) != 0;
        let il = (header & 0x08) != 0;
        let tnf = header & 0x07;

        if i >= data.len() {
            break;
        }
        let type_len = usize::from(data[i]);
        i += 1;

        let payload_len = if sr {
            if i >= data.len() {
                break;
            }
            let l = usize::from(data[i]);
            i += 1;
            l
        } else {
            if i + 4 > data.len() {
                break;
            }
            let l = u32::from_be_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]) as usize;
            i += 4;
            l
        };

        let id_len = if il {
            if i >= data.len() {
                break;
            }
            let l = usize::from(data[i]);
            i += 1;
            l
        } else {
            0
        };

        if i + type_len + id_len + payload_len > data.len() {
            break;
        }
        let rec_type = &data[i..i + type_len];
        i += type_len;
        i += id_len;
        let payload = &data[i..i + payload_len];
        i += payload_len;

        records.push(decode_single_record(tnf, rec_type, payload));

        if me {
            break;
        }
    }

    records
}

fn decode_single_record(tnf: u8, rec_type: &[u8], payload: &[u8]) -> NdefRecordKind {
    // TNF 0x01: NFC Forum Well-Known Type
    if tnf == 0x01 {
        if rec_type == b"U" && !payload.is_empty() {
            let prefix_code = usize::from(payload[0]);
            let prefix = URI_PREFIXES.get(prefix_code).copied().unwrap_or("");
            let rest = String::from_utf8_lossy(&payload[1..]);
            return NdefRecordKind::Uri {
                uri: format!("{prefix}{rest}"),
            };
        }
        if rec_type == b"T" && !payload.is_empty() {
            let status = payload[0];
            let lang_len = usize::from(status & 0x3F);
            if lang_len < payload.len() {
                let lang = String::from_utf8_lossy(&payload[1..1 + lang_len]).to_string();
                let text = String::from_utf8_lossy(&payload[1 + lang_len..]).to_string();
                return NdefRecordKind::Text { lang, text };
            }
        }
    }

    // TNF 0x02: MIME Media Type
    if tnf == 0x02 {
        let mime = String::from_utf8_lossy(rec_type).to_string();
        if mime.eq_ignore_ascii_case("application/vnd.wfa.wsc")
            && let Some(wifi) = parse_wifi_wsc(payload)
        {
            return wifi;
        }
        if mime.eq_ignore_ascii_case("text/vcard") || mime.eq_ignore_ascii_case("text/x-vcard") {
            return NdefRecordKind::VCard {
                raw: String::from_utf8_lossy(payload).to_string(),
            };
        }
        return NdefRecordKind::Mime {
            mime_type: mime,
            payload_preview: String::from_utf8_lossy(payload).to_string(),
        };
    }

    NdefRecordKind::Unknown {
        tnf,
        type_name: String::from_utf8_lossy(rec_type).to_string(),
        payload_hex: format_hex(payload),
    }
}

/// Parses Wi-Fi Simple Configuration (WSC) credential TLVs (`application/vnd.wfa.wsc`).
fn parse_wifi_wsc(data: &[u8]) -> Option<NdefRecordKind> {
    let mut ssid = None;
    let mut auth_type = "WPA2-Personal".to_string();
    let mut password_masked = None;

    fn walk(
        buf: &[u8],
        ssid: &mut Option<String>,
        auth_type: &mut String,
        password_masked: &mut Option<String>,
    ) {
        let mut i = 0;
        while i + 4 <= buf.len() {
            let attr_type = u16::from_be_bytes([buf[i], buf[i + 1]]);
            let attr_len = usize::from(u16::from_be_bytes([buf[i + 2], buf[i + 3]]));
            i += 4;
            if i + attr_len > buf.len() {
                break;
            }
            let val = &buf[i..i + attr_len];
            i += attr_len;

            match attr_type {
                0x100E => walk(val, ssid, auth_type, password_masked), // Credential container
                0x1045 => *ssid = Some(String::from_utf8_lossy(val).to_string()),
                0x1003 if val.len() == 2 => {
                    let code = u16::from_be_bytes([val[0], val[1]]);
                    *auth_type = match code {
                        0x0001 => "Open".to_string(),
                        0x0002 => "WPA-Personal".to_string(),
                        0x0020 => "WPA2-Personal".to_string(),
                        0x0022 => "WPA/WPA2-Personal".to_string(),
                        _ => format!("Auth 0x{code:04X}"),
                    };
                }
                0x1027 => {
                    let masked = "•".repeat(val.len().min(16));
                    *password_masked = Some(masked);
                }
                _ => {}
            }
        }
    }

    walk(data, &mut ssid, &mut auth_type, &mut password_masked);
    ssid.map(|s| NdefRecordKind::Wifi {
        ssid: s,
        auth_type,
        password_masked,
    })
}

/// Encodes a `WriteNdefPayload` into a complete single-record NFC Forum NDEF message.
pub fn encode_ndef_message(payload: &WriteNdefPayload) -> Vec<u8> {
    match payload {
        WriteNdefPayload::Uri(uri) => {
            let (code, rest) = find_best_uri_prefix(uri);
            let mut body = Vec::with_capacity(1 + rest.len());
            body.push(code);
            body.extend_from_slice(rest.as_bytes());
            wrap_single_ndef_record(0x01, b"U", &body)
        }
        WriteNdefPayload::Text { lang, text } => {
            let lang_bytes = lang.as_bytes();
            let lang_len = lang_bytes.len().min(63);
            let mut body = Vec::with_capacity(1 + lang_len + text.len());
            body.push(lang_len as u8);
            body.extend_from_slice(&lang_bytes[..lang_len]);
            body.extend_from_slice(text.as_bytes());
            wrap_single_ndef_record(0x01, b"T", &body)
        }
        WriteNdefPayload::Wifi { ssid, password } => {
            let mut cred = Vec::new();
            // Network Index (0x1026) = 0x01
            push_wsc_attr(&mut cred, 0x1026, &[0x01]);
            // SSID (0x1045)
            push_wsc_attr(&mut cred, 0x1045, ssid.as_bytes());
            // Authentication Type (0x1003): WPA2-Personal (0x0020) or Open (0x0001)
            let auth: [u8; 2] = if password.is_empty() {
                [0x00, 0x01]
            } else {
                [0x00, 0x20]
            };
            push_wsc_attr(&mut cred, 0x1003, &auth);
            // Encryption Type (0x100F): AES (0x0008) or None (0x0001)
            let enc: [u8; 2] = if password.is_empty() {
                [0x00, 0x01]
            } else {
                [0x00, 0x08]
            };
            push_wsc_attr(&mut cred, 0x100F, &enc);
            // Network Key (0x1027)
            if !password.is_empty() {
                push_wsc_attr(&mut cred, 0x1027, password.as_bytes());
            }
            let mut wsc = Vec::new();
            push_wsc_attr(&mut wsc, 0x100E, &cred);
            wrap_single_ndef_record(0x02, b"application/vnd.wfa.wsc", &wsc)
        }
    }
}

fn push_wsc_attr(out: &mut Vec<u8>, tag: u16, val: &[u8]) {
    out.extend_from_slice(&tag.to_be_bytes());
    out.extend_from_slice(&(val.len() as u16).to_be_bytes());
    out.extend_from_slice(val);
}

fn wrap_single_ndef_record(tnf: u8, rec_type: &[u8], payload: &[u8]) -> Vec<u8> {
    let sr = payload.len() <= 255;
    let header = 0xC0 | if sr { 0x10 } else { 0x00 } | (tnf & 0x07);
    let mut out = Vec::with_capacity(6 + rec_type.len() + payload.len());
    out.push(header);
    out.push(rec_type.len() as u8);
    if sr {
        out.push(payload.len() as u8);
    } else {
        out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    }
    out.extend_from_slice(rec_type);
    out.extend_from_slice(payload);
    out
}

fn find_best_uri_prefix(uri: &str) -> (u8, &str) {
    // Check longer prefixes first (e.g. "https://www." before "https://")
    for (idx, &prefix) in URI_PREFIXES.iter().enumerate().skip(1) {
        if let Some(rest) = uri.strip_prefix(prefix) {
            return (idx as u8, rest);
        }
    }
    (0, uri)
}

/// Parsed NFC Forum Type 5 (ISO/IEC 15693) Capability Container.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Type5CcInfo {
    pub cc_len: usize,
    pub capacity_bytes: usize,
    pub writable: bool,
}

/// Parses an NFC Forum Type 5 Capability Container from block 0 (4 bytes) or blocks 0..2 (8 bytes).
pub fn parse_type5_cc(mem: &[u8]) -> Option<Type5CcInfo> {
    if mem.len() < 4 || (mem[0] != 0xE1 && mem[0] != 0xE2) {
        return None;
    }
    let writable = (mem[1] & 0x03) == 0x00;
    if mem[2] != 0x00 {
        Some(Type5CcInfo {
            cc_len: 4,
            capacity_bytes: usize::from(mem[2]) * 8,
            writable,
        })
    } else if mem.len() >= 8 {
        let mlen = usize::from(u16::from_be_bytes([mem[6], mem[7]]));
        Some(Type5CcInfo {
            cc_len: 8,
            capacity_bytes: mlen * 8,
            writable,
        })
    } else {
        None
    }
}

/// Outcome of scanning a Type 2 / Type 5 TLV area for an NDEF Message TLV (`0x03`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TlvNdefScan {
    Found(Vec<u8>),
    Terminator,
    Incomplete,
}

/// Extracts the first NDEF Message TLV (`0x03`) payload from a Type 2 / Type 5 TLV area.
pub fn extract_tlv_ndef_payload(tlv_area: &[u8]) -> TlvNdefScan {
    let mut i = 0;
    while i < tlv_area.len() {
        let tag = tlv_area[i];
        i += 1;
        match tag {
            0x00 => continue, // NULL TLV
            0xFE => return TlvNdefScan::Terminator,
            _ => {
                if i >= tlv_area.len() {
                    return TlvNdefScan::Incomplete;
                }
                let len = if tlv_area[i] == 0xFF {
                    if i + 3 > tlv_area.len() {
                        return TlvNdefScan::Incomplete;
                    }
                    let l = usize::from(u16::from_be_bytes([tlv_area[i + 1], tlv_area[i + 2]]));
                    i += 3;
                    l
                } else {
                    let l = usize::from(tlv_area[i]);
                    i += 1;
                    l
                };
                if i + len > tlv_area.len() {
                    return TlvNdefScan::Incomplete;
                }
                if tag == 0x03 {
                    return TlvNdefScan::Found(tlv_area[i..i + len].to_vec());
                }
                i += len;
            }
        }
    }
    TlvNdefScan::Incomplete
}

/// Wraps an encoded NDEF message in Type 2 / Type 5 TLV framing (`0x03 <len> <ndef> 0xFE`).
pub fn encode_tlv_ndef(ndef_message: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(ndef_message.len() + 5);
    out.push(0x03);
    if ndef_message.len() < 0xFF {
        out.push(ndef_message.len() as u8);
    } else {
        out.push(0xFF);
        out.extend_from_slice(&(ndef_message.len() as u16).to_be_bytes());
    }
    out.extend_from_slice(ndef_message);
    out.push(0xFE);
    out
}

/// Extracts the 2-byte NDEF File ID from TLV tag 0x04 inside an NFC Forum Type 4 CC file.
pub fn parse_type4_ndef_fid_from_cc(cc: &[u8]) -> Option<u16> {
    if cc.len() < 7 {
        return None;
    }
    let mut i = 7;
    while i + 2 <= cc.len() {
        let tag = cc[i];
        let len = usize::from(cc[i + 1]);
        i += 2;
        if i + len > cc.len() {
            break;
        }
        if tag == 0x04 && len >= 6 {
            return Some(u16::from_be_bytes([cc[i], cc[i + 1]]));
        }
        i += len;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_uri_text_and_wifi_ndef() {
        let uri_msg = encode_ndef_message(&WriteNdefPayload::Uri(
            "https://github.com/yufunagi/nfctap".into(),
        ));
        let parsed = parse_ndef_message(&uri_msg);
        assert_eq!(
            parsed,
            vec![NdefRecordKind::Uri {
                uri: "https://github.com/yufunagi/nfctap".into()
            }]
        );

        let text_msg = encode_ndef_message(&WriteNdefPayload::Text {
            lang: "ja".into(),
            text: "nfctap テスト".into(),
        });
        assert_eq!(
            parse_ndef_message(&text_msg),
            vec![NdefRecordKind::Text {
                lang: "ja".into(),
                text: "nfctap テスト".into()
            }]
        );

        let wifi_msg = encode_ndef_message(&WriteNdefPayload::Wifi {
            ssid: "RustConf-WiFi".into(),
            password: "secret1234".into(),
        });
        assert_eq!(
            parse_ndef_message(&wifi_msg),
            vec![NdefRecordKind::Wifi {
                ssid: "RustConf-WiFi".into(),
                auth_type: "WPA2-Personal".into(),
                password_masked: Some("••••••••••".into()),
            }]
        );
    }

    #[test]
    fn parses_type5_cc_and_tlv_uri() {
        let uri_ndef = encode_ndef_message(&WriteNdefPayload::Uri("https://example.com".into()));
        let mut mem = vec![0xE1, 0x40, 0x10, 0x00]; // 4-byte CC: 128 B, R/W
        mem.push(0x03);
        mem.push(uri_ndef.len() as u8);
        mem.extend_from_slice(&uri_ndef);
        mem.push(0xFE);

        let cc = parse_type5_cc(&mem).expect("valid Type 5 CC");
        assert_eq!(cc.cc_len, 4);
        assert_eq!(cc.capacity_bytes, 128);
        assert!(cc.writable);

        let TlvNdefScan::Found(extracted) = extract_tlv_ndef_payload(&mem[cc.cc_len..]) else {
            panic!("expected NDEF payload");
        };
        assert_eq!(
            parse_ndef_message(&extracted),
            vec![NdefRecordKind::Uri {
                uri: "https://example.com".into()
            }]
        );
    }
}
