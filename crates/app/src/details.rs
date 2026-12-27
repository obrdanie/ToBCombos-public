//! Turns a word's data into text.

use tob_core::{Kind, Unit};

pub fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Tower => "Tower",
        Kind::Harvester => "Harvester",
        Kind::Mod => "Mod",
    }
}

/// Name and value of every field this word has. The word and its kind are left out.
pub fn details(unit: &Unit) -> Vec<(String, String)> {
    let mut lines = vec![
        ("Scrabble score".to_owned(), unit.scrabble.to_string()),
        ("Budget".to_owned(), unit.budget.to_string()),
    ];
    let numbers = [
        ("Damage", unit.damage),
        ("Range", unit.range),
        ("Attack interval", unit.attack_interval),
        ("Health", unit.health),
        ("Armor", unit.armor),
        ("Harvest amount", unit.harvest_amount),
        ("Harvest interval", unit.harvest_interval),
        ("Harvest range", unit.harvest_range),
        ("Harvest types", unit.harvest_types.map(f64::from)),
    ];
    for (name, value) in numbers {
        if let Some(value) = value {
            lines.push((name.to_owned(), value.to_string()));
        }
    }
    if let Some(targeting) = &unit.targeting {
        lines.push(("Targeting".to_owned(), targeting.clone()));
    }
    if !unit.harvest_resources.is_empty() {
        lines.push(("Resources".to_owned(), unit.harvest_resources.join(", ")));
    }
    for special in &unit.specials {
        lines.push((readable(&special.name), special.value.to_string()));
    }
    for delta in &unit.deltas {
        // The operation stays in the game's own words: add, mult or grant.
        lines.push((
            readable(&delta.stat),
            format!("{} {}", delta.op, delta.value),
        ));
    }
    lines
}

/// `dmg_buff_aura` becomes `Dmg buff aura`.
fn readable(name: &str) -> String {
    let mut text = name.replace('_', " ");
    if let Some(first) = text.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::LIST;

    fn lines(word: &str) -> Vec<(String, String)> {
        let found = LIST.words().iter().find(|w| w.unit.word == word);
        details(&found.expect("the word should exist").unit)
    }

    fn expect(word: &str, expected: &[(&str, &str)]) {
        let lines = lines(word);
        let lines: Vec<_> = lines.iter().map(|(n, v)| (&**n, &**v)).collect();
        assert_eq!(lines, expected);
    }

    #[test]
    fn only_fields_the_word_has() {
        expect(
            "its",
            &[
                ("Scrabble score", "3"),
                ("Budget", "9.5"),
                ("Damage", "14.1"),
                ("Range", "4"),
                ("Attack interval", "1"),
                ("Health", "60"),
                ("Armor", "1"),
                ("Targeting", "nearest"),
            ],
        );
        expect(
            "are",
            &[
                ("Scrabble score", "3"),
                ("Budget", "9.5"),
                ("Harvest speed", "add 0.19"),
            ],
        );
    }

    #[test]
    fn harvesters_list_resources_and_specials() {
        expect(
            "you",
            &[
                ("Scrabble score", "6"),
                ("Budget", "18.9"),
                ("Health", "120"),
                ("Harvest amount", "2"),
                ("Harvest interval", "3.2"),
                ("Harvest range", "3"),
                ("Harvest types", "1"),
                ("Resources", "ore"),
                ("Harvest aura", "4.25"),
            ],
        );
    }
}
