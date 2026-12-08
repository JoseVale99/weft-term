//! Shaped-text cache: damage-based rendering only shapes the runs that changed.
//!
//! `glyphon` shaping is the expensive part of a frame, so runs are keyed by the
//! text and the attributes that affect their layout. A frame that redraws the
//! same screen reuses every buffer and shapes nothing.

use std::collections::HashMap;

use glyphon::FontSystem;
use glyphon::cosmic_text::{
    Attrs, AttrsList, Buffer, BufferLine, Family, LineEnding, Metrics, Shaping, Style, Weight,
};

/// Buffers kept before the cache is dropped whole. It outlives scrollback
/// churn so scrolling back does not re-shape text that is still on screen.
pub const LIMIT: usize = 64 * 1024;

/// What makes two runs shape to the same layout.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    text: String,
    bold: bool,
    italic: bool,
}

impl Key {
    pub fn new(text: &str, bold: bool, italic: bool) -> Self {
        Self {
            text: text.to_owned(),
            bold,
            italic,
        }
    }
}

/// The shaped runs of the last frames.
#[derive(Debug, Default)]
pub struct ShapingCache {
    buffers: HashMap<Key, Buffer>,
    geometry: Option<(Metrics, f32)>,
    shaped: u64,
    reused: u64,
}

impl ShapingCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Shapes the runs that are not cached yet. `keys` must contain every run
    /// the caller is about to draw, in any order.
    pub fn ensure(
        &mut self,
        font_system: &mut FontSystem,
        metrics: Metrics,
        width: f32,
        keys: &[Key],
    ) {
        if self.geometry != Some((metrics, width)) {
            self.buffers.clear();
            self.geometry = Some((metrics, width));
        }
        if self.buffers.len().saturating_add(keys.len()) > LIMIT {
            self.buffers.clear();
        }
        for key in keys {
            if self.buffers.contains_key(key) {
                self.reused += 1;
                continue;
            }
            let mut buffer = Buffer::new(font_system, metrics);
            buffer.set_size(Some(width), Some(metrics.line_height * 2.0));
            let attrs = Attrs::new()
                .family(Family::Monospace)
                .weight(if key.bold {
                    Weight::BOLD
                } else {
                    Weight::NORMAL
                })
                .style(if key.italic {
                    Style::Italic
                } else {
                    Style::Normal
                });
            buffer.lines.push(BufferLine::new(
                key.text.clone(),
                LineEnding::Lf,
                AttrsList::new(&attrs),
                Shaping::Advanced,
            ));
            buffer.shape_until_scroll(font_system, false);
            self.buffers.insert(key.clone(), buffer);
            self.shaped += 1;
        }
    }

    /// The buffer for a key that was passed to [`ShapingCache::ensure`].
    pub fn get(&self, key: &Key) -> &Buffer {
        self.buffers
            .get(key)
            .expect("every drawn run is shaped before the draw")
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.buffers.len()
    }

    /// Runs shaped since the cache was created.
    #[cfg(test)]
    pub fn shaped(&self) -> u64 {
        self.shaped
    }

    /// Runs served from the cache since it was created.
    #[cfg(test)]
    pub fn reused(&self) -> u64 {
        self.reused
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(text: &str, bold: bool, italic: bool) -> Key {
        Key::new(text, bold, italic)
    }

    #[test]
    fn identical_runs_are_shaped_once() {
        let mut font_system = FontSystem::new();
        let mut cache = ShapingCache::new();
        let ab = key("ab", false, false);
        cache.ensure(
            &mut font_system,
            Metrics::new(8.0, 16.0),
            80.0,
            std::slice::from_ref(&ab),
        );
        cache.ensure(
            &mut font_system,
            Metrics::new(8.0, 16.0),
            80.0,
            std::slice::from_ref(&ab),
        );
        assert_eq!(cache.len(), 1, "buffers");
        assert_eq!(cache.shaped(), 1, "shaped");
        assert_eq!(cache.reused(), 1, "reused");
        assert!(cache.get(&ab).lines.iter().any(|line| line.text() == "ab"));
    }

    #[test]
    fn attributes_do_not_share_a_layout() {
        let mut font_system = FontSystem::new();
        let mut cache = ShapingCache::new();
        let plain = key("ab", false, false);
        let bold = key("ab", true, false);
        let italic = key("ab", false, true);
        cache.ensure(
            &mut font_system,
            Metrics::new(8.0, 16.0),
            80.0,
            &[plain.clone(), bold.clone(), italic.clone()],
        );
        assert_eq!(cache.len(), 3);
        assert_eq!(cache.shaped(), 3);
        assert_eq!(cache.reused(), 0);
    }

    #[test]
    fn changing_font_metrics_reshapes_existing_text() {
        let mut font_system = FontSystem::new();
        let mut cache = ShapingCache::new();
        let text = key("MMMM", false, false);
        cache.ensure(
            &mut font_system,
            Metrics::new(14.0, 20.0),
            400.0,
            std::slice::from_ref(&text),
        );
        let before = cache
            .get(&text)
            .layout_runs()
            .map(|run| run.line_w)
            .fold(0.0, f32::max);
        cache.ensure(
            &mut font_system,
            Metrics::new(28.0, 40.0),
            400.0,
            std::slice::from_ref(&text),
        );
        let after = cache
            .get(&text)
            .layout_runs()
            .map(|run| run.line_w)
            .fold(0.0, f32::max);
        assert!(after > before * 1.9);
        assert_eq!(cache.shaped(), 2);
        assert_eq!(cache.len(), 1);
    }

    #[test]
    fn the_cache_is_bounded_across_frames() {
        let mut font_system = FontSystem::new();
        let mut cache = ShapingCache::new();
        for frame in 0..100 {
            let keys: Vec<Key> = (0..1_000)
                .map(|index| {
                    let line = frame * 1_000 + index;
                    key(&format!("line {line}"), false, false)
                })
                .collect();
            cache.ensure(&mut font_system, Metrics::new(8.0, 16.0), 80.0, &keys);
        }
        assert!(cache.len() <= LIMIT, "len = {}", cache.len());
    }
}
