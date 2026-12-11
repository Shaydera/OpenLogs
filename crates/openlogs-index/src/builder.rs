use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::Arc;

use openlogs_parser::{
    AuraAction, ChallengeModeEnd, ChallengeModeStart, CombatEvent, CombatKind, EncounterEnd,
    EncounterStart, Event, LogLine, Timestamp, combatant_info_through_gear,
};

use crate::combat::{
    ClosedCombat, DeadEnemies, Exchange, KnownSpec, OpenCombat, counted_damage, exchange,
};
use crate::markers::MarkerState;
use crate::model::{
    BEAR_FORMS, BOSS_TAIL_MICROS, ChallengeMode, DUNGEON_DIFFICULTIES, END_GRACE_LINES,
    END_GRACE_MICROS, FightSummary, GameFlavor, LEAD_MAX_MICROS, LogIndex,
    MYTHIC_KEYSTONE_DIFFICULTY, MapBounds, Outcome, PRELUDE_MICROS, RESUME_MAX_GAP_MICROS,
    RosterEntry, RunKind, SUPPORTED_LOG_VERSION, WorldMarker,
};
use crate::runs::{OpenRun, run_outcome};

/// Byte range of one line in the log file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineSpan {
    pub offset: u64,
    pub next_offset: u64,
}

/// Builds a [`LogIndex`] from lines fed in file order.
#[derive(Clone)]
pub struct IndexBuilder {
    index: LogIndex,
    open: Option<OpenFight>,
    /// The combat pull in progress; never open together with a boss pull.
    combat: Option<OpenCombat>,
    /// The Mythic+ run or dungeon visit in progress; pulls opened meanwhile belong to it.
    run: Option<OpenRun>,
    /// The dungeon run last left, which a later visit of the same instance copy continues.
    /// Listed once another instance or a key is entered, or another copy is fought in.
    left_run: Option<OpenRun>,
    /// The run's `CHALLENGE_MODE_END`, held while its open boss pull may still end.
    held_end: Option<HeldEnd>,
    /// Lines of the last [`PRELUDE_MICROS`], oldest first, as (timestamp, offset).
    recent: VecDeque<(Timestamp, u64)>,
    /// `end_offset` of the last closed boss pull or key; preludes never reach back past it.
    /// Combat pulls leave it alone, so a boss pull keeps the trash before it in its prelude.
    last_fight_end: u64,
    /// `end_offset` of the last closed combat pull; combat pull preludes never reach back
    /// past it either.
    last_combat_end: u64,
    /// The last closed boss pull, whose trailing lines start no combat pull.
    boss_tail: Option<BossTail>,
    dead_enemies: DeadEnemies,
    /// Zone, instance ID and difficulty of the latest `ZONE_CHANGE`.
    zone: Option<String>,
    zone_instance_id: u32,
    zone_difficulty: u32,
    /// Spec of each player's latest `COMBATANT_INFO`, by GUID.
    last_specs: HashMap<String, KnownSpec>,
    /// Position of each talent list in the index's `talent_sets`.
    talent_set_ids: HashMap<Vec<(u32, u32)>, u32>,
    /// Position of each raw snapshot line in the index's `snapshot_lines`.
    snapshot_line_ids: HashMap<String, u32>,
    /// Players in one of the [`BEAR_FORMS`] as the log last showed; tracked for Forever only.
    bears: HashSet<String>,
    markers: MarkerState,
    /// Latest bounds per `MAP_CHANGE` map ID; facts about the map, so never reset.
    map_bounds: BTreeMap<u32, MapBounds>,
    /// `index` of the latest fight or run. Entries are numbered by their start line, so a
    /// run comes right before its boss pulls.
    last_index: u32,
}

impl Default for IndexBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl IndexBuilder {
    pub fn new() -> Self {
        Self {
            index: LogIndex::empty(),
            open: None,
            combat: None,
            run: None,
            left_run: None,
            held_end: None,
            recent: VecDeque::new(),
            last_fight_end: 0,
            last_combat_end: 0,
            boss_tail: None,
            dead_enemies: DeadEnemies::default(),
            zone: None,
            zone_instance_id: 0,
            zone_difficulty: 0,
            last_specs: HashMap::new(),
            talent_set_ids: HashMap::new(),
            snapshot_line_ids: HashMap::new(),
            bears: HashSet::new(),
            markers: MarkerState::default(),
            map_bounds: BTreeMap::new(),
            last_index: 0,
        }
    }

    /// Whether a boss pull is open. Outside boss pulls, callers may feed lines via
    /// [`Self::push_skipped`] instead of parsing them, also while a run or combat pull is
    /// open, except damage, miss and death events, which start and end combat pulls.
    pub fn in_fight(&self) -> bool {
        self.open.is_some()
    }

    /// Whether the index reads the bear form lines outside fights, which only Forever needs.
    pub fn tracks_bear_forms(&self) -> bool {
        self.index.flavor == Some(GameFlavor::Forever)
    }

    /// A bear form line outside boss pulls, which is otherwise skipped like other aura lines.
    pub fn note_bear_form_line(&mut self, line: &LogLine<'_>) {
        if let Event::Combat(event) = &line.event {
            self.note_bear_form(event);
        }
    }

