use nfctap_cards::{NdefWriteOutcome, RawNote, RawRowDetail};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Locale {
    En,
    Ja,
}

impl Locale {
    pub fn toggle(self) -> Self {
        match self {
            Self::En => Self::Ja,
            Self::Ja => Self::En,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::En => "EN",
            Self::Ja => "日本語",
        }
    }

    pub fn t<'a>(self, en: &'a str, ja: &'a str) -> &'a str {
        match self {
            Self::En => en,
            Self::Ja => ja,
        }
    }

    pub fn raw_detail(self, detail: &RawRowDetail) -> String {
        match detail {
            RawRowDetail::Text(s) => s.clone(),
            RawRowDetail::Note(note) => self.raw_note(note),
        }
    }

    pub fn raw_note(self, note: &RawNote) -> String {
        match note {
            RawNote::AuthRequiredReadOnly => self
                .t(
                    "Encrypted / authentication required (read-only mode)",
                    "暗号・相互認証が必要（読み取り専用モードのためスキップ）",
                )
                .to_string(),
            RawNote::PlainServiceNotQueried => self
                .t(
                    "Plaintext service not queried by decoder",
                    "デコーダ対象外の平文サービス（クリックで読み取りコード生成可）",
                )
                .to_string(),
            RawNote::SearchServiceUnsupported => self
                .t(
                    "Service enumeration (0x0A) not supported — encrypted areas cannot be listed",
                    "サービス一覧取得 (0x0A) 非対応のため暗号領域を列挙できません",
                )
                .to_string(),
            RawNote::SecondarySystemNotQueried => self
                .t(
                    "Secondary system not queried by primary decoder",
                    "メインデコーダ対象外の副システム",
                )
                .to_string(),
            RawNote::SystemPollFailed => self
                .t(
                    "Poll failed for this system code",
                    "このシステムコードのポーリングに失敗しました",
                )
                .to_string(),
            RawNote::PlainReadEmpty => self
                .t(
                    "Plain read failed or 0 blocks",
                    "平文読み取り失敗、またはブロック数 0",
                )
                .to_string(),
            RawNote::EmvRecordRedacted => self
                .t(
                    "Raw record redacted to protect PAN / Track 2",
                    "カード番号 (PAN / Track 2) 保護のため生データを非表示",
                )
                .to_string(),
            RawNote::EmvAccessDenied => self
                .t(
                    "Access denied / authentication required",
                    "アクセス拒否、または認証が必要",
                )
                .to_string(),
            RawNote::EmvGpoDeclined => self
                .t(
                    "Card declined read-only GPO without terminal challenge",
                    "端末認証なしの読み取り専用 GPO をカードが拒否しました",
                )
                .to_string(),
            RawNote::EmvSelectFailed(aid) => match self {
                Self::En => format!("SELECT {aid} failed or access restricted"),
                Self::Ja => format!("SELECT {aid} に失敗、またはアクセス制限あり"),
            },
            RawNote::EmvPinNeverSent => self
                .t(
                    "Read-only mode (VERIFY / GENERATE AC never sent)",
                    "読み取り専用モード（PIN送信・決済コマンドは一切実行しません）",
                )
                .to_string(),
            RawNote::OtherFilesSkippedReadOnly => self
                .t(
                    "Other files skipped in read-only NDEF mode",
                    "読み取り専用 NDEF モードのため他のファイルはスキップ",
                )
                .to_string(),
            RawNote::CalypsoRecordUnavailable(section) => match self {
                Self::En => format!("{section} — access denied or absent"),
                Self::Ja => format!("{section} — アクセス不可または未記録"),
            },
            RawNote::CalypsoSamAuthSkipped => self
                .t(
                    "Calypso mutual authentication not performed in read-only mode",
                    "読み取り専用モードのため Calypso 相互認証はスキップ",
                )
                .to_string(),
            RawNote::IsoPublicAidNotMatched => self
                .t(
                    "EMV PPSE / Type 4 NDEF / Calypso AIDs not matched",
                    "公開 AID（EMV / Type 4 NDEF / Calypso）に一致しませんでした",
                )
                .to_string(),
            RawNote::IsoPrivateAppSkipped => self
                .t(
                    "PIN / Auth-protected apps (e.g., eID / Driver's License) skipped in read-only mode",
                    "PIN・認証が必要なアプリ（免許証・身分証等）は読み取り専用のためスキップ",
                )
                .to_string(),
            RawNote::TypeAConfigSkipped => self
                .t(
                    "Config / password / auth pages skipped (outside NDEF user area)",
                    "設定・パスワード領域は NDEF ユーザー領域外のためスキップ",
                )
                .to_string(),
            RawNote::TypeAAuthRequired => self
                .t(
                    "Read failed — authentication (MIFARE key / PWD_AUTH) required in read-only mode",
                    "読み取り失敗 — 認証（MIFARE 鍵 / PWD_AUTH）が必要",
                )
                .to_string(),
            RawNote::TypeAProtectedOrEnd => self
                .t(
                    "Password-protected, authentication required, or end of memory",
                    "パスワード保護・認証必須、またはメモリ終端",
                )
                .to_string(),
        }
    }

    pub fn ndef_write_outcome(self, outcome: &NdefWriteOutcome) -> (bool, String) {
        match outcome {
            NdefWriteOutcome::Written { bytes } => (
                true,
                match self {
                    Self::En => format!("Wrote {bytes} NDEF bytes and verified."),
                    Self::Ja => format!("{bytes} バイトの NDEF を書き込み、検証を完了しました。"),
                },
            ),
            NdefWriteOutcome::NotWritableTag => (
                false,
                self.t(
                    "Placed card is not a writable NTAG or Type 5 (ISO 15693) tag.",
                    "かざされたカードは書き込み可能な NTAG / Type 5 タグではありません。",
                )
                .to_string(),
            ),
            NdefWriteOutcome::Failed(err) => (
                false,
                match self {
                    Self::En => format!("NTAG write failed: {err}"),
                    Self::Ja => format!("NTAG 書き込みに失敗しました: {err}"),
                },
            ),
        }
    }

    pub fn octopus_note(self) -> &'static str {
        self.t(
            "Modern Octopus cards use a 50.0 HKD offset (pre-2017 legacy cards used 35.0 HKD).",
            "現行の Octopus カードは 50.0 HKD オフセットを使用します（2017年以前の旧カードは 35.0 HKD）。",
        )
    }
}
