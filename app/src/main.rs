#![windows_subsystem = "windows"]
#[cfg(windows)]
mod desktop;
mod engine;
#[cfg(windows)]
mod settings;
use eframe::egui::{self as eg, *};
use engine::*;
use std::{sync::mpsc::*, thread};
const INK: Color32 = Color32::from_rgb(29, 47, 62);
const GREEN: Color32 = Color32::from_rgb(0, 116, 97);
const MINT: Color32 = Color32::from_rgb(222, 245, 237);
const MUTED: Color32 = Color32::from_rgb(86, 105, 119);
const BG: Color32 = Color32::from_rgb(245, 248, 250);
const RED: Color32 = Color32::from_rgb(197, 61, 76);
const SAMPLE:&str="Hi team,\n\nThank you for the the feedback on our first draft. I really appreciate your help.\n\nI have a few more sugestions for the introduction. Can we meet on Friday to discuss them?\n\nBest,\nAlex";
fn button(ui: &mut Ui, s: &str, primary: bool) -> bool {
    ui.add(
        Button::new(RichText::new(s).color(if primary { Color32::WHITE } else { GREEN }))
            .fill(if primary { GREEN } else { MINT })
            .stroke(Stroke::NONE)
            .min_size(vec2(58., 31.))
            .corner_radius(7),
    )
    .clicked()
}
fn panel() -> Frame {
    Frame::new()
        .fill(Color32::WHITE)
        .corner_radius(12)
        .inner_margin(17)
        .stroke(Stroke::new(1_f32, Color32::from_gray(227)))
}
#[cfg(windows)]
fn shortcut(ctx: Context, tx: Sender<bool>, root: usize) {
    #[link(name = "user32")]
    extern "system" {
        fn RegisterHotKey(window: isize, id: i32, modifiers: u32, key: u32) -> i32;
        fn GetMessageW(message: *mut usize, window: isize, first: u32, last: u32) -> i32;
    }
    // Register only Ctrl+Alt+G on this thread. Windows releases it on process exit.
    unsafe {
        if RegisterHotKey(0, 1, 0x4003, 0x47) == 0 {
            let _ = tx.send(false);
            ctx.request_repaint();
            return;
        }
        let mut msg = [0usize; 12];
        while GetMessageW(msg.as_mut_ptr(), 0, 0x312, 0x312) > 0 {
            if tx.send(true).is_err() {
                break;
            }
            desktop::restore(root);
            ctx.send_viewport_cmd(ViewportCommand::Focus);
            ctx.request_repaint();
        }
    }
}
struct Writer {
    selected: Receiver<String>,
    hotkey: Receiver<bool>,
    available: bool,
    text: String,
    rev: u64,
    send: Sender<(u64, String)>,
    reports: Receiver<Report>,
    notes: Vec<Note>,
    waiting: bool,
    history: Vec<String>,
    status: String,
    model: Model,
    ai: bool,
    answer: Option<Receiver<Result<String, String>>>,
    result: String,
    shot: Option<String>,
    frames: usize,
}
impl Writer {
    fn paste(&mut self) {
        match arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
            Ok(t) => self.replace(t),
            _ => self.status = "剪贴板中没有可用文字".into(),
        }
    }
    fn refresh(&mut self) {
        self.rev += 1;
        self.notes.clear();
        self.result.clear();
        self.answer = None;
        self.status.clear();
        self.waiting = !self.text.trim().is_empty();
        if self.waiting {
            let _ = self.send.send((self.rev, self.text.clone()));
        }
    }
    fn replace(&mut self, s: String) {
        if self.history.len() > 19 {
            self.history.remove(0);
        }
        self.history.push(std::mem::replace(&mut self.text, s));
        self.refresh()
    }
    fn model_ui(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("模型润色").size(20.).strong());
        ui.label("支持本机模型和 OpenAI 兼容服务");
        ui.add_space(8.);
        let m = &mut self.model;
        let old = m.base.clone();
        for (label, value, hide) in [
            ("接口地址（含 /v1）", &mut m.base, false),
            ("模型名称", &mut m.name, false),
            ("密钥（可留空）", &mut m.key, true),
        ] {
            ui.label(label);
            ui.add(
                TextEdit::singleline(value)
                    .password(hide)
                    .desired_width(f32::INFINITY),
            );
        }
        ui.horizontal(|ui| {
            for (i, s) in ["自然", "简洁", "正式", "友好"].iter().enumerate() {
                ui.selectable_value(&mut m.tone, i, *s);
            }
        });
        ui.add_space(6.);
        if old != m.base && !m.key.is_empty() {
            m.key.clear();
            self.status = "接口已改变，请重新填写密钥".into();
        }
        #[cfg(windows)]
        ui.horizontal(|ui| {
            let save = button(ui, "加密保存到本机", false);
            let clear = ui.link("清除密钥").clicked();
            if clear {
                m.key.clear();
            }
            if save || clear {
                self.status = match settings::save(m) {
                    Ok(()) if clear => "已清除密钥并保存当前设置",
                    Ok(()) => "设置已加密保存，下次启动自动载入",
                    Err(_) => "保存失败，原有设置可能仍保留",
                }
                .into();
            }
        });
        let local = m.local();
        ui.colored_label(
            if local { MUTED } else { RED },
            if local {
                "点击后将全文发往上方本机服务。"
            } else {
                "点击后将全文和密钥发往上方远程服务，请确认地址可信。"
            },
        );
        if self.answer.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("正在润色…");
                if button(ui, "取消等待", false) {
                    self.answer = None;
                }
            });
        } else if ui
            .add_enabled_ui(!self.text.trim().is_empty(), |ui| {
                button(
                    ui,
                    if local {
                        "发送到本机润色"
                    } else {
                        "发送到远程润色"
                    },
                    true,
                )
            })
            .inner
        {
            let (model, text, ctx) = (m.clone(), self.text.clone(), ui.ctx().clone());
            let (tx, rx) = channel();
            self.answer = Some(rx);
            self.status.clear();
            self.result.clear();
            thread::spawn(move || {
                let _ = tx.send(model.run(&text));
                ctx.request_repaint();
            });
        }
        if !self.result.is_empty() {
            ui.separator();
            ui.label("预览");
            ui.label(&self.result);
            if button(ui, "使用润色稿", true) {
                self.replace(self.result.clone())
            }
        }
    }
    fn suggestions(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("写作建议  {}", self.notes.len()))
                    .size(20.)
                    .strong(),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.notes.iter().filter(|n| !n.fixes.is_empty()).count() > 1
                    && button(ui, "全部采用", false)
                {
                    let mut s = self.text.clone();
                    let mut right = s.len();
                    for n in self.notes.iter().rev() {
                        if n.end <= right && !n.fixes.is_empty() {
                            n.apply(&mut s, 0);
                            right = n.start
                        }
                    }
                    self.replace(s)
                }
            });
        });
        ui.add_space(6.);
        if self.waiting {
            ui.spinner();
            ui.label("正在本地校对…");
        } else if self.notes.is_empty() {
            ui.colored_label(
                GREEN,
                if self.text.trim().is_empty() {
                    "输入或粘贴英文后自动检查。"
                } else {
                    "当前没有更多建议。"
                },
            );
        }
        let mut action = None;
        for (i, n) in self.notes.iter().enumerate() {
            panel().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.colored_label(GREEN, &n.kind);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.link("忽略").clicked() {
                            action = Some((i, None));
                        }
                    });
                });
                let old = &self.text[n.start..n.end];
                ui.label(
                    RichText::new(if old.trim().is_empty() {
                        "多余空格"
                    } else {
                        old
                    })
                    .size(18.)
                    .color(RED)
                    .strikethrough(),
                );
                ui.colored_label(MUTED, &n.msg);
                ui.horizontal_wrapped(|ui| {
                    for (j, f) in n.fixes.iter().enumerate() {
                        if button(ui, if f.is_empty() { "删除" } else { f }, j == 0) {
                            action = Some((i, Some(j)))
                        }
                    }
                });
            });
            ui.add_space(5.);
        }
        if let Some((i, j)) = action {
            if let Some(j) = j {
                let mut s = self.text.clone();
                self.notes[i].apply(&mut s, j);
                self.replace(s)
            } else {
                self.notes.remove(i);
            }
        }
    }
}
impl eframe::App for Writer {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        while let Ok(text) = self.selected.try_recv() {
            self.replace(text);
            self.ai = false;
        }
        while let Ok(active) = self.hotkey.try_recv() {
            self.available = active;
            if active {
                self.paste();
                self.ai = false;
            }
        }
        while let Ok((id, v)) = self.reports.try_recv() {
            if self.rev == id {
                self.notes = v;
                self.waiting = false;
            }
        }
        if let Some(Ok(reply)) = self.answer.as_ref().map(|r| r.try_recv()) {
            self.answer = None;
            match reply {
                Ok(s) => self.result = s,
                Err(e) => self.status = e,
            }
        }
        TopBottomPanel::top("bar")
            .frame(
                Frame::new()
                    .fill(Color32::WHITE)
                    .inner_margin(Margin::symmetric(24, 15)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(34., 34.), Sense::hover());
                    ui.painter().rect_filled(r, 10, GREEN);
                    ui.painter().line_segment(
                        [r.min + vec2(8., 18.), r.min + vec2(14., 24.)],
                        Stroke::new(3_f32, Color32::WHITE),
                    );
                    ui.painter().line_segment(
                        [r.min + vec2(14., 24.), r.min + vec2(26., 10.)],
                        Stroke::new(3_f32, Color32::WHITE),
                    );
                    ui.label(RichText::new("QuietWrite").strong().size(23.));
                    ui.add_space(12.);
                    ui.colored_label(GREEN, "本地校对  ·  美式英语");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if button(ui, "复制全文", true) {
                            self.status = if arboard::Clipboard::new()
                                .and_then(|mut c| c.set_text(self.text.clone()))
                                .is_ok()
                            {
                                "已复制全文"
                            } else {
                                "复制失败"
                            }
                            .into()
                        }
                        if button(ui, "粘贴为新稿", false) {
                            self.paste()
                        }
                        if ui.button("新建").clicked() {
                            self.replace(String::new())
                        }
                        if ui
                            .add_enabled(!self.history.is_empty(), Button::new("撤销替换"))
                            .clicked()
                        {
                            self.text = self.history.pop().unwrap();
                            self.refresh()
                        }
                    });
                });
            });
        TopBottomPanel::bottom("foot")
            .frame(
                Frame::new()
                    .fill(BG)
                    .inner_margin(Margin::symmetric(24, 10)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.colored_label(
                        MUTED,
                        format!(
                            "{} 词     {} 字符",
                            self.text.split_whitespace().count(),
                            self.text.chars().count()
                        ),
                    );
                    #[cfg(windows)]
                    if self.shot.is_none() {
                        let mut on = desktop::ENABLED.load(std::sync::atomic::Ordering::Relaxed);
                        if ui.checkbox(&mut on, "划选校对").changed() {
                            desktop::ENABLED.store(on, std::sync::atomic::Ordering::Relaxed);
                        }
                        ui.colored_label(
                            GREEN,
                            if desktop::ready() {
                                "关闭到托盘"
                            } else {
                                "托盘不可用"
                            },
                        );
                        if ui.link("退出").clicked() {
                            ctx.send_viewport_cmd(ViewportCommand::Close);
                        }
                    }
                    ui.separator();
                    ui.colored_label(
                        MUTED,
                        if self.status.is_empty() {
                            if self.available {
                                "复制后按 Ctrl+Alt+G 导入   ·   退出前请复制保存"
                            } else {
                                "快捷键不可用   ·   退出前请复制保存"
                            }
                        } else {
                            &self.status
                        },
                    );
                });
            });
        SidePanel::right("review")
            .default_width(365.)
            .width_range(300.0..=430.0)
            .frame(Frame::new().fill(BG).inner_margin(19))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if button(ui, "  校对  ", !self.ai) {
                        self.ai = false
                    }
                    if button(ui, "  AI 润色  ", self.ai) {
                        self.ai = true
                    }
                });
                ui.add_space(14.);
                ScrollArea::vertical().id_salt(self.ai).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if self.ai {
                        self.model_ui(ui)
                    } else {
                        self.suggestions(ui)
                    }
                });
            });
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(Color32::WHITE)
                    .inner_margin(Margin::symmetric(40, 26)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if self.text == SAMPLE {
                            "示例邮件"
                        } else {
                            "我的草稿"
                        })
                        .size(23.)
                        .strong(),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.link("载入示例").clicked() {
                            self.replace(SAMPLE.into())
                        }
                    });
                });
                ui.add_space(12.);
                ui.separator();
                ui.add_space(13.);
                let txt = &self.text;
                let notes = &self.notes;
                let mut layout = |ui: &Ui, s: &str, width: f32| {
                    let mut job = eg::text::LayoutJob::default();
                    job.wrap.max_width = width;
                    let mut p = 0;
                    let style = TextFormat {
                        font_id: FontId::proportional(19.),
                        line_height: Some(32.),
                        color: INK,
                        ..Default::default()
                    };
                    if txt == s {
                        for n in notes {
                            if n.start < p {
                                continue;
                            }
                            job.append(&s[p..n.start], 0., style.clone());
                            job.append(
                                &s[n.start..n.end],
                                0.,
                                TextFormat {
                                    underline: Stroke::new(1.6_f32, RED),
                                    background: Color32::from_rgb(255, 240, 238),
                                    ..style.clone()
                                },
                            );
                            p = n.end;
                        }
                    }
                    job.append(&s[p..], 0., style);
                    ui.fonts(|f| f.layout_job(job))
                };
                let mut draft = self.text.clone();
                let height = ui.available_height();
                ScrollArea::vertical().show(ui, |ui| {
                    ui.add_sized(
                        [ui.available_width(), height],
                        TextEdit::multiline(&mut draft)
                            .desired_width(f32::INFINITY)
                            .frame(false)
                            .font(FontId::proportional(19.))
                            .hint_text("在这里输入或粘贴英文…")
                            .layouter(&mut layout),
                    );
                });
                if draft != self.text {
                    self.text = draft;
                    self.refresh()
                }
            });
        if let Some(path) = &self.shot {
            self.frames += 1;
            if self.waiting && ctx.input(|i| i.time) < 15.0 {
                ctx.request_repaint_after(std::time::Duration::from_millis(33));
                return;
            }
            ctx.request_repaint();
            if self.frames >= 120 && self.frames % 10 == 0 {
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
            }
            let shot = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(image) = shot {
                let pixels: Vec<_> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
                image::save_buffer(
                    path,
                    &pixels,
                    image.width() as _,
                    image.height() as _,
                    image::ColorType::Rgba8,
                )
                .unwrap();
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }
}
fn main() -> eframe::Result {
    let shot = std::env::args().skip_while(|x| x != "--screenshot").nth(1);
    let mut viewport = ViewportBuilder::default()
        .with_inner_size([1050., 730.])
        .with_min_inner_size([820., 520.]);
    if shot.is_some() {
        viewport = viewport.with_active(false);
        #[cfg(windows)]
        {
            viewport = viewport.with_window_level(WindowLevel::AlwaysOnBottom);
        }
    }
    eframe::run_native(
        "QuietWrite · 英文写作助手",
        eframe::NativeOptions {
            viewport,
            ..Default::default()
        },
        Box::new(move |cc| {
            let ctx = &cc.egui_ctx;
            let mut fonts = FontDefinitions::default();
            if let Ok(bytes) = std::fs::read("C:/Windows/Fonts/msyh.ttc") {
                fonts
                    .font_data
                    .insert("cn".into(), FontData::from_owned(bytes).into());
                fonts
                    .families
                    .get_mut(&FontFamily::Proportional)
                    .unwrap()
                    .push("cn".into());
            }
            ctx.set_fonts(fonts);
            ctx.set_visuals(Visuals::light());
            ctx.style_mut(|s| {
                s.visuals.override_text_color = Some(INK);
                s.visuals.hyperlink_color = GREEN;
                s.spacing.item_spacing = vec2(9., 9.);
                s.spacing.button_padding = vec2(10., 6.);
                s.spacing.interact_size.y = 31.;
                s.visuals.widgets.noninteractive.bg_stroke =
                    Stroke::new(1_f32, Color32::from_gray(224));
                s.text_styles
                    .insert(TextStyle::Body, FontId::proportional(15.));
                s.text_styles
                    .insert(TextStyle::Button, FontId::proportional(14.));
            });
            let (send, reports) = worker(ctx.clone());
            let (tx, hotkey) = channel();
            let (_select, selected) = channel();
            #[cfg(windows)]
            if shot.is_none() {
                let ctx = ctx.clone();
                let root = desktop::install(cc, _select);
                thread::spawn(move || shortcut(ctx, tx, root));
            }
            let mut w = Writer {
                selected,
                hotkey,
                available: cfg!(windows),
                text: SAMPLE.into(),
                rev: 0,
                send,
                reports,
                notes: vec![],
                waiting: false,
                history: vec![],
                status: String::new(),
                model: Model::default(),
                ai: false,
                answer: None,
                result: String::new(),
                shot,
                frames: 0,
            };
            w.refresh();
            #[cfg(windows)]
            if w.shot.is_none() {
                match settings::load() {
                    Ok(model) => w.model = model,
                    Err(_) => w.status = "无法读取加密设置，已使用默认值".into(),
                }
            }
            Ok(Box::new(w))
        }),
    )
}
