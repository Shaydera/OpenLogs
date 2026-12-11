use openlogs_parser::{CombatantInfo, CombatantStats, TalentPick, Timestamp};

/// A player's stats, gear and talents as one `COMBATANT_INFO` line logged them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setup {
    /// When the line was logged, ms from the fight's start (negative: before it).
    pub logged_ms: i32,
    /// The log's wall-clock timestamp of the line.
    pub logged_at: Timestamp,
    pub stats: Option<CombatantStats>,
    pub gear: Vec<GearItem>,
    pub talents: Vec<TalentPick>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GearItem {
    /// Position in the logged list, from 0.
    pub position: u8,
    pub item_id: u32,
    pub item_level: u32,
    /// The permanent, temporary and third enchant as logged; 0 for none.
    pub enchants: [u32; 3],
    /// `(gem item, gem item level)` pairs.
    pub gems: Vec<(u32, u32)>,
}

impl Setup {
    pub(crate) fn of(info: &CombatantInfo<'_>, logged_ms: i32, logged_at: Timestamp) -> Self {
        Self {
            logged_ms,
            logged_at,
            stats: info.stats,
            gear: info
                .gear()
                .map(|slot| GearItem {
                    position: slot.position,
                    item_id: slot.item_id,
                    item_level: slot.item_level,
                    enchants: slot.enchants,
                    gems: slot.gems().collect(),
                })
                .collect(),
            talents: info.talent_picks().collect(),
        }
    }
}
