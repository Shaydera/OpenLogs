//! Developer CLI: inspects combat logs and exports the game data the app ships.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use clap::{Parser, Subcommand};
use openlogs_index::{index_file, load_or_build, map_log};

mod boss_file;
mod boss_models;
mod format;
mod game_data;
mod game_files;
mod inspect;
mod mesh_file;
mod minimap_tile;
mod out_dir;
mod raid_maps;
mod raid_rooms;
mod room_file;
mod room_floor;
mod room_texture;
mod texture;

#[derive(Parser)]
#[command(
    name = "openlogs-cli",
    about = "Inspect World of Warcraft combat logs and export game data"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List the fights (pulls and runs) in a combat log.
    DumpFights {
        /// Path to a WoWCombatLog-*.txt file.
        file: PathBuf,
        /// Print the full index as JSON instead of a table.
        #[arg(long)]
        json: bool,
        /// Reuse and store the index in this directory.
        #[arg(long)]
        cache_dir: Option<PathBuf>,
    },
    /// Count every event of a combat log with its fields and a sample line, to see where
    /// its layout differs from the one the parser expects.
    Inspect {
        /// Path to a WoWCombatLog-*.txt file.
        file: PathBuf,
    },
    /// Download spell icons, Mythic+ dungeons and boss portraits from wago.tools for the app.
    ExportGameData {
        /// Directory the app serves as `game-data/`, e.g. `ui/public/game-data`.
        out_dir: PathBuf,
        /// Name Forever items from the ItemSparse export only, without crawling the item hotfix
        /// pages (about 5 minutes); for local runs.
        #[arg(long)]
        skip_item_hotfixes: bool,
    },
    /// Download the Forever raids' minimaps from wago.tools for the app's replay (about 20
    /// minutes). Downloaded files are kept in `target/game-files`, so a repeat is quick.
    ExportRaidMaps {
        /// Directory the app serves as `raid-maps/`, e.g. `ui/public/raid-maps`.
        out_dir: PathBuf,
    },
    /// Build the 3D rooms of the raid bosses from the game files on wago.tools. The first export
    /// takes about an hour; downloaded files are kept in `target/game-files`.
    ExportRaidRooms {
        /// Directory the app serves as `raid-rooms/`, e.g. `ui/public/raid-rooms`.
        out_dir: PathBuf,
    },
}

fn main() -> ExitCode {
    match Cli::parse().command {
        Command::DumpFights {
            file,
            json,
            cache_dir,
        } => match dump_fights(&file, json, cache_dir.as_deref()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("error: cannot index {}: {err}", file.display());
                ExitCode::FAILURE
            }
        },
        Command::Inspect { file } => match map_log(&file) {
            Ok(map) => {
                let data = map.as_deref().unwrap_or_default();
                print!("{}", inspect::report(&inspect::census(data)));
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("error: cannot read {}: {err}", file.display());
                ExitCode::FAILURE
            }
        },
        Command::ExportGameData {
            out_dir,
            skip_item_hotfixes,
        } => match game_data::export(&out_dir, skip_item_hotfixes) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("error: cannot export game data: {err}");
                ExitCode::FAILURE
            }
        },
        Command::ExportRaidMaps { out_dir } => match raid_maps::export(&out_dir) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("error: cannot export the raid maps: {err}");
                ExitCode::FAILURE
            }
        },
        Command::ExportRaidRooms { out_dir } => match raid_rooms::export(&out_dir) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("error: cannot export the raid rooms: {err}");
                ExitCode::FAILURE
            }
        },
    }
}

fn dump_fights(file: &Path, json: bool, cache_dir: Option<&Path>) -> std::io::Result<()> {
    let started = Instant::now();
    let (index, cache) = match cache_dir {
        Some(dir) => {
            let (index, status) = load_or_build(file, dir)?;
            (index, Some(status))
        }
        None => (index_file(file)?, None),
    };
    let elapsed = started.elapsed();
    if json {
        println!("{}", serde_json::to_string_pretty(&index)?);
    } else {
        let size = std::fs::metadata(file)?.len();
        print!("{}", format::report(file, size, &index, elapsed, cache));
    }
    Ok(())
}
