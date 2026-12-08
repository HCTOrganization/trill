//! On-screen keyboard for the welcome screen's nickname step.
//!
//! A player with a gamepad and no keyboard can't type into the text
//! input, so this is the extra screen that does it for them: a grid of
//! keys in the style of the console games' own name-entry screens. The
//! d-pad walks the grid, A types the highlighted key, B erases, L/R
//! flip between pages and START finishes. Every key is also a plain
//! button, so the mouse works too.
//!
//! The grid itself is data ([`Page::grid`]) and the cursor is plain
//! state ([`PadKeyboard`]) so the navigation can be unit tested
//! without any UI. The App feeds pad edges into it (see
//! `app/nav.rs`) and draws it with [`view`].

use super::Message;
use crate::i18n::t;
use crate::ui::style::{STANDARD_PADDING, TEXT_BODY, TEXT_CAPTION, TEXT_TITLE};
use crate::ui::widgets;
use iced::widget::{button, container, text, Column, Row, Space};
use iced::{Alignment, Element, Length};
use unic_langid::LanguageIdentifier;

/// What the keyboard is typing, which decides how long the text may be
/// and which characters the grid offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// The player's nickname.
    Nickname,
    /// A save file's name (the new stem of a rename).
    SaveName,
    /// The custom accent colour's `#RRGGBB` field in Settings.
    AccentHex,
    /// The patch repository field in Settings.
    PatchRepo,
    /// The matchmaking server address field in Settings.
    Endpoint,
    /// A macro's name, in the macro editor.
    MacroName,
    /// The hold time in milliseconds of the Nth step of the macro being
    /// edited.
    HoldMs(usize),
}

impl Target {
    /// Longest text the pad will type. The nickname's text input has no
    /// cap, but a name picked a letter at a time should stay short
    /// enough to read in the lobby and on the replay captions.
    pub fn max_chars(self) -> usize {
        match self {
            Self::Nickname => 20,
            // Room for the suggested "<game> - <template> (copy)" names.
            Self::SaveName => 60,
            Self::AccentHex => 7,
            Self::PatchRepo => 100,
            Self::Endpoint => 200,
            Self::MacroName => 40,
            Self::HoldMs(_) => 5,
        }
    }

    /// Whether the grid offers `c`. A save name is a file name, so the
    /// characters Windows reserves are left off the keys (the same set
    /// `save::sanitize_filename` strips). The colour and hold time only
    /// take what they can parse, and the address-like fields have no
    /// spaces.
    fn allows(self, c: char) -> bool {
        match self {
            Self::Nickname | Self::MacroName => true,
            Self::SaveName => !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'),
            Self::AccentHex => c == '#' || c.is_ascii_hexdigit(),
            Self::HoldMs(_) => c.is_ascii_digit(),
            Self::PatchRepo | Self::Endpoint => c != ' ',
        }
    }

    /// Whether the kana pages make sense here. Names are for people;
    /// colours, addresses and numbers are Latin only.
    fn offers_kana(self) -> bool {
        matches!(self, Self::Nickname | Self::SaveName | Self::MacroName)
    }

    /// The screen's heading: the label of the field being edited.
    fn title(self, lang: &LanguageIdentifier) -> String {
        match self {
            Self::Nickname => t!(lang, "welcome-step-nickname"),
            Self::SaveName => t!(lang, "save-rename"),
            Self::AccentHex => t!(lang, "settings-custom-accent-hex"),
            Self::PatchRepo => t!(lang, "settings-patch-repo"),
            Self::Endpoint => t!(lang, "settings-matchmaking-endpoint"),
            Self::MacroName => t!(lang, "settings-macro-name"),
            Self::HoldMs(_) => t!(lang, "settings-macros-edit"),
        }
    }
}

/// Character columns in a page; the command column sits after them.
const CHAR_COLS: usize = 15;
/// Character columns per visual group (the gojūon blocks, in kana).
const GROUP: usize = 5;
const COLS: usize = CHAR_COLS + 1;
const ROWS: usize = 6;
/// The command column.
const COMMAND_COL: usize = CHAR_COLS;

const CELL: f32 = 36.0;
const COMMAND_WIDTH: f32 = 104.0;
/// Every key sits in a ring-sized frame (see [`cursor_ring`]), so the
/// frames butt together and their padding is the gap between keys.
const RING: f32 = 2.0;
const GROUP_GAP: f32 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Hiragana,
    Katakana,
    /// Latin letters of both cases, digits and common symbols.
    Latin,
}

