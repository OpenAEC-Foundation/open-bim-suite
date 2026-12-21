//! A picture of a cloud seen from above: every pixel shows the highest point that falls in it,
//! in its colour, and pixels no point falls in stay clear. It comes with a world file, so that a
//! map program or a CAD program puts it where the cloud lies.
//!
//! The pixels are square, in the units of the cloud's file (metres), and the picture is not
//! turned: the top of the picture is north in the file's coordinates, the largest y.

/// The most pixels along a side of the picture.
pub const MAX_SIDE: u32 = 16_384;

/// The aimed-at size of the longest side when no pixel size is asked for.
const AUTO_SIDE: f64 = 4_096.0;

/// The smallest pixel size chosen without being asked (metres).
const AUTO_LEAST: f64 = 0.01;

#[derive(Debug, Clone)]
pub struct Grid {
    /// The upper-left corner of the picture: the low x of the area, and the low y of the area plus the
    /// height of the picture (the area is cut into pixels from its low corner).
    pub left: f64,
    pub top: f64,
    pub pixel: f64,
    pub width: u32,
    pub height: u32,
    /// The low y of the area.
    low: f64,
    height_of: Vec<f64>,
    colours: Vec<[u8; 4]>,
}

/// The pixel size that puts the longer side of `min`..`max` at about 4096 pixels, not finer than
/// a centimetre.
pub fn auto_pixel(min: [f64; 2], max: [f64; 2]) -> f64 {
    let side = (max[0] - min[0]).max(max[1] - min[1]);
    if side.is_finite() { (side / AUTO_SIDE).max(AUTO_LEAST) } else { AUTO_LEAST }
}

impl Grid {
    /// A picture of the area `min`..`max` (file coordinates) in pixels of `pixel` metres; every
    /// point of the area, its edges included, has a pixel.
    pub fn new(min: [f64; 2], max: [f64; 2], pixel: f64) -> Result<Self, String> {
        if !(pixel.is_finite() && pixel > 0.0) {
            return Err("the pixel size must be more than zero".to_string());
        }
        if !min.iter().chain(&max).all(|v| v.is_finite()) || max[0] < min[0] || max[1] < min[1] {
            return Err("there is no area to make a picture of".to_string());
        }
        let side = |k: usize| ((max[k] - min[k]) / pixel).floor() + 1.0;
        if side(0) > f64::from(MAX_SIDE) || side(1) > f64::from(MAX_SIDE) {
            return Err(format!("the picture would be more than {MAX_SIDE} pixels along a side: take larger pixels"));
        }
        let (width, height) = (side(0) as u32, side(1) as u32);
        Ok(Self {
            left: min[0],
            top: min[1] + f64::from(height) * pixel,
            pixel,
            width,
            height,
            low: min[1],
            height_of: vec![f64::NEG_INFINITY; width as usize * height as usize],
            colours: vec![[0; 4]; width as usize * height as usize],
        })
    }

    /// Lets the point at `x`, `y`, `z` show in `colour` when it is the highest in its pixel.
    pub fn add(&mut self, x: f64, y: f64, z: f64, colour: [u8; 3]) {
        if !(x.is_finite() && y.is_finite() && z.is_finite()) {
            return;
        }
        let (column, from_low) = (((x - self.left) / self.pixel).floor(), ((y - self.low) / self.pixel).floor());
        if column < 0.0 || from_low < 0.0 || column >= f64::from(self.width) || from_low >= f64::from(self.height) {
            return;
        }
        let at = (self.height as usize - 1 - from_low as usize) * self.width as usize + column as usize;
        if z > self.height_of[at] {
            self.height_of[at] = z;
            self.colours[at] = [colour[0], colour[1], colour[2], 255];
        }
    }

    /// How many pixels show a point.
    pub fn filled(&self) -> usize {
        self.height_of.iter().filter(|z| **z > f64::NEG_INFINITY).count()
    }

    /// The six lines of the world file: the size of a pixel along x, two zeros for the turn, minus
    /// its size along y, and the place of the middle of the upper-left pixel.
    pub fn world_file(&self) -> String {
        let half = self.pixel / 2.0;
        format!("{}
0
0
{}
{}
{}
", self.pixel, -self.pixel, self.left + half, self.top - half)
    }

    /// The picture as a PNG with a clear background.
    pub fn png(&self) -> Result<Vec<u8>, String> {
        let bytes: Vec<u8> = self.colours.iter().flatten().copied().collect();
        let picture = image::RgbaImage::from_raw(self.width, self.height, bytes).ok_or("the picture does not fit its size")?;
        let mut out = std::io::Cursor::new(Vec::new());
        picture.write_to(&mut out, image::ImageFormat::Png).map_err(|e| e.to_string())?;
        Ok(out.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_has_a_pixel_for_every_point_of_the_area_the_edges_included() {
        let grid = Grid::new([0.0, 0.0], [9.5, 4.5], 0.5).unwrap();
        assert_eq!((grid.width, grid.height), (20, 10));
        assert_eq!((grid.left, grid.top), (0.0, 5.0));
    }

    #[test]
    fn a_pixel_size_that_is_not_positive_or_makes_too_large_a_picture_is_refused() {
        assert!(Grid::new([0.0; 2], [1.0; 2], 0.0).is_err());
        assert!(Grid::new([0.0; 2], [1.0; 2], f64::NAN).is_err());
        assert!(Grid::new([0.0; 2], [1.0e6, 1.0], 0.5).is_err());
        assert!(Grid::new([5.0, 5.0], [1.0, 9.0], 0.5).is_err());
    }

    #[test]
    fn the_highest_point_of_a_pixel_shows_and_points_outside_are_let_go() {
        let mut grid = Grid::new([0.0, 0.0], [1.0, 1.0], 0.5).unwrap();
        grid.add(0.1, 0.1, 1.0, [10, 20, 30]);
        grid.add(0.2, 0.2, 3.0, [200, 100, 50]);
        grid.add(0.3, 0.3, 2.0, [1, 1, 1]);
        grid.add(5.0, 5.0, 9.0, [9, 9, 9]);
        grid.add(f64::NAN, 0.0, 0.0, [9, 9, 9]);
        assert_eq!(grid.filled(), 1);
        let picture = image::load_from_memory(&grid.png().unwrap()).unwrap().to_rgba8();
        assert_eq!((picture.width(), picture.height()), (3, 3));
        // the lowest row of the area is the lowest row of the picture
        assert_eq!(picture.get_pixel(0, 2).0, [200, 100, 50, 255]);
        // what no point fell in is clear
        assert_eq!(picture.get_pixel(1, 1).0[3], 0);
        assert_eq!(picture.get_pixel(0, 0).0[3], 0);
    }

    #[test]
    fn the_world_file_places_the_middle_of_the_upper_left_pixel() {
        let grid = Grid::new([100.0, 200.0], [110.0, 204.0], 0.5).unwrap();
        let lines: Vec<f64> = grid.world_file().lines().map(|l| l.parse().unwrap()).collect();
        assert_eq!(lines, vec![0.5, 0.0, 0.0, -0.5, 100.25, 204.25]);
    }

    #[test]
    fn without_a_pixel_size_the_longer_side_is_about_four_thousand_pixels_and_never_finer_than_a_centimetre() {
        assert_eq!(auto_pixel([0.0, 0.0], [409.6, 10.0]), 0.1);
        assert_eq!(auto_pixel([0.0, 0.0], [4.0, 4.0]), 0.01);
        assert_eq!(auto_pixel([0.0, 0.0], [0.0, 0.0]), 0.01);
    }
}
