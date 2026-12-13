import { Fragment, type KeyboardEvent, type ReactNode, useEffect, useId, useRef, useState } from 'react';
import type { FilterOption } from '../../api/types';
import { useDismiss } from '../../hooks/useDismiss';
import type { PickerSection } from './pickerModel';

/** A picker's open state and search; `onClosed` resets what else the open menu held. */
export function usePickerMenu(onClosed?: () => void) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState('');
  const root = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const menuId = useId();
  const dismiss = () => {
    setOpen(false);
    setQuery('');
    onClosed?.();
  };
  const close = () => {
    dismiss();
    button.current?.focus();
  };
  useDismiss(root, open, { onDismiss: dismiss, onEscape: close });
  const toggle = () => (open ? close() : setOpen(true));
  return { open, toggle, close, query, setQuery, root, button, menuId };
}

interface Props {
  id: string;
  label: string;
  searchLabel: string;
  query: string;
  onQuery: (query: string) => void;
  onSearchEnter: () => void;
  allLabel: string;
  onPickAll: () => void;
  sections: PickerSection[];
  renderOption: (option: FilterOption) => ReactNode;
  className?: string;
}

/** The open picker: a search, the "All …" entry and the options by section; the arrow keys move through its choices. */
export function PickerMenu(props: Props) {
  const { id, label, searchLabel, query, onQuery, onSearchEnter, allLabel, onPickAll, sections, renderOption, className } = props;
  const pop = useRef<HTMLDivElement>(null);
  const search = useRef<HTMLInputElement>(null);

  useEffect(() => {
    search.current?.focus();
  }, []);

  function onKeyDown(event: KeyboardEvent<HTMLDivElement>) {
    if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
    const items = [...(pop.current?.querySelectorAll<HTMLButtonElement>('button[data-pick]') ?? [])];
    if (items.length === 0) return;
    event.preventDefault();
    const at = items.indexOf(document.activeElement as HTMLButtonElement);
    const next = event.key === 'ArrowDown' ? (at + 1) % items.length : at <= 0 ? items.length - 1 : at - 1;
    items[next].focus();
  }

  return (
    <div
      ref={pop}
      id={id}
      className={className ? `picker-pop ${className}` : 'picker-pop'}
      role="dialog"
      aria-label={label}
      tabIndex={-1}
      onKeyDown={onKeyDown}
    >
      <input
        ref={search}
        type="search"
        className="picker-search"
        placeholder={searchLabel}
        aria-label={searchLabel}
        value={query}
        onChange={(e) => onQuery(e.target.value)}
        onKeyDown={(e) => e.key === 'Enter' && onSearchEnter()}
      />
      <button type="button" data-pick className="picker-all" onClick={onPickAll}>
        {allLabel}
      </button>
      <div className="picker-list">
        {sections.map((section) => (
          <section key={section.title || 'all'} aria-label={section.title || label}>
            {section.title && <h3 className="cap picker-head">{section.title}</h3>}
            <div className={section.title ? 'picker-grid' : 'picker-col'}>
              {section.options.map((option) => (
                <Fragment key={JSON.stringify(option.value)}>{renderOption(option)}</Fragment>
              ))}
            </div>
          </section>
        ))}
      </div>
    </div>
  );
}
