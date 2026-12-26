//! Survey points as surveyors' files give them: one point a line, with its number or name, its
//! coordinates, its height and often a code that says what was measured.
//!
//! The columns are parted by commas, semicolons, tabs or spaces: whichever gives the most points.
//! Where commas do not part them a number may have a decimal comma. Whether the points have a
//! name in front is seen from the whole file, not line by line. Lines that are no point (a
//! heading, a comment, a point without a height) are counted and left out.

/// A measured point.
#[derive(Debug, Clone, PartialEq)]
pub struct SurveyPoint {
    /// Its number or name; empty when the file has none.
    pub name: String,
    /// East (m).
    pub x: f64,
    /// North (m).
    pub y: f64,
    /// Height (m).
    pub z: f64,
    /// What was measured, in the surveyor's code; empty when the file has none.
    pub code: String,
}

/// Which of the two coordinates of a line comes first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// East then north, unless the numbers are plainly north then east: both within the Dutch
    /// national grid only when read that way.
    Auto,
    EastNorth,
    NorthEast,
}

/// The points of a file.
#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    pub points: Vec<SurveyPoint>,
    /// The lines that are no point.
    pub skipped: usize,
    /// The order the coordinates were read in.
    pub order: Order,
}

/// What parts the columns of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Separator {
    Semicolon,
    Tab,
    Comma,
    Space,
}

impl Separator {
    /// In the order they are tried: of two that give as many points the first is taken.
    const ALL: [Separator; 4] = [Separator::Semicolon, Separator::Tab, Separator::Comma, Separator::Space];

    fn part(self, line: &str) -> Vec<&str> {
        let parts: Vec<&str> = match self {
            Separator::Semicolon => line.split(';').collect(),
            Separator::Tab => line.split('\t').collect(),
            Separator::Comma => line.split(',').collect(),
            Separator::Space => line.split_whitespace().collect(),
        };
        parts.into_iter().map(|part| part.trim().trim_matches('"')).collect()
    }

    /// The number of a column; a decimal comma counts where commas do not part the columns.
    fn number(self, field: &str) -> Option<f64> {
        let value = if self == Separator::Comma { field.parse::<f64>() } else { field.replace(',', ".").parse::<f64>() };
        value.ok().filter(|v| v.is_finite())
    }
}

/// How the lines of a file are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Shape {
    separator: Separator,
    /// A number or name stands before the coordinates.
    named: bool,
}

/// The lines looked at to see how a file is read.
const LOOKED_AT: usize = 1000;

impl Shape {
    /// How the file is read: by the separator that gives the most points, with names or without.
    fn of(text: &str) -> Shape {
        let lines: Vec<&str> = text.lines().filter(|line| !comment(line)).take(LOOKED_AT).collect();
        let mut best = (0, Shape { separator: Separator::Space, named: false });
        for separator in Separator::ALL {
            let shape = Shape { separator, named: Self::names(&lines, separator) };
            let read = lines.iter().filter(|line| shape.fields(line).is_some()).count();
            if read > best.0 {
                best = (read, shape);
            }
        }
        best.1
    }

    /// Whether the points have a name in front. A line of four numbers or more can be read both
    /// ways: a number and three coordinates, or three coordinates and what comes after them (a
    /// colour, an intensity).
    fn names(lines: &[&str], separator: Separator) -> bool {
        let (mut fours, mut threes) = (0, 0);
        // of the lines that can be read both ways, whether each looks like coordinates first
        let (mut grid, mut decimals) = (true, true);
        for line in lines {
            let parts = separator.part(line);
            let number = |i: usize| parts.get(i).and_then(|part| separator.number(part));
            match (number(0), number(1), number(2), number(3)) {
                (_, Some(b), Some(c), Some(_)) => {
                    fours += 1;
                    let Some(a) = number(0) else { return true };
                    let pair = |p: f64, q: f64| in_grid(p, q) || in_grid(q, p);
                    // (a height is a pair with any northing: a third column that small is one)
                    grid &= pair(a, b) && !(c.abs() >= 1000.0 && pair(b, c));
                    let whole = |i: usize| !parts[i].contains(['.', ',']);
                    decimals &= !whole(0) && whole(3);
                }
                // three numbers and a word, or nothing: not a named point without its height
                (Some(_), Some(_), Some(_), None) if parts.get(3).is_none_or(|part| !part.is_empty()) => threes += 1,
                _ => {}
            }
        }
        fours > 0 && fours >= threes && !grid && !decimals
    }

