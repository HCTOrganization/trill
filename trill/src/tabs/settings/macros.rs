//! Input pane: the macro manager dialog. A macro is a timeline of console
//! keys that plays when its trigger input is pressed, in the games its
//! scope names. The dialog lists macros (add / edit / remove) and edits
//! one at a time, either by recording the player's own presses or by
//! building the timeline step by step.

use super::*;
// Explicit: macros reached only through the glob above are ambiguous.
use sweeten::widget::{column, row};

use crate::platform::input::{
    Macro, MacroGame, MacroStep, MappedKey, Mapping, PhysicalInput, MAX_STEP_MS, MAX_TRIGGER_INPUTS, MIN_STEP_MS,
};
use crate::platform::macro_presets::PRESETS;
use std::time::Instant;

/// Width of the dialog card. The in-session settings panel's body is
/// about 660px wide, so this fits there too.
const CARD_WIDTH: f32 = 520.0;
/// Tallest the editor card grows on a large window.
const EDITOR_MAX_HEIGHT: f32 = 640.0;

/// Messages of the macro dialog.
#[derive(Debug, Clone)]
pub enum MacroMessage {
    /// The dialog's click-swallowing layer; does nothing.
    Noop,
    /// Open the dialog on its list.
    Open,
    /// Close the dialog, discarding any unsaved edit.
    Close,
    /// Start a new macro.
    Add,
    /// Show the list of ready-made macros.
    Presets,
    /// Start a new macro from the Nth ready-made one.
    /// The flag asks for the Japanese name.
    PresetAdd(usize, bool),
    /// Edit the Nth saved macro.
    Edit(usize),
    /// Delete the Nth saved macro.
    Remove(usize),
    /// Leave the editor without saving.
    Back,
    Save,
    Name(String),
    Game(MacroGame),
    /// Wait for the next key or button and use it as the trigger.
    TriggerCapture,
    /// While capturing a trigger: an input went down. It joins the
    /// combination being built.
    TriggerPressed(PhysicalInput),
    /// While capturing a trigger: an input came back up. Releasing any
    /// input of the combination ends the capture with what was held.
    TriggerReleased(PhysicalInput),
    TriggerCancel,
    TriggerClear,
    StepAdd,
    StepRemove(usize),
    /// Toggle a console key in the Nth step.
    StepKey(usize, MappedKey),
    /// New hold time text for the Nth step.
    StepHold(usize, String),
    RecordStart,
    RecordStop,
}

/// What the dialog is showing.
pub enum MacroView {
    List,
    Presets,
    Edit(MacroDraft),
}

/// The macro being added or edited, held outside the config until saved.
pub struct MacroDraft {
    /// Index of the saved macro being edited; `None` for a new one.
    index: Option<usize>,
    value: Macro,
    /// The next key or button becomes the trigger.
    capturing_trigger: bool,
    /// Inputs pressed so far while capturing the trigger, in press order.
    chord: Vec<PhysicalInput>,
    recording: Option<Recorder>,
}

impl MacroDraft {
    fn new(index: Option<usize>, value: Macro) -> Self {
        Self {
            index,
            value,
            capturing_trigger: false,
            chord: Vec::new(),
            recording: None,
        }
    }

    fn is_valid(&self) -> bool {
        !self.value.trigger.is_empty()
            && !self.value.steps.is_empty()
            && self.value.steps.iter().all(|s| s.hold_ms >= MIN_STEP_MS)
    }

    /// Stop recording and, when something was pressed, replace the
    /// timeline with what was recorded.
    fn stop_recording(&mut self, now: Instant) {
        if let Some(mut recorder) = self.recording.take() {
            recorder.finish(now);
            if !recorder.steps.is_empty() {
                self.value.steps = recorder.steps;
            }
        }
    }
}

