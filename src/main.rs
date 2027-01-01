mod icons;

use eframe::egui::{self, Color32, RichText};
use icons::Icon;
use lingobridge::audio::{self, Capture, Source};
use lingobridge::config::{Config, Voice};
use lingobridge::pipeline::{self, Caption, Event, Side, Utterance};
use lingobridge::speak;
use lingobridge::translate::{language_name, LANGUAGES};
use lingobridge::virtual_mic::{self, VirtualMic};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

const ACCENT: Color32 = Color32::from_rgb(112, 104, 240);
const STOP: Color32 = Color32::from_rgb(214, 84, 100);
const ON_FILL: Color32 = Color32::WHITE;

/// The colours that differ between the dark and light themes.
struct Palette {
    them: Color32,
    me: Color32,
    background: Color32,
    surface: Color32,
    control: Color32,
    hover: Color32,
    text: Color32,
    muted: Color32,
}

const DARK: Palette = Palette {
    them: Color32::from_rgb(108, 160, 255),
    me: Color32::from_rgb(94, 204, 160),
    background: Color32::from_rgb(17, 18, 24),
    surface: Color32::from_rgb(28, 30, 40),
    control: Color32::from_rgb(42, 45, 60),
    hover: Color32::from_rgb(56, 60, 80),
    text: Color32::WHITE,
    muted: Color32::from_rgb(148, 152, 170),
};

const LIGHT: Palette = Palette {
    them: Color32::from_rgb(34, 92, 204),
    me: Color32::from_rgb(18, 128, 90),
    background: Color32::from_rgb(243, 244, 249),
    surface: Color32::WHITE,
    control: Color32::from_rgb(230, 232, 241),
    hover: Color32::from_rgb(214, 217, 232),
    text: Color32::from_rgb(24, 26, 36),
    muted: Color32::from_rgb(92, 97, 118),
};

fn palette(ui: &egui::Ui) -> &'static Palette {
    if ui.visuals().dark_mode {
        &DARK
    } else {
        &LIGHT
    }
}

fn theme(light: bool) -> egui::Theme {
    if light {
        egui::Theme::Light
    } else {
        egui::Theme::Dark
    }
}

struct App {
    config: Config,
    saved: Config,
    them: Source,
    me: Source,
    apps: Vec<Source>,
    mics: Vec<Source>,
    events: Receiver<Event>,
    event_tx: Sender<Event>,
    worker: Sender<Utterance>,
    captures: Vec<Capture>,
    voice: Sender<speak::Job>,
    /// My translations, played into the virtual microphone.
    outgoing: Sender<speak::Job>,
    virtual_mic: Option<VirtualMic>,
    speaking: Arc<AtomicBool>,
    captions: Vec<Caption>,
    pending: Arc<AtomicUsize>,
    status: String,
    ready: bool,
    compact: bool,
    /// Where the window was before it became the subtitle bar.
    home: Option<egui::Pos2>,
}

impl App {
    fn new(ctx: &egui::Context) -> Self {
        add_fonts(ctx);
        add_style(ctx);
        let (event_tx, events) = channel();
        let (tx, repaint) = (event_tx.clone(), ctx.clone());
        let worker = pipeline::start_worker(Arc::new(move |e| {
            let _ = tx.send(e);
            repaint.request_repaint();
        }));
        let speaking: Arc<AtomicBool> = Arc::default();
        let (tx, repaint) = (event_tx.clone(), ctx.clone());
        let (tx2, repaint2) = (event_tx.clone(), ctx.clone());
        let outgoing = speak::start(Some(virtual_mic::SINK), Arc::default(), move |e| {
            let _ = tx2.send(Event::Error(e));
            repaint2.request_repaint();
        });
        virtual_mic::remove_stale();
        let voice = speak::start(None, speaking.clone(), move |e| {
            let _ = tx.send(Event::Error(e));
            repaint.request_repaint();
        });
        let config = Config::load();
        ctx.set_theme(theme(config.light));
        Self {
            saved: config.clone(),
            config,
            them: Source::SystemSound,
            me: Source::DefaultMic,
            apps: audio::apps(),
            mics: audio::mics(),
            events,
            event_tx,
            worker,
            captures: Vec::new(),
            voice,
            outgoing,
            virtual_mic: None,
            speaking,
            captions: Vec::new(),
            pending: Arc::default(),
            status: "Starting".into(),
            ready: false,
            compact: false,
            home: None,
        }
    }