/// What a cell does when pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    /// Jump to another page.
    Page(Page),
    Backspace,
    Space,
    /// Finish: back to the welcome screen with the name as typed.
    Done,
    /// The pad's B: erase a character, or with nothing left to erase,
    /// ask whether to leave. Never a cell on the grid.
    Back,
    /// Answer "yes" to the leave prompt: close without saving.
    Leave,
    /// Answer "no" to the leave prompt.
    Stay,
}

/// What a pressed key asks of the screen around the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Keep the keyboard up.
    Stay,
    /// Close it and keep the name.
    Done,
    /// Close it and drop the edit.
    Leave,
}

type Cell = Option<Key>;
type Grid = [[Cell; COLS]; ROWS];

/// The pages a language offers, first page first. Japanese gets both
/// kana syllabaries like the games do; every other language types its
/// nickname in Latin letters. Targets that aren't names (see
/// [`Target::offers_kana`]) always get the Latin page alone.
pub fn pages_for(lang: &LanguageIdentifier, target: Target) -> &'static [Page] {
    if lang.language.as_str() == "ja" && target.offers_kana() {
        &[Page::Hiragana, Page::Katakana, Page::Latin]
    } else {
        &[Page::Latin]
    }
}

impl Page {
    /// The character rows, one string per row, [`CHAR_COLS`] chars each.
    /// A space is an empty cell the cursor skips over.
    fn char_rows(self) -> [&'static str; ROWS] {
        match self {
            Self::Hiragana => [
                "あいうえおはひふへほがぎぐげご",
                "かきくけこまみむめもざじずぜぞ",
                "さしすせそや ゆ よだぢづでど",
                "たちつてとらりるれろばびぶべぼ",
                "なにぬねのわ を んぱぴぷぺぽ",
                "ぁぃぅぇぉっゃゅょー     ",
            ],
            Self::Katakana => [
                "アイウエオハヒフヘホガギグゲゴ",
                "カキクケコマミムメモザジズゼゾ",
                "サシスセソヤ ユ ヨダヂヅデド",
                "タチツテトラリルレロバビブベボ",
                "ナニヌネノワ ヲ ンパピプペポ",
                "ァィゥェォッャュョー     ",
            ],
            Self::Latin => [
                "ABCDEFGHIJKLMNO",
                "PQRSTUVWXYZ    ",
                "abcdefghijklmno",
                "pqrstuvwxyz    ",
                "1234567890-_.!?",
                "+=()/&#$%@:'~,;",
            ],
        }
    }

    /// The label on the button that jumps to this page. These name a
    /// script, so they read the same whichever language is selected.
    pub fn label(self) -> &'static str {
        match self {
            Self::Hiragana => "ひらがな",
            Self::Katakana => "カタカナ",
            Self::Latin => "英数",
        }
    }

    /// The full grid for this page among `pages`: character keys on the
    /// left, and a command column on the right with a jump to every
    /// other page above backspace / space / done.
    fn grid(self, pages: &[Page], target: Target) -> Grid {
        let mut grid: Grid = [[None; COLS]; ROWS];
        for (row, line) in self.char_rows().iter().enumerate() {
            for (col, ch) in line.chars().enumerate().take(CHAR_COLS) {
                if ch != ' ' && target.allows(ch) {
                    grid[row][col] = Some(Key::Char(ch));
                }
            }
        }
        let others = pages.iter().copied().filter(|p| *p != self);
        for (row, page) in others.enumerate().take(ROWS - 3) {
            grid[row][COMMAND_COL] = Some(Key::Page(page));
        }
        grid[ROWS - 3][COMMAND_COL] = Some(Key::Backspace);
        grid[ROWS - 2][COMMAND_COL] = target.allows(' ').then_some(Key::Space);
        grid[ROWS - 1][COMMAND_COL] = Some(Key::Done);
        grid
    }
}

/// Where the cursor is: a page and a cell on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PadKeyboard {
    pub page: Page,
    row: usize,
    col: usize,
    /// The "leave?" prompt is up, asked when B is pressed with nothing
    /// left to erase.
    confirm_leave: bool,
    target: Target,
}

