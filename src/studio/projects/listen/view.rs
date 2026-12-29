use super::*;
use crate::studio::{thread_browser::clipped, toolbar::icon_key};

impl Projects {
    pub(in crate::studio) fn example_playlist(&mut self) {
        self.open_listening();
        let s = &mut self.listening;
        s.shelf.lists.push(Playlist {
            name: "Late drives".into(),
            songs: self
                .recent
                .paths()
                .iter()
                .filter(|p| {
                    !p.file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .starts_with("Untitled")
                })
                .cloned()
                .collect(),
        });
        s.selected = 1;
        s.now = Some(Playing {
            list: 1,
            index: 1,
            at: 43.,
            end: 194.,
            ..Default::default()
        });
    }
    pub(in crate::studio) fn open_listening(&mut self) {
        self.open = true;
        self.source = Source::Listen;
    }
}

impl Listening {
    pub(in crate::studio::projects) fn recent_menu(&mut self, ui: &mut Ui, path: &Path) -> bool {
        if ui.ink_button("Listen now").clicked() {
            self.selected = 0;
            let index = self.add(0, path);
            self.request(Command::Play(index));
            self.save();
            ui.close();
            return true;
        }
        if ui.ink_button("Add to queue").clicked() {
            self.add(0, path);
            self.selected = 0;
            self.save();
            ui.close();
            return true;
        }
        let pinned = self.shelf.pins.iter().position(|p| p == path);
        if ui
            .ink_button(if pinned.is_some() {
                "Unpin from Connect"
            } else {
                "Keep in Connect"
            })
            .on_hover_text(
                "Keep this project available to paired devices even after it leaves Recents",
            )
            .clicked()
        {
            if let Some(i) = pinned {
                self.shelf.pins.remove(i);
            } else {
                self.shelf.pins.push(path.to_owned());
            }
            self.save();
            ui.close();
        }
        false
    }

