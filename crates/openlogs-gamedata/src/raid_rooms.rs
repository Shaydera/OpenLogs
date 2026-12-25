//! The boss rooms the replay shows in 3D.

/// The game whose files hold a room.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RaidGame {
    Retail,
    Forever,
}

/// Where a boss is fought, in log coordinates. Centre and floor come from the players' logged
/// places; the log has no heights, so the floor is the one those places fit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RaidRoom {
    pub encounters: &'static [u32],
    pub game: RaidGame,
    /// Instance (`Map`) ID.
    pub raid: u32,
    pub centre: [f32; 2],
    pub floor: f32,
    /// Yards shown to each side of the centre.
    pub radius: f32,
    pub map_floor: Option<MapFloor>,
    pub cover: Option<Cover>,
}

/// A prop that closes a building's opening while the raid fights on it. The game adds it where the
/// building stands, so the map files lack it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cover {
    pub prop: u32,
    pub building: u32,
}

/// The building part whose floor the 2D replay shows instead of the raid's minimap, for a room
/// below the ground.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapFloor {
    pub building: u32,
    /// Index into the building's parts.
    pub part: usize,
    /// Height above the floor and below the room's ceiling.
    pub cut_at: f32,
}

const ONYXIAS_LAIR: u32 = 249;
const HYJAL_SUMMIT: u32 = 2981;
const THE_BARROW_DEEPS: u32 = 3052;
const THE_VENOMOUS_ABYSS: u32 = 3004;
const THE_UNBINDING_OF_KITHIX: u32 = 3095;

const fn room(
    encounters: &'static [u32],
    game: RaidGame,
    raid: u32,
    centre: [f32; 2],
    floor: f32,
    radius: f32,
) -> RaidRoom {
    RaidRoom {
        encounters,
        game,
        raid,
        centre,
        floor,
        radius,
        map_floor: None,
        cover: None,
    }
}

const fn forever(
    encounters: &'static [u32],
    raid: u32,
    centre: [f32; 2],
    floor: f32,
    radius: f32,
) -> RaidRoom {
    room(encounters, RaidGame::Forever, raid, centre, floor, radius)
}

const fn retail(
    encounters: &'static [u32],
    raid: u32,
    centre: [f32; 2],
    floor: f32,
    radius: f32,
) -> RaidRoom {
    room(encounters, RaidGame::Retail, raid, centre, floor, radius)
}

const THE_ROOTSPIRE_BUILDING: u32 = 7385605;

/// The Rootspire below Hyjal Summit: Council of Thorns and Nythus the Dreambound.
const THE_ROOTSPIRE: RaidRoom = RaidRoom {
    map_floor: Some(MapFloor {
        building: THE_ROOTSPIRE_BUILDING,
        part: 0,
        cut_at: 1094.6,
    }),
    ..forever(
        &[3347, 3348],
        HYJAL_SUMMIT,
        [-5034.0, 5041.0],
        1042.0,
        110.0,
    )
};

/// Bandalar, on the ground above the Rootspire, whose stairs open only after the fight.
const THE_SEALED_ROOTSPIRE: RaidRoom = RaidRoom {
    cover: Some(Cover {
        prop: 7967607,
        building: THE_ROOTSPIRE_BUILDING,
    }),
    ..forever(&[3337], HYJAL_SUMMIT, [-5052.0, 4875.0], 1194.5, 80.0)
};

/// Gharalis the Abyssal, on a platform in the lake of the cave below Hyjal Summit.
const THE_UNDERGROVE: RaidRoom = RaidRoom {
    map_floor: Some(MapFloor {
        building: 7377922,
        part: 3,
        cut_at: 500.0,
    }),
    ..forever(&[3345], HYJAL_SUMMIT, [-4904.0, 4409.0], 447.0, 80.0)
};

pub const RAID_ROOMS: &[RaidRoom] = &[
    forever(&[1084], ONYXIAS_LAIR, [-28.0, -214.0], -86.0, 90.0),
    THE_SEALED_ROOTSPIRE,
    forever(&[3338], HYJAL_SUMMIT, [-4710.0, 4647.0], 1067.0, 80.0),
    forever(&[3339], HYJAL_SUMMIT, [-5047.0, 4170.0], 1144.0, 80.0),
    forever(&[3340], HYJAL_SUMMIT, [-5055.0, 3868.0], 1190.0, 80.0),
    forever(&[3341], HYJAL_SUMMIT, [-5316.0, 5010.0], 1252.0, 80.0),
    forever(&[3342], HYJAL_SUMMIT, [-5631.0, 5149.0], 1334.0, 80.0),
    forever(&[3343], HYJAL_SUMMIT, [-5569.0, 5331.0], 1408.0, 80.0),
    forever(&[3344], HYJAL_SUMMIT, [-5070.0, 4488.0], 1126.0, 80.0),
    THE_UNDERGROVE,
    forever(&[3346], HYJAL_SUMMIT, [-5370.0, 3699.0], 373.0, 95.0),
    THE_ROOTSPIRE,
    forever(&[3349], HYJAL_SUMMIT, [-4793.0, 14279.0], 916.0, 110.0),
    forever(&[3483], THE_BARROW_DEEPS, [1007.0, 589.0], 660.0, 80.0),
    forever(&[3484], THE_BARROW_DEEPS, [778.0, 18.0], 640.0, 80.0),
    forever(&[3485], THE_BARROW_DEEPS, [575.0, -114.0], 524.0, 80.0),
    forever(&[3486], THE_BARROW_DEEPS, [414.0, -36.0], 640.0, 80.0),
    forever(&[3487], THE_BARROW_DEEPS, [982.0, -89.0], 524.0, 80.0),
    forever(&[3488], THE_BARROW_DEEPS, [1353.0, -447.0], 542.0, 80.0),
    forever(&[3489], THE_BARROW_DEEPS, [1208.0, 287.0], 530.0, 80.0),
    forever(&[3490], THE_BARROW_DEEPS, [1048.0, -456.0], 542.0, 80.0),
    forever(&[3491], THE_BARROW_DEEPS, [796.0, 250.0], 598.0, 80.0),
    retail(&[3470], THE_VENOMOUS_ABYSS, [207.0, 9.0], 522.0, 80.0),
    retail(&[3497], THE_VENOMOUS_ABYSS, [703.0, 481.0], 452.0, 80.0),
    retail(&[3455], THE_VENOMOUS_ABYSS, [442.0, -319.0], 558.0, 80.0),
    retail(&[3445], THE_VENOMOUS_ABYSS, [713.0, -368.0], 458.0, 90.0),
    retail(&[3420], THE_VENOMOUS_ABYSS, [384.0, 407.0], 528.0, 80.0),
    retail(&[3421], THE_VENOMOUS_ABYSS, [601.0, 6.0], 468.0, 95.0),
    retail(&[3429], THE_VENOMOUS_ABYSS, [1141.0, 0.0], 447.0, 80.0),
    retail(&[3492], THE_VENOMOUS_ABYSS, [1554.0, -4.0], 387.0, 130.0),
    retail(
        &[3513],
        THE_UNBINDING_OF_KITHIX,
        [1828.0, -3.0],
        100.0,
        90.0,
    ),
];
