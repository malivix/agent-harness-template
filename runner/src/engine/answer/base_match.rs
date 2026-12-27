//! The `BaseMatch` type.

use super::{Gap, LinkCount, Place, Reason};

/// What the unit found at one merge base for a finding of the head.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BaseMatch {
    /// The same finding was there.
    There,
    /// It was not there, as far as the unit could see. `judge` checks that all was read.
    NotThere,
    /// It cannot be said, for example because the only partner is doubtful.
    NotKnown(Gap),
}

impl BaseMatch {
    /// The match of a finding of a presence row, from its partners at the base. A doubtful
    /// partner counts as one: the doubt must not make an old finding new. A link that leads
    /// nowhere can hide the only partner.
    #[must_use]
    pub fn of_presence(partners: LinkCount, place: &Place) -> Self {
        if partners.certain > 0 || partners.doubtful > 0 {
            Self::There
        } else if partners.missing > 0 {
            Self::NotKnown(place.gap(Reason::UnclearLink))
        } else {
            Self::NotThere
        }
    }

    /// The match of a finding "nobody uses it". `users` are the users that the item had at the
    /// base, or `None` when the item did not exist there.
    #[must_use]
    pub fn of_absence(users: Option<LinkCount>, place: &Place) -> Self {
        match users {
            None => Self::NotThere,
            // It had a user then and has none now.
            Some(links) if links.certain > 0 => Self::NotThere,
            Some(links) if links.is_clear() => Self::There,
            Some(_) => Self::NotKnown(place.gap(Reason::UnclearLink)),
        }
    }
}

/// Whether the finding was there, when the base is known in full.
impl From<bool> for BaseMatch {
    fn from(is_there: bool) -> Self {
        if is_there {
            Self::There
        } else {
            Self::NotThere
        }
    }
}
