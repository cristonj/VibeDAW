//! Chord changes in the active clip, aligned with the notes and velocity lane.
use super::*;
use std::sync::Arc;

pub(super) const HEIGHT: f32 = 18.;

pub(super) struct Label {
    start: f32,
    end: f32,
    name: String,
}

// Keep just the open roll's analysis. Holding the note snapshot makes pointer
// comparison safe across edits, undo and tool previews.
#[derive(Clone)]
struct Cache {
    notes: SharedList<Note>,
    origin: f32,
    key: String,
    keys: SharedList<KeyChange>,
    labels: Arc<[Label]>,
}

pub(super) fn labels(ui: &Ui, project: &Project, clip: &Clip) -> Option<Arc<[Label]>> {
    let id = ui.id().with("roll chords");
    if let Some(cache) = ui.data(|d| d.get_temp::<Cache>(id))
        && std::ptr::eq(cache.notes.as_slice(), clip.notes.as_slice())
        && cache.origin == clip.start
        && cache.key == project.key
        && cache.keys == project.keys
    {
        return (!cache.labels.is_empty()).then_some(cache.labels);
    }
    let labels: Arc<[Label]> = changes(project, clip).into();
    let cache = Cache {
        notes: clip.notes.clone(),
        origin: clip.start,
        key: project.key.clone(),
        keys: project.keys.clone(),
        labels: labels.clone(),
    };
    ui.data_mut(|d| d.insert_temp(id, cache));
    (!labels.is_empty()).then_some(labels)
}

fn changes(project: &Project, clip: &Clip) -> Vec<Label> {
    let mut notes: Vec<_> = clip.notes.iter().collect();
    notes.sort_unstable_by(|a, b| a.start.total_cmp(&b.start));
    let mut labels: Vec<Label> = Vec::new();
    let mut held = std::collections::BTreeMap::<u8, f32>::new();
    let mut pitches = Vec::new();
    let mut notes = notes.into_iter().peekable();
    let mut repeat = false;
    loop {
        // A release can change a chord even if no new notes start.
        let attack = notes.peek().map_or(f32::INFINITY, |n| n.start);
        let release = held.values().copied().fold(f32::INFINITY, f32::min);
        let start = attack.min(release);
        if !start.is_finite() {
            break;
        }
        let attacked = attack == start;
        if let Some(prev) = labels.last_mut() {
            prev.end = prev.end.min(start);
        }
        // A downstroke can spread across a tenth of a beat. Only collect
        // notes that actually overlap, and never chain into the next stroke.
        let mut until = f32::INFINITY;
        let mut last = start;
        while let Some(n) = notes.next_if(|n| attacked && n.start <= start + 0.1 && n.start < until)
        {
            last = n.start;
            let end = n.start + n.duration;
            until = until.min(end);
            let release = held.entry(n.pitch).or_default();
            *release = release.max(end);
        }
        held.retain(|_, end| *end > last);
        let end = held.values().copied().fold(f32::INFINITY, f32::min);
        // Ignore the staggered tail of a strum, just as we group its attacks.
        if !attacked && (held.len() < 2 || end.min(attack) - start < 0.1) {
            continue;
        }
        if held.len() < 2 {
            repeat = false;
            continue;
        }
        pitches.clear();
        pitches.extend(held.keys().copied());
        let key = project.key_at(clip.start + start);
        let Some(name) = chord_name(&pitches, flats(key)) else {
            repeat = false;
            continue;
        };
        if repeat
            && let Some(prev) = labels.last_mut()
            && prev.name == name
            && start - prev.end <= 0.25
        {
            prev.end = end;
        } else {
            labels.push(Label { start, end, name });
        }
        repeat = true;
    }
    labels
}

