mod replay;
mod stage;

use eframe::{
    egui::{self, Context, RichText, Ui},
    egui_wgpu,
};
use reachy_core::{
    demo::Demo,
    protocol::Service,
    routing::{Mode, Policy, Route},
    session::{Boundary, Command, Fault, Notice, Phase},
};
use replay::{Replay, Status};
use stage::{BASE, GOLD, INK, MUTED, Mark, Material, Scene, TEAL};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

struct App {
    demo: Demo,
    clock: Instant,
    replay: Replay,
    replay_start: Option<u64>,
    input: String,
    settings: bool,
    reduced: bool,
    scanlines: bool,
    on: Mark,
    off: Mark,
    material: Material,
    capture: Option<PathBuf>,
    capture_sent_at: Option<u64>,
    example: Option<bool>,
}

impl App {
    fn now(&self) -> u64 {
        self.clock.elapsed().as_millis() as u64
    }
    fn controls(&mut self, ui: &mut Ui, now: u64) {
        let phase = self.demo.core().phase();
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(phase == Phase::Off, egui::Button::new("模拟接回"))
                .clicked()
            {
                self.replay_start = None;
                self.demo.command(now, Command::Connect);
            }
            if ui.button("停止").clicked() {
                self.replay_start = None;
                self.demo.command(now, Command::Stop);
            }
            let mut muted = self.demo.core().muted;
            if ui.checkbox(&mut muted, "静音").changed() {
                self.demo.command(now, Command::Mute(muted));
            }
            if ui.button("合成回放").clicked() {
                self.demo.command(now, Command::Stop);
                self.replay_start = Some(now);
            }
            if ui
                .button(if self.settings {
                    "收起设置"
                } else {
                    "设置"
                })
                .clicked()
            {
                self.settings = !self.settings;
            }
        });
    }
    fn settings(&mut self, ui: &mut Ui, now: u64) {
        ui.group(|ui| {
            ui.label(RichText::new("小样设置 · 仅本次运行").strong());
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.reduced, "减少动效");
                ui.checkbox(&mut self.scanlines, "舞台扫描线");
                ui.selectable_value(&mut self.material, Material::Frost, "磨砂底材");
                ui.selectable_value(&mut self.material, Material::Solid, "实色底材");
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("ON 图形");
                ui.radio_value(&mut self.on, Mark::Eyes, "双瞳");
                ui.radio_value(&mut self.on, Mark::Orbit, "圆环");
                ui.separator();
                ui.label("OFF 图形");
                ui.radio_value(&mut self.off, Mark::Eyes, "双瞳");
                ui.radio_value(&mut self.off, Mark::Orbit, "圆环");
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("界面缩放");
                for zoom in [1.0, 1.25, 1.5, 2.0] {
                    if ui
                        .selectable_label(
                            ui.ctx().zoom_factor() == zoom,
                            format!("{}%", (zoom * 100.0) as u32),
                        )
                        .clicked()
                    {
                        ui.ctx().set_zoom_factor(zoom);
                    }
                }
            });
            let mut b = self.demo.core().boundary;
            let mut text_only = self.demo.core().text_only;
            let mut policy = self.demo.core().policy();
            ui.horizontal_wrapped(|ui| {
                ui.label("插话");
                ui.radio_value(&mut b, Boundary::Immediate, "立即");
                ui.radio_value(&mut b, Boundary::Sentence, "句末");
                ui.radio_value(&mut b, Boundary::Turn, "整轮");
                ui.checkbox(&mut text_only, "仅字幕提交");
            });
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut policy.cloud_text, "允许模拟云回落");
                if ui.button("下轮模拟 LAN OOM").clicked() {
                    self.demo.inject(Service::Llm, Route::Lan, Fault::Capacity);
                }
                if ui.button("注入合成插话").clicked() {
                    self.demo.speech(now);
                }
            });
            if b != self.demo.core().boundary {
                self.demo.command(now, Command::Boundary(b));
            }
            if text_only != self.demo.core().text_only {
                self.demo.command(now, Command::TextOnly(text_only));
            }
            if policy != self.demo.core().policy() {
                self.demo.command(now, Command::Policy(policy));
            }
        });
    }
    fn interface(&mut self, ui: &mut Ui, now: u64) {
        ui.spacing_mut().item_spacing.y = 9.0;
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("REACHY   /   CACHYOS")
                    .monospace()
                    .color(TEAL),
            );
            ui.label(
                RichText::new("PHASE 01   ·   MOCK ONLY")
                    .monospace()
                    .color(MUTED),
            );
        });
        ui.heading(RichText::new("离线交互实验台").size(29.0).color(INK));
        ui.label(
            RichText::new("未连接真机 · 不访问麦克风、摄像头或模型 · 使用不透明材质").color(MUTED),
        );
        self.controls(ui, now);
        let replay_at = self
            .example
            .filter(|on| *on)
            .map(|_| 1610)
            .or_else(|| self.replay_start.map(|start| now - start));
        let replay = replay_at
            .filter(|at| *at <= self.replay.duration_ms)
            .map(|at| self.replay.at(at, self.reduced));
        let core = self.demo.core();
        let on = replay.is_some() || !matches!(core.phase(), Phase::Off | Phase::Homing);
        let phase = replay.as_ref().map_or_else(
            || phase_name(core.phase()),
            |r| match r.status {
                Status::Listening => "回放 · 倾听",
                Status::Thinking => "回放 · 思考",
                Status::Speaking => "回放 · 字幕",
            },
        );
        let caption = replay.as_ref().map_or(core.caption.as_str(), |r| r.caption);
        let transcript = replay
            .as_ref()
            .map_or(core.transcript.as_str(), |r| r.transcript);
        stage::show(
            ui,
            Scene {
                on,
                phase,
                mark: if on { self.on } else { self.off },
                material: self.material,
                beat: replay.as_ref().map_or(0., |r| r.beat),
                scanlines: self.scanlines,
                caption: if !caption.is_empty() {
                    caption
                } else if on {
                    "等待输入"
                } else {
                    "尚未接回 · 可以播放合成回放"
                },
            },
        );
        ui.label(
            RichText::new(match core.route() {
                Some(Route::Lan) => format!("{phase} · 模拟 LAN"),
                Some(Route::Cloud) => format!("{phase} · 模拟云"),
                Some(Route::Local) => format!("{phase} · 模拟本机"),
                None => phase.to_owned(),
            })
            .color(MUTED),
        );
        if !transcript.is_empty() {
            ui.label(RichText::new(format!("输入 › {transcript}")).color(MUTED));
        }
        if let Some(notice) = core.notice {
            ui.label(RichText::new(notice_name(notice)).color(GOLD));
        }
        if self.demo.storage_error {
            ui.label(RichText::new("模拟记忆写入失败").color(GOLD));
        }
        ui.separator();
        let label = ui.label("文字输入");
        ui.add(
            egui::TextEdit::singleline(&mut self.input)
                .desired_width(ui.available_width())
                .char_limit(600)
                .hint_text("输入一条消息；输入法确认后，点发送"),
        )
        .labelled_by(label.id);
        ui.horizontal_wrapped(|ui| {
            if ui.button("发送文字").clicked() {
                self.replay_start = None;
                self.demo.text(now, self.input.clone());
                if self.demo.core().notice.is_none() {
                    self.input.clear();
                }
            }
            ui.separator();
            ui.label(
                RichText::new(format!(
                    "模拟记忆 {} 条 · 关闭即清空",
                    self.demo.memory_count
                ))
                .color(MUTED),
            );
            if ui
                .add_enabled(self.demo.memory_count > 0, egui::Button::new("撤销上一条"))
                .clicked()
            {
                self.demo.command(now, Command::Undo);
            }
        });
        if self.settings {
            self.settings(ui, now);
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        if self.capture.is_some()
            && let Some(state) = &frame.wgpu_render_state
        {
            let _ = state.device.poll(egui_wgpu::wgpu::PollType::Poll);
        }
        if let Some(image) = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        }) && let Some(path) = self.capture.take()
        {
            if let Err(error) = save_png(&path, &image) {
                eprintln!("Snapshot error: {error}");
                std::process::exit(1);
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        let now = self.now();
        if self.capture.is_some() {
            if now >= 5_000 {
                eprintln!("Timed out waiting for app-frame GPU readback");
                std::process::exit(1);
            }
            // Metal map_async completion needs another render/poll even on a static stage.
            ctx.request_repaint_after(Duration::from_millis(17));
        }
        self.demo.advance(now);
        if let Some(at) = self.demo.next_wake() {
            ctx.request_repaint_after(Duration::from_millis(at.saturating_sub(now)));
        }
        if let Some(start) = self.replay_start {
            let at = now - start;
            if at >= self.replay.duration_ms {
                self.replay_start = None;
            } else {
                let until_cue = self.replay.next(at) - at;
                let delay = if !self.reduced && self.replay.at(at, false).beat > 0.0 {
                    until_cue.min(17)
                } else {
                    until_cue
                };
                ctx.request_repaint_after(Duration::from_millis(delay));
            }
        }
    }
    fn ui(&mut self, root: &mut Ui, _: &mut eframe::Frame) {
        let now = self.now();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BASE).inner_margin(22))
            .show_inside(root, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.interface(ui, now));
            });
        if self.capture.is_some()
            && root.ctx().cumulative_frame_nr() >= 2
            && self
                .capture_sent_at
                .is_none_or(|at| now.saturating_sub(at) >= 250)
        {
            // A resize can discard the submitted frame during initial DPI negotiation.
            self.capture_sent_at = Some(now);
            root.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        // Commands originate after `logic`; wake the renderer when the mock next has work.
        if let Some(at) = self.demo.next_wake() {
            root.ctx()
                .request_repaint_after(Duration::from_millis(at.saturating_sub(now)));
        }
        if self.replay_start == Some(now) {
            root.ctx().request_repaint();
        }
    }
}

