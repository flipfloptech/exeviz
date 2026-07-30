//! Sub-pixel splatting and the distance-estimated polyline renderer
//! (design §7.2.6).
//!
//! Four prototypes wrote their own splat and one wrote the streak; both are
//! here for the same reason, which is that neither is art:
//!
//! * **[`Coverage::splat`] — bilinear coverage of one point.** Stipple has to be crisp
//!   at the pixel level. A tiny stroked circle is a grey smudge and a 1×1
//!   write aliases into rows; distributing a dot's coverage over the four
//!   pixels it touches is the only form that survives being the finest mark on
//!   an engraved plate.
//! * **[`Coverage::streak`] — a polyline as a distance field.** Drawing a
//!   motion-blur trail as a chain of overlapping capsules *beads* it: two
//!   capsules meeting at a joint both cover the joint, so an additive buffer
//!   gets double ink there and the stroke turns into a string of pearls. This
//!   takes the **minimum** distance over all segments instead, so a streak is
//!   one tube however many samples it spans.
//!
//! [`Coverage`] is the additive f32 buffer both of them can write into, with
//! the box downsample a supersampled plate finishes with. It is single-channel
//! on purpose: an ink density is a scalar, and colour is applied once, at the
//! end, by whatever tone chain the plate uses (`tone::absorb` for
//! Beer–Lambert, `field::light` for linear-light shading).

use tiny_skia::Pixmap;

/// A single-channel additive coverage buffer.
///
/// "Additive" is the point: overlapping marks accumulate density, and the
/// density is tone-mapped once at the end rather than composited mark by mark.
/// That is what makes a flock of 20,000 birds resolve at the fringe and
/// saturate at the core instead of turning into a uniform smear.
#[derive(Debug, Clone, PartialEq)]
pub struct Coverage {
    width: usize,
    height: usize,
    values: Vec<f32>,
}

impl Coverage {
    /// A zeroed buffer.
    #[must_use]
    pub fn new(width: usize, height: usize) -> Self {
        Coverage {
            width,
            height,
            values: vec![0.0; width * height],
        }
    }

    /// Buffer width in samples.
    #[must_use]
    pub fn width(&self) -> usize {
        self.width
    }

    /// Buffer height in samples.
    #[must_use]
    pub fn height(&self) -> usize {
        self.height
    }

    /// The samples, row-major.
    #[must_use]
    pub fn values(&self) -> &[f32] {
        &self.values
    }

    /// Zero every sample, keeping the allocation — what a plate that
    /// accumulates one depth slab at a time wants.
    pub fn clear(&mut self) {
        for value in &mut self.values {
            *value = 0.0;
        }
    }

    /// Add `amount` at `(x, y)` with bilinear (sub-pixel) coverage.
    ///
    /// Sample centres are at `(i + 0.5)`, so a splat at a sample's own centre
    /// lands entirely in that sample. Out-of-bounds weight is dropped rather
    /// than clamped to the edge: clamping would pile a whole off-canvas flock
    /// onto the border pixels.
    pub fn splat(&mut self, x: f64, y: f64, amount: f32) {
        if !x.is_finite() || !y.is_finite() || !amount.is_finite() {
            return;
        }
        for (px, py, weight) in bilinear_taps(x, y) {
            if px < 0 || py < 0 {
                continue;
            }
            let (px, py) = (px as usize, py as usize);
            if px >= self.width || py >= self.height {
                continue;
            }
            #[allow(clippy::cast_possible_truncation)]
            {
                self.values[py * self.width + px] += amount * (weight as f32);
            }
        }
    }

