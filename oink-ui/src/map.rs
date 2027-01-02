//! The map page: the active map with the reader's place and the marked
//! spots, and the marks drawn into the map picture. The model and the
//! drawing are pure, so every player shows the same numbers and markers.

use std::collections::BTreeMap;

use oink_core::{MapMarks, PageMap, PageSpot};

use crate::config::MapConfig;

/// The active map as the map page shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapView {
    pub label: String,
    /// The map picture, relative to the bundle directory.
    pub image: Option<String>,
    /// Where the character stands, from the `# at: <spot>` tag.
    pub here: Option<MapSpot>,
    /// The spots `mark_spot` marked, in id order.
    pub marked: Vec<MapSpot>,
}

/// One spot of the map page. `at` is `None` for an id the map does not
/// name: the page shows the raw id and draws no marker for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapSpot {
    pub label: String,
    /// The place on the picture, in percent of its width and height.
    pub at: Option<(u8, u8)>,
}

impl MapView {
    /// The map `id` from the `ui` maps, with the story's marks. An id the
    /// maps do not name shows as itself, without a picture or spots.
    pub fn new(maps: &BTreeMap<String, MapConfig>, id: &str, marks: &MapMarks) -> Self {
        let config = maps.get(id);
        let spot = |spot: &String| match config.and_then(|map| map.spots.get(spot)) {
            Some(found) => MapSpot {
                label: found.label.clone(),
                at: Some((found.x, found.y)),
            },
            None => MapSpot {
                label: spot.clone(),
                at: None,
            },
        };
        Self {
            label: config.map_or_else(|| id.to_owned(), |map| map.label.clone()),
            image: config.and_then(|map| map.image.clone()),
            here: marks.at.as_ref().map(spot),
            marked: marks.marked.iter().map(spot).collect(),
        }
    }

    /// The lines under the map: where the character stands, then each
    /// marked spot with the number its marker shows on the picture.
    pub fn legend(&self) -> Vec<LegendLine> {
        let here = self.here.iter().map(|spot| LegendLine {
            mark: LegendMark::Here,
            text: format!("You are here: {}", spot.label),
        });
        let marked = self.numbered().map(|(number, spot)| LegendLine {
            mark: number.map_or(LegendMark::Unnamed, LegendMark::Number),
            text: spot.label.clone(),
        });
        here.chain(marked).collect()
    }

    fn numbered(&self) -> impl Iterator<Item = (Option<usize>, &MapSpot)> {
        let mut count = 0;
        self.marked.iter().map(move |spot| {
            let number = spot.at.map(|_| {
                count += 1;
                count
            });
            (number, spot)
        })
    }
}

/// The map `id` for the page of an extension, with the same places and marks
/// as [`MapView`].
pub fn page_map(maps: &BTreeMap<String, MapConfig>, id: &str, marks: &MapMarks) -> PageMap {
    let config = maps.get(id);
    let spot = |spot: &String| {
        let found = config.and_then(|map| map.spots.get(spot));
        PageSpot {
            id: spot.clone(),
            label: found.map_or(spot, |found| &found.label).clone(),
            x: found.map(|found| found.x),
            y: found.map(|found| found.y),
        }
    };
    PageMap {
        id: id.to_owned(),
        label: config.map_or(id, |map| &map.label).to_owned(),
        image: config.and_then(|map| map.image.clone()).unwrap_or_default(),
        here: marks.at.as_ref().map(spot),
        marked: marks.marked.iter().map(spot).collect(),
    }
}

/// One line of the map legend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegendLine {
    pub mark: LegendMark,
    pub text: String,
}

/// What leads a legend line, matching the marker on the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegendMark {
    /// The bullseye of the character's place.
    Here,
    /// The number in the disc of a marked spot.
    Number(usize),
    /// A marked spot the map does not name, which has no marker.
    Unnamed,
}

impl LegendMark {
    /// The text that leads the line, with `here` as the mark of the
    /// character's place, since players draw that mark in their own font.
    pub fn lead(self, here: &str) -> String {
        match self {
            Self::Here => here.to_owned(),
            Self::Number(number) => format!("{number}  "),
            Self::Unnamed => "·  ".to_owned(),
        }
    }
}

/// One marker on a map picture of a given size, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Marker {
    pub kind: MarkerKind,
    pub centre: (f32, f32),
    /// The outer radius of the black ring, without the white halo.
    pub radius: f32,
    /// The width of the black ring of a numbered disc.
    pub ring: f32,
}

/// What a marker shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkerKind {
    /// The bullseye of the character's place.
    Here,
    /// A white disc with this number in a black ring.
    Number(usize),
}

/// The white halo around every marker, in pixels.
pub const HALO: f32 = 3.0;