fn phase_name(phase: Phase) -> &'static str {
    match phase {
        Phase::Off => "待机",
        Phase::Homing => "模拟归位",
        Phase::Listening => "倾听",
        Phase::Thinking => "思考",
        Phase::Speaking => "模拟播放",
        Phase::Clearing => "撤销中",
    }
}
fn notice_name(notice: Notice) -> &'static str {
    match notice {
        Notice::Stopped => "已停止；旧轮不会继续",
        Notice::Disconnected => "设备失联；无法归位",
        Notice::CannotHome => "无法归位；已禁止继续输出",
        Notice::EmptyInput => "请输入 1–600 字有效文本",
        Notice::NotConnected => "先点模拟接回",
        Notice::Busy => "旧轮仍在进行；等播完或先停止",
        Notice::Duplicate => "已处理这次请求",
        Notice::NoSpeech => "没有有效语音",
        Notice::Interrupted => "在句尾打断",
        Notice::FallBack(_) => "已切换到获准模拟备用路线",
        Notice::Failed(fault) => match fault {
            Fault::NoRoute => "没有获准的可用路线；仍可停止或接回",
            Fault::Auth => "模拟鉴权失败；未自动重试",
            Fault::Timeout => "模拟服务超时，未继续播放",
            Fault::Cancelled => "本轮已取消",
            _ => "模拟服务失败，未生成完整回复",
        },
    }
}

