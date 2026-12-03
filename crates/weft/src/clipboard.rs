//! System clipboard with an in-app fallback.
//!
//! The window owns the clipboard. When the platform clipboard is unavailable —
//! a headless session, a compositor without the right protocol — copying still
//! works inside the application, so selecting and pasting between panes never
//! depends on the desktop.

use std::fmt;

use copypasta::{ClipboardContext, ClipboardProvider};

/// Clipboard handle for one window.
pub struct Clipboard {
    system: Option<ClipboardContext>,
    fallback: String,
}

impl fmt::Debug for Clipboard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Clipboard")
            .field("system", &self.system.is_some())
            .field("fallback_len", &self.fallback.len())
            .finish()
    }
}

impl Clipboard {
    /// Opens the platform clipboard, falling back to the in-app one.
    pub fn new() -> Self {
        Self {
            system: ClipboardContext::new().ok(),
            fallback: String::new(),
        }
    }

    /// Copies text to the system clipboard and to the fallback.
    pub fn copy(&mut self, text: &str) {
        self.fallback = text.to_owned();
        if let Some(system) = &mut self.system {
            let _ = system.set_contents(text.to_owned());
        }
    }

    /// Reads the system clipboard, or the last in-app copy when unavailable.
    pub fn paste(&mut self) -> String {
        if let Some(system) = &mut self.system
            && let Ok(text) = system.get_contents()
            && !text.is_empty()
        {
            return text;
        }
        self.fallback.clone()
    }
}

impl Default for Clipboard {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fallback_keeps_the_last_copy() {
        let mut clipboard = Clipboard {
            system: None,
            fallback: String::new(),
        };
        clipboard.copy("git status");
        assert_eq!(clipboard.paste(), "git status");
        clipboard.copy("ls -la");
        assert_eq!(clipboard.paste(), "ls -la");
    }

    #[test]
    fn an_empty_fallback_pastes_nothing() {
        let mut clipboard = Clipboard {
            system: None,
            fallback: String::new(),
        };
        assert!(clipboard.paste().is_empty());
    }
}
