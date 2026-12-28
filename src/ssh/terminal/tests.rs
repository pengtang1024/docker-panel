use super::cell::{Color, ATTR_BOLD, ATTR_UNDERLINE};
use super::screen::TerminalScreen;

fn cell_text(screen: &TerminalScreen, row: usize) -> String {
    screen.grid()[row]
        .iter()
        .map(|cell| cell.ch)
        .collect::<String>()
}

#[test]
fn prints_text_and_handles_crlf() {
    let mut screen = TerminalScreen::new(10, 3);
    screen.feed(b"hello\r\nworld");
    assert_eq!(cell_text(&screen, 0), "hello     ");
    assert_eq!(cell_text(&screen, 1), "world     ");
    assert_eq!(screen.cursor(), (1, 5));
}

#[test]
fn wraps_long_lines_and_scrolls_to_scrollback() {
    let mut screen = TerminalScreen::new(5, 2);
    screen.feed(b"abcdefghij\r\nK");
    // 5 列 → 第一行 abcde，第二行 fghij，再换行把第一行推入回滚
    assert_eq!(cell_text(&screen, 0), "fghij");
    assert_eq!(cell_text(&screen, 1), "K    ");
    assert_eq!(screen.scrollback.len(), 1);
    let first: String = screen.scrollback[0].iter().map(|c| c.ch).collect();
    assert_eq!(first, "abcde");
}

#[test]
fn sgr_colors_flags_and_reset() {
    let mut screen = TerminalScreen::new(8, 2);
    screen.feed(b"\x1b[1;4;31mX\x1b[0m");
    let cell = screen.grid()[0][0];
    assert_eq!(cell.ch, 'X');
    assert!(cell.attrs.has(ATTR_BOLD));
    assert!(cell.attrs.has(ATTR_UNDERLINE));
    assert_eq!(cell.attrs.fg, Color::Indexed(1));
    screen.feed(b"\x1b[38;5;200mY");
    assert_eq!(screen.grid()[0][1].attrs.fg, Color::Indexed(200));
}

#[test]
fn cursor_movement_and_erase() {
    let mut screen = TerminalScreen::new(6, 3);
    screen.feed(b"abcdef\x1b[1;1H\x1b[2C\x1b[0K");
    assert_eq!(cell_text(&screen, 0), "ab    ");
    screen.feed(b"\x1b[2;2HZ");
    assert_eq!(cell_text(&screen, 1), " Z    ");
    screen.feed(b"\x1b[2J");
    assert_eq!(cell_text(&screen, 0), "      ");
}

#[test]
fn alt_screen_restores_main_content() {
    let mut screen = TerminalScreen::new(8, 2);
    screen.feed(b"main");
    screen.feed(b"\x1b[?1049h");
    assert_eq!(cell_text(&screen, 0), "        ");
    screen.feed(b"alt");
    assert_eq!(cell_text(&screen, 0), "alt     ");
    screen.feed(b"\x1b[?1049l");
    assert_eq!(cell_text(&screen, 0), "main    ");
    assert_eq!(screen.cursor(), (0, 4));
}

#[test]
fn osc_sets_title() {
    let mut screen = TerminalScreen::new(8, 2);
    screen.feed(b"\x1b]2;prod web\x07");
    assert_eq!(screen.title(), "prod web");
}

#[test]
fn backspace_and_tab() {
    let mut screen = TerminalScreen::new(20, 2);
    screen.feed(b"ab\x08c\tX");
    assert_eq!(cell_text(&screen, 0), "ac      X           ");
}

#[test]
fn resize_clamps_cursor_and_keeps_content() {
    let mut screen = TerminalScreen::new(6, 2);
    screen.feed(b"abcdef");
    screen.resize(3, 1);
    assert_eq!(screen.cols(), 3);
    assert_eq!(screen.rows(), 1);
    assert_eq!(cell_text(&screen, 0), "abc");
    assert_eq!(screen.cursor(), (0, 2));
}

#[test]
fn insert_and_delete_lines() {
    let mut screen = TerminalScreen::new(8, 3);
    screen.feed(b"one\r\ntwo\r\nthree\x1b[2;1H\x1b[1L");
    // 第二行插入一行空白，原 two/three 下移
    assert_eq!(cell_text(&screen, 0), "one     ");
    assert_eq!(cell_text(&screen, 1), "        ");
    assert_eq!(cell_text(&screen, 2), "two     ");
    screen.feed(b"\x1b[1M");
    assert_eq!(cell_text(&screen, 0), "one     ");
    assert_eq!(cell_text(&screen, 1), "two     ");
}

#[test]
fn cjk_wide_chars_occupy_two_cells() {
    let mut screen = TerminalScreen::new(20, 2);
    screen.feed("欢迎来到".as_bytes());
    let row = &screen.grid()[0];
    assert_eq!(row[0].ch, '欢');
    assert_eq!(row[2].ch, '迎');
    assert_eq!(row[4].ch, '来');
    assert_eq!(row[6].ch, '到');
    assert_eq!(screen.cursor(), (0, 8));
}
