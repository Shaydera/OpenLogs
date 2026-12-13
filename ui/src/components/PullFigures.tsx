import { bossHpLabel, type PullStatus, type PullView } from '../pulls/groupPulls';

const FILL: Record<PullStatus, string> = { kill: 'fill-kill', wipe: 'fill-wipe', incomplete: 'fill-wipe', ended: 'fill-abort', aborted: 'fill-abort' };

/** Boss HP at the end of a pull as a bar and a value; inside a run the boss name comes first. */
export function PullHp({ pull, name }: { pull: PullView; name?: string }) {
  return (
    <span className="hp">
      {name && <span className="run-boss">{name}</span>}
      <span className="bar" style={{ flex: 1 }}>
        <span className={FILL[pull.status]} style={{ width: `${pull.hpBarPercent}%` }} />
      </span>
      <span className="num hp-value">{bossHpLabel(pull)}</span>
    </span>
  );
}
