# nfctap Inspector

English | [日本語](./README.ja.md)

[![CI](https://github.com/yufunagi/nfctap-inspector/actions/workflows/ci.yml/badge.svg)](https://github.com/yufunagi/nfctap-inspector/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-lightgrey.svg)](./LICENSE-MIT)

Local desktop NFC card inspector built on [`nfctap`](https://github.com/yufunagi/nfctap). Tap a card on a PC/SC reader to inspect decoded fields, block/file register maps, per-command traces, and matching Rust (`nfctap`) and Python (`nfcpy` / `pyscard`) snippets.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/inspector-en-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="assets/inspector-en-light.png">
  <img alt="nfctap Inspector showing parsed transit history alongside nfctap (Rust) and nfcpy (Python) snippets" src="assets/inspector-en-light.png">
</picture>

## Quick Start

Windows (uses built-in `winscard.dll` and Direct3D 11):

```powershell
cargo run -p nfctap-inspector --release
```

Linux (Ubuntu / Debian):

```bash
sudo apt update
sudo apt install -y pkg-config libpcsclite-dev pcscd libccid \
  libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libxcb1-dev \
  libvulkan-dev libfontconfig1-dev
sudo systemctl enable --now pcscd.socket
cargo run -p nfctap-inspector --release
```

macOS (uses `PCSC.framework` and Metal):

```bash
cargo run -p nfctap-inspector --release
```

Without a reader, open the **Demo** drawer in the top-left to load 7 virtual cards.

## Architecture

`yufunagi/nfctap` holds the protocol and PC/SC library (`nfctap-core`, `nfctap-pcsc`, `nfctap`); this repository (`yufunagi/nfctap-inspector`) is a separate desktop client built on top of it.

```mermaid
flowchart LR
    Card["NFC Card / PC/SC Reader"] --> PCSC["OS PC/SC<br/>(WinSCard / pcscd / PCSC.framework)"]
    PCSC --> Lib["nfctap<br/>(nfctap-core + nfctap-pcsc / AsyncWatcher)"]
    Lib --> Cards["nfctap-cards<br/>(Decoders, NDEF, Codegen)"]
    Cards --> UI["nfctap-inspector (GPUI)<br/>Parsed / Raw / Trace / Code"]
```

## From `nfcpy`

`nfctap` targets NFC workflows where OS-native PC/SC (no Windows USB driver replacement), strict frame bounds checks, explicit resource lifetimes, and unattended hot-plug recovery are preferred over Python scripting.

It is not a Python API replacement for `nfcpy`. Use `nfctap Inspector` to inspect real cards and copy minimal snippets for the exact blocks or AIDs needed in Rust.

| Task | `nfcpy` / `pyscard` | `nfctap` (`0.3.1`) |
|---|---|---|
| Reader connection | `ContactlessFrontend("usb")` (often needs WinUSB/Zadig on Windows) | `Watcher::start()?.cards()` / `AsyncWatcher::start()?` (OS PC/SC) |
| Wait for one card | `clf.connect(rdwr=...)` callback | `Watcher::wait_for_card()?` |
| Read card ID (any protocol) | `tag.identifier` / `tag.idm` | `card.uid()?` |
| Type F plaintext read | `ServiceCode(sc >> 6, sc & 0x3F)` + `BlockCode` + `read_without_encryption` | `f.read_block(sys, svc, blk)?`, `f.read_blocks(...)`, `f.read_services(sys, &[(svc, blks), ...])?` |
| NDEF read (Type 1–5) | `tag.ndef.records` (plus `pyscard` for ISO 7816 / Type 5) | `card.read_ndef()?` |
| Unplug / service restart | Manual `while True` / `try-except` loop | Handled inside `Watcher` / `AsyncWatcher` |

## Views & Capabilities

### Center Pane
- `Parsed` — Balances, transaction history (RFC-4180 CSV copy for Japan transit), NDEF records (URI, Text, Wi-Fi, vCard), public EMV tags, and an NDEF writer form for NTAG / Type 5 tags.
- `Raw` — Register-map view of read blocks, pages, and files (`R/O`, `R/W`, `AUTH`, `REDACT`, `SKIP`). Clicking one or more rows updates the right pane to read only those targets.
- `Trace` — ATR classification, selected Type F transport strategy, and per-command latency (ms).

### Code Panel & Controls
Side-by-side `nfctap` (Rust) and `nfcpy` / `pyscard` (Python) snippets matching the current card or selected `Raw` rows. Multi-service Type F selections emit a single `f.read_services(...)` call. Header toggles switch UI language (EN / 日本語, including code comments) and dark/light theme.

### Supported Cards (Unauthenticated / Public Commands Only)

| Category | Targets | Protocol | Status |
|---|---|---|---|
| Japan Transit IC | Suica, PASMO, ICOCA, PiTaPa, TOICA, manaca, Kitaca, SUGOCA, nimoca, Hayakaken, SAPICA | Type F (`0x0003` / `0x865E`) | Hardware-tested |
| Generic FeliCa / IDs | Plaintext services (`0x0C` / `0x0A`), Shift-JIS / UTF-8 / ASCII extraction, `profiles/*.json` | Type F | Hardware-tested |
| NFC Forum Type 5 | ISO/IEC 15693 (ICODE SLIX / ST25TV) NDEF read/write | Type 5 (`FF B0` / `FF D6`) | Hardware-tested |
| Japan E-Money | Rakuten Edy, nanaco, WAON | Type F (`0xFE00`) | Spec & unit tests |
| International Transit | Octopus (HK), T-money / Cashbee (KR), EZ-Link CEPAS (SG), T-Union (CN), Calypso / Navigo (EU) | Type F / ISO 7816-4 | Spec & unit tests |
| Contactless Payment (Read-Only) | EMV Contactless (Visa, Mastercard, JCB, Amex, Discover, UnionPay) | ISO 7816-4 (`2PAY.SYS.DDF01`) | Spec & unit tests |
| MIFARE DESFire | Version info and public App IDs | ISO 7816-4 (`90 60` / `90 6A`, `91 AF`) | Spec & unit tests |
| NFC Forum Type 1 / 2 / 3 / 4 | Topaz, NTAG213/215/216, MIFARE Ultralight, FeliCa Lite-S, ISO 7816 NDEF | Type A / Type F / ISO 7816-4 | Spec & unit tests (+ `vsmartcard-vpcd` E2E in `nfctap`) |

## Station Dictionary & Custom Profiles

- **Japan Station Dictionary**: A compact set of major stations is bundled. To resolve nationwide stations offline, place `StationCode.csv` (or `.tsv`, UTF-8 or Shift-JIS) next to the binary or at `data/StationCode.csv`.
- **Custom Card Profiles**: Place JSON files in `profiles/` next to the binary to decode custom FeliCa layouts (example: [`profiles/example-student-id.json`](./profiles/example-student-id.json)).

## Build, Verification & Environment Notes

- **Unit tests (no GUI dependencies)**:
  ```bash
  cargo test -p nfctap-cards
  ```
- **Formatting & lint**:
  ```bash
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets -- -D warnings
  ```
- **Linux + Sony RC-S300**: `libccid` rejects CCID Escape / Transparent Session commands by default. Set `ifdDriverOptions` to `0x0001` (`DRIVER_OPTION_CCID_EXCHANGE_AUTHORIZED`) in `/etc/libccid_Info.plist` and run `sudo systemctl restart pcscd.service`.
- **Core protocol testing**: `no_std` / `alloc` / `std` / `pcsc` feature-matrix checks, `vsmartcard-vpcd` E2E tests, and `cargo-fuzz` targets live in [`yufunagi/nfctap`](https://github.com/yufunagi/nfctap).

## Scope & Caveats

Testing has focused on Windows with Sony RC-S300; decoders for some card families are based on specs and unit tests and may vary by hardware.

- Automatic scanning is read-only: tapping a card never sends `VERIFY` (PIN), `WRITE`, `UPDATE`, or `DECREMENT`. Writes run only when triggered from the NDEF writer form.
- Protected areas requiring authentication or PIN (eIDs, driver's licenses, authenticated FeliCa services, MIFARE Classic key-protected sectors) are skipped and listed in `Raw`.
- EMV PANs and e-money card numbers are masked in the UI (`•••• •••• •••• 4242`). No network requests or telemetry.

## Workspace & Reporting Issues

- `crates/nfctap-cards` — Card decoders, NDEF codec, station dictionary, codegen, and demo data.
- `crates/nfctap-inspector` — GPUI desktop frontend.

When filing a reader or card bug report, please include:
1. OS and version (plus `pcscd` / `libccid` versions on Linux).
2. Reader name shown in the app.
3. ATR hex and `Trace` tab output (redact personal IDs if needed).
4. Whether OS tools (such as `pcsc_scan`) detect the card.

## Trademarks & License

Card, transit, and payment brand names (Suica, PASMO, ICOCA, FeliCa, Edy, nanaco, WAON, Octopus, Navigo, T-money, EZ-Link, MIFARE, NTAG, Visa, Mastercard, JCB, etc.) are trademarks or registered trademarks of their respective owners. This project is independent and unaffiliated with any issuer or hardware vendor.

Dual-licensed under [MIT](./LICENSE-MIT) or [Apache-2.0](./LICENSE-APACHE), at your option.
