use super::*;
use crate::segment::SurfaceSampler;
use lantern_photo_color::{ColorMode, SampleType};
use lantern_photo_raster::Surface;

#[derive(Default)]
struct Mock {
    mask: Option<Region>,
    fill: Option<Vec<f32>>,
}

impl AiBackend for Mock {
    fn subject_mask(&self, _: &dyn Sampler, _: Rect, _: &Interrupt) -> Result<Option<Region>, Cancelled> {
        Ok(self.mask.clone())
    }

    fn inpaint(&self, _: &InpaintInput<'_>, _: &Interrupt) -> Result<Option<Vec<f32>>, Cancelled> {
        Ok(self.fill.clone())
    }
}

#[test]
fn subject_masks_must_fit_the_sampled_area_and_match_their_dimensions() {
    let surface = Surface::new(PixelFormat::new(ColorMode::Rgb, SampleType::U8, true));
    let sampler = SurfaceSampler(&surface);
    let area = Rect::new(0, 0, 3, 3);
    let mask = Region { bbox: Rect::new(1, 1, 3, 2), mask: vec![255, 64] };
    let mock = Mock { mask: Some(mask.clone()), ..Mock::default() };
    assert_eq!(subject_mask(Some(&mock), &sampler, area, &Interrupt::NONE), Ok(Some(mask)));

    for mask in [
        Region { bbox: Rect::new(1, 1, 3, 2), mask: vec![255] },
        Region { bbox: Rect::new(2, 1, 4, 2), mask: vec![255, 64] },
    ] {
        let invalid = Mock { mask: Some(mask), ..Mock::default() };
        let offline = subject_mask(None, &sampler, area, &Interrupt::NONE);
        assert_eq!(subject_mask(Some(&invalid), &sampler, area, &Interrupt::NONE), offline);
        assert_eq!(subject_mask(Some(&Mock::default()), &sampler, area, &Interrupt::NONE), offline);
    }
}

#[test]
fn inpaint_keeps_alpha_and_pixels_outside_hole_and_falls_back_if_model_is_missing() {
    let input = InpaintInput {
        width: 2,
        height: 1,
        format: PixelFormat::new(ColorMode::Rgb, SampleType::U8, true),
        samples: &[0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8],
        hole: &[true, false],
    };
    let mock = Mock { fill: Some(vec![1.0; 8]), ..Mock::default() };
    assert_eq!(inpaint(Some(&mock), &input, 0, &Interrupt::NONE), Ok(vec![1.0, 1.0, 1.0, 0.4, 0.5, 0.6, 0.7, 0.8]));

    let offline = inpaint(None, &input, 0, &Interrupt::NONE);
    assert_eq!(inpaint(Some(&Mock::default()), &input, 0, &Interrupt::NONE), offline);
    let malformed = Mock { fill: Some(vec![1.0; 7]), ..Mock::default() };
    assert_eq!(inpaint(Some(&malformed), &input, 0, &Interrupt::NONE), offline);
    let cancelled = Interrupt::cancel_only(&|| true);
    assert_eq!(inpaint(Some(&mock), &input, 0, &cancelled), Err(Cancelled));
}
