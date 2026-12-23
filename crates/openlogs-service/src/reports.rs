use openlogs_analysis::{
    ActorId, Attribution, Dimension, Fight, Overkill, ReportFilter, Scope, UnitRef,
};
use openlogs_gamedata::{ChannelSpells, Curated, SpellClasses};
use openlogs_index::DataGame;

use crate::auras_dto::{AuraKindDto, AurasReportDto, auras_report_dto};
use crate::casts_dto::{CastsReportDto, casts_report_dto};
use crate::compare_dto::{PullComparisonDto, pull_comparison_dto};
use crate::detail_dto::{AbilityDetailDto, TargetDetailDto, ability_detail_dto, target_detail_dto};
use crate::interrupts_dto::{InterruptsReportDto, interrupts_report_dto};
use crate::meter_dto::{MeterCategoryDto, MeterDto, meter_dto};
use crate::overview_dto::{QuickOverviewDto, quick_overview_dto};
use crate::overview_player_dto::{
    PlayerOverviewDto, SetupTableDto, player_overview_dto, setup_table_dto,
};
use crate::player_dto::{MetricDto, PlayerDetailDto, player_detail_dto};
use crate::recap_dto::{DeathsReportDto, deaths_report_dto};
use crate::replay_dto::{ReplayDto, replay_dto};
use crate::report_dto::{
    AttributionDto, DamageReportDto, DamageTakenReportDto, FilterDto, HealingReportDto,
    damage_report_dto, healing_report_dto, taken_report_dto, taken_set_part_dto,
};
use crate::resources_dto::{ResourcesReportDto, resources_report_dto};
use crate::scope_dto::{
    BreakdownDto, DimensionDto, FilterOptionDto, ScopeDto, ScopeMetricDto, breakdown_dto,
    option_dto,
};
use crate::views_dto::{
    EventsPageDto, PageDto, TimelineDto, ViewOptionsDto, WindowDto, events_page_dto, timeline_dto,
};

/// The overview of a pull; without a filter, of the whole pull.
pub fn quick_overview(
    fight: &Fight,
    curated: &Curated,
    filter: Option<FilterDto>,
) -> QuickOverviewDto {
    let filter = filter.map(|f| f.for_fight(fight));
    let cut_ms = filter.and_then(|f| f.cut_ms(fight));
    let filter = filter.map_or_else(
        || ReportFilter::whole(Attribution::Augmented),
        |f| f.to_filter(fight),
    );
    let overview = openlogs_analysis::quick_overview_in(fight, curated, &filter);
    quick_overview_dto(fight, curated, &overview, cut_ms)
}

pub fn damage_done(fight: &Fight, filter: FilterDto) -> DamageReportDto {
    damage_report_dto(
        fight,
        &openlogs_analysis::damage_done(fight, &filter.to_filter(fight)),
    )
}

/// One pull's part of a set's damage report, to be merged with [`crate::Merge`].
pub fn damage_done_set_part(fight: &Fight, filter: FilterDto) -> DamageReportDto {
    damage_report_dto(
        fight,
        &openlogs_analysis::damage_done_set_part(fight, &filter.to_filter(fight)),
    )
}

pub fn healing(fight: &Fight, filter: FilterDto) -> HealingReportDto {
    healing_report_dto(
        fight,
        &openlogs_analysis::healing(fight, &filter.to_filter(fight)),
    )
}

/// One pull's part of a set's damage-taken report, to be merged with [`crate::Merge`].
pub fn damage_taken_set_part(fight: &Fight, filter: FilterDto) -> DamageTakenReportDto {
    taken_set_part_dto(
        fight,
        &openlogs_analysis::damage_taken(fight, &filter.to_filter(fight)),
    )
}

pub fn damage_taken(fight: &Fight, filter: FilterDto) -> DamageTakenReportDto {
    taken_report_dto(
        fight,
        &openlogs_analysis::damage_taken(fight, &filter.to_filter(fight)),
    )
}

pub fn player_detail(
    fight: &Fight,
    curated: &Curated,
    player: u32,
    metric: MetricDto,
    filter: FilterDto,
    scope: ScopeDto,
) -> Result<PlayerDetailDto, String> {
    let detail = openlogs_analysis::player_detail(
        fight,
        curated,
        player,
        metric.to_metric(),
        &filter.to_filter(fight),
        &scope.to_scope(),
    )
    .ok_or_else(|| format!("Actor {player} is not a player of this pull"))?;
    Ok(player_detail_dto(
        fight,
        curated,
        &detail,
        metric,
        filter.attribution,
    ))
}