pub(super) fn draw(ui: &mut Ui, labels: &[Label], x: f32, ppb: f32, key: f32, accent: Color32) {
    let (outer, hit) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
    let row = Rect::from_min_max(outer.min + vec2(key, 0.), outer.max - vec2(10., 0.));
    let p = ui.painter();
    text(
        p,
        row.left_center() - vec2(8., 0.),
        Align2::RIGHT_CENTER,
        "Chords",
        10.,
        DIM,
    );
    let ink = track_ink(accent);
    let left = (row.left() - x) / ppb;
    let first = labels.partition_point(|l| l.end <= left);
    let mut visible = labels[first..].iter().peekable();
    while let Some(label) = visible.next() {
        let start = x + label.start * ppb;
        if start >= row.right() {
            break;
        }
        let end = x + label.end * ppb;
        let span = Rect::from_x_y_ranges(start..=end, row.y_range()).intersect(row);
        let hover = hit.hover_pos().is_some_and(|at| span.contains(at));
        let fill = PANEL.lerp_to_gamma(ink, if hover { 0.2 } else { 0.09 });
        p.rect_filled(span, 0., fill);
        if start >= row.left() {
            line(p, span.left_top(), span.left_bottom(), ink);
        }
        // Use any rest that follows, but never truncate a name into a different
        // chord or write over the next change.
        let right = visible
            .peek()
            .map_or(row.right(), |next| (x + next.start * ppb).min(row.right()));
        let g = p.layout_no_wrap(label.name.clone(), bold(11.5), ink);
        if g.mesh_bounds.width() + 10. <= right - span.left() {
            p.galley(
                ink_origin(&g, span.left_center() + vec2(5., 0.), Align::Min),
                g,
                ink,
            );
        } else if hover {
            hit.clone().on_hover_text(&label.name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn releases_extend_doubled_chords_and_reveal_changes_without_an_attack() {
        let mut clip = Clip::new("Keys", 0., 4.);
        for pitch in [60, 64, 67] {
            clip.add(pitch, 0., 4., 0.8);
        }
        clip.add(72, 0., 0.25, 0.8);
        let project = Project::demo();
        let labels = changes(&project, &clip);
        assert_eq!(labels.len(), 1);
        assert_eq!((labels[0].name.as_str(), labels[0].end), ("C", 4.));
        clip.add(70, 0., 2., 0.8);
        let labels = changes(&project, &clip);
        assert_eq!(labels.len(), 2);
        assert_eq!((labels[0].name.as_str(), labels[0].end), ("C7", 2.));
        assert_eq!(
            (labels[1].name.as_str(), labels[1].start, labels[1].end),
            ("C", 2., 4.)
        );
    }

    #[test]
    fn downstrokes_share_a_name_until_a_change_or_a_rest() {
        let mut c = Clip::new("Guitar", 0., 16.);
        // Pitch order in the clip need not be time order.
        for (start, root) in [(0., 43), (1., 43), (2., 50), (4., 50)] {
            for (offset, step) in [(0.04, 7), (0.08, 12), (0., 0)] {
                c.add(root + step, start + offset, 0.875, 0.8);
            }
        }
        let labels = changes(&Project::demo(), &c);
        let spans: Vec<_> = labels
            .iter()
            .map(|l| (l.start, l.end, l.name.as_str()))
            .collect();
        assert_eq!(
            spans,
            [(0., 1.875, "G5"), (2., 2.875, "D5"), (4., 4.875, "D5")]
        );
    }

    #[test]
    fn held_bass_counts_and_a_new_attack_ends_the_previous_label() {
        let mut project = Project::demo();
        project.key = "C major".into();
        project.keys = vec![KeyChange {
            beat: 9.,
            key: "F major".into(),
        }]
        .into();
        let mut c = Clip::new("Keys", 8., 4.);
        for pitch in [52, 55, 60] {
            c.add(pitch, 0., 2., 0.8);
        }
        c.add(58, 1., 1., 0.8);
        for pitch in [46, 50, 53] {
            c.add(pitch, 2., 1., 0.8);
        }
        let labels = changes(&project, &c);
        assert_eq!(labels[0].name, "C/E");
        assert_eq!(labels[0].end, 1.);
        assert_eq!(labels[1].name, "C7/E");
        assert_eq!(labels[2].name, "Bb");
    }

    #[test]
    fn separate_notes_octaves_and_unknown_clusters_stay_unlabelled() {
        let mut c = Clip::new("Keys", 0., 4.);
        c.add(60, 0., 0.05, 0.8);
        c.add(67, 0.05, 0.25, 0.8);
        for pitch in [60, 72] {
            c.add(pitch, 1., 0.5, 0.8);
        }
        for pitch in [60, 61, 62] {
            c.add(pitch, 2., 0.5, 0.8);
        }
        assert!(changes(&Project::demo(), &c).is_empty());
    }
}
