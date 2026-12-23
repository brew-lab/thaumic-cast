import type { JSX } from 'preact';
import { useEffect, useRef } from 'preact/hooks';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { createLogger } from '@thaumic-cast/shared';
import { Card, Field, Select, useAnnouncer } from '@thaumic-cast/ui';
import type { CastWords } from '../../hooks/useCastWords';
import type { AppTrouble } from '../../lib/cast-apps';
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

const log = createLogger('Cast');

/** The line under the app for each reason it cannot be cast; none while the first list comes. */
const REASONS: Record<AppTrouble, string | null> = {
  asking: null,
  empty: 'cast.no_apps',
  missing: 'cast.app_missing',
  blocked: 'cast.app_blocked',
  failed: 'cast.list_failed',
};

/** The value of "Choose an app", which is no app. */
const NO_APP = '';

/** The value of the chosen app while it is not in the list. */
const MISSING = 'missing';

/** How often the list is asked for: no event says that an app has opened or closed. */
const LIST_INTERVAL_MS = 2000;

/**
 * Whether the window can be seen. The webview is not told of a window that is in the tray, nor
 * always of one that is minimised, so `document.hidden` alone would say yes all day.
 * @returns False when nobody can see it; true also when the system does not say
 */
async function isWindowShown(): Promise<boolean> {
  if (document.hidden) return false;
  try {
    const main = getCurrentWindow();
    const [visible, minimized] = await Promise.all([main.isVisible(), main.isMinimized()]);
    return visible && !minimized;
  } catch (error) {
    log.debug('The window does not say whether it shows:', error);
    return true;
  }
}

/**
 * Keeps the list up to date while it shows. An open list is left alone under the pointer; one
 * cannot stay open while the window is away, so coming back always asks: an app was just opened.
 */
function useOpenApps(): void {
  useEffect(() => {
    let gone = false;
    let asking = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const isDue = async (): Promise<boolean> => {
      const used = document.activeElement?.id === APP_ID && castView.peek().apps !== null;
      return !used && (await isWindowShown());
    };
    // The next turn is set once this one has its answer, so a slow list never has two waiting.
    const ask = async (wanted?: () => Promise<boolean>): Promise<void> => {
      if (asking) return;
      asking = true;
      clearTimeout(timer);
      if (!wanted || (await wanted())) await refreshApps();
      asking = false;
      if (!gone) timer = setTimeout(() => void ask(isDue), LIST_INTERVAL_MS);
    };
    const onReturn = (): void => void ask();
    void ask();
    window.addEventListener('focus', onReturn);
    return () => {
      gone = true;
      clearTimeout(timer);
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
  const reasonKey = problem && REASONS[problem];
  const reason = reasonKey && t(reasonKey, { app: name });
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