    fn note_bear_form(&mut self, event: &CombatEvent<'_>) {
        let CombatKind::Aura(change) = event.kind else {
            return;
        };
        if !self.tracks_bear_forms()
            || event.source.guid != event.target.guid
            || !event
                .spell
                .is_some_and(|spell| BEAR_FORMS.contains(&spell.id))
        {
            return;
        }
        match change.action {
            AuraAction::Applied => {
                self.bears.insert(event.target.guid.to_string());
            }
            AuraAction::Removed => {
                self.bears.remove(event.target.guid);
            }
            _ => {}
        }
    }

    /// Records a line outside boss pulls that was only parsed up to its event name.
    pub fn push_skipped(&mut self, span: LineSpan, timestamp: Timestamp) {
        self.release_end(None);
        self.end_quiet_combat(timestamp);
        self.index.line_count += 1;
        self.remember(span, timestamp);
        if let Some(combat) = &mut self.combat {
            extend(&mut combat.summary, span, timestamp);
        }
        if let Some(run) = &mut self.run {
            extend(&mut run.summary, span, timestamp);
        }
    }

    /// Records a line that failed to parse; `event` is its name if that was readable.
    pub fn push_broken(&mut self, span: LineSpan, event: Option<&str>) {
        self.release_end(None);
        self.index.line_count += 1;
        self.index.broken_lines += 1;
        if let Some(event) = event {
            match self.index.broken_by_event.get_mut(event) {
                Some(count) => *count += 1,
                None => {
                    self.index.broken_by_event.insert(event.to_string(), 1);
                }
            }
        }
        let open = self.open.as_mut().map(|fight| &mut fight.summary);
        let combat = self.combat.as_mut().map(|combat| &mut combat.summary);
        let run = self.run.as_mut().map(|run| &mut run.summary);
        for summary in [open, combat, run].into_iter().flatten() {
            summary.broken_lines += 1;
            summary.end_offset = span.next_offset;
        }
    }

    pub fn push(&mut self, span: LineSpan, text: &str, line: &LogLine<'_>) {
        self.index.line_count += 1;
        self.remember(span, line.timestamp);
        self.release_end(Some(line));
        self.end_quiet_combat(line.timestamp);
        // A repeated START of the open key (reconnect, /reload) continues its run.
        let resumes_run = matches!(&line.event, Event::ChallengeModeStart(start) if self.is_same_key(start, line.timestamp));
        // A boss pull open across a reconnect may have ended while the player was offline.
        if resumes_run
            && let Some(fight) = &mut self.open
            && fight.resume.is_none()
        {
            fight.resume = Some(fight.snapshot(&self.index.unhandled_in_fights));
        }
        let lead = self.close_before(span, line);
        let starts_fight = matches!(line.event, Event::EncounterStart(_));
        let starts_run = matches!(line.event, Event::ChallengeModeStart(_)) && !resumes_run;
        if !starts_fight && let Some(fight) = &mut self.open {
            extend(&mut fight.summary, span, line.timestamp);
        }
        if let Some(combat) = &mut self.combat {
            extend(&mut combat.summary, span, line.timestamp);
        }
        if !starts_run && let Some(run) = &mut self.run {
            extend(&mut run.summary, span, line.timestamp);
        }
        match &line.event {
            Event::CombatLogVersion {
                version,
                advanced,
                build,
                project_id,
            } => self.on_version(*version, *advanced, build, *project_id),
            Event::EncounterStart(start) => self.open_fight(span, line.timestamp, start, lead),
            Event::EncounterEnd(end) => self.end_fight(end, line.timestamp),
            Event::ChallengeModeStart(start) if !resumes_run => {
                self.open_run(span, line.timestamp, start)
            }
            Event::ChallengeModeStart(_) => {}
            Event::ChallengeModeEnd(end) => self.end_run(end),
            Event::CombatantInfo(info) => {
                let known = KnownSpec {
                    spec_id: info.spec_id,
                    talent_set: (self.index.flavor == Some(GameFlavor::Forever))
                        .then(|| self.talent_set(info.talents().collect())),
                    line: GameFlavor::keeps_setup(self.index.flavor).then(|| {
                        let line = text.trim_end_matches(['\r', '\n']);
                        Arc::from(combatant_info_through_gear(line))
                    }),
                };
                let bear = self.bears.contains(info.guid);
                if let Some(fight) = &mut self.open {
                    add_combatant(&mut fight.summary.roster, info.guid, &known, bear);
                }
                if let Some(run) = &mut self.run {
                    add_combatant(&mut run.summary.roster, info.guid, &known, bear);
                }
                self.last_specs.insert(info.guid.to_string(), known);
            }
            Event::Combat(event) => {
                self.note_bear_form(event);
                if self.run.as_mut().is_some_and(|run| run.learn_copy(event)) {
                    self.settle_copy();
                }
                if let CombatKind::UnitDied { unconscious: false } = event.kind
                    && event.target.is_enemy_npc()
                {
                    self.dead_enemies.record(event.target.guid, line.timestamp);
                }
                match &mut self.open {
                    Some(fight) => fight.observe(event),
                    None => self.observe_combat(span, line.timestamp, event),
                }
            }
            Event::Unhandled { name } => {
                if self.open.is_some() {
                    *self
                        .index
                        .unhandled_in_fights
                        .entry((*name).to_string())
                        .or_default() += 1;
                }
            }
            Event::WorldMarkerPlaced {
                instance_id,
                marker,
                x,
                y,
            } => {
                self.markers.place(
                    *instance_id,
                    WorldMarker {
                        marker: *marker,
                        x: *x,
                        y: *y,
                    },
                );
            }
            Event::WorldMarkerRemoved { marker } => {
                self.markers.remove(line.timestamp, *marker);
            }
            Event::MapChange {
                ui_map_id,
                max_x,
                min_x,
                max_y,
                min_y,
                ..
            } => {
                self.map_bounds.insert(
                    *ui_map_id,
                    MapBounds {
                        ui_map_id: *ui_map_id,
                        min_x: *min_x,
                        max_x: *max_x,
                        min_y: *min_y,
                        max_y: *max_y,
                    },
                );
            }
            Event::ZoneChange {
                zone_id,
                name,
                difficulty,
            } => {
                self.markers.change_zone(line.timestamp, *zone_id);
                self.zone = Some((*name).to_string());
                self.zone_instance_id = *zone_id;
                self.zone_difficulty = *difficulty;
                self.enter_zone(span, line.timestamp, *zone_id, name, *difficulty);
            }
        }
    }

