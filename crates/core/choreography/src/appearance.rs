//! The appearance sampler port: the few numbers choreography extraction reads from a frame of
//! a reference video besides the poses, to find camera cuts and recognise people after one.

use body::{Confidence, Frame, Pose};

use crate::{ClothingSample, FrameHistogram};

/// Reads, from a frame of a reference video held in memory, its frame histogram and the
/// clothing sample of each person found in it.
///
/// Only those few numbers leave the sampler: never a pixel, and the frame is not kept.
pub trait AppearanceSampler {
    /// The frame histogram of `frame`, or `None` when it cannot be read.
    fn frame_histogram(&self, frame: &Frame) -> Option<FrameHistogram>;

    /// The clothing sample of the person whose pose in `frame` is `pose`, trusting keypoints
    /// reliable under `threshold`, or `None` when neither their torso nor their legs can be
    /// sampled. `pose` is in the normalized image coordinates of `frame`.
    fn clothing_sample(
        &self,
        frame: &Frame,
        pose: &Pose,
        threshold: Confidence,
    ) -> Option<ClothingSample>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ClothingColour;
    use crate::test_support::{pose_at, threshold};

    /// A sampler that reads the colour of the frame's first pixel for everything.
    struct FirstPixel;

    impl AppearanceSampler for FirstPixel {
        fn frame_histogram(&self, frame: &Frame) -> Option<FrameHistogram> {
            let mut counts = [0; FrameHistogram::BINS];
            counts[FrameHistogram::bin_of(frame.pixel(0, 0)?)] = 1;
            FrameHistogram::from_counts(&counts).ok()
        }

        fn clothing_sample(
            &self,
            frame: &Frame,
            _pose: &Pose,
            _threshold: Confidence,
        ) -> Option<ClothingSample> {
            ClothingSample::new(Some(ClothingColour::of_pixel(frame.pixel(0, 0)?)), None)
        }
    }

    #[test]
    fn can_be_used_as_a_trait_object() {
        let sampler: &dyn AppearanceSampler = &FirstPixel;
        let frame = Frame::new(1, 1, vec![255, 0, 0]).unwrap();
        let histogram = sampler.frame_histogram(&frame).unwrap();
        assert_eq!(histogram.shares()[48], 1.0);
        let sample = sampler
            .clothing_sample(&frame, &pose_at(0.5, 0.8), threshold())
            .unwrap();
        assert_eq!(sample.torso(), Some(ClothingColour::of_pixel([255, 0, 0])));
    }
}
