//! Printer descriptions and the print-size arithmetic that depends on them.

use crate::Error;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Printer {
    pub name: &'static str,
    /// Filaments available without a manual swap.
    pub tools: usize,
    pub bed_mm: [f64; 2],
    pub nozzle_mm: f64,
}

pub const SNAPMAKER_U1: Printer =
    Printer { name: "Snapmaker U1", tools: 4, bed_mm: [270.0, 270.0], nozzle_mm: 0.4 };

/// Size of a print in pixels and millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrintSize {
    pub width_px: usize,
    pub height_px: usize,
    pub pixel_mm: f64,
}

impl PrintSize {
    pub fn width_mm(&self) -> f64 {
        self.width_px as f64 * self.pixel_mm
    }

    pub fn height_mm(&self) -> f64 {
        self.height_px as f64 * self.pixel_mm
    }
}

impl Printer {
    /// Print resolution for an image of the given aspect ratio printed
    /// `width_mm` wide, at one pixel per `pixel_mm` (normally the nozzle
    /// diameter, since a printed line cannot be narrower).
    pub fn print_size(
        &self,
        image_width: usize,
        image_height: usize,
        width_mm: f64,
        pixel_mm: f64,
    ) -> Result<PrintSize, Error> {
        if image_width == 0 || image_height == 0 || !(width_mm > 0.0 && pixel_mm > 0.0) {
            return Err(Error::InvalidPrint("image and print dimensions must be positive".into()));
        }
        let width_px = ((width_mm / pixel_mm).round() as usize).max(1);
        let height_px =
            ((width_px as f64 * image_height as f64 / image_width as f64).round() as usize).max(1);
        let size = PrintSize { width_px, height_px, pixel_mm };
        if size.width_mm() > self.bed_mm[0] || size.height_mm() > self.bed_mm[1] {
            return Err(Error::InvalidPrint(format!(
                "{:.0} x {:.0} mm does not fit the {} bed ({:.0} x {:.0} mm)",
                size.width_mm(),
                size.height_mm(),
                self.name,
                self.bed_mm[0],
                self.bed_mm[1]
            )));
        }
        Ok(size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn print_size_follows_aspect_ratio() {
        let size = SNAPMAKER_U1.print_size(6000, 4000, 180.0, 0.4).unwrap();
        assert_eq!((size.width_px, size.height_px), (450, 300));
        assert!((size.height_mm() - 120.0).abs() < 1e-9);
    }

    #[test]
    fn oversized_prints_are_rejected() {
        assert!(SNAPMAKER_U1.print_size(4000, 6000, 200.0, 0.4).is_err());
        assert!(SNAPMAKER_U1.print_size(100, 100, 0.0, 0.4).is_err());
    }
}
