//! Everything Vibe used with every provider, added up on this computer.
use super::providers::{count, short, turns};
use super::*;
use crate::panel::{Producer, Standing};
use crate::providers::{
    Provider,
    ledger::{Ledger, Row, Spent},
};
use time::Date;

const SPANS: [(u16, &str); 3] = [(7, "7 days"), (30, "30 days"), (0, "All time")];
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Metric {
    #[default]
    Tokens,
    Cost,
    Messages,
    Time,
}
#[derive(Clone, Copy, Default)]
struct Total {
    spent: Spent,
    priced: u64,
    usd: f64,
}
impl Total {
    fn add(&mut self, s: Spent, rate: Option<[f64; 3]>) {
        self.spent.add(s);
        if let Some([input, cached, output]) = rate {
            self.priced += s.tokens();
            self.usd += (input * s.input.saturating_sub(s.cached) as f64
                + cached * s.cached as f64
                + output * s.output as f64)
                / 1e6;
        }
    }
    fn value(self, metric: Metric) -> f64 {
        match metric {
            Metric::Tokens => self.spent.tokens() as f64,
            Metric::Cost => self.usd,
            Metric::Time => self.spent.seconds as f64,
            Metric::Messages => self.spent.turns as f64,
        }
    }
    fn display(self, metric: Metric) -> String {
        if metric == Metric::Cost && self.priced == 0
            || metric == Metric::Tokens && self.spent.tokens() == 0
        {
            return "—".to_string();
        }
        metric.format(self.value(metric))
    }
}
impl Metric {
    fn format(self, n: f64) -> String {
        match self {
            Self::Cost if n > 0. && n < 0.01 => "<$0.01".into(),
            Self::Cost if n >= 1000. => format!("$ {}", count(n.round() as u64)),
            Self::Cost => format!("${n:.2}"),
            Self::Time => time_spent(n.round() as u64),
            _ => count(n.round() as u64),
        }
    }
}
struct EditRate {
    provider: Provider,
    id: String,
    rates: [f64; 3],
}
#[derive(Default)]
pub(super) struct Counted {
    ledger: Ledger,
    read: Option<Instant>,
    /// Index into `SPANS`.
    span: usize,
    metric: Metric,
    provider: Option<Provider>,
    daily: bool,
    editor: Option<EditRate>,
    page: usize,
}
impl Counted {
    fn read(&mut self) {
        if self
            .read
            .is_none_or(|t| t.elapsed() > Duration::from_secs(3))
        {
            self.read = Some(Instant::now());
            self.ledger = Ledger::load();
        }
    }
    fn example(&mut self) {
        let Some(today) = crate::clock::today() else {
            return;
        };
        self.read = Some(Instant::now());
        self.ledger = Ledger::default();
        self.span = 1;
        for i in 0..30_u64 {
            for (k, (provider, model)) in [
                (Provider::OpenAI, "gpt-5.6-sol"),
                (Provider::Google, "gemini-neon"),
                (Provider::Claude, "claude-opus-5-6"),
            ]
            .into_iter()
            .enumerate()
            {
                let n = (i * 37 + k as u64 * 11) % 9;
                if n < 3 + k as u64 {
                    continue;
                }
                let spent = Spent {
                    turns: n,
                    input: n * 61_000,
                    cached: n * 47_000,
                    output: n * 2_100,
                    seconds: n * 74,
                    ..Default::default()
                };
                self.ledger.add(
                    today - time::Duration::days(29 - i as i64),
                    Row {
                        provider,
                        model: model.into(),
                        spent,
                    },
                );
            }
        }
    }
}
/// The legend also names each series.
fn hue(p: Provider) -> Color32 {
    match p {
        Provider::OpenAI => Color32::from_rgb(57, 135, 229),
        Provider::Google => Color32::from_rgb(210, 112, 31),
        Provider::Claude => VIOLET,
        Provider::OpenCode => MINT,
        Provider::Grok => Color32::from_rgb(138, 171, 196),
        Provider::Muse => PINK,
        _ => ecolor::Hsva::new((p.slot() as f32 * 0.618034).fract(), 0.52, 0.87, 1.).into(),
    }
}
fn time_spent(seconds: u64) -> String {
    match seconds {
        0..60 => format!("{seconds} s"),
        60..3600 => format!("{} min", seconds / 60),
        _ => format!("{:.1} h", seconds as f64 / 3600.),
    }
}
fn tile(ui: &mut Ui, width: f32, value: &str, name: &str, selected: Option<bool>) -> Response {
    let (r, hit) = ui.allocate_exact_size(
        vec2(width, 56.),
        if selected.is_some() {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let p = ui.painter();
    let active = selected == Some(true);
    p.rect_filled(
        r,
        7.,
        if active {
            MINT.gamma_multiply(0.13)
        } else if selected.is_some() && hit.hovered() {
            Color32::from_white_alpha(22)
        } else {
            Color32::from_white_alpha(11)
        },
    );
    if active {
        p.rect_stroke(
            r,
            7.,
            Stroke::new(1_f32, MINT.gamma_multiply(0.65)),
            StrokeKind::Inside,
        );
    }
    let at = r.left_top() + vec2(9., 20.);
    let g = p.layout_no_wrap(value.into(), bold(if width < 99. { 16. } else { 18. }), FG);
    p.galley(ink_origin(&g, at, Align::Min), g, FG);
    let below = r.left_top() + vec2(9., 41.);
    text(
        p,
        below,
        Align2::LEFT_CENTER,
        name,
        12.,
        if active { MINT } else { DIM },
    );
    if selected.is_some() {
        hit.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        hit
    }
}
fn day_name(d: Date) -> String {
    format!("{} {}", &d.month().to_string()[..3], d.day())
}

impl Studio {
    pub(super) fn spent_today(&mut self, p: Provider) -> Spent {
        if self.capture.is_some() || cfg!(test) {
            if self.book.usage.read.is_none() {
                self.book.usage.example();
            }
        } else {
            self.book.usage.read();
        }
        crate::clock::today().map_or_else(Spent::default, |d| self.book.usage.ledger.on(d, p))
    }
    pub(super) fn usage_page(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if self.capture.is_some() || cfg!(test) {
            if self.book.usage.read.is_none() {
                self.book.usage.example();
            }
        } else {
            self.book.usage.read();
            if self.producer.account(Provider::OpenAI).standing == Standing::Connected {
                self.book.providers.ask(&ctx, Provider::OpenAI);
            }
        }
        let book = &mut self.book.usage;
        ui.horizontal(|ui| {
            ui.label(title("Used by Vibe", 15.));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for (i, (_, name)) in SPANS.iter().enumerate().rev() {
                    if tab(ui, name, book.span == i).clicked() {
                        book.span = i;
                        book.page = 0;
                        book.editor = None;
                    }
                }
            });
        });
        let Some(today) = crate::clock::today() else {
            return;
        };
        book.dashboard(ui, &mut self.producer, today);

        // Codex also tells what the whole account used, outside Vibe too.
        if let Some(r) = self.book.providers.report(Provider::OpenAI)
            && !r.days.is_empty()
        {
            group(ui, "Everything on your ChatGPT account");
            label(ui, "Codex in every app, as OpenAI counts it.");
            ui.add_space(2.);
            let within = |n: i64| -> u64 {
                let from = today - time::Duration::days(n - 1);
                r.days.iter().filter(|d| d.0 >= from).map(|d| d.1).sum()
            };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.;
                let w = (ui.available_width() - 24.) / 4.;
                tile(ui, w, &count(within(1)), "Tokens today", None);
                tile(ui, w, &count(within(7)), "7 days", None);
                tile(ui, w, &count(within(30)), "30 days", None);
                if let Some(all) = r.lifetime {
                    tile(ui, w, &count(all), "All time", None);
                }
            });
        }
        ui.add_space(8.);
        label(
            ui,
            "Counted on this computer from what each provider reports. Only numbers and model names are kept.",
        );
    }
}

