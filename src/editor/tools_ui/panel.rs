//! A single draft feeds the roll, isolated playback and Apply.
use super::*;
use crate::skin::parameters::{row, slide};
use std::sync::Arc;

const WIDTH: f32 = 584.;
const LIST: f32 = 222.;
const HEIGHT: f32 = 225.;

pub(crate) struct Panel {
    tab: u64,
    source: Project,
    clips: Vec<ClipId>,
    selection: Option<Vec<usize>>,
    recipe: Recipe,
    loaded: Recipe,
    at: usize,
    after: bool,
    draft: Result<Arc<chain::Draft>, String>,
    message: String,
    deleting: bool,
}

impl Studio {
    pub(crate) fn open_note_chain(&mut self, recipe: Recipe) {
        let clips = self.note_targets();
        if clips.is_empty() || self.selected().is_none_or(|c| c.sample.is_some()) {
            self.status = "Select a MIDI clip first".into();
            return;
        }
        if self.trial.is_some() {
            self.status = "Close the audio tool first".into();
            return;
        }
        let selection = (clips.len() == 1 && self.note.is_some()).then(|| self.note_indices());
        let mut panel = Panel {
            tab: self.active_tab_id(),
            source: self.project.clone(),
            clips,
            selection,
            loaded: recipe.clone(),
            recipe,
            at: 0,
            after: true,
            draft: Err(String::new()),
            message: String::new(),
            deleting: false,
        };
        panel.refresh();
        self.note_chain = Some(panel);
    }

    pub(crate) fn note_preview(&self) -> Option<Arc<chain::Draft>> {
        let p = self.note_chain.as_ref()?;
        if !p.after || self.active_tab_id() != p.tab || self.project != p.source {
            return None;
        }
        p.draft.as_ref().ok().cloned()
    }

    pub(crate) fn note_chain_window(&mut self, ctx: &Context) {
        if let Some(message) = self.note_presets.poll() {
            if let Some(panel) = &mut self.note_chain {
                panel.message.clear();
                panel.deleting = false;
            }
            self.status = message;
        }
        if self.note_presets.saving() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        if self.capture_target("note-chain") {
            self.open_note_chain(self.starters().remove(0));
        }
        let Some(mut panel) = self.note_chain.take() else {
            return;
        };
        if !panel.follow(self) {
            panel.dismiss(self, true);
            self.status =
                "The notes changed. Choose Note Chains → Resume Draft to try again.".into();
            return;
        }
        let mut close = false;
        let mut apply = false;
        let modal = Modal::new("note chain".into())
            .frame(
                Frame::window(&ctx.style())
                    .fill(FLOATING)
                    .inner_margin(Margin {
                        left: 16,
                        right: 16,
                        top: 0,
                        bottom: 14,
                    }),
            )
            .show(ctx, |ui| {
                ui.set_width(WIDTH);
                close = title_row(ui, "Note Chain", 16.);
                ui.spacing_mut().item_spacing = vec2(8., 7.);
                ui.add_space(3.);
                apply = panel.contents(ui, self);
            });
        if close || modal.should_close() {
            panel.dismiss(self, false);
        } else if apply {
            panel.stop(self);
            let Ok(result) = panel.draft else { return };
            self.commit_notes(Arc::unwrap_or_clone(result));
            if self
                .note_presets
                .draft
                .as_ref()
                .is_some_and(|d| d == &panel.loaded || d == &panel.recipe)
            {
                self.note_presets.draft = None;
            }
            if let Err(e) = self.note_presets.remember(&panel.recipe.steps) {
                self.status = format!("Applied notes. Could not save settings. {e}");
            }
        } else {
            self.note_chain = Some(panel);
        }
    }
}

impl Panel {
    // A Cue edit can arrive while the musician is adjusting a step. Only the
    // original notes are safe to address by index. Rebuild everything else.
    fn follow(&mut self, s: &mut Studio) -> bool {
        if self.tab != s.active_tab_id() {
            return false;
        }
        let current = s.note_targets();
        if current.len() != self.clips.len() {
            return false;
        }
        let same = |&(i, j): &ClipId, &(a, b): &ClipId| {
            let old = &self.source.tracks[i].clips[j];
            let new = &s.project.tracks[a].clips[b];
            old.id.0 == new.id.0 && old.notes == new.notes
        };
        if !self
            .clips
            .iter()
            .zip(&current)
            .all(|(old, new)| same(old, new))
        {
            return false;
        }
        if self.source != s.project || self.clips != current {
            self.clips = current;
            self.source = s.project.clone();
            self.refresh();
            if s.section.as_ref().is_some_and(|section| section.trial) {
                self.listen(s);
            }
        }
        true
    }

