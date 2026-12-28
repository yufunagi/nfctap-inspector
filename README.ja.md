# nfctap Inspector

[English](./README.md) | 日本語

[![CI](https://github.com/yufunagi/nfctap-inspector/actions/workflows/ci.yml/badge.svg)](https://github.com/yufunagi/nfctap-inspector/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-lightgrey.svg)](./LICENSE-MIT)

[`nfctap`](https://github.com/yufunagi/nfctap) をベースにしたローカル動作のデスクトップ NFC カード確認ツール。PC/SC リーダーにカードをかざすと、解析結果、ブロック/ファイル単位のレジスタマップ、コマンド単位の通信トレース、対応する Rust (`nfctap`) / Python (`nfcpy`・`pyscard`) コードを確認できます。

<!-- 公開前にデモカード画面のスクリーンショットを assets/inspector-raw.png に配置 -->
<!-- ![レジスタマップと Rust / Python コードパネル](assets/inspector-raw.png) -->

## 最短の動かし方

Windows（OS 標準の `winscard.dll` と Direct3D 11 を使用、追加依存なし）:

```powershell
cargo run -p nfctap-inspector --release
```

Linux（Ubuntu / Debian）:

```bash
sudo apt update
sudo apt install -y pkg-config libpcsclite-dev pcscd libccid \
  libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libxcb1-dev \
  libvulkan-dev libfontconfig1-dev
sudo systemctl enable --now pcscd.socket
cargo run -p nfctap-inspector --release
```

macOS（OS 標準の `PCSC.framework` と Metal を使用）:

```bash
cargo run -p nfctap-inspector --release
```

リーダーが手元にない場合も、左上の **デモ** ドロワーから 7 種類の仮想カードを読み込めます。

## アーキテクチャ

プロトコル実装と PC/SC 層は別リポジトリの [`yufunagi/nfctap`](https://github.com/yufunagi/nfctap)（`nfctap-core` / `nfctap-pcsc` / `nfctap`）にあり、このリポジトリ（`yufunagi/nfctap-inspector`）はその上に載るデスクトップクライアントです。

```mermaid
flowchart LR
    Card["NFC カード / PC/SC リーダー"] --> PCSC["OS 標準 PC/SC<br/>(WinSCard / pcscd / PCSC.framework)"]
    PCSC --> Lib["nfctap<br/>(nfctap-core + nfctap-pcsc / AsyncWatcher)"]
    Lib --> Cards["nfctap-cards<br/>(デコーダ / NDEF / コード生成)"]
    Cards --> UI["nfctap-inspector (GPUI)<br/>解析結果 / Raw / トレース / コード"]
```

## `nfcpy` からの移行

Windows で USB ドライバを差し替えずに OS 標準 PC/SC を使いたい場面や、フレーム境界の検証・リソース管理・リーダー抜き差し時の復帰を含めて長期運用・保守したい場面を想定しています。

Python API 互換ではなく、実カードの構造確認と必要な箇所だけの段階的な Rust 置き換えに使う想定です。

| 処理 | `nfcpy` / `pyscard` | `nfctap` (`0.3.1`) |
|---|---|---|
| リーダー接続 | `ContactlessFrontend("usb")`（Windows では WinUSB/Zadig が必要なことが多い） | `Watcher::start()?.cards()` / `AsyncWatcher::start()?`（OS 標準 PC/SC） |
| 1 枚だけ待機 | `clf.connect(rdwr=...)` コールバック | `Watcher::wait_for_card()?` |
| カード ID 取得（種別共通） | `tag.identifier` / `tag.idm` | `card.uid()?` |
| Type F 平文読み取り | `ServiceCode(sc >> 6, sc & 0x3F)` + `BlockCode` + `read_without_encryption` | `f.read_block(sys, svc, blk)?`、`f.read_blocks(...)`、`f.read_services(sys, &[(svc, blks), ...])?` |
| NDEF 読み取り（Type 1〜5） | `tag.ndef.records`（ISO 7816 / Type 5 は別途 `pyscard` 等） | `card.read_ndef()?` |
| 抜き差し・サービス再起動 | `while True` / `try-except` による手動再接続ループ | `Watcher` / `AsyncWatcher` 内部で自動復帰 |

## 画面構成と機能

### 中央ペイン
- `解析結果` — 残高、利用履歴（日本交通系 IC は RFC-4180 CSV コピー対応）、NDEF レコード（URI / テキスト / Wi-Fi / vCard）、EMV 公開タグ、NTAG / Type 5 向け NDEF 書き込みフォーム。
- `Raw` — 読み取ったブロック・ページ・ファイルのレジスタマップ（`R/O` / `R/W` / `AUTH` / `REDACT` / `SKIP`）。行クリック（複数選択可）で、選択箇所のみを読むコードへ右ペインが切り替わる。
- `トレース` — ATR 判定結果、選択された Type F 通信方式、コマンドごとの応答時間（ms）。

### コードパネルと表示切替
右ペインに現在のカードまたは `Raw` 選択行に対応する `nfctap` (Rust) と `nfcpy` / `pyscard` (Python) のコードを並べて表示。複数の Type F サービスを選択した場合は単一コマンドの `f.read_services(...)` を生成します。ヘッダーから表示言語（日本語 / EN、コード内コメント含む）とダーク/ライトテーマを切替可能。

### 対応カード（非認証・公知コマンドのみ）

| カテゴリ | 対象 | プロトコル | 状況 |
|---|---|---|---|
| 日本 交通系 IC | Suica / PASMO / ICOCA / PiTaPa / TOICA / manaca / Kitaca / SUGOCA / nimoca / はやかけん / SAPICA | Type F (`0x0003` / `0x865E`) | 実機確認 |
| 汎用 FeliCa / 学生証等 | 平文サービス列挙（`0x0C` / `0x0A`）、Shift-JIS / UTF-8 / ASCII 抽出、`profiles/*.json` | Type F | 実機確認 |
| NFC Forum Type 5 | ISO/IEC 15693（ICODE SLIX / ST25TV）NDEF 読み書き | Type 5 (`FF B0` / `FF D6`) | 実機確認 |
| 日本 電子マネー | 楽天Edy / nanaco / WAON | Type F (`0xFE00`) | 仕様・テストベース |
| 海外 交通系 IC | 香港 Octopus、韓国 T-money / Cashbee、シンガポール EZ-Link (CEPAS)、中国 T-Union、欧州 Calypso (Navigo 等) | Type F / ISO 7816-4 | 仕様・テストベース |
| 非接触決済（読み取り専用） | EMV Contactless（Visa / Mastercard / JCB / Amex / Discover / UnionPay） | ISO 7816-4 (`2PAY.SYS.DDF01`) | 仕様・テストベース |
| MIFARE DESFire | バージョン情報・公開 App ID 一覧 | ISO 7816-4 (`90 60` / `90 6A`, `91 AF`) | 仕様・テストベース |
| NFC Forum Type 1 / 2 / 3 / 4 | Topaz、NTAG213/215/216、MIFARE Ultralight、FeliCa Lite-S、ISO 7816 NDEF | Type A / Type F / ISO 7816-4 | 仕様・テストベース（`nfctap` 側の `vsmartcard-vpcd` E2E 含む） |

## 駅名辞書とカスタムプロファイル

- **全国駅名辞書 (`StationCode.csv`)**: 主要駅のみ内蔵。全国の駅名をオフライン解決する場合は、`StationCode.csv`（または `.tsv`、UTF-8 / Shift-JIS）を実行ファイルと同階層か `data/StationCode.csv` に配置。
- **カスタムプロファイル (`profiles/*.json`)**: 独自の FeliCa 構造を定義する場合は、実行ファイルと同階層の `profiles/` に JSON を配置（書式例: [`profiles/example-student-id.json`](./profiles/example-student-id.json)）。

## ビルド・検証と環境メモ

- **単体テスト（GUI 依存なし）**:
  ```bash
  cargo test -p nfctap-cards
  ```
- **フォーマット・Lint**:
  ```bash
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets -- -D warnings
  ```
- **Linux + Sony RC-S300**: `libccid` は初期設定で CCID Escape / Transparent Session を拒否するため、`/etc/libccid_Info.plist` の `ifdDriverOptions` に `0x0001`（`DRIVER_OPTION_CCID_EXCHANGE_AUTHORIZED`）を設定し、`sudo systemctl restart pcscd.service` を実行。
- **下位プロトコル検証**: `no_std` / `alloc` / `std` / `pcsc` の feature 組み合わせ、`vsmartcard-vpcd` E2E、`cargo-fuzz` は [`yufunagi/nfctap`](https://github.com/yufunagi/nfctap) 側で実施。

## 動作の前提と制限

Windows + Sony RC-S300 環境での実機確認を中心に開発しています。一部カード種別・デコーダは仕様および単体テストベースのため、環境差や未対応コマンドが残る場合があります。

- 自動スキャンは読み取り専用。カードを置いただけで `VERIFY`（PIN）・`WRITE`・`UPDATE`・`DECREMENT` は送信しない。書き込みは NDEF 書き込みフォームからの明示実行時のみ。
- 認証や PIN が必要な領域（マイナンバーカード・運転免許証・認証付き FeliCa サービス・鍵保護された MIFARE Classic セクタ等）は推測鍵での試行を行わずスキップし、`Raw` に理由を表示。
- EMV の PAN や電子マネー番号は画面表示時にマスク（`•••• •••• •••• 4242`）。ネットワーク通信・テレメトリなし。

## ワークスペース構成と不具合報告

- `crates/nfctap-cards` — カードデコーダ、NDEF コーデック、駅名辞書、コード生成、デモデータ。
- `crates/nfctap-inspector` — GPUI デスクトップフロントエンド。

リーダーやカード固有の不具合を Issue で報告する際は、以下を添えると再現しやすくなります。
1. OS とバージョン（Linux は `pcscd` / `libccid` のバージョンも）
2. アプリ上に表示されたリーダー名
3. ATR の 16 進文字列と `トレース` タブの内容（必要に応じて個人 ID はマスキング）
4. OS 側ツール（Linux の `pcsc_scan` 等）での認識有無

## 商標・免責とライセンス

記載のカード・交通系・決済ブランド名（Suica、PASMO、ICOCA、FeliCa、Edy、nanaco、WAON、Octopus、Navigo、T-money、EZ-Link、MIFARE、NTAG、Visa、Mastercard、JCB 等）は各社の商標または登録商標です。本プロジェクトは独立したオープンソースソフトウェアであり、各発行会社・リーダーメーカーとは関係ありません。

[MIT](./LICENSE-MIT) または [Apache-2.0](./LICENSE-APACHE) のデュアルライセンスです。