/// The markers of `map` on a picture of `width` by `height` pixels, in
/// drawing order: the numbered discs, then the bullseye on top. A marker
/// grows with the picture and never shrinks below `min_radius` pixels,
/// the smallest the player still shows legibly. A marker near an edge
/// moves inside, so its halo stays whole.
pub fn markers(width: f32, height: f32, min_radius: f32, map: &MapView) -> Vec<Marker> {
    let radius = (width.min(height) / 18.0).max(min_radius);
    let place = |(x, y): (u8, u8), outer: f32| {
        let reach = outer + HALO;
        let along = |percent: u8, size: f32| {
            (f32::from(percent.min(100)) * size / 100.0)
                .clamp(reach.min(size / 2.0), (size - reach).max(size / 2.0))
        };
        (along(x, width), along(y, height))
    };
    let numbered = map.numbered().filter_map(|(number, spot)| {
        let ring = radius * 0.8;
        Some(Marker {
            kind: MarkerKind::Number(number?),
            centre: place(spot.at?, ring),
            radius: ring,
            ring: (radius / 7.0).max(2.0),
        })
    });
    let here = map.here.as_ref().and_then(|spot| spot.at).map(|at| Marker {
        kind: MarkerKind::Here,
        centre: place(at, radius),
        radius,
        ring: radius * 0.2,
    });
    numbered.chain(here).collect()
}

/// Draw the markers of `map` into a picture of `width` by `height` pixels,
/// as [`markers`] places them. `paint` sets the grey value of one pixel
/// inside the picture, so a player draws on its own pixel format.
pub fn draw_marks(
    width: u32,
    height: u32,
    min_radius: f32,
    map: &MapView,
    mut paint: impl FnMut(u32, u32, u8),
) {
    for marker in markers(width as f32, height as f32, min_radius, map) {
        let Marker {
            centre,
            radius,
            ring,
            ..
        } = marker;
        match marker.kind {
            MarkerKind::Number(number) => {
                stamp(&mut paint, width, height, centre, radius, |depth| {
                    if depth < -HALO {
                        None
                    } else if (0.0..=ring).contains(&depth) {
                        Some(0)
                    } else {
                        Some(255)
                    }
                });
                draw_number(&mut paint, width, height, centre, radius - ring, number);
            }
            MarkerKind::Here => {
                stamp(&mut paint, width, height, centre, radius, |depth| {
                    if depth < -HALO {
                        None
                    } else if depth < 0.0 {
                        Some(255)
                    } else if depth <= radius * 0.2 || depth >= radius * 0.45 {
                        Some(0)
                    } else {
                        Some(255)
                    }
                });
            }
        }
    }
}

const DIGITS: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111],
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b111, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b001, 0b001, 0b001],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
];

/// The black squares of `number` in the disc of a numbered marker around
/// `centre`, with `inner` the radius inside its ring: the digits of a 3 by 5
/// pixel font, one column apart, each font pixel a square of whole pixels.
/// Each square is its left, top, and side, in pixels.
pub fn number_squares((cx, cy): (f32, f32), inner: f32, number: usize) -> Vec<(i64, i64, u32)> {
    let digits: Vec<usize> = number
        .to_string()
        .bytes()
        .map(|digit| usize::from(digit - b'0'))
        .collect();
    let columns = digits.len() * 4 - 1;
    let side = (inner * 1.3 / columns.max(5) as f32).floor().max(1.0) as u32;
    let step = i64::from(side);
    let left = cx as i64 - step * columns as i64 / 2;
    let top = cy as i64 - step * 5 / 2;
    let mut squares = Vec::new();
    for (place, digit) in digits.iter().enumerate() {
        for (row, bits) in DIGITS[*digit].iter().enumerate() {
            for column in 0..3 {
                if bits & (0b100 >> column) != 0 {
                    let x = left + step * (place as i64 * 4 + column);
                    squares.push((x, top + step * row as i64, side));
                }
            }
        }
    }
    squares
}

fn draw_number(
    paint: &mut impl FnMut(u32, u32, u8),
    width: u32,
    height: u32,
    centre: (f32, f32),
    inner: f32,
    number: usize,
) {
    for (x0, y0, side) in number_squares(centre, inner, number) {
        for y in y0..y0 + i64::from(side) {
            for x in x0..x0 + i64::from(side) {
                if (0..i64::from(width)).contains(&x) && (0..i64::from(height)).contains(&y) {
                    paint(x as u32, y as u32, 0);
                }
            }
        }
    }
}

