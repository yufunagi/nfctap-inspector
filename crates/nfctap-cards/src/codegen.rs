use std::collections::{BTreeMap, BTreeSet};

use crate::model::{CardProfile, CodeComparison, ProtocolFamily, RawReadTarget};

/// Language used for explanatory comments inside generated code snippets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeLang {
    En,
    Ja,
}

impl CodeLang {
    fn t<'a>(self, en: &'a str, ja: &'a str) -> &'a str {
        match self {
            Self::En => en,
            Self::Ja => ja,
        }
    }
}

/// Generates clean, idiomatic `nfctap` Rust snippets using named `const` definitions
/// alongside comparable `nfcpy` (Python) snippets (English comments).
pub fn generate_code_comparison(profile: &CardProfile) -> CodeComparison {
    generate_code_comparison_with_lang(profile, CodeLang::En)
}

/// Generates `nfctap` and `nfcpy` code snippets with comments localized to `lang`.
pub fn generate_code_comparison_with_lang(profile: &CardProfile, lang: CodeLang) -> CodeComparison {
    match profile {
        CardProfile::JpTransit(card) => CodeComparison {
            nfctap_rust: format!(
                r#"use nfctap::prelude::*;

const SYSTEM_TRANSIT: u16 = {sc};           // {c_sys}
const SERVICE_HISTORY: u16 = 0x090F;        // {c_svc}
const HISTORY_BLOCKS: &[u16] = &[0, 1, 2, 3]; // {c_blk}

fn main() -> Result<(), nfctap::Error> {{
    // {c_watch}
    for card in Watcher::start()?.cards() {{
        if let Card::TypeF(mut f) = card? {{
            // {c_read}
            let blocks = f.read_blocks(SYSTEM_TRANSIT, SERVICE_HISTORY, HISTORY_BLOCKS)?;
            // {c_bal}
            let bal = u16::from_le_bytes([blocks[0][10], blocks[0][11]]);
            println!("Balance: ¥{{bal}}");
        }}
    }}
    Ok(())
}}"#,
                sc = card.system_code,
                c_sys = lang.t("Cybernetics / SAPICA system", "交通系ICのシステムコード"),
                c_svc = lang.t("Transit history (Cyclic R/O)", "利用履歴サービス（Cyclic 読み取り専用）"),
                c_blk = lang.t("Latest 4 entries (16 B each)", "直近4件の履歴（1ブロック16バイト）"),
                c_watch = lang.t(
                    "Watch all OS-native PC/SC readers (auto-recovers on hot-plug)",
                    "OS標準のPC/SCリーダーを監視（抜き差し時の自動復帰に対応）"
                ),
                c_read = lang.t(
                    "Read blocks without encryption (auto-chunked if > 4 blocks)",
                    "平文ブロックを一括読み取り（5ブロック以上は自動で分割送信）"
                ),
                c_bal = lang.t(
                    "Bytes 10..12 hold the remaining balance in JPY (little-endian)",
                    "10〜11バイト目に残高（円）がリトルエンディアンで格納"
                ),
            ),
            nfcpy_python: format!(
                r#"import time, nfc

SERVICE_HISTORY = 0x090F
HISTORY_COUNT = 4

def on_connect(tag):
    # {p_sc}
    sc = nfc.tag.tt3.ServiceCode(SERVICE_HISTORY >> 6, SERVICE_HISTORY & 0x3F)
    bcs = [nfc.tag.tt3.BlockCode(i, service=0) for i in range(HISTORY_COUNT)]
    data = tag.read_without_encryption([sc], bcs)
    print(f"Balance: ¥{{int.from_bytes(data[10:12], 'little')}}")
    return True

# {p_loop}
while True:
    try:
        with nfc.ContactlessFrontend("usb") as clf:
            clf.connect(rdwr={{"targets": ["212F"], "on-connect": on_connect}})
    except Exception:
        time.sleep(1)"#,
                p_sc = lang.t(
                    "nfcpy requires splitting service number (upper 10 bits) and attribute (lower 6 bits)",
                    "nfcpy はサービス番号（上位10bit）と属性（下位6bit）の手動分割が必要"
                ),
                p_loop = lang.t(
                    "Manual reconnect loop for USB unplug / errors",
                    "USB切断やエラー時の再接続ループを手動で実装"
                ),
            ),
        },

        CardProfile::JpEMoney(card) => {
            let (svc, label) = match card.brand.as_str() {
                "Rakuten Edy" => ("0x1317", "Rakuten Edy"),
                "nanaco" => ("0x5597", "nanaco"),
                _ => ("0x6817", "WAON"),
            };
            CodeComparison {
                nfctap_rust: format!(
                    r#"use nfctap::prelude::*;

const SYSTEM_COMMON: u16 = 0xFE00; // {c_sys}
const SERVICE_BALANCE: u16 = {svc}; // {c_svc}

fn main() -> Result<(), nfctap::Error> {{
    // {c_watch}
    for card in Watcher::start()?.cards() {{
        if let Card::TypeF(mut f) = card? {{
            // {c_read}
            let b = f.read_block(SYSTEM_COMMON, SERVICE_BALANCE, 0)?;
            let bal = u32::from_le_bytes(b[0..4].try_into().unwrap());
            println!("{label}: ¥{{bal}}");
        }}
    }}
    Ok(())
}}"#,
                    c_sys = lang.t("FeliCa Common Area", "FeliCa 共通領域"),
                    c_svc = lang.t("Balance service", "残高サービス"),
                    c_watch = lang.t("Watch all PC/SC readers automatically", "PC/SCリーダーを自動監視"),
                    c_read = lang.t(
                        "Read block 0 and decode 32-bit little-endian balance",
                        "ブロック0を読み取り、先頭4バイト（リトルエンディアン）から残高を取得"
                    ),
                ),
                nfcpy_python: format!(
                    r#"import time, nfc

SERVICE_BALANCE = {svc}

def on_connect(tag):
    sc = nfc.tag.tt3.ServiceCode(SERVICE_BALANCE >> 6, SERVICE_BALANCE & 0x3F)
    data = tag.read_without_encryption([sc], [nfc.tag.tt3.BlockCode(0)])
    print("{label}: ¥", int.from_bytes(data[0:4], "little"))
    return True

while True:
    try:
        with nfc.ContactlessFrontend("usb") as clf:
            clf.connect(rdwr={{"on-connect": on_connect}})
    except Exception:
        time.sleep(1)"#
                ),
            }
        }

        CardProfile::HkOctopus(_) => CodeComparison {
            nfctap_rust: format!(
                r#"use nfctap::prelude::*;

const SYSTEM_OCTOPUS: u16 = 0x8008; // {c_sys}
const SERVICE_BALANCE: u16 = 0x0117; // {c_svc}
const BALANCE_OFFSET: i64 = 500;     // {c_off}

fn main() -> Result<(), nfctap::Error> {{
    for card in Watcher::start()?.cards() {{
        if let Card::TypeF(mut f) = card? {{
            // {c_read}
            let b = f.read_block(SYSTEM_OCTOPUS, SERVICE_BALANCE, 0)?;
            let raw = u32::from_be_bytes(b[0..4].try_into().unwrap());
            println!("Octopus: HK${{:.1}}", (raw as i64 - BALANCE_OFFSET) as f64 / 10.0);
        }}
    }}
    Ok(())
}}"#,
                c_sys = lang.t("Octopus system code", "Octopus のシステムコード"),
                c_svc = lang.t("Purse balance service", "残高サービス"),
                c_off = lang.t("Offset in 0.1 HKD units", "残高計算オフセット（0.1 HKD 単位）"),
                c_read = lang.t(
                    "Read purse counter (big-endian u32) and convert to HKD",
                    "残高カウンタ（ビッグエンディアン u32）を読み取り HKD に換算"
                ),
            ),
            nfcpy_python: r#"import time, nfc

SERVICE_BALANCE = 0x0117
BALANCE_OFFSET = 500

def on_connect(tag):
    sc = nfc.tag.tt3.ServiceCode(SERVICE_BALANCE >> 6, SERVICE_BALANCE & 0x3F)
    data = tag.read_without_encryption([sc], [nfc.tag.tt3.BlockCode(0)])
    raw = int.from_bytes(data[0:4], "big")
    print(f"Octopus: HK${(raw - BALANCE_OFFSET) / 10.0:.1f}")
    return True

while True:
    try:
        with nfc.ContactlessFrontend("usb") as clf:
            clf.connect(rdwr={"on-connect": on_connect})
    except Exception:
        time.sleep(1)"#.into(),
        },

        CardProfile::GlobalTransit(card) => {
            let aid_arr = hex_to_rust_array(&card.aid_hex);
            let (cla, ins, p1, p2, le, cmd_comment_en, cmd_comment_ja) = match card.country.as_str()
            {
                "South Korea" => (
                    "0x90",
                    "0x4C",
                    "0x00",
                    "0x00",
                    "4",
                    "GET BALANCE (KS X 6924) -> 4-byte big-endian KRW",
                    "GET BALANCE (KS X 6924) で残高（KRW・4バイトBE）を取得",
                ),
                "Singapore" => (
                    "0x90",
                    "0x32",
                    "0x03",
                    "0x00",
                    "0",
                    "GET PURSE (CEPAS 2.0) -> bytes 2..5 hold balance in SGD cents",
                    "GET PURSE (CEPAS 2.0) で残高（SGD セント単位・2..5バイト目）を取得",
                ),
                _ => (
                    "0x80",
                    "0x5C",
                    "0x00",
                    "0x02",
                    "4",
                    "PBOC GET BALANCE -> 4-byte big-endian CNY fen",
                    "PBOC GET BALANCE で残高（CNY 分単位・4バイトBE）を取得",
                ),
            };
            CodeComparison {
                nfctap_rust: format!(
                    r#"use nfctap::prelude::*;

const AID_TRANSIT: &[u8] = &[{aid_arr}]; // {}

fn main() -> Result<(), nfctap::Error> {{
    for card in Watcher::start()?.cards() {{
        if let Card::Iso7816(mut iso) = card? {{
            // {c_cmd}
            iso.select_aid_with_fci(AID_TRANSIT)?;
            let cmd = CommandApdu::new({cla}, {ins}, {p1}, {p2}).with_le({le});
            println!("Balance raw: {{:02X?}}", iso.transmit(&cmd)?);
        }}
    }}
    Ok(())
}}"#,
                    card.network,
                    c_cmd = lang.t(cmd_comment_en, cmd_comment_ja),
                ),
                nfcpy_python: format!(
                    r#"from smartcard.System import readers

AID_TRANSIT = [{aid_arr}]
conn = readers()[0].createConnection()
conn.connect()
conn.transmit([0x00, 0xA4, 0x04, 0x00, len(AID_TRANSIT), *AID_TRANSIT, 0x00])
data, sw1, sw2 = conn.transmit([{cla}, {ins}, {p1}, {p2}, {le}])
print("Balance raw:", bytes(data).hex(" ").upper())"#
                ),
            }
        }

        CardProfile::Desfire(_) => CodeComparison {
            nfctap_rust: format!(
                r#"use nfctap::prelude::*;

const INS_GET_APPS: u8 = 0x6A; // {c_cmd}

fn main() -> Result<(), nfctap::Error> {{
    for card in Watcher::start()?.cards() {{
        if let Card::Iso7816(mut iso) = card? {{
            // {c_read}
            let apps = iso.transmit_desfire(INS_GET_APPS, &[])?;
            println!("DESFire App IDs: {{apps:02X?}}");
        }}
    }}
    Ok(())
}}"#,
                c_cmd = lang.t("DESFire GetApplicationIDs", "DESFire アプリ一覧取得コマンド"),
                c_read = lang.t(
                    "Auto-chains 91 AF frames and returns concatenated 3-byte App IDs",
                    "91 AF 継続フレームを自動連結し、公開 3 バイト App ID 一覧を取得"
                ),
            ),
            nfcpy_python: r#"from smartcard.System import readers

conn = readers()[0].createConnection()
conn.connect()
data, sw1, sw2 = conn.transmit([0x90, 0x6A, 0x00, 0x00, 0x00])
while (sw1, sw2) == (0x91, 0xAF):
    more, sw1, sw2 = conn.transmit([0x90, 0xAF, 0x00, 0x00, 0x00])
    data.extend(more)
print("App IDs:", bytes(data).hex(" ").upper())"#
                .into(),
        },

        CardProfile::EmvPayment(card) => CodeComparison {
            nfctap_rust: format!(
                r#"use nfctap::prelude::*;

const AID_PPSE: &[u8] = b"2PAY.SYS.DDF01"; // {c_ppse}
const AID_APP: &[u8] = &[{}];              // {}

fn main() -> Result<(), nfctap::Error> {{
    for card in Watcher::start()?.cards() {{
        if let Card::Iso7816(mut iso) = card? {{
            // {c_sel}
            let ppse = iso.select_aid_with_fci(AID_PPSE)?;
            let app = iso.select_aid_with_fci(AID_APP)?;
            println!("PPSE: {{}} B, App FCI: {{}} B", ppse.len(), app.len());
        }}
    }}
    Ok(())
}}"#,
                hex_to_rust_array(&card.aid_hex),
                card.brand,
                c_ppse = lang.t("Contactless payment directory", "非接触決済ディレクトリ (PPSE)"),
                c_sel = lang.t(
                    "SELECT AID automatically handles 61 XX (GET RESPONSE) / 6C XX retries",
                    "SELECT AID を送信（61 XX 継続受信・6C XX 再送は自動処理）"
                ),
            ),
            nfcpy_python: format!(
                r#"# {p_note}
from smartcard.System import readers

AID_PPSE = list(b"2PAY.SYS.DDF01")
SELECT_PPSE = [0x00, 0xA4, 0x04, 0x00, len(AID_PPSE), *AID_PPSE, 0x00]

conn = readers()[0].createConnection()
conn.connect()
data, sw1, sw2 = conn.transmit(SELECT_PPSE)
while sw1 == 0x61:
    more, sw1, sw2 = conn.transmit([0x00, 0xC0, 0x00, 0x00, sw2])
    data.extend(more)"#,
                p_note = lang.t(
                    "nfcpy lacks ISO 7816-4 helpers; requires pyscard + manual SW1/SW2 chaining",
                    "nfcpy は ISO 7816-4 に弱く、pyscard と手動の 61 XX 継続受信が必要"
                ),
            ),
        },

        CardProfile::CalypsoTransit(card) => CodeComparison {
            nfctap_rust: format!(
                r#"use nfctap::prelude::*;

const AID_CALYPSO: &[u8] = &[{}];
const SFI_ENVIRONMENT: u8 = 0x07; // {c_sfi}

fn main() -> Result<(), nfctap::Error> {{
    for card in Watcher::start()?.cards() {{
        if let Card::Iso7816(mut iso) = card? {{
            // {c_read}
            iso.select_aid_with_fci(AID_CALYPSO)?;
            println!("Calypso Env: {{:02X?}}", iso.read_record(SFI_ENVIRONMENT, 1)?);
        }}
    }}
    Ok(())
}}"#,
                hex_to_rust_array(&card.aid_hex),
                c_sfi = lang.t("EN 1545 Environment file", "EN 1545 環境情報ファイル"),
                c_read = lang.t(
                    "Select Calypso application and read public record #1",
                    "Calypso アプリを選択し、公開レコード #1 を読み取り"
                ),
            ),
            nfcpy_python: format!(
                r#"# {p_note}
from smartcard.System import readers

AID_CALYPSO = list(b"1TIC.ICA")
SFI_ENVIRONMENT = 0x07

conn = readers()[0].createConnection()
conn.connect()
# {p_todo}"#,
                p_note = lang.t(
                    "Requires pyscard + manual PC/SC reader polling & SW1/SW2 handling",
                    "pyscard と手動のリーダー監視・ステータスワード処理が必要"
                ),
                p_todo = lang.t(
                    "Manual SELECT AID + READ RECORD + status word checking...",
                    "SELECT AID・READ RECORD・応答ステータス判定を手動実装..."
                ),
            ),
        },

        CardProfile::NdefTag(card) => match card.protocol {
            ProtocolFamily::TypeF => CodeComparison {
                nfctap_rust: format!(
                    r#"use nfctap::prelude::*;

fn main() -> Result<(), nfctap::Error> {{
    for card in Watcher::start()?.cards() {{
        if let Card::TypeF(mut f) = card? {{
            // {c_read}
            let ndef = f.read_type3_ndef()?;
            println!("Type 3 NDEF ({{}} B): {{ndef:02X?}}", ndef.len());
        }}
    }}
    Ok(())
}}"#,
                    c_read = lang.t(
                        "Poll System 0x12FC, read AIB, and fetch all Type 3 NDEF blocks in one call",
                        "システム 0x12FC の AIB と NDEF ブロックを 1 行で一括読み取り"
                    ),
                ),
                nfcpy_python: r#"import time, nfc

def on_connect(tag):
    if tag.ndef:
        print(tag.ndef.records)
    return True

while True:
    try:
        with nfc.ContactlessFrontend("usb") as clf:
            clf.connect(rdwr={"targets": ["212F"], "on-connect": on_connect})
    except Exception:
        time.sleep(1)"#
                    .into(),
            },
            ProtocolFamily::Iso7816 => CodeComparison {
                nfctap_rust: format!(
                    r#"use nfctap::prelude::*;

fn main() -> Result<(), nfctap::Error> {{
    for card in Watcher::start()?.cards() {{
        if let Card::Iso7816(mut iso) = card? {{
            // {c_read}
            let ndef = iso.read_type4_ndef()?;
            println!("Type 4 NDEF ({{}} B): {{ndef:02X?}}", ndef.len());
        }}
    }}
    Ok(())
}}"#,
                    c_read = lang.t(
                        "Select Type 4 NDEF AID, parse CC (E103), and read NDEF payload in one call",
                        "Type 4 NDEF AID・CC (E103)・本文の読み取りを 1 行で実行"
                    ),
                ),
                nfcpy_python: format!(
                    r#"# {p_note}
from smartcard.System import readers

AID_NDEF_T4 = [0xD2, 0x76, 0x00, 0x00, 0x85, 0x01, 0x01]
conn = readers()[0].createConnection()
conn.connect()
conn.transmit([0x00, 0xA4, 0x04, 0x00, len(AID_NDEF_T4), *AID_NDEF_T4, 0x00])
conn.transmit([0x00, 0xA4, 0x00, 0x0C, 0x02, 0xE1, 0x04])
hdr, sw1, sw2 = conn.transmit([0x00, 0xB0, 0x00, 0x00, 0x02])"#,
                    p_note = lang.t(
                        "Type 4 NDEF over ISO 7816-4 via pyscard",
                        "ISO 7816-4 経由の Type 4 NDEF 読み取り（pyscard）"
                    ),
                ),
            },
            ProtocolFamily::Iso15693 => CodeComparison {
                nfctap_rust: format!(
                    r#"use nfctap::prelude::*;

fn main() -> Result<(), nfctap::Error> {{
    for card in Watcher::start()?.cards() {{
        if let Card::Type5(mut tag) = card? {{
            // {c_read}
            let cc = tag.read_cc()?;
            let ndef = tag.read_ndef()?;
            println!("Type 5 ({{}} B cap): {{ndef:02X?}}", cc.user_memory_bytes);
        }}
    }}
    Ok(())
}}"#,
                    c_read = lang.t(
                        "Auto-handles Sony RC-S300 and legacy P1/P2 dialects for ISO 15693",
                        "Sony RC-S300 等の P1/P2 方言を自動吸収して Type 5 NDEF を読み取り"
                    ),
                ),
                nfcpy_python: format!(
                    r#"# {p_note}
from smartcard.System import readers

conn = readers()[0].createConnection()
conn.connect()
mem = bytearray()
for blk in range(8):
    data, sw1, sw2 = conn.transmit([0xFF, 0xB0, blk, 0x00, 0x04])
    mem.extend(data)
print("Type 5:", mem.hex(" ").upper())"#,
                    p_note = lang.t(
                        "ISO 15693 Type 5 read via pyscard (manual P1/P2 order & TLV parsing)",
                        "pyscard 経由の Type 5 読み取り（P1/P2 順序と TLV 解析を手動実装）"
                    ),
                ),
            },
            _ => CodeComparison {
                nfctap_rust: format!(
                    r#"use nfctap::prelude::*;

const SAMPLE_NDEF_URI: &[u8] = b"\xD1\x01\x0A\x55\x04nfctap.rs";

fn main() -> Result<(), nfctap::Error> {{
    for card in Watcher::start()?.cards() {{
        if let Card::TypeAMemory(mut tag) = card? {{
            // {c_read}
            let cc = tag.read_cc()?;
            println!("{{:?}} ({{}} B): {{:02X?}}", cc.variant, cc.user_memory_bytes, tag.read_ndef()?);
            // {c_write}
            // tag.write_ndef(SAMPLE_NDEF_URI)?;
        }}
    }}
    Ok(())
}}"#,
                    c_read = lang.t(
                        "Read Capability Container (page 0x03) and NDEF TLV payload",
                        "Capability Container（ページ 0x03）と NDEF データを読み取り"
                    ),
                    c_write = lang.t(
                        "Uncomment to write a new NDEF message:",
                        "新しい NDEF メッセージを書き込む場合は下のコメントを外します:"
                    ),
                ),
                nfcpy_python: r#"import time, nfc

def on_connect(tag):
    if tag.ndef:
        print(tag.ndef.records)
    return True

while True:
    try:
        with nfc.ContactlessFrontend("usb") as clf:
            clf.connect(rdwr={"on-connect": on_connect})
    except Exception:
        time.sleep(1)"#
                    .into(),
            },
        },

        CardProfile::Generic(card) => match card.protocol {
            ProtocolFamily::Iso7816 => CodeComparison {
                nfctap_rust: format!(
                    r#"use nfctap::prelude::*;

fn main() -> Result<(), nfctap::Error> {{
    for card in Watcher::start()?.cards() {{
        if let Card::Iso7816(mut iso) = card? {{
            // {c_uid}
            println!("ISO 7816-4 UID: {{:02X?}}", iso.uid()?);
            // {c_aid}
            // let fci = iso.select_aid_with_fci(&[0xD3, 0x92, 0xF0, 0x00, 0x26, 0x01, 0x00, 0x00, 0x00, 0x01])?;
        }}
    }}
    Ok(())
}}"#,
                    c_uid = lang.t(
                        "Read card UID / PUPI via PC/SC GET DATA (FF CA 00 00 00)",
                        "PC/SC GET DATA (FF CA 00 00 00) でカード UID / PUPI を取得"
                    ),
                    c_aid = lang.t(
                        "Select a specific ISO 7816-4 application by AID:",
                        "特定の ISO 7816-4 アプリを選択する場合の例:"
                    ),
                ),
                nfcpy_python: format!(
                    r#"# {p_note}
from smartcard.System import readers

GET_UID = [0xFF, 0xCA, 0x00, 0x00, 0x00]

conn = readers()[0].createConnection()
conn.connect()
data, sw1, sw2 = conn.transmit(GET_UID)
print("UID:", bytes(data).hex(" ").upper())"#,
                    p_note = lang.t(
                        "nfcpy has limited ISO 7816-4 support; pyscard is typically required",
                        "nfcpy は ISO 7816-4 対応が弱く、通常 pyscard が必要"
                    ),
                ),
            },
            ProtocolFamily::TypeAMemory => CodeComparison {
                nfctap_rust: format!(
                    r#"use nfctap::prelude::*;

const START_PAGE: u16 = 0;   // {c_page}
const READ_BYTES: usize = 16;

fn main() -> Result<(), nfctap::Error> {{
    for card in Watcher::start()?.cards() {{
        if let Card::TypeAMemory(mut tag) = card? {{
            // {c_read}
            let uid = tag.uid()?;
            let head = tag.read_blocks(START_PAGE, READ_BYTES)?;
            println!("UID: {{uid:02X?}} | Pages 0..4: {{head:02X?}}");
        }}
    }}
    Ok(())
}}"#,
                    c_page = lang.t("First 4-byte memory page", "先頭の 4 バイトページ番号"),
                    c_read = lang.t(
                        "Read tag UID and first 16 bytes (4 pages)",
                        "タグの UID と先頭 16 バイト（4 ページ分）を読み取り"
                    ),
                ),
                nfcpy_python: r#"import time, nfc

def on_connect(tag):
    print("UID:", tag.identifier.hex(" ").upper())
    print("Pages 0..4:", tag.read(0).hex(" ").upper())
    return True

while True:
    try:
        with nfc.ContactlessFrontend("usb") as clf:
            clf.connect(rdwr={"on-connect": on_connect})
    except Exception:
        time.sleep(1)"#
                    .into(),
            },
            ProtocolFamily::Iso15693 => CodeComparison {
                nfctap_rust: format!(
                    r#"use nfctap::prelude::*;

const BLOCK_COUNT: u16 = 4;

fn main() -> Result<(), nfctap::Error> {{
    for card in Watcher::start()?.cards() {{
        if let Card::Type5(mut tag) = card? {{
            // {c_read}
            for blk in 0..BLOCK_COUNT {{
                println!("Block {{blk:02X}}: {{:02X?}}", tag.read_block(blk, 4)?);
            }}
        }}
    }}
    Ok(())
}}"#,
                    c_read = lang.t(
                        "Read ISO 15693 blocks (auto-detects reader P1/P2 dialect)",
                        "ISO 15693 ブロックを読み取り（リーダーの P1/P2 方言を自動判別）"
                    ),
                ),
                nfcpy_python: r#"from smartcard.System import readers

conn = readers()[0].createConnection()
conn.connect()
for blk in range(4):
    data, sw1, sw2 = conn.transmit([0xFF, 0xB0, blk, 0x00, 0x04])
    print(f"Block {blk:02X}:", bytes(data).hex(" ").upper())"#
                    .into(),
            },
            _ => CodeComparison {
                nfctap_rust: format!(
                    r#"use nfctap::prelude::*;

// {c_all}
const POLL_ALL: SystemCode = SystemCode::WILDCARD;

fn main() -> Result<(), nfctap::Error> {{
    for card in Watcher::start()?.cards() {{
        if let Card::TypeF(mut f) = card? {{
            // {c_poll}
            let mut s = f.begin_session()?;
            let poll = s.poll(POLL_ALL, RequestCode::SystemCode, TimeSlot::Slots1)?;
            println!("IDm: {{}} | Systems: {{:?}}", poll.picc_id, s.request_system_codes()?);
        }}
    }}
    Ok(())
}}"#,
                    c_all = lang.t(
                        "Match any FeliCa system (0xFFFF)",
                        "全システムを対象にポーリング (0xFFFF)"
                    ),
                    c_poll = lang.t(
                        "Poll card IDm and list all available system codes (0x0C)",
                        "IDm を取得し、カード内の全システムコード (0x0C) を一覧取得"
                    ),
                ),
                nfcpy_python: r#"import time, nfc

while True:
    try:
        with nfc.ContactlessFrontend("usb") as clf:
            tag = clf.connect(rdwr={"on-connect": lambda tag: False})
            print(tag)
    except Exception:
        time.sleep(1)"#
                    .into(),
            },
        },
    }
}

