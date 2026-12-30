//! Piano roll, drum grid and note context menu share one set of tools.
use super::*;
use crate::edit::{
    self, ClipId,
    chain::{self, MAX_STEPS, Rhythm, Step, Tool},
};
pub(super) use crate::skin::submenu;
use note_menu::Command;
use tools::Direction;

mod panel;
mod presets;
pub(crate) use panel::Panel;
pub(super) use panel::settings::rhythm_controls;
pub(crate) use presets::Library;

const GHOST_NOTES_ID: &str = "roll-ghost-notes";
pub(super) fn ghost_notes(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp(Id::new(GHOST_NOTES_ID)).unwrap_or(false))
}

#[derive(Clone, PartialEq)]
pub(crate) struct Recipe {
    pub name: String,
    steps: Vec<Step>,
}

impl Recipe {
    fn single(tool: Tool) -> Self {
        Self {
            name: String::new(),
            steps: vec![tool.into()],
        }
    }
}

fn accent() -> Tool {
    Tool::Accent {
        every: 4,
        offset: 0,
        gain: 1.3,
    }
}
fn harmony() -> Tool {
    Tool::Harmonize {
        interval: 7,
        degrees: false,
        level: 0.7,
    }
}
fn echo() -> Tool {
    Tool::Echo {
        repeats: 2,
        spacing: 0.5,
        decay: 0.6,
    }
}
fn humanize() -> Tool {
    Tool::Humanize {
        beats: 0.02,
        velocity: 0.08,
        seed: 1,
    }
}
fn rhythm() -> Tool {
    Tool::Rhythm(Rhythm::default(), 0.75)
}

impl Studio {
    pub(super) fn piano_tools(&mut self, ui: &mut Ui) {
        let hit = ui.add(InkButton::new("Tools").dropdown());
        if self.capture_target("tools") {
            Popup::open_id(ui.ctx(), Popup::default_response_id(&hit));
        }
        Popup::menu(&hit)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                let mut cmd = None;
                controls(ui, self, &mut cmd);
                if let Some(cmd) = cmd {
                    self.note_command(cmd, ui.ctx(), 0., 0, &mut None);
                }
            });
    }

    fn note_targets(&self) -> Vec<ClipId> {
        let Some(j) = self.clip else { return vec![] };
        let mut ids = vec![(self.track, j)];
        if self.clips_selected.len() > 1 && self.clips_selected.contains(&(self.track, j)) {
            ids.extend(
                self.clips_selected
                    .iter()
                    .copied()
                    .filter(|&id| id != (self.track, j)),
            );
        }
        ids.retain(|&(i, j)| {
            self.project
                .tracks
                .get(i)
                .and_then(|t| t.clips.get(j))
                .is_some_and(|c| c.sample.is_none())
        });
        ids
    }

    fn melodic_tools(&self) -> bool {
        !self
            .note_targets()
            .iter()
            .any(|&(i, _)| self.project.tracks[i].sound == Sound::Drums)
    }

    fn tools(&self) -> Vec<Tool> {
        let mut tools = vec![
            rhythm(),
            accent(),
            echo(),
            harmony(),
            Tool::Quantize {
                grid: self.snap.step(),
                strength: 1.,
                ends: false,
                swing: 0.,
            },
            humanize(),
            Tool::Strum(0.04),
            Tool::Arpeggiate(Direction::Up, 0.25),
            Tool::Chop(2),
            Tool::Scale(1.),
            Tool::Ramp(0.4, 1.),
            Tool::Compress(0.4, 2.),
            Tool::Length(1.),
            Tool::Fixed(0.5),
            Tool::Legato,
            Tool::Short,
            Tool::Transpose(1, false),
            Tool::Snap,
            Tool::Glue,
            Tool::Reverse,
            Tool::Invert,
        ];
        if !self.melodic_tools() {
            tools.retain(|t| !t.melodic());
        }
        tools
            .into_iter()
            .map(|t| self.note_presets.previous(t))
            .collect()
    }

    fn starters(&self) -> Vec<Recipe> {
        let mut all = vec![
            ("Three in Eight", vec![rhythm(), accent(), humanize()]),
            (
                "Loose Pocket",
                vec![
                    Tool::Quantize {
                        grid: 0.25,
                        strength: 0.8,
                        ends: false,
                        swing: 0.35,
                    },
                    humanize(),
                ],
            ),
        ];
        if self.melodic_tools() {
            all.push((
                "Rolling Chords",
                vec![
                    Tool::Arpeggiate(Direction::UpDown, 0.25),
                    accent(),
                    Tool::Length(0.75),
                ],
            ));
            all.push(("Echoing Fifths", vec![harmony(), Tool::Strum(0.04), echo()]));
        }
        all.into_iter()
            .map(|(name, tools)| Recipe {
                name: name.into(),
                steps: tools.into_iter().map(Step::from).collect(),
            })
            .collect()
    }

    /// Menus and the palette use the same labels. A menu shortcut is never
    /// copied into the editable name field of a new preset.
    fn chain_choices(&self) -> Vec<(&'static str, String, Recipe)> {
        let mut choices = Vec::new();
        if let Some(draft) = &self.note_presets.draft {
            choices.push(("", "Resume Draft".into(), draft.clone()));
        }
        if !self.note_presets.last().is_empty() {
            let last = Recipe {
                name: String::new(),
                steps: self.note_presets.last().to_vec(),
            };
            choices.push(("", "Last Note Chain".into(), last));
        }
        for (name, steps) in self.note_presets.chains() {
            let recipe = Recipe {
                name: name.clone(),
                steps: steps.clone(),
            };
            choices.push(("Saved", name.clone(), recipe));
        }
        for mut recipe in self.starters() {
            let name = std::mem::take(&mut recipe.name);
            choices.push(("Examples", name, recipe));
        }
        choices
    }

    fn choose_chain(&self, ui: &mut Ui) -> Option<Recipe> {
        let mut chosen = None;
        ScrollArea::vertical().max_height(258.).show(ui, |ui| {
            ui.vertical_centered_justified(|ui| {
                let mut previous = "";
                for (section, name, recipe) in self.chain_choices() {
                    if previous != section {
                        label(ui, section);
                        previous = section;
                    }
                    if ui
                        .add(InkButton::new(name.clone()).truncate())
                        .on_hover_text(name)
                        .clicked()
                    {
                        chosen = Some(recipe);
                        ui.close();
                    }
                }
            });
        });
        chosen
    }

    /// Entries that open on the actual current clip, ahead of the guide's "Show" entries.
    pub(crate) fn note_actions(&self) -> Vec<(String, Recipe)> {
        if self.selected().is_none_or(|c| c.sample.is_some()) {
            return vec![];
        }
        let mut entries: Vec<_> = self
            .chain_choices()
            .into_iter()
            .map(|(kind, name, r)| {
                let name = match kind {
                    "Examples" if self.note_presets.chains().contains_key(&name) => {
                        format!("{name} (example)")
                    }
                    "Saved" => format!("{name} (saved)"),
                    _ => name,
                };
                (name, r)
            })
            .collect();
        entries.extend(
            self.tools()
                .into_iter()
                .map(|tool| (tool.name().into(), Recipe::single(tool))),
        );
        entries
    }

    pub(super) fn quick_tool(&mut self, tool: Tool) {
        let ids = self.note_targets();
        let selection = (ids.len() == 1 && self.note.is_some()).then(|| self.note_indices());
        match chain::run(&self.project, &ids, selection.as_deref(), &[tool.into()]) {
            Ok(draft) => self.commit_notes(draft),
            Err(e) => self.status = format!("{e:#}"),
        }
    }

    fn commit_notes(&mut self, draft: chain::Draft) {
        self.project = draft.song;
        if let Some(indices) = draft.selected {
            self.note = indices.first().copied();
            self.notes_selected = indices.into_iter().collect();
        } else {
            self.notes_selected.clear();
            self.note = None;
        }
    }

    pub(super) fn capture_groove(&mut self, id: ClipId, name: String, grid: f32) {
        let mut p = self.project.clone();
        let result = edit::extract_groove(&mut p, id, name.trim(), grid);
        match result {
            Ok(label) => {
                self.project = p;
                self.status = label;
            }
            Err(e) => self.status = e.to_string(),
        }
    }
}