fn stamp(
    paint: &mut impl FnMut(u32, u32, u8),
    width: u32,
    height: u32,
    (cx, cy): (f32, f32),
    radius: f32,
    shade: impl Fn(f32) -> Option<u8>,
) {
    let reach = radius + HALO;
    let span = |centre: f32, size: u32| {
        let low = (centre - reach).floor().max(0.0) as u32;
        let high = ((centre + reach).ceil() as u32).min(size);
        low..high
    };
    for row in span(cy, height) {
        for column in span(cx, width) {
            let (dx, dy) = (column as f32 + 0.5 - cx, row as f32 + 0.5 - cy);
            let depth = radius - (dx * dx + dy * dy).sqrt();
            if let Some(value) = shade(depth) {
                paint(column, row, value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::SpotConfig;

    fn ravine() -> BTreeMap<String, MapConfig> {
        let spot = |label: &str, x: u8, y: u8| SpotConfig {
            label: label.to_owned(),
            x,
            y,
        };
        let spots = [
            ("cache".to_owned(), spot("The cache", 39, 42)),
            ("cairn".to_owned(), spot("Warning cairn", 54, 71)),
            ("shrine".to_owned(), spot("The shrine", 68, 32)),
        ];
        let map = MapConfig {
            label: "The Ravine".to_owned(),
            image: Some("art/map.png".to_owned()),
            spots: spots.into_iter().collect(),
        };
        [("ravine".to_owned(), map)].into_iter().collect()
    }

    fn marks(at: Option<&str>, marked: &[&str]) -> MapMarks {
        MapMarks {
            at: at.map(str::to_owned),
            marked: marked.iter().map(|id| (*id).to_owned()).collect(),
        }
    }

    fn spot(label: &str, at: Option<(u8, u8)>) -> MapSpot {
        MapSpot {
            label: label.to_owned(),
            at,
        }
    }

    #[test]
    fn the_view_names_the_spots_of_the_map_and_keeps_unknown_ids_raw() {
        let map = MapView::new(
            &ravine(),
            "ravine",
            &marks(Some("cairn"), &["nowhere", "shrine"]),
        );
        assert_eq!(
            map,
            MapView {
                label: "The Ravine".to_owned(),
                image: Some("art/map.png".to_owned()),
                here: Some(spot("Warning cairn", Some((54, 71)))),
                marked: vec![spot("nowhere", None), spot("The shrine", Some((68, 32)))],
            }
        );
    }

    #[test]
    fn a_map_the_ui_block_does_not_name_shows_its_id() {
        let map = MapView::new(&ravine(), "valley", &marks(Some("cairn"), &[]));
        assert_eq!(map.label, "valley");
        assert_eq!(map.image, None);
        assert_eq!(map.here, Some(spot("cairn", None)));
    }

    #[test]
    fn the_legend_numbers_only_the_spots_the_map_names_in_order() {
        let map = MapView::new(
            &ravine(),
            "ravine",
            &marks(Some("cairn"), &["cache", "nowhere", "shrine"]),
        );
        let lines: Vec<String> = map
            .legend()
            .iter()
            .map(|line| format!("{}{}", line.mark.lead("◉ "), line.text))
            .collect();
        assert_eq!(
            lines,
            vec![
                "◉ You are here: Warning cairn",
                "1  The cache",
                "·  nowhere",
                "2  The shrine"
            ]
        );
    }

    fn view(here: Option<(u8, u8)>, marked: &[(u8, u8)]) -> MapView {
        MapView {
            label: "map".to_owned(),
            image: None,
            here: here.map(|at| spot("here", Some(at))),
            marked: marked.iter().map(|at| spot("spot", Some(*at))).collect(),
        }
    }

    fn drawn(width: u32, height: u32, map: &MapView) -> Vec<u8> {
        let mut grey = vec![128u8; (width * height) as usize];
        draw_marks(width, height, 10.0, map, |x, y, value| {
            grey[(y * width + x) as usize] = value;
        });
        grey
    }

    #[test]
    fn each_marked_spot_shows_its_own_number() {
        let (width, height) = (200, 300);
        let one = drawn(width, height, &view(None, &[(30, 50)]));
        let both = drawn(width, height, &view(None, &[(70, 50), (30, 50)]));
        let around = |grey: &[u8], x: u32| -> Vec<u8> {
            (130..170)
                .flat_map(|y| (x - 20..x + 20).map(move |x| (y, x)))
                .map(|(y, x)| grey[(y * width + x) as usize])
                .collect()
        };
        assert_ne!(
            around(&one, 60),
            around(&both, 60),
            "the same spot shows the number it is given"
        );
        assert!(around(&both, 140).contains(&0), "the first spot is drawn");
    }

    #[test]
    fn a_mark_on_the_edge_stays_whole_inside_the_picture() {
        let (width, height) = (200, 300);
        let grey = drawn(width, height, &view(Some((0, 100)), &[(100, 0)]));
        let corner = |x: u32, y: u32| grey[(y * width + x) as usize];
        let radius = 200.0 / 18.0;
        let centre = (radius + HALO).ceil() as u32;
        assert_eq!(corner(0, height - centre), 255, "the halo reaches the edge");
        assert_eq!(corner(centre, height - centre), 0, "the dot is drawn whole");
        assert!(
            grey.contains(&0) && grey.contains(&128),
            "map and ink both remain"
        );
    }

    #[test]
    fn a_spot_the_map_does_not_name_draws_no_marker() {
        let map = MapView {
            here: Some(spot("nowhere", None)),
            marked: vec![spot("nowhere", None)],
            ..view(None, &[])
        };
        assert!(drawn(200, 300, &map).iter().all(|pixel| *pixel == 128));
    }
}