/// The player's setup and small breakdowns; the breakdowns follow the filter's time range and
/// death cutoff, never a target or ability selection.
pub fn player_overview(
    fight: &Fight,
    curated: &Curated,
    player: u32,
    filter: FilterDto,
    game: DataGame,
    setup_supported: bool,
) -> Result<PlayerOverviewDto, String> {
    let filter = filter.to_filter(fight);
    let overview = openlogs_analysis::player_overview(fight, curated, player, &filter)
        .ok_or_else(|| format!("Actor {player} is not a player of this pull"))?;
    let own = Scope {
        source: vec![UnitRef::Player(player)],
        ..Scope::default()
    };
    let kicks = openlogs_analysis::interrupts_report(fight, &filter, &own, Dimension::Ability);
    Ok(player_overview_dto(
        fight,
        curated,
        &overview,
        &kicks,
        game,
        setup_supported,
    ))
}

/// Every player's setup in the pull.
pub fn setup_table(fight: &Fight, game: DataGame, setup_supported: bool) -> SetupTableDto {
    setup_table_dto(fight, game, setup_supported)
}

#[allow(clippy::too_many_arguments)]
pub fn ability_detail(
    fight: &Fight,
    curated: &Curated,
    player: u32,
    spell: u32,
    pet: Option<&str>,
    metric: MetricDto,
    filter: FilterDto,
    scope: ScopeDto,
) -> Result<AbilityDetailDto, String> {
    let detail = openlogs_analysis::ability_detail(
        fight,
        curated,
        player,
        spell,
        pet,
        metric.to_metric(),
        &filter.to_filter(fight),
        &scope.to_scope(),
    )
    .ok_or_else(|| format!("Actor {player} is not a player of this pull"))?;
    Ok(ability_detail_dto(fight, &detail, metric))
}

/// An empty `name` opens the enemy that took the most damage.
pub fn target_detail(
    fight: &Fight,
    name: String,
    filter: FilterDto,
    scope: ScopeDto,
) -> Result<TargetDetailDto, String> {
    let filter = filter.to_filter(fight);
    let enemies = openlogs_analysis::enemy_groups(fight, &filter);
    let name = if name.is_empty() {
        enemies
            .first()
            .map(|g| g.name.clone())
            .ok_or("This pull has no enemies that took damage")?
    } else {
        name
    };
    let detail = openlogs_analysis::target_detail(fight, &name, &filter, &scope.to_scope())
        .ok_or_else(|| format!("No enemy named {name} in this pull"))?;
    Ok(target_detail_dto(fight, &detail, &enemies))
}

pub fn deaths(
    fight: &Fight,
    curated: &Curated,
    filter: FilterDto,
    scope: ScopeDto,
) -> DeathsReportDto {
    let report = openlogs_analysis::deaths_report(
        fight,
        curated,
        &filter.to_filter(fight),
        &scope.to_scope(),
    );
    deaths_report_dto(fight, curated, &report)
}

pub fn replay(
    fight: &Fight,
    curated: &Curated,
    channels: &ChannelSpells,
    spell_classes: &SpellClasses,
    instance_id: u32,
    advanced_logging: bool,
) -> ReplayDto {
    replay_dto(
        fight,
        &openlogs_analysis::replay(fight, curated, channels, spell_classes),
        instance_id,
        advanced_logging,
    )
}

pub fn replay_meter(
    fight: &Fight,
    filter: FilterDto,
    category: MeterCategoryDto,
    expand: Option<ActorId>,
) -> MeterDto {
    meter_dto(
        fight,
        &openlogs_analysis::meter(
            fight,
            &filter.to_filter(fight),
            category.to_category(),
            expand,
        ),
    )
}

pub fn casts(
    fight: &Fight,
    curated: &Curated,
    filter: FilterDto,
    scope: ScopeDto,
    group: DimensionDto,
    hide_procs: bool,
) -> CastsReportDto {
    casts_report_dto(
        fight,
        &openlogs_analysis::casts_report(
            fight,
            curated,
            &filter.to_filter(fight),
            &scope.to_scope(),
            group.to_dimension(),
            hide_procs,
        ),
    )
}