    fn manage(&mut self, ui: &mut Ui) {
        let mut changed = false;
        let mut focus = false;
        ui.horizontal_wrapped(|ui| {
            let mut selected = self.selected;
            ui.ink_menu_button(short(&self.shelf.lists[selected].name), |ui| {
                ScrollArea::vertical().max_height(210.).show(ui, |ui| {
                    for (i, l) in self.shelf.lists.iter().enumerate() {
                        if ui
                            .ink_selectable_value(&mut selected, i, short(&l.name))
                            .clicked()
                        {
                            ui.close();
                        }
                    }
                });
            });
            if self.selected != selected {
                self.selected = selected;
                self.naming = None;
            }
            if ui.ink_button("Add songs…").clicked() {
                picker::ask(
                    ui.ctx(),
                    Dialog::files().filter("Vibe projects", &["vibe"]),
                    move |studio, paths| {
                        let s = &mut studio.projects.listening;
                        ensure!(selected < s.shelf.lists.len(), "Choose a playlist first.");
                        for path in paths {
                            if path
                                .extension()
                                .is_some_and(|s| s.eq_ignore_ascii_case("vibe"))
                            {
                                s.add(selected, &path);
                            }
                        }
                        s.save();
                        Ok(())
                    },
                );
            }
            if ui.ink_button("New playlist").clicked() {
                focus = true;
                self.naming = Some((false, String::new(), Vec::new()));
            }
            ui.ink_menu_button("More", |ui| {
                let list = &self.shelf.lists[self.selected];
                if self.selected > 0 && ui.ink_button("Rename playlist").clicked() {
                    focus = true;
                    self.naming = Some((true, list.name.clone(), Vec::new()));
                    ui.close();
                }
                if !list.songs.is_empty() && ui.ink_button("Copy to new playlist").clicked() {
                    focus = true;
                    self.naming = Some((false, format!("{} copy", list.name), list.songs.clone()));
                    ui.close();
                }
                if !self.shelf.pins.is_empty() {
                    ui.ink_menu_button("Connect pins", |ui| {
                        label(ui, "Choose a project to unpin.");
                        let mut unpin = None;
                        ScrollArea::vertical().max_height(210.).show(ui, |ui| {
                            for (i, path) in self.shelf.pins.iter().enumerate() {
                                let name = path.file_stem().unwrap_or_default().to_string_lossy();
                                if ui
                                    .ink_button(short(&name))
                                    .on_hover_text(path.display().to_string())
                                    .clicked()
                                {
                                    unpin = Some(i);
                                }
                            }
                        });
                        if let Some(i) = unpin {
                            self.shelf.pins.remove(i);
                            changed = true;
                            ui.close();
                        }
                    });
                }
                ui.ink_menu_button(
                    if self.selected == 0 {
                        "Clear queue"
                    } else {
                        "Delete playlist"
                    },
                    |ui| {
                        label(ui, "Project files will stay on disk.");
                        if ui.ink_button("Confirm").clicked() {
                            let i = self.selected;
                            if let Some(n) = &mut self.now {
                                if n.list == i {
                                    self.pending = Some(Command::Stop);
                                } else if n.list > i {
                                    n.list -= 1;
                                }
                            }
                            if i == 0 {
                                self.shelf.lists[0].songs.clear();
                            } else {
                                self.shelf.lists.remove(i);
                            }
                            self.selected = 0;
                            self.naming = None;
                            changed = true;
                            ui.close();
                        }
                    },
                );
            });
        });
        if let Some((renaming, name, saved)) = &mut self.naming {
            let mut close = false;
            ui.horizontal(|ui| {
                let entry = ui.add(
                    TextEdit::singleline(name)
                        .char_limit(60)
                        .desired_width(235.)
                        .hint_text("Playlist name"),
                );
                if focus {
                    entry.request_focus();
                }
                let title = name.trim();
                let valid = !title.is_empty()
                    && !self
                        .shelf
                        .lists
                        .iter()
                        .any(|l| l.name.eq_ignore_ascii_case(title));
                let submit = ui.add_enabled(
                    valid,
                    InkButton::new(if *renaming { "Rename" } else { "Create" }),
                );
                if valid
                    && (submit.clicked()
                        || entry.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                {
                    if *renaming {
                        self.shelf.lists[self.selected].name = title.into();
                    } else {
                        self.shelf.lists.push(Playlist {
                            name: title.into(),
                            songs: std::mem::take(saved),
                        });
                        self.selected = self.shelf.lists.len() - 1;
                    }
                    changed = true;
                    close = true;
                }
                close |=
                    ui.ink_button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape));
            });
            if close {
                self.naming = None;
            }
        }
        if changed {
            self.save();
        }
    }

    fn player(&self, ui: &mut Ui) -> Option<Command> {
        let n = self.now.as_ref()?;
        let now = self.now()?;
        let loading = n.loading.is_some();
        let mut command = None;
        frame(BASE, 10, 8).corner_radius(8.).show(ui, |ui| {
            ui.horizontal(|ui| {
                if icon_key(ui, Icon::Start, "Previous", false)
                    .on_hover_text("Previous song")
                    .clicked()
                {
                    command = Some(Command::Step(-1));
                }
                let action = if n.playing { "Pause" } else { "Resume" };
                if ui
                    .add(InkButton::new(action).branded().min_size(vec2(76., 32.)))
                    .clicked()
                {
                    command = Some(Command::Pause(n.playing));
                }
                let next = n.index + 1 < self.shelf.lists[n.list].songs.len();
                if ui
                    .add_enabled_ui(next, |ui| icon_key(ui, Icon::Next, "Next", false))
                    .inner
                    .on_hover_text("Next song")
                    .clicked()
                {
                    command = Some(Command::Step(1));
                }
                if icon_key(ui, Icon::Stop, "Stop", false)
                    .on_hover_text("Stop listening")
                    .clicked()
                {
                    command = Some(Command::Stop);
                }
                ui.add_space(3.);
                if loading {
                    ui.spinner();
                }
                let name = if loading && n.matched {
                    "Matching levels…"
                } else {
                    now.name
                };
                ui.add(Label::new(title(name, 15.)).truncate())
                    .on_hover_text(now.name);
            });
            ui.horizontal(|ui| {
                let mut at = now.at;
                ui.label(digits_text(now.at));
                let end = digits_text(now.end);
                let width = WidgetText::from(end.clone())
                    .into_galley(
                        ui,
                        Some(TextWrapMode::Extend),
                        f32::INFINITY,
                        TextStyle::Body,
                    )
                    .size()
                    .x;
                ui.spacing_mut().slider_width =
                    (ui.available_width() - width - ui.spacing().item_spacing.x).max(60.);
                if ui
                    .add_enabled(
                        !loading,
                        Slider::new(&mut at, 0.0..=now.end.max(0.01)).show_value(false),
                    )
                    .on_hover_text("Seek in this mix")
                    .changed()
                {
                    command = Some(Command::Seek(at));
                }
                ui.label(end);
            });
        });
        command
    }

    fn shuffle(&mut self) {
        let mut paths = self.shelf.lists[self.selected].songs.clone();
        for i in (1..paths.len()).rev() {
            if let Ok(seed) = getrandom::u64() {
                paths.swap(i, seed as usize % (i + 1));
            }
        }
        self.shelf.lists[0].songs = paths;
        self.selected = 0;
        self.save();
    }

    pub(in crate::studio::projects) fn ui(&mut self, ui: &mut Ui, recent: &Recent) {
        self.manage(ui);
        let count = self.shelf.lists[self.selected].songs.len();
        let mut command = self.player(ui);
        ui.horizontal(|ui| {
            let play = InkButton::new("Play all");
            let play = if self.now.is_none() { play.branded() } else { play };
            if ui.add_enabled(count>0, play).clicked() {
                command=Some(Command::Play(0));
            }
            if ui.add_enabled(count>1, InkButton::new("Shuffle")).on_hover_text("Shuffle a copy in the queue").clicked() {
                self.shuffle();
                command=Some(Command::Play(0));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if tick(ui,&mut self.shelf.matched, "Match loudness")
                    .on_hover_text("Match the playback level from the next song. Project files and exports stay unchanged.")
                    .changed() {
                    self.save();
                }
            });
        });
        let selected = self.selected;
        let active = self
            .now
            .as_ref()
            .filter(|n| n.list == selected)
            .map(|n| n.index);
        if !self.notice.is_empty() {
            ui.add(Label::new(RichText::new(&self.notice).color(AMBER)).truncate())
                .on_hover_text(&self.notice);
        }
        if count == 0 {
            ui.add_space(6.);
            label(
                ui,
                "Add saved Vibe projects or choose Add to queue in Recent.",
            );
        } else {
            let mut edit = None;
            let songs = &self.shelf.lists[selected].songs;
            ScrollArea::vertical()
                .id_salt("listening queue")
                .max_height(225.)
                .show_rows(ui, 32., songs.len(), |ui, rows| {
                    for i in rows {
                        let path = &songs[i];
                        ui.push_id(i, |ui| {
                            ui.horizontal(|ui| {
                                let width = (ui.available_width()
                                    - 3. * (30. + ui.spacing().item_spacing.x))
                                    .max(72.);
                                let (r, hit) =
                                    ui.allocate_exact_size(vec2(width, 32.), Sense::click());
                                let p = ui.painter();
                                let current = active == Some(i);
                                quiet_face(p, r, &hit, current);
                                let marker = r.left_center() + vec2(18., 0.);
                                if current {
                                    icon(p, marker, Icon::Music, MINT);
                                } else {
                                    p.text(marker, Align2::CENTER_CENTER, i + 1, digits(12.), DIM);
                                }
                                let name = recent.name(path);
                                clipped(
                                    p,
                                    marker + vec2(18., 0.),
                                    width - 44.,
                                    name,
                                    bold(14.),
                                    if current { MINT } else { FG },
                                );
                                hit.widget_info(|| {
                                    WidgetInfo::labeled(WidgetType::Button, hit.enabled(), name)
                                });
                                if hit
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text(path.display().to_string())
                                    .clicked()
                                {
                                    command = Some(Command::Play(i));
                                }
                                for (label, to, help) in [
                                    ("↑", i.checked_sub(1), "Move up"),
                                    ("↓", (i + 1 < count).then_some(i + 1), "Move down"),
                                    ("×", Some(i), "Remove from list"),
                                ] {
                                    if ui
                                        .add_enabled(
                                            to.is_some(),
                                            InkButton::new(label)
                                                .min_size(vec2(30., 28.))
                                                .frame_when_inactive(false),
                                        )
                                        .on_hover_text(help)
                                        .clicked()
                                    {
                                        edit = Some((i, to.unwrap()));
                                    }
                                }
                            })
                        });
                    }
                });
            if let Some((a, b)) = edit {
                if a == b {
                    self.remove(selected, a);
                } else {
                    self.swap(a, b);
                }
                self.save();
            }
        }
        if let Some(cmd) = command {
            self.request(cmd);
        }
    }
}
fn short(name: &str) -> String {
    let s: String = name.chars().take(16).collect();
    if s.len() == name.len() {
        s
    } else {
        format!("{s}…")
    }
}
fn digits_text(seconds: f64) -> RichText {
    let secs = seconds as u64;
    RichText::new(format!("{}:{:02}", secs / 60, secs % 60))
        .font(digits(12.))
        .color(DIM)
}