/// Turns live key presses into timeline steps. The timeline starts at
/// the first press; a change in which console keys are held ends the
/// previous step.
pub struct Recorder {
    last: Instant,
    current: Vec<MappedKey>,
    steps: Vec<MacroStep>,
}

impl Recorder {
    fn new(now: Instant) -> Self {
        Self {
            last: now,
            current: Vec::new(),
            steps: Vec::new(),
        }
    }

    /// Close the step for the keys held until now. Nothing before the
    /// first press is recorded.
    fn close_step(&mut self, now: Instant) {
        if self.steps.is_empty() && self.current.is_empty() {
            return;
        }
        let ms = now
            .saturating_duration_since(self.last)
            .as_millis()
            .clamp(u128::from(MIN_STEP_MS), u128::from(MAX_STEP_MS)) as u32;
        self.steps.push(MacroStep {
            keys: self.current.clone(),
            hold_ms: ms,
        });
    }

    fn observe(&mut self, mapping: &Mapping, held: &input::HeldState, now: Instant) {
        let pressed: Vec<MappedKey> = MappedKey::COMBO
            .iter()
            .copied()
            .filter(|k| mapping.slot(*k).iter().any(|p| held.is_active(p)))
            .collect();
        if pressed == self.current {
            return;
        }
        self.close_step(now);
        self.current = pressed;
        self.last = now;
    }

    fn finish(&mut self, now: Instant) {
        if !self.current.is_empty() {
            self.close_step(now);
            self.current.clear();
        }
    }
}

impl State {
    fn macro_draft(&mut self) -> Option<&mut MacroDraft> {
        match self.macros.as_mut()? {
            MacroView::Edit(draft) => Some(draft),
            MacroView::List | MacroView::Presets => None,
        }
    }

    /// The next key or button press is wanted as a macro trigger.
    pub(super) fn is_capturing_macro_trigger(&self) -> bool {
        matches!(&self.macros, Some(MacroView::Edit(d)) if d.capturing_trigger)
    }

    /// What the capture overlay shows while the macro editor waits for
    /// input: the prompt, and the button that ends the wait (with its
    /// icon and label). `None` when it isn't waiting.
    pub(super) fn macro_capture_prompt(&self, lang: &LanguageIdentifier) -> Option<(String, Message, Icon, String)> {
        let Some(MacroView::Edit(d)) = &self.macros else {
            return None;
        };
        if d.capturing_trigger {
            let prompt = if d.chord.is_empty() {
                t!(lang, "settings-macro-press-combo")
            } else {
                format!("{} …", input::describe_chord(lang, &d.chord))
            };
            Some((
                prompt,
                msg(MacroMessage::TriggerCancel),
                Icon::X,
                t!(lang, "save-action-cancel"),
            ))
        } else if d.recording.is_some() {
            Some((
                t!(lang, "settings-macro-recording"),
                msg(MacroMessage::RecordStop),
                Icon::Square,
                t!(lang, "settings-macro-stop"),
            ))
        } else {
            None
        }
    }

    /// The Input pane is waiting for an input: a key binding, a macro
    /// trigger, or a macro recording. The App stops feeding the gamepad
    /// to the menu focus ring meanwhile, so a pad press can only land in
    /// the capture.
    pub fn waits_for_input(&self) -> bool {
        self.capture_target.is_some() || self.is_capturing_macro_trigger() || self.is_recording_macro()
    }

    pub(super) fn is_recording_macro(&self) -> bool {
        matches!(&self.macros, Some(MacroView::Edit(d)) if d.recording.is_some())
    }

    /// Feed the held-input state to a running recording.
    pub(super) fn macro_live_input(&mut self, mapping: &Mapping) {
        if let Some(MacroView::Edit(MacroDraft {
            recording: Some(recorder),
            ..
        })) = self.macros.as_mut()
        {
            recorder.observe(mapping, &self.held, Instant::now());
        }
    }