    fn start(&mut self, ctx: &egui::Context) {
        let c = &self.config;
        let mut sides = Vec::new();
        if c.listen_to_them {
            let quiet = c.read_aloud && c.mute_original;
            sides.push((
                Side::Them,
                self.them.clone(),
                quiet,
                c.they_speak.clone(),
                c.theirs_into.clone(),
            ));
        }
        if c.listen_to_me {
            sides.push((
                Side::Me,
                self.me.clone(),
                false,
                Some(c.i_speak.clone()),
                c.mine_into.clone(),
            ));
        }
        for (side, source, quiet, spoken, target) in sides {
            let (pending, repaint) = (self.pending.clone(), ctx.clone());
            let (tx, end_repaint, label) = (self.event_tx.clone(), ctx.clone(), source.label().to_string());
            let capture = pipeline::listen(
                side,
                &source,
                quiet,
                spoken,
                target,
                self.worker.clone(),
                self.speaking.clone(),
                move || {
                    pending.fetch_add(1, Ordering::Relaxed);
                    repaint.request_repaint();
                },
                move || {
                    // Also sent after Stop, where it is harmless.
                    let _ = tx.send(Event::Status(format!("Stopped hearing {label}")));
                    end_repaint.request_repaint();
                },
            );
            match capture {
                Ok(capture) => self.captures.push(capture),
                Err(e) => self.status = format!("{e:#}"),
            }
        }
        if !self.captures.is_empty() {
            self.status = if self.config.listen_to_me
                && self.me == Source::DefaultMic
                && audio::default_mic_is_ours()
            {
                format!(
                    "Listening on another microphone: your system's default input is {}",
                    virtual_mic::NAME
                )
            } else {
                "Listening".into()
            };
        }
    }

    /// Switches between the full window and a frameless subtitle bar.
    fn set_compact(&mut self, ctx: &egui::Context, compact: bool) {
        use egui::ViewportCommand as Command;
        self.compact = compact;
        let (monitor, outer) = ctx.input(|i| (i.viewport().monitor_size, i.viewport().outer_rect));
        let size = if compact {
            egui::vec2(860.0, 210.0)
        } else {
            egui::vec2(920.0, 720.0)
        };
        let level = if compact {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        };
        ctx.send_viewport_cmd(Command::Decorations(!compact));
        ctx.send_viewport_cmd(Command::WindowLevel(level));
        ctx.send_viewport_cmd(Command::InnerSize(size));
        let position = if compact {
            self.home = outer.map(|r| r.min);
            // Low in the middle of the screen, where subtitles are expected.
            monitor.map(|m| egui::pos2((m.x - size.x) / 2.0, m.y - size.y - 70.0))
        } else {
            self.home.take()
        };
        if let Some(position) = position {
            ctx.send_viewport_cmd(Command::OuterPosition(position));
        }
    }