fn name(producer: &Producer, p: Provider) -> String {
    if p.custom() {
        producer.provider_name(p)
    } else {
        short(p).into()
    }
}
/// Keep each swatch and its label together when the legend wraps.
fn legend(ui: &mut Ui, provider: Provider, name: &str, caption: &str, active: bool) -> Response {
    let ink = if active { FG } else { DIM };
    let g = ui.painter().layout_no_wrap(caption.into(), bold(12.5), ink);
    let (r, hit) = ui.allocate_exact_size(vec2(g.size().x + 27., 27.), Sense::click());
    let p = ui.painter();
    if active || hit.hovered() {
        p.rect_filled(
            r,
            5.,
            Color32::from_white_alpha(if active { 28 } else { 12 }),
        );
    }
    p.circle_filled(pos2(r.left() + 10., r.center().y), 4., hue(provider));
    p.galley(
        ink_origin(&g, pos2(r.left() + 20., r.center().y), Align::Min),
        g,
        ink,
    );
    hit.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, active, name));
    hit.on_hover_cursor(CursorIcon::PointingHand)
}
const PAGE: usize = 8;
impl Counted {
    fn dashboard(&mut self, ui: &mut Ui, producer: &mut Producer, today: Date) {
        let days = SPANS[self.span].0;
        let from = if days == 0 {
            self.ledger
                .since()
                .and_then(|s| {
                    Date::parse(s, &time::format_description::well_known::Iso8601::DATE).ok()
                })
                .unwrap_or(today)
                .min(today - time::Duration::days(6))
        } else {
            today - time::Duration::days(i64::from(days) - 1)
        };
        let mut rows = self.ledger.rows(Some(from));
        if rows.is_empty() {
            label(
                ui,
                if self.ledger.since().is_some() {
                    "No messages in this period. Try a longer range."
                } else {
                    "Usage starts with your next message to Cue."
                },
            );
            return;
        }
        let mut totals = [Total::default(); Provider::COUNT];
        for row in &rows {
            totals[row.provider.slot()].add(row.spent, producer.rate(row.provider, &row.model));
        }
        if self
            .provider
            .is_some_and(|p| totals[p.slot()].spent.turns == 0)
        {
            self.provider = None;
        }
        rows.retain(|r| self.provider.is_none_or(|p| p == r.provider));
        let mut sum = Total::default();
        for row in &rows {
            sum.add(row.spent, producer.rate(row.provider, &row.model));
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            let width = (ui.available_width() - 18.) / 4.;
            for (metric, caption, note) in [
                (
                    Metric::Tokens,
                    "Tokens",
                    "Input including cache hits, plus output",
                ),
                (
                    Metric::Cost,
                    "Est. cost",
                    "USD estimate based on rates you set for each model",
                ),
                (Metric::Messages, "Messages", "Requests sent to Cue"),
                (Metric::Time, "Working", "Time providers spent on requests"),
            ] {
                let v = sum.display(metric);
                let hit = tile(ui, width, &v, caption, Some(self.metric == metric));
                hit.widget_info(|| {
                    WidgetInfo::selected(WidgetType::Button, true, self.metric == metric, caption)
                });
                if hit.on_hover_text(note).clicked() {
                    self.metric = metric;
                    self.page = 0;
                }
            }
        });
        let mut by_day = Vec::new();
        for (date, day) in self.ledger.days(from, today) {
            let mut by_provider = [Total::default(); Provider::COUNT];
            let mut total = Total::default();
            for r in day
                .iter()
                .filter(|r| self.provider.is_none_or(|p| p == r.provider))
            {
                let price = producer.rate(r.provider, &r.model);
                by_provider[r.provider.slot()].add(r.spent, price);
                total.add(r.spent, price);
            }
            if total.spent.turns > 0 {
                by_day.push((date, total, by_provider));
            }
        }
        let s = sum.spent;
        if self.metric == Metric::Cost && sum.priced == 0 {
            label(
                ui,
                "Select a model below and enter its USD rates to estimate cost. Models without rates are excluded.",
            );
        } else if self.metric == Metric::Tokens && s.tokens() == 0 {
            label(
                ui,
                "No token counts reported. Choose Messages or Working to see activity.",
            );
        } else {
            bars(ui, producer, &by_day, from, today, self.metric);
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6., 4.);
            let mut filter = self.provider;
            if tab(ui, "All", filter.is_none()).clicked() {
                filter = None;
            }
            for p in Provider::ALL {
                let t = totals[p.slot()];
                if t.spent.turns == 0 {
                    continue;
                }
                let n = name(producer, p);
                let small = if n.chars().count() > 19 {
                    format!("{}…", n.chars().take(18).collect::<String>())
                } else {
                    n.clone()
                };
                let value = t.display(self.metric);
                let caption = format!("{small}  {value}");
                if legend(ui, p, &n, &caption, filter == Some(p))
                    .on_hover_text(format!("{n}  ·  {}", turns(t.spent)))
                    .clicked()
                {
                    filter = if filter == Some(p) { None } else { Some(p) };
                }
            }
            if self.provider != filter {
                self.provider = filter;
                self.page = 0;
                self.editor = None;
            }
        });
        if s.unreported > 0 {
            label(
                ui,
                &format!(
                    "Token counts available for {} of {} messages.",
                    s.turns.saturating_sub(s.unreported),
                    s.turns
                ),
            );
        }
        if s.tokens() > 0 {
            token_mix(ui, s);
        }
        if sum.priced > 0 {
            label(
                ui,
                &format!(
                    "Estimated at your current USD rates for {:.1}% of reported tokens. Your bill may differ.",
                    100. * sum.priced as f64 / s.tokens() as f64
                ),
            );
        }
        ui.horizontal(|ui| {
            for (daily, label) in [(false, "Models"), (true, "Days")] {
                if tab(ui, label, self.daily == daily).clicked() {
                    self.daily = daily;
                    self.editor = None;
                    self.page = 0;
                }
            }
            let n = if self.daily { by_day.len() } else { rows.len() };
            let pages = n.div_ceil(PAGE).max(1);
            self.page = self.page.min(pages - 1);
            if pages > 1 {
                if ui
                    .add_enabled(self.page > 0, InkButton::new("Prev"))
                    .clicked()
                {
                    self.page -= 1;
                }
                ui.label(format!("{} / {pages}", self.page + 1));
                if ui
                    .add_enabled(self.page + 1 < pages, InkButton::new("Next"))
                    .clicked()
                {
                    self.page += 1;
                }
            } else if !self.daily {
                ui.label(
                    RichText::new("Select a model to set rates")
                        .size(12.)
                        .color(DIM),
                );
            }
        });
        if let Some(editor) = &mut self.editor
            && editor.show(ui, producer)
        {
            self.editor = None;
        }
        let start = self.page * PAGE;
        let row_total = |r: &Row| {
            let mut t = Total::default();
            t.add(r.spent, producer.rate(r.provider, &r.model));
            t
        };
        if self.daily {
            table_row(ui, "Date", "", None, None);
            for (day, total, _) in by_day.iter().rev().skip(start).take(PAGE) {
                table_row(ui, &day.to_string(), "", None, Some(*total));
            }
        } else {
            table_row(ui, "Model", "", None, None);
            rows.sort_by_cached_key(|r| {
                std::cmp::Reverse(row_total(r).value(self.metric).to_bits())
            });
            for row in rows.iter().skip(start).take(PAGE) {
                let p = row.provider;
                let model = if row.model.is_empty() {
                    "Default".into()
                } else {
                    crate::panel::model_name(&row.model)
                };
                let origin = name(producer, p);
                if table_row(ui, &model, &origin, Some(p), Some(row_total(row)))
                    .on_hover_text(format!(
                        "{origin}  ·  {}\nEdit USD rates for this model",
                        row.model
                    ))
                    .clicked()
                {
                    self.editor = Some(EditRate {
                        provider: p,
                        id: row.model.clone(),
                        rates: producer.rate(p, &row.model).unwrap_or_default(),
                    });
                }
            }
        }
    }
}

