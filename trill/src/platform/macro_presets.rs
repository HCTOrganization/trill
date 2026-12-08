//! Ready-made macros for the chip command codes listed on
//! <https://www.therockmanexezone.com/wiki/Command_Codes>.
//!
//! A command code is entered while the chip is being used: press the chip
//! key, keep holding it, and input the directions and buttons in order.
//! Each preset therefore holds A for the whole sequence. Codes that depend on the
//! timing of an attack on screen (Delta Ray, Timing Guard, navi chip
//! tricks) are left out, since a fixed timeline cannot hit them.

use super::input::{Macro, MacroGame, MacroStep, MappedKey};

use MappedKey::{Down as D, Left as L, Right as R, Up as U, B};

/// The key that uses a chip, held for the whole code.
const CHIP_KEY: MappedKey = MappedKey::A;

/// How long each input is held. About four frames, long enough that
/// the game sees it even if the macro timer is a frame late.
const INPUT_MS: u32 = 70;
/// Pause between two identical consecutive inputs, so the second is a
/// new press.
const GAP_MS: u32 = 40;

/// One command code.
pub struct Preset {
    /// Chip name and effect, as the English games name them.
    pub name: &'static str,
    /// The same in Japanese, as the Japanese games name them.
    pub name_ja: &'static str,
    /// The game scope the macro is created with. Codes shared by
    /// several games use [`MacroGame::All`]; the chip simply doesn't
    /// exist in the others.
    pub game: MacroGame,
    /// The inputs in order. A diagonal is both of its directions.
    pub inputs: &'static [&'static [MappedKey]],
}