/// Generates minimal, focused `nfctap` + `nfcpy` code that reads ONLY the clicked register-map row.
pub fn generate_targeted_code(target: &RawReadTarget) -> CodeComparison {
    generate_targeted_code_with_lang(target, CodeLang::En)
}

/// Generates minimal, focused `nfctap` + `nfcpy` code for a single row with localized comments.
pub fn generate_targeted_code_with_lang(target: &RawReadTarget, lang: CodeLang) -> CodeComparison {
    match target {
        RawReadTarget::TypeFBlock {
            system_code,
            service_code,
            block,
        } => CodeComparison {
            nfctap_rust: format!(
                r#"use nfctap::prelude::*;

const SYSTEM_CODE: u16 = 0x{system_code:04X}; // {c_sys}
const SERVICE_CODE: u16 = 0x{service_code:04X}; // {c_svc}
const TARGET_BLOCK: u16 = {block}; // {c_blk}

fn main() -> Result<(), nfctap::Error> {{
    // {c_watch}
    for card in Watcher::start()?.cards() {{
        if let Card::TypeF(mut f) = card? {{
            // {c_read}
            let block = f.read_block(SYSTEM_CODE, SERVICE_CODE, TARGET_BLOCK)?;
            println!("Block {{TARGET_BLOCK:02}}: {{block:02X?}}");
        }}
    }}
    Ok(())
}}"#,
                c_sys = lang.t("Target FeliCa system", "対象のシステムコード"),
                c_svc = lang.t("Service code (plaintext)", "対象のサービスコード（平文）"),
                c_blk = lang.t("16-byte block index", "読み取るブロック番号（16バイト）"),
                c_watch = lang.t(
                    "Watch all PC/SC readers automatically",
                    "PC/SCリーダーを自動監視"
                ),
                c_read = lang.t(
                    "Open session, poll target system, and read the selected block",
                    "セッション開始後、対象システムをポーリングして指定ブロックを読み取り"
                ),
            ),
            nfcpy_python: format!(
                r#"import time, nfc

SERVICE_CODE = 0x{service_code:04X}
TARGET_BLOCK = {block}

def on_connect(tag):
    sc = nfc.tag.tt3.ServiceCode(SERVICE_CODE >> 6, SERVICE_CODE & 0x3F)
    bc = nfc.tag.tt3.BlockCode(TARGET_BLOCK, service=0)
    data = tag.read_without_encryption([sc], [bc])
    print(f"Block {{TARGET_BLOCK:02}}: {{data.hex(' ').upper()}}")
    return True

while True:
    try:
        with nfc.ContactlessFrontend("usb") as clf:
            clf.connect(rdwr={{"targets": ["212F"], "on-connect": on_connect}})
    except Exception:
        time.sleep(1)"#
            ),
        },

        RawReadTarget::TypeFPlainService {
            system_code,
            service_code,
        } => generate_targeted_code_with_lang(
            &RawReadTarget::TypeFBlock {
                system_code: *system_code,
                service_code: *service_code,
                block: 0,
            },
            lang,
        ),

        RawReadTarget::TypeFAuthService {
            system_code,
            service_code,
        } => CodeComparison {
            nfctap_rust: format!(
                r#"use nfctap::prelude::*;

// {c_note1}
// {c_note2}
const SYSTEM_CODE: u16 = 0x{system_code:04X};
const AUTH_SERVICE: u16 = 0x{service_code:04X};

fn main() -> Result<(), nfctap::Error> {{
    for card in Watcher::start()?.cards() {{
        if let Card::TypeF(mut f) = card? {{
            let mut s = f.session(SYSTEM_CODE)?;
            let key_ver = s.exists_services(&[AUTH_SERVICE])?;
            println!("Service 0x{{AUTH_SERVICE:04X}} key version: {{key_ver:?}}");
        }}
    }}
    Ok(())
}}"#,
                c_note1 = lang.t(
                    "This service requires mutual authentication and cannot be read in plaintext.",
                    "このサービスは相互認証が必要なため、平文での読み取りはできません。"
                ),
                c_note2 = lang.t(
                    "Read-only probe: check existence and key version via Request Service (0x02).",
                    "読み取り専用では Request Service (0x02) で存在・鍵バージョン確認のみ行えます。"
                ),
            ),
            nfcpy_python: format!(
                r#"import time, nfc

# {p_note}
AUTH_SERVICE = 0x{service_code:04X}

def on_connect(tag):
    sc = nfc.tag.tt3.ServiceCode(AUTH_SERVICE >> 6, AUTH_SERVICE & 0x3F)
    versions = tag.request_service([sc])
    print(f"Service 0x{{AUTH_SERVICE:04X}} key version: {{versions}}")
    return True

while True:
    try:
        with nfc.ContactlessFrontend("usb") as clf:
            clf.connect(rdwr={{"targets": ["212F"], "on-connect": on_connect}})
    except Exception:
        time.sleep(1)"#,
                p_note = lang.t(
                    "Authentication required; read-only key version probe only.",
                    "認証必須サービスのため、鍵バージョン確認のみ実行します。"
                ),
            ),
        },

        RawReadTarget::Iso7816SelectAid { label, aid } => {
            let aid_rust = bytes_to_rust_array(aid);
            let aid_py = bytes_to_rust_array(aid);
            CodeComparison {
                nfctap_rust: format!(
                    r#"use nfctap::prelude::*;

const TARGET_AID: &[u8] = &[{aid_rust}]; // {label}

fn main() -> Result<(), nfctap::Error> {{
    for card in Watcher::start()?.cards() {{
        if let Card::Iso7816(mut iso) = card? {{
            // {c_sel}
            let fci = iso.select_aid_with_fci(TARGET_AID)?;
            println!("{label} ({{}} B): {{fci:02X?}}", fci.len());
        }}
    }}
    Ok(())
}}"#,
                    c_sel = lang.t(
                        "SELECT AID and return FCI (auto-handles 61 XX / 6C XX chaining)",
                        "AID を選択して FCI を取得（61 XX / 6C XX は自動処理）"
                    ),
                ),
                nfcpy_python: format!(
                    r#"from smartcard.System import readers

TARGET_AID = [{aid_py}]
SELECT_CMD = [0x00, 0xA4, 0x04, 0x00, len(TARGET_AID), *TARGET_AID, 0x00]

conn = readers()[0].createConnection()
conn.connect()
data, sw1, sw2 = conn.transmit(SELECT_CMD)
while sw1 == 0x61:
    more, sw1, sw2 = conn.transmit([0x00, 0xC0, 0x00, 0x00, sw2])
    data.extend(more)
print(bytes(data).hex(" ").upper())"#
                ),
            }
        }

        RawReadTarget::Iso7816Record {
            aid,
            sfi,
            record_no,
        } => {
            let aid_rust = bytes_to_rust_array(aid);
            CodeComparison {
                nfctap_rust: format!(
                    r#"use nfctap::prelude::*;

const TARGET_AID: &[u8] = &[{aid_rust}];
const TARGET_SFI: u8 = 0x{sfi:02X}; // {c_sfi}
const RECORD_NO: u8 = {record_no};  // {c_rec}

fn main() -> Result<(), nfctap::Error> {{
    for card in Watcher::start()?.cards() {{
        if let Card::Iso7816(mut iso) = card? {{
            // {c_cmd}
            iso.select_aid_with_fci(TARGET_AID)?;
            println!("SFI 0x{{TARGET_SFI:02X}} #{{RECORD_NO}}: {{:02X?}}", iso.read_record(TARGET_SFI, RECORD_NO)?);
        }}
    }}
    Ok(())
}}"#,
                    c_sfi = lang.t("Short File Identifier", "短縮ファイル識別子 (SFI)"),
                    c_rec = lang.t("1-based record index", "レコード番号（1始まり）"),
                    c_cmd = lang.t(
                        "Select application, then read the selected record",
                        "アプリを選択し、指定レコードを読み取り"
                    ),
                ),
                nfcpy_python: format!(
                    r#"from smartcard.System import readers

TARGET_AID = [{aid_rust}]
TARGET_SFI = 0x{sfi:02X}
RECORD_NO = {record_no}

conn = readers()[0].createConnection()
conn.connect()
conn.transmit([0x00, 0xA4, 0x04, 0x00, len(TARGET_AID), *TARGET_AID, 0x00])
data, sw1, sw2 = conn.transmit([0x00, 0xB2, RECORD_NO, (TARGET_SFI << 3) | 0x04, 0x00])
print(f"SW={{sw1:02X}}{{sw2:02X}}:", bytes(data).hex(" ").upper())"#
                ),
            }
        }

        RawReadTarget::Iso7816Binary {
            aid,
            fid,
            offset,
            length,
        } => {
            let aid_rust = bytes_to_rust_array(aid);
            let fid_hi = (fid >> 8) as u8;
            let fid_lo = (fid & 0xFF) as u8;
            CodeComparison {
                nfctap_rust: format!(
                    r#"use nfctap::prelude::*;

const TARGET_AID: &[u8] = &[{aid_rust}];
const TARGET_FID: &[u8] = &[0x{fid_hi:02X}, 0x{fid_lo:02X}]; // {c_fid}
const READ_OFFSET: u16 = {offset};
const READ_LEN: usize = {length};

fn main() -> Result<(), nfctap::Error> {{
    for card in Watcher::start()?.cards() {{
        if let Card::Iso7816(mut iso) = card? {{
            // {c_cmd}
            iso.select_aid_with_fci(TARGET_AID)?;
            let sel = CommandApdu::new(0x00, 0xA4, 0x00, 0x0C).with_data(TARGET_FID);
            iso.transmit(&sel)?;
            let data = iso.read_binary(READ_OFFSET, READ_LEN)?;
            println!("EF 0x{fid:04X}: {{data:02X?}}");
        }}
    }}
    Ok(())
}}"#,
                    c_fid = lang.t("Elementary File ID", "対象ファイルID (EF)"),
                    c_cmd = lang.t(
                        "Select application and EF, then read binary data",
                        "アプリとファイルを選択し、バイナリデータを読み取り"
                    ),
                ),
                nfcpy_python: format!(
                    r#"from smartcard.System import readers

TARGET_AID = [{aid_rust}]
TARGET_FID = [0x{fid_hi:02X}, 0x{fid_lo:02X}]

conn = readers()[0].createConnection()
conn.connect()
conn.transmit([0x00, 0xA4, 0x04, 0x00, len(TARGET_AID), *TARGET_AID, 0x00])
conn.transmit([0x00, 0xA4, 0x00, 0x0C, 0x02, *TARGET_FID])
data, sw1, sw2 = conn.transmit([0x00, 0xB0, ({offset} >> 8) & 0xFF, {offset} & 0xFF, {length}])
print(bytes(data).hex(" ").upper())"#
                ),
            }
        }

        RawReadTarget::TypeAPage { page } => CodeComparison {
            nfctap_rust: format!(
                r#"use nfctap::prelude::*;

const TARGET_PAGE: u16 = 0x{page:02X}; // {c_pg}
const PAGE_BYTES: usize = 4;

fn main() -> Result<(), nfctap::Error> {{
    for card in Watcher::start()?.cards() {{
        if let Card::TypeAMemory(mut tag) = card? {{
            // {c_read}
            let data = tag.read_blocks(TARGET_PAGE, PAGE_BYTES)?;
            println!("Page 0x{{TARGET_PAGE:02X}}: {{data:02X?}}");
        }}
    }}
    Ok(())
}}"#,
                c_pg = lang.t("4-byte page address", "4バイト単位のページ番号"),
                c_read = lang.t(
                    "Read 4 bytes from the selected page via PC/SC Part 3",
                    "PC/SC Part 3 経由で指定ページ（4バイト）を読み取り"
                ),
            ),
            nfcpy_python: format!(
                r#"import time, nfc

TARGET_PAGE = 0x{page:02X}

def on_connect(tag):
    data = tag.read(TARGET_PAGE)[:4]
    print(f"Page 0x{{TARGET_PAGE:02X}}: {{data.hex(' ').upper()}}")
    return True

while True:
    try:
        with nfc.ContactlessFrontend("usb") as clf:
            clf.connect(rdwr={{"on-connect": on_connect}})
    except Exception:
        time.sleep(1)"#
            ),
        },

        RawReadTarget::TypeANdef => CodeComparison {
            nfctap_rust: format!(
                r#"use nfctap::prelude::*;

fn main() -> Result<(), nfctap::Error> {{
    for card in Watcher::start()?.cards() {{
        if let Card::TypeAMemory(mut tag) = card? {{
            // {c_read}
            let ndef = tag.read_ndef()?;
            println!("NDEF ({{}} B): {{ndef:02X?}}", ndef.len());
        }}
    }}
    Ok(())
}}"#,
                c_read = lang.t(
                    "Read NDEF message payload from Type 2 tag",
                    "Type 2 タグから NDEF メッセージを読み取り"
                ),
            ),
            nfcpy_python: r#"import time, nfc

def on_connect(tag):
    if tag.ndef:
        print(tag.ndef.octets.hex(" ").upper())
    return True

while True:
    try:
        with nfc.ContactlessFrontend("usb") as clf:
            clf.connect(rdwr={"on-connect": on_connect})
    except Exception:
        time.sleep(1)"#
                .into(),
        },

        RawReadTarget::Iso15693Block { block } => {
            let p1 = (block & 0xFF) as u8;
            let p2 = (block >> 8) as u8;
            CodeComparison {
                nfctap_rust: format!(
                    r#"use nfctap::prelude::*;

const TARGET_BLOCK: u16 = 0x{block:02X}; // {c_blk}

fn main() -> Result<(), nfctap::Error> {{
    for card in Watcher::start()?.cards() {{
        if let Card::Type5(mut tag) = card? {{
            // {c_read}
            println!("Block 0x{{TARGET_BLOCK:02X}}: {{:02X?}}", tag.read_block(TARGET_BLOCK, 4)?);
        }}
    }}
    Ok(())
}}"#,
                    c_blk = lang.t("ISO 15693 block index", "ISO 15693 ブロック番号"),
                    c_read = lang.t(
                        "Read selected ISO 15693 block (auto-detects reader P1/P2 dialect)",
                        "指定した ISO 15693 ブロックを読み取り（P1/P2 方言自動吸収）"
                    ),
                ),
                nfcpy_python: format!(
                    r#"from smartcard.System import readers

conn = readers()[0].createConnection()
conn.connect()
data, sw1, sw2 = conn.transmit([0xFF, 0xB0, 0x{p1:02X}, 0x{p2:02X}, 0x04])
print("Block 0x{block:02X}:", bytes(data).hex(" ").upper())"#
                ),
            }
        }
    }
}