    fn status_dot(&self, ui: &mut egui::Ui) {
        let color = if !self.captures.is_empty() {
            palette(ui).me
        } else if self.ready {
            ACCENT
        } else {
            Color32::from_rgb(230, 180, 80)
        };
        let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
        ui.painter().circle_filled(rect.center(), 5.0, color);
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(bold("LingoBridge", 24.0).color(palette(ui).text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (icon, other) = if self.config.light {
                    (Icon::Moon, "dark")
                } else {
                    (Icon::Sun, "light")
                };
                if icon_button(ui, icon, &format!("Switch to the {other} theme")).clicked() {
                    self.config.light = !self.config.light;
                    ui.ctx().set_theme(theme(self.config.light));
                }
                if icon_button(
                    ui,
                    Icon::Subtitles,
                    "Subtitle bar: a small window that stays on top",
                )
                .clicked()
                {
                    self.set_compact(ui.ctx(), true);
                }
                ui.add_space(8.0);
                let pending = self.pending.load(Ordering::Relaxed);
                if pending > 0 {
                    ui.label(RichText::new(format!("translating {pending}")).color(palette(ui).muted));
                    ui.spinner();
                }
                ui.add(egui::Label::new(RichText::new(&self.status).color(palette(ui).muted)).truncate());
                self.status_dot(ui);
            });
        });
    }

    fn subtitle_bar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        // There is no title bar, so any empty spot moves the window.
        let drag = ui.interact(ui.max_rect(), ui.scope_id().with("drag"), egui::Sense::drag());
        if drag.drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        ui.horizontal(|ui| {
            self.status_dot(ui);
            let pending = self.pending.load(Ordering::Relaxed);
            let status = if pending > 0 {
                "Translating…"
            } else {
                &self.status
            };
            ui.add(
                egui::Label::new(RichText::new(status).size(12.0).color(palette(ui).muted)).selectable(false),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icon_button(ui, Icon::Window, "Back to the full window").clicked() {
                    self.set_compact(&ctx, false);
                }
                let running = !self.captures.is_empty();
                let (icon, hint) = if running {
                    (Icon::Stop, "Stop")
                } else {
                    (Icon::Play, "Start listening")
                };
                if icon_button(ui, icon, hint).clicked() {
                    if running {
                        self.captures.clear();
                        self.status = "Stopped".into();
                    } else if self.ready {
                        self.start(&ctx);
                    }
                }
                if ui
                    .add(egui::Button::new("A+").min_size(egui::vec2(34.0, 30.0)))
                    .on_hover_text("Larger text")
                    .clicked()
                {
                    self.config.text_size = (self.config.text_size + 2.0).min(44.0);
                }
                if ui
                    .add(egui::Button::new("A−").min_size(egui::vec2(34.0, 30.0)))
                    .on_hover_text("Smaller text")
                    .clicked()
                {
                    self.config.text_size = (self.config.text_size - 2.0).max(16.0);
                }
            });
        });
        let size = self.config.text_size;
        egui::ScrollArea::vertical()
            .stick_to_bottom(true)
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    // The newest line in full, the one before it faded for context.
                    let recent = &self.captions[self.captions.len().saturating_sub(2)..];
                    if recent.is_empty() {
                        ui.add_space(30.0);
                        ui.label(
                            RichText::new("Subtitles appear here")
                                .size(size)
                                .color(palette(ui).muted),
                        );
                    }
                    for (i, c) in recent.iter().enumerate() {
                        let newest = i + 1 == recent.len();
                        let color = if c.side == Side::Me {
                            palette(ui).me
                        } else {
                            palette(ui).them
                        };
                        let text = if c.translation.is_empty() {
                            &c.original
                        } else {
                            &c.translation
                        };
                        ui.add_space(4.0);
                        if newest {
                            ui.label(bold(text, size).color(palette(ui).text));
                            if !c.translation.is_empty() {
                                ui.label(RichText::new(&c.original).size(size * 0.6).color(color));
                            }
                        } else {
                            ui.label(RichText::new(text).size(size * 0.7).color(palette(ui).muted));
                        }
                    }
                });
            });
        let corner = egui::Rect::from_min_max(ui.max_rect().max - egui::vec2(16.0, 16.0), ui.max_rect().max);
        let grip = ui.interact(corner, ui.scope_id().with("resize"), egui::Sense::drag());
        if grip.drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(
                egui::viewport::ResizeDirection::SouthEast,
            ));
        }
        for offset in [4.0, 9.0] {
            let c = corner.max;
            ui.painter().line_segment(
                [c - egui::vec2(offset, 1.0), c - egui::vec2(1.0, offset)],
                (1.0, palette(ui).muted),
            );
        }
    }

    fn controls(&mut self, ui: &mut egui::Ui) {
        let running = !self.captures.is_empty();
        ui.add_enabled_ui(!running, |ui| {
            let colors = palette(ui);
            ui.columns(2, |columns| {
                let c = &mut self.config;
                card(
                    &mut columns[0],
                    (Icon::Headphones, "Them"),
                    "What you hear",
                    colors.them,
                    &mut c.listen_to_them,
                    |ui| {
                        row(ui, "Listen to", |ui| {
                            let others: Vec<Source> = self.apps.iter().chain(&self.mics).cloned().collect();
                            source_picker(ui, "them", &mut self.them, &Source::SystemSound, &others)
                        });
                        row(ui, "They speak", |ui| detect_picker(ui, &mut c.they_speak));
                        row(ui, "Show me in", |ui| {
                            language_picker(ui, "theirs_into", &mut c.theirs_into)
                        });
                        row(ui, "Read aloud", |ui| {
                            ui.checkbox(&mut c.read_aloud, "Speak it to me");
                            ui.add_enabled(
                                c.read_aloud,
                                egui::Checkbox::new(&mut c.mute_original, "Mute original"),
                            );
                        });
                    },
                );
                card(
                    &mut columns[1],
                    (Icon::Mic, "You"),
                    "What you say",
                    colors.me,
                    &mut c.listen_to_me,
                    |ui| {
                        row(ui, "Microphone", |ui| {
                            source_picker(ui, "me", &mut self.me, &Source::DefaultMic, &self.mics)
                        });
                        row(ui, "You speak", |ui| {
                            language_picker(ui, "i_speak", &mut c.i_speak)
                        });
                        row(ui, "Translate to", |ui| {
                            language_picker(ui, "mine_into", &mut c.mine_into)
                        });
                        row(ui, "Send voice", |ui| {
                            ui.checkbox(&mut c.speak_to_them, "Speak to the meeting");
                        });
                    },
                );
            });
        });
        if self.virtual_mic.is_some() {
            ui.label(
                RichText::new(format!(
                    "In your meeting app, choose the microphone {}.",
                    virtual_mic::NAME
                ))
                .color(palette(ui).me),
            );
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let size = egui::vec2(170.0, 36.0);
            let big = |text: &str, fill: Color32| {
                egui::Button::new(bold(text, 16.0).color(ON_FILL))
                    .fill(fill)
                    .min_size(size)
            };
            if running {
                let stop = ui.add(big("     Stop", STOP));
                draw_in(ui, &stop, Icon::Stop);
                if stop.clicked() {
                    self.captures.clear();
                    self.status = "Stopped".into();
                }
            } else {
                let can = self.ready && (self.config.listen_to_them || self.config.listen_to_me);
                let start = ui.add_enabled(can, big("     Start listening", ACCENT));
                draw_in(ui, &start, Icon::Play);
                if start.clicked() {
                    let ctx = ui.ctx().clone();
                    self.start(&ctx);
                }
            }
            ui.add_space(16.0);
            draw_icon(ui, Icon::Speaker, palette(ui).muted).on_hover_text("Voice");
            let voice = &mut self.config.voice;
            let name = |v: Voice| {
                if v == Voice::Match {
                    "Match speaker".to_string()
                } else {
                    format!("{v:?}")
                }
            };
            egui::ComboBox::from_id_salt("voice")
                .selected_text(name(*voice))
                .show_ui(ui, |ui| {
                    for v in [Voice::Match, Voice::Female, Voice::Male] {
                        ui.selectable_value(voice, v, name(v));
                    }
                });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let any = !self.captions.is_empty();
                if enabled_icon(ui, any, Icon::Download, "Save transcript").clicked() {
                    self.status = match save_transcript(&self.captions) {
                        Ok(path) => format!("Saved {path}"),
                        Err(e) => format!("Could not save: {e}"),
                    };
                }
                if enabled_icon(ui, any, Icon::Trash, "Clear captions").clicked() {
                    self.captions.clear();
                }
                if enabled_icon(ui, !running, Icon::Refresh, "Refresh the list of audio sources").clicked() {
                    self.apps = audio::apps();
                    self.mics = audio::mics();
                }
            });
        });
    }
}

