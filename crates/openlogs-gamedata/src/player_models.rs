//! The figure the 3D view shows for the players of each class. The log says neither race nor armour,
//! so these are ready-made characters of the retail game in armour known from their class.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerModel {
    pub class: u32,
    pub display: u32,
}

const fn player(class: u32, display: u32) -> PlayerModel {
    PlayerModel { class, display }
}

pub const PLAYER_MODELS: &[PlayerModel] = &[
    // Human warrior
    player(1, 121_463),
    // Human paladin
    player(2, 121_492),
    // Dwarf hunter
    player(3, 121_516),
    // Undead rogue
    player(4, 48_007),
    // Night Elf priest
    player(5, 121_508),
    // Human death knight
    player(6, 74_256),
    // Tauren shaman
    player(7, 121_504),
    // Undead mage
    player(8, 121_502),
    // Undead warlock
    player(9, 91_978),
    // Human monk
    player(10, 74_247),
    // Night Elf druid
    player(11, 121_523),
    // Night Elf demon hunter
    player(12, 74_250),
    // Dracthyr evoker
    player(13, 117_807),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::specs::classes;

    #[test]
    fn every_class_has_one_figure() {
        let mut listed: Vec<u32> = PLAYER_MODELS.iter().map(|model| model.class).collect();
        let mut known: Vec<u32> = classes().iter().map(|class| class.id).collect();
        listed.sort_unstable();
        known.sort_unstable();

        assert_eq!(listed, known);
    }
}
