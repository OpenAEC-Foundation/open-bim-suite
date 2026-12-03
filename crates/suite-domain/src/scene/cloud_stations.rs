//! The scanner stations of a cloud as the 3D view shows them: a cross on the floor and a mast
//! over it at the place the scanner stood, with its name above, and the camera standing there.
//!
//! The stations are in the coordinates of the cloud's file; the view draws the cloud with the
//! origin the loader took off it (`origin`), so a station is drawn at its position minus that.

use crate::views3d::Colored;

/// The colour the marks of a station are drawn in (the teal of the Pointcloud product).
pub const MARK: [u8; 4] = [0, 150, 160, 255];
/// The colour of the station that is picked.
pub const PICKED_MARK: [u8; 4] = [217, 119, 6, 255];

/// How many times its size the mast of a mark is high.
const MAST: f32 = 5.0;

/// Where a scanner stood.
#[derive(Debug, Clone, PartialEq)]
pub struct Station {
    pub name: String,
    /// In the coordinates of the cloud's file (metres).
    pub position: [f64; 3],
}

/// Where the view draws `station`: its position less the origin of the cloud.
pub fn in_scene(station: &Station, origin: [f64; 3]) -> [f32; 3] {
    std::array::from_fn(|k| (station.position[k] - origin[k]) as f32)
}

/// The lines of the marks of `stations`: per station two crossed arms of `size` on the floor
/// under the scanner and a mast of five times `size` up to it. `picked` is drawn in its own
/// colour.
pub fn marks(stations: &[Station], origin: [f64; 3], size: f32, picked: Option<usize>) -> Vec<Colored> {
    let mut lines = Vec::new();
    for (i, station) in stations.iter().enumerate() {
        let color = if picked == Some(i) { PICKED_MARK } else { MARK };
        let [x, y, z] = in_scene(station, origin);
        lines.push(([[x - size, y, z], [x + size, y, z]], color));
        lines.push(([[x, y - size, z], [x, y + size, z]], color));
        lines.push(([[x, y, z], [x, y, z + size * MAST]], color));
    }
    lines
}

/// What to write beside each mark: the name of the station at the top of its mast.
pub fn labels(stations: &[Station], origin: [f64; 3], size: f32) -> Vec<(String, [f32; 3])> {
    stations
        .iter()
        .map(|station| {
            let [x, y, z] = in_scene(station, origin);
            (station.name.clone(), [x, y, z + size * MAST])
        })
        .collect()
}

/// The size of a mark in a cloud of which the biggest side is `extent` metres: a hundredth of
/// it, not less than 0.1 m and not more than 5 m.
pub fn mark_size(extent: f64) -> f32 {
    (extent as f32 * 0.01).clamp(0.1, 5.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stations() -> Vec<Station> {
        vec![Station { name: "Scan 1".into(), position: [1001.0, 2002.0, 53.0] }, Station { name: "Scan 2".into(), position: [1011.0, 2002.0, 53.0] }]
    }

    #[test]
    fn a_station_is_drawn_at_its_position_less_the_origin_of_the_cloud() {
        assert_eq!(in_scene(&stations()[0], [1000.0, 2000.0, 50.0]), [1.0, 2.0, 3.0]);
    }

    #[test]
    fn each_station_has_two_arms_and_a_mast_and_the_picked_one_has_its_own_colour() {
        let lines = marks(&stations(), [1000.0, 2000.0, 50.0], 0.5, Some(1));
        assert_eq!(lines.len(), 6);
        let (first, second) = lines.split_at(3);
        assert!(first.iter().all(|(_, c)| *c == MARK));
        assert!(second.iter().all(|(_, c)| *c == PICKED_MARK));
        // the arms lie 0.5 m either side of the foot, the mast stands on it and is 2.5 m high
        let foot = [1.0, 2.0, 3.0];
        let (arm_x, arm_y, mast) = (first[0].0, first[1].0, first[2].0);
        assert_eq!(arm_x, [[0.5, 2.0, 3.0], [1.5, 2.0, 3.0]]);
        assert_eq!(arm_y, [[1.0, 1.5, 3.0], [1.0, 2.5, 3.0]]);
        assert_eq!(mast, [foot, [1.0, 2.0, 5.5]]);
    }

    #[test]
    fn the_name_stands_at_the_top_of_the_mast() {
        let found = labels(&stations(), [1000.0, 2000.0, 50.0], 0.5);
        assert_eq!(found, vec![("Scan 1".to_string(), [1.0, 2.0, 5.5]), ("Scan 2".to_string(), [11.0, 2.0, 5.5])]);
    }

    #[test]
    fn the_size_follows_the_cloud_between_a_decimetre_and_five_metres() {
        assert_eq!(mark_size(2.0), 0.1);
        assert!((mark_size(100.0) - 1.0).abs() < 1e-6);
        assert_eq!(mark_size(100_000.0), 5.0);
    }
}
