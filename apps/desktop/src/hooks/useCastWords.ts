import { useMemo } from 'preact/hooks';
import { useTranslation } from 'react-i18next';
import type { GroupVolumeStrings, RoomPickerStrings, StartLevelStrings } from '@thaumic-cast/ui';
import { platform } from '../state/store';
import { listFormat, sayWords, type Translate, type Words } from '../lib/words';

/** The words the Cast page's components take. */
export interface CastWords {
  /** Translates a key with its values. */
  t: Translate;
  /** Translates words chosen by a rule. */
  say: (words: Words) => string;
  /** Joins names into a list: "Kitchen and Patio". */
  list: (names: readonly string[]) => string;
  /** The picker's words. */
  picker: RoomPickerStrings;
  /** A cast's volume words. */
  group: GroupVolumeStrings;
}

/**
 * Gathers the Cast page's words, as the extension's popup does (`useWords`). On a Mac, a string
 * that has a `_macos` form is said in that.
 * @returns The words
 */
export function useCastWords(): CastWords {
  const { t: translate, i18n } = useTranslation();
  const context = platform.value === 'macos' ? 'macos' : undefined;
  return useMemo(() => {
    const t: Translate = (key, params) => translate(key, { ...params, context });
    const list = listFormat(i18n.language);
    const start: StartLevelStrings = {
      label: (name) => t('start_level_speaker', { name }),
      caption: (now, level) => t('start_level_caption', { now, start: level }),
      capped: (now, limit) => t('start_level_capped', { now, limit }),
      cappedFrom: (now) => t('start_level_capped_from', { now }),
      nowShort: (now) => t('start_level_now_short', { now }),
      levelNow: (level) => t('room_level_now', { level }),
      startsAt: (level) => t('start_level_starts_at', { start: level }),
      unknown: (limit) =>
        limit === null ? t('volume_not_known') : t('start_level_unknown', { limit }),
      fixed: t('volume_fixed'),
      fixedSpoken: t('volume_fixed_hint'),
    };
    const roomsCount = (count: number): string => t('rooms_count', { count });
    return {
      t,
      say: (words) => sayWords(words, t, list),
      list,
      picker: {
        legend: t('target_speaker'),
        rooms: t('rooms_label'),
        chosen: (count, total) => t('rooms_chosen', { count, total }),
        roomsCount,
        findRoom: t('find_room'),
        clearSearch: t('clear_search'),
        hiddenChosen: (count) => t('hidden_chosen', { count }),
        // Sets cannot be saved here, and nothing waits for a companion.
        saveSet: '',
        nameSet: '',
        save: '',
        cancel: t('cancel'),
        waiting: '',
        empty: `${t('speakers.none')} ${t('speakers.scan_hint')}`,
        loading: t('loading_speakers'),
        start,
      },
      group: {
        mute: (name) => t('mute_speaker', { name }),
        volume: (name) => t('volume_speaker', { name }),
        unknown: t('volume_not_known'),
        fixed: t('volume_fixed_hint'),
        remove: (name) => t('remove_speaker', { name }),
        joining: (name) => t('room_joining', { name }),
        dismiss: t('dismiss'),
        muted: t('volume_summary_muted'),
        condition: (name, word) => t('room_condition', { name, word }),
        roomsCount,
        addRoom: t('add_room'),
        addLegend: t('add_to_cast'),
        start,
      },
    };
  }, [translate, i18n.language, context]);
}
