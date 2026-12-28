//! Render replies as one selectable, wrapping label. Keep the source for copy and export.
use super::*;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use std::{
    collections::VecDeque,
    hash::{DefaultHasher, Hash, Hasher},
    sync::{Arc, Mutex},
};

const CACHE_ENTRIES: usize = 48;
const CACHE_BYTES: usize = 128 * 1024;
const CACHE_MAX_SOURCE: usize = 24 * 1024;

/// Bounded per-Context LRU cache for parsed markdown/reply blocks.
struct Cache<T> {
    entries: VecDeque<(u64, u32, Arc<str>, Arc<T>)>,
    bytes: usize,
}
impl<T> Default for Cache<T> {
    fn default() -> Self {
        Self {
            entries: VecDeque::new(),
            bytes: 0,
        }
    }
}

pub(super) fn cached<T: Send + Sync + 'static>(
    ui: &Ui,
    id: Id,
    source: &str,
    build: impl FnOnce() -> T,
) -> Arc<T> {
    if source.len() > CACHE_MAX_SOURCE {
        return Arc::new(build());
    }
    let mut h = DefaultHasher::new();
    source.hash(&mut h);
    let hash = h.finish();
    let scale = ui.ctx().pixels_per_point().to_bits();
    let store: Arc<Mutex<Cache<T>>> = ui.data_mut(|d| {
        d.get_temp_mut_or_default::<Arc<Mutex<Cache<T>>>>(id)
            .clone()
    });
    {
        let mut cache = crate::producer::lock(&store);
        if let Some(pos) = cache
            .entries
            .iter()
            .position(|(h, s, text, _)| *h == hash && *s == scale && text.as_ref() == source)
        {
            let entry = cache.entries.remove(pos).unwrap();
            let value = entry.3.clone();
            cache.entries.push_back(entry);
            return value;
        }
    }
    let value = Arc::new(build());
    let mut cache = crate::producer::lock(&store);
    while cache.entries.len() >= CACHE_ENTRIES || cache.bytes + source.len() > CACHE_BYTES {
        let Some(old) = cache.entries.pop_front() else {
            break;
        };
        cache.bytes -= old.2.len();
    }
    cache.bytes += source.len();
    cache
        .entries
        .push_back((hash, scale, Arc::from(source), value.clone()));
    value
}

pub(super) fn prepare(ui: &Ui, source: &str) -> text::LayoutJob {
    let mut job = layout(source);
    share_baseline(ui, &mut job);
    job
}

pub(super) fn reply(source: &str) -> impl Widget + '_ {
    move |ui: &mut Ui| {
        let job = cached(ui, Id::new("cue_md_jobs"), source, || prepare(ui, source));
        ui.add(Label::new(job).wrap().selectable(true))
    }
}

/// Egui stacks fonts of one line height by their tops. Shorten inline code by
/// the difference in ascent, so it rests on the baseline of the words around it.
fn share_baseline(ui: &Ui, job: &mut text::LayoutJob) {
    let mut ascents: Vec<(FontId, f32)> = Vec::new();
    let mut ascent = |font: &FontId| {
        if let Some((_, a)) = ascents.iter().find(|(f, _)| f == font) {
            return *a;
        }
        let g = ui.painter().layout_no_wrap("H".into(), font.clone(), FG);
        let c = &g.rows[0].glyphs[0];
        let a = c.font_impl_ascent + 0.5 * (c.font_height - c.font_impl_height);
        ascents.push((font.clone(), a));
        a
    };
    let mut words = FontId::proportional(14.);
    for i in 0..job.sections.len() {
        let s = &job.sections[i];
        let font = s.format.font_id.clone();
        if font.family != FontFamily::Monospace {
            words = font;
            continue;
        }
        let line = job.text[..s.byte_range.start]
            .rfind('\n')
            .map_or(0, |n| n + 1);
        let end = job.text[s.byte_range.end..].chars().next();
        let alone = line == s.byte_range.start && end.is_none_or(|c| c == '\n');
        if !alone {
            let drop = ascent(&words) - ascent(&font);
            job.sections[i].format.line_height = Some(21. - drop);
        }
    }
}

/// A table with a header row, baseline-adjusted cells and cached natural widths.
pub(super) struct Table {
    rows: Vec<Vec<Arc<text::LayoutJob>>>,
    natural: Vec<f32>,
}