    pub(super) fn update_macro(&mut self, msg: MacroMessage, mapping: &Mapping) -> Option<ConfigChange> {
        let now = Instant::now();
        match msg {
            MacroMessage::Noop => {}
            MacroMessage::Open => self.macros = Some(MacroView::List),
            MacroMessage::Close => self.macros = None,
            MacroMessage::Presets => self.macros = Some(MacroView::Presets),
            MacroMessage::PresetAdd(i, ja) => {
                if let Some(preset) = PRESETS.get(i) {
                    self.macros = Some(MacroView::Edit(MacroDraft::new(None, preset.to_macro(ja))));
                }
            }
            MacroMessage::Add => self.macros = Some(MacroView::Edit(MacroDraft::new(None, Macro::default()))),
            MacroMessage::Edit(i) => {
                if let Some(m) = mapping.macros.get(i) {
                    self.macros = Some(MacroView::Edit(MacroDraft::new(Some(i), m.clone())));
                }
            }
            MacroMessage::Remove(i) => return Some(ConfigChange::RemoveMacro(i)),
            MacroMessage::Back => self.macros = Some(MacroView::List),
            MacroMessage::Save => {
                let Some(MacroView::Edit(mut draft)) = self.macros.take() else {
                    return None;
                };
                draft.stop_recording(now);
                if !draft.is_valid() {
                    self.macros = Some(MacroView::Edit(draft));
                    return None;
                }
                let number = draft.index.unwrap_or(mapping.macros.len()) + 1;
                let index = draft.index;
                let mut value = draft.value;
                if value.name.trim().is_empty() {
                    value.name = format!("Macro {number}");
                }
                self.macros = Some(MacroView::List);
                return Some(ConfigChange::SaveMacro(index, value));
            }
            MacroMessage::Name(s) => {
                if let Some(d) = self.macro_draft() {
                    d.value.name = s;
                }
            }
            MacroMessage::Game(g) => {
                if let Some(d) = self.macro_draft() {
                    d.value.game = g;
                }
            }
            MacroMessage::TriggerCapture => {
                if let Some(d) = self.macro_draft() {
                    d.stop_recording(now);
                    d.capturing_trigger = true;
                    d.chord.clear();
                }
            }
            MacroMessage::TriggerPressed(p) => {
                if let Some(d) = self.macro_draft().filter(|d| d.capturing_trigger) {
                    if !d.chord.iter().any(|c| input::same_source(c, &p)) && d.chord.len() < MAX_TRIGGER_INPUTS {
                        d.chord.push(p);
                    }
                }
            }
            MacroMessage::TriggerReleased(p) => {
                if let Some(d) = self.macro_draft().filter(|d| d.capturing_trigger) {
                    if d.chord.iter().any(|c| input::same_source(c, &p)) {
                        d.value.trigger = std::mem::take(&mut d.chord);
                        d.capturing_trigger = false;
                    }
                }
            }
            MacroMessage::TriggerCancel => {
                if let Some(d) = self.macro_draft() {
                    d.capturing_trigger = false;
                    d.chord.clear();
                }
            }
            MacroMessage::TriggerClear => {
                if let Some(d) = self.macro_draft() {
                    d.value.trigger.clear();
                }
            }
            MacroMessage::StepAdd => {
                if let Some(d) = self.macro_draft() {
                    d.value.steps.push(MacroStep {
                        keys: Vec::new(),
                        hold_ms: 100,
                    });
                }
            }
            MacroMessage::StepRemove(i) => {
                if let Some(d) = self.macro_draft() {
                    if i < d.value.steps.len() {
                        d.value.steps.remove(i);
                    }
                }
            }
            MacroMessage::StepKey(i, key) => {
                if let Some(step) = self.macro_draft().and_then(|d| d.value.steps.get_mut(i)) {
                    if let Some(pos) = step.keys.iter().position(|k| *k == key) {
                        step.keys.remove(pos);
                    } else if MappedKey::COMBO.contains(&key) {
                        step.keys.push(key);
                        // Keep the console's key order so equal steps compare equal.
                        step.keys.sort_by_key(|k| MappedKey::COMBO.iter().position(|c| c == k));
                    }
                }
            }
            MacroMessage::StepHold(i, text) => {
                if let Some(step) = self.macro_draft().and_then(|d| d.value.steps.get_mut(i)) {
                    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
                    let ms = digits
                        .parse::<u64>()
                        .unwrap_or(if digits.is_empty() { 0 } else { u64::MAX });
                    step.hold_ms = ms.min(u64::from(MAX_STEP_MS)) as u32;
                }
            }
            MacroMessage::RecordStart => {
                if let Some(d) = self.macro_draft() {
                    d.capturing_trigger = false;
                    d.recording = Some(Recorder::new(now));
                }
            }
            MacroMessage::RecordStop => {
                if let Some(d) = self.macro_draft() {
                    d.stop_recording(now);
                }
            }
        }
        None
    }
}