    fn dismiss(self, s: &mut Studio, conflict: bool) {
        self.stop(s);
        if !self.recipe.steps.is_empty()
            && (conflict || self.loaded != self.recipe || s.note_presets.draft.is_none())
        {
            s.note_presets.draft = Some(self.recipe);
        }
    }

    fn refresh(&mut self) {
        self.draft = chain::run(
            &self.source,
            &self.clips,
            self.selection.as_deref(),
            &self.recipe.steps,
        )
        .map(Arc::new)
        .map_err(|e| format!("{e:#}"));
    }

    fn stop(&self, s: &mut Studio) {
        if s.section.as_ref().is_some_and(|section| section.trial) {
            s.stop();
        }
    }

    fn listen(&self, s: &mut Studio) {
        let Ok(draft) = &self.draft else {
            self.stop(s);
            return;
        };
        let ids = self
            .clips
            .iter()
            .map(|&(i, j)| self.source.tracks[i].clips[j].id.0)
            .collect();
        let version = self.after.then(|| Arc::new(draft.song.clone()));
        s.listen_version(ids, version);
    }

    fn contents(&mut self, ui: &mut Ui, s: &mut Studio) -> bool {
        let previous = self.recipe.steps.clone();
        self.library(ui, s);
        ui.separator();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 14.;
            let layout = Layout::top_down(Align::Min);
            ui.allocate_ui_with_layout(vec2(LIST, HEIGHT), layout, |ui| {
                ui.set_width(LIST);
                self.list(ui, s);
            });
            let width = WIDTH - LIST - 14.;
            ui.allocate_ui_with_layout(vec2(width, HEIGHT), layout, |ui| {
                ui.set_width(width);
                let Some(step) = self.recipe.steps.get_mut(self.at) else {
                    ui.label(title("Build a Chain", 15.));
                    label(ui, "Add a step or open a preset. Each step uses the notes from the one before it.");
                    return;
                };
                ui.horizontal(|ui| {
                    ui.label(title(crate::language::tr(step.tool.name()), 17.));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let name = if step.enabled { "On" } else { "Off" };
                        ui.add(switch(&mut step.enabled, name, MINT))
                            .on_hover_text("Bypass this step");
                    });
                });
                ui.push_id((self.at, step.tool.name()), |ui| {
                    settings(ui, &mut step.tool, &s.project);
                });
            });
        });
        let changed = previous != self.recipe.steps;
        if changed {
            self.message.clear();
            self.deleting = false;
            self.refresh();
            ui.ctx().request_repaint();
        }
        let playing = s.section.as_ref().is_some_and(|section| section.trial);
        if changed && playing {
            self.listen(s);
        }
        ui.separator();
        let count = |p: &Project| {
            self.clips
                .iter()
                .map(|&(i, j)| p.tracks[i].clips[j].notes.len())
                .sum::<usize>()
        };
        let before = self
            .selection
            .as_ref()
            .map_or_else(|| count(&self.source), Vec::len);
        let (i, j) = self.clips[0];
        let clip = &self.source.tracks[i].clips[j];
        let scope = if self.clips.len() > 1 {
            format!("{} MIDI clips", self.clips.len())
        } else {
            let which = if self.selection.is_some() {
                "Selection"
            } else {
                "Whole Clip"
            };
            format!("{which} · {}", clip.name)
        };
        let mut ready = false;
        ui.horizontal(|ui| {
            ui.allocate_ui(vec2(342., 22.), |ui| {
                ui.add(Label::new(RichText::new(&scope).color(DIM)).truncate())
                    .on_hover_text(&scope);
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Ok(d) = &self.draft {
                    let after = d.selected.as_ref().map_or_else(|| count(&d.song), Vec::len);
                    ui.label(RichText::new(format!("{before} → {after} notes")).color(MINT));
                    ready = before > 0 && self.source != d.song;
                }
            });
        });
        let result = self.draft.as_ref().ok().map(|d| &d.song.tracks[i].clips[j]);
        picture(ui, clip, result, self.after);
        if let Some(e) = &s.note_presets.error {
            ui.add(Label::new(RichText::new(e).size(12.).color(AMBER)).truncate())
                .on_hover_text(e);
        }
        let message = if s.note_presets.saving() {
            "Saving note chains…"
        } else if !self.message.is_empty() {
            &self.message
        } else if self.recipe.steps.is_empty() {
            "Add a step to start."
        } else if let Err(e) = &self.draft {
            e
        } else if before == 0 {
            "Choose a clip with notes."
        } else if !ready {
            "These settings leave the notes unchanged."
        } else if self.clips.len() > 1 {
            "Preview shows the first clip. Loop plays all selected MIDI clips."
        } else {
            ""
        };
        let color = if self.draft.is_err() && !self.recipe.steps.is_empty() {
            AMBER
        } else {
            DIM
        };
        ui.add_sized(
            [WIDTH, 17.],
            Label::new(RichText::new(message).size(12.).color(color))
                .truncate()
                .halign(Align::Min),
        )
        .on_hover_text(message);
        let mut apply = false;
        ui.horizontal(|ui| {
            let (icon, name) = if playing {
                (Icon::Stop, "Stop")
            } else {
                (Icon::Loop, "Loop")
            };
            ui.add_enabled_ui(self.draft.is_ok() && before > 0, |ui| {
                if control(
                    ui,
                    icon,
                    name,
                    "Loop the selected clips in isolation",
                    RAISED,
                    MINT,
                )
                .clicked()
                {
                    if playing {
                        self.stop(s);
                    } else {
                        self.listen(s);
                    }
                }
                if segments(
                    ui,
                    &mut self.after,
                    &[
                        (false, crate::language::tr("Before")),
                        (true, crate::language::tr("After")),
                    ],
                ) {
                    if playing {
                        self.listen(s);
                    }
                    ui.ctx().request_repaint();
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_enabled_ui(ready, |ui| {
                    apply = primary(ui, crate::language::tr("Apply")).clicked();
                });
                if ui.ink_button(crate::language::tr("Cancel")).clicked() {
                    ui.close_kind(UiKind::Modal);
                }
            });
        });
        apply
    }

    fn library(&mut self, ui: &mut Ui, s: &mut Studio) {
        ui.horizontal(|ui| {
            ui.ink_menu_button("Presets", |ui| {
                ui.set_width(220.);
                if let Some(recipe) = s.choose_chain(ui) {
                    if self.recipe != self.loaded && !self.recipe.steps.is_empty() {
                        s.note_presets.draft = Some(self.recipe.clone());
                    }
                    self.loaded = recipe.clone();
                    self.recipe = recipe;
                    self.at = 0;
                    self.message.clear();
                    self.deleting = false;
                }
            });
            let input = TextEdit::singleline(&mut self.recipe.name)
                .hint_text("Name This Chain")
                .char_limit(presets::NAME)
                .desired_width(208.);
            if ui.add(input_box(input, false)).changed() {
                self.deleting = false;
                self.message.clear();
            }
            let name = self.recipe.name.trim();
            let exists = s.note_presets.chains().contains_key(name);
            if self.deleting {
                if ui.ink_button("Delete Preset").clicked() {
                    self.message = match s.note_presets.delete(name) {
                        Ok(()) => "Deleted preset".into(),
                        Err(e) => e.to_string(),
                    };
                    self.deleting = false;
                }
                if ui.ink_button("Keep").clicked() {
                    self.deleting = false;
                }
            } else {
                let enabled = !name.is_empty()
                    && !self.recipe.steps.is_empty()
                    && s.note_presets.error.is_none();
                if ui
                    .add_enabled(
                        enabled,
                        InkButton::new(if exists {
                            "Replace"
                        } else {
                            crate::language::tr("Save")
                        })
                        .leading(Icon::Save, DIM),
                    )
                    .clicked()
                {
                    self.message = match s.note_presets.save(name, &self.recipe.steps) {
                        Ok(()) => format!("Saved {name}"),
                        Err(e) => e.to_string(),
                    };
                }
                if exists
                    && s.note_presets.error.is_none()
                    && tool(ui, Icon::Trash, "Delete saved chain").clicked()
                {
                    self.deleting = true;
                }
            }
        });
    }

    fn list(&mut self, ui: &mut Ui, s: &Studio) {
        let steps = &mut self.recipe.steps;
        ui.horizontal(|ui| {
            ui.add_enabled_ui(steps.len() < MAX_STEPS, |ui| {
                ui.ink_menu_button(crate::language::tr("Add Step"), |ui| {
                    ui.set_width(202.);
                    ScrollArea::vertical().max_height(330.).show(ui, |ui| {
                        ui.vertical_centered_justified(|ui| {
                            let grooves = s
                                .project
                                .grooves
                                .iter()
                                .map(|g| Tool::Groove(g.clone(), 1.));
                            for t in s.tools().into_iter().chain(grooves) {
                                let name = match &t {
                                    Tool::Groove(g, _) => format!("Groove · {}", g.name),
                                    _ => crate::language::tr(t.name()).to_owned(),
                                };
                                if ui
                                    .add(InkButton::new(name.clone()).truncate())
                                    .on_hover_text(name)
                                    .clicked()
                                {
                                    self.at = steps.len();
                                    steps.push(t.into());
                                    ui.close();
                                }
                            }
                        });
                    });
                });
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                label(ui, &format!("{} / {MAX_STEPS}", steps.len()))
            });
        });
        let at = self.at;
        let follow = ui.data_mut(|d| {
            let id = Id::new("active note chain step");
            let old = d.get_temp::<usize>(id);
            d.insert_temp(id, at);
            old != Some(at)
        });
        ScrollArea::vertical()
            .id_salt("steps")
            .auto_shrink([false, false])
            .max_height(149.)
            .show(ui, |ui| {
                ui.set_width(LIST - 14.);
                ui.spacing_mut().item_spacing.y = 3.;
                ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
                    for (k, step) in steps.iter().enumerate() {
                        let name = format!("{}   {}", k + 1, crate::language::tr(step.tool.name()));
                        let text = RichText::new(name).color(if step.enabled { FG } else { DIM });
                        let hit = ui.add(
                            InkButton::selectable(k == self.at, text)
                                .min_size(vec2(0., 28.))
                                .truncate(),
                        );
                        if hit.clicked() {
                            self.at = k;
                        }
                        if follow && k == self.at && steps.len() > 4 {
                            hit.scroll_to_me(None);
                        }
                    }
                });
            });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            let at = self.at;
            let mut button = |enabled, icon, hint| {
                ui.add_enabled_ui(enabled, |ui| {
                    control(ui, icon, "", hint, RAISED, DIM).clicked()
                })
                .inner
            };
            if button(at > 0, Icon::Expand, "Move up") {
                steps.swap(at, at - 1);
                self.at -= 1;
            }
            if button(at + 1 < steps.len(), Icon::Collapse, "Move down") {
                steps.swap(at, at + 1);
                self.at += 1;
            }
            if button(
                !steps.is_empty() && steps.len() < MAX_STEPS,
                Icon::Copy,
                "Duplicate Step",
            ) {
                steps.insert(at + 1, steps[at].clone());
                self.at += 1;
            }
            if button(!steps.is_empty(), Icon::Trash, "Remove Step") {
                steps.remove(at);
                self.at = at.min(steps.len().saturating_sub(1));
            }
        });
    }
}

