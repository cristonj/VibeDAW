//! Chord diagrams and the fingerings they show.
use super::hands::Place;
pub(super) use crate::model::chord_name as name;

/// Strings needed at once before a diagram helps.
const FEWEST: usize = 3;
/// Frets every diagram shows, so they line up across the page.
const ROWS: u8 = 4;

/// One pressed or open string.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Held {
    pub fret: u8,
    /// Zero when open, or when no usual fingering fits.
    pub finger: u8,
}
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Diagram {
    /// Empty when the notes have no usual name.
    pub name: String,
    /// From the highest string. None is not played.
    pub strings: Vec<Option<Held>>,
    /// The fret of the first row.
    pub base: u8,
    pub rows: u8,
    /// Shown a moment ago, so the name is enough.
    pub again: bool,
}
impl Diagram {
    /// The shape for what sounds, given as sounding pitch and place.
    pub fn of(notes: &[(u8, Place)], strings: usize, flats: bool) -> Option<Self> {
        let mut held: Vec<Option<Held>> = vec![None; strings];
        for (_, p) in notes {
            *held.get_mut(p.string.checked_sub(1)? as usize)? = Some(Held {
                fret: p.fret,
                finger: 0,
            });
        }
        let mut midi: Vec<u8> = notes.iter().map(|n| n.0).collect();
        midi.sort_unstable();
        let one = midi.iter().all(|m| m % 12 == midi[0] % 12);
        if held.iter().flatten().count() < FEWEST || one {
            return None;
        }
        fingers(&mut held);
        let pressed = || held.iter().flatten().map(|h| h.fret).filter(|f| *f > 0);
        let high = pressed().max().unwrap_or(0);
        let base = if high <= ROWS {
            1
        } else {
            pressed().min().unwrap_or(1)
        };
        Some(Self {
            name: name(&midi, flats).unwrap_or_default(),
            rows: ROWS.max((high + 1).saturating_sub(base)),
            strings: held,
            base,
            again: false,
        })
    }
    /// The name as musicians write it.
    pub fn title(&self) -> String {
        let mut out = String::new();
        let mut rest = self.name.chars().peekable();
        let mut root = false;
        while let Some(c) = rest.next() {
            let number = rest.peek().is_some_and(char::is_ascii_digit);
            out.push(match c {
                '#' => '♯',
                'b' if root || number => '♭',
                c => c,
            });
            root = c.is_ascii_uppercase();
        }
        out
    }
    /// Strings one finger lies across: finger, fret, first and last string.
    pub fn barre(&self) -> Option<(u8, usize, usize)> {
        let under: Vec<_> = self
            .strings
            .iter()
            .enumerate()
            .filter_map(|(i, h)| h.filter(|h| h.finger == 1).map(|h| (i, h.fret)))
            .collect();
        let (first, last) = (under.first()?, under.last()?);
        (first.0 != last.0).then_some((first.1, first.0, last.0))
    }
}

/// The first finger takes the lowest fret, and the others follow fret by fret.
fn fingers(strings: &mut [Option<Held>]) {
    // From the lowest string, as the hand reaches them.
    let mut pressed: Vec<(u8, usize)> = strings
        .iter()
        .enumerate()
        .rev()
        .filter_map(|(i, h)| h.filter(|h| h.fret > 0).map(|h| (h.fret, i)))
        .collect();
    pressed.sort_by_key(|p| p.0);
    let Some(&(low, _)) = pressed.first() else {
        return;
    };
    let lowest: Vec<usize> = pressed
        .iter()
        .take_while(|p| p.0 == low)
        .map(|p| p.1)
        .collect();
    let (a, b) = (lowest[lowest.len() - 1], lowest[0]);
    let open = |s: &Option<Held>| s.is_some_and(|h| h.fret == 0);
    let flat = lowest.len() > 1
        && !strings[a..=b].iter().any(open)
        && (pressed.len() > 4 || !strings.iter().any(open));
    let first = if flat { lowest.len() } else { 0 };
    let rest = &pressed[first..];
    let mut last = u8::from(flat);
    if rest.len() + usize::from(flat) > 4 {
        return;
    }
    if flat {
        for i in lowest {
            strings[i].as_mut().unwrap().finger = 1;
        }
    }
    for (k, &(fret, i)) in rest.iter().enumerate() {
        let left = (rest.len() - 1 - k) as u8;
        last = (last + 1).max(1 + fret - low).min(4 - left);
        strings[i].as_mut().unwrap().finger = last;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A shape written from the lowest string, as guitarists do.
    fn read(shape: &str) -> Option<Diagram> {
        let open = [40, 45, 50, 55, 59, 64_u8];
        let notes: Vec<_> = shape
            .bytes()
            .enumerate()
            .filter(|(_, b)| *b != b'x')
            .map(|(i, b)| {
                let place = Place {
                    string: 6 - i as u8,
                    fret: b - b'0',
                    finger: 0,
                };
                (open[i] + b - b'0', place)
            })
            .collect();
        Diagram::of(&notes, 6, false)
    }

    #[test]
    fn a_beginners_chart_gets_its_names() {
        for (shape, name) in [
            ("022100", "E"),
            ("022000", "Em"),
            ("x02220", "A"),
            ("x02210", "Am"),
            ("xx0232", "D"),
            ("xx0231", "Dm"),
            ("x32010", "C"),
            ("320033", "G"),
            ("x3321x", "F/C"),
            ("020100", "E7"),
            ("x02020", "A7"),
            ("xx0212", "D7"),
            ("x32310", "C7"),
            ("320001", "G7"),
            ("020000", "Em7"),
            ("x02010", "Am7"),
            ("x32000", "Cmaj7"),
            ("xx0222", "Dmaj7"),
            ("x02120", "Amaj7"),
            ("x3301x", "Csus4"),
            ("x3001x", "Csus2"),
            ("x02230", "Asus4"),
            ("x02200", "Asus2"),
            ("xx0233", "Dsus4"),
            ("xx0230", "Dsus2"),
        ] {
            assert_eq!(read(shape).unwrap().name, name, "{shape}");
        }
        assert_eq!(name(&[46, 53, 58], true).as_deref(), Some("Bb5"));
        // A cluster has no usual name, and two strings need no diagram.
        assert_eq!(name(&[60, 61, 62], false), None);
        assert_eq!(read("35xxxx"), None);
    }

    #[test]
    fn fingers_follow_the_usual_hand() {
        for (shape, expected) in [
            ("x32010", "032010"),
            ("320033", "210034"),
            ("133211", "134211"),
            ("355xxx", "134000"),
            ("xx0232", "000132"),
            ("x02220", "001230"),
            ("555xxx", "111000"),
            ("x32310", "032410"),
        ] {
            let d = read(shape).unwrap();
            let got: String = d
                .strings
                .iter()
                .rev()
                .map(|h| h.map_or(0, |h| h.finger).to_string())
                .collect();
            assert_eq!(got, expected, "{shape}");
        }
        assert_eq!(read("133211").unwrap().barre(), Some((1, 0, 5)));
        assert_eq!(read("x02220").unwrap().barre(), None);
        assert_eq!(read("577xxx").unwrap().base, 5);
        let title = |name: &str| {
            let mut d = read("x32010").unwrap();
            d.name = name.into();
            d.title()
        };
        assert_eq!(title("Ebm7b5"), "E♭m7♭5");
        assert_eq!(title("F#sus4/Bb"), "F♯sus4/B♭");
    }
}
