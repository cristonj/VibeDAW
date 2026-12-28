//! Provider directory and connection editor. Only Connect runs a client.
use super::*;
use crate::providers::Setup;
use crate::studio::picker::Dialog;

#[derive(Default)]
pub(super) struct Browser {
    open: bool,
    search: String,
    filter: usize,
    edit: Option<Provider>,
    draft: Setup,
    remove: bool,
}
impl Browser {
    pub(super) fn open(&mut self) {
        *self = Self {
            open: true,
            ..Default::default()
        };
    }
    fn edit(&mut self, p: Provider, draft: Setup) {
        self.open = true;
        self.edit = Some(p);
        self.draft = draft;
        self.remove = false;
    }
}
impl Asked {
    pub(in crate::studio::settings) fn browsing(&self) -> bool {
        self.browser.open
    }
}
fn badge(ui: &mut Ui, p: Provider) {
    let (rect, _) = ui.allocate_exact_size(vec2(32., 32.), Sense::hover());
    let (glyph, ink) = match p {
        Provider::OpenCode => ("OC", MINT),
        Provider::Grok => ("x", FG),
        Provider::Muse => ("M", VIOLET),
        Provider::Copilot => ("GH", FG),
        Provider::Mistral => ("M", AMBER),
        Provider::Kimi => ("K", MINT),
        Provider::Qwen => ("Q", VIOLET),
        Provider::Kiro => ("Ki", VIOLET),
        Provider::Droid => ("D", AMBER),
        Provider::Junie => ("J", PINK),
        Provider::Goose => ("G", FG),
        Provider::Pi => ("π", AMBER),
        Provider::Ollama => ("O", MINT),
        Provider::LmStudio => ("LM", MINT),
        Provider::Vllm => ("vL", MINT),
        _ => (">_", VIOLET),
    };
    ui.painter().rect_filled(rect, 8., ink.gamma_multiply(0.13));
    let g = ui
        .painter()
        .layout_no_wrap(glyph.to_owned(), bold(14.), ink);
    ui.painter()
        .galley(ink_origin(&g, rect.center(), Align::Center), g, ink);
}
fn field(ui: &mut Ui, value: &mut String, hint: &str) {
    ui.add(
        TextEdit::singleline(value)
            .hint_text(hint)
            .desired_width(f32::INFINITY),
    );
}

