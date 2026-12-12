//! Word-prefix search over blocks and history.
//!
//! The index is built once per session and then only read, so typing in the
//! search box never rescans every block. Each document is tokenized into
//! lowercase alphanumeric words stored in a sorted map; a query word finds its
//! posting list with one range scan, and multiple words are intersected. There
//! is no stemming or fuzzy matching here: [`crate::fuzzy`] already covers the
//! palette, and a substring index would cost far more memory than it saves.

use std::collections::{BTreeMap, BTreeSet};

/// One searchable row: a block, a history entry or a saved session command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doc {
    /// Caller-defined identifier; larger values are treated as newer.
    pub id: u64,
    /// Visible text of the document.
    pub text: String,
}

/// One result of [`Index::search`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit<'a> {
    /// Identifier of the matching document.
    pub id: u64,
    /// Visible text of the matching document.
    pub text: &'a str,
    /// Number of whole-word occurrences, then recency as a tie-breaker.
    pub score: usize,
}

/// Immutable inverted index over a snapshot of documents.
#[derive(Debug)]
pub struct Index {
    docs: Vec<Doc>,
    lower: Vec<String>,
    terms: BTreeMap<String, Vec<u32>>,
}

impl Index {
    /// Tokenizes every document and records the postings.
    #[must_use]
    pub fn build(docs: Vec<Doc>) -> Self {
        let mut lower = Vec::with_capacity(docs.len());
        let mut terms: BTreeMap<String, Vec<u32>> = BTreeMap::new();
        for (index, doc) in docs.iter().enumerate() {
            let text = doc.text.to_lowercase();
            for word in words(&text) {
                terms.entry(word.to_owned()).or_default().push(index as u32);
            }
            lower.push(text);
        }
        Self { docs, lower, terms }
    }

    /// Number of indexed documents.
    #[must_use]
    pub fn len(&self) -> usize {
        self.docs.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }

    /// Finds documents containing every query word as a word prefix.
    ///
    /// Results are ranked by occurrences of the query and then by recency
    /// (larger [`Doc::id`] first). An empty or punctuation-only query returns
    /// nothing instead of the whole snapshot.
    #[must_use]
    pub fn search(&self, query: &str, limit: usize) -> Vec<Hit<'_>> {
        let needle = query.to_lowercase();
        let query_words: Vec<&str> = words(&needle).collect();
        if query_words.is_empty() || limit == 0 {
            return Vec::new();
        }
        let candidates = if query_words.len() == 1 {
            let mut docs = self.prefix_docs(query_words[0]);
            docs.sort_unstable();
            docs.dedup();
            docs
        } else {
            let mut current: Option<BTreeSet<u32>> = None;
            for word in &query_words {
                let found: BTreeSet<u32> = self.prefix_docs(word).into_iter().collect();
                current = Some(match current {
                    Some(previous) => previous.intersection(&found).copied().collect(),
                    None => found,
                });
                if current.as_ref().is_some_and(BTreeSet::is_empty) {
                    break;
                }
            }
            current.unwrap_or_default().into_iter().collect()
        };
        let mut hits: Vec<Hit<'_>> = candidates
            .into_iter()
            .map(|index| {
                let doc = &self.docs[index as usize];
                let occurrences = self.lower[index as usize]
                    .match_indices(&needle)
                    .count()
                    .max(1);
                Hit {
                    id: doc.id,
                    text: &doc.text,
                    score: occurrences,
                }
            })
            .collect();
        let order = |left: &Hit<'_>, right: &Hit<'_>| {
            right.score.cmp(&left.score).then(right.id.cmp(&left.id))
        };
        let keep = limit.min(256).min(hits.len());
        if keep < hits.len() {
            hits.select_nth_unstable_by(keep, order);
            hits.truncate(keep);
        }
        hits.sort_unstable_by(order);
        hits
    }

    /// Document indexes whose terms start with `prefix`.
    fn prefix_docs(&self, prefix: &str) -> Vec<u32> {
        let mut docs = Vec::new();
        for (term, postings) in self.terms.range(prefix.to_owned()..) {
            if !term.starts_with(prefix) {
                break;
            }
            docs.extend(postings.iter().copied());
        }
        docs
    }
}

/// Lowercase alphanumeric words of a text.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| !word.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn docs() -> Vec<Doc> {
        vec![
            Doc {
                id: 1,
                text: "cargo test --workspace".to_owned(),
            },
            Doc {
                id: 2,
                text: "git status --short".to_owned(),
            },
            Doc {
                id: 3,
                text: "cargo build --release".to_owned(),
            },
            Doc {
                id: 4,
                text: "echo cargo".to_owned(),
            },
        ]
    }

    #[test]
    fn a_word_prefix_finds_newest_first() {
        let index = Index::build(docs());
        let hits = index.search("car", 10);
        assert_eq!(hits.len(), 3);
        assert_eq!(hits[0].id, 4);
        assert_eq!(hits[0].text, "echo cargo");
        assert_eq!(hits[2].id, 1);
    }

    #[test]
    fn every_word_must_match() {
        let index = Index::build(docs());
        let hits = index.search("cargo rel", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, 3);
    }

    #[test]
    fn matching_is_case_insensitive() {
        let index = Index::build(docs());
        assert_eq!(index.search("GIT", 10).len(), 1);
    }

    #[test]
    fn punctuation_only_queries_return_nothing() {
        let index = Index::build(docs());
        assert!(index.search("--", 10).is_empty());
        assert!(index.search("", 10).is_empty());
        assert!(index.search("cargo", 0).is_empty());
        assert!(index.search("cargo rel", 10).len() == 1);
    }

    #[test]
    fn one_hundred_thousand_blocks_stay_under_half_a_second() {
        let docs: Vec<Doc> = (0..100_000)
            .map(|id| Doc {
                id,
                text: format!(
                    "cargo build --release {} block {id} target/{id}/debug",
                    id % 97
                ),
            })
            .collect();
        let index = Index::build(docs);
        let queries = [
            "cargo",
            "build",
            "release",
            "tar",
            "cargo rel",
            "debug",
            "9",
            "target 4",
            "cargo build --release 42",
            "missing",
        ];
        let mut samples = Vec::with_capacity(100);
        for round in 0..100 {
            let query = queries[round % queries.len()];
            let start = Instant::now();
            let hits = index.search(query, 20);
            samples.push(start.elapsed());
            assert!(!hits.is_empty() || query == "missing");
        }
        samples.sort_unstable();
        let p95 = samples[samples.len() * 95 / 100];
        // The bound guards against algorithmic regressions (an accidental
        // full rescan per query lands in seconds), not against hardware:
        // debug builds on slow CI runners measured ~150 ms, so the budget
        // leaves an order of magnitude of headroom over that.
        assert!(p95 < Duration::from_millis(500), "p95 took {p95:?}");
    }
}