fn msg(m: MacroMessage) -> Message {
    Message::Macro(m)
}

/// The single button in the Input pane that opens the dialog. Disabled
/// during a PvP match: the lobby already told the opponent whether this
/// side plays with macros, so they can't change mid-match.
pub(super) fn macros_button<'a>(lang: &'a LanguageIdentifier, pvp_active: bool) -> Element<'a, Message> {
    let btn = widgets::labeled_icon_button_maybe(
        Icon::Zap,
        t!(lang, "settings-input-macros"),
        (!pvp_active).then(|| msg(MacroMessage::Open)),
        STANDARD_PADDING,
        widgets::neutral,
    );
    if pvp_active {
        iced::widget::tooltip(
            btn,
            widgets::tooltip_bubble(t!(lang, "settings-macros-locked-pvp")),
            iced::widget::tooltip::Position::Top,
        )
        .gap(4)
        .into()
    } else {
        btn
    }
}

/// Face label for a key in a step's key toggles.
fn key_label(k: MappedKey) -> &'static str {
    match k {
        MappedKey::Up => "↑",
        MappedKey::Down => "↓",
        MappedKey::Left => "←",
        MappedKey::Right => "→",
        MappedKey::A => "A",
        MappedKey::B => "B",
        MappedKey::X => "X",
        MappedKey::Y => "Y",
        MappedKey::L => "L",
        MappedKey::R => "R",
        MappedKey::Start => "START",
        MappedKey::Select => "SELECT",
        MappedKey::Mic | MappedKey::SpeedUp => "",
    }
}

fn game_label(lang: &LanguageIdentifier, game: MacroGame) -> String {
    match game.label() {
        Some(name) => name.to_string(),
        None => t!(lang, "settings-macro-game-all"),
    }
}

fn seconds(ms: u64) -> String {
    format!("{:.2} s", ms as f64 / 1000.0)
}

/// The dialog layered over the Input pane, or `None` while it is
/// closed. `can_record`: recording needs the pane's own input capture,
/// which the in-session settings modal does not have.
pub(super) fn macro_modal<'a>(
    lang: &'a LanguageIdentifier,
    config: &'a config::Config,
    state: &'a State,
    can_record: bool,
) -> Option<Element<'a, Message>> {
    let panel = match state.macros.as_ref()? {
        MacroView::List => macro_list(lang, &config.input_mapping),
        MacroView::Presets => preset_list(lang),
        MacroView::Edit(draft) => macro_editor(lang, draft, can_record),
    };
    let mut card = container(panel)
        .width(Length::Fixed(CARD_WIDTH))
        .padding(16)
        .style(widgets::panel);
    // The editor scrolls its form, so it takes the height it is given,
    // up to a comfortable size, and never runs off a small window.
    if matches!(state.macros, Some(MacroView::Edit(_))) {
        card = card.height(Length::Fill).max_height(EDITOR_MAX_HEIGHT);
    }
    Some(widgets::modal_layer(
        card.into(),
        0.45,
        msg(MacroMessage::Noop),
        Some(msg(MacroMessage::Close)),
    ))
}

