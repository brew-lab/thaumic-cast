import type { JSX } from 'preact';
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'preact/hooks';
import type { ActiveCast, PlaybackSession, Room, RoomId } from '@thaumic-cast/protocol';
import {
  castBarLines,
  castPlaysIn,
  holderOfRoom,
  liveRemoteSessions,
  getDisplaySubtitle,
  getDisplayTitle,
  planCast,
  plannedStartLevel,
  roomAvailability,
  roomLevel,
} from '@thaumic-cast/protocol';
import { DOWNLOAD_URL } from '@thaumic-cast/shared';
import {
  Badge,
  Button,
  CastBar,
  castHasMaster,
  Notice,
  PopupHeader,
  PopupShell,
  SectionHeader,
  StickyActionBar,
  TabCard,
  Toast,
  useAnnouncer,
  type GroupVolumeAddRoom,
  type GroupVolumeRoom,
  type NoticeSlotItem,
  type PickerRoom,
  type PopupConnection,
  type RoomPickerProps,
  type RoomUse,
} from '@thaumic-cast/ui';
import type {
  AddRoomsMessage,
  AddRoomsResponse,
  CastAutoStoppedMessage,
  ExtensionResponse,
  SpeakerRemovedMessage,
  SpeakerStopFailedMessage,
  StartCastMessage,
} from '../lib/messages';
import { autoStopMessageKey } from '../lib/auto-stop-message';
import { withEnding, type Ending } from '../lib/cast-endings';
import { offersLowDelay } from '../lib/low-delay-offer';
import { castBarFailure, placeNotices, type SlotPlan, type Words } from '../lib/popup-notices';
import {
  addableRooms,
  castRows,
  inCast,
  masterTargets,
  scaleLevels,
  stillNotJoined,
  undoLevels,
  type CastRow,
} from '../lib/popup-rooms';
import { pickerState } from '../lib/picker-state';
import { captureHealthAlert } from '../lib/popup-copy';
import { isWindowsPlatform } from '../lib/settings';
import { NO_REPLY_DISMISSED_KEY } from '../lib/speaker-notices';
import { startLimitOf } from '../lib/start-level';
import { noop } from '../lib/noop';
import { versionMismatchActionKey } from '../lib/versionCheck';
import { useChromeMessage } from './hooks/useChromeMessage';
import { useStorageListener } from './hooks/useStorageListener';
import { useCurrentTabState } from './hooks/useCurrentTabState';
import { useActiveTabId } from './hooks/useActiveTabId';
import { useActiveCasts } from './hooks/useActiveCasts';
import { useSonosState } from './hooks/useSonosState';
import { useConnectionStatus } from './hooks/useConnectionStatus';
import { useOnboarding } from './hooks/useOnboarding';
import { useCompanionVersion } from './hooks/useCompanionVersion';
import { useCaptureHealth } from './hooks/useCaptureHealth';
import { useSpeakerNotices } from './hooks/useSpeakerNotices';
import { useIngestGaps } from './hooks/useIngestGaps';
import { useCastMoved } from './hooks/useCastMoved';
import { useRooms } from './hooks/useRooms';
import { useRoomChoice } from './hooks/useRoomChoice';
import { useStartLevels } from './hooks/useStartLevels';
import { useCastSettings, type CastSettings } from './hooks/useCastSettings';
import { useAwayEvents } from './hooks/useAwayEvents';
import { useWords } from './hooks/useWords';
import { Onboarding } from './components/Onboarding';
import { CastTileView } from './components/CastTileView';
import { AwayLine } from './components/AwayLine';

/**
 * Opens the options page at one of its cards.
 * @param id - The card's id: `audio-advanced`, `about`
 */
function openOptionsAt(id: string): void {
  const page = chrome.runtime.getManifest().options_page ?? 'src/options/index.html';
  chrome.tabs.create({ url: chrome.runtime.getURL(`${page}#${id}`) });
}

/** The TabCard's id, so Stop can move focus to its heading (P-stop). */
const TAB_CARD_ID = 'this-tab';

/** "Cast this tab", so focus can come back to it. */
const CAST_THIS_TAB_ID = 'cast-this-tab';

/**
 * A row that joins waits this long for ADD_ROOMS to answer: longer than the background's own
 * worst case (it gives the offscreen document 30 s, start-level reads and a queued playback
 * start included), so a room that is only slow is not said to have failed.
 */
const JOIN_TIMEOUT_MS = 35_000;

/** Undo waits at most this long for the removal it undoes to land. */
const UNDO_WAIT_MS = 5_000;

/** A room joining a cast, until it plays in it or ADD_ROOMS answers. */
interface Joining {
  /** The room. */
  roomId: RoomId;
  /** Its name. */
  name: string;
  /** The level it joins at, or undefined while it is not known ("…"). */
  level?: number;
}

/** A room that did not join, until it does, or it is forgotten. */
interface JoinFailed {
  /** The room. */
  roomId: RoomId;
  /** Its name. */
  name: string;
  /** Its row line was dismissed (the status beside its name stays). */
  dismissed: boolean;
}

/** A note in a tile: a room that left the cast by itself (S7). */
interface TileNote {
  /** Its identity. */
  id: string;
  /** The room. */
  name: string;
  /** The shipped sentence's key. */
  key: string;
}

/** The Toast: one at a time, never on a timer (M-toast). */
interface ToastState {
  /** What happened. */
  text: string;
  /** The ending it tells, so a cast that ends for the same reason is told with it. */
  ended?: Ending;
  /**
   * Undo after removing a row: re-adds its rooms, each at its own old level, once the row's
   * target has left the cast.
   */
  undo?: { cast: ActiveCast; ip: string; roomIds: RoomId[]; levels: Record<RoomId, number> };
}

/**
 * Where focus lands once the casts change. After Stop (`stopped` has left the list), the title of
 * the `next` cast's tile, or the TabCard's heading with none left. After Cast (a cast not in
 * `before` has joined the list), that tile's title. Never a Stop: a second press would land on
 * it, and Stop has no Undo.
 */
type PendingFocus =
  | { kind: 'stop'; stopped: number; next: number | null }
  | { kind: 'cast'; before: ReadonlySet<number> };

