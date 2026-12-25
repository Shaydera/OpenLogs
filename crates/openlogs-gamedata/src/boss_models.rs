//! The bosses the 3D view shows as their models. Forever has no public table that says how its
//! creatures look, so their displays and sizes come from what the game sends for each creature.

use crate::raid_rooms::RaidGame;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BossModel {
    /// The creature ID in the log.
    pub creature: u32,
    pub game: RaidGame,
    pub display: u32,
    /// On top of the display's own scale.
    pub scale: f32,
}

const fn retail(creature: u32, display: u32) -> BossModel {
    BossModel {
        creature,
        game: RaidGame::Retail,
        display,
        scale: 1.0,
    }
}

const fn forever(creature: u32, display: u32, scale: f32) -> BossModel {
    BossModel {
        creature,
        game: RaidGame::Forever,
        display,
        scale,
    }
}

pub const BOSS_MODELS: &[BossModel] = &[
    // Nek'zali the Soulcoiler
    retail(259_927, 142_077),
    // Sszorak
    retail(257_347, 142_788),
    // Ithraz
    retail(257_368, 141_309),
    // Vexhul
    retail(257_361, 140_993),
    // Vashnik
    retail(259_181, 141_675),
    // Blood of Ula'tek
    retail(258_558, 143_436),
    // Breath of Ula'tek
    retail(258_557, 143_437),
    // Zul'jan
    retail(257_911, 142_472),
    // Hex Lord Malacrass
    retail(259_854, 142_140),
    // Ula'tek
    retail(257_758, 140_369),
    // First Mate Nama
    retail(261_835, 142_158),
    // Trader Gebbo
    retail(261_848, 143_083),
    // Scrollsage Iku
    retail(261_843, 143_082),
    // Kith'ix
    retail(267_861, 145_178),
    // Onyxia
    forever(10_184, 8_570, 1.0),
    // Bandalar
    forever(249_790, 136_071, 2.5),
    // Old Gloomlurker
    forever(250_070, 140_148, 1.0),
    // Vaelorian
    forever(250_081, 136_165, 2.0),
    // Basaltus
    forever(250_080, 136_166, 3.0),
    // Astraea
    forever(261_790, 142_976, 5.0),
    // Stormwraith
    forever(250_071, 140_324, 1.0),
    // Sylvestris Dusksong
    forever(257_638, 140_306, 2.0),
    // Anara Chillwind
    forever(249_787, 136_065, 1.75),
    // Elder Minderel
    forever(253_861, 138_023, 1.7),
    // Huntress Aelandra
    forever(254_160, 138_055, 1.7),
    // Huntress Sylandris
    forever(254_161, 138_056, 1.7),
    // Tracker Stillwind
    forever(250_074, 136_167, 1.8),
    // Ancient of Decay
    forever(250_076, 137_771, 2.0),
    // Gharalis the Abyssal
    forever(250_075, 138_177, 5.0),
    // Kathris beside Gharalis
    forever(254_472, 136_184, 3.0),
    // Kathris the Haunted
    forever(250_077, 136_184, 2.0),
    // Baelin Ashleaf
    forever(250_084, 136_171, 1.75),
    // Mave Whisperwind
    forever(250_085, 136_170, 1.6),
    // Nythus the Dreambound
    forever(250_078, 137_726, 1.0),
    // Valdrus Blackthorne
    forever(250_079, 136_172, 2.25),
];

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn every_boss_model_is_listed_once() {
        let creatures: BTreeSet<u32> = BOSS_MODELS.iter().map(|boss| boss.creature).collect();

        assert_eq!(creatures.len(), BOSS_MODELS.len());
    }
}
