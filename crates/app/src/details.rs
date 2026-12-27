//! Turns a word's data into text.

use tob_core::{Effect, Kind, Resource, Unit};

use crate::query::Filters;

pub fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Tower => "Tower",
        Kind::Harvester => "Harvester",
        Kind::Mod => "Mod",
    }
}

/// Name and value of every number this word has. The word, its kind and its effects are left out.
pub fn details(unit: &Unit) -> Vec<(&'static str, String)> {
    let mut lines = vec![
        ("Scrabble score", unit.scrabble.to_string()),
        ("Budget", unit.budget.to_string()),
    ];
    let two_decimals = |value: f64| (value * 100.0).round() / 100.0;
    let numbers = [
        ("Damage", unit.damage),
        (
            "Damage per second",
            unit.damage_per_second().map(two_decimals),
        ),
        ("Range", unit.range),
        ("Attack interval", unit.attack_interval),
        ("Health", unit.health),
        ("Armor", unit.armor),
        ("Harvest amount", unit.harvest_amount),
        ("Harvest interval", unit.harvest_interval),
        ("Harvest rate", unit.harvest_rate().map(two_decimals)),
        ("Harvest range", unit.harvest_range),
    ];
    for (name, value) in numbers {
        if let Some(value) = value {
            lines.push((name, value.to_string()));
        }
    }
    if let Some(targeting) = &unit.targeting {
        lines.push(("Targeting", targeting.clone()));
    }
    lines
}

/// Something that words can be filtered by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trait {
    Resource(Resource),
    Effect(Effect),
}

/// One thing that a word does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Does {
    /// Such as `knockback`.
    pub short: String,
    /// Such as `Gives knockback (85.73)`.
    pub full: String,
    /// `None` if the game's files have a name that this app does not know.
    pub filter: Option<Trait>,
}

/// Everything a word does, in the order of the game's files, with a harvester's resources first.
pub fn effects(unit: &Unit) -> Vec<Does> {
    let mut list = Vec::new();
    for name in &unit.harvest_resources {
        let mut known = Resource::ALL.into_iter();
        list.push(Does {
            short: name.clone(),
            full: format!("Harvests {name}"),
            filter: known.find(|r| r.name() == name).map(Trait::Resource),
        });
    }
    for special in &unit.specials {
        let (short, filter) = effect(&special.name);
        list.push(Does {
            full: format!("Has {short} ({})", special.value),
            short,
            filter,
        });
    }
    for delta in &unit.deltas {
        let (short, filter) = effect(&delta.stat);
        let value = delta.value;
        let full = match delta.op.as_str() {
            "add" => format!("{value:+} {short}"),
            "mult" => format!("×{value} {short}"),
            "grant" => format!("Gives {short} ({value})"),
            other => format!("{short}: {other} {value}"),
        };
        list.push(Does {
            short,
            full,
            filter,
        });
    }
    list
}

/// What a word does in a few letters, and how many other things it does. What the filters ask for
/// goes before the rest.
pub fn summary(unit: &Unit, filters: &Filters) -> Option<(String, usize)> {
    let mut list = effects(unit);
    let asked = |does: &Does| match does.filter {
        Some(Trait::Resource(resource)) => filters.resources_in_use().contains(&resource),
        Some(Trait::Effect(effect)) => filters.effects_in_use().any(|other| other == effect),
        None => false,
    };
    let first = list.iter().position(asked).unwrap_or(0);
    let others = list.len().checked_sub(1)?;
    Some((list.swap_remove(first).short, others))
}

fn effect(name: &str) -> (String, Option<Trait>) {
    match Effect::from_name(name) {
        Some(effect) => (effect_name(effect).to_owned(), Some(Trait::Effect(effect))),
        None => (name.replace('_', " "), None),
    }
}

