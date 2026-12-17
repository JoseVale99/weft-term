//! Engine tests: the terminal must behave like a terminal, not just parse bytes.
//!
//! These run without a window and without a shell, which is what makes the
//! renderer replaceable and the behavior reviewable.

#[cfg(unix)]
use libc as _;
use proptest as _;
use unicode_segmentation as _;
use weft_term::grid::{Color, Wide, char_width};
use weft_term::vt::Terminal;

fn term(cols: usize, rows: usize) -> Terminal {
    Terminal::new(cols, rows)
}

fn text(terminal: &Terminal, y: usize) -> String {
    let mut line = String::new();
    for x in 0..terminal.grid.cols() {
        let cell = terminal.grid.cell(x, y);
        if cell.wide != Wide::Trailing {
            line.push(cell.ch);
        }
    }
    line.trim_end().to_owned()
}

#[test]
fn utf8_continuations_do_not_start_control_sequences() {
    let mut terminal = term(60, 2);
    let line = "“Windows” Ûnico, mañana y después";
    for byte in line.as_bytes() {
        terminal.feed(&[*byte]);
    }
    assert_eq!(text(&terminal, 0), line);
    terminal.feed(b"\x9b2J");
    assert_eq!(text(&terminal, 0), "");
}

#[test]
fn printing_wraps_at_the_margin() {
    let mut terminal = term(5, 3);
    terminal.feed(b"abcdefg");
    assert_eq!(text(&terminal, 0), "abcde");
    assert_eq!(text(&terminal, 1), "fg");
}

#[test]
fn scrolling_moves_lines_to_scrollback() {
    let mut terminal = term(5, 2);
    terminal.feed(b"a\r\nb\r\nc");
    assert_eq!(terminal.grid.scrollback_len(), 1);
    assert_eq!(text(&terminal, 0), "b");
    assert_eq!(text(&terminal, 1), "c");
}

#[test]
fn carriage_return_and_backspace() {
    let mut terminal = term(10, 1);
    // Backspace moves the cursor; it does not erase.
    terminal.feed(b"abc\rX\x08Y");
    assert_eq!(text(&terminal, 0), "Ybc");
}

#[test]
fn erase_line_and_display() {
    let mut terminal = term(6, 2);
    terminal.feed(b"abcdef\x1b[3G\x1b[K");
    assert_eq!(text(&terminal, 0), "ab");
    terminal.feed(b"zz\x1b[2J");
    assert_eq!(text(&terminal, 0), "");
    assert_eq!(text(&terminal, 1), "");
}

#[test]
fn cursor_position_and_erase_below() {
    let mut terminal = term(10, 3);
    terminal.feed(b"one\r\ntwo\r\nthree");
    terminal.feed(b"\x1b[2;2H\x1b[J");
    assert_eq!(text(&terminal, 0), "one");
    assert_eq!(text(&terminal, 1), "t");
    assert_eq!(text(&terminal, 2), "");
}

#[test]
fn sgr_sets_colors_and_attributes() {
    let mut terminal = term(10, 1);
    terminal.feed(b"\x1b[1;31;44mX");
    let cell = terminal.grid.cell(0, 0);
    assert_eq!(cell.ch, 'X');
    assert_eq!(cell.fg, Color::Indexed(1));
    assert_eq!(cell.bg, Color::Indexed(4));
    assert!(cell.attrs.bold);

    terminal.feed(b"\x1b[0m\x1b[38;2;10;20;30mY");
    let cell = terminal.grid.cell(1, 0);
    assert_eq!(cell.fg, Color::Rgb(10, 20, 30));
    assert!(!cell.attrs.bold);
}

#[test]
fn wide_characters_take_two_cells() {
    assert_eq!(char_width('漢'), 2);
    assert_eq!(char_width('a'), 1);
    assert_eq!(char_width('\u{0301}'), 0);

    let mut terminal = term(6, 1);
    terminal.feed("漢a".as_bytes());
    assert_eq!(terminal.grid.cell(0, 0).wide, Wide::Leading);
    assert_eq!(terminal.grid.cell(1, 0).wide, Wide::Trailing);
    assert_eq!(terminal.grid.cell(2, 0).ch, 'a');
}

