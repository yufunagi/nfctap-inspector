use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::component::input::InputState;
use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use nfctap_cards::{
    DemoCardKind, InspectorEvent, RawReadTarget, ScanResult, WatcherHandle, WriteNdefPayload,
    build_demo_scan, start_watcher_background,
};

use crate::i18n::Locale;
use crate::views::inspector::CachedCodePanel;
use crate::views::{card_stage, header, inspector, sidebar};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainTab {
    Parsed,
    Raw,
    Trace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NdefWriteKind {
    Uri,
    Text,
    Wifi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragPanel {
    LeftSidebar,
    RightInspector,
}

#[derive(Debug, Clone)]
pub struct SelectedRawTarget {
    pub sec_idx: usize,
    pub row_idx: usize,
    pub label: String,
    pub target: RawReadTarget,
}

pub struct NfcTapInspectorApp {
    pub locale: Locale,
    pub dark_mode: bool,
    pub readers: Vec<String>,
    pub watcher_error: Option<String>,
    pub current_scan: Option<ScanResult>,
    pub scan_gen: u64,
    pub selection_gen: u64,
    pub code_cache: Option<CachedCodePanel>,
    pub main_tab: MainTab,
    pub selected_raw_targets: Vec<SelectedRawTarget>,
    pub sidebar_open: bool,
    pub sidebar_width: f32,
    pub inspector_open: bool,
    pub inspector_width: f32,
    pub dragging_panel: Option<DragPanel>,
    drag_start_x: f32,
    drag_start_width: f32,
    pub copied_feedback: Option<String>,
    copy_feedback_gen: u64,
    pub ndef_write_kind: NdefWriteKind,
    pub ndef_write_armed: bool,
    pub ndef_primary_input: Entity<InputState>,
    pub ndef_secondary_input: Entity<InputState>,
    pub write_status: Option<(bool, String)>,
    watcher: WatcherHandle,
}

impl NfcTapInspectorApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Theme::change(ThemeMode::Dark, Some(window), cx);

        let mut profile_dirs = vec![PathBuf::from("profiles")];
        if let Ok(exe) = std::env::current_exe()
            && let Some(parent) = exe.parent()
        {
            profile_dirs.push(parent.join("profiles"));
        }

        let _ = nfctap_cards::station_db::autoload_external_stations();

        let (watcher, mut event_rx) = start_watcher_background(profile_dirs);

        let ndef_primary_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("https://github.com/yufunagi/nfctap")
                .default_value("https://github.com/yufunagi/nfctap")
        });
        let ndef_secondary_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("en / Wi-Fi password"));

        // Pre-load a Suica demo card so first-time users immediately see the showcase UI
        let initial_demo = build_demo_scan(DemoCardKind::Suica);

        // Event-driven receive loop (zero idle polling)
        cx.spawn(async move |this, cx| {
            while let Some(ev) = event_rx.recv().await {
                let ok = this
                    .update(cx, |app, cx| {
                        app.handle_event(ev);
                        cx.notify();
                    })
                    .is_ok();
                if !ok {
                    break;
                }
            }
        })
        .detach();

        Self {
            locale: Locale::En,
            dark_mode: true,
            readers: Vec::new(),
            watcher_error: None,
            current_scan: Some(initial_demo),
            scan_gen: 1,
            selection_gen: 0,
            code_cache: None,
            main_tab: MainTab::Parsed,
            selected_raw_targets: Vec::new(),
            sidebar_open: false,
            sidebar_width: 268.0,
            inspector_open: true,
            inspector_width: 480.0,
            dragging_panel: None,
            drag_start_x: 0.0,
            drag_start_width: 0.0,
            copied_feedback: None,
            copy_feedback_gen: 0,
            ndef_write_kind: NdefWriteKind::Uri,
            ndef_write_armed: false,
            ndef_primary_input,
            ndef_secondary_input,
            write_status: None,
            watcher,
        }
    }

    pub fn selected_scan(&self) -> Option<&ScanResult> {
        self.current_scan.as_ref()
    }

    pub fn begin_resize(&mut self, panel: DragPanel, x: f32, cx: &mut Context<Self>) {
        self.dragging_panel = Some(panel);
        self.drag_start_x = x;
        self.drag_start_width = match panel {
            DragPanel::LeftSidebar => self.sidebar_width,
            DragPanel::RightInspector => self.inspector_width,
        };
        cx.notify();
    }

    pub fn update_resize(&mut self, x: f32, cx: &mut Context<Self>) {
        let Some(panel) = self.dragging_panel else {
            return;
        };
        let dx = x - self.drag_start_x;
        match panel {
            DragPanel::LeftSidebar => {
                self.sidebar_width = (self.drag_start_width + dx).clamp(180.0, 440.0);
            }
            DragPanel::RightInspector => {
                self.inspector_width = (self.drag_start_width - dx).clamp(300.0, 760.0);
            }
        }
        cx.notify();
    }

    pub fn end_resize(&mut self, cx: &mut Context<Self>) {
        if self.dragging_panel.take().is_some() {
            cx.notify();
        }
    }

    pub fn toggle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dark_mode = !self.dark_mode;
        let mode = if self.dark_mode {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        Theme::change(mode, Some(window), cx);
        cx.notify();
    }

    pub fn trigger_demo_card(&mut self, kind: DemoCardKind, cx: &mut Context<Self>) {
        self.current_scan = Some(build_demo_scan(kind));
        self.scan_gen = self.scan_gen.wrapping_add(1);
        self.selected_raw_targets.clear();
        self.selection_gen = self.selection_gen.wrapping_add(1);
        if !self.ndef_write_armed {
            self.write_status = None;
        }
        cx.notify();
    }

    pub fn is_raw_row_selected(&self, sec_idx: usize, row_idx: usize) -> bool {
        self.selected_raw_targets
            .iter()
            .any(|t| t.sec_idx == sec_idx && t.row_idx == row_idx)
    }

    pub fn toggle_raw_row(
        &mut self,
        sec_idx: usize,
        row_idx: usize,
        label: String,
        target: RawReadTarget,
        cx: &mut Context<Self>,
    ) {
        if let Some(pos) = self
            .selected_raw_targets
            .iter()
            .position(|t| t.sec_idx == sec_idx && t.row_idx == row_idx)
        {
            self.selected_raw_targets.remove(pos);
        } else {
            self.selected_raw_targets.push(SelectedRawTarget {
                sec_idx,
                row_idx,
                label,
                target,
            });
            self.inspector_open = true;
        }
        self.selection_gen = self.selection_gen.wrapping_add(1);
        cx.notify();
    }

    pub fn clear_targeted_code(&mut self, cx: &mut Context<Self>) {
        self.selected_raw_targets.clear();
        self.selection_gen = self.selection_gen.wrapping_add(1);
        cx.notify();
    }

    pub fn copy_text(&mut self, text: String, feedback: &str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.copy_feedback_gen = self.copy_feedback_gen.wrapping_add(1);
        let token = self.copy_feedback_gen;
        self.copied_feedback = Some(feedback.to_string());
        cx.notify();

        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            let _ = this.update(cx, |app, cx| {
                if app.copy_feedback_gen == token {
                    app.copied_feedback = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn set_ndef_write_kind(
        &mut self,
        kind: NdefWriteKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.ndef_write_kind == kind {
            return;
        }
        self.ndef_write_kind = kind;
        let (p1, p2) = match kind {
            NdefWriteKind::Uri => ("https://github.com/yufunagi/nfctap", ""),
            NdefWriteKind::Text => ("Hello from nfctap!", "Language code (e.g. en, ja)"),
            NdefWriteKind::Wifi => ("Wi-Fi SSID", "WPA2 Password"),
        };
        self.ndef_primary_input.update(cx, |state, cx| {
            state.set_value("", window, cx);
            state.set_placeholder(p1, window, cx);
        });
        self.ndef_secondary_input.update(cx, |state, cx| {
            state.set_value("", window, cx);
            state.set_placeholder(p2, window, cx);
        });
        cx.notify();
    }

    pub fn queue_ndef_write(&mut self, cx: &mut Context<Self>) {
        let primary = self.ndef_primary_input.read(cx).value().trim().to_string();
        let secondary = self
            .ndef_secondary_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if primary.is_empty() {
            self.write_status = Some((
                false,
                self.locale
                    .t("Enter a value first.", "書き込む内容を入力してください。")
                    .into(),
            ));
            cx.notify();
            return;
        }
        let payload = match self.ndef_write_kind {
            NdefWriteKind::Uri => WriteNdefPayload::Uri(primary),
            NdefWriteKind::Text => WriteNdefPayload::Text {
                lang: if secondary.is_empty() {
                    "en".into()
                } else {
                    secondary
                },
                text: primary,
            },
            NdefWriteKind::Wifi => WriteNdefPayload::Wifi {
                ssid: primary,
                password: secondary,
            },
        };
        self.watcher.queue_ndef_write(payload);
        self.ndef_write_armed = true;
        self.write_status = Some((
            true,
            self.locale
                .t(
                    "Ready! Place an NTAG or Type 5 (ISO 15693) tag on your reader now.",
                    "待機中！NTAG または Type 5 (ISO 15693) タグをリーダーにかざしてください。",
                )
                .into(),
        ));
        cx.notify();
    }

    pub fn cancel_ndef_write(&mut self, cx: &mut Context<Self>) {
        self.watcher.cancel_ndef_write();
        self.ndef_write_armed = false;
        self.write_status = Some((
            false,
            self.locale
                .t(
                    "Queued write cancelled.",
                    "書き込み予約をキャンセルしました。",
                )
                .into(),
        ));
        cx.notify();
    }

    fn handle_event(&mut self, ev: InspectorEvent) {
        match ev {
            InspectorEvent::ReadersUpdated(readers) => {
                self.readers = readers;
                self.watcher_error = None;
            }
            InspectorEvent::CardScanned(scan) => {
                self.current_scan = Some(*scan);
                self.scan_gen = self.scan_gen.wrapping_add(1);
                self.selected_raw_targets.clear();
                self.selection_gen = self.selection_gen.wrapping_add(1);
                self.watcher_error = None;
            }
            InspectorEvent::NdefWriteFinished { outcome } => {
                self.ndef_write_armed = false;
                self.write_status = Some(self.locale.ndef_write_outcome(&outcome));
            }
            InspectorEvent::WatcherError(msg) => {
                self.watcher_error = Some(msg);
            }
        }
    }
}

impl Drop for NfcTapInspectorApp {
    fn drop(&mut self) {
        self.watcher.shutdown();
    }
}

impl Render for NfcTapInspectorApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dragging = self.dragging_panel.is_some();

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .when(is_dragging, |el| {
                el.cursor_col_resize()
                    .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                        this.update_resize(f32::from(ev.position.x), cx);
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.end_resize(cx);
                        }),
                    )
            })
            .child(header::render_header(self, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_row()
                    .overflow_hidden()
                    .when(self.sidebar_open, |el| {
                        el.child(sidebar::render_sidebar(self, cx)).child(
                            div()
                                .id("resize-left-handle")
                                .w(px(5.0))
                                .h_full()
                                .flex_shrink_0()
                                .cursor_col_resize()
                                .bg(cx.theme().border)
                                .hover(|s| s.bg(cx.theme().ring))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                                        this.begin_resize(
                                            DragPanel::LeftSidebar,
                                            f32::from(ev.position.x),
                                            cx,
                                        );
                                    }),
                                ),
                        )
                    })
                    .child(card_stage::render_card_stage(self, cx))
                    .when(self.inspector_open, |el| {
                        el.child(
                            div()
                                .id("resize-right-handle")
                                .w(px(5.0))
                                .h_full()
                                .flex_shrink_0()
                                .cursor_col_resize()
                                .bg(cx.theme().border)
                                .hover(|s| s.bg(cx.theme().ring))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                                        this.begin_resize(
                                            DragPanel::RightInspector,
                                            f32::from(ev.position.x),
                                            cx,
                                        );
                                    }),
                                ),
                        )
                        .child(inspector::render_inspector(self, cx))
                    }),
            )
    }
}
