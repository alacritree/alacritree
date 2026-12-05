//! Left and right margins (DECLRMM, DECSLRM) bound the scroll operations.

use std::sync::{Arc, Mutex};

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::test::TermSize;
use alacritty_terminal::term::{Config, Term};
use alacritty_terminal::vte::ansi;

#[derive(Clone, Default)]
struct Recorder {
    writes: Arc<Mutex<Vec<String>>>,
}

impl EventListener for Recorder {
    fn send_event(&self, event: Event) {
        if let Event::PtyWrite(s) = event {
            self.writes.lock().unwrap().push(s);
        }
    }
}

fn term() -> (Term<Recorder>, Recorder) {
    let recorder = Recorder::default();
    let term = Term::new(Config::default(), &TermSize::new(20, 6), recorder.clone());
    (term, recorder)
}

fn feed(term: &mut Term<Recorder>, bytes: &[u8]) {
    ansi::Processor::<ansi::StdSyncHandler>::new().advance(term, bytes);
}

fn rows(term: &Term<Recorder>) -> Vec<String> {
    (0..6).map(|l| (0..20).map(|c| term.grid()[Line(l)][Column(c)].c).collect()).collect()
}

fn fill(term: &mut Term<Recorder>) {
    for i in 0..6u8 {
        let lower = char::from(b'a' + i);
        let upper = char::from(b'A' + i);
        let line = format!(
            "\x1b[{};1H{}{}",
            i + 1,
            lower.to_string().repeat(10),
            upper.to_string().repeat(10)
        );
        feed(term, line.as_bytes());
    }
}

fn r(l: char, u: char) -> String {
    format!("{}{}", l.to_string().repeat(10), u.to_string().repeat(10))
}

fn unchanged() -> Vec<String> {
    vec![r('a', 'A'), r('b', 'B'), r('c', 'C'), r('d', 'D'), r('e', 'E'), r('f', 'F')]
}

fn scrolled_full_width() -> Vec<String> {
    vec![r('c', 'C'), r('d', 'D'), r('e', 'E'), r('f', 'F'), r(' ', ' '), r(' ', ' ')]
}

#[test]
fn nvim_scroll_keeps_the_other_split() {
    let (mut term, _) = term();
    fill(&mut term);
    feed(&mut term, b"\x1b[1;6r\x1b[?69h\x1b[1;10s\x1b[1;1H\x1b[2M");
    assert_eq!(rows(&term), vec![
        r('c', 'A'),
        r('d', 'B'),
        r('e', 'C'),
        r('f', 'D'),
        r(' ', 'E'),
        r(' ', 'F'),
    ]);
}

#[test]
fn csi_s_saves_cursor_while_mode_69_is_off() {
    let (mut term, _) = term();
    feed(&mut term, b"\x1b[3;5H\x1b[1;10s\x1b[1;1H\x1b[u");
    let point = term.grid().cursor.point;
    assert_eq!(point.line, Line(2));
    assert_eq!(point.column, Column(4));
}

#[test]
fn resetting_mode_69_restores_full_width() {
    let (mut term, _) = term();
    fill(&mut term);
    feed(&mut term, b"\x1b[?69h\x1b[1;10s\x1b[?69l\x1b[1;1H\x1b[2M");
    assert_eq!(rows(&term), scrolled_full_width());
}

#[test]
fn ris_restores_full_width() {
    let (mut term, _) = term();
    feed(&mut term, b"\x1b[?69h\x1b[1;10s\x1bc");
    fill(&mut term);
    feed(&mut term, b"\x1b[?69h\x1b[1;1H\x1b[2M");
    assert_eq!(rows(&term), scrolled_full_width());
}

#[test]
fn scroll_up_stays_inside_margins() {
    let (mut term, _) = term();
    fill(&mut term);
    feed(&mut term, b"\x1b[?69h\x1b[11;20s\x1b[1S");
    assert_eq!(rows(&term), vec![
        r('a', 'B'),
        r('b', 'C'),
        r('c', 'D'),
        r('d', 'E'),
        r('e', 'F'),
        r('f', ' '),
    ]);
}

#[test]
fn scroll_down_stays_inside_margins() {
    let (mut term, _) = term();
    fill(&mut term);
    feed(&mut term, b"\x1b[?69h\x1b[11;20s\x1b[1T");
    assert_eq!(rows(&term), vec![
        r('a', ' '),
        r('b', 'A'),
        r('c', 'B'),
        r('d', 'C'),
        r('e', 'D'),
        r('f', 'E'),
    ]);
}

#[test]
fn insert_lines_stay_inside_margins() {
    let (mut term, _) = term();
    fill(&mut term);
    feed(&mut term, b"\x1b[?69h\x1b[1;10s\x1b[2;1H\x1b[1L");
    assert_eq!(rows(&term), vec![
        r('a', 'A'),
        r(' ', 'B'),
        r('b', 'C'),
        r('c', 'D'),
        r('d', 'E'),
        r('e', 'F'),
    ]);
}

#[test]
fn delete_lines_outside_margins_does_nothing() {
    let (mut term, _) = term();
    fill(&mut term);
    feed(&mut term, b"\x1b[?69h\x1b[1;10s\x1b[1;15H\x1b[2M");
    assert_eq!(rows(&term), unchanged());
}

#[test]
fn decrqm_reports_mode_69() {
    let (mut term, recorder) = term();
    feed(&mut term, b"\x1b[?69$p");
    assert_eq!(*recorder.writes.lock().unwrap(), vec!["\x1b[?69;2$y".to_string()]);
    recorder.writes.lock().unwrap().clear();
    feed(&mut term, b"\x1b[?69h\x1b[?69$p");
    assert_eq!(*recorder.writes.lock().unwrap(), vec!["\x1b[?69;1$y".to_string()]);
}

#[test]
fn deccolm_turns_mode_69_off() {
    let (mut term, recorder) = term();
    feed(&mut term, b"\x1b[?69h\x1b[?3h\x1b[?69$p");
    assert_eq!(*recorder.writes.lock().unwrap(), vec!["\x1b[?69;2$y".to_string()]);
}