impl eframe::App for App {
    fn on_exit(&mut self) {
        // Give muted apps their sound back and remove the virtual microphone.
        self.captures.clear();
        self.virtual_mic = None;
    }

    fn logic(&mut self, _: &egui::Context, _: &mut eframe::Frame) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Status(s) => self.status = s,
                Event::Ready => {
                    self.ready = true;
                    self.status = "Ready".into();
                }
                Event::Caption(c) => {
                    let wanted = self.config.read_aloud && c.side == Side::Them && !self.captures.is_empty();
                    if wanted && !c.translation.is_empty() {
                        let female = self.config.voice.female(c.pitch);
                        let _ = self.voice.send(speak::Job {
                            text: c.translation.clone(),
                            language: c.target.clone(),
                            female,
                        });
                    }
                    if self.virtual_mic.is_some() && c.side == Side::Me && !self.captures.is_empty() {
                        // Untranslated if both languages match, so they are never left with silence.
                        let text = if c.translation.is_empty() {
                            &c.original
                        } else {
                            &c.translation
                        };
                        let female = self.config.voice.female(c.pitch);
                        let _ = self.outgoing.send(speak::Job {
                            text: text.clone(),
                            language: c.target.clone(),
                            female,
                        });
                    }
                    self.captions.push(c);
                }
                Event::Error(e) => self.status = e,
                Event::Done => {
                    self.pending.fetch_sub(1, Ordering::Relaxed);
                }
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let bar = egui::Frame::new().fill(palette(ui).background).inner_margin(16.0);
        if self.compact {
            let frame = bar
                .inner_margin(12.0)
                .stroke((1.0, palette(ui).surface.gamma_multiply(2.0)));
            egui::CentralPanel::default()
                .frame(frame)
                .show(ui, |ui| self.subtitle_bar(ui));
        } else {
            egui::Panel::top("top")
                .frame(bar)
                .show_separator_line(false)
                .show(ui, |ui| {
                    self.header(ui);
                    ui.add_space(10.0);
                    self.controls(ui);
                });
            egui::CentralPanel::default().frame(bar).show(ui, |ui| {
            if self.captions.is_empty() {
                ui.centered_and_justified(|ui| {
                    let hint = if self.captures.is_empty() {
                        "Pick your languages, then press Start listening.\nHeadphones keep the other side out of your microphone."
                    } else {
                        "Listening. Captions appear after each pause."
                    };
                    ui.label(RichText::new(hint).size(16.0).color(palette(ui).muted));
                });
                return;
            }
            egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink(false).show(ui, |ui| {
                for c in &self.captions {
                    show_caption(ui, c, self.config.text_size);
                }
            });
        });
        }
        let wanted = self.config.speak_to_them && self.config.listen_to_me;
        if wanted != self.virtual_mic.is_some() {
            self.virtual_mic = None;
            if wanted {
                match VirtualMic::create() {
                    Ok(mic) => self.virtual_mic = Some(mic),
                    Err(e) => {
                        self.status = format!("{e:#}");
                        self.config.speak_to_them = false;
                    }
                }
            }
            ui.ctx().request_repaint();
        }
        // Save once settings change, so a crash or kill does not lose them.
        if self.config != self.saved {
            self.config.save();
            self.saved = self.config.clone();
        }
    }
}