impl PadKeyboard {
    /// A keyboard on the language's first page, cursor on its first key.
    pub fn new(pages: &[Page], target: Target) -> Self {
        let page = pages.first().copied().unwrap_or(Page::Latin);
        // Start on the first key the target offers (a numbers-only
        // field has nothing in the top-left corner).
        let (row, col) = page
            .grid(pages, target)
            .iter()
            .enumerate()
            .find_map(|(r, cells)| cells[..CHAR_COLS].iter().position(Option::is_some).map(|c| (r, c)))
            .unwrap_or((0, 0));
        Self {
            page,
            row,
            col,
            confirm_leave: false,
            target,
        }
    }

    /// What this keyboard is typing.
    pub fn target(&self) -> Target {
        self.target
    }

    /// Whether the "leave?" prompt is up. While it is, the pad answers
    /// it (A leaves, B stays) instead of driving the grid.
    pub fn asking_to_leave(&self) -> bool {
        self.confirm_leave
    }

    fn grid(&self, pages: &[Page]) -> Grid {
        self.page.grid(pages, self.target)
    }

    /// The key under the cursor.
    pub fn current(&self, pages: &[Page]) -> Option<Key> {
        self.grid(pages)[self.row][self.col]
    }

    /// Whether the cursor is on this cell.
    fn is_cursor(&self, row: usize, col: usize) -> bool {
        self.row == row && self.col == col
    }

    /// Step the cursor one key in a direction, wrapping at the edges
    /// and hopping over empty cells. Stays put if nothing else lies
    /// that way.
    pub fn step(&mut self, pages: &[Page], dx: isize, dy: isize) {
        let grid = self.grid(pages);
        let (mut row, mut col) = (self.row as isize, self.col as isize);
        let reach = if dx != 0 { COLS } else { ROWS };
        for _ in 0..reach {
            row = (row + dy).rem_euclid(ROWS as isize);
            col = (col + dx).rem_euclid(COLS as isize);
            if grid[row as usize][col as usize].is_some() {
                self.row = row as usize;
                self.col = col as usize;
                return;
            }
        }
    }

    /// Switch to the page `step` along `pages`, wrapping. The cursor
    /// lands on the nearest key at the same spot.
    pub fn flip(&mut self, pages: &[Page], step: isize) {
        let at = pages.iter().position(|p| *p == self.page).unwrap_or(0) as isize;
        if let Some(page) = pages.get((at + step).rem_euclid(pages.len().max(1) as isize) as usize) {
            self.goto(pages, *page);
        }
    }

    /// Jump to `page`, keeping the cursor's cell if the new page has a
    /// key there and otherwise moving to the nearest key in the row,
    /// then to the first key of the page.
    pub fn goto(&mut self, pages: &[Page], page: Page) {
        self.page = page;
        let grid = self.grid(pages);
        if grid[self.row][self.col].is_some() {
            return;
        }
        let nearest = (0..COLS)
            .filter(|c| grid[self.row][*c].is_some())
            .min_by_key(|c| c.abs_diff(self.col));
        match nearest {
            Some(col) => self.col = col,
            None => {
                self.row = 0;
                self.col = 0;
            }
        }
    }
}

/// Fold a pressed key into the nickname draft and say whether the
/// keyboard should close. B erases down to nothing; B on an empty name
/// raises the "leave?" prompt, and any other key puts it away again.
pub fn apply(key: Key, draft: &mut String, keyboard: &mut PadKeyboard, pages: &[Page]) -> Outcome {
    match key {
        Key::Back => {
            if draft.pop().is_none() {
                keyboard.confirm_leave = true;
            }
            return Outcome::Stay;
        }
        Key::Leave => return Outcome::Leave,
        Key::Stay => {
            keyboard.confirm_leave = false;
            return Outcome::Stay;
        }
        _ => keyboard.confirm_leave = false,
    }
    match key {
        Key::Char(c) => {
            if draft.chars().count() < keyboard.target.max_chars() {
                draft.push(c);
            }
        }
        Key::Space => {
            // A name can't start with a space (it's trimmed) and a run
            // of them says nothing.
            if keyboard.target.allows(' ')
                && !draft.is_empty()
                && !draft.ends_with(' ')
                && draft.chars().count() < keyboard.target.max_chars()
            {
                draft.push(' ');
            }
        }
        Key::Backspace => {
            draft.pop();
        }
        Key::Page(page) => keyboard.goto(pages, page),
        Key::Done => return Outcome::Done,
        Key::Back | Key::Leave | Key::Stay => {}
    }
    Outcome::Stay
}

