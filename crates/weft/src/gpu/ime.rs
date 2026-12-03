//! IME composition for the GPU window.
//!
//! `winit` hands the window an IME cursor position, then commits and preedit
//! updates. The commit belongs to the PTY as ordinary text; the preedit is
//! shown next to the cursor while the user is still choosing candidates, and it
//! must never reach the shell.
//!
//! The rules live here, free of window types, so they are tested without a
//! display: a commit is written to the PTY, a preedit is not, and an IME press
//! must not be encoded as a key as well.

use std::fmt;

/// What the window sends to the pane for one IME update.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Text the user confirmed: goes to the shell.
    Commit(String),
    /// Text still being composed: drawn, never sent.
    Preedit(String),
    /// Nothing to send or draw.
    None,
}

/// The composition state of one window.
#[derive(Debug, Default)]
pub struct Ime {
    preedit: String,
    /// Set while an IME owns the keys, so they are not sent twice.
    active: bool,
}

impl Ime {
    pub fn new() -> Self {
        Self::default()
    }

    /// A commit from the IME. An empty commit is ignored: some platforms send
    /// one when the candidate list closes without a choice.
    pub fn commit(&mut self, text: &str) -> Action {
        self.preedit.clear();
        if text.is_empty() {
            Action::None
        } else {
            Action::Commit(text.to_owned())
        }
    }

    /// A new preedit, replacing the previous one.
    pub fn preedit(&mut self, text: &str) -> Action {
        if text == self.preedit {
            return Action::None;
        }
        self.preedit.clear();
        self.preedit.push_str(text);
        if text.is_empty() {
            Action::Preedit(String::new())
        } else {
            Action::Preedit(text.to_owned())
        }
    }

    /// Whether a composition is in progress.
    pub fn composing(&self) -> bool {
        !self.preedit.is_empty()
    }

    /// The text being composed.
    #[cfg(test)]
    pub fn text(&self) -> &str {
        &self.preedit
    }

    /// Keys that belong to the IME (arrows in the candidate list, Enter,
    /// Escape) are not sent to the shell while a composition is open.
    pub fn owns_keys(&self) -> bool {
        self.composing()
    }

    /// Enables or disables the IME, keeping the surface in step.
    pub fn set_active(&mut self, active: bool) {
        self.active = active;
        if !active {
            self.preedit.clear();
        }
    }

    /// The preedit as a run drawn after the shell cursor, or `None`.
    pub fn overlay(&self) -> Option<&str> {
        (!self.preedit.is_empty()).then_some(self.preedit.as_str())
    }
}

impl fmt::Display for Ime {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.preedit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_commit_goes_to_the_shell() {
        let mut ime = Ime::new();
        ime.preedit("ni");
        assert!(ime.composing());
        assert_eq!(ime.commit("你"), Action::Commit("你".to_owned()));
        assert!(!ime.composing());
        assert_eq!(ime.overlay(), None);
    }

    #[test]
    fn a_preedit_is_drawn_but_never_sent() {
        let mut ime = Ime::new();
        assert_eq!(ime.preedit("ni"), Action::Preedit("ni".to_owned()));
        assert_eq!(ime.commit(""), Action::None);
        assert_eq!(ime.overlay(), None);
    }

    #[test]
    fn a_repeated_preedit_is_not_redrawn() {
        let mut ime = Ime::new();
        ime.preedit("ni");
        assert_eq!(ime.preedit("ni"), Action::None);
        assert_eq!(ime.text(), "ni");
    }

    #[test]
    fn keys_belong_to_the_ime_while_composing() {
        let mut ime = Ime::new();
        assert!(!ime.owns_keys());
        ime.preedit("ka");
        assert!(ime.owns_keys());
        ime.commit("か");
        assert!(!ime.owns_keys());
    }
}