    /// Closes a still-open boss pull and run as incomplete, and a combat pull as incomplete or,
    /// once quiet past [`crate::COMBAT_QUIET_MICROS`], as ended, and returns the index.
    pub fn finish(mut self) -> LogIndex {
        self.release_end(None);
        if let Some(&(latest, _)) = self.recent.back() {
            self.end_quiet_combat(latest);
        }
        self.close_combat(Outcome::Incomplete);
        self.close_open(Outcome::Incomplete);
        self.close_run(Outcome::Incomplete);
        self.list_left_run();
        // A run closes after its boss pulls but is numbered before them.
        self.index.fights.sort_by_key(|fight| fight.index);
        self.index
    }

    /// The closed pulls, as an index, with the open run and the left run as of now. With
    /// `settle_ms`, only pulls with a line more than `settle_ms` past their end, which the
    /// analysis may still read; measured as it does, in whole ms from their start against
    /// `duration_ms`. No later line changes an entry unless it is listed in `provisional`.
    pub fn settled(&self, settle_ms: Option<i64>) -> LogIndex {
        let latest = self.recent.back().map(|&(timestamp, _)| timestamp);
        let mut fights: Vec<FightSummary> = self
            .index
            .fights
            .iter()
            .filter(|fight| match (settle_ms, latest) {
                (None, _) => true,
                (Some(settle), Some(latest)) => {
                    let duration = i64::try_from(fight.duration_ms).unwrap_or(i64::MAX);
                    latest.millis_since(fight.start) > duration.saturating_add(settle)
                }
                (Some(_), None) => false,
            })
            .cloned()
            .collect();
        let mut provisional = Vec::new();
        if let Some(left) = &self.left_run {
            let may_join = |fight: &&FightSummary| {
                fight.index > left.summary.index && fight.run_index.is_none() && !fight.is_run()
            };
            provisional.extend(fights.iter().filter(may_join).map(|fight| fight.index));
            provisional.push(left.summary.index);
            fights.push(left.clone().finish(Outcome::Ended));
        }
        if let Some(run) = self.run.as_ref().filter(|run| run.numbered) {
            provisional.push(run.summary.index);
            fights.push(run.clone().finish(Outcome::Incomplete));
        }
        provisional.sort_unstable();
        fights.sort_by_key(|fight| fight.index);
        LogIndex {
            format_version: self.index.format_version,
            log_version: self.index.log_version,
            build: self.index.build.clone(),
            flavor: self.index.flavor,
            advanced_logging: self.index.advanced_logging,
            line_count: self.index.line_count,
            broken_lines: self.index.broken_lines,
            broken_by_event: self.index.broken_by_event.clone(),
            unhandled_in_fights: self.index.unhandled_in_fights.clone(),
            warnings: self.index.warnings.clone(),
            fights,
            provisional,
            talent_sets: self.index.talent_sets.clone(),
            snapshot_lines: self.index.snapshot_lines.clone(),
        }
    }

    /// Ends, at the previous line, what this line leaves behind: leaving the instance or
    /// another key ends the open pull and run; a run's END is held while a pull is open. A
    /// boss pull, a key's start or end, or leaving the instance ends a combat pull; one that
    /// began right before a boss pull is returned as its lead.
    fn close_before(&mut self, span: LineSpan, line: &LogLine<'_>) -> Option<Lead> {
        let mut lead = None;
        let ends_combat = match &line.event {
            Event::EncounterStart(_) => {
                lead = self.take_lead(line.timestamp);
                false
            }
            Event::ChallengeModeStart(_) | Event::ChallengeModeEnd(_) => true,
            Event::ZoneChange { zone_id, .. } => self
                .combat
                .as_ref()
                .is_some_and(|combat| combat.summary.instance_id != *zone_id),
            _ => false,
        };
        if ends_combat {
            self.close_combat(Outcome::Ended);
        }
        match &line.event {
            Event::ZoneChange { zone_id, .. } => {
                if self
                    .open
                    .as_ref()
                    .is_some_and(|fight| fight.summary.instance_id != *zone_id)
                {
                    self.close_open(Outcome::Incomplete);
                }
                if self
                    .run
                    .as_ref()
                    .is_some_and(|run| run.summary.instance_id != *zone_id)
                {
                    self.leave_run();
                }
            }
            Event::ChallengeModeStart(start) if !self.is_same_key(start, line.timestamp) => {
                self.close_open(Outcome::Incomplete);
                let dungeon = self.run.as_ref().is_some_and(OpenRun::is_dungeon);
                self.close_run(if dungeon {
                    Outcome::Ended
                } else {
                    Outcome::Incomplete
                });
                self.list_left_run();
            }
            Event::ChallengeModeEnd(end) if self.is_open_run(end.instance_id) => {
                self.hold_end(span, line.timestamp, end);
            }
            _ => {}
        }
        lead
    }