#[test]
fn insert_and_delete_characters() {
    let mut terminal = term(6, 1);
    terminal.feed(b"abcd\x1b[1;2H\x1b[2@");
    assert_eq!(text(&terminal, 0), "a  bcd");
    terminal.feed(b"\x1b[2P");
    assert_eq!(text(&terminal, 0), "abcd");
}

#[test]
fn scroll_region_keeps_the_header() {
    let mut terminal = term(4, 4);
    terminal.feed(b"head\r\n1\r\n2\r\n3\x1b[2;4r\x1b[4;1H\n");
    assert_eq!(text(&terminal, 0), "head");
    assert_eq!(text(&terminal, 1), "2");
    assert_eq!(text(&terminal, 2), "3");
}

#[test]
fn alternate_screen_restores_the_main_buffer() {
    let mut terminal = term(10, 2);
    terminal.feed(b"main\x1b[?1049h");
    assert_eq!(text(&terminal, 0), "");
    terminal.feed(b"alt");
    assert_eq!(text(&terminal, 0), "alt");
    terminal.feed(b"\x1b[?1049l");
    assert_eq!(text(&terminal, 0), "main");
    assert!(!terminal.grid.alt_active());
}

#[test]
fn device_reports_are_answered() {
    let mut terminal = term(77, 24);
    let response = terminal.feed(b"\x1b[c");
    assert_eq!(response, b"\x1b[?6c");
    terminal.feed(b"\x1b[3;5H");
    let response = terminal.feed(b"\x1b[6n");
    assert_eq!(response, b"\x1b[3;5R");
    let response = terminal.feed(b"\x1b[5n");
    assert_eq!(response, b"\x1b[0n");
}

#[test]
fn title_is_tracked() {
    let mut terminal = term(10, 1);
    terminal.feed(b"\x1b]0;my project\x07");
    assert_eq!(terminal.grid.title, "my project");
}

#[test]
fn shell_markers_create_blocks() {
    let mut terminal = term(20, 4);
    terminal.feed(b"\x1b]133;A\x07$ \x1b]133;B\x07\x1b]133;C\x07out\r\n\x1b]133;D;0\x07");
    let events = terminal.take_events();
    assert_eq!(events.len(), 4);
    let block = terminal.blocks.current().expect("block");
    assert_eq!(block.exit_code, Some(0));
}

#[test]
fn resize_keeps_visible_content() {
    let mut terminal = term(6, 3);
    terminal.feed(b"hello\r\nworld");
    terminal.resize(10, 4);
    assert_eq!(terminal.grid.cols(), 10);
    assert_eq!(terminal.grid.rows(), 4);
    assert_eq!(text(&terminal, 0), "hello");
    assert_eq!(text(&terminal, 1), "world");
}

#[test]
fn narrowing_and_widening_reflows_the_prompt_and_keeps_hard_line_breaks() {
    let mut terminal = term(16, 3);
    terminal.feed(b"previous\r\nABCDEFGHIJKLMNO!");
    terminal.resize(5, 3);
    assert_eq!(terminal.grid.history_len(), 3);
    assert_eq!(text(&terminal, 0), "FGHIJ");
    assert_eq!(text(&terminal, 2), "!");
    assert_eq!(terminal.grid.cursor().x, 1);

    terminal.resize(16, 4);
    assert_eq!(text(&terminal, 0), "previous");
    assert_eq!(text(&terminal, 1), "ABCDEFGHIJKLMNO!");
    terminal.feed(b">");
    assert_eq!(text(&terminal, 2), ">");
}

#[test]
fn shrinking_a_stacked_pane_keeps_the_prompt_on_screen_and_output_in_history() {
    let mut terminal = term(30, 5);
    terminal.feed(b"first\r\nsecond\r\nthird\r\nlast");
    terminal.resize(30, 2);
    assert_eq!(terminal.grid.view_line(0, 2), "first");
    assert_eq!(text(&terminal, 0), "third");
    assert_eq!(text(&terminal, 1), "last");
    assert_eq!(terminal.grid.cursor().y, 1);

    terminal.resize(30, 5);
    assert_eq!(text(&terminal, 0), "first");
    assert_eq!(text(&terminal, 3), "last");
}