pub(super) fn tables(source: &str) -> impl Iterator<Item = (std::ops::Range<usize>, Table)> + '_ {
    let mut rows = Vec::new();
    Parser::new_ext(source, Options::ENABLE_TABLES)
        .into_offset_iter()
        .filter_map(move |(event, range)| {
            match event {
                Event::Start(Tag::TableHead | Tag::TableRow) => rows.push(Vec::new()),
                Event::Start(Tag::TableCell) => {
                    let text = source[range].trim_matches(['|', ' ']);
                    let mut cell = layout(&text.replace("\\|", "|"));
                    if rows.len() == 1 {
                        for s in &mut cell.sections {
                            s.format.font_id = bold(13.);
                        }
                    }
                    rows.last_mut()?.push(Arc::new(cell));
                }
                Event::End(TagEnd::Table) => {
                    return Some((
                        range,
                        Table {
                            rows: std::mem::take(&mut rows),
                            natural: Vec::new(),
                        },
                    ));
                }
                _ => {}
            }
            None
        })
}

/// Columns keep their natural width while they fit. Then the widest ones give way.
fn columns(mut natural: Vec<f32>, room: f32) -> Vec<f32> {
    let mut left = room.max(1.);
    let mut order: Vec<_> = (0..natural.len()).collect();
    order.sort_by(|a, b| natural[*a].total_cmp(&natural[*b]));
    for (done, &i) in order.iter().enumerate() {
        let share = left / (order.len() - done) as f32;
        natural[i] = natural[i].min(share);
        left -= natural[i];
    }
    natural
}

impl Table {
    pub(super) fn prepare(mut self, ui: &Ui) -> Self {
        let count = self.rows.iter().map(Vec::len).max().unwrap_or(0);
        self.natural = vec![0f32; count];
        for row in &mut self.rows {
            for (i, cell) in row.iter_mut().enumerate() {
                let job = Arc::make_mut(cell);
                share_baseline(ui, job);
                let size = ui.fonts(|f| f.layout_job(job.clone())).size();
                self.natural[i] = self.natural[i].max(size.x.ceil() + 1.);
            }
        }
        self
    }
    pub(super) fn show(&self, ui: &mut Ui) {
        const GAP: f32 = 16.;
        const PAD: f32 = 6.;
        let count = self.natural.len();
        if count == 0 {
            return;
        }
        let width = ui.available_width();
        let widths = columns(self.natural.clone(), width - GAP * (count - 1) as f32);
        ui.add_space(4.);
        let last = self.rows.len() - 1;
        for (n, row) in self.rows.iter().enumerate() {
            let line = ui
                .horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = GAP;
                    for (cell, width) in row.iter().zip(&widths) {
                        ui.allocate_ui_with_layout(
                            vec2(*width, 0.),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(*width);
                                ui.add(Label::new(cell.clone()).wrap().selectable(true));
                            },
                        );
                    }
                })
                .response
                .rect;
            ui.add_space(PAD);
            if n < last {
                let ink = Color32::from_white_alpha(if n == 0 { 60 } else { 22 });
                let y = line.bottom() + PAD * 0.5 + 1.;
                ui.painter().hline(
                    line.left()..=line.left() + width,
                    y,
                    Stroke::new(1_f32, ink),
                );
            }
        }
        ui.add_space(4.);
    }
}

fn layout(source: &str) -> text::LayoutJob {
    let mut job = text::LayoutJob::default();
    let mut style = TextFormat {
        font_id: FontId::proportional(14.),
        line_height: Some(21.),
        color: FG,
        ..Default::default()
    };
    let mut stack = Vec::new();
    let mut lists = Vec::new();
    let mut links = Vec::new();
    let mut gap = 0;
    let code = |mut fmt: TextFormat| {
        fmt.font_id = FontId::monospace(13.);
        fmt.background = RAISED;
        fmt
    };
    for event in Parser::new_ext(source, Options::ENABLE_STRIKETHROUGH) {
        let mut span = style.clone();
        let value = match event {
            Event::Start(tag) => {
                stack.push(style.clone());
                match tag {
                    Tag::Link { dest_url, .. } => {
                        links.push((job.text.len(), dest_url));
                        style.color = MINT;
                    }
                    Tag::Heading { .. } => {
                        style.font_id = bold(16.);
                        gap = 2;
                    }
                    Tag::Strong => style.font_id = bold(style.font_id.size),
                    Tag::Emphasis => style.italics = true,
                    Tag::Strikethrough => style.strikethrough = Stroke::new(1_f32, DIM),
                    Tag::CodeBlock(_) => style = code(style),
                    Tag::BlockQuote(_) => style.color = DIM,
                    Tag::List(start) => lists.push(start),
                    Tag::Item => {
                        if !job.text.is_empty() {
                            job.append("\n", 0., style.clone());
                        }
                        gap = 0;
                        let marker = match lists.last_mut() {
                            Some(Some(n)) => {
                                let s = format!("{n}. ");
                                *n += 1;
                                s
                            }
                            _ => "• ".into(),
                        };
                        job.append(
                            &marker,
                            12. * lists.len().saturating_sub(1).min(5) as f32,
                            style.clone(),
                        );
                    }
                    _ => {}
                }
                continue;
            }
            Event::End(tag) => {
                style = stack.pop().unwrap();
                match tag {
                    TagEnd::Link => {
                        if let Some((from, url)) = links.pop()
                            && (url.starts_with("https://") || url.starts_with("http://"))
                            && job.text[from..].trim() != url.as_ref()
                        {
                            let mut link = style.clone();
                            link.color = DIM;
                            job.append(&format!(" ({url})"), 0., link);
                        }
                    }
                    TagEnd::List(_) => {
                        lists.pop();
                        gap = 2;
                    }
                    TagEnd::Paragraph | TagEnd::CodeBlock => gap = 2,
                    TagEnd::Heading(_) => gap = 1,
                    _ => {}
                }
                continue;
            }
            Event::Text(t) | Event::Html(t) | Event::InlineHtml(t) => t,
            Event::Code(t) => {
                span = code(span);
                t
            }
            Event::SoftBreak | Event::HardBreak => "\n".into(),
            Event::Rule => "────────".into(),
            _ => continue,
        };
        if gap > 0 && !job.text.is_empty() {
            job.append(
                if gap == 2 && !job.text.ends_with('\n') {
                    "\n\n"
                } else {
                    "\n"
                },
                0.,
                style.clone(),
            );
        }
        gap = 0;
        job.append(&value, 0., span);
    }
    job
}