    /// The open pull's `ENCOUNTER_END` may follow its run's END in the same moment.
    fn hold_end(&mut self, span: LineSpan, timestamp: Timestamp, end: &ChallengeModeEnd) {
        let (Some(fight), Some(run)) = (&self.open, &self.run) else {
            return;
        };
        self.held_end = Some(HeldEnd {
            end: *end,
            at: timestamp,
            lines: 0,
            pull: fight.snapshot(&self.index.unhandled_in_fights),
            run_end: run.summary.end.max(timestamp),
            run_end_offset: span.next_offset,
        });
    }

    /// Keeps a held END waiting for combat, unhandled or `ENCOUNTER_END` lines within
    /// [`END_GRACE_MICROS`] and [`END_GRACE_LINES`]; anything else ends the pull before it.
    fn release_end(&mut self, line: Option<&LogLine<'_>>) {
        let Some(held) = &mut self.held_end else {
            return;
        };
        let at = held.at;
        let same_moment = line.is_some_and(|line| {
            line.timestamp.0 <= at.0 + END_GRACE_MICROS
                && matches!(
                    line.event,
                    Event::Combat(_)
                        | Event::EncounterEnd(_)
                        | Event::Unhandled { .. }
                        | Event::WorldMarkerPlaced { .. }
                        | Event::WorldMarkerRemoved { .. }
                        | Event::MapChange { .. }
                )
        });
        if same_moment && held.lines < END_GRACE_LINES {
            held.lines += 1;
            return;
        }
        let Some(held) = self.held_end.take() else {
            return;
        };
        self.restore(held.pull);
        if let Some(run) = &mut self.run {
            run.summary.end = held.run_end;
            run.summary.end_offset = held.run_end_offset;
        }
        self.close_open(Outcome::Incomplete);
        self.close_run_at_end(&held.end);
    }

    /// Cuts the open pull back to `snapshot`, undoing what later lines did to it.
    fn restore(&mut self, snapshot: PullSnapshot) {
        if let Some(fight) = &mut self.open {
            fight.summary = snapshot.summary;
            fight.hostile = snapshot.hostile;
            fight.player_names = snapshot.player_names;
            self.index.unhandled_in_fights = snapshot.unhandled_in_fights;
        }
    }

    fn remember(&mut self, span: LineSpan, timestamp: Timestamp) {
        self.recent.push_back((timestamp, span.offset));
        while let Some(&(oldest, _)) = self.recent.front() {
            if timestamp.0 - oldest.0 > PRELUDE_MICROS {
                self.recent.pop_front();
            } else {
                break;
            }
        }
    }

    fn on_version(&mut self, version: u32, advanced: bool, build: &str, project_id: Option<u32>) {
        match self.index.log_version {
            None => {
                let flavor = project_id.map(GameFlavor::from_project_id);
                self.index.log_version = Some(version);
                self.index.build = Some(build.to_string());
                self.index.flavor = flavor;
                self.index.advanced_logging = advanced;
                if let Some(flavor) = flavor.filter(|&flavor| flavor != GameFlavor::Retail) {
                    self.warn(format!(
                        "{} logs are not fully supported yet; some reports may be incomplete.",
                        flavor.name()
                    ));
                }
                if version != SUPPORTED_LOG_VERSION {
                    self.warn(format!(
                        "Combat log version {version} is not supported (expected {SUPPORTED_LOG_VERSION}); some events may be missing."
                    ));
                }
                if !advanced {
                    self.warn(
                        "Advanced combat logging is disabled; HP, resources and positions are unavailable."
                            .to_string(),
                    );
                }
            }
            Some(first) if first != version => self.warn(format!(
                "Combat log version changes from {first} to {version} within the file."
            )),
            Some(_) => {}
        }
    }

    fn warn(&mut self, message: String) {
        if !self.index.warnings.contains(&message) {
            self.index.warnings.push(message);
        }
    }

    fn next_index(&mut self) -> u32 {
        self.last_index += 1;
        self.last_index
    }

    /// First line within [`PRELUDE_MICROS`] before `span`, never before `not_before`.
    fn prelude_offset(&self, span: LineSpan, not_before: u64) -> u64 {
        self.recent
            .front()
            .map_or(span.offset, |&(_, offset)| offset)
            .max(not_before)
    }

    fn is_open_run(&self, instance_id: u32) -> bool {
        self.run
            .as_ref()
            .is_some_and(|run| !run.is_dungeon() && run.summary.instance_id == instance_id)
    }

    /// Whether `start`, logged at `timestamp`, repeats the key of the open run: same
    /// dungeon, key and level, at most [`RESUME_MAX_GAP_MICROS`] after the run's last line.
    fn is_same_key(&self, start: &ChallengeModeStart<'_>, timestamp: Timestamp) -> bool {
        self.run.as_ref().is_some_and(|run| {
            run.summary.instance_id == start.instance_id
                && timestamp.0 - run.summary.end.0 <= RESUME_MAX_GAP_MICROS
                && run.summary.keystone().is_some_and(|key| {
                    key.challenge_mode_id == start.challenge_mode_id
                        && key.keystone_level == start.keystone_level
                })
        })
    }