/// The keyboard screen: the name so far above the key grid, and a hint
/// line naming the pad's buttons.
pub fn view<'a>(lang: &'a LanguageIdentifier, draft: &'a str, keyboard: &PadKeyboard) -> Element<'a, Message> {
    let pages = pages_for(lang, keyboard.target);
    let grid = keyboard.grid(pages);

    let mut rows = Column::new();
    for (r, cells) in grid.iter().enumerate() {
        let mut line = Row::new().align_y(Alignment::Center);
        for (c, cell) in cells.iter().enumerate() {
            if c == COMMAND_COL {
                line = line.push(Space::new().width(GROUP_GAP + 2.0));
            } else if c > 0 && c % GROUP == 0 {
                line = line.push(Space::new().width(GROUP_GAP));
            }
            line = line.push(cell_view(*cell, c == COMMAND_COL, keyboard.is_cursor(r, c), lang));
        }
        rows = rows.push(line);
    }

    let shown = if draft.is_empty() {
        "_".to_string()
    } else {
        format!("{draft}_")
    };
    let name = container(text(shown).size(TEXT_TITLE).font(iced::Font::MONOSPACE))
        .padding([8, 14])
        .width(Length::Fill)
        .style(widgets::pane);

    let title = keyboard.target.title(lang);

    // The hint line, or the leave prompt in its place.
    let footer: Element<'a, Message> = if keyboard.asking_to_leave() {
        iced::widget::row![
            text(t!(lang, "welcome-pad-leave-prompt")).size(TEXT_BODY),
            button(text(t!(lang, "welcome-pad-leave")).size(TEXT_BODY))
                .padding(STANDARD_PADDING)
                .style(widgets::primary_button)
                .on_press(Message::PadKey(Key::Leave)),
            button(text(t!(lang, "welcome-pad-stay")).size(TEXT_BODY))
                .padding(STANDARD_PADDING)
                .style(widgets::neutral)
                .on_press(Message::PadKey(Key::Stay)),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .into()
    } else {
        text(t!(lang, "welcome-pad-hint"))
            .size(TEXT_CAPTION)
            .style(widgets::muted_text_style)
            .into()
    };

    iced::widget::column![
        text(title).size(TEXT_TITLE),
        iced::widget::row![
            name,
            text(format!("{}/{}", draft.chars().count(), keyboard.target.max_chars()))
                .size(TEXT_CAPTION)
                .style(widgets::muted_text_style),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        Space::new().height(6),
        rows,
        Space::new().height(6),
        footer,
    ]
    .spacing(8)
    .into()
}

fn cell_view<'a>(cell: Cell, command: bool, cursor: bool, lang: &LanguageIdentifier) -> Element<'a, Message> {
    let width = if command { COMMAND_WIDTH } else { CELL };
    let Some(key) = cell else {
        return Space::new().width(width + RING * 2.0).height(CELL + RING * 2.0).into();
    };
    let label = match key {
        Key::Char(c) => c.to_string(),
        Key::Page(page) => page.label().to_string(),
        Key::Backspace => t!(lang, "welcome-pad-backspace"),
        Key::Space => t!(lang, "welcome-pad-space"),
        Key::Done => t!(lang, "welcome-pad-done"),
        // Answers and the pad's B are never cells on the grid.
        Key::Back | Key::Leave | Key::Stay => return Space::new().width(width).height(CELL).into(),
    };
    let style: fn(&iced::Theme, button::Status) -> button::Style = if key == Key::Done {
        widgets::primary_button
    } else {
        widgets::neutral
    };
    let btn = button(
        text(label)
            .size(TEXT_BODY)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center),
    )
    .padding(0)
    .width(width)
    .height(CELL)
    .style(style)
    .on_press(Message::PadKey(key));
    cursor_ring(btn.into(), cursor)
}

/// Frame a key, outlined while the cursor is on it. The frame is there
/// either way so the cursor moving never shifts the grid. The outline
/// is the text colour: it reads on the accent-filled Done key too.
fn cursor_ring<'a>(content: Element<'a, Message>, cursor: bool) -> Element<'a, Message> {
    container(content)
        .padding(RING)
        .style(move |theme: &iced::Theme| container::Style {
            border: iced::Border {
                radius: widgets::tech_radius(8.0),
                width: if cursor { 2.0 } else { 0.0 },
                color: theme.palette().text,
            },
            ..container::Style::default()
        })
        .into()
}
#[cfg(test)]
mod tests {
    use super::*;

