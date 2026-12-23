import type { JSX } from 'preact';
import { useEffect, useRef } from 'preact/hooks';
import { Card, Field, Select, useAnnouncer } from '@thaumic-cast/ui';
import type { CastWords } from '../../hooks/useCastWords';
import { APP_ID } from '../../lib/cast-focus';
import {
  appProblem,
  appToCast,
  castView,
  offeredApps,
  patchCast,
  refreshApps,
} from '../../state/cast';
import styles from './Cast.module.css';

/** The value of "Choose an app", which is no app. */
const NO_APP = '';

/** The value of the chosen app while it is not in the list. */
const MISSING = 'missing';

/** How often the list is asked for: no event says that an app has opened or closed. */
const LIST_INTERVAL_MS = 2000;

/**
 * Keeps the list up to date while it shows. An open list is left alone under the pointer; one
 * cannot stay open while the window is away, so coming back always asks: an app was just opened.
 */
function useOpenApps(): void {
  useEffect(() => {
    let asking = false;
    const ask = async (): Promise<void> => {
      if (asking) return;
      asking = true;
      await refreshApps();
      asking = false;
    };
    const askUnlessUsed = (): void => {
      const used = document.activeElement?.id === APP_ID && castView.peek().apps !== null;
      if (!used && !document.hidden) void ask();
    };
    const onReturn = (): void => void ask();
    void ask();
    const timer = setInterval(askUnlessUsed, LIST_INTERVAL_MS);
    window.addEventListener('focus', onReturn);
    return () => {
      clearInterval(timer);
      window.removeEventListener('focus', onReturn);
    };
  }, []);
}

/**
 * The app to cast, and one line under it: what the rooms will hear, or why it cannot be cast.
 * @param props - Component props
 * @param props.words - The words
 * @returns The Card
 */
export function AppCard({ words: { t } }: { words: CastWords }): JSX.Element {
  useOpenApps();
  const { say } = useAnnouncer();
  const { app } = castView.value;
  const problem = appProblem.value;
  const listed = offeredApps.value;
  const name = app?.name ?? '';
  const reason =
    problem === 'empty'
      ? t('cast.no_apps')
      : problem === 'missing'
        ? t('cast.app_missing', { app: name })
        : problem === 'blocked'
          ? t('cast.app_blocked', { app: name })
          : problem === 'failed'
            ? t('cast.list_failed')
            : null;
  // Said when it changes. The first answer is the page opening, which says nothing.
  const asking = problem === 'asking';
  const said = useRef(asking ? undefined : reason);
  useEffect(() => {
    if (asking) return;
    if (said.current !== undefined && said.current !== reason && reason) say(reason);
    said.current = reason;
  }, [asking, reason, say]);

  const options = listed.map(({ id, name: label, windowTitle }) => ({
    value: id,
    label: windowTitle ? `${label}: ${windowTitle}` : label,
  }));
  // Not in the list, or there is no list yet: its name still shows.
  const unlisted = app !== null && (problem === 'missing' || problem === 'failed' || asking);
  if (unlisted) {
    options.push({ value: MISSING, label: name });
    options.sort((a, b) => a.label.localeCompare(b.label));
  }
  const value = appToCast.value?.id ?? (unlisted ? MISSING : NO_APP);
  if (value === NO_APP) options.unshift({ value: NO_APP, label: t('cast.choose_app') });
  return (
    <div class={styles.anchor} data-picker="">
      <Card>
        <Field id={APP_ID} label={t('cast.app')} help={reason ?? t('cast.app_description')}>
          {(control) => (
            <Select
              {...control}
              size="md"
              value={value}
              options={options}
              onChange={(id) => {
                const picked = listed.find((a) => a.id === id);
                if (!picked) return;
                patchCast({
                  app: { key: picked.rememberKey, name: picked.name, id: picked.id },
                  failure: null,
                });
              }}
            />
          )}
        </Field>
      </Card>
    </div>
  );
}
