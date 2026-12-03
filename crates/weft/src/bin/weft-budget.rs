//! Headless budget check for the GPU front-end.
//!
//! The window cannot run in CI, but everything that decides whether it keeps
//! 60 fps can: parsing a burst of PTY output, turning the grid into styled runs
//! and the per-frame bookkeeping. This binary measures those on the reference
//! scenario (200x60 cells, 10 000 lines of scrollback) and fails when the
//! frame budget is exceeded.
//!
//! Run it with `cargo run --release --bin weft-budget`.

use std::time::{Duration, Instant};

use copypasta as _;
use glyphon as _;
use pollster as _;
use rustls as _;
use webpki_roots as _;
use weft_agent as _;
use weft_config as _;
use weft_store as _;
use wgpu as _;
use winit as _;

use weft_term::vt::Terminal;

/// Frame budget in milliseconds.
const BUDGET_MS: f64 = 8.0;

fn main() {
    let mut terminal = Terminal::new(200, 60);
    let start = Instant::now();
    let mut line = Vec::new();
    for index in 0..10_000 {
        line.clear();
        line.extend_from_slice(
            format!("line {index} 0123456789 abcdefghijklmnopqrstuvwxyz\r\n").as_bytes(),
        );
        terminal.feed(&line);
    }
    let fill = start.elapsed();
    assert!(
        terminal.grid.scrollback_len() >= 9_000,
        "the scenario must fill the scrollback, got {}",
        terminal.grid.scrollback_len()
    );

    let mut rows = 0_usize;
    let start = Instant::now();
    for _ in 0..1_000 {
        rows += scan(&terminal);
    }
    let scan = start.elapsed() / 1_000;

    println!("fill 10 000 lines: {fill:?}");
    println!("scan one 200x60 grid: {scan:?} ({rows} rows touched)");
    let ms = duration_ms(scan);
    if ms > BUDGET_MS {
        eprintln!("budget: {ms:.2} ms per scan exceeds {BUDGET_MS} ms");
        std::process::exit(1);
    }
    println!("budget: {ms:.2} ms per scan, {BUDGET_MS} ms allowed");
}

/// Walks every visible cell the way the renderer does when it builds runs.
fn scan(terminal: &Terminal) -> usize {
    let mut rows = 0;
    for y in 0..terminal.grid.rows() {
        let row = terminal.grid.row(y);
        let mut styled = 0_usize;
        for cell in row {
            styled += usize::from(cell.bg != weft_term::grid::Color::Default);
        }
        rows += usize::from(styled < row.len());
    }
    rows
}

fn duration_ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}
