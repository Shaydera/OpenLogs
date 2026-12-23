use std::collections::BTreeSet;

use openlogs_gamedata::RAID_ROOMS;

#[test]
fn every_encounter_has_one_room() {
    let encounters: Vec<u32> = RAID_ROOMS
        .iter()
        .flat_map(|room| room.encounters)
        .copied()
        .collect();

    let unique: BTreeSet<u32> = encounters.iter().copied().collect();
    assert_eq!(unique.len(), encounters.len());
}