fn start(ui: &mut Ui, label: &str, recipe: Recipe, out: &mut Option<Command>) {
    if ui
        .add(InkButton::new(label.to_owned()).truncate())
        .clicked()
    {
        *out = Some(Command::Chain(recipe));
        ui.close();
    }
}

fn quick(ui: &mut Ui, name: &str, tool: Tool, out: &mut Option<Command>) {
    if ui.ink_button(name.to_owned()).clicked() {
        *out = Some(Command::Quick(tool));
        ui.close();
    }
}

pub(super) fn controls(ui: &mut Ui, studio: &Studio, out: &mut Option<Command>) {
    ui.set_min_width(188.);
    ui.spacing_mut().item_spacing.y = 2.;
    ui.spacing_mut().interact_size.y = 23.;
    let melodic = studio.melodic_tools();
    let ids = studio.note_targets();
    if ids.len() > 1 {
        ui.label(format!("{} MIDI clips", ids.len()));
    } else if studio.note.is_some() {
        if ui.ink_button("Selection · Use whole clip").clicked() {
            *out = Some(Command::Clear);
        }
    } else {
        label(ui, "Whole Clip");
    }
    submenu(ui, crate::language::tr("Note Chains"), |ui| {
        ui.set_width(218.);
        start(
            ui,
            "New chain…",
            Recipe {
                name: String::new(),
                steps: vec![],
            },
            out,
        );
        if let Some(recipe) = studio.choose_chain(ui) {
            *out = Some(Command::Chain(recipe));
        }
    });
    let tools = studio.tools();
    for t in &tools {
        if matches!(
            t,
            Tool::Rhythm(..) | Tool::Accent { .. } | Tool::Echo { .. } | Tool::Harmonize { .. }
        ) {
            start(ui, t.name(), Recipe::single(t.clone()), out);
        }
    }
    ui.separator();
    let open = |ui: &mut Ui, t: &Tool, out: &mut Option<Command>| {
        start(ui, t.name(), Recipe::single(t.clone()), out)
    };
    for t in &tools {
        match t {
            Tool::Quantize { .. } => {
                open(ui, t, out);
                submenu(ui, "Groove", |ui| grooves(ui, studio, out));
                submenu(ui, "Velocity", |ui| {
                    for t in &tools {
                        if matches!(t, Tool::Scale(_) | Tool::Ramp(..) | Tool::Compress(..)) {
                            open(ui, t, out);
                        }
                    }
                });
                submenu(ui, "Lengths", |ui| {
                    for t in &tools {
                        match t {
                            Tool::Length(_) | Tool::Fixed(_) => open(ui, t, out),
                            Tool::Legato | Tool::Short => quick(ui, t.name(), t.clone(), out),
                            _ => {}
                        }
                    }
                });
            }
            Tool::Transpose(..) => submenu(ui, "Transpose", |ui| {
                for n in [-12, -1, 1, 12] {
                    let unit = if n == 1 || n == -1 {
                        "semitone"
                    } else {
                        "semitones"
                    };
                    quick(ui, &format!("{n:+} {unit}"), Tool::Transpose(n, false), out);
                }
                start(ui, "Semitones or degrees…", Recipe::single(t.clone()), out);
            }),
            Tool::Humanize { .. } | Tool::Strum(_) | Tool::Arpeggiate(..) | Tool::Chop(_) => {
                open(ui, t, out)
            }
            Tool::Glue | Tool::Reverse | Tool::Invert | Tool::Snap => {
                quick(ui, t.name(), t.clone(), out)
            }
            _ => {}
        }
    }
    ui.separator();
    if melodic {
        let mut ghosts = ghost_notes(ui.ctx());
        if tick(ui, &mut ghosts, "Ghost Notes").changed() {
            ui.data_mut(|d| d.insert_temp(Id::new(GHOST_NOTES_ID), ghosts));
        }
    }
    if ui
        .ink_button(format!(
            "Tap tempo · {:.1} BPM",
            studio.project.clock().bpm_at(studio.cursor_beat().into())
        ))
        .clicked()
    {
        *out = Some(Command::Tap);
    }
}

