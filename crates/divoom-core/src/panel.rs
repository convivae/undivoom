//! Panel geometry.
//!
//! The MiniToo panel is **160x128**. This was confirmed on hardware: a full-bleed
//! white 160x128 frame reaches the black bezel on all four sides, and the App's
//! own album JPEGs measure 160x128. The dark border is physical, not panel.

use crate::error::{Error, Result};

/// Default panel width in pixels.
pub const PANEL_WIDTH: u32 = 160;
/// Default panel height in pixels.
pub const PANEL_HEIGHT: u32 = 128;

/// A pixel grid the device can render.
///
/// Display file headers carry the grid size divided by 16, so both dimensions
/// must be multiples of 16 and fit in a byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Panel {
    width: u32,
    height: u32,
}

impl Panel {
    /// The MiniToo panel, 160x128.
    pub const MINITOO: Panel = Panel {
        width: PANEL_WIDTH,
        height: PANEL_HEIGHT,
    };

    /// Create a panel, validating that both sides are multiples of 16 and fit a byte.
    ///
    /// # Errors
    /// Returns [`Error::OutOfRange`] if a dimension is zero, not a multiple of 16,
    /// or larger than 255*16.
    pub fn new(width: u32, height: u32) -> Result<Self> {
        for (name, value) in [("width", width), ("height", height)] {
            if value == 0 || value % 16 != 0 || value / 16 > 255 {
                return Err(Error::out_of_range(
                    name,
                    i64::from(value),
                    "multiple of 16, 16..=4080",
                ));
            }
        }
        Ok(Panel { width, height })
    }

    /// Width in pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Number of pixels.
    pub fn pixels(&self) -> usize {
        (self.width as usize) * (self.height as usize)
    }

    /// Bytes in one RGB888 frame.
    pub fn frame_bytes(&self) -> usize {
        self.pixels() * 3
    }

    /// `rowCnt` header field: height / 16.
    pub fn row_cnt(&self) -> u8 {
        (self.height / 16) as u8
    }

    /// `colCnt` header field: width / 16.
    pub fn col_cnt(&self) -> u8 {
        (self.width / 16) as u8
    }

    /// Check that a buffer holds exactly one RGB888 frame of this size.
    ///
    /// # Errors
    /// Returns [`Error::FrameSize`] on any mismatch.
    pub fn check_frame(&self, index: usize, data: &[u8]) -> Result<()> {
        let expected = self.frame_bytes();
        if data.len() != expected {
            return Err(Error::FrameSize {
                index,
                expected,
                actual: data.len(),
                width: self.width,
                height: self.height,
            });
        }
        Ok(())
    }
}

impl Default for Panel {
    fn default() -> Self {
        Panel::MINITOO
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minitoo_geometry() {
        let p = Panel::MINITOO;
        assert_eq!(p.width(), 160);
        assert_eq!(p.height(), 128);
        assert_eq!(p.row_cnt(), 8, "128 / 16");
        assert_eq!(p.col_cnt(), 10, "160 / 16");
        assert_eq!(p.frame_bytes(), 160 * 128 * 3);
    }

    #[test]
    fn rejects_non_multiples_of_16() {
        assert!(Panel::new(161, 128).is_err());
        assert!(Panel::new(160, 0).is_err());
        assert!(Panel::new(4096, 128).is_err(), "4096/16 = 256 overflows u8");
    }

    #[test]
    fn frame_size_check_reports_index() {
        let err = Panel::MINITOO.check_frame(3, &[0u8; 10]).unwrap_err();
        match err {
            Error::FrameSize { index, .. } => assert_eq!(index, 3),
            other => panic!("wrong error: {other}"),
        }
    }
}
