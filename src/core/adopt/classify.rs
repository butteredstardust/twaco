//! The small, value-agnostic part of adopt's three-way comparison.

/// How an exported value relates to the repository and the collaborator's base.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Same,
    Stale,
    Theirs,
    Conflict,
    Added,
    WeRemoved,
    Unknown,
}

/// The owner-shaped grouping used to narrow an adopt report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Ui,
    Backend,
}

impl Change {
    /// Name one change in snake_case, for JSON and text output.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Same => "same",
            Self::Stale => "stale",
            Self::Theirs => "theirs",
            Self::Conflict => "conflict",
            Self::Added => "added",
            Self::WeRemoved => "we_removed",
            Self::Unknown => "unknown",
        }
    }
}

impl Kind {
    /// Name one kind, for JSON and text output.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ui => "ui",
            Self::Backend => "backend",
        }
    }
}

/// Classify two unequal values for which both have a base value.
pub(crate) fn three_way(theirs_is_base: bool, ours_is_base: bool) -> Change {
    match (theirs_is_base, ours_is_base) {
        (true, false) => Change::Stale,
        (false, true) => Change::Theirs,
        (false, false) => Change::Conflict,
        // The caller has already handled `theirs == ours`; this still has a useful,
        // conservative answer if it is ever called with two independently-normalised values.
        (true, true) => Change::Same,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_change_and_kind_has_its_own_word() {
        let changes = [
            Change::Same,
            Change::Stale,
            Change::Theirs,
            Change::Conflict,
            Change::Added,
            Change::WeRemoved,
            Change::Unknown,
        ];
        let words: Vec<_> = changes.iter().map(|c| c.as_str()).collect();
        assert_eq!(
            words,
            [
                "same",
                "stale",
                "theirs",
                "conflict",
                "added",
                "we_removed",
                "unknown"
            ]
        );
        assert_eq!(Kind::Ui.as_str(), "ui");
        assert_eq!(Kind::Backend.as_str(), "backend");
    }
}