#[derive(Default)]
struct TypeFSystemPlan {
    plain_services: BTreeMap<u16, BTreeSet<u16>>,
    auth_services: BTreeSet<u16>,
}

/// Generates minimal `nfctap` + `nfcpy` code reading one or more clicked register-map rows,
/// automatically grouping blocks by System Code / Service Code / AID (English comments).
pub fn generate_targeted_code_multi(targets: &[RawReadTarget]) -> CodeComparison {
    generate_targeted_code_multi_with_lang(targets, CodeLang::En)
}

/// Generates minimal `nfctap` + `nfcpy` code for one or more rows with localized comments.
pub fn generate_targeted_code_multi_with_lang(
    targets: &[RawReadTarget],
    lang: CodeLang,
) -> CodeComparison {
    if targets.len() == 1 {
        return generate_targeted_code_with_lang(&targets[0], lang);
    }

    // 1. Type F multi-target grouping
    let mut type_f_systems: BTreeMap<u16, TypeFSystemPlan> = BTreeMap::new();
    for t in targets {
        match t {
            RawReadTarget::TypeFBlock {
                system_code,
                service_code,
                block,
            } => {
                type_f_systems
                    .entry(*system_code)
                    .or_default()
                    .plain_services
                    .entry(*service_code)
                    .or_default()
                    .insert(*block);
            }
            RawReadTarget::TypeFPlainService {
                system_code,
                service_code,
            } => {
                type_f_systems
                    .entry(*system_code)
                    .or_default()
                    .plain_services
                    .entry(*service_code)
                    .or_default()
                    .insert(0);
            }
            RawReadTarget::TypeFAuthService {
                system_code,
                service_code,
            } => {
                type_f_systems
                    .entry(*system_code)
                    .or_default()
                    .auth_services
                    .insert(*service_code);
            }
            _ => {}
        }
    }
    if !type_f_systems.is_empty() {
        return build_multi_type_f_code(&type_f_systems, lang);
    }

    // 2. ISO/IEC 7816-4 multi-target grouping
    let has_iso = targets.iter().any(|t| {
        matches!(
            t,
            RawReadTarget::Iso7816SelectAid { .. }
                | RawReadTarget::Iso7816Record { .. }
                | RawReadTarget::Iso7816Binary { .. }
        )
    });
    if has_iso {
        return build_multi_iso7816_code(targets, lang);
    }

    // 3. ISO/IEC 15693 (Type 5) multi-block grouping
    let mut iso15693_blocks = BTreeSet::new();
    for t in targets {
        if let RawReadTarget::Iso15693Block { block } = t {
            iso15693_blocks.insert(*block);
        }
    }
    if !iso15693_blocks.is_empty() {
        return build_multi_iso15693_code(&iso15693_blocks, lang);
    }

    // 4. Type A Memory multi-target grouping
    let mut pages = BTreeSet::new();
    let mut read_ndef = false;
    for t in targets {
        match t {
            RawReadTarget::TypeAPage { page } => {
                pages.insert(*page);
            }
            RawReadTarget::TypeANdef => {
                read_ndef = true;
            }
            _ => {}
        }
    }
    build_multi_type_a_code(&pages, read_ndef, lang)
}