/// Speech bubbles: theirs on the left, yours on the right.
fn show_caption(ui: &mut egui::Ui, c: &Caption, size: f32) {
    let (who, color, align) = match c.side {
        Side::Them => ("Them", palette(ui).them, egui::Align::Min),
        Side::Me => ("You", palette(ui).me, egui::Align::Max),
    };
    ui.with_layout(egui::Layout::top_down(align), |ui| {
        let width = ui.available_width() * 0.78;
        egui::Frame::new()
            .fill(palette(ui).surface.lerp_to_gamma(color, 0.08))
            .corner_radius(14.0)
            .inner_margin(egui::Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_max_width(width);
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.label(bold(&format!("{who} · {}", language_name(&c.language)), 12.0).color(color));
                let size = size * 0.8;
                if c.translation.is_empty() {
                    ui.label(RichText::new(&c.original).size(size).color(palette(ui).text));
                } else {
                    ui.label(RichText::new(&c.translation).size(size).color(palette(ui).text));
                    ui.label(
                        RichText::new(&c.original)
                            .size(size * 0.72)
                            .color(palette(ui).muted),
                    );
                }
            });
    });
    ui.add_space(8.0);
}

fn card(
    ui: &mut egui::Ui,
    (icon, title): (Icon, &str),
    subtitle: &str,
    color: Color32,
    enabled: &mut bool,
    rows: impl FnOnce(&mut egui::Ui),
) {
    egui::Frame::new()
        .fill(palette(ui).surface)
        .corner_radius(14.0)
        .inner_margin(14.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                draw_icon(ui, icon, color);
                ui.label(bold(title, 17.0).color(color));
                ui.label(RichText::new(subtitle).color(palette(ui).muted));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.checkbox(enabled, "On")
                });
            });
            ui.add_space(6.0);
            ui.add_enabled_ui(*enabled, rows);
        });
}

