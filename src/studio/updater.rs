//! One update action shared by Settings and the studio footer.
use super::*;
use crate::providers::Provider;
use crate::updates::{AppUpdate, Outcome, Target};

impl Studio {
    pub(in crate::studio) fn update_targets(&self) -> Vec<Target> {
        Provider::ALL
            .into_iter()
            .filter_map(|p| {
                let configured = self.producer.configured(p);
                if p.external() && !configured {
                    return None;
                }
                Some(Target {
                    provider: p,
                    configured,
                    busy: self.working_on(p) > 0
                        || self.producer.account(p).standing == crate::panel::Standing::Checking,
                    override_path: !self.producer.setup(p).executable.is_empty(),
                })
            })
            .collect()
    }

    pub(in crate::studio) fn update_all_button(&mut self, ui: &mut Ui) {
        let running = self.updates.running();
        let app = self.updates.app();
        let ready = matches!(app, AppUpdate::Ready(_));
        let busy = running
            || matches!(
                app,
                AppUpdate::Checking | AppUpdate::Downloading(..) | AppUpdate::Handoff(_)
            );
        let label = if running {
            "Updating…"
        } else if ready {
            "Restart to update"
        } else {
            "Update all"
        };
        let hint = if ready {
            "Save your work, install the verified update and reopen Vibe."
        } else {
            "Check Vibe and update installed clients used by Cue. Busy clients are skipped. Restart when you’re ready."
        };
        if ui
            .add_enabled(
                !busy,
                InkButton::new(RichText::new(label).color(MINT)).leading(Icon::Update, MINT),
            )
            .on_hover_text(hint)
            .on_disabled_hover_text("An update is already in progress.")
            .clicked()
        {
            self.settings_open = true;
            self.book.page = settings::Page::About;
            if ready {
                self.restart_to_update(ui.ctx());
            } else {
                self.updates.update_all(ui.ctx(), self.update_targets());
            }
        }
    }

    pub(super) fn update_controls(&mut self, ui: &mut Ui) {
        let batch = self.updates.batch();
        let app = self.updates.app();
        ui.horizontal(|ui| {
            ui.label(title("Updates", 15.));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.update_all_button(ui)
            });
        });
        label(
            ui,
            "Update Vibe and your Cue clients together. You choose when to restart.",
        );
        ui.add_space(4.);
        frame(Color32::from_white_alpha(9), 12, 10)
            .corner_radius(8.)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let (message, color) = match &app {
                    AppUpdate::Idle => ("Not checked yet".into(), DIM),
                    AppUpdate::Checking => ("Checking…".into(), DIM),
                    AppUpdate::UpToDate => ("Up to date".into(), MINT),
                    AppUpdate::Available(version) => (format!("{version} available"), MINT),
                    AppUpdate::Downloading(version, progress) => (
                        format!("Downloading {version}  ·  {:.0}%", 100. * progress),
                        DIM,
                    ),
                    AppUpdate::Ready(version) => (format!("{version} ready to install"), MINT),
                    AppUpdate::Handoff(_) => ("Finish in the installer".into(), DIM),
                    AppUpdate::Failed(_) => ("Update failed".into(), AMBER),
                };
                update_row(
                    ui,
                    &format!("Vibe {}", env!("CARGO_PKG_VERSION")),
                    &message,
                    color,
                );
                if let AppUpdate::Failed(error) = &app {
                    error_text(ui, error);
                }
                if let AppUpdate::Downloading(_, progress) = app {
                    ui.add(ProgressBar::new(progress).desired_height(5.).fill(MINT));
                }
                if batch.running || !batch.rows.is_empty() {
                    ui.separator();
                    if let Some(p) = batch.current {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.add(
                                Label::new(title(
                                    &format!(
                                        "{} of {}   ·   {}",
                                        batch.rows.len() + 1,
                                        batch.total,
                                        self.producer.provider_name(p)
                                    ),
                                    13.,
                                ))
                                .truncate(),
                            );
                        });
                        ui.add(
                            ProgressBar::new(batch.rows.len() as f32 / batch.total.max(1) as f32)
                                .desired_height(5.)
                                .fill(MINT),
                        );
                    } else if !batch.running {
                        let changed = batch
                            .rows
                            .iter()
                            .filter(|(_, o)| matches!(o, Outcome::Updated(_)))
                            .count();
                        let attention = batch
                            .rows
                            .iter()
                            .filter(|(_, o)| {
                                matches!(o, Outcome::Failed(_) | Outcome::Busy | Outcome::Missing)
                            })
                            .count();
                        let mut caption =
                            format!("{} clients  ·  {changed} updated", batch.rows.len());
                        if attention > 0 {
                            caption.push_str(&format!("  ·  {attention} need attention"));
                        }
                        ui.label(title(&caption, 13.));
                    }
                }
                for (p, outcome) in &batch.rows {
                    let (s, color) = match outcome {
                        Outcome::Updated(v) => (format!("Updated to {v}"), MINT),
                        Outcome::Current(v) => (format!("{v}  ·  Up to date"), MINT),
                        Outcome::Checked(v) => (format!("{v}  ·  Unchanged"), DIM),
                        Outcome::Managed(msg) => (msg.to_string(), DIM),
                        Outcome::Busy => ("In use  ·  Try again later".into(), AMBER),
                        Outcome::Missing => ("Client not found".into(), AMBER),
                        Outcome::Failed(_) => ("Update failed".into(), AMBER),
                    };
                    update_row(ui, &self.producer.provider_name(*p), &s, color);
                    if let Outcome::Failed(error) = outcome {
                        error_text(ui, error);
                    }
                }
            });
        let mut prefs = self.producer.studio_prefs();
        if ui
            .add(switch(
                &mut prefs.check_updates,
                "Check for Vibe updates at launch",
                ACCENT,
            ))
            .changed()
        {
            self.producer.set_studio_prefs(prefs);
        }
    }

    /// Keep the existing save and close flow for the install step.
    fn restart_to_update(&mut self, ctx: &Context) {
        if self.updates.running() {
            return;
        }
        match self.updates.install(ctx) {
            Ok(true) => self.queue(Action::Close),
            Ok(false) => self.status = "Finish the update in your software installer.".into(),
            Err(e) => self.error = Some(format!("{e:#}")),
        }
    }

    pub(super) fn update_badge(&mut self, ui: &mut Ui) {
        if self.updates.running() {
            if ui.ink_button("Updating…").clicked() {
                self.book.page = settings::Page::About;
                self.settings_open = true;
            }
        } else {
            self.update_all_button(ui);
        }
    }
}

fn error_text(ui: &mut Ui, error: &str) {
    ui.add(Label::new(RichText::new(error).color(AMBER).size(12.)).wrap());
}

fn update_row(ui: &mut Ui, name: &str, status: &str, color: Color32) {
    ui.horizontal(|ui| {
        let w = ui.available_width();
        let right = ui
            .painter()
            .layout_no_wrap(status.into(), FontId::proportional(12.5), color)
            .size()
            .x
            .min(w * 0.65);
        let left = (w - right - ui.spacing().item_spacing.x - 3.).max(48.);
        ui.allocate_ui_with_layout(
            vec2(left, 22.),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.add(Label::new(RichText::new(name).size(13.)).truncate())
                    .on_hover_text(name);
            },
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add(Label::new(RichText::new(status).color(color).size(12.5)).truncate())
                .on_hover_text(status);
        });
    });
}