    const JA: &[Page] = &[Page::Hiragana, Page::Katakana, Page::Latin];
    const LATIN: &[Page] = &[Page::Latin];

    fn char_at(kb: &PadKeyboard, pages: &[Page]) -> Option<char> {
        match kb.current(pages) {
            Some(Key::Char(c)) => Some(c),
            _ => None,
        }
    }

    #[test]
    fn every_row_is_exactly_one_page_wide() {
        for page in JA {
            for row in page.char_rows() {
                assert_eq!(row.chars().count(), CHAR_COLS, "{page:?}: {row:?}");
            }
        }
    }

    #[test]
    fn cursor_hops_over_empty_cells() {
        let mut kb = PadKeyboard::new(JA, Target::Nickname);
        // Row 2, column 5 is や; the cell right of it is empty and ゆ
        // comes next.
        kb.row = 2;
        kb.col = 5;
        assert_eq!(char_at(&kb, JA), Some('や'));
        kb.step(JA, 1, 0);
        assert_eq!(char_at(&kb, JA), Some('ゆ'));
        kb.step(JA, -1, 0);
        assert_eq!(char_at(&kb, JA), Some('や'));
    }

    #[test]
    fn cursor_wraps_at_the_edges() {
        let mut kb = PadKeyboard::new(JA, Target::Nickname);
        kb.step(JA, 0, -1);
        // Row 5, column 0 is the small ぁ.
        assert_eq!(char_at(&kb, JA), Some('ぁ'));
        kb.step(JA, 0, 1);
        assert_eq!(char_at(&kb, JA), Some('あ'));
        kb.step(JA, -1, 0);
        assert_eq!(kb.current(JA), Some(Key::Page(Page::Katakana)));
    }

    #[test]
    fn only_the_other_pages_get_a_jump_key() {
        let grid = Page::Katakana.grid(JA, Target::Nickname);
        assert_eq!(grid[0][COMMAND_COL], Some(Key::Page(Page::Hiragana)));
        assert_eq!(grid[1][COMMAND_COL], Some(Key::Page(Page::Latin)));
        assert_eq!(grid[2][COMMAND_COL], None);
        assert_eq!(grid[3][COMMAND_COL], Some(Key::Backspace));
        assert_eq!(grid[5][COMMAND_COL], Some(Key::Done));
    }

    #[test]
    fn a_single_page_language_has_no_jump_keys() {
        let grid = Page::Latin.grid(LATIN, Target::Nickname);
        assert!((0..ROWS - 3).all(|r| grid[r][COMMAND_COL].is_none()));
        let mut kb = PadKeyboard::new(LATIN, Target::Nickname);
        // The command column's empty top is skipped going up from row 0.
        kb.col = COMMAND_COL;
        kb.row = ROWS - 3;
        kb.step(LATIN, 0, -1);
        assert_eq!(kb.current(LATIN), Some(Key::Done));
    }

    #[test]
    fn flipping_pages_keeps_the_cursor_on_a_key() {
        let mut kb = PadKeyboard::new(JA, Target::Nickname);
        kb.row = 5;
        kb.col = 12; // empty on every page
        kb.flip(JA, 1);
        assert_eq!(kb.page, Page::Katakana);
        assert!(kb.current(JA).is_some());
        kb.flip(JA, -2);
        assert_eq!(kb.page, Page::Latin);
        assert!(kb.current(JA).is_some());
    }

    #[test]
    fn typing_respects_the_length_cap_and_space_rules() {
        let mut kb = PadKeyboard::new(LATIN, Target::Nickname);
        let mut draft = String::new();
        apply(Key::Space, &mut draft, &mut kb, LATIN);
        assert_eq!(draft, "");
        apply(Key::Char('a'), &mut draft, &mut kb, LATIN);
        apply(Key::Space, &mut draft, &mut kb, LATIN);
        apply(Key::Space, &mut draft, &mut kb, LATIN);
        assert_eq!(draft, "a ");
        apply(Key::Backspace, &mut draft, &mut kb, LATIN);
        apply(Key::Backspace, &mut draft, &mut kb, LATIN);
        apply(Key::Backspace, &mut draft, &mut kb, LATIN);
        assert_eq!(draft, "");
        for _ in 0..Target::Nickname.max_chars() + 5 {
            apply(Key::Char('あ'), &mut draft, &mut kb, LATIN);
        }
        assert_eq!(draft.chars().count(), Target::Nickname.max_chars());
        assert_eq!(apply(Key::Done, &mut draft, &mut kb, LATIN), Outcome::Done);
    }