    fn open_fight(
        &mut self,
        span: LineSpan,
        timestamp: Timestamp,
        start: &EncounterStart<'_>,
        lead: Option<Lead>,
    ) {
        self.close_open(Outcome::Incomplete);
        let run_index = self.number_run();
        let index = match &lead {
            Some(lead) => lead.pull.summary.index,
            None => self.next_index(),
        };
        let prelude_offset = self.prelude_offset(span, self.last_fight_end);
        self.open = Some(OpenFight {
            summary: FightSummary {
                index,
                encounter_id: start.encounter_id,
                name: start.name.to_string(),
                difficulty: start.difficulty,
                group_size: start.group_size,
                instance_id: start.instance_id,
                zone: self.zone.clone(),
                outcome: Outcome::Incomplete,
                start: timestamp,
                end: timestamp,
                duration_ms: 0,
                prelude_offset,
                start_offset: span.offset,
                end_offset: span.next_offset,
                boss_hp_percent: None,
                roster: Vec::new(),
                broken_lines: 0,
                run: None,
                run_index,
                world_markers: self.markers.active(),
                map_bounds: self.map_bounds.values().copied().collect(),
                combat: None,
            },
            hostile: HashMap::new(),
            player_names: HashMap::new(),
            resume: None,
            lead,
            encounter_end: None,
        });
    }

    fn end_fight(&mut self, end: &EncounterEnd<'_>, timestamp: Timestamp) {
        let Some(fight) = &mut self.open else { return };
        if fight.summary.encounter_id != end.encounter_id {
            return;
        }
        fight.encounter_end = Some(timestamp);
        self.close_open(if end.success {
            Outcome::Kill
        } else {
            Outcome::Wipe
        });
        // The pull ended right after its run's end: the run's range ends with it, while
        // the run still ends at its END.
        if let Some(held) = self.held_end.take() {
            if let Some(run) = &mut self.run {
                run.summary.end = held.run_end;
            }
            self.close_run_at_end(&held.end);
        }
    }

    /// Opens a run; [`Self::close_before`] has already ended what was open.
    fn open_run(&mut self, span: LineSpan, timestamp: Timestamp, start: &ChallengeModeStart<'_>) {
        let mut summary = self.run_summary(
            span,
            timestamp,
            start.zone_name,
            start.instance_id,
            MYTHIC_KEYSTONE_DIFFICULTY,
            RunKind::Keystone(ChallengeMode {
                challenge_mode_id: start.challenge_mode_id,
                keystone_level: start.keystone_level,
                affix_ids: start.affix_ids(),
                total_time_ms: None,
            }),
        );
        summary.index = self.next_index();
        self.run = Some(OpenRun::new(summary));
    }

    /// A `ZONE_CHANGE` into a dungeon difficulty opens a visit, numbered by its first pull.
    /// Entering another instance or difficulty than the left run's lists that run; the open
    /// world (difficulty 0) keeps it waiting.
    fn enter_zone(
        &mut self,
        span: LineSpan,
        timestamp: Timestamp,
        zone_id: u32,
        name: &str,
        difficulty: u32,
    ) {
        if difficulty != 0
            && self.left_run.as_ref().is_some_and(|left| {
                (left.summary.instance_id, left.summary.difficulty) != (zone_id, difficulty)
            })
        {
            self.list_left_run();
        }
        if self.run.is_none() && DUNGEON_DIFFICULTIES.contains(&difficulty) {
            let summary =
                self.run_summary(span, timestamp, name, zone_id, difficulty, RunKind::Dungeon);
            self.run = Some(OpenRun::new(summary));
        }
    }

    /// A run starting at this line, not numbered yet.
    fn run_summary(
        &self,
        span: LineSpan,
        timestamp: Timestamp,
        name: &str,
        instance_id: u32,
        difficulty: u32,
        kind: RunKind,
    ) -> FightSummary {
        FightSummary {
            index: 0,
            encounter_id: 0,
            name: name.to_string(),
            difficulty,
            group_size: 0,
            instance_id,
            zone: Some(name.to_string()),
            outcome: Outcome::Incomplete,
            start: timestamp,
            end: timestamp,
            duration_ms: 0,
            prelude_offset: self.prelude_offset(span, self.last_fight_end),
            start_offset: span.offset,
            end_offset: span.next_offset,
            boss_hp_percent: None,
            roster: Vec::new(),
            broken_lines: 0,
            run: Some(kind),
            run_index: None,
            world_markers: Vec::new(),
            map_bounds: Vec::new(),
            combat: None,
        }
    }

    /// `index` of the open run for a pull opening now. A dungeon visit's first pull numbers
    /// it, unless the visit continues the left run. While the visit's copy is unknown, the
    /// left run waits for it; see [`Self::settle_copy`].
    fn number_run(&mut self) -> Option<u32> {
        if let Some(mut visit) = self.run.take_if(|run| !run.numbered) {
            match self.left_run.take_if(|left| left.continued_by(&visit)) {
                Some(left) => self.continue_run(left, visit),
                None => {
                    if !self
                        .left_run
                        .as_ref()
                        .is_some_and(|left| left.may_be_continued_by(&visit))
                    {
                        self.list_left_run();
                    }
                    visit.summary.index = self.next_index();
                    visit.numbered = true;
                    self.run = Some(visit);
                }
            }
        }
        self.run.as_ref().map(|run| run.summary.index)
    }