impl EditRate {
    fn show(&mut self, ui: &mut Ui, producer: &mut Producer) -> bool {
        let mut close = false;
        frame(Color32::from_white_alpha(10), 10, 8)
            .corner_radius(6.)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(
                    Label::new(title(
                        &format!("{}  ·  {}", name(producer, self.provider), self.id),
                        13.,
                    ))
                    .truncate(),
                );
                label(
                    ui,
                    "USD per million tokens. Applies to all dates for this model.",
                );
                ui.horizontal_wrapped(|ui| {
                    for (heading, rate) in ["Input", "Cached", "Output"]
                        .into_iter()
                        .zip(&mut self.rates)
                    {
                        ui.label(RichText::new(heading).color(DIM).size(12.));
                        ui.add(
                            DragValue::new(rate)
                                .range(0.0..=1_000_000.)
                                .speed(0.01)
                                .max_decimals(6)
                                .prefix("$"),
                        );
                    }
                });
                ui.horizontal(|ui| {
                    if ui.ink_button("Save rates").clicked() {
                        producer.set_rate(self.provider, &self.id, Some(self.rates));
                        close = true;
                    }
                    if ui.ink_button("Cancel").clicked() {
                        close = true;
                    }
                    if producer.rate(self.provider, &self.id).is_some()
                        && ui.ink_button("Clear").clicked()
                    {
                        producer.set_rate(self.provider, &self.id, None);
                        close = true;
                    }
                });
            });
        close
    }
}
fn token_mix(ui: &mut Ui, s: Spent) {
    let parts = [
        (
            "Input",
            s.input.saturating_sub(s.cached),
            Color32::from_rgb(100, 164, 240),
        ),
        ("Cached", s.cached, MINT),
        ("Output", s.output, VIOLET),
    ];
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.), Sense::hover());
    let mut x = r.left();
    let p = ui.painter();
    for (i, (label, n, color)) in parts.into_iter().enumerate() {
        let end = x + r.width() * (n as f64 / s.tokens() as f64) as f32;
        if end > x + 1. {
            p.rect_filled(
                Rect::from_min_max(pos2(x, r.top() + 2.), pos2(end - 1., r.top() + 7.)),
                1.,
                color,
            );
        }
        x = end;
        let at = r.left_top() + vec2(i as f32 * r.width() / 3., 21.);
        p.circle_filled(at + vec2(4., 0.), 3., color);
        let caption = if i == 1 && r.width() >= 470. && s.input > 0 {
            format!(
                "{label}  {}  ({:.0}%)",
                count(n),
                100. * n as f64 / s.input as f64
            )
        } else {
            format!("{label}  {}", count(n))
        };
        text(
            p,
            at + vec2(12., 0.),
            Align2::LEFT_CENTER,
            caption,
            12.,
            DIM,
        );
    }
}
type Daily = (Date, Total, [Total; Provider::COUNT]);
/// Keep the entire history visible. Group neighboring days as the plot narrows.
fn bars(ui: &mut Ui, producer: &Producer, days: &[Daily], from: Date, today: Date, metric: Metric) {
    let len = (today - from).whole_days() as usize + 1;
    let capacity = ((ui.available_width() - 52.) / 5.).max(7.) as usize;
    let step_days = len.div_ceil(capacity);
    let n = len.div_ceil(step_days);
    let date = |i: usize| from + time::Duration::days((i * step_days) as i64);
    let mut stacks = vec![[0.; Provider::COUNT]; n];
    for (day, _, amounts) in days {
        let group = (*day - from).whole_days() as usize / step_days;
        for (slot, t) in stacks[group].iter_mut().zip(amounts) {
            *slot += t.value(metric);
        }
    }
    let most = stacks
        .iter()
        .map(|s| s.iter().sum::<f64>())
        .fold(0., f64::max)
        .max(f64::EPSILON);
    let (rect, hit) = ui.allocate_exact_size(vec2(ui.available_width(), 132.), Sense::hover());
    let plot = Rect::from_min_max(rect.min + vec2(53., 8.), rect.max - vec2(2., 20.));
    let p = ui.painter();
    for (share, value) in [(0., 0.), (0.5, most / 2.), (1., most)] {
        let y = lerp(plot.bottom()..=plot.top(), share);
        p.hline(
            plot.x_range(),
            y,
            Stroke::new(1_f32, Color32::from_white_alpha(18)),
        );
        let at = pos2(plot.left() - 7., y);
        text(p, at, Align2::RIGHT_CENTER, metric.format(value), 11., DIM);
    }
    let step = plot.width() / n as f32;
    let width = (step * 0.7).clamp(2., 24.);
    let near = hit
        .hover_pos()
        .filter(|at| at.x >= plot.left())
        .map(|at| (((at.x - plot.left()) / step) as usize).min(n - 1));
    if let Some(i) = near {
        let x = plot.left() + step * i as f32;
        let band = Rect::from_x_y_ranges(x..=x + step, plot.y_range());
        p.rect_filled(band, 0., Color32::from_white_alpha(12));
    }
    for (i, stack) in stacks.iter().enumerate() {
        let x = plot.left() + step * (i as f32 + 0.5);
        let mut y = plot.bottom();
        for (provider, spent) in Provider::ALL.into_iter().zip(stack) {
            let h = plot.height() * (*spent / most) as f32;
            if h < 0.5 {
                continue;
            }
            // A thin gap keeps neighbours apart without relying on color.
            let top = y - h;
            let bar = Rect::from_x_y_ranges(
                x - width / 2.0..=x + width / 2.,
                top..=(y - 1.).max(top + 0.5),
            );
            p.rect_filled(bar, (width / 5.).min(2.), hue(provider));
            y = top;
        }
    }
    for i in [0, n / 2, n - 1] {
        let (x, align) = match i {
            0 => (plot.left(), Align2::LEFT_CENTER),
            i if i == n - 1 => (plot.right(), Align2::RIGHT_CENTER),
            i => (plot.left() + step * (i as f32 + 0.5), Align2::CENTER_CENTER),
        };
        let name = if i == n - 1 {
            "Today".into()
        } else {
            day_name(date(i))
        };
        text(p, pos2(x, plot.bottom() + 12.), align, name, 11., DIM);
    }
    if let Some(i) = near {
        hit.on_hover_ui_at_pointer(|ui| {
            let last = (date(i) + time::Duration::days(step_days as i64 - 1)).min(today);
            let range = if date(i) == last {
                date(i).to_string()
            } else {
                format!("{} – {last}", date(i))
            };
            ui.label(title(&range, 13.));
            let mut none = true;
            for (provider, value) in Provider::ALL.into_iter().zip(stacks[i]) {
                if value > 0. {
                    none = false;
                    key(
                        ui,
                        provider,
                        &format!("{}    {}", name(producer, provider), metric.format(value)),
                    );
                }
            }
            if none {
                label(ui, "No recorded usage for this metric");
            }
        });
    }
}
/// A colored mark with its name in ordinary ink.
fn key(ui: &mut Ui, provider: Provider, name: &str) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(9., 16.), Sense::hover());
        let mark = Rect::from_center_size(r.center(), vec2(9., 9.));
        ui.painter().rect_filled(mark, 2., hue(provider));
        ui.label(RichText::new(name).size(12.5));
    });
}