fn save_png(path: &Path, image: &egui::ColorImage) -> io::Result<()> {
    let file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    let mut encoder = png::Encoder::new(
        io::BufWriter::new(file),
        image.size[0] as u32,
        image.size[1] as u32,
    );
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let bytes: Vec<_> = image
        .pixels
        .iter()
        .flat_map(|p| p.to_srgba_unmultiplied())
        .collect();
    encoder.write_header()?.write_image_data(&bytes)?;
    Ok(())
}

fn fonts(ctx: &Context) {
    let candidates = std::env::var_os("REACHY_CJK_FONT")
        .map(PathBuf::from)
        .into_iter()
        .chain(
            [
                "/System/Library/Fonts/PingFang.ttc",
                "/System/Library/Fonts/STHeiti Light.ttc",
                "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            ]
            .map(PathBuf::from),
        );
    if let Some(font) = candidates.filter_map(|path| fs::read(path).ok()).next() {
        let mut fonts = egui::FontDefinitions::default();
        fonts
            .font_data
            .insert("system-cjk".into(), egui::FontData::from_owned(font).into());
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .push("system-cjk".into());
        ctx.set_fonts(fonts);
    } else {
        eprintln!("CJK font not found; set REACHY_CJK_FONT to an installed font");
    }
}

fn main() -> eframe::Result {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let (capture, example) = match args.as_slice() {
        [] => (None, None),
        [flag, path, profile] if flag == "--snapshot" && (profile == "on" || profile == "off") => {
            (Some(PathBuf::from(path)), Some(profile == "on"))
        }
        _ => {
            eprintln!("reachy-console [--snapshot NEW.png on|off]");
            std::process::exit(2);
        }
    };
    let compact = example == Some(false);
    let mut opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(if compact { [640., 735.] } else { [1120., 760.] })
            .with_min_inner_size([400., 440.]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    if cfg!(target_os = "macos")
        && let egui_wgpu::WgpuSetup::CreateNew(setup) = &mut opts.wgpu_options.wgpu_setup
    {
        setup.instance_descriptor.backends = egui_wgpu::wgpu::Backends::METAL;
    }
    eframe::run_native(
        "Reachy · 离线交互实验台",
        opts,
        Box::new(move |cc| {
            if let Some(state) = &cc.wgpu_render_state {
                eprintln!(
                    "wgpu backend: {:?}, surface: {:?}",
                    state.adapter.get_info().backend,
                    state.target_format
                );
            }
            fonts(&cc.egui_ctx);
            let mut style = egui::Style {
                visuals: egui::Visuals {
                    override_text_color: Some(INK),
                    ..egui::Visuals::dark()
                },
                ..Default::default()
            };
            style.spacing.interact_size.y = 28.0;
            cc.egui_ctx.set_global_style(style);
            if compact {
                cc.egui_ctx.set_zoom_factor(1.25);
            }
            let mut demo = Demo::new()?;
            demo.command(
                0,
                Command::Policy(Policy {
                    mode: Mode::Auto,
                    cloud_text: false,
                    lan_audio: false,
                }),
            );
            Ok(Box::new(App {
                demo,
                clock: Instant::now(),
                replay: Replay::bundled(),
                replay_start: None,
                input: String::new(),
                settings: false,
                reduced: compact,
                scanlines: !compact,
                on: Mark::Eyes,
                off: Mark::Orbit,
                material: if compact {
                    Material::Solid
                } else {
                    Material::Frost
                },
                capture,
                capture_sent_at: None,
                example,
            }))
        }),
    )
}
