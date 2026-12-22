//! The 17 COCO body landmarks.

/// One of the 17 COCO body points a keypoint can describe.
///
/// Left and right are the person's own sides, not the image's: for someone facing the camera,
/// their left shoulder appears on the right of the image. The variants are listed in COCO order,
/// which is also the order of the pose model's output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[allow(missing_docs)] // The variant names are self-explanatory.
pub enum Landmark {
    Nose,
    LeftEye,
    RightEye,
    LeftEar,
    RightEar,
    LeftShoulder,
    RightShoulder,
    LeftElbow,
    RightElbow,
    LeftWrist,
    RightWrist,
    LeftHip,
    RightHip,
    LeftKnee,
    RightKnee,
    LeftAnkle,
    RightAnkle,
}

impl Landmark {
    /// The number of landmarks.
    pub const COUNT: usize = 17;

    /// All landmarks, in COCO order.
    pub const ALL: [Self; Self::COUNT] = [
        Self::Nose,
        Self::LeftEye,
        Self::RightEye,
        Self::LeftEar,
        Self::RightEar,
        Self::LeftShoulder,
        Self::RightShoulder,
        Self::LeftElbow,
        Self::RightElbow,
        Self::LeftWrist,
        Self::RightWrist,
        Self::LeftHip,
        Self::RightHip,
        Self::LeftKnee,
        Self::RightKnee,
        Self::LeftAnkle,
        Self::RightAnkle,
    ];

    /// The landmark's index in COCO order, in `0..COUNT`.
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// The landmark at a COCO index, or `None` when the index is not below [`Landmark::COUNT`].
    #[must_use]
    pub const fn from_index(index: usize) -> Option<Self> {
        if index < Self::COUNT {
            Some(Self::ALL[index])
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_coco_order() {
        assert_eq!(Landmark::Nose.index(), 0);
        assert_eq!(Landmark::LeftShoulder.index(), 5);
        assert_eq!(Landmark::RightWrist.index(), 10);
        assert_eq!(Landmark::LeftHip.index(), 11);
        assert_eq!(Landmark::RightAnkle.index(), 16);
    }

    #[test]
    fn lists_every_landmark_once_at_its_own_index() {
        for (position, landmark) in Landmark::ALL.iter().enumerate() {
            assert_eq!(landmark.index(), position);
        }
    }

    #[test]
    fn round_trips_through_its_index() {
        for landmark in Landmark::ALL {
            assert_eq!(Landmark::from_index(landmark.index()), Some(landmark));
        }
    }

    #[test]
    fn finds_the_first_and_last_landmark() {
        assert_eq!(Landmark::from_index(0), Some(Landmark::Nose));
        assert_eq!(Landmark::from_index(16), Some(Landmark::RightAnkle));
    }

    #[test]
    fn has_no_landmark_past_the_last_index() {
        assert_eq!(Landmark::from_index(Landmark::COUNT), None);
        assert_eq!(Landmark::from_index(usize::MAX), None);
    }
}
