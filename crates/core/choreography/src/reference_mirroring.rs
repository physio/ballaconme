//! Whether the players copy the reference dancer as they are or like a mirror.

/// Whether the players copy the reference dancer as they are or like a mirror. It belongs to
/// the cast of a reference video: chosen once per video, kept with the cast, and used by every
/// round of it.
///
/// The default is [`Mirrored`](Self::Mirrored), and no keypoint can tell better:
///
/// - Students facing a projected dancer who faces them copy what they see on the same side of
///   the screen: a mirror image. Dance-game coaches are choreographed mirrored for exactly this
///   reason, and the target videos (dance-game coaches, stage performances, groups facing the
///   camera) show the dancer from the front.
/// - Whether a dancer facing the camera means to be copied like a mirror (a coach) or with the
///   same arm (some tutorials) is the choreographer's intent: the poses of the two look alike.
///   Only the teacher knows which one the class should follow, so the teacher may switch it.
/// - The facing direction can be measured from keypoints, but it only separates front views
///   from back views, and a dancer seen from the back fits neither choice (the reference would
///   have to be flipped without swapping its sides), so it would not pick between the two.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ReferenceMirroring {
    /// The players copy the reference dancer as they are: the dancer's left side matches the
    /// players' left side.
    AsIs,
    /// The players copy the reference dancer like a mirror: the dancer's left side matches the
    /// players' right side. The reference is mirrored before comparing.
    #[default]
    Mirrored,
}

impl ReferenceMirroring {
    /// Both reference mirrorings.
    pub const ALL: [Self; 2] = [Self::AsIs, Self::Mirrored];

    /// Whether the reference is mirrored before comparing.
    #[must_use]
    pub const fn is_mirrored(self) -> bool {
        matches!(self, Self::Mirrored)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirrors_by_default_as_students_facing_a_dancer_copy_like_a_mirror() {
        assert_eq!(ReferenceMirroring::default(), ReferenceMirroring::Mirrored);
        assert!(ReferenceMirroring::default().is_mirrored());
    }

    #[test]
    fn copies_as_is_only_when_asked() {
        assert!(!ReferenceMirroring::AsIs.is_mirrored());
    }

    #[test]
    fn lists_both_choices_once() {
        assert_eq!(ReferenceMirroring::ALL.len(), 2);
        assert_ne!(ReferenceMirroring::ALL[0], ReferenceMirroring::ALL[1]);
        assert!(ReferenceMirroring::ALL.contains(&ReferenceMirroring::default()));
    }
}