fn dialog_header<'a>(title: String, close: Message, close_label: String) -> Element<'a, Message> {
    row![
        text(title).size(style::TEXT_HEADING),
        horizontal_space(),
        widgets::icon_button(Icon::X, close_label, close, STANDARD_PADDING),
    ]
    .align_y(Alignment::Center)
    .into()
}

fn macro_list<'a>(lang: &'a LanguageIdentifier, mapping: &'a Mapping) -> Element<'a, Message> {
    let mut list = column![].spacing(8);
    if mapping.macros.is_empty() {
        list = list.push(
            text(t!(lang, "settings-macros-empty"))
                .size(TEXT_BODY)
                .style(widgets::muted_text_style),
        );
    }
    for (i, m) in mapping.macros.iter().enumerate() {
        let trigger = if m.trigger.is_empty() {
            t!(lang, "settings-macro-trigger-none")
        } else {
            input::describe_chord(lang, &m.trigger)
        };
        let summary = format!(
            "{trigger}  ·  {}  ·  {}",
            game_label(lang, m.game),
            seconds(m.duration_ms())
        );
        list = list.push(
            row![
                column![
                    text(m.name.clone()).size(TEXT_BODY),
                    text(summary).size(TEXT_CAPTION).style(widgets::muted_text_style),
                ]
                .spacing(2)
                .width(Fill),
                widgets::icon_button(
                    Icon::PencilLine,
                    t!(lang, "settings-macros-edit"),
                    msg(MacroMessage::Edit(i)),
                    STANDARD_PADDING
                ),
                widgets::icon_button(
                    Icon::Trash,
                    t!(lang, "settings-macros-remove"),
                    msg(MacroMessage::Remove(i)),
                    STANDARD_PADDING
                ),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }
    column![
        dialog_header(
            t!(lang, "settings-macros-title"),
            msg(MacroMessage::Close),
            t!(lang, "playback-close")
        ),
        container(scrollable(list).style(widgets::chunky_scrollable)).max_height(320.0),
        row![
            widgets::labeled_icon_button(
                Icon::Plus,
                t!(lang, "settings-macros-add"),
                msg(MacroMessage::Add),
                STANDARD_PADDING,
                widgets::primary_button,
            ),
            widgets::labeled_icon_button(
                Icon::ListPlus,
                t!(lang, "settings-macros-presets"),
                msg(MacroMessage::Presets),
                STANDARD_PADDING,
                widgets::neutral,
            ),
        ]
        .spacing(8),
    ]
    .spacing(12)
    .into()
}

/// The ready-made macros. Picking one opens it in the editor, where the
/// trigger still has to be chosen.
fn preset_list<'a>(lang: &'a LanguageIdentifier) -> Element<'a, Message> {
    let ja = lang.language.as_str() == "ja";
    let mut list = column![].spacing(8);
    for (i, preset) in PRESETS.iter().enumerate() {
        let detail = format!("{}  ·  {}", game_label(lang, preset.game), preset.describe());
        list = list.push(
            row![
                column![
                    text(preset.display_name(ja)).size(TEXT_BODY),
                    text(detail).size(TEXT_CAPTION).style(widgets::muted_text_style),
                ]
                .spacing(2)
                .width(Fill),
                widgets::icon_button(
                    Icon::Plus,
                    t!(lang, "settings-macros-add"),
                    msg(MacroMessage::PresetAdd(i, ja)),
                    STANDARD_PADDING
                ),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }
    column![
        dialog_header(
            t!(lang, "settings-macros-presets"),
            msg(MacroMessage::Back),
            t!(lang, "save-action-cancel")
        ),
        text(t!(lang, "settings-macros-presets-hint"))
            .size(TEXT_CAPTION)
            .style(widgets::muted_text_style),
        container(scrollable(list).style(widgets::chunky_scrollable)).max_height(340.0),
    ]
    .spacing(12)
    .into()
}

fn macro_editor<'a>(lang: &'a LanguageIdentifier, draft: &'a MacroDraft, can_record: bool) -> Element<'a, Message> {
    let title = if draft.index.is_some() {
        t!(lang, "settings-macros-edit")
    } else {
        t!(lang, "settings-macros-add")
    };

    let name = option_row::<Message>(
        t!(lang, "settings-macro-name"),
        row![
            text_input("", &draft.value.name)
                .on_input(|s| msg(MacroMessage::Name(s)))
                .padding(STANDARD_PADDING)
                .width(Length::Fixed(240.0))
                .style(widgets::chunky_text_input),
            pad_button(lang, PadTarget::MacroName, &draft.value.name, STANDARD_PADDING),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );

    let trigger_ctrl: Element<'a, Message> = if draft.capturing_trigger {
        // Shows the combination as it is built; letting go of a key
        // finishes it.
        let prompt = if draft.chord.is_empty() {
            t!(lang, "settings-macro-press-combo")
        } else {
            format!("{} …", input::describe_chord(lang, &draft.chord))
        };
        row![
            text(prompt).size(TEXT_BODY).style(widgets::primary_text_style),
            widgets::icon_button(
                Icon::X,
                t!(lang, "save-action-cancel"),
                msg(MacroMessage::TriggerCancel),
                STANDARD_PADDING
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
    } else {
        let mut r = row![].spacing(8).align_y(Alignment::Center);
        r = match draft.value.trigger.as_slice() {
            [] => r.push(
                text(t!(lang, "settings-macro-trigger-none"))
                    .size(TEXT_BODY)
                    .style(widgets::muted_text_style),
            ),
            chord => r.push(text(input::describe_chord(lang, chord)).size(TEXT_BODY)),
        };
        r = r.push(widgets::icon_button(
            Icon::Keyboard,
            t!(lang, "settings-macro-trigger-set"),
            msg(MacroMessage::TriggerCapture),
            STANDARD_PADDING,
        ));
        if !draft.value.trigger.is_empty() {
            r = r.push(widgets::icon_button(
                Icon::X,
                t!(lang, "settings-macro-trigger-clear"),
                msg(MacroMessage::TriggerClear),
                STANDARD_PADDING,
            ));
        }
        r.into()
    };
    let trigger = option_row::<Message>(t!(lang, "settings-macro-trigger"), trigger_ctrl);

    let games: Vec<Choice<MacroGame>> = MacroGame::ALL
        .iter()
        .map(|g| Choice::new(*g, game_label(lang, *g)))
        .collect();
    let selected = games.iter().find(|c| c.value == draft.value.game).cloned();
    let game = option_row::<Message>(
        t!(lang, "settings-macro-game"),
        widgets::focus_picker(games, selected, |c: Choice<MacroGame>| msg(MacroMessage::Game(c.value))),
    );

    // Timeline: one row per step, each holding some console keys for a
    // while. No keys is a pause.
    let recording = draft.recording.is_some();
    let record_btn: Element<'a, Message> = if recording {
        widgets::labeled_icon_button(
            Icon::Square,
            t!(lang, "settings-macro-stop"),
            msg(MacroMessage::RecordStop),
            STANDARD_PADDING,
            widgets::danger_button,
        )
    } else if can_record {
        widgets::labeled_icon_button(
            Icon::Circle,
            t!(lang, "settings-macro-record"),
            msg(MacroMessage::RecordStart),
            STANDARD_PADDING,
            widgets::neutral,
        )
    } else {
        Space::new().into()
    };
    let timeline_header = row![
        text(t!(lang, "settings-macro-timeline")).size(TEXT_BODY),
        horizontal_space(),
        record_btn,
        widgets::labeled_icon_button(
            Icon::Plus,
            t!(lang, "settings-macro-step-add"),
            msg(MacroMessage::StepAdd),
            STANDARD_PADDING,
            widgets::neutral,
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut steps = column![].spacing(10);
    if recording {
        steps = steps.push(
            text(t!(lang, "settings-macro-recording"))
                .size(TEXT_BODY)
                .style(widgets::primary_text_style),
        );
    } else if draft.value.steps.is_empty() {
        steps = steps.push(
            text(t!(lang, "settings-macro-no-steps"))
                .size(TEXT_BODY)
                .style(widgets::muted_text_style),
        );
    }
    for (i, step) in draft.value.steps.iter().enumerate() {
        let mut keys = row![].spacing(4);
        for k in MappedKey::COMBO {
            keys = keys.push(
                button(text(key_label(k)).size(TEXT_CAPTION))
                    .padding([2, 6])
                    .style(widgets::pill_tab_style(step.keys.contains(&k)))
                    .on_press(msg(MacroMessage::StepKey(i, k))),
            );
        }
        steps = steps.push(
            column![
                row![
                    text(format!("#{}", i + 1))
                        .size(TEXT_CAPTION)
                        .style(widgets::muted_text_style),
                    horizontal_space(),
                    text_input("", &step.hold_ms.to_string())
                        .on_input(move |s| msg(MacroMessage::StepHold(i, s)))
                        .padding([4, 8])
                        .width(Length::Fixed(84.0))
                        .style(widgets::chunky_text_input),
                    pad_button(lang, PadTarget::HoldMs(i), &step.hold_ms.to_string(), [4.0, 8.0]),
                    if step.hold_ms < MIN_STEP_MS {
                        text(format!("≥ {MIN_STEP_MS} ms"))
                            .size(TEXT_CAPTION)
                            .style(|theme: &iced::Theme| iced::widget::text::Style {
                                color: Some(theme.palette().danger),
                            })
                    } else {
                        text("ms").size(TEXT_CAPTION)
                    },
                    widgets::icon_button(
                        Icon::X,
                        t!(lang, "settings-macro-step-remove"),
                        msg(MacroMessage::StepRemove(i)),
                        [4.0, 8.0]
                    ),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                keys.wrap(),
            ]
            .spacing(4),
        );
    }
    let total = text(format!(
        "{} {}",
        t!(lang, "settings-macro-total"),
        seconds(draft.value.duration_ms())
    ))
    .size(TEXT_CAPTION)
    .style(widgets::muted_text_style);

    let valid = draft.is_valid();
    let save = widgets::labeled_icon_button_maybe(
        Icon::Check,
        t!(lang, "settings-macro-save"),
        valid.then(|| msg(MacroMessage::Save)),
        STANDARD_PADDING,
        widgets::primary_button,
    );
    // Cancel and Save sit in the header, on the right, so they stay on
    // screen however small the window is; the form below scrolls.
    let header = row![
        text(title).size(style::TEXT_HEADING),
        horizontal_space(),
        widgets::labeled_icon_button(
            Icon::X,
            t!(lang, "save-action-cancel"),
            msg(MacroMessage::Back),
            STANDARD_PADDING,
            widgets::neutral,
        ),
        save,
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let mut head = column![header].spacing(4);
    if !valid {
        head = head.push(
            text(t!(lang, "settings-macro-invalid"))
                .size(TEXT_CAPTION)
                .style(widgets::muted_text_style),
        );
    }

    let form = column![name, trigger, game, timeline_header, steps, total]
        .spacing(10)
        // Room for the scrollbar beside the content.
        .padding(iced::Padding {
            right: 12.0,
            ..Default::default()
        });

    column![
        head,
        scrollable(form).style(widgets::chunky_scrollable).height(Length::Fill),
    ]
    .spacing(12)
    .into()
}
