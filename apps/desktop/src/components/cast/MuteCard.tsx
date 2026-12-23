import type { JSX } from 'preact';
import { useEffect, useRef } from 'preact/hooks';
import { Card, Switch, useAnnouncer } from '@thaumic-cast/ui';
import type { CastWords } from '../../hooks/useCastWords';
import { setMute } from '../../state/cast';
import { appCasts } from '../../state/store';
import styles from './Cast.module.css';

/**
 * The mute: one choice for all of this window's casts, and the page's last card.
 * @param props - Component props
 * @param props.words - The words
 * @returns The Card
 */
export function MuteCard({ words: { t } }: { words: CastWords }): JSX.Element {
  const { say } = useAnnouncer();
  const { on, failed } = appCasts.value.mute;
  // The switch shows how it still is: on, if Windows would not unmute.
  const failure = failed ? t(on ? 'cast.unmute_failed' : 'cast.mute_failed') : undefined;
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!failure) return;
    say(failure);
    // The reason is the card's last line: brought into view for the one who pressed.
    if (ref.current?.contains(document.activeElement)) {
      ref.current.scrollIntoView({ block: 'nearest' });
    }
  }, [failure, say]);
  return (
    <div ref={ref} class={styles.anchor}>
      <Card>
        <Switch
          label={t('cast.mute')}
          description={t('cast.mute_description')}
          checked={on}
          onChange={setMute}
          error={failure}
        />
      </Card>
    </div>
  );
}