fn row(ui: &mut egui::Ui, label: &str, picker: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(92.0, ui.spacing().interact_size.y),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(92.0);
                ui.label(RichText::new(label).color(palette(ui).muted));
            },
        );
        picker(ui);
    });
}

fn detect_picker(ui: &mut egui::Ui, code: &mut Option<String>) {
    egui::ComboBox::from_id_salt("they_speak")
        .width(ui.available_width())
        .selected_text(code.as_deref().map_or("Detect automatically", language_name))
        .show_ui(ui, |ui| {
            ui.selectable_value(code, None, "Detect automatically");
            for (iso, name, _) in LANGUAGES {
                ui.selectable_value(code, Some(iso.to_string()), *name);
            }
        });
}

fn language_picker(ui: &mut egui::Ui, id: &str, code: &mut String) {
    egui::ComboBox::from_id_salt(id)
        .width(ui.available_width())
        .selected_text(language_name(code).to_string())
        .show_ui(ui, |ui| {
            for (iso, name, _) in LANGUAGES {
                ui.selectable_value(code, iso.to_string(), *name);
            }
        });
}

fn source_picker(ui: &mut egui::Ui, id: &str, selected: &mut Source, default: &Source, others: &[Source]) {
    egui::ComboBox::from_id_salt(id)
        .width(ui.available_width())
        .truncate()
        .selected_text(selected.label().to_string())
        .show_ui(ui, |ui| {
            for source in std::iter::once(default).chain(others) {
                ui.selectable_value(selected, source.clone(), source.label());
            }
        });
}

fn add_style(ctx: &egui::Context) {
    for (light, p) in [(false, &DARK), (true, &LIGHT)] {
        ctx.style_mut_of(theme(light), |style| {
            style.spacing.item_spacing = egui::vec2(8.0, 8.0);
            style.spacing.button_padding = egui::vec2(12.0, 6.0);
            style.spacing.interact_size.y = 28.0;
            style.interaction.selectable_labels = false;
            for font in style.text_styles.values_mut() {
                font.size += 1.0;
            }
            let v = &mut style.visuals;
            v.panel_fill = p.background;
            v.window_fill = p.surface;
            v.selection.bg_fill = ACCENT;
            v.selection.stroke.color = ON_FILL;
            for w in [
                &mut v.widgets.inactive,
                &mut v.widgets.hovered,
                &mut v.widgets.active,
                &mut v.widgets.open,
            ] {
                w.corner_radius = 8.into();
            }
            v.widgets.inactive.weak_bg_fill = p.control;
            v.widgets.inactive.bg_fill = p.control;
            v.widgets.hovered.weak_bg_fill = p.hover;
        });
    }
}

fn save_transcript(captions: &[Caption]) -> std::io::Result<String> {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let path = format!(
        "{}/lingobridge-{secs}.txt",
        std::env::var("HOME").unwrap_or_else(|_| ".".into())
    );
    let text: String = captions
        .iter()
        .map(|c| {
            let who = if c.side == Side::Me { "Me" } else { "Them" };
            let mut entry = format!("{who} ({}): {}\n", language_name(&c.language), c.original);
            if !c.translation.is_empty() {
                entry += &format!("  {}: {}\n", language_name(&c.target), c.translation);
            }
            entry
        })
        .collect();
    std::fs::write(&path, text)?;
    Ok(path)
}

