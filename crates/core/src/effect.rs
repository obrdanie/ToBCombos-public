//! What words do, apart from plain numbers such as damage and range.

use serde::de::IntoDeserializer;
use serde::de::value::{Error, StrDeserializer};
use serde::{Deserialize, Serialize};

use crate::{Kind, Unit};

/// An ability of a tower or harvester, or something a mod changes. The names are the game's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    ArmorBuffAura,
    ArmorShred,
    BurnAura,
    Chain,
    Crit,
    DmgBuffAura,
    FirerateBuffAura,
    HealAura,
    Knockback,
    Multishot,
    Pierce,
    Poison,
    Slow,
    SlowAura,
    Splash,
    Stun,
    HarvestAura,
    MultiHarvest,
    Armor,
    AttackSpeed,
    Damage,
    HarvestAmount,
    HarvestSpeed,
    Range,
    Toughness,
}

impl Effect {
    /// The abilities of towers, those of harvesters, and then the stats that only mods change.
    pub const ALL: [Self; 25] = [
        Self::ArmorBuffAura,
        Self::ArmorShred,
        Self::BurnAura,
        Self::Chain,
        Self::Crit,
        Self::DmgBuffAura,
        Self::FirerateBuffAura,
        Self::HealAura,
        Self::Knockback,
        Self::Multishot,
        Self::Pierce,
        Self::Poison,
        Self::Slow,
        Self::SlowAura,
        Self::Splash,
        Self::Stun,
        Self::HarvestAura,
        Self::MultiHarvest,
        Self::Armor,
        Self::AttackSpeed,
        Self::Damage,
        Self::HarvestAmount,
        Self::HarvestSpeed,
        Self::Range,
        Self::Toughness,
    ];

    /// `None` for a name that is not known, which a game update could bring.
    pub fn from_name(name: &str) -> Option<Self> {
        let name: StrDeserializer<Error> = name.into_deserializer();
        Self::deserialize(name).ok()
    }

    /// Whether words of this kind can have it.
    pub fn is_for(self, kind: Kind) -> bool {
        match self {
            Self::HarvestAura | Self::MultiHarvest => kind != Kind::Tower,
            Self::Armor
            | Self::AttackSpeed
            | Self::Damage
            | Self::HarvestAmount
            | Self::HarvestSpeed
            | Self::Range
            | Self::Toughness => kind == Kind::Mod,
            _ => kind != Kind::Harvester,
        }
    }
}

/// Any number of effects, as one bit each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EffectSet(u32);

impl EffectSet {
    pub(crate) fn of(unit: &Unit) -> Self {
        let specials = unit.specials.iter().map(|special| &special.name);
        let deltas = unit.deltas.iter().map(|delta| &delta.stat);
        let names = specials.chain(deltas);
        names.filter_map(|name| Effect::from_name(name)).collect()
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// True if at least one effect is in both.
    pub fn overlaps(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
}

impl FromIterator<Effect> for EffectSet {
    fn from_iter<T: IntoIterator<Item = Effect>>(effects: T) -> Self {
        let effects = effects.into_iter();
        Self(effects.fold(0, |set, effect| set | (1 << effect as u32)))
    }
}

/// What a harvester gathers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Resource {
    Wood,
    Ore,
    Crystal,
}

impl Resource {
    pub const ALL: [Self; 3] = [Self::Wood, Self::Ore, Self::Crystal];

    /// The game's name for it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Wood => "wood",
            Self::Ore => "ore",
            Self::Crystal => "crystal",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_the_games_own() {
        assert_eq!(
            Effect::from_name("firerate_buff_aura"),
            Some(Effect::FirerateBuffAura)
        );
        assert_eq!(Effect::from_name("something_new"), None);
    }

    #[test]
    fn every_effect_has_its_own_bit() {
        for (index, a) in Effect::ALL.into_iter().enumerate() {
            for (other, b) in Effect::ALL.into_iter().enumerate() {
                let (a, b): (EffectSet, EffectSet) =
                    ([a].into_iter().collect(), [b].into_iter().collect());
                assert_eq!(a.overlaps(b), index == other);
            }
        }
        assert!(EffectSet::default().is_empty());
    }
}