fn table_row(
    ui: &mut Ui,
    name: &str,
    note: &str,
    provider: Option<Provider>,
    total: Option<Total>,
) -> Response {
    let width = ui.available_width();
    let columns = [width - 228., width - 169., width - 115., width - 55., width];
    let (r, hit) = ui.allocate_exact_size(
        vec2(width, 25.),
        if provider.is_some() {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let p = ui.painter();
    let ink = if total.is_some() { FG } else { DIM };
    if provider.is_some() && hit.hovered() {
        p.rect_filled(r, 3., Color32::from_white_alpha(12));
    }
    let rest = if let Some(t) = total {
        [Metric::Messages, Metric::Tokens, Metric::Cost, Metric::Time].map(|m| t.display(m))
    } else {
        ["Msgs", "Tokens", "Est. USD", "Time"].map(String::from)
    };
    let mut left = r.left();
    if let Some(provider) = provider {
        let mark = Rect::from_center_size(pos2(left + 5., r.center().y), vec2(9., 9.));
        p.rect_filled(mark, 2., hue(provider));
        left += 18.;
    }
    let mut job = text::LayoutJob::default();
    let format = |color| TextFormat::simple(FontId::proportional(12.5), color);
    job.append(name, 0., format(ink));
    job.append(note, 8., format(DIM));
    job.wrap = text::TextWrapping::truncate_at_width((columns[0] - 18.).max(45.));
    let g = p.layout_job(job);
    p.galley(pos2(left, r.center().y - g.size().y / 2.), g, ink);
    for (x, cell) in columns[1..].iter().zip(rest) {
        let at = pos2(r.left() + x, r.center().y);
        p.text(
            at,
            Align2::RIGHT_CENTER,
            cell,
            FontId::proportional(12.5),
            ink,
        );
    }
    line(
        p,
        r.left_bottom(),
        r.right_bottom(),
        Color32::from_white_alpha(16),
    );

    if provider.is_some() {
        hit.widget_info(|| {
            WidgetInfo::labeled(WidgetType::Button, true, format!("Set rates for {name}"))
        });
        hit.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        hit
    }
}
#[test]
fn estimates_count_cached_input_once_and_exclude_unpriced_models() {
    let mut sum = Total::default();
    let s = Spent {
        turns: 1,
        input: 1_000_000,
        cached: 400_000,
        output: 100_000,
        ..Default::default()
    };
    sum.add(s, None);
    assert_eq!(sum.display(Metric::Cost), "—");
    sum.add(s, Some([2., 0.5, 10.]));
    assert_eq!(sum.display(Metric::Cost), "$2.40");
    assert_eq!(sum.priced, 1_100_000);
    assert_eq!(sum.spent.tokens(), 2_200_000);
}