fn build_multi_type_f_code(
    systems: &BTreeMap<u16, TypeFSystemPlan>,
    lang: CodeLang,
) -> CodeComparison {
    let mut rust_consts = Vec::new();
    let mut rust_body = Vec::new();
    let mut py_consts = Vec::new();
    let mut py_body = Vec::new();

    // Fast path: single system, no auth services -> one-shot `f.read_blocks` or `f.read_services`
    let single_oneshot = systems.len() == 1
        && systems
            .values()
            .next()
            .is_some_and(|p| p.auth_services.is_empty() && !p.plain_services.is_empty());

    if single_oneshot {
        let (&sc, plan) = systems.iter().next().unwrap();
        rust_consts.push(format!(
            "const SYSTEM_CODE: u16 = 0x{sc:04X}; // {}",
            lang.t("Target FeliCa system", "対象のシステムコード")
        ));

        if plan.plain_services.len() == 1 {
            let (&svc, blocks) = plan.plain_services.iter().next().unwrap();
            let blk_list = blocks
                .iter()
                .map(|b| b.to_string())
                .collect::<Vec<_>>()
                .join(", ");

            rust_consts.push(format!(
                "const SERVICE: u16 = 0x{svc:04X}; // {}",
                lang.t("Service code (plaintext)", "対象のサービスコード（平文）")
            ));
            rust_consts.push(format!(
                "const BLOCKS: &[u16] = &[{blk_list}]; // {}",
                lang.t(
                    "Non-contiguous indices OK",
                    "飛び飛びのブロック番号も指定可能"
                )
            ));
            rust_body.push(format!(
                "            // {}",
                lang.t(
                    "Read selected blocks in one call (auto-chunked if > 4 blocks)",
                    "選択ブロックを一括読み取り（5ブロック以上は自動で分割送信）"
                )
            ));
            rust_body.push(
                "            let data = f.read_blocks(SYSTEM_CODE, SERVICE, BLOCKS)?;".to_string(),
            );
            rust_body.push("            for (idx, blk) in BLOCKS.iter().zip(&data) {".to_string());
            rust_body.push(format!(
                "                println!(\"0x{svc:04X} Block {{idx:02}}: {{blk:02X?}}\");"
            ));
            rust_body.push("            }".to_string());

            py_consts.push(format!("SERVICE = 0x{svc:04X}"));
            py_consts.push(format!("BLOCKS = [{blk_list}]"));
            py_body
                .push("    sc = nfc.tag.tt3.ServiceCode(SERVICE >> 6, SERVICE & 0x3F)".to_string());
            py_body.push(
                "    bcs = [nfc.tag.tt3.BlockCode(b, service=0) for b in BLOCKS]".to_string(),
            );
            py_body.push("    raw = tag.read_without_encryption([sc], bcs)".to_string());
            py_body.push(format!(
                "    for i, b in enumerate(BLOCKS): print(f\"0x{svc:04X} Block {{b:02}}: {{raw[i*16:(i+1)*16].hex(' ').upper()}}\")"
            ));
        } else {
            let mut entries = Vec::new();
            let mut py_scs = Vec::new();
            let mut py_bcs = Vec::new();

            for (svc_idx, (&svc, blocks)) in plan.plain_services.iter().enumerate() {
                let blk_list = blocks
                    .iter()
                    .map(|b| b.to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                entries.push(format!("    (0x{svc:04X}, &[{blk_list}]),"));

                let svc_const = format!("SERVICE_{svc_idx}");
                let blk_const = format!("BLOCKS_{svc_idx}");
                py_consts.push(format!("{svc_const} = 0x{svc:04X}"));
                py_consts.push(format!("{blk_const} = [{blk_list}]"));
                py_scs.push(format!(
                    "nfc.tag.tt3.ServiceCode({svc_const} >> 6, {svc_const} & 0x3F)"
                ));
                py_bcs.push(format!(
                    "*[nfc.tag.tt3.BlockCode(b, service={svc_idx}) for b in {blk_const}]"
                ));
            }
            rust_consts.push(format!(
                "// {}\nconst READS: &[(u16, &[u16])] = &[\n{}\n];",
                lang.t(
                    "List of (service_code, &[block_indices]) to read together",
                    "一括読み取りする (サービスコード, &[ブロック番号]) の一覧"
                ),
                entries.join("\n")
            ));
            rust_body.push(format!(
                "            // {}",
                lang.t(
                    "Read multiple services in a single JIS X 6319-4 Read command",
                    "複数サービスを1回の Read コマンドで一括読み取り"
                )
            ));
            rust_body
                .push("            let data = f.read_services(SYSTEM_CODE, READS)?;".to_string());
            rust_body.push("            for (i, blk) in data.iter().enumerate() {".to_string());
            rust_body.push("                println!(\"Block #{i:02}: {blk:02X?}\");".to_string());
            rust_body.push("            }".to_string());

            py_body.push(format!("    scs = [{}]", py_scs.join(", ")));
            py_body.push(format!("    bcs = [{}]", py_bcs.join(", ")));
            py_body.push("    raw = tag.read_without_encryption(scs, bcs)".to_string());
            py_body.push(
                "    for i in range(len(bcs)): print(f\"Block #{i:02}: {raw[i*16:(i+1)*16].hex(' ').upper()}\")"
                    .to_string(),
            );
        }

        return CodeComparison {
            nfctap_rust: format!(
                r#"use nfctap::prelude::*;

{}

fn main() -> Result<(), nfctap::Error> {{
    // {c_watch}
    for card in Watcher::start()?.cards() {{
        if let Card::TypeF(mut f) = card? {{
{}
        }}
    }}
    Ok(())
}}"#,
                rust_consts.join("\n"),
                rust_body.join("\n"),
                c_watch = lang.t(
                    "Watch all PC/SC readers automatically",
                    "PC/SCリーダーを自動監視"
                ),
            ),
            nfcpy_python: format!(
                r#"import time, nfc

{}

def on_connect(tag):
{}
    return True

while True:
    try:
        with nfc.ContactlessFrontend("usb") as clf:
            clf.connect(rdwr={{"targets": ["212F"], "on-connect": on_connect}})
    except Exception:
        time.sleep(1)"#,
                py_consts.join("\n"),
                py_body.join("\n"),
            ),
        };
    }

    for (sys_idx, (&sc, plan)) in systems.iter().enumerate() {
        let plain_svcs = &plan.plain_services;
        let auth_svcs = &plan.auth_services;
        let sys_name = if systems.len() == 1 {
            "SYSTEM_CODE".to_string()
        } else {
            format!("SYSTEM_{sys_idx}")
        };
        rust_consts.push(format!(
            "const {sys_name}: u16 = 0x{sc:04X}; // {}",
            lang.t("Target FeliCa system", "対象のシステムコード")
        ));
        if sys_idx == 0 {
            rust_body.push(format!("            let mut s = f.session({sys_name})?;"));
        } else {
            rust_body.push(format!("            s.poll_system({sys_name})?;"));
        }

        let total_plain = plain_svcs.len();
        if total_plain == 1 {
            let (&svc, blocks) = plain_svcs.iter().next().unwrap();
            let suffix = if systems.len() == 1 {
                String::new()
            } else {
                format!("_{sys_idx}")
            };
            let svc_const = format!("SERVICE{suffix}");
            let blk_const = format!("BLOCKS{suffix}");
            let blk_list = blocks
                .iter()
                .map(|b| b.to_string())
                .collect::<Vec<_>>()
                .join(", ");

            rust_consts.push(format!(
                "const {svc_const}: u16 = 0x{svc:04X}; // {}",
                lang.t("Service code (plaintext)", "対象のサービスコード（平文）")
            ));
            rust_consts.push(format!(
                "const {blk_const}: &[u16] = &[{blk_list}]; // {}",
                lang.t(
                    "Non-contiguous indices OK",
                    "飛び飛びのブロック番号も指定可能"
                )
            ));
            rust_body.push(format!(
                "            // {}",
                lang.t(
                    "Read selected blocks in one call (auto-chunked if > 4 blocks)",
                    "選択ブロックを一括読み取り（5ブロック以上は自動で分割送信）"
                )
            ));
            rust_body.push(format!(
                "            let data = s.read_blocks({svc_const}, {blk_const})?;"
            ));
            rust_body.push(format!(
                "            for (idx, blk) in {blk_const}.iter().zip(&data) {{"
            ));
            rust_body.push(format!(
                "                println!(\"0x{svc:04X} Block {{idx:02}}: {{blk:02X?}}\");"
            ));
            rust_body.push("            }".to_string());

            py_consts.push(format!("{svc_const} = 0x{svc:04X}"));
            py_consts.push(format!("{blk_const} = [{blk_list}]"));
            py_body.push(format!(
                "    sc = nfc.tag.tt3.ServiceCode({svc_const} >> 6, {svc_const} & 0x3F)"
            ));
            py_body.push(format!(
                "    bcs = [nfc.tag.tt3.BlockCode(b, service=0) for b in {blk_const}]"
            ));
            py_body.push("    raw = tag.read_without_encryption([sc], bcs)".to_string());
            py_body.push(format!(
                "    for i, b in enumerate({blk_const}): print(f\"0x{svc:04X} Block {{b:02}}: {{raw[i*16:(i+1)*16].hex(' ').upper()}}\")"
            ));
        } else if total_plain > 1 {
            let reads_const = if systems.len() == 1 {
                "READS".to_string()
            } else {
                format!("READS_{sys_idx}")
            };
            let mut entries = Vec::new();
            let mut py_scs = Vec::new();
            let mut py_bcs = Vec::new();

            for (svc_idx, (&svc, blocks)) in plain_svcs.iter().enumerate() {
                let suffix = if systems.len() == 1 {
                    format!("_{svc_idx}")
                } else {
                    format!("_{sys_idx}_{svc_idx}")
                };
                let svc_const = format!("SERVICE{suffix}");
                let blk_const = format!("BLOCKS{suffix}");
                let blk_list = blocks
                    .iter()
                    .map(|b| b.to_string())
                    .collect::<Vec<_>>()
                    .join(", ");

                entries.push(format!("    (0x{svc:04X}, &[{blk_list}]),"));
                py_consts.push(format!("{svc_const} = 0x{svc:04X}"));
                py_consts.push(format!("{blk_const} = [{blk_list}]"));
                py_scs.push(format!(
                    "nfc.tag.tt3.ServiceCode({svc_const} >> 6, {svc_const} & 0x3F)"
                ));
                py_bcs.push(format!(
                    "*[nfc.tag.tt3.BlockCode(b, service={svc_idx}) for b in {blk_const}]"
                ));
            }
            rust_consts.push(format!(
                "// {}\nconst {reads_const}: &[(u16, &[u16])] = &[\n{}\n];",
                lang.t(
                    "List of (service_code, &[block_indices]) to read together",
                    "一括読み取りする (サービスコード, &[ブロック番号]) の一覧"
                ),
                entries.join("\n")
            ));
            rust_body.push(format!(
                "            // {}",
                lang.t(
                    "Read multiple services in a single JIS X 6319-4 Read command",
                    "複数サービスを1回の Read コマンドで一括読み取り"
                )
            ));
            rust_body.push(format!(
                "            let data = s.read_services({reads_const})?;"
            ));
            rust_body.push("            for (i, blk) in data.iter().enumerate() {".to_string());
            rust_body.push("                println!(\"Block #{i:02}: {blk:02X?}\");".to_string());
            rust_body.push("            }".to_string());

            py_body.push(format!("    scs = [{}]", py_scs.join(", ")));
            py_body.push(format!("    bcs = [{}]", py_bcs.join(", ")));
            py_body.push("    raw = tag.read_without_encryption(scs, bcs)".to_string());
            py_body.push(
                "    for i in range(len(bcs)): print(f\"Block #{i:02}: {raw[i*16:(i+1)*16].hex(' ').upper()}\")"
                    .to_string(),
            );
        }

        if !auth_svcs.is_empty() {
            let auth_const = if systems.len() == 1 {
                "AUTH_SERVICES".to_string()
            } else {
                format!("AUTH_SERVICES_{sys_idx}")
            };
            let auth_list = auth_svcs
                .iter()
                .map(|s| format!("0x{s:04X}"))
                .collect::<Vec<_>>()
                .join(", ");
            rust_consts.push(format!("const {auth_const}: &[u16] = &[{auth_list}];"));
            rust_body.push(format!(
                "            // {}",
                lang.t(
                    "Encrypted services: read-only key version probe",
                    "暗号サービスは読み取り専用で鍵バージョンのみ確認"
                )
            ));
            rust_body.push(format!(
                "            let vers = s.exists_services({auth_const})?;"
            ));
            rust_body.push(format!(
                "            println!(\"Auth service versions (0x{sc:04X}): {{vers:?}}\");"
            ));

            py_consts.push(format!("{auth_const} = [{auth_list}]"));
            py_body.push(format!(
                "    auth_scs = [nfc.tag.tt3.ServiceCode(x >> 6, x & 0x3F) for x in {auth_const}]"
            ));
            py_body.push(
                "    print(\"Auth service versions:\", tag.request_service(auth_scs))".to_string(),
            );
        }
    }

    CodeComparison {
        nfctap_rust: format!(
            r#"use nfctap::prelude::*;

{}

fn main() -> Result<(), nfctap::Error> {{
    // {c_watch}
    for card in Watcher::start()?.cards() {{
        if let Card::TypeF(mut f) = card? {{
{}
        }}
    }}
    Ok(())
}}"#,
            rust_consts.join("\n"),
            rust_body.join("\n"),
            c_watch = lang.t(
                "Watch all PC/SC readers automatically",
                "PC/SCリーダーを自動監視"
            ),
        ),
        nfcpy_python: format!(
            r#"import time, nfc

{}

def on_connect(tag):
{}
    return True

while True:
    try:
        with nfc.ContactlessFrontend("usb") as clf:
            clf.connect(rdwr={{"targets": ["212F"], "on-connect": on_connect}})
    except Exception:
        time.sleep(1)"#,
            py_consts.join("\n"),
            py_body.join("\n"),
        ),
    }
}

fn build_multi_iso7816_code(targets: &[RawReadTarget], lang: CodeLang) -> CodeComparison {
    let mut rust_consts = Vec::new();
    let mut rust_body = Vec::new();
    let mut py_consts = Vec::new();
    let mut py_body = Vec::new();
    let mut aid_names: Vec<(Vec<u8>, String)> = Vec::new();
    let mut last_selected_aid: Option<&[u8]> = None;

    let mut ensure_aid_const = |aid: &[u8], comment: Option<&str>| -> String {
        if let Some((_, existing)) = aid_names.iter().find(|(a, _)| a.as_slice() == aid) {
            return existing.clone();
        }
        let name = format!("AID_{}", aid_names.len());
        let arr = bytes_to_rust_array(aid);
        let const_line = match comment {
            Some(c) => format!("const {name}: &[u8] = &[{arr}]; // {c}"),
            None => format!("const {name}: &[u8] = &[{arr}];"),
        };
        rust_consts.push(const_line);
        py_consts.push(format!("{name} = [{arr}]"));
        aid_names.push((aid.to_vec(), name.clone()));
        name
    };

    rust_body.push(format!(
        "            // {}",
        lang.t(
            "Select AID when switching applications, then read each selected record / file",
            "アプリ切替時に AID を選択し、指定された各レコード・ファイルを順次読み取り"
        )
    ));

    for (idx, t) in targets.iter().enumerate() {
        match t {
            RawReadTarget::Iso7816SelectAid { label, aid } => {
                let aid_name = ensure_aid_const(aid, Some(label));
                rust_body.push(format!(
                    "            let fci_{idx} = iso.select_aid_with_fci({aid_name})?;"
                ));
                rust_body.push(format!(
                    "            println!(\"{label}: {{fci_{idx}:02X?}}\");"
                ));
                py_body.push(format!(
                    "data, sw1, sw2 = conn.transmit([0x00, 0xA4, 0x04, 0x00, len({aid_name}), *{aid_name}, 0x00])"
                ));
                py_body.push(format!("print(\"{label}:\", bytes(data).hex(' ').upper())"));
                last_selected_aid = Some(aid.as_slice());
            }
            RawReadTarget::Iso7816Record {
                aid,
                sfi,
                record_no,
            } => {
                if last_selected_aid != Some(aid.as_slice()) {
                    let name = ensure_aid_const(aid, None);
                    rust_body.push(format!("            iso.select_aid_with_fci({name})?;"));
                    py_body.push(format!(
                        "conn.transmit([0x00, 0xA4, 0x04, 0x00, len({name}), *{name}, 0x00])"
                    ));
                    last_selected_aid = Some(aid.as_slice());
                }
                rust_body.push(format!(
                    "            let rec_{idx} = iso.read_record(0x{sfi:02X}, {record_no})?;"
                ));
                rust_body.push(format!(
                    "            println!(\"SFI 0x{sfi:02X} #{record_no}: {{rec_{idx}:02X?}}\");"
                ));
                py_body.push(format!(
                    "data, sw1, sw2 = conn.transmit([0x00, 0xB2, {record_no}, (0x{sfi:02X} << 3) | 0x04, 0x00])"
                ));
                py_body.push(format!(
                    "print(\"SFI 0x{sfi:02X} #{record_no}:\", bytes(data).hex(' ').upper())"
                ));
            }
            RawReadTarget::Iso7816Binary {
                aid,
                fid,
                offset,
                length,
            } => {
                if last_selected_aid != Some(aid.as_slice()) {
                    let name = ensure_aid_const(aid, None);
                    rust_body.push(format!("            iso.select_aid_with_fci({name})?;"));
                    py_body.push(format!(
                        "conn.transmit([0x00, 0xA4, 0x04, 0x00, len({name}), *{name}, 0x00])"
                    ));
                    last_selected_aid = Some(aid.as_slice());
                }
                let hi = (fid >> 8) as u8;
                let lo = (fid & 0xFF) as u8;
                rust_body.push(format!(
                    "            iso.transmit(&CommandApdu::new(0x00, 0xA4, 0x00, 0x0C).with_data(&[0x{hi:02X}, 0x{lo:02X}]))?;"
                ));
                rust_body.push(format!(
                    "            let bin_{idx} = iso.read_binary({offset}, {length})?;"
                ));
                rust_body.push(format!(
                    "            println!(\"EF 0x{fid:04X}: {{bin_{idx}:02X?}}\");"
                ));
                py_body.push(format!(
                    "conn.transmit([0x00, 0xA4, 0x00, 0x0C, 0x02, 0x{hi:02X}, 0x{lo:02X}])"
                ));
                py_body.push(format!(
                    "data, sw1, sw2 = conn.transmit([0x00, 0xB0, ({offset} >> 8) & 0xFF, {offset} & 0xFF, {length}])"
                ));
                py_body.push(format!(
                    "print(\"EF 0x{fid:04X}:\", bytes(data).hex(' ').upper())"
                ));
            }
            _ => {}
        }
    }

    CodeComparison {
        nfctap_rust: format!(
            r#"use nfctap::prelude::*;

{}

fn main() -> Result<(), nfctap::Error> {{
    for card in Watcher::start()?.cards() {{
        if let Card::Iso7816(mut iso) = card? {{
{}
        }}
    }}
    Ok(())
}}"#,
            rust_consts.join("\n"),
            rust_body.join("\n"),
        ),
        nfcpy_python: format!(
            r#"from smartcard.System import readers

{}

conn = readers()[0].createConnection()
conn.connect()
{}"#,
            py_consts.join("\n"),
            py_body.join("\n"),
        ),
    }
}

fn build_multi_iso15693_code(blocks: &BTreeSet<u16>, lang: CodeLang) -> CodeComparison {
    let list = blocks
        .iter()
        .map(|b| format!("0x{b:02X}"))
        .collect::<Vec<_>>()
        .join(", ");
    CodeComparison {
        nfctap_rust: format!(
            r#"use nfctap::prelude::*;

const TARGET_BLOCKS: &[u16] = &[{list}];

fn main() -> Result<(), nfctap::Error> {{
    for card in Watcher::start()?.cards() {{
        if let Card::Type5(mut tag) = card? {{
            // {c_read}
            for &blk in TARGET_BLOCKS {{
                println!("Block 0x{{blk:02X}}: {{:02X?}}", tag.read_block(blk, 4)?);
            }}
        }}
    }}
    Ok(())
}}"#,
            c_read = lang.t(
                "Read each selected ISO 15693 block (auto-detects reader P1/P2 dialect)",
                "選択した ISO 15693 各ブロックを読み取り（P1/P2 方言自動吸収）"
            ),
        ),
        nfcpy_python: format!(
            r#"from smartcard.System import readers

TARGET_BLOCKS = [{list}]
conn = readers()[0].createConnection()
conn.connect()
for blk in TARGET_BLOCKS:
    data, sw1, sw2 = conn.transmit([0xFF, 0xB0, blk & 0xFF, (blk >> 8) & 0xFF, 0x04])
    print(f"Block 0x{{blk:02X}}:", bytes(data).hex(" ").upper())"#
        ),
    }
}

fn build_multi_type_a_code(
    pages: &BTreeSet<u16>,
    read_ndef: bool,
    lang: CodeLang,
) -> CodeComparison {
    let mut rust_consts = Vec::new();
    let mut rust_body = Vec::new();
    let mut py_consts = Vec::new();
    let mut py_body = Vec::new();

    if read_ndef {
        rust_body.push(format!(
            "            // {}",
            lang.t("Read NDEF message payload", "NDEF メッセージを読み取り")
        ));
        rust_body.push("            let ndef = tag.read_ndef()?;".to_string());
        rust_body
            .push("            println!(\"NDEF ({} B): {ndef:02X?}\", ndef.len());".to_string());
        py_body.push(
            "    if tag.ndef: print(\"NDEF:\", tag.ndef.octets.hex(' ').upper())".to_string(),
        );
    }

    if !pages.is_empty() {
        let list = pages
            .iter()
            .map(|p| format!("0x{p:02X}"))
            .collect::<Vec<_>>()
            .join(", ");
        rust_consts.push(format!("const TARGET_PAGES: &[u16] = &[{list}];"));
        rust_consts.push("const PAGE_BYTES: usize = 4;".to_string());
        rust_body.push(format!(
            "            // {}",
            lang.t(
                "Read each selected 4-byte page",
                "選択した各ページ（4バイト単位）を読み取り"
            )
        ));
        rust_body.push("            for &page in TARGET_PAGES {".to_string());
        rust_body
            .push("                let data = tag.read_blocks(page, PAGE_BYTES)?;".to_string());
        rust_body.push("                println!(\"Page 0x{page:02X}: {data:02X?}\");".to_string());
        rust_body.push("            }".to_string());

        py_consts.push(format!("TARGET_PAGES = [{list}]"));
        py_body.push("    for p in TARGET_PAGES:".to_string());
        py_body.push(
            "        print(f\"Page 0x{p:02X}:\", tag.read(p)[:4].hex(' ').upper())".to_string(),
        );
    }

    let const_block = if rust_consts.is_empty() {
        String::new()
    } else {
        format!("\n{}\n", rust_consts.join("\n"))
    };
    let py_const_block = if py_consts.is_empty() {
        String::new()
    } else {
        format!("\n{}\n", py_consts.join("\n"))
    };

    CodeComparison {
        nfctap_rust: format!(
            r#"use nfctap::prelude::*;
{const_block}
fn main() -> Result<(), nfctap::Error> {{
    for card in Watcher::start()?.cards() {{
        if let Card::TypeAMemory(mut tag) = card? {{
{}
        }}
    }}
    Ok(())
}}"#,
            rust_body.join("\n")
        ),
        nfcpy_python: format!(
            r#"import time, nfc
{py_const_block}
def on_connect(tag):
{}
    return True

while True:
    try:
        with nfc.ContactlessFrontend("usb") as clf:
            clf.connect(rdwr={{"on-connect": on_connect}})
    except Exception:
        time.sleep(1)"#,
            py_body.join("\n")
        ),
    }
}

fn hex_to_rust_array(hex: &str) -> String {
    hex.split_whitespace()
        .map(|b| format!("0x{b}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn bytes_to_rust_array(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("0x{b:02X}"))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_targeted_type_f_block_code() {
        let code = generate_targeted_code(&RawReadTarget::TypeFBlock {
            system_code: 0x0003,
            service_code: 0x090F,
            block: 2,
        });
        assert!(code.nfctap_rust.contains("0x0003"));
        assert!(code.nfctap_rust.contains("0x090F"));
        assert!(code.nfctap_rust.contains("TARGET_BLOCK: u16 = 2"));
        assert!(code.nfcpy_python.contains("TARGET_BLOCK = 2"));
    }

    #[test]
    fn groups_multiple_type_f_blocks_into_single_read() {
        let code = generate_targeted_code_multi(&[
            RawReadTarget::TypeFBlock {
                system_code: 0x0003,
                service_code: 0x090F,
                block: 2,
            },
            RawReadTarget::TypeFBlock {
                system_code: 0x0003,
                service_code: 0x090F,
                block: 0,
            },
            RawReadTarget::TypeFAuthService {
                system_code: 0x0003,
                service_code: 0x0088,
            },
        ]);
        assert!(code.nfctap_rust.contains("const BLOCKS: &[u16] = &[0, 2];"));
        assert!(
            code.nfctap_rust
                .contains("const AUTH_SERVICES: &[u16] = &[0x0088];")
        );
        assert!(code.nfcpy_python.contains("BLOCKS = [0, 2]"));
    }

    #[test]
    fn batches_multiple_type_f_services_into_single_read_batch() {
        let code = generate_targeted_code_multi(&[
            RawReadTarget::TypeFBlock {
                system_code: 0x0003,
                service_code: 0x090F,
                block: 0,
            },
            RawReadTarget::TypeFBlock {
                system_code: 0x0003,
                service_code: 0x008B,
                block: 0,
            },
        ]);
        assert!(
            code.nfctap_rust
                .contains("f.read_services(SYSTEM_CODE, READS)?")
        );
        assert!(code.nfctap_rust.contains("(0x008B, &[0]),"));
        assert!(code.nfctap_rust.contains("(0x090F, &[0]),"));
    }

    #[test]
    fn reselects_iso7816_aid_when_switching_back() {
        let aid_a = vec![0xA0, 0x00, 0x01];
        let aid_b = vec![0xA0, 0x00, 0x02];
        let code = generate_targeted_code_multi(&[
            RawReadTarget::Iso7816Record {
                aid: aid_a.clone(),
                sfi: 1,
                record_no: 1,
            },
            RawReadTarget::Iso7816Record {
                aid: aid_b,
                sfi: 1,
                record_no: 1,
            },
            RawReadTarget::Iso7816Record {
                aid: aid_a,
                sfi: 2,
                record_no: 1,
            },
        ]);
        assert_eq!(
            code.nfctap_rust
                .matches("select_aid_with_fci(AID_0)")
                .count(),
            2
        );
        assert_eq!(
            code.nfctap_rust
                .matches("select_aid_with_fci(AID_1)")
                .count(),
            1
        );
    }

    #[test]
    fn generates_protocol_specific_generic_code() {
        let iso_card = CardProfile::Generic(crate::model::GenericCard {
            protocol: ProtocolFamily::Iso7816,
            title: "ISO/IEC 7816-4 Smart Card".into(),
            matched_profile: None,
            uid_or_idm_hex: "CA 32 1E 06".into(),
            system_codes: Vec::new(),
            extracted_fields: Vec::new(),
        });
        let code = generate_code_comparison(&iso_card);
        assert!(code.nfctap_rust.contains("Card::Iso7816(mut iso)"));
        assert!(!code.nfctap_rust.contains("Card::TypeF"));
    }
}