    /// The open visit, numbered before its copy was seen, has just learned it: it joins the
    /// left run of the same copy, or that run is listed.
    fn settle_copy(&mut self) {
        if !self.run.as_ref().is_some_and(|run| run.numbered) {
            return;
        }
        let Some(left) = self.left_run.take() else {
            return;
        };
        match self.run.take_if(|visit| left.continued_by(visit)) {
            Some(visit) => self.continue_run(left, visit),
            None => self.index.fights.push(left.finish(Outcome::Ended)),
        }
    }

    /// Continues the left run with `visit`: the pulls listed since it was left, and the
    /// visit's own if it was numbered already, join it.
    fn continue_run(&mut self, mut left: OpenRun, visit: OpenRun) {
        let index = left.summary.index;
        let visit_index = visit.numbered.then_some(visit.summary.index);
        let joins = |run_index: Option<u32>| run_index.is_none() || run_index == visit_index;
        for fight in &mut self.index.fights {
            if fight.index > index && !fight.is_run() && joins(fight.run_index) {
                fight.run_index = Some(index);
            }
        }
        if let Some(visit_index) = visit_index {
            let open = self.open.as_mut().into_iter().flat_map(|fight| {
                let lead = fight.lead.as_mut().map(|lead| &mut lead.pull.summary);
                std::iter::once(&mut fight.summary).chain(lead)
            });
            let combat = self.combat.as_mut().map(|combat| &mut combat.summary);
            for summary in open.chain(combat) {
                if summary.run_index == Some(visit_index) {
                    summary.run_index = Some(index);
                }
            }
        }
        left.absorb(visit);
        self.run = Some(left);
    }

    /// Leaving the instance closes a key's run. A dungeon visit with a pull becomes the left
    /// run, which a later visit may continue; one without is dropped.
    fn leave_run(&mut self) {
        if !self.run.as_ref().is_some_and(OpenRun::is_dungeon) {
            self.close_run(Outcome::Incomplete);
            return;
        }
        if let Some(run) = self.run.take().filter(|run| run.numbered) {
            self.list_left_run();
            self.left_run = Some(run);
        }
    }

    fn list_left_run(&mut self) {
        if let Some(left) = self.left_run.take() {
            self.index.fights.push(left.finish(Outcome::Ended));
        }
    }

    /// An end for another instance leaves the open run alone, and a held end waits for
    /// the run's open boss pull.
    fn end_run(&mut self, end: &ChallengeModeEnd) {
        if self.held_end.is_none() && self.is_open_run(end.instance_id) {
            self.close_run_at_end(end);
        }
    }

    /// Closes the open run at its `CHALLENGE_MODE_END`, with the result the log shows.
    fn close_run_at_end(&mut self, end: &ChallengeModeEnd) {
        let Some(run) = &mut self.run else { return };
        if let Some(RunKind::Keystone(key)) = &mut run.summary.run {
            key.total_time_ms = Some(end.total_time_ms);
        }
        let outcome = run_outcome(end, run.last_pull);
        self.close_run(outcome);
    }

    /// Closes the open pull. One that ends without its `ENCOUNTER_END` after its key was
    /// started again ends at the line before that START.
    fn close_open(&mut self, outcome: Outcome) {
        if outcome == Outcome::Incomplete
            && let Some(resume) = self.open.as_mut().and_then(|fight| fight.resume.take())
        {
            self.restore(resume);
        }
        if let Some(mut fight) = self.open.take() {
            if let Some(lead) = fight.lead.take() {
                if lead.fought_only(&fight.hostile) {
                    fight.summary.start = fight.summary.start.min(lead.pull.summary.start);
                    fight.summary.start_offset = lead.pull.summary.start_offset;
                } else {
                    fight.summary.index = self.next_index();
                    self.list_combat(lead.pull);
                }
            }
            self.last_fight_end = fight.summary.end_offset;
            self.boss_tail = Some(BossTail {
                hostile: fight.hostile.keys().cloned().collect(),
                end: fight.summary.end,
            });
            // The index reads only boss pulls in full, so a run's names come from them.
            if let Some(run) = &mut self.run {
                for (guid, name) in &fight.player_names {
                    run.player_names
                        .entry(guid.clone())
                        .or_insert_with(|| name.clone());
                }
                if fight.summary.run_index == Some(run.summary.index) {
                    run.last_pull = Some(outcome);
                }
            }
            self.index.fights.push(fight.finish(outcome));
        }
    }

    /// Closes the open run; a dungeon visit without a pull is dropped. A dungeon visit, unlike
    /// a key, leaves preludes alone: a key started right after it keeps its lookback.
    fn close_run(&mut self, outcome: Outcome) {
        if let Some(run) = self.run.take().filter(|run| run.numbered) {
            if !run.is_dungeon() {
                self.last_fight_end = self.last_fight_end.max(run.summary.end_offset);
            }
            self.index.fights.push(run.finish(outcome));
        }
    }