pub fn effect_name(effect: Effect) -> &'static str {
    match effect {
        Effect::ArmorBuffAura => "armor aura",
        Effect::ArmorShred => "armor shred",
        Effect::BurnAura => "burn aura",
        Effect::Chain => "chain",
        Effect::Crit => "crit",
        Effect::DmgBuffAura => "damage aura",
        Effect::FirerateBuffAura => "fire rate aura",
        Effect::HealAura => "heal aura",
        Effect::Knockback => "knockback",
        Effect::Multishot => "multishot",
        Effect::Pierce => "pierce",
        Effect::Poison => "poison",
        Effect::Slow => "slow",
        Effect::SlowAura => "slow aura",
        Effect::Splash => "splash",
        Effect::Stun => "stun",
        Effect::HarvestAura => "harvest aura",
        Effect::MultiHarvest => "multi-harvest",
        Effect::Armor => "armor",
        Effect::AttackSpeed => "attack speed",
        Effect::Damage => "damage",
        Effect::HarvestAmount => "harvest amount",
        Effect::HarvestSpeed => "harvest speed",
        Effect::Range => "range",
        Effect::Toughness => "toughness",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::LIST;

    fn unit(word: &str) -> &'static Unit {
        let found = LIST.words().iter().find(|w| w.unit.word == word);
        &found.expect("the word should exist").unit
    }

    fn expect(word: &str, expected: &[(&str, &str)]) {
        let lines = details(unit(word));
        let lines: Vec<_> = lines.iter().map(|(n, v)| (*n, &**v)).collect();
        assert_eq!(lines, expected);
    }

    fn full(word: &str) -> Vec<String> {
        effects(unit(word)).into_iter().map(|d| d.full).collect()
    }

    #[test]
    fn only_numbers_the_word_has() {
        expect(
            "its",
            &[
                ("Scrabble score", "3"),
                ("Budget", "9.5"),
                ("Damage", "14.1"),
                ("Damage per second", "14.1"),
                ("Range", "4"),
                ("Attack interval", "1"),
                ("Health", "60"),
                ("Armor", "1"),
                ("Targeting", "nearest"),
            ],
        );
        expect("are", &[("Scrabble score", "3"), ("Budget", "9.5")]);
        expect(
            "you",
            &[
                ("Scrabble score", "6"),
                ("Budget", "18.9"),
                ("Health", "120"),
                ("Harvest amount", "2"),
                ("Harvest interval", "3.2"),
                ("Harvest rate", "0.63"),
                ("Harvest range", "3"),
            ],
        );
    }

    #[test]
    fn effects_are_in_plain_words() {
        assert_eq!(full("are"), ["+0.19 harvest speed"]);
        assert_eq!(full("was"), ["Gives slow (47.25)"]);
        assert_eq!(full("retread")[0], "×1.196 armor");
        assert_eq!(full("you"), ["Harvests ore", "Has harvest aura (4.25)"]);
        assert!(full("its").is_empty());
    }

    #[test]
    fn every_effect_in_the_word_files_has_a_plain_wording() {
        let mut seen = std::collections::HashSet::new();
        for word in LIST.words() {
            for does in effects(&word.unit) {
                let Some(filter) = does.filter else {
                    panic!("{}: {does:?} is not known", word.unit.word);
                };
                if let Trait::Effect(effect) = filter {
                    assert!(
                        effect.is_for(word.unit.kind),
                        "{}: {does:?}",
                        word.unit.word
                    );
                    seen.insert((effect, word.unit.kind));
                }
                assert!(!does.full.contains('_') && !does.short.contains('_'));
            }
            for delta in &word.unit.deltas {
                assert!(["add", "mult", "grant"].contains(&&*delta.op), "{delta:?}");
            }
        }
        // 16 for towers, 2 for harvesters and 25 for mods.
        assert_eq!(seen.len(), 43);
    }

    #[test]
    fn the_summary_puts_what_was_asked_for_first() {
        let you = unit("you");
        let mut filters = Filters::default();
        assert_eq!(summary(you, &filters), Some(("ore".to_owned(), 1)));
        filters.effects.push(Effect::HarvestAura);
        assert_eq!(summary(you, &filters), Some(("harvest aura".to_owned(), 1)));
        assert_eq!(summary(unit("its"), &filters), None);
    }
}