/// Show what will be heard on a common time and pitch scale.
fn picture(ui: &mut Ui, original: &Clip, result: Option<&Clip>, after: bool) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 72.), Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, 5., BASE);
    let area = r.shrink(6.);
    let x = |beat| area.left() + area.width() * beat / original.length;
    let mut stride = 1.;
    while original.length / stride > 64. {
        stride *= 2.;
    }
    for i in 1..(original.length / stride).ceil() as usize {
        let at = x(i as f32 * stride);
        line(&p, pos2(at, r.top()), pos2(at, r.bottom()), BORDER);
    }
    let (lo, hi) = original
        .notes
        .iter()
        .chain(result.into_iter().flat_map(|c| &c.notes))
        .fold((127, 0), |(lo, hi), n| (lo.min(n.pitch), hi.max(n.pitch)));
    let span = f32::from(hi.saturating_sub(lo)).max(1.);
    let draw = |c: &Clip, ink: Color32| {
        for n in c.notes.iter().step_by(c.notes.len().div_ceil(4096).max(1)) {
            let y = if lo == hi {
                area.center().y
            } else {
                area.bottom() - area.height() * f32::from(n.pitch - lo) / span
            };
            let a = x(n.start);
            let b = x(n.start + n.duration).min(area.right()).max(a + 1.);
            let bar = Rect::from_min_max(pos2(a, y - 1.8), pos2(b, y + 1.8));
            p.rect_filled(bar, 1., ink.gamma_multiply(0.3 + 0.7 * n.velocity));
        }
    };
    if after && let Some(c) = result {
        draw(original, DIM.gamma_multiply(0.45));
        draw(c, MINT);
    } else {
        draw(original, FG);
    }
}

pub(super) mod settings;
use settings::settings;