    /// Feeds a combat event outside boss pulls; an exchange between one of the group's players
    /// and an enemy NPC that is not spent starts a combat pull.
    fn observe_combat(&mut self, span: LineSpan, timestamp: Timestamp, event: &CombatEvent<'_>) {
        let exchange = exchange(event);
        let spent = exchange
            .as_ref()
            .is_some_and(|exchange| self.is_spent_enemy(exchange.enemy.guid, timestamp));
        if self.combat.is_none() {
            if spent || !exchange.is_some_and(|Exchange { ours, .. }| ours.is_player()) {
                return;
            }
            self.open_combat(span, timestamp);
        }
        let Some(combat) = &mut self.combat else {
            return;
        };
        let known_players = combat.summary.roster.len();
        combat.observe(event, span, timestamp, spent);
        for entry in &mut combat.summary.roster[known_players..] {
            entry.bear_form = self.bears.contains(&entry.guid);
        }
        if let CombatKind::UnitDied { unconscious: false } = event.kind
            && let Some(outcome) = combat.on_death(event.target.guid)
        {
            self.close_combat(outcome);
        }
    }

    fn open_combat(&mut self, span: LineSpan, timestamp: Timestamp) {
        let run_index = self.number_run();
        let index = self.next_index();
        let prelude_offset =
            self.prelude_offset(span, self.last_fight_end.max(self.last_combat_end));
        self.combat = Some(OpenCombat::new(FightSummary {
            index,
            encounter_id: 0,
            name: String::new(),
            difficulty: self.zone_difficulty,
            group_size: 0,
            instance_id: self.zone_instance_id,
            zone: self.zone.clone(),
            outcome: Outcome::Incomplete,
            start: timestamp,
            end: timestamp,
            duration_ms: 0,
            prelude_offset,
            start_offset: span.offset,
            end_offset: span.next_offset,
            boss_hp_percent: None,
            roster: Vec::new(),
            broken_lines: 0,
            run: None,
            run_index,
            world_markers: self.markers.active(),
            map_bounds: self.map_bounds.values().copied().collect(),
            combat: None,
        }));
    }

    /// Whether `guid` is an enemy that died, or a hostile unit of the last boss pull, which
    /// ended at most [`BOSS_TAIL_MICROS`] before `timestamp`.
    fn is_spent_enemy(&mut self, guid: &str, timestamp: Timestamp) -> bool {
        self.dead_enemies.named(guid, timestamp)
            || self.boss_tail.as_ref().is_some_and(|tail| {
                timestamp.0 - tail.end.0 <= BOSS_TAIL_MICROS && tail.hostile.contains(guid)
            })
    }

    /// Ends a combat pull quiet past [`crate::COMBAT_QUIET_MICROS`] before `timestamp`.
    fn end_quiet_combat(&mut self, timestamp: Timestamp) {
        if self
            .combat
            .as_ref()
            .is_some_and(|combat| combat.quiet_since(timestamp))
        {
            self.close_combat(Outcome::Ended);
        }
    }

    fn close_combat(&mut self, outcome: Outcome) {
        if let Some(combat) = self.combat.take() {
            let closed = combat.finish(outcome, &self.last_specs);
            self.list_combat(closed);
        }
    }

    fn talent_set(&mut self, talents: Vec<(u32, u32)>) -> u32 {
        if let Some(&set) = self.talent_set_ids.get(&talents) {
            return set;
        }
        let set = self.index.talent_sets.len() as u32;
        self.index.talent_sets.push(talents.clone());
        self.talent_set_ids.insert(talents, set);
        set
    }

    fn snapshot_line(&mut self, text: &str) -> u32 {
        if let Some(&line) = self.snapshot_line_ids.get(text) {
            return line;
        }
        let line = self.index.snapshot_lines.len() as u32;
        self.index.snapshot_lines.push(text.to_string());
        self.snapshot_line_ids.insert(text.to_string(), line);
        line
    }

    fn list_combat(&mut self, closed: ClosedCombat) {
        let ClosedCombat { mut summary, lines } = closed;
        for entry in &mut summary.roster {
            if let Some(line) = lines.get(&entry.guid) {
                entry.snapshot = Some(self.snapshot_line(line));
            }
        }
        self.last_combat_end = summary.end_offset;
        self.index.fights.push(summary);
    }

    /// Ends the open combat pull at an `ENCOUNTER_START`; one that began at most
    /// [`LEAD_MAX_MICROS`] before is returned instead of listed.
    fn take_lead(&mut self, timestamp: Timestamp) -> Option<Lead> {
        let Some(combat) = self
            .combat
            .take_if(|combat| timestamp.0 - combat.summary.start.0 <= LEAD_MAX_MICROS)
        else {
            self.close_combat(Outcome::Ended);
            return None;
        };
        let enemies = combat.enemy_guids().map(str::to_string).collect();
        let pull = combat.finish(Outcome::Ended, &self.last_specs);
        Some(Lead { pull, enemies })
    }
}

/// Moves an open entry's end to this line; out-of-order timestamps never shrink it.
fn extend(summary: &mut FightSummary, span: LineSpan, timestamp: Timestamp) {
    summary.end = summary.end.max(timestamp);
    summary.end_offset = span.next_offset;
}

fn add_combatant(roster: &mut Vec<RosterEntry>, guid: &str, known: &KnownSpec, bear: bool) {
    if roster.iter().all(|entry| entry.guid != guid) {
        roster.push(RosterEntry {
            guid: guid.to_string(),
            name: None,
            spec_id: known.spec_id,
            talent_set: known.talent_set,
            snapshot: None,
            bear_form: bear,
        });
    }
}

#[derive(Clone)]
struct BossTail {
    hostile: HashSet<String>,
    end: Timestamp,
}