impl Studio {
    pub(super) fn provider_catalog(&mut self, ui: &mut Ui) {
        let browser = &mut self.book.providers.browser;
        if let Some(p) = browser.edit {
            self.provider_editor(ui, p);
            return;
        }
        ui.horizontal(|ui| {
            ui.label(title("Add provider", 16.));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.ink_button("Done").clicked() {
                    browser.open = false;
                }
            });
        });
        ui.add_space(2.);
        let search = ui.add(
            TextEdit::singleline(&mut browser.search)
                .hint_text("Find a provider or local server")
                .desired_width(f32::INFINITY)
                .char_limit(64),
        );
        let query = browser.search.trim().to_lowercase();
        ui.horizontal(|ui| {
            for (i, label) in ["All", "Local", "Agents"].iter().enumerate() {
                if tab(ui, label, browser.filter == i).clicked() {
                    browser.filter = i;
                }
            }
            if !query.is_empty() && ui.ink_button("Clear").clicked() {
                browser.search.clear();
                search.request_focus();
            }
        });
        let custom = Provider::ALL
            .into_iter()
            .find(|&p| p.custom() && !self.producer.configured(p));
        let mut found = false;
        for (group_name, group_id) in [("On this computer", 1), ("Agent clients", 2)] {
            if browser.filter != 0 && browser.filter != group_id {
                continue;
            }
            let mut heading = false;
            for p in Provider::ALL.into_iter().filter(|p| {
                p.external()
                    && (p.port().is_some() == (group_id == 1))
                    && (!p.custom() || Some(*p) == custom)
            }) {
                let name = if p.custom() { "Custom ACP" } else { p.title() };
                let info = if let Some(port) = p.port() {
                    format!("Local server · 127.0.0.1:{port}")
                } else if let Some(preset) = p.preset() {
                    format!("{} {}", preset.binary, preset.args.join(" "))
                        .trim()
                        .to_owned()
                } else if p.custom() {
                    "Run a trusted local command".into()
                } else {
                    match p {
                        Provider::OpenCode => "Multiple providers",
                        Provider::Grok => "Grok Build",
                        _ => "Muse Code",
                    }
                    .into()
                };
                if !format!("{name} {info} {group_name}")
                    .to_lowercase()
                    .contains(&query)
                {
                    continue;
                }
                if !heading {
                    group(ui, group_name);
                    heading = true;
                }
                let ready = self.producer.connected(p).is_some();
                let configured = self.producer.configured(p);
                let mut choose = false;
                ui.push_id(p, |ui| {
                    ui.horizontal(|ui| {
                        badge(ui, p);
                        let width = (ui.available_width() - 108.).max(70.);
                        ui.allocate_ui_with_layout(
                            vec2(width, 36.),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.spacing_mut().item_spacing.y = 1.;
                                ui.add(Label::new(title(name, 14.)).truncate());
                                ui.add(
                                    Label::new(RichText::new(&info).size(12.).color(DIM))
                                        .truncate(),
                                )
                                .on_hover_text(info);
                            },
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let action = if ready {
                                "Connected"
                            } else if configured {
                                "Manage"
                            } else {
                                "Set up"
                            };
                            if ui
                                .ink_button(if ready {
                                    RichText::new(action).color(MINT)
                                } else {
                                    RichText::new(action)
                                })
                                .clicked()
                            {
                                choose = true;
                            }
                        });
                    });
                    ui.separator();
                });
                if choose {
                    if configured {
                        self.producer.providers_wanted = Some(p);
                        browser.open = false;
                    } else {
                        browser.edit(p, self.producer.setup(p));
                    }
                }
                found = true;
            }
        }
        if !found {
            label(
                ui,
                "No providers match. Try a different name or use Custom ACP.",
            );
        }
        if custom.is_none() && browser.filter != 1 {
            label(
                ui,
                "All eight custom connections are in use. Remove one to add another.",
            );
        }
    }

    fn provider_editor(&mut self, ui: &mut Ui, p: Provider) {
        let locked = self.working_on(p) > 0 || crate::updates::installing(p);
        let existing = self.producer.configured(p);
        let browser = &mut self.book.providers.browser;
        ui.horizontal(|ui| {
            if ui.ink_button("Back").clicked() {
                if existing {
                    self.producer.providers_wanted = Some(p);
                    browser.open = false;
                }
                browser.edit = None;
            }
            ui.label(title(p.title(), 15.));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.hyperlink_to("Setup guide", p.install());
            });
        });
        ui.add_space(5.);
        label(ui, p.hint());
        let mut browse = false;
        let draft = &mut browser.draft;
        if let Some(port) = p.port() {
            group(ui, "Server on this computer");
            ui.horizontal(|ui| {
                ui.monospace("http://127.0.0.1:");
                ui.add(
                    DragValue::new(draft.port.get_or_insert(port))
                        .range(1..=65535)
                        .speed(1.),
                );
                if ui.ink_button("Reset port").clicked() {
                    draft.port = Some(port);
                }
            });
            ui.add_space(6.);
            ui.checkbox(&mut draft.text_only, "Text-only mode");
            label(
                ui,
                "For models without tool calling. Cue can still apply structured edits.",
            );
            ui.add_space(4.);
            label(
                ui,
                "Only this computer is contacted by Cue. Use a locally hosted model to keep the song offline.",
            );
        } else {
            if p.custom() {
                group(ui, "Display name");
                field(ui, &mut draft.label, "My agent");
            }
            group(
                ui,
                if p.custom() {
                    "Executable"
                } else {
                    "Executable override"
                },
            );
            ui.horizontal(|ui| {
                let hint = p
                    .preset()
                    .map_or("Full path to the executable", |c| c.binary);
                ui.add(
                    TextEdit::singleline(&mut draft.executable)
                        .desired_width((ui.available_width() - 100.).max(90.))
                        .hint_text(if p.custom() {
                            hint.to_owned()
                        } else {
                            format!("Auto-detect · {hint}")
                        }),
                );
                if ui.ink_button("Browse…").clicked() {
                    browse = true;
                }
            });
            if p.custom() {
                group(ui, "Arguments · one per line");
                ui.add(
                    TextEdit::multiline(&mut draft.arguments)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY)
                        .font(TextStyle::Monospace)
                        .hint_text("--acp"),
                );
            }
            ui.add_space(6.);
            label(
                ui,
                "Connecting runs the client with your account’s permissions. Review its tools and extensions before sharing a song.",
            );
        }
        ui.add_space(8.);
        let mut error = draft.validate(p).err().map(|e| e.to_string());
        if p.custom()
            && Provider::ALL.into_iter().any(|other| {
                other != p
                    && self
                        .producer
                        .provider_name(other)
                        .eq_ignore_ascii_case(&draft.title(p))
            })
        {
            error = Some("Choose a unique provider name.".into());
        }
        if let Some(e) = &error {
            ui.add(Label::new(RichText::new(e).color(AMBER)).wrap());
        }
        let mut save = false;
        let mut remove = false;
        ui.horizontal_wrapped(|ui| {
            if browser.remove {
                if ui.ink_button("Remove connection").clicked() {
                    remove = true;
                }
                if ui.ink_button("Cancel").clicked() {
                    browser.remove = false;
                }
                return;
            }
            if ui
                .add_enabled(
                    !locked && error.is_none(),
                    InkButton::new(
                        RichText::new(if existing {
                            "Save and connect"
                        } else {
                            "Connect"
                        })
                        .color(MINT),
                    ),
                )
                .on_disabled_hover_text(if locked {
                    BUSY
                } else {
                    "Check the fields above."
                })
                .clicked()
            {
                save = true;
            }
            if ui.ink_button("Cancel").clicked() {
                browser.open = false;
            }
            if existing && ui.add_enabled(!locked, InkButton::new("Remove…")).clicked() {
                browser.remove = true;
            }
        });
        if save {
            self.producer.configure_provider(p, draft.clone());
            self.producer.providers_wanted = Some(p);
            browser.open = false;
        } else if remove && !locked {
            self.producer.remove_provider(p);
            browser.open = false;
        }
        if browse {
            self.ask_path(
                Dialog::file().title("Choose an ACP client"),
                move |s, path| {
                    let b = &mut s.book.providers.browser;
                    if b.edit == Some(p) {
                        b.draft.executable = path.display().to_string();
                    }
                    Ok(())
                },
            );
        }
    }

    pub(super) fn external_card(&mut self, ui: &mut Ui, p: Provider) {
        let account = self.producer.account(p);
        let status = account.standing;
        let locked = self.working_on(p) > 0 || crate::updates::installing(p);
        let setup = self.producer.setup(p);
        let name = setup.title(p);
        let n = self.producer.connected(p).map_or(0, |c| c.models.len());
        let checking = status == Standing::Checking;
        let ready = status == Standing::Connected;
        let endpoint = p
            .port()
            .map(|port| format!("127.0.0.1:{}", setup.port.unwrap_or(port)));
        let hint = if checking {
            "Checking connection…".into()
        } else if ready {
            let model_count = if n == 1 {
                "1 model".into()
            } else {
                format!("{n} models")
            };
            format!(
                "{model_count} · {}",
                endpoint.unwrap_or_else(|| if p == Provider::OpenCode {
                    "The provider before the slash handles billing".into()
                } else {
                    "Connected".into()
                })
            )
        } else if status == Standing::Disconnected {
            "Turned off in Vibe".into()
        } else {
            p.hint().into()
        };
        let mut config = false;
        frame(Color32::from_white_alpha(9), 13, 10)
            .corner_radius(9.)
            .stroke(Stroke::new(1_f32, Color32::from_white_alpha(20)))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = vec2(8., 5.);
                ui.horizontal(|ui| {
                    badge(ui, p);
                    let w = (ui.available_width() - 64.).max(90.);
                    ui.allocate_ui_with_layout(vec2(w, 36.), Layout::top_down(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 1.;
                        ui.add(Label::new(title(&name, 14.5)).truncate())
                            .on_hover_text(&name);
                        ui.add(
                            Label::new(RichText::new(&hint).size(12.).color(if ready {
                                MINT
                            } else {
                                DIM
                            }))
                            .truncate(),
                        )
                        .on_hover_text(&hint);
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let mut on = checking || ready;
                        if ui
                            .add_enabled(!locked, switch(&mut on, "", MINT))
                            .on_hover_text("Use this provider in Cue")
                            .on_disabled_hover_text(BUSY)
                            .changed()
                        {
                            if on {
                                self.producer.sign_in(p);
                            } else {
                                self.producer.leave(p);
                            }
                        }
                    });
                });
                if let Some(error) = account.problem {
                    ui.add(Label::new(RichText::new(error).size(12.).color(AMBER)).wrap());
                }
                ui.horizontal_wrapped(|ui| {
                    if checking {
                        ui.spinner();
                        if ui.ink_button("Cancel").clicked() {
                            self.producer.leave(p);
                        }
                    } else if ui
                        .add_enabled(
                            !locked,
                            InkButton::new(if ready { "Refresh models" } else { "Connect" }),
                        )
                        .on_disabled_hover_text(BUSY)
                        .clicked()
                    {
                        self.producer.sign_in(p);
                    }
                    if ui
                        .add_enabled(!locked && !checking, InkButton::new("Configure"))
                        .clicked()
                    {
                        config = true;
                    }
                    if let Some(v) = self.updates.client(p).version() {
                        ui.label(RichText::new(v).size(12.).color(DIM));
                    }
                    if !ready {
                        ui.hyperlink_to("Setup guide", p.install());
                    }
                });
            });
        if config {
            self.book.providers.browser.edit(p, setup);
        }
    }
}