fn grooves(ui: &mut Ui, s: &Studio, out: &mut Option<Command>) {
    if !s.project.grooves.is_empty() {
        ScrollArea::vertical().max_height(150.).show(ui, |ui| {
            for g in &s.project.grooves {
                ui.horizontal(|ui| {
                    ui.set_width(255.);
                    ui.allocate_ui(vec2(172., 26.), |ui| {
                        start(
                            ui,
                            &g.name,
                            Recipe::single(Tool::Groove(g.clone(), 1.)),
                            out,
                        );
                    });
                    if ui.ink_button("Remove").clicked() {
                        *out = Some(Command::RemoveGroove(g.name.clone()));
                        ui.close();
                    }
                });
            }
        });
        ui.separator();
    }
    if let Some((id, name, grid)) = groove_source(ui, s, true) {
        *out = Some(Command::Extract(id, name, grid));
    }
}

/// The same capture options are available directly on a recording.
pub(super) fn groove_source(
    ui: &mut Ui,
    s: &Studio,
    audio_list: bool,
) -> Option<(ClipId, String, f32)> {
    let key = Id::new("groove capture");
    let (mut name, mut grid) = ui
        .data(|d| d.get_temp::<(String, f32)>(key))
        .unwrap_or_else(|| ("Pocket".into(), s.snap.step().clamp(0.03125, 4.)));
    let mut picked = None;
    ui.horizontal(|ui| {
        field(ui, &mut name, 142., 48);
        menu::step_menu(ui, &mut grid);
    });
    let replaces = s.project.grooves.iter().any(|g| g.name == name.trim());
    let caption = if replaces {
        "Replace from This Clip"
    } else {
        "Extract from This Clip"
    };
    ui.add_enabled_ui(!name.trim().is_empty(), |ui| {
        if ui.ink_button(caption).clicked() {
            picked = s.clip.map(|j| (s.track, j));
            ui.close();
        }
        if audio_list {
            submenu(ui, "Extract from Audio", |ui| {
                ScrollArea::vertical().max_height(190.).show(ui, |ui| {
                    let mut any = false;
                    for (i, t) in s.project.tracks.iter().enumerate() {
                        for (j, c) in t
                            .clips
                            .iter()
                            .enumerate()
                            .filter(|(_, c)| c.sample.is_some())
                        {
                            any = true;
                            if ui.ink_button(format!("{} / {}", t.name, c.name)).clicked() {
                                picked = Some((i, j));
                                ui.close();
                            }
                        }
                    }
                    if !any {
                        label(ui, "Import an audio clip first");
                    }
                });
            });
        }
    });
    ui.data_mut(|d| d.insert_temp(key, (name.clone(), grid)));
    picked.map(|id| (id, name, grid))
}