    #[test]
    fn back_erases_then_asks_before_leaving() {
        let mut kb = PadKeyboard::new(LATIN, Target::Nickname);
        let mut draft = String::from("ab");
        for expected in ["a", ""] {
            assert_eq!(apply(Key::Back, &mut draft, &mut kb, LATIN), Outcome::Stay);
            assert_eq!(draft, expected);
            assert!(!kb.asking_to_leave());
        }
        // Nothing left to erase: the next B asks.
        assert_eq!(apply(Key::Back, &mut draft, &mut kb, LATIN), Outcome::Stay);
        assert!(kb.asking_to_leave());
        // Staying puts the prompt away; asking again and leaving closes.
        apply(Key::Stay, &mut draft, &mut kb, LATIN);
        assert!(!kb.asking_to_leave());
        apply(Key::Back, &mut draft, &mut kb, LATIN);
        assert_eq!(apply(Key::Leave, &mut draft, &mut kb, LATIN), Outcome::Leave);
    }

    #[test]
    fn save_names_leave_reserved_file_characters_off_the_keys() {
        let nick = Page::Latin.grid(LATIN, Target::Nickname);
        let save = Page::Latin.grid(LATIN, Target::SaveName);
        let keys = |grid: &Grid| -> String {
            grid.iter()
                .flatten()
                .filter_map(|cell| match cell {
                    Some(Key::Char(c)) => Some(*c),
                    _ => None,
                })
                .collect()
        };
        let (nick, save) = (keys(&nick), keys(&save));
        for reserved in ['<', '>', ':', '"', '/', '\\', '|', '?', '*'] {
            assert!(!save.contains(reserved), "{reserved}");
        }
        assert!(nick.contains('?') && nick.contains('/'));
        for kept in ['a', 'z', 'A', 'Z', '0', '-', '(', ')', '_', '.'] {
            assert!(save.contains(kept), "{kept}");
        }
        assert!(Target::SaveName.max_chars() > Target::Nickname.max_chars());
    }

    #[test]
    fn typing_puts_the_leave_prompt_away() {
        let mut kb = PadKeyboard::new(LATIN, Target::Nickname);
        let mut draft = String::new();
        apply(Key::Back, &mut draft, &mut kb, LATIN);
        assert!(kb.asking_to_leave());
        apply(Key::Char('a'), &mut draft, &mut kb, LATIN);
        assert!(!kb.asking_to_leave());
        assert_eq!(draft, "a");
    }

    #[test]
    fn japanese_gets_kana_pages_and_others_get_latin() {
        let ja: LanguageIdentifier = "ja-JP".parse().unwrap();
        let ko: LanguageIdentifier = "ko-KR".parse().unwrap();
        assert_eq!(pages_for(&ja, Target::Nickname).first(), Some(&Page::Hiragana));
        assert_eq!(pages_for(&ko, Target::Nickname), &[Page::Latin]);
        // Addresses and numbers are Latin whatever the language.
        assert_eq!(pages_for(&ja, Target::Endpoint), &[Page::Latin]);
        assert_eq!(pages_for(&ja, Target::HoldMs(0)), &[Page::Latin]);
    }

    #[test]
    fn numeric_and_hex_fields_offer_only_what_they_parse() {
        let keys = |target| -> String {
            Page::Latin
                .grid(LATIN, target)
                .iter()
                .flatten()
                .filter_map(|cell| match cell {
                    Some(Key::Char(c)) => Some(*c),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(keys(Target::HoldMs(0)), "1234567890");
        let hex = keys(Target::AccentHex);
        assert!(hex.contains('#') && hex.contains('F') && hex.contains('f') && !hex.contains('G'));
        assert!(!keys(Target::Endpoint).contains(' '));
        // The cursor starts on a key, not on the empty top-left corner.
        let kb = PadKeyboard::new(LATIN, Target::HoldMs(0));
        assert_eq!(kb.current(LATIN), Some(Key::Char('1')));
        // No space key where a space can't go.
        assert_eq!(Page::Latin.grid(LATIN, Target::HoldMs(0))[ROWS - 2][COMMAND_COL], None);
    }
}