/// A square button showing only an icon; `hint` says what it does on hover.
fn icon_button(ui: &mut egui::Ui, icon: Icon, hint: &str) -> egui::Response {
    enabled_icon(ui, true, icon, hint)
}

fn enabled_icon(ui: &mut egui::Ui, enabled: bool, icon: Icon, hint: &str) -> egui::Response {
    let button = egui::Button::new("").min_size(egui::vec2(34.0, 30.0));
    let response = ui.add_enabled(enabled, button);
    let color = ui.style().interact(&response).fg_stroke.color;
    let color = if enabled { color } else { color.gamma_multiply(0.4) };
    icons::paint(
        ui.painter(),
        egui::Rect::from_center_size(response.rect.center(), egui::vec2(18.0, 18.0)),
        icon,
        color,
    );
    response.on_hover_text(hint).on_disabled_hover_text(hint)
}

/// An icon at the left of a filled button.
fn draw_in(ui: &egui::Ui, button: &egui::Response, icon: Icon) {
    let center = egui::pos2(button.rect.left() + 26.0, button.rect.center().y);
    let color = if button.enabled() {
        ON_FILL
    } else {
        ON_FILL.gamma_multiply(0.5)
    };
    icons::paint(
        ui.painter(),
        egui::Rect::from_center_size(center, egui::vec2(16.0, 16.0)),
        icon,
        color,
    );
}

fn draw_icon(ui: &mut egui::Ui, icon: Icon, color: Color32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::hover());
    icons::paint(ui.painter(), rect, icon, color);
    response
}

fn bold(text: &str, size: f32) -> RichText {
    RichText::new(text).font(egui::FontId::new(size, egui::FontFamily::Name("bold".into())))
}

/// Noto Sans for text, plus the system Noto fonts for the other scripts.
fn add_fonts(ctx: &egui::Context) {
    let noto = "/usr/share/fonts/truetype/noto/NotoSans";
    let mut fonts = egui::FontDefinitions::default();
    let mut load = |file: String| {
        let bytes = std::fs::read(&file)
            .map_err(|_| eprintln!("font not found: {file}"))
            .ok()?;
        fonts
            .font_data
            .insert(file.clone(), Arc::new(egui::FontData::from_owned(bytes)));
        Some(file)
    };
    let regular = load(format!("{noto}-Regular.ttf"));
    let heavy = load(format!("{noto}-Bold.ttf"));
    let mut scripts: Vec<String> = ["Devanagari", "Arabic", "Bengali", "Tamil", "Thai"]
        .iter()
        .filter_map(|s| load(format!("{noto}{s}-Regular.ttf")))
        .collect();
    scripts.extend(load(
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc".into(),
    ));
    let proportional = fonts.families.entry(egui::FontFamily::Proportional).or_default();
    if let Some(regular) = regular {
        proportional.insert(0, regular);
    }
    proportional.extend(scripts.clone());
    let mut heading = proportional.clone();
    if let Some(heavy) = heavy {
        heading.insert(0, heavy);
    }
    fonts
        .families
        .entry(egui::FontFamily::Monospace)
        .or_default()
        .extend(scripts);
    fonts
        .families
        .insert(egui::FontFamily::Name("bold".into()), heading);
    ctx.set_fonts(fonts);
}

fn main() -> eframe::Result {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/lingobridge.png")).ok();
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([920.0, 720.0])
            .with_min_inner_size([520.0, 140.0])
            .with_title("LingoBridge")
            // Matches lingobridge.desktop, so the taskbar shows the right icon.
            .with_app_id("lingobridge"),
        ..Default::default()
    };
    if let Some(icon) = icon {
        options.viewport = options.viewport.with_icon(icon);
    }
    eframe::run_native(
        "lingobridge",
        options,
        Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))),
    )
}