#[derive(Clone)]
struct OpenFight {
    summary: FightSummary,
    /// Every hostile NPC seen in advanced info or hit by damage, by GUID.
    hostile: HashMap<String, HostileUnit>,
    player_names: HashMap<String, String>,
    /// The pull before its key was started again (reconnect, /reload): its `ENCOUNTER_END`
    /// may have been missed offline, so an incomplete pull ends here.
    resume: Option<PullSnapshot>,
    /// The combat pull that began right before `ENCOUNTER_START` and shares this pull's index.
    lead: Option<Lead>,
    encounter_end: Option<Timestamp>,
}

/// A combat pull as listed when `ENCOUNTER_START` ended it, and the enemies it engaged.
#[derive(Clone)]
struct Lead {
    pull: ClosedCombat,
    enemies: Vec<String>,
}

impl Lead {
    fn fought_only(&self, hostile: &HashMap<String, HostileUnit>) -> bool {
        self.enemies.iter().all(|guid| hostile.contains_key(guid))
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct HostileUnit {
    current_hp: u64,
    max_hp: u64,
    damage_taken: u64,
}

impl OpenFight {
    /// The pull as of now, to cut it back to later; `unhandled` is the index's count.
    fn snapshot(&self, unhandled: &BTreeMap<String, u64>) -> PullSnapshot {
        PullSnapshot {
            summary: self.summary.clone(),
            hostile: self.hostile.clone(),
            player_names: self.player_names.clone(),
            unhandled_in_fights: unhandled.clone(),
        }
    }

    fn observe(&mut self, event: &CombatEvent<'_>) {
        for unit in [&event.source, &event.target] {
            if unit.is_player()
                && let Some(name) = unit.name
                && !self.player_names.contains_key(unit.guid)
            {
                self.player_names
                    .insert(unit.guid.to_string(), name.to_string());
            }
        }
        if let Some(info) = &event.advanced {
            let unit = [&event.target, &event.source]
                .into_iter()
                .find(|unit| unit.guid == info.info_guid);
            if let Some(unit) = unit
                && unit.is_hostile()
                && !unit.is_player()
            {
                let unit = self.hostile_unit(info.info_guid);
                unit.current_hp = info.current_hp;
                unit.max_hp = info.max_hp;
            }
        }
        if let Some(damage) = counted_damage(event)
            && event.target.is_hostile()
            && !event.target.is_player()
        {
            self.hostile_unit(event.target.guid).damage_taken += damage;
        }
        if let CombatKind::UnitDied { .. } = event.kind
            && let Some(unit) = self.hostile.get_mut(event.target.guid)
        {
            unit.current_hp = 0;
        }
    }

    fn hostile_unit(&mut self, guid: &str) -> &mut HostileUnit {
        if !self.hostile.contains_key(guid) {
            self.hostile
                .insert(guid.to_string(), HostileUnit::default());
        }
        self.hostile.get_mut(guid).expect("inserted above")
    }

    fn finish(mut self, outcome: Outcome) -> FightSummary {
        let summary = &mut self.summary;
        summary.outcome = outcome;
        let end = self.encounter_end.unwrap_or(summary.end);
        summary.duration_ms = u64::try_from(end.millis_since(summary.start)).unwrap_or(0);
        summary.boss_hp_percent = match outcome {
            Outcome::Kill => Some(0.0),
            Outcome::Wipe | Outcome::Incomplete | Outcome::Ended => boss_hp_percent(&self.hostile),
        };
        for entry in &mut summary.roster {
            entry.name = self.player_names.get(&entry.guid).cloned();
        }
        self.summary
    }
}

/// An open pull as of an earlier line: everything later lines may change in its summary,
/// including the index's count of unhandled events, which only the open pull adds to.
#[derive(Clone)]
struct PullSnapshot {
    summary: FightSummary,
    hostile: HashMap<String, HostileUnit>,
    player_names: HashMap<String, String>,
    unhandled_in_fights: BTreeMap<String, u64>,
}

/// A run's `CHALLENGE_MODE_END` that came while one of its boss pulls was open.
#[derive(Clone)]
struct HeldEnd {
    end: ChallengeModeEnd,
    at: Timestamp,
    /// Lines seen since the END.
    lines: u32,
    /// The pull as of the line before the END: where it ends if its `ENCOUNTER_END` does
    /// not come in time, without what the lines meanwhile did to it.
    pull: PullSnapshot,
    /// The run's end at its END, whenever the pull ends.
    run_end: Timestamp,
    run_end_offset: u64,
}

/// Bosses are the units with at least a fifth of the top damage taken and a quarter of the
/// top max HP, so councils count every boss but idle encounter NPCs and adds do not.
fn boss_hp_percent(units: &HashMap<String, HostileUnit>) -> Option<f32> {
    let top_damage = units
        .values()
        .map(|unit| unit.damage_taken)
        .max()
        .filter(|&damage| damage > 0)?;
    let top_max_hp = units.values().map(|unit| unit.max_hp).max()?;
    let (current, max) = units
        .values()
        .filter(|unit| {
            unit.max_hp > 0
                && unit.damage_taken.saturating_mul(5) >= top_damage
                && unit.max_hp.saturating_mul(4) >= top_max_hp
        })
        .fold((0u64, 0u64), |(c, m), unit| {
            (c + unit.current_hp, m + unit.max_hp)
        });
    (max > 0).then(|| (current as f64 * 100.0 / max as f64) as f32)
}
