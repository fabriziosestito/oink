pub fn mark_map(
    grey: &mut [u8],
    width: u32,
    height: u32,
    here: Option<(u8, u8)>,
    marked: &[((u8, u8), usize)],
) {
    let radius = (width.min(height) as f32 / 18.0).max(10.0);
    for (spot, number) in marked {
        let ring = radius * 0.8;
        let thickness = (radius / 7.0).max(2.0);
        let centre = stamp(grey, width, height, *spot, ring, |depth| {
            if depth < -HALO {
                None
            } else if (0.0..=thickness).contains(&depth) {
                Some(0)
            } else {
                Some(255)
            }
        });
        draw_number(grey, width, height, centre, ring - thickness, *number);
    }
    if let Some(spot) = here {
        stamp(grey, width, height, spot, radius, |depth| {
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

const HALO: f32 = 3.0;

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

fn draw_number(
    grey: &mut [u8],
    width: u32,
    height: u32,
    (cx, cy): (f32, f32),
    inner: f32,
    number: usize,
) {
    let digits: Vec<usize> = number
        .to_string()
        .bytes()
        .map(|digit| usize::from(digit - b'0'))
        .collect();
    let columns = digits.len() * 4 - 1;
    let box_side = inner * 1.3;
    let scale = (box_side / columns.max(5) as f32).floor().max(1.0) as u32;
    let left = cx as i64 - i64::from(scale) * columns as i64 / 2;
    let top = cy as i64 - i64::from(scale) * 5 / 2;
    for (place, digit) in digits.iter().enumerate() {
        for (row, bits) in DIGITS[*digit].iter().enumerate() {
            for column in 0..3 {
                if bits & (0b100 >> column) == 0 {
                    continue;
                }
                let x0 = left + i64::from(scale) * (place as i64 * 4 + column);
                let y0 = top + i64::from(scale) * row as i64;
                for y in y0..y0 + i64::from(scale) {
                    for x in x0..x0 + i64::from(scale) {
                        if (0..i64::from(width)).contains(&x) && (0..i64::from(height)).contains(&y)
                        {
                            grey[(y as u32 * width + x as u32) as usize] = 0;
                        }
                    }
                }
            }
        }
    }
}

fn stamp(
    grey: &mut [u8],
    width: u32,
    height: u32,
    (x, y): (u8, u8),
    radius: f32,
    paint: impl Fn(f32) -> Option<u8>,
) -> (f32, f32) {
    let reach = radius + HALO;
    let place = |percent: u8, size: u32| {
        let wanted = f32::from(percent.min(100)) * size as f32 / 100.0;
        wanted.clamp(
            reach.min(size as f32 / 2.0),
            (size as f32 - reach).max(size as f32 / 2.0),
        )
    };
    let (cx, cy) = (place(x, width), place(y, height));
    let span = |centre: f32, size: u32| {
        let low = (centre - reach).floor().max(0.0) as u32;
        let high = ((centre + reach).ceil() as u32).min(size);
        low..high
    };
    for row in span(cy, height) {
        for column in span(cx, width) {
            let (dx, dy) = (column as f32 + 0.5 - cx, row as f32 + 0.5 - cy);
            let depth = radius - (dx * dx + dy * dy).sqrt();
            if let Some(value) = paint(depth) {
                if let Some(pixel) = grey.get_mut((row * width + column) as usize) {
                    *pixel = value;
                }
            }
        }
    }
    (cx, cy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_marked_spot_shows_its_own_number() {
        let (width, height) = (200, 300);
        let marks = |marked: &[((u8, u8), usize)]| {
            let mut grey = vec![128u8; (width * height) as usize];
            mark_map(&mut grey, width, height, None, marked);
            grey
        };
        let one = marks(&[((30, 50), 1)]);
        let both = marks(&[((70, 50), 1), ((30, 50), 2)]);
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
        let mut grey = vec![128u8; (width * height) as usize];
        mark_map(&mut grey, width, height, Some((0, 100)), &[((100, 0), 1)]);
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
}
