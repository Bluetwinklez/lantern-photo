//! Optional local inference for subject masks and Remove Tool fills.

use lantern_photo_color::PixelFormat;
use lantern_photo_geom::Rect;
use lantern_photo_raster::{Cancelled, Interrupt};

use crate::segment::{Region, Sampler, subject};

/// An in-process inference provider. Implementations must keep all image data on-device
/// and use only locally available models. `Ok(None)` requests the offline algorithm.
pub trait AiBackend: Send + Sync {
    fn subject_mask(&self, sampler: &dyn Sampler, area: Rect, ctl: &Interrupt) -> Result<Option<Region>, Cancelled>;

    fn inpaint(&self, input: &InpaintInput<'_>, ctl: &Interrupt) -> Result<Option<Vec<f32>>, Cancelled>;
}

/// Row-major samples in the document's format and one hole bit per pixel.
pub struct InpaintInput<'a> {
    pub width: usize,
    pub height: usize,
    pub format: PixelFormat,
    pub samples: &'a [f32],
    pub hole: &'a [bool],
}

pub fn subject_mask(backend: Option<&dyn AiBackend>, sampler: &dyn Sampler, area: Rect, ctl: &Interrupt) -> Result<Option<Region>, Cancelled> {
    if let Some(backend) = backend {
        ctl.check()?;
        let result = backend.subject_mask(sampler, area, ctl)?;
        ctl.check()?;
        if let Some(region) = result.filter(|r| {
            !r.bbox.is_empty()
                && area.contains_rect(&r.bbox)
                && (r.bbox.width() as usize).checked_mul(r.bbox.height() as usize) == Some(r.mask.len())
                && r.mask.iter().any(|&coverage| coverage != 0)
        }) {
            return Ok(Some(region));
        }
    }
    subject::select_subject_with(sampler, area, ctl)
}

pub fn inpaint(backend: Option<&dyn AiBackend>, input: &InpaintInput<'_>, seed: u64, ctl: &Interrupt) -> Result<Vec<f32>, Cancelled> {
    let channels = input.format.channels();
    if channels != 0
        && input.width.checked_mul(input.height) == Some(input.hole.len())
        && input.hole.len().checked_mul(channels) == Some(input.samples.len())
        && let Some(backend) = backend
    {
        ctl.check()?;
        let result = backend.inpaint(input, ctl)?;
        ctl.check()?;
        if let Some(mut result) = result.filter(|data| data.len() == input.samples.len() && data.iter().all(|v| v.is_finite())) {
            for ((dst, src), &hole) in result.chunks_exact_mut(channels).zip(input.samples.chunks_exact(channels)).zip(input.hole) {
                if !hole {
                    dst.copy_from_slice(src);
                } else if input.format.alpha {
                    dst[channels - 1] = src[channels - 1];
                }
            }
            return Ok(result);
        }
    }
    crate::remove::remove_with(input.width, input.height, channels, input.samples, input.hole, seed, ctl)
}

#[cfg(test)]
mod tests;