#[test]
fn reflow_keeps_both_cells_of_a_wide_character_together() {
    let mut terminal = term(12, 3);
    terminal.feed("ab界c".as_bytes());
    terminal.resize(3, 3);
    assert_eq!(text(&terminal, 0), "ab");
    assert_eq!(text(&terminal, 1), "界c");
    terminal.resize(12, 3);
    assert_eq!(text(&terminal, 0), "ab界c");
    assert_eq!(terminal.grid.cursor().x, 5);
}

#[test]
fn widening_reflows_wrapped_output_deep_in_history() {
    let mut terminal = term(40, 4);
    // A 100-column line wraps at 40 and scrolls deep into the scrollback, as
    // fastfetch run beside open panels does.
    let long = format!("{}\r\n", "A".repeat(100));
    terminal.feed(long.as_bytes());
    for _ in 0..20 {
        terminal.feed(b"filler\r\n");
    }
    terminal.resize(40, 4);
    let scan = |terminal: &Terminal| {
        let mut found: Vec<String> = (0..=terminal.grid.history_len())
            .filter_map(|offset| {
                (0..4)
                    .map(|y| terminal.grid.view_line(y, offset))
                    .find(|line| line.starts_with("AAAA"))
            })
            .collect();
        found.sort();
        found
    };
    // Deep in the scrollback the run is still three narrow fragments.
    assert_eq!(
        scan(&terminal),
        vec!["A".repeat(20), "A".repeat(40), "A".repeat(40)]
    );

    terminal.resize(80, 4);
    // The run re-joins and re-wraps at the new width, wherever it sat.
    assert_eq!(scan(&terminal), vec!["A".repeat(20), "A".repeat(80)]);
}

#[test]
fn resizing_an_alternate_screen_preserves_the_reflowed_shell_cursor_on_exit() {
    let mut terminal = term(16, 4);
    terminal.feed(b"abcdefghij\x1b[?1049hAPPLICATION");
    terminal.resize(6, 4);
    assert_eq!(text(&terminal, 0), "APPLIC");
    terminal.feed(b"\x1b[?1049l>");
    assert_eq!(text(&terminal, 0), "abcdef");
    assert_eq!(text(&terminal, 1), "ghij>");
}

#[test]
fn malformed_sequences_do_not_crash_or_print() {
    let mut terminal = term(10, 2);
    terminal.feed(b"\x1b[999999999999999999D");
    terminal.feed(b"\x1b[");
    terminal.feed(b"\x1b]133;A\x07");
    terminal.feed(b"\xff\xfe");
    terminal.feed(b"ok");
    assert_eq!(text(&terminal, 0), "ok");
}

#[cfg(unix)]
#[test]
fn pty_session_runs_a_real_process() {
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;
    use weft_term::Session;

    let mut session =
        Session::spawn("sh", &["-c", "printf 'pty-ok\\n'"], 80, 24).expect("spawn pty session");
    let mut master = session.try_clone_master().expect("clone master");
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        use std::io::Read;
        let mut buffer = [0u8; 1024];
        let mut collected = Vec::new();
        loop {
            match master.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(count) => collected.extend_from_slice(&buffer[..count]),
            }
        }
        let _ = sender.send(collected);
    });

    let output = receiver
        .recv_timeout(Duration::from_secs(5))
        .unwrap_or_default();
    session.kill();
    let text = String::from_utf8_lossy(&output);
    assert!(text.contains("pty-ok"), "output was {text:?}");
}

#[cfg(unix)]
#[test]
fn pty_resize_does_not_fail() {
    use weft_term::Session;
    let session = Session::spawn("sh", &["-c", "sleep 0.1"], 80, 24).expect("spawn");
    session.resize(100, 40).expect("resize");
}

#[test]
fn bracketed_paste_mode_is_tracked() {
    let mut terminal = term(10, 2);
    assert!(!terminal.bracketed_paste());
    terminal.feed(b"\x1b[?2004h");
    assert!(terminal.bracketed_paste());
    terminal.feed(b"\x1b[?2004l");
    assert!(!terminal.bracketed_paste());
}

