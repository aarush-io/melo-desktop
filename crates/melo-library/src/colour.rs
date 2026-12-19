//! Picks the colour that best stands for a cover, for tinting the player with it.

use std::path::Path;

use image::imageops::FilterType;

/// Hue buckets, 10° each.
const BUCKETS: usize = 36;

/// The cover's most prominent vivid colour as RGB, or its average colour when it has none
/// (a black-and-white cover, say). `None` if the image can't be read.
pub fn cover_colour(path: &Path) -> Option<[u8; 3]> {
    let img = image::open(path).ok()?;
    let small = img.resize_exact(48, 48, FilterType::Triangle).to_rgb8();
    Some(prominent(small.pixels().map(|p| p.0)))
}

pub(crate) fn prominent(pixels: impl Iterator<Item = [u8; 3]>) -> [u8; 3] {
    let mut weight = [0f64; BUCKETS];
    let mut sums = [[0f64; 3]; BUCKETS];
    let mut avg = [0f64; 3];
    let mut count = 0f64;
    for [r, g, b] in pixels {
        count += 1.0;
        avg[0] += f64::from(r);
        avg[1] += f64::from(g);
        avg[2] += f64::from(b);
        let (h, s, v) = hsv(r, g, b);
        // Greys, near-black and washed-out near-white say little about a cover.
        if s < 0.25 || v < 0.2 {
            continue;
        }
        let bucket = ((h / 360.0) * BUCKETS as f64) as usize % BUCKETS;
        let w = s * v;
        weight[bucket] += w;
        sums[bucket][0] += f64::from(r) * w;
        sums[bucket][1] += f64::from(g) * w;
        sums[bucket][2] += f64::from(b) * w;
    }
    let total: f64 = weight.iter().sum();
    // A vivid colour must cover a fair part of the image to win over the average.
    if count > 0.0 && total / count > 0.04 {
        // Neighbouring buckets count together, so one hue split over two still wins.
        let best = (0..BUCKETS)
            .max_by(|&a, &b| {
                let around = |i: usize| {
                    weight[i]
                        + 0.5 * (weight[(i + 1) % BUCKETS] + weight[(i + BUCKETS - 1) % BUCKETS])
                };
                around(a).total_cmp(&around(b))
            })
            .unwrap_or(0);
        let w = weight[best];
        if w > 0.0 {
            return sums[best].map(|c| (c / w).round().clamp(0.0, 255.0) as u8);
        }
    }
    if count == 0.0 {
        return [128, 128, 128];
    }
    avg.map(|c| (c / count).round() as u8)
}

/// Hue in degrees, saturation and value from 0 to 1.
fn hsv(r: u8, g: u8, b: u8) -> (f64, f64, f64) {
    let (r, g, b) = (
        f64::from(r) / 255.0,
        f64::from(g) / 255.0,
        f64::from(b) / 255.0,
    );
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / d).rem_euclid(6.0))
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let s = if max == 0.0 { 0.0 } else { d / max };
    (h, s, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vivid_patch_beats_a_grey_background() {
        let mut pixels = vec![[40, 40, 40]; 900];
        pixels.extend(vec![[220, 30, 40]; 200]);
        let [r, g, b] = prominent(pixels.into_iter());
        assert!(r > 200 && g < 60 && b < 60, "got {r},{g},{b}");
    }

    #[test]
    fn a_grey_cover_gives_its_average() {
        let pixels = vec![[100, 100, 100], [200, 200, 200]];
        assert_eq!(prominent(pixels.into_iter()), [150, 150, 150]);
    }

    #[test]
    fn reads_an_image_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cover.png");
        let img = image::RgbImage::from_fn(64, 64, |x, _| {
            if x < 40 {
                image::Rgb([20, 90, 230])
            } else {
                image::Rgb([250, 250, 250])
            }
        });
        img.save(&path).unwrap();
        let [r, g, b] = cover_colour(&path).unwrap();
        assert!(b > 200 && r < 60, "got {r},{g},{b}");
    }
}
