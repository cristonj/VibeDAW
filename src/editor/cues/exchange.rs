use super::*;
use crate::edit::lyrics;
use crate::studio::picker::Dialog;

fn paste(p: &Project, s: &str, mut beat: f32, bars: u32) -> Vec<Cue> {
    let mut out = vec![];
    for line in s.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let section = line.starts_with('[') && line.ends_with(']');
        out.push(Cue::new(beat, line, !section));
        if !section {
            let b = p.meter.bar_at(beat);
            beat += p.meter.bar_start(b + bars) - p.meter.bar_start(b);
        }
    }
    out
}
#[derive(Clone, Default)]
struct LyricDraft {
    paste: String,
    bars: u32,
}

impl Studio {
    pub(crate) fn lyric_files(&mut self, ctx: &Context) {
        if !self.floating.lyrics.open {
            return;
        }
        let id = Id::new("paste lyrics");
        let session = ctx
            .data(|d| d.get_temp::<u64>(Id::new("floating session")))
            .unwrap_or_default();
        let draft = id.with(session);
        let mut v = ctx
            .data_mut(|d| d.remove_temp::<LyricDraft>(draft))
            .unwrap_or_default();
        let mut add = None;
        let mut load = false;
        let mut save = None;
        crate::studio::floating_window(
            ctx,
            id,
            "Paste lyrics",
            &mut self.floating.lyrics,
            vec2(430., 282.),
            true,
            |ui| {
                ui.label("One line per cue. Put section names in brackets.");
                ui.add(input_box(
                    TextEdit::multiline(&mut v.paste)
                        .desired_rows(7)
                        .desired_width(f32::INFINITY)
                        .hint_text(RichText::new("[Verse]\nFirst line\nSecond line").color(DIM)),
                    false,
                ));
                ui.horizontal(|ui| {
                    if v.bars == 0 {
                        v.bars = 2;
                    }
                    ui.label("Bars per line");
                    ui.add(DragValue::new(&mut v.bars).range(1..=64));
                    if ui.ink_button("Add at playhead").clicked() {
                        add = Some(paste(&self.project, &v.paste, self.beat, v.bars));
                    }
                });
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    load = ui.ink_button("Import LRC or SRT…").clicked();
                    ui.separator();
                    ui.label("Export");
                    for (ext, label, export) in [
                        ("lrc", "LRC", lyrics::export_lrc as fn(&Project) -> String),
                        ("srt", "SRT", lyrics::export_srt),
                        ("txt", "TXT", lyrics::export_txt),
                    ] {
                        if ui.ink_button(label).clicked() {
                            save = Some((ext, export));
                        }
                    }
                });
            },
        );
        if load {
            self.ask_path(
                Dialog::file().filter("Timed lyrics", &["lrc", "srt"]),
                |s, path| {
                    let text = std::fs::read_to_string(&path)?;
                    let cues = if path
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("srt"))
                    {
                        lyrics::read_srt(&s.project, &text)?
                    } else {
                        lyrics::read_lrc(&s.project, &text)
                    };
                    s.add_lyrics(cues)
                },
            );
        }
        if let Some((ext, export)) = save {
            self.ask_path(
                Dialog::save(format!("lyrics.{ext}")).filter("Lyrics", &[ext]),
                move |s, path| Ok(std::fs::write(path, export(&s.project))?),
            );
        }
        if let Some(cues) = add {
            match self.add_lyrics(cues) {
                Ok(()) => v.paste.clear(),
                Err(e) => self.error = Some(e.to_string()),
            }
        }
        ctx.data_mut(|d| d.insert_temp(draft, v));
    }
    fn add_lyrics(&mut self, cues: Vec<Cue>) -> anyhow::Result<()> {
        let mut draft = self.project.clone();
        let index = draft.cues.len();
        draft.cues.extend(cues);
        anyhow::ensure!(
            draft.cues.len() > index && draft.cues.len() <= CUE_LIMIT && draft.validate().is_ok(),
            "Check lyric timestamps, line lengths and available project space."
        );
        self.project = draft;
        self.selected_cue = index;
        self.floating.lyrics.open = self.floating.lyrics.pinned;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sections_and_words() {
        let mut p = Project::default();
        p.cues = paste(&p, "[Verse]\nFire tonight\nAgain", 4., 2).into();
        assert!(!p.cues[0].lyric);
        assert_eq!(p.cues[2].start, 12.);
        spread(&mut p.cues[1], 4., 0.25);
        assert_eq!(lyrics::export_txt(&p), "Fire tonight\nAgain\n");
        let lines = lyrics::read_lrc(&p, &lyrics::export_lrc(&p));
        assert_eq!(lines[0].text, "Fire tonight");
        assert_eq!(lines[0].words.len(), 2);
        assert!((lines[0].words[1].start - p.cues[1].words[1].start).abs() < 0.03);
    }
    #[test]
    fn keeps_timing() {
        let mut c = Cue::new(0., "so tomorrow", true);
        spread(&mut c, 8., 0.25);
        assert_eq!(c.words[1].start, 2.);
        c.words[1].say = "tom".into();
        c.text = "go tomorrow".into();
        words::reconcile(&mut c);
        assert_eq!(c.words[1].start, 2.);
        assert_eq!(c.words[1].say, "tom");
    }
}