#[test]
fn mouse_tracking_modes_are_reported_to_the_front_end() {
    let mut terminal = term(10, 2);
    assert!(!terminal.mouse().active());
    terminal.feed(b"\x1b[?1000;1006h");
    let mouse = terminal.mouse();
    assert!(mouse.active());
    assert!(mouse.click && mouse.sgr);
    assert!(!mouse.drag && !mouse.any);
    terminal.feed(b"\x1b[?1003h");
    assert!(terminal.mouse().any);
    // Leaving the modes hands the mouse back to the front-end.
    terminal.feed(b"\x1b[?1000;1003;1006l");
    assert!(!terminal.mouse().active());
    assert!(!terminal.mouse().sgr);
}

use serde as _;
use serde_json as _;

/// Text of one viewport row, the way the renderer walks it.
fn view_text(terminal: &Terminal, y: usize, offset: usize) -> String {
    let mut line = String::new();
    let row = terminal.grid.view_row(y, offset);
    for cell in row {
        if cell.wide != Wide::Trailing {
            line.push(cell.ch);
        }
    }
    let line = line.trim_end().to_owned();
    // The engine hands the same text out for whoever searches or copies.
    assert_eq!(terminal.grid.view_line(y, offset), line);
    line
}

#[test]
fn the_viewport_scrolls_through_history() {
    let mut terminal = term(5, 2);
    terminal.feed(b"a\r\nb\r\nc");
    assert_eq!(terminal.grid.history_len(), 1);
    assert_eq!(view_text(&terminal, 0, 0), "b");
    assert_eq!(view_text(&terminal, 0, 1), "a");
    assert_eq!(view_text(&terminal, 1, 1), "b");

    // Asking for more than there is stops at the oldest line.
    assert_eq!(view_text(&terminal, 0, 99), "a");
    assert_eq!(terminal.grid.view_cell(0, 0, 1).ch, 'a');
}

#[test]
fn the_alternate_screen_has_no_history_to_scroll() {
    let mut terminal = term(5, 2);
    terminal.feed(b"a\r\nb\r\nc");
    terminal.feed(b"\x1b[?1049h");
    assert_eq!(terminal.grid.history_len(), 0);
    assert_eq!(view_text(&terminal, 0, 3), "");
}

#[test]
fn history_omits_only_default_padding() {
    let mut terminal = term(160, 2);
    terminal.feed(b"ok\x1b[41m \x1b[0m\r\n\r\n");
    let grid = &terminal.grid;
    assert_eq!(grid.view_row(0, 1).len(), 3);
    assert_ne!(grid.view_cell(2, 0, 1).bg, Color::Default);
    assert_eq!(grid.view_cell(159, 0, 1), Default::default());
    terminal.grid.resize(80, 2);
    assert_eq!(terminal.grid.view_line(0, 1), "ok");
}

#[test]
#[ignore = "manual memory benchmark"]
fn three_full_histories() {
    let mut panes = [term(160, 40), term(160, 40), term(160, 40)];
    for pane in &mut panes {
        for _ in 0..10_040 {
            pane.feed(b"GET /api/items 200 OK\r\n");
        }
    }
    let cells: usize = panes
        .iter()
        .flat_map(|pane| pane.grid.scrollback())
        .map(<[_]>::len)
        .sum();
    eprintln!(
        "History cell bytes: {}",
        cells * std::mem::size_of::<weft_term::grid::Cell>()
    );
    assert!(panes.iter().all(|pane| pane.grid.history_len() == 10_000));
}

#[test]
fn full_history_recycles_equal_width_rows_without_stale_cells() {
    use weft_term::grid::SCROLLBACK_LIMIT;
    let mut t = Terminal::new(8, 1);
    for _ in 0..SCROLLBACK_LIMIT {
        t.feed(b"old\r\n");
    }
    let first = t.grid.scrollback().next().unwrap().as_ptr();
    t.feed(b"\x1b[31mnew\r\n");
    let last = t.grid.scrollback().next_back().unwrap();
    assert_eq!(last.as_ptr(), first);
    assert_eq!(last.iter().map(|c| c.ch).collect::<String>(), "new");
    assert_eq!(last[0].fg, Color::Indexed(1));
    assert_eq!(t.grid.history_len(), SCROLLBACK_LIMIT);
}
