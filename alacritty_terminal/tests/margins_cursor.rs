//! Left and right margins (DECLRMM, DECSLRM) bound character insert and delete, line feed,
//! reverse index, autowrap, carriage return and cursor addressing.

use alacritty_terminal::event::VoidListener;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::test::TermSize;
use alacritty_terminal::term::{Config, Term};
use alacritty_terminal::vte::ansi;

const COLUMNS: usize = 20;
const LINES: usize = 6;

fn term() -> Term<VoidListener> {
    Term::new(Config::default(), &TermSize::new(COLUMNS, LINES), VoidListener)
}

fn feed(term: &mut Term<VoidListener>, bytes: &[u8]) {
    ansi::Processor::<ansi::StdSyncHandler>::new().advance(term, bytes);
}

fn rows(term: &Term<VoidListener>) -> Vec<String> {
    (0..LINES)
        .map(|l| (0..COLUMNS).map(|c| term.grid()[Line(l as i32)][Column(c)].c).collect())
        .collect()
}

fn fill(term: &mut Term<VoidListener>) {
    for i in 0..LINES {
        let lower = (b'a' + i as u8) as char;
        let upper = (b'A' + i as u8) as char;
        let text = format!(
            "\x1b[{};1H{}{}",
            i + 1,
            lower.to_string().repeat(10),
            upper.to_string().repeat(10)
        );
        feed(term, text.as_bytes());
    }
}

fn r(lower: char, upper: char) -> String {
    format!("{}{}", lower.to_string().repeat(10), upper.to_string().repeat(10))
}

fn cursor(term: &Term<VoidListener>) -> (i32, usize) {
    let point = term.grid().cursor.point;
    (point.line.0, point.column.0)
}

fn first_line_term() -> Term<VoidListener> {
    let mut term = term();
    feed(&mut term, b"\x1b[1;1Habcdefghij");
    feed(&mut term, b"KLMNOPQRST");
    term
}

#[test]
fn insert_chars_shift_only_to_right_margin() {
    let mut term = first_line_term();
    feed(&mut term, b"\x1b[?69h\x1b[1;10s\x1b[1;3H\x1b[2@");
    assert_eq!(rows(&term)[0], "ab  cdefghKLMNOPQRST");
}

#[test]
fn delete_chars_pull_only_from_right_margin() {
    let mut term = first_line_term();
    feed(&mut term, b"\x1b[?69h\x1b[1;10s\x1b[1;3H\x1b[2P");
    assert_eq!(rows(&term)[0], "abefghij  KLMNOPQRST");
}

#[test]
fn insert_chars_outside_margins_does_nothing() {
    let mut term = first_line_term();
    feed(&mut term, b"\x1b[?69h\x1b[1;10s\x1b[1;15H\x1b[2@");
    assert_eq!(rows(&term)[0], "abcdefghijKLMNOPQRST");
}

#[test]
fn line_feed_at_bottom_scrolls_inside_margins() {
    let mut term = term();
    fill(&mut term);
    feed(&mut term, b"\x1b[?69h\x1b[1;10s\x1b[6;1H\n");
    assert_eq!(rows(&term), vec![
        r('b', 'A'),
        r('c', 'B'),
        r('d', 'C'),
        r('e', 'D'),
        r('f', 'E'),
        r(' ', 'F'),
    ]);
    assert_eq!(cursor(&term).0, 5);
}

#[test]
fn line_feed_outside_margins_does_not_scroll() {
    let mut term = term();
    fill(&mut term);
    feed(&mut term, b"\x1b[?69h\x1b[1;10s\x1b[6;15H\n");
    assert_eq!(rows(&term), vec![
        r('a', 'A'),
        r('b', 'B'),
        r('c', 'C'),
        r('d', 'D'),
        r('e', 'E'),
        r('f', 'F'),
    ]);
    assert_eq!(cursor(&term), (5, 14));
}

#[test]
fn reverse_index_at_top_scrolls_inside_margins() {
    let mut term = term();
    fill(&mut term);
    feed(&mut term, b"\x1b[?69h\x1b[1;10s\x1b[1;1H\x1bM");
    assert_eq!(rows(&term), vec![
        r(' ', 'A'),
        r('a', 'B'),
        r('b', 'C'),
        r('c', 'D'),
        r('d', 'E'),
        r('e', 'F'),
    ]);
}

#[test]
fn text_wraps_at_right_margin() {
    let mut term = term();
    feed(&mut term, b"\x1b[?69h\x1b[3;8s\x1b[1;3Habcdefghij");
    let rows = rows(&term);
    assert_eq!(rows[0], format!("  abcdef{}", " ".repeat(12)));
    assert_eq!(rows[1], format!("  ghij{}", " ".repeat(14)));
    assert_eq!(cursor(&term), (1, 6));
}

#[test]
fn carriage_return_goes_to_left_margin() {
    let mut term = term();
    feed(&mut term, b"\x1b[?69h\x1b[5;15s\x1b[1;10H\r");
    assert_eq!(cursor(&term), (0, 4));
    feed(&mut term, b"\x1b[1;2H\r");
    assert_eq!(cursor(&term), (0, 0));
}

#[test]
fn decslrm_homes_the_cursor() {
    let mut term = term();
    feed(&mut term, b"\x1b[3;3H\x1b[?69h\x1b[5;15s");
    assert_eq!(cursor(&term), (0, 0));
}

#[test]
fn origin_mode_addresses_columns_from_left_margin() {
    let mut term = term();
    feed(&mut term, b"\x1b[?69h\x1b[5;15s\x1b[?6h\x1b[1;1H");
    assert_eq!(cursor(&term), (0, 4));
    feed(&mut term, b"\x1b[1;30H");
    assert_eq!(cursor(&term), (0, 14));
}