impl Preset {
    /// The name in the UI language: Japanese when `ja`, else English.
    pub fn display_name(&self, ja: bool) -> &'static str {
        if ja {
            self.name_ja
        } else {
            self.name
        }
    }

    /// The macro for this code, without a trigger (the user picks one),
    /// named in Japanese when `ja`.
    pub fn to_macro(&self, ja: bool) -> Macro {
        let held = |extra: &[MappedKey]| {
            let mut keys = vec![CHIP_KEY];
            keys.extend_from_slice(extra);
            keys
        };
        // First the press that uses the chip, then the code with the
        // chip key still held.
        let mut steps = vec![MacroStep {
            keys: held(&[]),
            hold_ms: INPUT_MS,
        }];
        let mut previous: Option<&[MappedKey]> = None;
        for input in self.inputs {
            if previous == Some(*input) {
                steps.push(MacroStep {
                    keys: held(&[]),
                    hold_ms: GAP_MS,
                });
            }
            steps.push(MacroStep {
                keys: held(input),
                hold_ms: INPUT_MS,
            });
            previous = Some(*input);
        }
        Macro {
            name: self.display_name(ja).to_string(),
            trigger: Vec::new(),
            game: self.game,
            steps,
        }
    }

    /// The code as arrows and button names, e.g. `↓ ↘ →`.
    pub fn describe(&self) -> String {
        self.inputs
            .iter()
            .map(|keys| match keys {
                [D] => "↓",
                [U] => "↑",
                [L] => "←",
                [R] => "→",
                [D, R] => "↘",
                [D, L] => "↙",
                [B] => "B",
                _ => "?",
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}

const LONG_SWORD: &[&[MappedKey]] = &[&[D], &[D, R], &[R]];
const WIDE_SWORD: &[&[MappedKey]] = &[&[U], &[R], &[D]];
const FIGHTER_SWORD: &[&[MappedKey]] = &[&[L], &[D, L], &[D], &[D, R], &[R]];
const LIFE_SWORD: &[&[MappedKey]] = &[&[D], &[L], &[U], &[R], &[D]];
const SONIC_BOOM: &[&[MappedKey]] = &[&[L], &[B], &[R], &[B]];

pub const PRESETS: &[Preset] = &[
    // EXE2: the fists.
    Preset {
        name: "BrnzFist: ShootingFist",
        name_ja: "ブロンズフィスト：前方にパンチ",
        game: MacroGame::Exe2,
        inputs: &[&[D], &[D, R], &[R]],
    },
    Preset {
        name: "SilvFist: ShootingFist x3 rows",
        name_ja: "シルバーフィスト：縦3列にパンチ",
        game: MacroGame::Exe2,
        inputs: &[&[R], &[L], &[D, L], &[D], &[D, R], &[R]],
    },
    Preset {
        name: "GoldFist: 3 ShootingFist x3 rows",
        name_ja: "ゴールドフィスト：縦3列に3発ずつパンチ",
        game: MacroGame::Exe2,
        inputs: &[&[B], &[D], &[D, R], &[R], &[B]],
    },
    // EXE3: the Guts chips.
    Preset {
        name: "GutPunch: Punch Shot",
        name_ja: "ガッツパンチ：パンチを飛ばす",
        game: MacroGame::Exe3,
        inputs: &[&[D], &[D, R], &[R]],
    },
    Preset {
        name: "GutStrgt: 3 Punch Shots",
        name_ja: "ガッツストレート：パンチを3つ飛ばす",
        game: MacroGame::Exe3,
        inputs: &[&[B], &[B], &[D], &[L], &[R], &[B]],
    },
    Preset {
        name: "GutImpct: MegaManWildDance",
        name_ja: "ガッツインパクト：5連撃",
        game: MacroGame::Exe3,
        inputs: &[&[L], &[B], &[D], &[B], &[D], &[B]],
    },
    Preset {
        name: "VarSwrd: ElementSonic",
        name_ja: "バリアブルソード：エレメントソニック",
        game: MacroGame::Exe3,
        inputs: &[&[B], &[B], &[L], &[D], &[U]],
    },
    // EXE2 to EXE6: VarSwrd.
    Preset {
        name: "VarSwrd: LongSword",
        name_ja: "バリアブルソード：ロングソード",
        game: MacroGame::All,
        inputs: LONG_SWORD,
    },
    Preset {
        name: "VarSwrd: WideSword",
        name_ja: "バリアブルソード：ワイドソード",
        game: MacroGame::All,
        inputs: WIDE_SWORD,
    },
    Preset {
        name: "VarSwrd: FighterSword",
        name_ja: "バリアブルソード：ファイターソード",
        game: MacroGame::All,
        inputs: FIGHTER_SWORD,
    },
    Preset {
        name: "VarSwrd: LifeSword",
        name_ja: "バリアブルソード：ドリームソード",
        game: MacroGame::All,
        inputs: LIFE_SWORD,
    },
    Preset {
        name: "VarSwrd: SonicBoom",
        name_ja: "バリアブルソード：ソニックブーム",
        game: MacroGame::All,
        inputs: SONIC_BOOM,
    },
    // EXE4 to EXE6: NeoVari.
    Preset {
        name: "NeoVari: CrossSword",
        name_ja: "ネオバリアブル：クロスソード",
        game: MacroGame::All,
        inputs: &[&[D], &[R], &[U]],
    },
    Preset {
        name: "NeoVari: SuperSonic",
        name_ja: "ネオバリアブル：スーパーソニック",
        game: MacroGame::All,
        inputs: &[&[L], &[R], &[L], &[B]],
    },
    Preset {
        name: "NeoVari: DoubleDream",
        name_ja: "ネオバリアブル：ダブルドリーム",
        game: MacroGame::All,
        inputs: &[&[U], &[B], &[D], &[B], &[U], &[B]],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_is_playable_and_describable() {
        for p in PRESETS {
            let m = p.to_macro(false);
            assert!(m.trigger.is_empty());
            assert!(m.steps.len() > p.inputs.len(), "{}", p.name);
            assert!(m.steps.iter().all(|s| s.keys.contains(&CHIP_KEY)), "{}", p.name);
            assert!(!p.describe().contains('?'), "{}", p.name);
        }
    }

    #[test]
    fn names_follow_the_language() {
        let p = &PRESETS[7];
        assert_eq!(p.to_macro(false).name, "VarSwrd: LongSword");
        assert_eq!(p.to_macro(true).name, "バリアブルソード：ロングソード");
    }

    #[test]
    fn repeated_input_gets_a_gap() {
        let p = PRESETS.iter().find(|p| p.name.starts_with("GutStrgt")).unwrap();
        let steps = p.to_macro(true).steps;
        // use-chip press, B, gap, B, D, L, R, B
        assert_eq!(steps.len(), 8);
        assert_eq!(steps[3].keys, vec![MappedKey::A]);
        assert_eq!(steps[3].hold_ms, GAP_MS);
    }
}
