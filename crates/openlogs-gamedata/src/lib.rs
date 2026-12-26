//! Static and downloaded game data: classes and specs, spell icons, channel spells, class and
//! crowd-control spells, Mythic+ dungeons, boss portraits, the replay's map art index and raid
//! map tiles, item and enchant names, and talent tree layouts.

mod binary;
mod boss_models;
mod boss_portraits;
mod building;
mod channel_spells;
mod creature_look;
mod creature_model;
mod csv_columns;
mod curated;
mod download;
mod dungeons;
mod enchants;
mod fetch;
mod hotfixes;
#[cfg(feature = "http")]
mod http_fetch;
mod icon_name;
mod items;
mod liquid;
mod map_art;
mod place;
mod player_models;
mod prop_model;
mod raid_maps;
mod raid_rooms;
mod specs;
mod spell_classes;
mod spell_icons;
mod talent_layouts;
mod talent_trees;
mod terrain;
mod world_tile;

pub use boss_models::{BOSS_MODELS, BossModel};
pub use boss_portraits::{BossPortraitError, BossPortraitTable};
pub use building::{
    Building, Corner, Look, Material, Mix, PLAIN, Part, Prop, Triangle, building, group_triangles,
    shares, walkable_triangles,
};
pub use channel_spells::{ChannelSpellError, ChannelSpells};
pub use creature_look::{CreatureLook, CreatureLookError, WornItem, creature_looks};
pub use creature_model::{
    Attachment, Bone, BoneTracks, Clip, CreatureModel, CreaturePart, Loop, Movement, Track,
    creature_model, skeleton_file,
};
pub use csv_columns::MissingColumn;
pub use curated::{
    ARENA_FRAMES_DIR, ArenaFrame, BOSS_EFFECTS_DIR, BossEffects, CONSUMABLES_FILE, Consumable,
    ConsumableKind, ConsumableList, CooldownCategory, CooldownList, CooldownSpell, Curated,
    DEFENSIVES_FILE, DefensiveList, ENEMY_DEBUFFS_FILE, EffectAnchor, EffectCategory, EffectDef,
    EffectDuration, EffectKind, EffectList, EffectTrigger, EnemyDebuff, EnemyDebuffKind,
    EnemyDebuffList, Evidence, LOCKOUT_DEBUFFS_FILE, LockoutDebuff, LockoutDebuffList,
    MAJOR_CDS_FILE, NamePattern, PHASE_NAMES_FILE, PHASES_DIR, PLAYER_COOLDOWNS_FILE, PROCS_FILE,
    PersonalDefensive, PhaseConfig, PhaseNameList, PhaseNames, PhaseRule, PhaseTrigger,
    PlayerCooldown, PlayerCooldownKind, PlayerCooldownList, ProcList, ProcSpell, RAID_EFFECTS_FILE,
    RAID_FRAME_AURAS_FILE, RaidFrameAura, RaidFrameAuras,
};
pub use download::{
    DownloadError, FOREVER_PRODUCT, ForeverTables, GearTables, HotfixCrawl, HotfixError,
    RETAIL_PRODUCT, RetailTables, SpellTables, WAGO_AREA_TABLE_URL, WAGO_DUNGEON_ENCOUNTER_URL,
    WAGO_HOTFIXES_URL, WAGO_JOURNAL_ENCOUNTER_CREATURE_URL, WAGO_JOURNAL_ENCOUNTER_URL,
    WAGO_LATEST_BUILDS_URL, WAGO_MANIFEST_URL, WAGO_MAP_CHALLENGE_MODE_URL, WAGO_MAP_URL,
    WAGO_SPELL_CLASS_OPTIONS_URL, WAGO_SPELL_EFFECT_URL, WAGO_SPELL_MISC_URL,
    WAGO_UI_MAP_ASSIGNMENT_URL, WAGO_UI_MAP_GROUP_MEMBER_URL, download_dungeons, download_file,
    download_forever_tables, download_map_art, download_map_table, download_retail_tables,
    download_spell_classes, download_table, latest_build, merge_forever_item_hotfixes,
};
pub use dungeons::{Dungeon, DungeonBoss, DungeonTable, DungeonTableError, KeyTimer};
pub use enchants::{EnchantRow, EnchantTable, EnchantTableError};
pub use fetch::{Fetch, FetchError, Paced, Retry, Retrying};
pub use hotfixes::{HotfixPage, HotfixPageError, HotfixRow, read_hotfix_page};
#[cfg(feature = "http")]
pub use http_fetch::HttpFetch;
pub use icon_name::is_valid_icon_name;
pub use items::{ItemCsvs, ItemRow, ItemTable, ItemTableError};
pub use liquid::{Liquid, LiquidKind, ground_liquids, group_liquid, liquid_kinds};
pub use map_art::{BossPin, MapArt, MapArtError, MapArtTable};
pub use place::Place;
pub use player_models::{PLAYER_MODELS, PlayerModel};
pub use prop_model::{PropModel, PropPart, prop_model};
pub use raid_maps::{FOREVER_RAIDS, MapTile, RaidMapError, RaidMapTable, minimap_tiles, wdt_files};
pub use raid_rooms::{Cover, MapFloor, RAID_ROOMS, RaidGame, RaidRoom};
pub use specs::{ClassInfo, PrimaryStat, Role, SpecInfo, class, classes, spec, specs};
pub use spell_classes::{SpellClasses, SpellClassesError};
pub use spell_icons::{SpellIconError, SpellIconTable};
pub use talent_layouts::{
    HeroChoice, LayoutEntry, LayoutNode, LayoutTree, NodeKind, RetailTraitCsvs, TalentLayout,
    TalentLayoutError, TalentLayouts,
};
pub use talent_trees::{
    TalentTree, TalentTreeCsvs, TalentTrees, TalentTreesError, TreeRole, tree_role,
};
pub use terrain::{GROUND_REPEATS, Ground, ground};
pub use world_tile::{
    Placed, TileFiles, has_big_alpha, map_building, placed_buildings, placed_props, tiles_around,
};