/**
 * Main Extension Popup UI.
 * @returns The rendered popup application
 */
export function App(): JSX.Element | null {
  const {
    isLoading: onboardingLoading,
    isComplete: onboardingComplete,
    completeOnboarding,
    skipOnboarding,
  } = useOnboarding();
  const castSettings = useCastSettings();

  // P-states: nothing is painted until the stored state is read.
  if (onboardingLoading || !castSettings) return null;

  if (!onboardingComplete) {
    return <Onboarding onComplete={completeOnboarding} onSkip={skipOnboarding} />;
  }

  return <MainPopup {...castSettings} />;
}

/**
 * The popup (DESIGN.md L-popup): the PopupHeader, the one banner, the away
 * line, "Casting now" with a CastTile per cast, the TabCard while this tab is
 * not casting (its head alone while others cast, until "Cast this tab"), and
 * the StickyActionBar holding the Toast and the CastBar.
 * Every notice sits at its source (P-notices).
 * @param props - The cast settings
 * @param props.settings - The stored settings
 * @param props.codecSupport - What this browser encodes
 * @param props.chooseLowDelay - Chooses low delay for the next cast, or against it
 * @returns The rendered main popup
 */
function MainPopup({ settings, codecSupport, chooseLowDelay }: CastSettings): JSX.Element {
  const words = useWords();
  const { t, say: sayWords, list } = words;
  const { say } = useAnnouncer();

  // ── Sources ────────────────────────────────────────────────────────────
  const connection = useConnectionStatus();
  const connected = connection.phase === 'connected';
  // The companion plays the chosen rooms as one Sonos group; an older one casts whole groups.
  const regroup = connection.regroup === true;
  const { state: currentTab } = useCurrentTabState();
  const activeTabId = useActiveTabId();
  const { casts, loading: castsLoading, stopCast, removeSpeaker } = useActiveCasts();
  const castingIps = useMemo(() => casts.flatMap((cast) => cast.speakerIps), [casts]);
  const sonos = useSonosState();
  const rooms = useRooms(sonos.state);
  const choice = useRoomChoice(rooms, sonos.state, castingIps, !castsLoading);
  const start = useStartLevels();
  const limit = startLimitOf(settings) ?? null;
  const { companionAudio } = connection;
  const lowDelayOffered = useMemo(
    () => offersLowDelay(settings, codecSupport, companionAudio),
    [settings, codecSupport, companionAudio],
  );
  // The next cast is to have low delay.
  const lowDelay = lowDelayOffered && settings.lowDelayChosen;
  const { companion, hasMismatch, showMismatchWarning, dismissMismatchWarning } =
    useCompanionVersion(connection);
  const capture = useCaptureHealth();
  const speakerNotices = useSpeakerNotices(casts, sonos.speakerGroups, {
    companionAudio: companionAudio ?? null,
    appType: connection.appType,
  });
  const ingestGaps = useIngestGaps(casts, connection.appType);
  const castMoved = useCastMoved(casts);
  const away = useAwayEvents();

  // ── Popup state ────────────────────────────────────────────────────────
  const [castFailure, setCastFailure] = useState<{ lead: Words; text: Words } | null>(null);
  const [toast, setToast] = useState<ToastState | null>(null);
  const [tileOpen, setTileOpen] = useState<Record<number, boolean>>({});
  const [foldOpen, setFoldOpen] = useState<Record<number, boolean>>({});
  const [fineTuneOpen, setFineTuneOpen] = useState<Record<number, boolean>>({});
  const [addFor, setAddFor] = useState<number | null>(null);
  const [addChoice, setAddChoice] = useState<RoomId[]>([]);
  // Kept by stream and not by tab, as each belongs to one cast: a tab's next cast starts with none.
  const [joining, setJoining] = useState<Record<string, Joining[]>>({});
  const [joinFailed, setJoinFailed] = useState<Record<string, JoinFailed[]>>({});
  // A room is let go of in the render that has it in its cast, before the others have joined or
  // although it was said not to. Only hidden, its row would come back once it leaves the cast.
  const stillJoining = stillNotJoined(joining, casts, rooms);
  if (stillJoining !== joining) setJoining(stillJoining);
  const stillFailed = stillNotJoined(joinFailed, casts, rooms);
  if (stillFailed !== joinFailed) setJoinFailed(stillFailed);
  const [stopFailed, setStopFailed] = useState<Record<string, { dismissed: boolean }>>({});
  const [notes, setNotes] = useState<Record<string, TileNote[]>>({});
  const [noReplyDismissed, setNoReplyDismissed] = useState(false);
  // Kept in storage, so the toolbar badge drops it too, and the background can end it.
  useEffect(() => {
    chrome.storage.local
      .get(NO_REPLY_DISMISSED_KEY)
      .then((stored) => setNoReplyDismissed(stored[NO_REPLY_DISMISSED_KEY] === true))
      .catch(noop);
  }, []);
  useStorageListener<boolean>(NO_REPLY_DISMISSED_KEY, setNoReplyDismissed);
  const dismissNoReply = useCallback(() => {
    setNoReplyDismissed(true);
    chrome.storage.local.set({ [NO_REPLY_DISMISSED_KEY]: true }).catch(noop);
  }, []);
  // This tab's rooms are shown (P-picker): with no cast at all, or once they were asked for.
  const [picking, setPicking] = useState(false);
  const pickingAsked = useRef(false);
  // A cast was asked for and not answered: the bar is that cast's until then.
  const [starting, setStarting] = useState(false);
  const [pickerFold, setPickerFold] = useState(false);
  const [query, setQuery] = useState('');
  const pendingFocus = useRef<PendingFocus | null>(null);
  const castsNow = useRef(casts);
  castsNow.current = casts;
  const joiningNow = useRef(joining);
  joiningNow.current = joining;
  // The rooms this popup has cast to, by IP: a room it takes from another cast is the user's
  // own doing, seen on both tiles, so that cast's tile gets no "left this cast" note for it.
  const tookIps = useRef(new Set<string>());

  const rowsOf = useCallback((cast: ActiveCast) => castRows(cast, rooms), [rooms]);
  const roomsNameOf = useCallback(
    (cast: ActiveCast) =>
      rowsOf(cast)
        .map((row) => row.name)
        .join(' + '),
    [rowsOf],
  );

  /**
   * Says in the Toast that a cast ended, together with one it says it of already.
   * @param next - The ending
   */
  function sayEnded(next: Ending): void {
    setToast((shown) => {
      const ended = withEnding(shown?.ended, next);
      const why = t(ended.key, { ...ended.params, name: list(ended.blamed) });
      return { text: `${t('cast_ended', { name: ended.rooms.join(' + ') })}. ${why}`, ended };
    });
  }

  // ── Events while open ──────────────────────────────────────────────────
  useChromeMessage((message) => {
    const msg = message as { type: string };
    if (msg.type === 'CAST_AUTO_STOPPED') {
      const stopped = message as CastAutoStoppedMessage;
      if (stopped.reason === 'user_removed') return;
      sayEnded({
        key: autoStopMessageKey(stopped.reason, false),
        params: stopped.params,
        rooms: stopped.rooms,
        blamed: [stopped.name],
      });
    } else if (msg.type === 'SPEAKER_REMOVED') {
      const removed = message as SpeakerRemovedMessage;
      if (removed.reason === 'user_removed') return;
      if (removed.reason === 'speaker_taken_over' && tookIps.current.has(removed.speakerIp)) {
        return;
      }
      setNotes((prev) => ({
        ...prev,
        [removed.streamId]: [
          ...(prev[removed.streamId] ?? []),
          {
            id: `${removed.speakerIp}:${Date.now()}`,
            name: removed.name,
            key: autoStopMessageKey(removed.reason, true),
          },
        ],
      }));
    } else if (msg.type === 'SPEAKER_STOP_FAILED') {
      const failed = message as SpeakerStopFailedMessage;
      setStopFailed((prev) => ({ ...prev, [failed.speakerIp]: { dismissed: false } }));
    }
  });

  // A row line clears when its room leaves the cast; a cast's session state goes with it.
  useEffect(() => {
    setStopFailed((prev) =>
      Object.fromEntries(Object.entries(prev).filter(([ip]) => castingIps.includes(ip))),
    );
    const live = new Set(casts.map((cast) => cast.tabId));
    if (addFor !== null && !live.has(addFor)) setAddFor(null);
  }, [casts]);

  // In a layout effect, so it runs before PopupShell's focus keeper catches what went. It is
  // spent once the change lands, and only takes focus that has fallen to the page: focus a key
  // has moved on in the meantime stays, and nothing moves it later.
  useLayoutEffect(() => {
    const focus = pendingFocus.current;
    if (!focus) return;
    const started =
      focus.kind === 'cast' ? casts.find((cast) => !focus.before.has(cast.tabId)) : undefined;
    const landed =
      focus.kind === 'cast' ? started : !casts.some((cast) => cast.tabId === focus.stopped);
    if (!landed) return;
    // The cast that was next may have gone too, while this Stop ran: then the first that's left.
    const tabId =
      focus.kind === 'cast'
        ? started?.tabId
        : casts.some((cast) => cast.tabId === focus.next)
          ? focus.next
          : casts[0]?.tabId;
    pendingFocus.current = null;
    const active = document.activeElement;
    if (active && active !== document.body) return;
    // A tile's title is a heading on a single cast, else the disclosure that holds it.
    const target =
      tabId === null || tabId === undefined
        ? document.getElementById(TAB_CARD_ID)?.querySelector<HTMLElement>('h2')
        : document
            .getElementById(`cast-${tabId}`)
            ?.querySelector<HTMLElement>('h3, button[aria-expanded]');
    target?.focus();
  }, [casts]);

  // "Cast this tab" goes as its rooms come, and Cancel as they go, so focus moves on with them.
  useLayoutEffect(() => {
    if (!pickingAsked.current) return;
    pickingAsked.current = false;
    if (!picking) {
      document.getElementById(CAST_THIS_TAB_ID)?.focus();
      return;
    }
    const card = document.getElementById(TAB_CARD_ID);
    card?.querySelector<HTMLElement>('h2')?.focus({ preventScroll: true });
    card?.scrollIntoView({ block: 'start' });
  }, [picking]);

  // Add mode closes once no room is left to add (the last one joined, or every other room
  // went into the cast another way): "Add a room" is gone with it.
  const addingTo = casts.find((cast) => cast.tabId === addFor);
  const nothingToAdd =
    addingTo !== undefined &&
    addableRooms(
      addingTo,
      rooms,
      (joining[addingTo.streamId] ?? []).map((j) => j.roomId),
    ).length === 0;
  useEffect(() => {
    if (nothingToAdd) setAddFor(null);
  }, [nothingToAdd]);

  // ── Notices at their source ────────────────────────────────────────────
  const frameDrops = captureHealthAlert(isWindowsPlatform());
  const placed = placeNotices({
    connection,
    casts,
    speakers: speakerNotices.notices,
    // A row whose target is in no room of the household has dropped off the network.
    missing:
      connected && rooms.length > 0
        ? casts.flatMap((cast) =>
            rowsOf(cast)
              .filter((row) => row.roomIds.length === 0)
              .map((row) => ({ speakerIp: row.ip, name: row.name })),
          )
        : [],
    gaps: ingestGaps.notices,
    moved: castMoved.notices,
    capture:
      capture.showAlert && capture.tabId !== null
        ? { tabId: capture.tabId, key: frameDrops.key, hasAction: frameDrops.hasAction }
        : null,
    oldCompanion:
      showMismatchWarning && companion
        ? {
            appVersion: companion.appVersion,
            actionKey: versionMismatchActionKey(companion.appType),
          }
        : null,
    noReplyDismissed,
  });

  const openSettings = useCallback(() => {
    chrome.runtime.openOptionsPage();
  }, []);
  const openAudioSettings = useCallback(() => openOptionsAt('audio-advanced'), []);
  // While an update exists, Settings is marked and opens on About, where the update's link is.
  const updateAvailable = hasMismatch && connected;
  const openAbout = useCallback(() => openOptionsAt('about'), []);
  const openReleases = useCallback(() => {
    chrome.tabs.create({ url: DOWNLOAD_URL });
  }, []);

  /**
   * A slot item as NoticeSlot takes it.
   * @param item - The placed item
   * @returns The item
   */
  const slotItem = (item: SlotPlan): NoticeSlotItem => ({
    id: item.id,
    tone: item.tone,
    lead: sayWords(item.lead),
    text: item.text && sayWords(item.text),
    details: item.details && {
      label: t('details'),
      content: item.details.map(sayWords).join(' '),
    },
    action: item.action && {
      label: sayWords(item.action.label),
      onClick: item.action.kind === 'open_settings' ? openSettings : openAudioSettings,
    },
    onDismiss:
      item.source.kind === 'missing'
        ? undefined
        : () => {
            if (item.source.kind === 'speaker') speakerNotices.dismiss(item.source.speakerIp);
            else if (item.source.kind === 'gaps') ingestGaps.dismiss(item.source.streamId);
            else if (item.source.kind === 'moved') castMoved.dismiss(item.source.streamId);
            else capture.dismiss();
          },
  });

  // ── Actions ────────────────────────────────────────────────────────────

  /**
   * Adds rooms to a running cast: they show "Joining…" until it answers, and a
   * row line for each that did not join.
   * @param cast - The cast
   * @param ids - The rooms
   * @param levels - Their start levels, by room id (hand-set, or the old level for Undo)
   * @returns Resolves when the background answers, or after the join timeout
   */
  const addRooms = useCallback(
    async (cast: ActiveCast, ids: RoomId[], levels: Record<RoomId, number>): Promise<void> => {
      const { tabId, streamId } = cast;
      const adding = ids.flatMap((id) => rooms.find((room) => room.id === id) ?? []);
      if (adding.length === 0) return;
      setJoinFailed((prev) => ({
        ...prev,
        [streamId]: (prev[streamId] ?? []).filter((f) => !ids.includes(f.roomId)),
      }));
      const asked = adding.map((room): Joining => ({
        roomId: room.id,
        name: room.name,
        // Until the companion reads it: where the picker says it starts, else the limit.
        level:
          plannedStartLevel(
            roomLevel(room, sonos.state).now,
            limit ?? undefined,
            levels[room.id],
          ) ??
          limit ??
          undefined,
      }));
      setJoining((prev) => ({
        ...prev,
        [streamId]: [...(prev[streamId] ?? []).filter((j) => !ids.includes(j.roomId)), ...asked],
      }));
      const message: AddRoomsMessage = {
        type: 'ADD_ROOMS',
        payload: { tabId, roomIds: ids, startLevels: levels },
      };
      const answer = await Promise.race<AddRoomsResponse | null>([
        chrome.runtime.sendMessage(message).catch(() => null),
        new Promise((resolve) => setTimeout(() => resolve(null), JOIN_TIMEOUT_MS)),
      ]);
      const joined = new Set(
        (answer?.rooms ?? []).filter((room) => room.joined).map((room) => room.roomId),
      );
      // The answer is for the rooms still waiting for it: one that has joined since may have left
      // again, and may have been added once more, which has an answer of its own.
      const failed = asked.filter(
        (j) => !joined.has(j.roomId) && joiningNow.current[streamId]?.includes(j),
      );
      setJoining((prev) => ({
        ...prev,
        [streamId]: (prev[streamId] ?? []).filter((j) => !asked.includes(j)),
      }));
      const arrived = adding.filter((room) => joined.has(room.id));
      // The row said "is joining…"; say that it joined (a failure says so on its row).
      if (arrived.length > 0) {
        say(t('rooms_joined', { count: arrived.length, names: list(arrived.map((r) => r.name)) }));
      }
      if (failed.length > 0) {
        setJoinFailed((prev) => ({
          ...prev,
          [streamId]: [
            ...(prev[streamId] ?? []),
            ...failed.map(({ roomId, name }) => ({ roomId, name, dismissed: false })),
          ],
        }));
      }
    },
    [rooms, sonos.state, limit],
  );

  const handleCast = useCallback(async (): Promise<void> => {
    setToast(null);
    setCastFailure(null);
    const roomIds = choice.choice;
    if (roomIds.length === 0) return;
    for (const room of rooms) if (roomIds.includes(room.id)) tookIps.current.add(room.ip);
    // Set before asking: the new list can arrive before the answer does.
    pendingFocus.current = { kind: 'cast', before: new Set(casts.map((cast) => cast.tabId)) };
    setStarting(true);
    const message: StartCastMessage = {
      type: 'START_CAST',
      payload: { roomIds, startLevels: start.levelsFor(roomIds), lowDelay },
    };
    try {
      const response: ExtensionResponse = await chrome.runtime.sendMessage(message);
      if (!response?.success) {
        pendingFocus.current = null;
        if (response?.error === autoStopMessageKey('stream_ended', false)) {
          // Somebody stopped it as it started: not a failure.
          const names = rooms.filter((room) => roomIds.includes(room.id)).map((room) => room.name);
          sayEnded({ key: response.error, rooms: names, blamed: names });
          return;
        }
        setCastFailure(castBarFailure(response?.error, response?.errorParams ?? {}));
        return;
      }
      // Hand-set levels are for this cast only.
      start.clear(roomIds);
      // A room that did not start gets the row line a room that did not join gets, with Try
      // again.
      const { streamId, notJoined = [] } = response;
      const missed = notJoined.flatMap((id) => rooms.find((room) => room.id === id) ?? []);
      if (streamId !== undefined && missed.length > 0) {
        setJoinFailed((prev) => ({
          ...prev,
          [streamId]: missed.map((room) => ({
            roomId: room.id,
            name: room.name,
            dismissed: false,
          })),
        }));
      }
    } catch {
      pendingFocus.current = null;
      setCastFailure(castBarFailure(undefined));
    } finally {
      setStarting(false);
    }
  }, [choice.choice, start, rooms, casts, lowDelay]);

  const handleStop = useCallback(
    async (cast: ActiveCast): Promise<void> => {
      setToast(null);
      const index = casts.findIndex((c) => c.tabId === cast.tabId);
      const next = casts[index + 1] ?? casts[index - 1];
      pendingFocus.current = { kind: 'stop', stopped: cast.tabId, next: next?.tabId ?? null };
      const stopped = await stopCast(cast.tabId).catch(() => false);
      if (!stopped) {
        // The cast still runs, so focus stays on its Stop and a later change must not move it.
        // Stop has no failed words (P-stop): the Toast says so, and is announced.
        pendingFocus.current = null;
        setToast({ text: t('cast_stop_failed', { name: roomsNameOf(cast) }) });
        throw new Error('stop_failed');
      }
      // P-stop: no Undo after Stop; the Announcer says it.
      say(t('cast_stopped', { name: roomsNameOf(cast) }));
    },
    [casts, roomsNameOf, stopCast, say, t],
  );

  /**
   * A cast's title, as its Stop names it.
   * @param cast - The cast
   * @returns The title
   */
  function castTitle(cast: ActiveCast): string {
    return cast.captureMode === 'browser'
      ? t('whole_browser')
      : getDisplayTitle(cast.mediaState, t('untitled_page'));
  }

  const handleRemove = useCallback(
    (cast: ActiveCast, row: CastRow) => {
      setToast({
        text: t('room_left_cast', { name: row.name }),
        undo:
          row.roomIds.length > 0
            ? {
                cast,
                ip: row.ip,
                roomIds: row.roomIds,
                levels: undoLevels(row, rooms, sonos.state, cast.syncSpeakers),
              }
            : undefined,
      });
      void removeSpeaker(cast.tabId, row.ip);
    },
    [rooms, sonos.state, removeSpeaker, t],
  );

  /**
   * Waits until a target has left a cast (the removal Undo undoes has landed), or the cast
   * has gone, for at most {@link UNDO_WAIT_MS}.
   * @param streamId - The cast's stream: its tab may have another cast by now
   * @param ip - The target
   * @returns Whether the cast is still there, once the wait is over
   */
  const leftCast = (streamId: string, ip: string): Promise<boolean> =>
    new Promise((resolve) => {
      const until = Date.now() + UNDO_WAIT_MS;
      const look = (): void => {
        const cast = castsNow.current.find((c) => c.streamId === streamId);
        if (cast?.speakerIps.includes(ip) && Date.now() <= until) setTimeout(look, 100);
        else resolve(cast !== undefined);
      };
      look();
    });

  // ── This tab ──────────────────────────────────────────────────────────
  const browserMode = settings.captureMode === 'browser';
  const ownCast = casts.find((cast) =>
    browserMode ? cast.captureMode === 'browser' : cast.tabId === currentTab?.tabId,
  );
  const thisTabCasting = ownCast !== undefined;
  const showTabCard = !thisTabCasting && (browserMode || currentTab !== null);
  // With other tabs casting, their casts fill the popup: the rooms would open under them, out
  // of view of the Cast that acts on them. Rooms already shown stay when another tab starts to
  // cast, as someone may be choosing.
  const noCasts = casts.length === 0;
  // Once the last cast ends the picker waits for `picking`, which comes with the rooms it chooses:
  // drawn before that, it would say them as a choice the user made.
  const showPicker = showTabCard && (picking || (noCasts && !choice.ready));
  /** Shows the picker as on open: folded, no search to hide a chosen room, no level set by hand. */
  const freshPicker = (): void => {
    start.clear(rooms.map((room) => room.id));
    setPickerFold(false);
    setQuery('');
  };
  const hadFocus = document.activeElement !== document.body;
  useLayoutEffect(() => {
    if (castsLoading) return;
    if (!noCasts) {
      if (thisTabCasting) setPicking(false);
      return;
    }
    // The picker comes back with Last cast's rooms. In one open all along, someone may be
    // choosing; and until the sets are read there is no choice to change.
    if (!picking && choice.ready) {
      choice.comeBack();
      freshPicker();
    }
    setPicking(true);
  }, [castsLoading, noCasts, thisTabCasting]);

  // A last cast that ended by itself took focus with its tile, or with "Cast this tab" as the
  // picker takes its place.
  useLayoutEffect(() => {
    if (castsLoading || !noCasts) return;
    if (hadFocus && document.activeElement === document.body) {
      document.getElementById(TAB_CARD_ID)?.querySelector<HTMLElement>('h2')?.focus();
    }
  }, [castsLoading, noCasts, showPicker]);

  /**
   * The cast a room plays in, or is on its way into.
   * @param room - The room
   * @returns The cast, or undefined for a room in none of this browser's casts
   */
  const holderOf = (room: Room): ActiveCast | undefined =>
    casts.find(
      (cast) => inCast(cast, room) || joining[cast.streamId]?.some((j) => j.roomId === room.id),
    );

  // Another client's cast is known only by its sessions, which all carry the same stand-in id.
  const others = liveRemoteSessions(sonos.state);
  const sessionIn = (room: Room): PlaybackSession | undefined =>
    holderOfRoom(room, others, (session) => [session.speakerIp]);

  // A room another cast takes while it is ticked here is unticked, so that one press does not
  // take it back. One it held already was ticked on purpose.
  const heldElsewhere = rooms
    .filter((room) => {
      const holder = holderOf(room);
      return holder ? holder !== ownCast : sessionIn(room) !== undefined;
    })
    .map((room) => room.id);
  const heldBefore = useRef<RoomId[]>([]);
  useLayoutEffect(() => {
    const taken = heldElsewhere.filter((id) => !heldBefore.current.includes(id));
    heldBefore.current = heldElsewhere;
    if (taken.length === 0) return;
    taken.forEach((id) => choice.toggle(id, false));
    setAddChoice((prev) => prev.filter((id) => !taken.includes(id)));
  }, [heldElsewhere.join()]);

  /**
   * Shows this tab's rooms while other tabs cast, or puts them away. Either way they are
   * chosen afresh.
   * @param open - Show them
   */
  const askPicker = (open: boolean): void => {
    pickingAsked.current = true;
    setCastFailure(null);
    setPicking(open);
    choice.reopen(rooms.filter((room) => !holderOf(room)));
    freshPicker();
  };

  // By the cast first: the speakers' groups catch up a moment after a room joins one.
  const doing = (room: Room) =>
    holderOf(room) ? 'casting' : roomAvailability(room, sonos.state, castingIps);
  const linesFor = (ids: RoomId[], together: boolean, withLowDelay = false): string[] =>
    castBarLines(
      planCast(ids, rooms, { regroup: together, transport: sonos.state.transportStates }),
      rooms,
      doing,
      (room) => holderOf(room) ?? sessionIn(room)?.streamId,
      list,
      { lowDelay: withLowDelay },
    ).map(sayWords);

  const pickRow = (room: Room, checked: boolean, onChecked: (on: boolean) => void): PickerRoom => {
    const availability = doing(room);
    // A room of a cast says which one holds it.
    const holder = holderOf(room);
    // The desktop app's casts on this computer are the user's own too, and say which app it is.
    const app = availability === 'remote_cast' ? sessionIn(room)?.app : undefined;
    const title = holder ? castTitle(holder) : app;
    // A room in one of this browser's casts has its own level followed: read
    // that, so it says what its CastTile row says.
    const level = roomLevel(room, sonos.state, holder !== undefined && inCast(holder, room));
    let use: RoomUse | undefined;
    // Not connected, who plays or casts where is last known, not now: the row does not say it.
    if (connected && availability !== 'available') {
      use = availability === 'casting' || app ? { by: 'cast', title } : { by: 'other' };
    }
    return {
      room: { id: room.id, name: room.name },
      grouped:
        room.groupedWith.length > 0
          ? t('room_grouped_with', { names: list(room.groupedWith) })
          : undefined,
      use,
      level: { now: level.now, fixed: level.fixed, set: start.levels[room.id] },
      limit,
      checked,
      onCheckedChange: onChecked,
      startOpen: start.isOpen(room.id),
      onStartOpenChange: (open) => start.setOpen(room.id, open),
      onStartSet: (value) => start.set(room.id, value),
    };
  };

  const pickerShows = pickerState({
    phase: connection.phase,
    networkHealth: connection.networkHealth,
    loading: sonos.loading,
    rooms: rooms.length,
    chosen: choice.ready,
  });

  const chosenRooms = rooms.filter((room) => choice.choice.includes(room.id));
  // With nothing to choose (no rooms, still asking, not connected) the picker says why. The rooms
  // can be there a moment before the companion has answered, as the popup opens: then the line
  // says where the cast plays, and no more, as the rows give no status.
  const castLines =
    pickerShows !== 'ready'
      ? []
      : choice.choice.length === 0
        ? [t('error_no_speakers_selected')]
        : connected
          ? linesFor(choice.choice, regroup, lowDelay)
          : [sayWords(castPlaysIn(chosenRooms, rooms, list, lowDelay))];

  const tabMedia = browserMode
    ? {
        kind: 'browser' as const,
        title: t('whole_browser'),
        subtitle: t('capture_mode_browser_enable'),
      }
    : {
        kind: 'tab' as const,
        art: currentTab?.metadata?.artwork || currentTab?.tabFavicon,
        title: currentTab ? getDisplayTitle(currentTab, t('untitled_page')) : '',
        subtitle: currentTab ? (getDisplaySubtitle(currentTab) ?? '') : '',
      };

  const tabPicker: RoomPickerProps | undefined = showPicker
    ? {
        rooms: rooms.map((room) =>
          pickRow(room, choice.choice.includes(room.id), (on) => choice.toggle(room.id, on)),
        ),
        sets: choice.sets.map((set) => ({
          id: set.id,
          name:
            set.kind === 'last'
              ? t('last_cast')
              : set.kind === 'everywhere'
                ? t('everywhere')
                : (set.name ?? ''),
          kind: set.kind,
          // Every set's label is its room count (owner), a saved set's too.
          trail: t('rooms_count', { count: set.present.length }),
          pressed: set.pressed,
          description:
            set.missing.length > 0
              ? t('set_partial', {
                  count: set.present.length,
                  missing: t('set_partial_missing', {
                    count: set.missing.length,
                    names: list(set.missing.map((ref) => ref.name)),
                  }),
                  rest: list(set.present.map((room) => room.name)),
                })
              : undefined,
        })),
        onSet: choice.chooseSet,
        foldOpen: pickerFold,
        onFoldChange: setPickerFold,
        query,
        onQuery: setQuery,
        save: {
          ...choice.save,
          error: choice.save.error ? t(choice.save.error) : undefined,
        },
        state: pickerShows,
        // The speakers answered with a refusal, so "no speaker answered" would be wrong.
        strings:
          placed.banner?.id === 'upnp_disabled'
            ? { ...words.picker, empty: t('notice_lead_upnp_disabled') }
            : words.picker,
      }
    : undefined;

  // ── Casting now ───────────────────────────────────────────────────────
  const addCast = casts.find((cast) => cast.tabId === addFor) ?? null;

  const castVolume = (cast: ActiveCast, rows: CastRow[]) => {
    const tabId = cast.tabId;
    const playingRows: GroupVolumeRoom[] = rows.map((row) => {
      const failed = stopFailed[row.ip];
      const condition = placed.conditions[row.ip];
      return {
        room: { id: row.ip, name: row.name },
        volume: sonos.getVolume(row.ip),
        muted: sonos.getMuted(row.ip),
        fixed: sonos.getVolumeFixed(row.ip),
        onVolume: (volume) => void sonos.setVolume(row.ip, volume),
        onMute: (muted) => void sonos.setMuted(row.ip, muted),
        onRemove: () => handleRemove(cast, row),
        status: failed
          ? { tone: 'danger', label: t('badge_still_playing') }
          : condition
            ? { tone: 'warning', label: sayWords(condition.label) }
            : undefined,
        failure:
          failed && !failed.dismissed
            ? {
                lead: t('room_still_playing', { name: row.name }),
                retry: {
                  label: t('try_again'),
                  onAction: () => removeSpeaker(tabId, row.ip),
                },
                onDismiss: () =>
                  setStopFailed((prev) => ({ ...prev, [row.ip]: { dismissed: true } })),
              }
            : undefined,
      };
    });
    const joiningRows: GroupVolumeRoom[] = (joining[cast.streamId] ?? []).map((j) => ({
      room: { id: j.roomId, name: j.name },
      muted: false,
      onVolume: () => {},
      onMute: () => {},
      joining: { level: j.level },
      status: { tone: 'busy', label: t('badge_joining') },
    }));
    const failedRows: GroupVolumeRoom[] = (joinFailed[cast.streamId] ?? []).flatMap((f) => {
      const room = rooms.find((r) => r.id === f.roomId);
      if (!room) return [];
      const forget = () => {
        setJoinFailed((prev) => ({
          ...prev,
          [cast.streamId]: (prev[cast.streamId] ?? []).filter((x) => x.roomId !== f.roomId),
        }));
        // It may still join.
        void removeSpeaker(tabId, room.ip);
      };
      return [
        {
          room: { id: f.roomId, name: f.name },
          volume: sonos.getVolume(room.coordinatorIp),
          muted: sonos.getMuted(room.coordinatorIp),
          fixed: sonos.getVolumeFixed(room.coordinatorIp),
          onVolume: (volume) => void sonos.setVolume(room.coordinatorIp, volume),
          onMute: (muted) => void sonos.setMuted(room.coordinatorIp, muted),
          onRemove: forget,
          outside: true,
          status: { tone: 'danger', label: t('badge_did_not_join') },
          failure: f.dismissed
            ? undefined
            : {
                lead: t('room_join_failed', { name: f.name }),
                retry: {
                  label: t('try_again'),
                  onAction: () => addRooms(cast, [f.roomId], {}),
                },
                onDismiss: () =>
                  setJoinFailed((prev) => ({
                    ...prev,
                    [cast.streamId]: (prev[cast.streamId] ?? []).map((x) =>
                      x.roomId === f.roomId ? { ...x, dismissed: true } : x,
                    ),
                  })),
              },
        },
      ];
    });

    // Played as one Sonos group, the rooms in it move by the group's volume; every other
    // target (all of them on a cast to separate groups by an older companion, or a room still
    // joining) moves by the same ratio here.
    const { joined, solo } = masterTargets(cast, rooms);
    const [coordinator] = joined;
    // GroupVolume leaves joining and did-not-join rows out of the master's name and level.
    const master = castHasMaster(playingRows.length, failedRows.length, joiningRows.length)
      ? {
          onVolume: (volume: number) => {
            const parts = coordinator === undefined ? solo : [coordinator, ...solo];
            const next = scaleLevels(
              parts.map((ip) => sonos.getVolume(ip)),
              volume,
            );
            parts.forEach((ip, i) => {
              if (ip === coordinator) void sonos.setSyncGroupVolume(ip, next[i]);
              else void sonos.setVolume(ip, next[i]);
            });
          },
          onMute: (muted: boolean) => {
            if (coordinator !== undefined) void sonos.setSyncGroupMuted(coordinator, muted, joined);
            solo.forEach((ip) => void sonos.setMuted(ip, muted));
          },
        }
      : undefined;

    // Every room it could take: none, and there is no "Add a room" (no new string).
    const addable = addableRooms(
      cast,
      rooms,
      (joining[cast.streamId] ?? []).map((j) => j.roomId),
    );
    const addList: GroupVolumeAddRoom[] =
      addFor === tabId
        ? addable.map((room) =>
            pickRow(room, addChoice.includes(room.id), (on) =>
              setAddChoice((prev) =>
                on
                  ? [...prev.filter((id) => id !== room.id), room.id]
                  : prev.filter((id) => id !== room.id),
              ),
            ),
          )
        : [];

    return {
      rooms: [...playingRows, ...failedRows, ...joiningRows],
      master,
      expanded: foldOpen[tabId] ?? false,
      onExpandedChange: (open: boolean) => setFoldOpen((prev) => ({ ...prev, [tabId]: open })),
      add:
        placed.disconnected || addable.length === 0
          ? undefined
          : {
              open: addFor === tabId,
              onOpenChange: (open: boolean) => {
                setAddChoice([]);
                setAddFor(open ? tabId : null);
                if (!open) return;
                // The list stays in view when another cast is listed, and folds this tile.
                setTileOpen((prev) => ({ ...prev, [tabId]: true }));
                // The bar has one job at a time, and a start is one until it is answered.
                if (starting) return;
                setCastFailure(null);
                setPicking(false);
                start.clear(rooms.map((room) => room.id));
              },
              rooms: addList,
            },
      // The fold counts rooms, not rows: a Sonos group cast as one row is several rooms.
      strings: {
        ...words.group,
        roomsCount: () =>
          t('rooms_count', {
            count:
              rows.reduce((sum, row) => sum + Math.max(1, row.roomIds.length), 0) +
              failedRows.length +
              joiningRows.length,
          }),
      },
    };
  };

  const tiles = casts.map((cast) => {
    const rows = rowsOf(cast);
    const single = casts.length === 1;
    const open = single || (tileOpen[cast.tabId] ?? cast.tabId === currentTab?.tabId);
    const tileNotes = notes[cast.streamId] ?? [];
    return (
      <CastTileView
        key={cast.tabId}
        id={`cast-${cast.tabId}`}
        cast={cast}
        roomsName={rows.map((row) => row.name).join(' + ')}
        onItsTab={cast.tabId === activeTabId}
        open={open}
        onOpenChange={
          single
            ? undefined
            : (next) => {
                setTileOpen((prev) => ({ ...prev, [cast.tabId]: next }));
                // Its list folds with it, so the bar is not left adding rooms out of view.
                if (!next && addFor === cast.tabId) setAddFor(null);
              }
        }
        onStop={() => handleStop(cast)}
        volume={castVolume(cast, rows)}
        notices={{
          items: (placed.slots[cast.tabId] ?? []).map(slotItem),
          openLabel: (lead) => t('notice_open_cast', { lead }),
          dismissLabel: t('dismiss'),
        }}
        notes={tileNotes.map((note) => ({
          id: note.id,
          tone: 'info',
          lead: t('room_left_cast', { name: note.name }),
          details: { label: t('details'), content: t(note.key, { name: note.name }) },
          onDismiss: () =>
            setNotes((prev) => ({
              ...prev,
              [cast.streamId]: (prev[cast.streamId] ?? []).filter((n) => n.id !== note.id),
            })),
          dismissLabel: t('dismiss'),
        }))}
        words={words}
        fineTuneOpen={fineTuneOpen[cast.tabId] ?? false}
        onFineTuneChange={(next) => setFineTuneOpen((prev) => ({ ...prev, [cast.tabId]: next }))}
      />
    );
  });

  // ── The bar ───────────────────────────────────────────────────────────
  const addCount = addChoice.length;
  const barCommon = {
    busyLabel: t('starting'),
    dismissLabel: t('dismiss'),
    // A start that failed is said in whichever form the bar has by then.
    failure: castFailure
      ? {
          lead: sayWords(castFailure.lead),
          text: sayWords(castFailure.text),
          onDismiss: () => setCastFailure(null),
        }
      : undefined,
  };
  const castBar =
    addCast && !starting ? (
      <CastBar
        {...barCommon}
        key="add"
        label={addCount > 0 ? t('add_n_rooms', { count: addCount }) : t('add_room')}
        name={
          addCount > 0
            ? t('add_n_rooms_to', { count: addCount, title: castTitle(addCast) })
            : undefined
        }
        // The rooms being added say what they leave and restart, as Cast's do.
        lines={linesFor(addChoice, regroup && addCast.syncSpeakers)}
        disabled={addCount === 0}
        cancel={{
          label: t('cancel'),
          onCancel: () => {
            setAddFor(null);
            setAddChoice([]);
          },
        }}
        onAction={async () => {
          setToast(null);
          const ids = addChoice;
          const levels = start.levelsFor(ids);
          setAddFor(null);
          setAddChoice([]);
          setFoldOpen((prev) => ({ ...prev, [addCast.tabId]: true }));
          start.clear(ids);
          await addRooms(addCast, ids, levels);
        }}
      />
    ) : showPicker ? (
      <CastBar
        {...barCommon}
        key="cast"
        label={
          choice.choice.length > 0 && !placed.disconnected
            ? t('cast_to_n_rooms', { count: choice.choice.length })
            : t('start_casting')
        }
        lines={castLines}
        disabled={choice.choice.length === 0 || !connected || !connection.desktopAppUrl}
        // Under running casts the rooms can be put away.
        cancel={noCasts ? undefined : { label: t('cancel'), onCancel: () => askPicker(false) }}
        choice={
          lowDelayOffered
            ? {
                label: t('low_delay'),
                lead: t(lowDelay ? 'low_delay_on' : 'low_delay_off'),
                text: t(lowDelay ? 'low_delay_on_hint' : 'low_delay_off_hint'),
                checked: lowDelay,
                onChange: chooseLowDelay,
              }
            : undefined
        }
        onAction={handleCast}
      />
    ) : showTabCard ? (
      <Button
        key="this-tab"
        id={CAST_THIS_TAB_ID}
        kind="tonal"
        size="md"
        icon="cast"
        fullWidth
        onClick={() => askPicker(true)}
      >
        {browserMode ? t('start_casting') : t('cast_this_tab')}
      </Button>
    ) : null;

  const toastView = toast && (
    <Toast
      text={toast.text}
      action={
        toast.undo && {
          label: t('undo'),
          onAction: async () => {
            const undo = toast.undo;
            setToast(null);
            if (!undo) return;
            // Undo pressed before the removal lands would find the room still playing.
            if (!(await leftCast(undo.cast.streamId, undo.ip))) return;
            await addRooms(undo.cast, undo.roomIds, undo.levels);
          },
        }
      }
      onDismiss={() => setToast(null)}
      dismissLabel={t('dismiss')}
    />
  );

  // ── The header and the banner ─────────────────────────────────────────
  const headerConnection: PopupConnection =
    connection.phase === 'error'
      ? 'disconnected'
      : connection.phase === 'connected'
        ? 'connected'
        : connection.phase;
  const statusText =
    connection.phase === 'checking'
      ? t('connection_status_checking')
      : connection.phase === 'reconnecting'
        ? t('reconnecting_status')
        : connection.phase === 'error'
          ? t('connection_status_disconnected')
          : connection.appType === 'desktop'
            ? t('connection_status_connected_desktop')
            : connection.appType === 'server'
              ? t('connection_status_connected_server')
              : t('connection_status_connected');

  const banner = placed.banner && (
    <Notice
      kind="banner"
      tone={placed.banner.tone}
      lead={sayWords(placed.banner.lead)}
      text={sayWords(placed.banner.text)}
      also={placed.banner.also && sayWords(placed.banner.also)}
      action={
        placed.banner.action && {
          label: sayWords(placed.banner.action.label),
          onClick: placed.banner.action.kind === 'retry' ? connection.retry : openReleases,
        }
      }
      link={
        placed.banner.link && {
          label: sayWords(placed.banner.link.label),
          href: DOWNLOAD_URL,
        }
      }
      onDismiss={placed.banner.dismissible ? dismissMismatchWarning : undefined}
      dismissLabel={t('dismiss')}
    />
  );

  const section = placed.section && (
    <Notice
      kind="section"
      tone="warning"
      lead={sayWords(placed.section.lead)}
      text={sayWords(placed.section.text)}
      onDismiss={dismissNoReply}
      dismissLabel={t('dismiss')}
    />
  );

  return (
    <PopupShell
      header={
        <PopupHeader
          name={t('app_name')}
          connection={headerConnection}
          statusText={statusText}
          description={connection.phase === 'reconnecting' ? t('warning_reconnecting') : undefined}
          live={casts.length > 0}
          onSettings={updateAvailable ? openAbout : openSettings}
          settingsLabel={t('settings')}
          updateLabel={updateAvailable ? t('settings_update_available') : undefined}
        />
      }
      banner={banner}
      away={<AwayLine events={away.events} onDismiss={away.dismiss} words={words} />}
      bar={
        // No bar while there is nothing for it to hold (this tab casting, no Toast).
        (castBar || toastView) && <StickyActionBar toast={toastView}>{castBar}</StickyActionBar>
      }
    >
      {casts.length > 0 && (
        <SectionHeader
          kind="live"
          level={2}
          title={t('active_casts')}
          actions={
            placed.headingBadge && <Badge tone="warning" label={sayWords(placed.headingBadge)} />
          }
        />
      )}
      {section}
      {tiles}
      {showTabCard && (
        <TabCard
          id={TAB_CARD_ID}
          media={{ ...tabMedia, strings: words.media }}
          picker={tabPicker}
        />
      )}
    </PopupShell>
  );
}