#[cfg(test)]
#[test]
fn tables_become_rows_and_columns_that_fit() {
    let source = "Before\n\n| Bar | What happens |\n|---|---|\n| 1 | **Clean** guitar |\n| 9 | Bass \\| toms |\n\nAfter";
    let (range, table) = tables(source).next().unwrap();
    assert!(source[..range.start].trim() == "Before" && source[range.end..].trim() == "After");
    let text: Vec<Vec<_>> = table
        .rows
        .iter()
        .map(|r| r.iter().map(|c| c.text.as_str()).collect())
        .collect();
    assert_eq!(
        text,
        [
            ["Bar", "What happens"],
            ["1", "Clean guitar"],
            ["9", "Bass | toms"]
        ]
    );
    assert_eq!(tables("a | b, not a table").count(), 0);
    assert_eq!(columns(vec![20., 60.], 100.), [20., 60.]);
    assert_eq!(columns(vec![20., 400., 90.], 200.), [20., 90., 90.]);
}
#[cfg(test)]
#[test]
fn formats_nested_markdown_without_changing_code() {
    let job = layout("## Mix\n\n1. **Bass** at `-3 dB`\n2. *Keys*\n\n```\n**raw**\n```");
    assert_eq!(job.text.trim(), "Mix\n1. Bass at -3 dB\n2. Keys\n\n**raw**");
    assert!(job.sections.iter().any(|s| s.format.italics));
}
#[cfg(test)]
#[test]
fn inline_code_rests_on_the_line_of_text() {
    for scale in [1., 1.25, 1.5, 2.] {
        let ctx = Context::default();
        crate::skin::theme(&ctx);
        ctx.set_pixels_per_point(scale);
        for _ in 0..2 {
            let _ = ctx.run(RawInput::default(), |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    let mut job = layout("Set it to `-3 dB` now");
                    share_baseline(ui, &mut job);
                    let g = ui.painter().layout_job(job);
                    let mut lines = g.rows[0].glyphs.iter().map(|c| c.pos.y);
                    let first = lines.next().unwrap();
                    assert!(lines.all(|y| (y - first).abs() * scale < 0.51));
                });
            });
        }
    }
}
#[cfg(test)]
#[test]
fn cache_bounds_bytes_and_skips_oversized_replies() {
    let ctx = Context::default();
    let id = Id::new("test_md_cache");
    let _ = ctx.run(RawInput::default(), |ctx| {
        CentralPanel::default().show(ctx, |ui| {
            let mut builds = 0usize;
            for _ in 0..2 {
                cached(ui, id, "short", || {
                    builds += 1;
                    builds
                });
            }
            assert_eq!(builds, 1);
            for i in 0usize..20 {
                let large = format!("{i:02}{}", "a".repeat(12 * 1024));
                cached(ui, id, &large, || i);
            }
            let store: Arc<Mutex<Cache<usize>>> = ui
                .data(|d| d.get_temp::<Arc<Mutex<Cache<usize>>>>(id))
                .unwrap();
            let before = {
                let c = crate::producer::lock(&store);
                assert!(!c.entries.is_empty() && c.entries.len() <= 10);
                assert!(c.bytes <= CACHE_BYTES);
                (c.entries.len(), c.bytes)
            };
            let huge = "b".repeat(CACHE_MAX_SOURCE + 1);
            assert_eq!(*cached(ui, id, &huge, || 999usize), 999);
            let c = crate::producer::lock(&store);
            assert_eq!((c.entries.len(), c.bytes), before);
        });
    });
}