pub fn auras(
    fight: &Fight,
    filter: FilterDto,
    scope: ScopeDto,
    kind: AuraKindDto,
    group: DimensionDto,
) -> AurasReportDto {
    let filter = filter.to_filter(fight);
    auras_report_dto(
        fight,
        &filter,
        &openlogs_analysis::auras_report(
            fight,
            &filter,
            &scope.to_scope(),
            kind.to_aura_type(),
            group.to_dimension(),
        ),
    )
}

pub fn interrupts(
    fight: &Fight,
    filter: FilterDto,
    scope: ScopeDto,
    group: DimensionDto,
) -> InterruptsReportDto {
    interrupts_report_dto(
        fight,
        &openlogs_analysis::interrupts_report(
            fight,
            &filter.to_filter(fight),
            &scope.to_scope(),
            group.to_dimension(),
        ),
    )
}

pub fn resources(fight: &Fight, filter: FilterDto, scope: ScopeDto) -> ResourcesReportDto {
    resources_report_dto(
        fight,
        &openlogs_analysis::resources_report(fight, &filter.to_filter(fight), &scope.to_scope()),
    )
}

/// Two pulls compared as a whole, each ended at its own `death_cutoff`th player death (the time
/// range never applies).
pub fn compare_pulls(
    curated: &Curated,
    a: (u32, &Fight),
    b: (u32, &Fight),
    attribution: AttributionDto,
    include_overkill: bool,
    death_cutoff: Option<u32>,
) -> PullComparisonDto {
    let comparison = openlogs_analysis::compare_pulls(
        a.1,
        b.1,
        curated,
        attribution.to_attribution(),
        Overkill::included_if(include_overkill),
        death_cutoff,
    );
    pull_comparison_dto(curated, a, b, &comparison)
}

pub fn breakdown_report(
    fight: &Fight,
    curated: &Curated,
    filter: FilterDto,
    scope: ScopeDto,
    metric: ScopeMetricDto,
    group: DimensionDto,
) -> BreakdownDto {
    let breakdown = openlogs_analysis::breakdown(
        fight,
        curated,
        &filter.to_filter(fight),
        &scope.to_scope(),
        metric.to_metric(),
        group.to_dimension(),
    );
    breakdown_dto(fight, &breakdown)
}

pub fn filter_options(
    fight: &Fight,
    curated: &Curated,
    filter: FilterDto,
    scope: ScopeDto,
    metric: ScopeMetricDto,
    dimension: DimensionDto,
) -> Vec<FilterOptionDto> {
    openlogs_analysis::filter_options(
        fight,
        curated,
        &filter.to_filter(fight),
        &scope.to_scope(),
        metric.to_metric(),
        dimension.to_dimension(),
    )
    .iter()
    .map(|option| option_dto(fight, option))
    .collect()
}

/// One page of the tab's events in the range.
pub fn events(
    fight: &Fight,
    curated: &Curated,
    filter: FilterDto,
    scope: ScopeDto,
    metric: ScopeMetricDto,
    options: ViewOptionsDto,
    page: PageDto,
) -> EventsPageDto {
    let page = openlogs_analysis::events(
        fight,
        curated,
        &filter.to_filter(fight),
        &scope.to_scope(),
        metric.to_metric(),
        &options.to_options(),
        page.to_page(),
    );
    events_page_dto(fight, &page)
}

/// The tab's timeline marks in `window`, in lanes by `lanes` (or its fallback).
#[allow(clippy::too_many_arguments)]
pub fn timeline(
    fight: &Fight,
    curated: &Curated,
    channels: &ChannelSpells,
    filter: FilterDto,
    scope: ScopeDto,
    metric: ScopeMetricDto,
    lanes: DimensionDto,
    options: ViewOptionsDto,
    window: WindowDto,
) -> TimelineDto {
    let timeline = openlogs_analysis::timeline(
        fight,
        curated,
        channels,
        &filter.to_filter(fight),
        &scope.to_scope(),
        metric.to_metric(),
        lanes.to_dimension(),
        &options.to_options(),
        window.to_window(),
    );
    let bosses: &[_] = if metric == ScopeMetricDto::Resources {
        &timeline.bosses
    } else {
        &[]
    };
    timeline_dto(fight, &timeline, bosses)
}
