import type { ReactNode } from 'react';
import type { Dispel, Interrupt, OverviewAbility, PlayerDeath, PlayerOverview } from '../../../api/types';
import { spellIcon } from '../../../icons';
import { formatAmount, formatEventTime, formatInteger } from '../../../i18n/format';
import { type MessageKey, t } from '../../../i18n/i18n';
import { type FightTab, useApp } from '../../../store';
import { kickUnitLabel } from '../../filters/labels';
import { GameIcon } from '../../GameIcon';
import { classColor } from '../../overview/players';
import { abilityRowLabel, hitIcon, hitName, reportSpellName, sourceLabel, type SpellNames } from '../../reports/reportData';
import { type SpellLine, SpellList, takenLine } from '../SpellList';

const TOP_DAMAGE = 6;
const TOP_HEALING = 5;
const TOP_TAKEN = 6;

const abilityLine =
  (spells: SpellNames) =>
  (row: OverviewAbility): SpellLine => ({
    name: abilityRowLabel(row, spells, row.pets),
    icon: row.kind === 'unmatched' ? null : spellIcon(row.spellId),
    amount: row.amount,
  });

function Panel({ title, count, link, children }: { title: string; count: string; link: ReactNode; children: ReactNode }) {
  return (
    <section className="panel panel-clip" aria-label={title}>
      <div className="panel-head panel-head-tight panel-head-baseline">
        <h2 className="h2">
          {title} <span className="num h2-count">{count}</span>
        </h2>
        {link}
      </div>
      {children}
    </section>
  );
}

function PanelLink({ label, onClick }: { label: MessageKey; onClick: () => void }) {
  return (
    <button type="button" className="panel-link" onClick={onClick}>
      {t(label)}
    </button>
  );
}

export function OverviewBreakdowns({ overview }: { overview: PlayerOverview }) {
  const setPlayerView = useApp((s) => s.setPlayerView);
  const setTab = useApp((s) => s.setTab);
  const openTab = (tab: FightTab) => () => void setTab(tab);
  const { spells } = overview;
  const color = classColor(overview.player.classToken);
  return (
    <>
      <div className="po-row">
        <Panel
          title={t('tabs.damageDone')}
          count={formatAmount(overview.damage.total)}
          link={<PanelLink label="setup.damageLink" onClick={() => void setPlayerView('damage')} />}
        >
          <SpellList
            lines={overview.damage.rows.map(abilityLine(spells))}
            label={t('tabs.damageDone')}
            empty={t('setup.noAbilities')}
            fillColor={color}
            total={overview.damage.total}
            top={TOP_DAMAGE}
          />
        </Panel>
        <Panel
          title={t('tabs.healing')}
          count={formatAmount(overview.healing.total)}
          link={<PanelLink label="setup.healingLink" onClick={() => void setPlayerView('healing')} />}
        >
          <SpellList
            lines={overview.healing.rows.map(abilityLine(spells))}
            label={t('tabs.healing')}
            empty={t('setup.noAbilities')}
            fillColor={color}
            total={overview.healing.total}
            top={TOP_HEALING}
          />
        </Panel>
        <Panel
          title={t('tabs.damageTaken')}
          count={formatAmount(overview.taken.total)}
          link={<PanelLink label="setup.takenLink" onClick={openTab('taken')} />}
        >
          <SpellList
            lines={overview.taken.rows.map(takenLine(spells))}
            label={t('tabs.damageTaken')}
            empty={t('player.noTaken')}
            fillClass="lst-fill-taken"
            total={overview.taken.total}
            top={TOP_TAKEN}
          />
        </Panel>
      </div>
      <div className="po-row">
        <Panel
          title={t('tabs.deaths')}
          count={formatInteger(overview.deaths.length)}
          link={<PanelLink label="setup.deathsLink" onClick={openTab('deaths')} />}
        >
          {overview.deaths.length === 0 ? (
            <p className="muted pad">{t('setup.noDeaths')}</p>
          ) : (
            overview.deaths.map((death) => <DeathLine key={death.t} death={death} player={overview.player.actorId} spells={spells} />)
          )}
        </Panel>
        <Panel
          title={t('kicks.interrupts')}
          count={formatInteger(overview.interrupts.length)}
          link={<PanelLink label="setup.interruptsLink" onClick={openTab('interrupts')} />}
        >
          {overview.interrupts.length === 0 ? (
            <p className="muted pad">{t('setup.noInterrupts')}</p>
          ) : (
            overview.interrupts.map((kick, index) => <InterruptLine key={index} kick={kick} spells={spells} />)
          )}
        </Panel>
        <Panel
          title={t('kicks.dispels')}
          count={formatInteger(overview.dispels.length)}
          link={<PanelLink label="setup.dispelsLink" onClick={openTab('interrupts')} />}
        >
          {overview.dispels.length === 0 ? (
            <p className="muted pad">{t('setup.noDispels')}</p>
          ) : (
            overview.dispels.map((dispel, index) => <DispelLine key={index} dispel={dispel} spells={spells} />)
          )}
        </Panel>
      </div>
    </>
  );
}

function EventLine({ time, icon, name, sub, action }: { time: number; icon: ReactNode; name: string; sub: ReactNode; action?: ReactNode }) {
  return (
    <div className="po-event">
      <span className="num po-event-time">{formatEventTime(time)}</span>
      {icon}
      <span className="po-event-text">
        <span className="po-event-name">{name}</span>
        <span className="po-event-sub">{sub}</span>
      </span>
      {action}
    </div>
  );
}

function DeathLine({ death, player, spells }: { death: PlayerDeath; player: number; spells: SpellNames }) {
  const openDeathRecap = useApp((s) => s.openDeathRecap);
  const kb = death.killingBlow;
  const name = kb ? hitName(kb, (id) => reportSpellName(spells, id)) : t('deaths.noLethalHit');
  return (
    <EventLine
      time={death.t}
      icon={kb ? <GameIcon name={name} icon={hitIcon(kb)} /> : <span className="ph-ico" aria-hidden="true" />}
      name={name}
      sub={
        kb && (
          <>
            {sourceLabel(kb)} · <span className="num">{formatAmount(kb.amount)}</span>
          </>
        )
      }
      action={
        <button type="button" className="panel-link" onClick={() => void openDeathRecap(player, death.t)}>
          {t('setup.recap')}
          <span className="sr-only"> {formatEventTime(death.t)}</span>
        </button>
      }
    />
  );
}

function InterruptLine({ kick, spells }: { kick: Interrupt; spells: SpellNames }) {
  const kicked = reportSpellName(spells, kick.interruptedId);
  return (
    <EventLine
      time={kick.t}
      icon={<GameIcon name={kicked} icon={spellIcon(kick.interruptedId)} />}
      name={kicked}
      sub={`${kickUnitLabel(kick.target)} · ${reportSpellName(spells, kick.spellId)}`}
    />
  );
}

function DispelLine({ dispel, spells }: { dispel: Dispel; spells: SpellNames }) {
  const removed = reportSpellName(spells, dispel.removedId);
  return (
    <EventLine
      time={dispel.t}
      icon={<GameIcon name={removed} icon={spellIcon(dispel.removedId)} />}
      name={removed}
      sub={
        <>
          {kickUnitLabel(dispel.target)}
          {dispel.stolen && <span className="rtag">{t('kicks.stolen')}</span>}
        </>
      }
    />
  );
}
