//! The verify frame schedule, the same one anima's `verify` uses, so
//! Wallpapr's renders and anima's reference renders show the same moment.

use wallpapr_render::Frame;

/// Frame `i` of the schedule: time `i * 0.25`, delta 1/30, and the pointer
/// sweeping across the middle row.
pub fn anima_frame(i: u64, w: u32, h: u32) -> Frame {
    let fx = (i as f32 * 0.2).fract();
    Frame {
        width: w,
        height: h,
        time: i as f64 * 0.25,
        delta: 1.0 / 30.0,
        frame: i,
        mouse: [w as f32 * (0.25 + 0.5 * fx), h as f32 * 0.5],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule_matches_anima() {
        let f = anima_frame(7, 1280, 720);
        assert_eq!(f.time, 1.75);
        assert_eq!(f.delta, 1.0 / 30.0);
        assert!((f.mouse[0] - 1280.0 * (0.25 + 0.5 * 0.4)).abs() < 1e-3);
        assert_eq!(f.mouse[1], 360.0);
    }
}