    /// A line as its name, its two coordinates in file order, its height and its code.
    fn fields(self, line: &str) -> Option<(String, f64, f64, f64, String)> {
        let parts = self.separator.part(line);
        let at = usize::from(self.named);
        let number = |i: usize| parts.get(i).and_then(|part| self.separator.number(part));
        let (a, b, z) = (number(at)?, number(at + 1)?, number(at + 2)?);
        let code = parts[at + 3..].iter().filter(|part| !part.is_empty()).copied().collect::<Vec<_>>().join(" ");
        Some((if self.named { parts[0].to_string() } else { String::new() }, a, b, z, code))
    }
}

fn comment(line: &str) -> bool {
    let line = line.trim();
    line.is_empty() || line.starts_with('#') || line.starts_with("//")
}


/// Whether a pair lies within the Dutch national grid as east, north.
fn in_grid(east: f64, north: f64) -> bool {
    (-7_000.0..=300_000.0).contains(&east) && (289_000.0..=629_000.0).contains(&north)
}

/// The points of a file's text.
pub fn parse(text: &str, order: Order) -> Parsed {
    let text = text.trim_start_matches('\u{feff}');
    let shape = Shape::of(text);
    let mut rows = Vec::new();
    let mut skipped = 0;
    for line in text.lines() {
        if comment(line) {
            continue;
        }
        match shape.fields(line) {
            Some(row) => rows.push(row),
            None => skipped += 1,
        }
    }
    let order = match order {
        Order::Auto if !rows.is_empty() && rows.iter().all(|(_, a, b, _, _)| in_grid(*b, *a) && !in_grid(*a, *b)) => Order::NorthEast,
        Order::Auto => Order::EastNorth,
        given => given,
    };
    let points = rows
        .into_iter()
        .map(|(name, a, b, z, code)| {
            let (x, y) = if order == Order::NorthEast { (b, a) } else { (a, b) };
            SurveyPoint { name, x, y, z, code }
        })
        .collect();
    Parsed { points, skipped, order }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_of_numbered_points_with_codes_is_read_with_its_heading_left_out() {
        let parsed = parse("Point,Easting,Northing,Elevation,Code\n1,1000.5,2000.25,12.3,TOPO\n2,1010,2000,12.9,EDGE OF ROAD\n\n# a remark\n3,1020,2000,,TOPO\n", Order::Auto);
        assert_eq!((parsed.points.len(), parsed.skipped, parsed.order), (2, 2, Order::EastNorth));
        assert_eq!(parsed.points[0], SurveyPoint { name: "1".into(), x: 1000.5, y: 2000.25, z: 12.3, code: "TOPO".into() });
        assert_eq!(parsed.points[1].code, "EDGE OF ROAD");
    }

    #[test]
    fn three_numbers_a_line_are_a_point_without_a_name() {
        let parsed = parse("155000.00 463000.00 1.25\n155001.00 463000.50 1.31\n", Order::Auto);
        assert_eq!(parsed.points, vec![
            SurveyPoint { name: String::new(), x: 155_000.0, y: 463_000.0, z: 1.25, code: String::new() },
            SurveyPoint { name: String::new(), x: 155_001.0, y: 463_000.5, z: 1.31, code: String::new() },
        ]);
        // three numbers and a code, and a number in front of three numbers
        let coded = parse("10,20,1.5,KERB\n", Order::Auto);
        assert_eq!((coded.points[0].name.as_str(), coded.points[0].x, coded.points[0].code.as_str()), ("", 10.0, "KERB"));
        let numbered = parse("7,10,20,1.5\n", Order::Auto);
        assert_eq!((numbered.points[0].name.as_str(), numbered.points[0].x, numbered.points[0].z), ("7", 10.0, 1.5));
    }

    #[test]
    fn semicolons_and_tabs_allow_a_decimal_comma() {
        let parsed = parse("P1;155000,25;463000,75;-0,42;MV\nP2;155010,00;463000,00;0,10;MV\n", Order::Auto);
        assert_eq!(parsed.points[0], SurveyPoint { name: "P1".into(), x: 155_000.25, y: 463_000.75, z: -0.42, code: "MV".into() });
        let tabs = parse("P1\t1,5\t2,5\t3,5\n", Order::Auto);
        assert_eq!((tabs.points[0].x, tabs.points[0].y, tabs.points[0].z), (1.5, 2.5, 3.5));
    }

    #[test]
    fn spaces_part_numbers_with_a_decimal_comma() {
        let parsed = parse("P1 155000,25 463000,75 1,5\nP2 155010,00 463000,00 0,10 MV\n", Order::Auto);
        assert_eq!(parsed.skipped, 0);
        assert_eq!(parsed.points[0], SurveyPoint { name: "P1".into(), x: 155_000.25, y: 463_000.75, z: 1.5, code: String::new() });
        // a comma in one code does not make the commas part the columns
        let code = parse("P1 155000.25 463000.75 1.5 kant,verharding\nP2 155010.00 463000.00 0.10 MV\n", Order::Auto);
        assert_eq!((code.points.len(), code.points[0].code.as_str()), (2, "kant,verharding"));
        // commas with a space behind them do part the columns
        let spaced = parse("1, 1000, 2000, 12\n2, 1010, 2000, 13\n", Order::Auto);
        assert_eq!((spaced.points[1].name.as_str(), spaced.points[1].x, spaced.points[1].z), ("2", 1010.0, 13.0));
    }

    #[test]
    fn a_colour_or_an_intensity_behind_the_height_is_not_taken_for_a_coordinate() {
        // in the national grid the first two columns are the place
        let grid = parse("155000 463000 1.25 128\n155001 463000 1.31 130\n", Order::Auto);
        assert_eq!((grid.points[0].x, grid.points[0].y, grid.points[0].z, grid.points[0].code.as_str()), (155_000.0, 463_000.0, 1.25, "128"));
        // and a number in front of such a place is its name, also a large one
        let numbered = parse("300001 155000 463000 1.25\n300002 155001 463000 1.31\n", Order::Auto);
        assert_eq!((numbered.points[0].name.as_str(), numbered.points[0].x, numbered.points[0].z), ("300001", 155_000.0, 1.25));
        // elsewhere the decimals of the first column say so, and none in the fourth
        let local = parse("1000.25 2000.50 12.30 128 130 125\n1000.75 2000.50 12.31 120 131 126\n", Order::Auto);
        assert_eq!((local.points[1].x, local.points[1].y, local.points[1].z), (1000.75, 2000.5, 12.31));
        // codes of a word in most lines and of a number in one: that number is a code too
        let codes = parse("10,20,1.5,KERB\n11,20,1.6,KERB\n12,20,1.7,101\n", Order::Auto);
        assert_eq!((codes.points[2].x, codes.points[2].z, codes.points[2].code.as_str()), (12.0, 1.7, "101"));
    }

    #[test]
    fn a_named_point_without_its_height_is_left_out_and_not_read_as_another_place() {
        let parsed = parse("1 1000 2000 1.5\n2 1010 2000\n3 1010 2010 1.6\n", Order::Auto);
        assert_eq!((parsed.points.len(), parsed.skipped, parsed.points[1].name.as_str()), (2, 1, "3"));
        // three numbers and a code of more than one word, without a name
        let words = parse("10 20 1.5 kant weg\n", Order::Auto);
        assert_eq!((words.points[0].x, words.points[0].code.as_str()), (10.0, "kant weg"));
    }

    #[test]
    fn the_mark_a_spreadsheet_puts_before_a_text_is_no_part_of_the_first_name() {
        let parsed = parse("\u{feff}1;1000,5;2000;1,5\r\n2;1010;2000;1,6\r\n", Order::Auto);
        assert_eq!((parsed.points.len(), parsed.points[0].name.as_str(), parsed.points[0].x), (2, "1", 1000.5));
    }

    #[test]
    fn north_before_east_is_seen_in_the_dutch_grid_and_can_be_said() {
        // northing first: only that way do both lie within the grid
        let parsed = parse("1,463000,155000,1.0,TOPO\n2,463010,155005,1.1,TOPO\n", Order::Auto);
        assert_eq!((parsed.order, parsed.points[0].x, parsed.points[0].y), (Order::NorthEast, 155_000.0, 463_000.0));
        // local coordinates say nothing: east first, unless told
        let local = parse("1,2000,1000,1.0\n", Order::Auto);
        assert_eq!((local.order, local.points[0].x), (Order::EastNorth, 2000.0));
        let told = parse("1,2000,1000,1.0\n", Order::NorthEast);
        assert_eq!((told.points[0].x, told.points[0].y), (1000.0, 2000.0));
    }

    #[test]
    fn a_file_without_points_gives_none() {
        assert_eq!(parse("", Order::Auto).points.len(), 0);
        let words = parse("these are\nno points at all\n", Order::Auto);
        assert_eq!((words.points.len(), words.skipped), (0, 2));
    }
}