    /// Accumulate one polyline as a distance field.
    ///
    /// `points` runs tail → head; `radii` and `intensity` give the half-width
    /// and the added density at each sample, interpolated along each segment.
    /// A pixel takes its value from the **nearest** segment in
    /// *radius-relative* units — `d / r`, not `d` — so a fat head does not
    /// lose to a thin tail that happens to be nearer, and the falloff is
    /// `(1 − u²)²`, which is C¹ at the edge and therefore leaves no rim.
    ///
    /// One pass over the polyline's bounding box, so the cost is the ink's
    /// area rather than the canvas's.
    pub fn streak(&mut self, points: &[(f64, f64)], radii: &[f64], intensity: &[f32]) {
        if points.len() < 2 || radii.len() < points.len() || intensity.len() < points.len() {
            return;
        }
        let (mut lo_x, mut hi_x) = (f64::MAX, f64::MIN);
        let (mut lo_y, mut hi_y) = (f64::MAX, f64::MIN);
        let mut max_radius: f64 = 0.0;
        for (index, point) in points.iter().enumerate() {
            if !point.0.is_finite() || !point.1.is_finite() || !radii[index].is_finite() {
                return;
            }
            lo_x = lo_x.min(point.0);
            hi_x = hi_x.max(point.0);
            lo_y = lo_y.min(point.1);
            hi_y = hi_y.max(point.1);
            max_radius = max_radius.max(radii[index]);
        }
        let pad = max_radius + 1.0;
        if hi_x + pad < 0.0 || hi_y + pad < 0.0 {
            return;
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let x_start = (lo_x - pad).max(0.0) as usize;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let y_start = (lo_y - pad).max(0.0) as usize;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let x_end = ((hi_x + pad).max(0.0) as usize).min(self.width.saturating_sub(1));
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let y_end = ((hi_y + pad).max(0.0) as usize).min(self.height.saturating_sub(1));
        if x_start > x_end || y_start > y_end || self.width == 0 || self.height == 0 {
            return;
        }

        for py in y_start..=y_end {
            #[allow(clippy::cast_precision_loss)]
            let fy = py as f64 + 0.5;
            let row = py * self.width;
            for px in x_start..=x_end {
                #[allow(clippy::cast_precision_loss)]
                let fx = px as f64 + 0.5;
                let mut best = f64::MAX;
                let mut best_intensity = 0.0_f32;
                for segment in 0..points.len() - 1 {
                    let (ax, ay) = points[segment];
                    let (bx, by) = points[segment + 1];
                    let (dx, dy) = (bx - ax, by - ay);
                    let length2 = dx * dx + dy * dy;
                    let t = if length2 > 1e-12 {
                        (((fx - ax) * dx + (fy - ay) * dy) / length2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let (cx, cy) = (ax + dx * t, ay + dy * t);
                    let distance = ((fx - cx) * (fx - cx) + (fy - cy) * (fy - cy)).sqrt();
                    let radius = radii[segment] + (radii[segment + 1] - radii[segment]) * t;
                    let score = distance / radius.max(1e-6);
                    if score < best {
                        best = score;
                        let (i0, i1) = (
                            f64::from(intensity[segment]),
                            f64::from(intensity[segment + 1]),
                        );
                        #[allow(clippy::cast_possible_truncation)]
                        {
                            best_intensity = (i0 + (i1 - i0) * t) as f32;
                        }
                    }
                }
                if best >= 1.0 {
                    continue;
                }
                let falloff = (1.0 - best * best) * (1.0 - best * best);
                #[allow(clippy::cast_possible_truncation)]
                {
                    self.values[row + px] += (falloff as f32) * best_intensity;
                }
            }
        }
    }

    /// Box-downsample by `factor` into a `width/factor × height/factor`
    /// buffer, averaging.
    ///
    /// The supersample resolve. Averaging rather than summing keeps the
    /// density in the same units at every supersample factor, so a plate's
    /// absorption constant does not have to be re-tuned when its sampling
    /// changes.
    #[must_use]
    pub fn downsample(&self, factor: usize) -> Coverage {
        if factor <= 1 {
            return self.clone();
        }
        let width = self.width / factor;
        let height = self.height / factor;
        let mut out = Coverage::new(width, height);
        #[allow(clippy::cast_precision_loss)]
        let inverse = 1.0_f32 / (factor * factor) as f32;
        for y in 0..height {
            for x in 0..width {
                let mut sum = 0.0_f32;
                for sub_y in 0..factor {
                    let row = (y * factor + sub_y) * self.width + x * factor;
                    for sub_x in 0..factor {
                        sum += self.values[row + sub_x];
                    }
                }
                out.values[y * width + x] = sum * inverse;
            }
        }
        out
    }

    /// The largest sample, for a caller that needs to normalise.
    #[must_use]
    pub fn peak(&self) -> f32 {
        self.values.iter().copied().fold(0.0_f32, f32::max)
    }
}

/// The four `(x, y, weight)` taps of a bilinear splat at `(x, y)`.
///
/// Exposed because a plate that writes colour rather than density needs the
/// same weights ([`splat_pixmap`] is one such caller, and a plate with its own
/// buffer layout is another). The weights sum to exactly 1.
#[must_use]
pub fn bilinear_taps(x: f64, y: f64) -> [(i64, i64, f64); 4] {
    let fx = x - 0.5;
    let fy = y - 0.5;
    let ix = fx.floor();
    let iy = fy.floor();
    let tx = fx - ix;
    let ty = fy - iy;
    #[allow(clippy::cast_possible_truncation)]
    let (base_x, base_y) = (ix as i64, iy as i64);
    [
        (base_x, base_y, (1.0 - tx) * (1.0 - ty)),
        (base_x + 1, base_y, tx * (1.0 - ty)),
        (base_x, base_y + 1, (1.0 - tx) * ty),
        (base_x + 1, base_y + 1, tx * ty),
    ]
}

/// Blend one opaque ink dot into a pixmap with bilinear coverage.
///
/// The colour form of [`Coverage::splat`], for a plate that draws directly
/// onto the surface rather than into a density buffer. Source-over on
/// un-premultiplied values, rounded half-up, alpha left at 255 — an engraved
/// dot is ink on paper, and paper is opaque.
pub fn splat_pixmap(pixmap: &mut Pixmap, x: f64, y: f64, rgb: [u8; 3], alpha: f64) {
    if !x.is_finite() || !y.is_finite() || !alpha.is_finite() || alpha <= 0.0 {
        return;
    }
    let (width, height) = (i64::from(pixmap.width()), i64::from(pixmap.height()));
    let data = pixmap.pixels_mut();
    for (px, py, weight) in bilinear_taps(x, y) {
        if px < 0 || py < 0 || px >= width || py >= height {
            continue;
        }
        let cover = (weight * alpha).clamp(0.0, 1.0);
        if cover <= 0.0 {
            continue;
        }
        let index = (py * width + px) as usize;
        let old = data[index].demultiply();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let mix = |source: u8, destination: u8| -> u8 {
            (f64::from(destination) * (1.0 - cover) + f64::from(source) * cover + 0.5) as u8
        };
        let blended = tiny_skia::ColorU8::from_rgba(
            mix(rgb[0], old.red()),
            mix(rgb[1], old.green()),
            mix(rgb[2], old.blue()),
            255,
        );
        data[index] = blended.premultiply();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_taps_partition_unity_and_land_where_the_point_is() {
        for (x, y) in [(0.5, 0.5), (3.25, 7.75), (-0.1, 12.9), (100.0, 0.0)] {
            let taps = bilinear_taps(x, y);
            let total: f64 = taps.iter().map(|tap| tap.2).sum();
            assert!(
                (total - 1.0).abs() < 1e-12,
                "taps at ({x}, {y}) sum to {total}"
            );
            assert!(taps.iter().all(|tap| tap.2 >= -1e-15));
        }
        // A splat on a sample centre is entirely that sample's.
        let taps = bilinear_taps(4.5, 2.5);
        assert_eq!(taps[0].0, 4);
        assert_eq!(taps[0].1, 2);
        assert!((taps[0].2 - 1.0).abs() < 1e-15);
        // …and one exactly between four samples is quartered.
        for tap in bilinear_taps(4.0, 2.0) {
            assert!((tap.2 - 0.25).abs() < 1e-15);
        }
    }

    #[test]
    fn splatting_conserves_the_amount_it_deposits() {
        let mut coverage = Coverage::new(16, 16);
        coverage.splat(4.3, 9.8, 1.0);
        coverage.splat(10.0, 10.0, 2.0);
        let total: f32 = coverage.values().iter().sum();
        assert!((total - 3.0).abs() < 1e-5, "deposited {total}");
        // Committed vector: the four taps of a known sub-pixel position.
        let mut one = Coverage::new(4, 4);
        one.splat(1.25, 2.75, 1.0);
        // (1.25, 2.75) sits 0.75 of the way across sample column 0→1 and
        // 0.25 of the way down row 2→3, so the four weights are
        // 0.1875 / 0.5625 / 0.0625 / 0.1875.
        let values = one.values();
        assert!((values[2 * 4] - 0.1875).abs() < 1e-6, "{:?}", values);
        assert!((values[2 * 4 + 1] - 0.5625).abs() < 1e-6, "{:?}", values);
        assert!((values[3 * 4] - 0.0625).abs() < 1e-6, "{:?}", values);
        assert!((values[3 * 4 + 1] - 0.1875).abs() < 1e-6, "{:?}", values);
    }

    #[test]
    fn off_canvas_weight_is_dropped_not_piled_on_the_edge() {
        let mut coverage = Coverage::new(8, 8);
        coverage.splat(-5.0, 4.0, 1.0);
        coverage.splat(400.0, 4.0, 1.0);
        assert_eq!(coverage.peak().to_bits(), 0.0_f32.to_bits());
        // A splat straddling the edge deposits only its inside half.
        coverage.splat(0.0, 4.0, 1.0);
        let total: f32 = coverage.values().iter().sum();
        assert!((total - 0.5).abs() < 1e-6, "deposited {total}");
        // Non-finite input is refused rather than propagated into the buffer.
        coverage.clear();
        coverage.splat(f64::NAN, 1.0, 1.0);
        coverage.splat(1.0, f64::INFINITY, 1.0);
        coverage.splat(1.0, 1.0, f32::NAN);
        assert_eq!(coverage.peak().to_bits(), 0.0_f32.to_bits());
    }

    /// **The defect the min-distance form exists to fix.** A straight streak
    /// sampled at many points must be one tube: the density along its spine
    /// may not oscillate with the joints.
    #[test]
    fn a_streak_does_not_bead_at_its_joints() {
        let mut coverage = Coverage::new(64, 16);
        let points: Vec<(f64, f64)> = (0..=12).map(|i| (4.0 + f64::from(i) * 4.0, 8.0)).collect();
        let radii = vec![2.5; points.len()];
        let intensity = vec![1.0_f32; points.len()];
        coverage.streak(&points, &radii, &intensity);

        // Sample the spine between the first and last joint.
        let spine: Vec<f32> = (8..48)
            .map(|x| coverage.values()[8 * 64 + x])
            .collect::<Vec<_>>();
        let peak = spine.iter().copied().fold(0.0_f32, f32::max);
        let trough = spine.iter().copied().fold(f32::MAX, f32::min);
        assert!(peak > 0.9, "the spine should be saturated, peak {peak}");
        assert!(
            peak - trough < 1e-4,
            "the spine beads: peak {peak}, trough {trough}"
        );
    }

    #[test]
    fn a_streak_falls_off_smoothly_and_stops_at_its_radius() {
        let mut coverage = Coverage::new(32, 32);
        // On the sample centre line, so the spine reads exactly 1.
        coverage.streak(&[(16.5, 4.0), (16.5, 28.0)], &[3.0, 3.0], &[1.0, 1.0]);
        let row = 16 * 32;
        let centre = coverage.values()[row + 16];
        assert!((centre - 1.0).abs() < 1e-3, "centre {centre}");
        // (1 − u²)² at u = 1/3 and 2/3.
        let near = coverage.values()[row + 17];
        let far = coverage.values()[row + 18];
        assert!(near > far && far > 0.0, "{near} then {far}");
        // Beyond the radius, nothing at all — the falloff is C¹ at the edge,
        // so there is no rim to see.
        assert_eq!(coverage.values()[row + 20].to_bits(), 0.0_f32.to_bits());
        assert_eq!(coverage.values()[row + 25].to_bits(), 0.0_f32.to_bits());
    }

    #[test]
    fn a_degenerate_streak_draws_nothing_rather_than_panicking() {
        let mut coverage = Coverage::new(8, 8);
        coverage.streak(&[], &[], &[]);
        coverage.streak(&[(1.0, 1.0)], &[1.0], &[1.0]);
        coverage.streak(&[(1.0, 1.0), (2.0, 2.0)], &[1.0], &[1.0]); // short radii
        coverage.streak(&[(-99.0, -99.0), (-98.0, -98.0)], &[1.0, 1.0], &[1.0, 1.0]);
        coverage.streak(&[(f64::NAN, 1.0), (2.0, 2.0)], &[1.0, 1.0], &[1.0, 1.0]);
        assert_eq!(coverage.peak().to_bits(), 0.0_f32.to_bits());
        // A zero-length segment is a dot, not a division by zero.
        coverage.streak(&[(4.0, 4.0), (4.0, 4.0)], &[2.0, 2.0], &[1.0, 1.0]);
        assert!(coverage.peak() > 0.0);
    }

    #[test]
    fn downsampling_averages_and_preserves_mean_density() {
        let mut coverage = Coverage::new(8, 8);
        for y in 0..8 {
            for x in 0..8 {
                coverage.splat(f64::from(x) + 0.5, f64::from(y) + 0.5, 1.0);
            }
        }
        let small = coverage.downsample(2);
        assert_eq!((small.width(), small.height()), (4, 4));
        assert!(small
            .values()
            .iter()
            .all(|value| (value - 1.0).abs() < 1e-6));
        assert_eq!(coverage.downsample(1), coverage);
        assert_eq!(coverage.downsample(0), coverage);
    }

    #[test]
    fn the_pixmap_splat_blends_toward_the_ink_and_stays_opaque() {
        let mut pixmap = Pixmap::new(4, 4).unwrap();
        pixmap.fill(tiny_skia::Color::from_rgba8(0, 0, 0, 255));
        splat_pixmap(&mut pixmap, 1.5, 1.5, [200, 100, 50], 1.0);
        let pixel = pixmap.pixels()[4 + 1].demultiply();
        assert_eq!(
            (pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()),
            (200, 100, 50, 255)
        );
        // Half alpha, half way — rounded half-up.
        splat_pixmap(&mut pixmap, 2.5, 2.5, [100, 100, 100], 0.5);
        let pixel = pixmap.pixels()[2 * 4 + 2].demultiply();
        assert_eq!(pixel.red(), 50);
        // Out of range and degenerate inputs mark nothing.
        let before = pixmap.data().to_vec();
        splat_pixmap(&mut pixmap, -10.0, -10.0, [255, 255, 255], 1.0);
        splat_pixmap(&mut pixmap, 1.5, 1.5, [255, 255, 255], 0.0);
        splat_pixmap(&mut pixmap, f64::NAN, 1.5, [255, 255, 255], 1.0);
        assert_eq!(before, pixmap.data());
    }
}
