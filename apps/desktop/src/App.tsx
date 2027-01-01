import { Redirect, Route, Switch, useLocation } from 'wouter-preact';
import { useEffect } from 'preact/hooks';
import { useSignal } from '@preact/signals';
import { getVersion } from '@tauri-apps/api/app';
import { useTranslation } from 'react-i18next';
import { DesktopShell, Notice, Rail, Toast, useAnnouncer, type RailItem } from '@thaumic-cast/ui';
import { CastPageBar } from './components/cast/CastPageBar';
import { Cast } from './views/Cast';
import { Speakers } from './views/Speakers';
import { Server } from './views/Server';
import { Settings } from './views/Settings';
import { NotFound } from './views/NotFound';
import { Onboarding } from './views/Onboarding';
import { useOnboarding } from './hooks/useOnboarding';
import { useHashScroll } from './hooks/useHashScroll';
import { useCastWords } from './hooks/useCastWords';
import { useCastFocus } from './lib/cast-focus';
import { joinSentences } from './lib/words';
import {
  barJob,
  canCastApps,
  castsHere,
  spoken,
  startCastListener,
  watchCanCastApps,
} from './state/cast';
import {
  castingSpeakers,
  loadDriftCorrection,
  loadPlatform,
  speakerSettingsWait,
  startNetworkServices,
  startRoomListener,
  startSpeakerNoticeListener,
  toast,
} from './state/store';

/**
 * Root application component.
 *
 * Renders onboarding for first-time users, otherwise the window (DesktopShell): the Rail,
 * the current view, and the toast row.
 * @returns The rendered App component
 */
export function App() {
  const { t } = useTranslation();
  const words = useCastWords();
  const { say } = words;
  const { say: announce } = useAnnouncer();
  const { isLoading, isComplete } = useOnboarding();
  const [location, navigate] = useLocation();
  const version = useSignal('');
  const ready = useSignal(false);
  const canCast = canCastApps.value;

  // Enable hash-based scrolling for client-side navigation
  useHashScroll();

  // Start network services when onboarding is already complete (returning users)
  useEffect(() => {
    if (isComplete) {
      startNetworkServices();
      startSpeakerNoticeListener();
      startRoomListener();
      if (canCast) startCastListener();
    }
  }, [isComplete, canCast]);

  // The first page and its bar depend on these, so nothing is drawn before they are answered. A
  // later "yes" to casting adds the Cast page and moves nobody.
  useEffect(() => {
    void Promise.all([loadPlatform(), loadDriftCorrection(), watchCanCastApps()]).then(() => {
      ready.value = true;
    });
  }, []);

  // Before the shell is drawn: its own focus keeper comes second (lib/cast-focus.ts).
  useCastFocus();

  useEffect(
    () =>
      spoken.subscribe((next) => {
        if (!next) return;
        // Said once: subscribing again, as a change of language does, starts with the last value.
        spoken.value = null;
        announce(say(next));
      }),
    [announce, say],
  );

  useEffect(() => {
    getVersion()
      .then((v) => {
        version.value = v;
      })
      .catch(() => undefined);
  }, []);

  // A Toast is about what was just done; leaving the view clears it.
  useEffect(() => {
    toast.value = null;
  }, [location]);

  // So does the next action: any control pressed outside the toast row (M-toast).
  useEffect(() => {
    const onPress = (event: Event): void => {
      const target = event.target instanceof Element ? event.target : null;
      if (!toast.value || !target || target.closest('[data-toast-row]')) return;
      if (target.closest('button, a[href], input, select, summary')) toast.value = null;
    };
    document.addEventListener('click', onPress, true);
    return () => document.removeEventListener('click', onPress, true);
  }, []);

  if (isLoading || !ready.value) {
    return null;
  }

  // Show onboarding for first-time users
  if (!isComplete) {
    return <Onboarding />;
  }

  const items: RailItem[] = [
    ...(canCast ? [{ href: '/cast', icon: 'cast', label: t('start_casting') } as const] : []),
    { href: '/rooms', icon: 'speaker', label: t('nav.speakers') },
    { href: '/server', icon: 'server', label: t('nav.server') },
    { href: '/settings', icon: 'settings', label: t('nav.settings') },
  ];

  const shownToast = toast.value;
  const job = barJob.value;
  // Said under Settings for as long as a speaker that plays has older settings than those saved.
  const waiting =
    location === '/settings' && speakerSettingsWait.value ? castsHere.value.length : 0;

  return (
    <DesktopShell
      wide={location === '/rooms'}
      rail={
        <Rail
          brand={{
            name: t('app.title'),
            version: version.value
              ? t('settings.about_version', { version: version.value })
              : undefined,
            lit: castingSpeakers.value.size > 0,
          }}
          items={items}
          current={location}
          onNavigate={navigate}
          navLabel={t('app.title')}
        />
      }
      toast={
        shownToast && (
          <Toast
            text={joinSentences(shownToast.words.map(say))}
            action={shownToast.onUndo && { label: t('undo'), onAction: shownToast.onUndo }}
            onDismiss={() => {
              toast.value = null;
            }}
            dismissLabel={t('dismiss')}
          />
        )
      }
      bar={canCast && location === '/cast' && job && <CastPageBar job={job} words={words} />}
      notice={
        waiting > 0 && <Notice tone="info" text={t('next_cast_notice', { count: waiting })} />
      }
    >
      <Switch>
        <Route path="/">
          <Redirect to={canCast ? '/cast' : '/rooms'} replace />
        </Route>
        {canCast && <Route path="/cast" component={Cast} />}
        <Route path="/rooms" component={Speakers} />
        <Route path="/server" component={Server} />
        <Route path="/settings" component={Settings} />
        <Route component={NotFound} />
      </Switch>
    </DesktopShell>
  );
}
