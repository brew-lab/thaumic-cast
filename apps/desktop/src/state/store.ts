import { batch, computed, effect, signal } from '@preact/signals';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import {
  NetworkEventSchema,
  SERVER_NO_PORT,
  SPEAKER_NEVER_FETCHED,
  SPEAKERS_UPNP_DISABLED,
  type TransportState,
} from '@thaumic-cast/protocol';
import { createLogger } from '@thaumic-cast/shared';
import {
  currentReadings,
  dismissNotice,
  emptyDismissals,
  type SpeakerNoticeDismissals,
  type SpeakerNoticeReading,
  type SpeakerStreams,
} from '../lib/speaker-notices';
import type { AppCastsState } from '../lib/app-casts';
import type { Ending } from '../lib/cast-endings';
import { driftToggleState } from '../lib/drift-setting';
import type {
  NetworkHealthPayload,
  PlaybackStoppedPayload,
  TransportStatePayload,
} from '../lib/events';
import { castsBySpeaker, type CastCodec, type SpeakerCast } from '../lib/listen-url';
import type { SpeakerSettingDefaults } from '../lib/settings-reset';
import { settledTransport, type TransportStates } from '../lib/settled-transport';
import type { Words } from '../lib/words';

const log = createLogger('Store');

// Types mirroring Rust backend
export interface Speaker {
  uuid: string;
  name: string;
  model: string;
  ip: string;
}

export interface ZoneGroupMember {
  uuid: string;
  ip: string;
  zoneName: string;
  model: string;
}

export interface ZoneGroup {
  id: string;
  name: string;
  coordinatorUuid: string;
  coordinatorIp: string;
  members: ZoneGroupMember[];
}

/** Active playback session linking a stream to a speaker. */
export interface PlaybackSession {
  streamId: string;
  speakerIp: string;
  /**
   * The URL the speaker was given when the cast started. Never shown or copied:
   * it keeps an old address after an IP change, and a grouped member's is an
   * `x-rincon:` URI. Build a player's URL with `listenUrl` instead.
   */
  streamUrl: string;
  /** The codec the stream is served in. */
  codec: CastCodec;
  /** Whether the speaker fetches the stream or follows a coordinator. */
  role: 'coordinator' | 'slave';
}

/** Set of speaker IPs that are currently casting our streams. */
export type CastingSpeakers = Set<string>;

/** What a stream plays. A part that the client did not give is null. */
export interface NowPlaying {
  /** The track's or the page's title. */
  title: string | null;
  /** Who it is by. */
  artist: string | null;
  /** The site or the app it comes from. */
  source: string | null;
  /** It is a whole browser, every tab of it, so the rest is at best one tab's. */
  wholeBrowser: boolean;
}

/** Network health status. */
export type NetworkHealthStatus = 'ok' | 'degraded';

/** Network health response from the backend. */
export interface NetworkHealth {
  health: NetworkHealthStatus;
  reason: string | null;
}

// Global State
export const speakers = signal<Speaker[]>([]);
export const groups = signal<ZoneGroup[]>([]);
export const transportStates = signal<TransportStates>({});
export const castingSpeakers = signal<CastingSpeakers>(new Set());
/** The transport states that have held, for the Cast page's "In use" (`settledTransport`). */
export const settledTransportStates = signal<TransportStates>({});
const settle = settledTransport(settledTransportStates);
effect(() => settle(transportStates.value, castingSpeakers.value));
/** The stream each casting speaker plays, by speaker IP. */
export const castingStreams = signal<SpeakerStreams>({});
/** The cast each casting speaker plays, with its codec, by speaker IP. */
export const castingCasts = signal<Record<string, SpeakerCast>>({});
/** What each stream plays, by stream id, as the clients say it. */
export const nowPlaying = signal<Record<string, NowPlaying>>({});
export const serverPort = signal<number>(0);
export const isLoading = signal<boolean>(false);
export const stats = signal<AppStats | null>(null);
export const networkHealth = signal<NetworkHealth>({ health: 'ok', reason: null });
/** This window's casts of apps (state/cast.ts keeps it). */
export const appCasts = signal<AppCastsState>({
  casts: [],
  ended: [],
  mute: { on: false, failed: false },
});

export interface AppStats {
  connectionCount: number;
  subscriptionCount: number;
  streamCount: number;
  localIp: string;
  /** The server's port, 0 until it has one. */
  port: number;
  maxStreams: number;
}

// ─────────────────────────────────────────────────────────────────────────────
// Debounce Configuration
// ─────────────────────────────────────────────────────────────────────────────

/**
 * Debounce delay for fetchGroups calls in milliseconds.
 * Coalesces rapid event bursts (e.g., multi-speaker start/stop) into a single fetch.
 */
const FETCH_GROUPS_DEBOUNCE_MS = 150;

// ─────────────────────────────────────────────────────────────────────────────
// Actions
// ─────────────────────────────────────────────────────────────────────────────

/**
 * Fetches current application statistics from the backend.
 * Updates the stats and serverPort signals.
 */
export const fetchStats = async (): Promise<void> => {
  const fetchedStats = await invoke<AppStats>('get_stats');
  stats.value = fetchedStats;
  serverPort.value = fetchedStats.port;
};

/**
 * Fetches the current network health status.
 * Updates the networkHealth signal.
 */
export const fetchNetworkHealth = async (): Promise<void> => {
  const health = await invoke<NetworkHealth>('get_network_health');
  networkHealth.value = health;
};

/**
 * Updates a single speaker's transport state.
 * Used for real-time updates from Tauri events.
 * @param speakerIp - The speaker IP address
 * @param state - The new transport state
 */
export const updateTransportState = (speakerIp: string, state: TransportState): void => {
  transportStates.value = {
    ...transportStates.value,
    [speakerIp]: state,
  };
};

/**
 * Updates the network health status.
 * Used for real-time updates from Tauri events.
 * @param health - The health status
 * @param reason - Optional reason for degraded health
 */
export const updateNetworkHealth = (health: NetworkHealthStatus, reason: string | null): void => {
  networkHealth.value = { health, reason };
};

/** The sessions last shown. */
let playbackSessions: readonly PlaybackSession[] = [];

// Which speaker plays which cast, by the sessions there are.
const showSessions = (sessions: readonly PlaybackSession[]): void => {
  playbackSessions = sessions;
  castingSpeakers.value = new Set(sessions.map((s) => s.speakerIp));
  castingStreams.value = Object.fromEntries(sessions.map((s) => [s.speakerIp, s.streamId]));
  castingCasts.value = castsBySpeaker(sessions);
  // A notice belongs to one cast; forget those whose cast has ended.
  speakerNoticeReadings.value = currentReadings(speakerNoticeReadings.value, castingStreams.value);
};

/**
 * Forgets the sessions of casts that are known to have ended, so their rooms read as free
 * before the sessions are fetched again.
 * @param streamIds - The casts' streams
 * @returns Nothing
 */
export const forgetStreams = (streamIds: readonly (string | null)[]): void =>
  batch(() => showSessions(playbackSessions.filter((s) => !streamIds.includes(s.streamId))));

/**
 * Fetches zone groups, transport states, playback sessions, stats, and network health.
 * Updates the groups, transportStates, castingSpeakers, and networkHealth signals.
 *
 * For event-driven updates, prefer `debouncedFetchGroups` to coalesce rapid bursts.
 */
export const fetchGroups = async (): Promise<void> => {
  try {
    isLoading.value = true;
    const titles = nowPlaying.peek();
    const [fetchedGroups, states, sessions, playing, health] = await Promise.all([
      invoke<ZoneGroup[]>('get_groups'),
      invoke<TransportStates>('get_transport_states'),
      invoke<PlaybackSession[]>('get_playback_sessions'),
      invoke<Record<string, NowPlaying>>('get_now_playing'),
      invoke<NetworkHealth>('get_network_health'),
    ]);
    // At once, so nothing is worked out from new rooms and old casts.
    batch(() => {
      // Sort groups alphabetically by name for consistent UI ordering
      groups.value = [...fetchedGroups].sort((a, b) => a.name.localeCompare(b.name));
      // After the rooms: the effect told last runs first, so what counts of these is known when
      // the first rooms are chosen for the user.
      transportStates.value = states;
      showSessions(sessions);
      // A title told in the meantime is newer than the answer.
      if (nowPlaying.peek() === titles) nowPlaying.value = playing;
    });

    // Debug: log if health changed
    if (networkHealth.value.health !== health.health) {
      log.debug('Network health changed:', health);
    }
    networkHealth.value = health;
    await Promise.all([fetchStats(), askSpeakerSettingsWait()]);
  } finally {
    isLoading.value = false;
  }
};

/**
 * Debounced version of fetchGroups for event-driven updates.
 *
 * Coalesces multiple rapid calls (e.g., from stream-created + playback-started
 * events firing in quick succession) into a single fetch after a short delay.
 * This prevents UI churn and reduces backend load during multi-speaker operations.
 *
 * Uses IIFE to encapsulate timer state, avoiding module-level mutable variables.
 */
export const debouncedFetchGroups = (() => {
  let timer: ReturnType<typeof setTimeout> | null = null;
  return () => {
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => {
      timer = null;
      fetchGroups();
    }, FETCH_GROUPS_DEBOUNCE_MS);
  };
})();

/** How often the rooms and casts are fetched without an event, in case one was missed. */
const FETCH_GROUPS_INTERVAL_MS = 30_000;

/**
 * Keeps the rooms, the casts and the network's health up to date from the core's events, for
 * every view. Registered once for the app's life, before the first fetch. Idempotent.
 */
export const startRoomListener = (() => {
  let started = false;
  return async (): Promise<void> => {
    if (started) return;
    started = true;
    try {
      await Promise.all([
        listen('discovery-complete', debouncedFetchGroups),
        listen<NetworkHealthPayload>('network-health-changed', ({ payload }) =>
          updateNetworkHealth(payload.health, payload.reason),
        ),
        listen<TransportStatePayload>('transport-state-changed', ({ payload }) =>
          updateTransportState(payload.speakerIp, payload.state),
        ),
        listen<Record<string, NowPlaying>>('now-playing-changed', ({ payload }) => {
          nowPlaying.value = payload;
        }),
        // Casts coming and going; one start or stop sends several.
        ...['stream-created', 'stream-ended', 'playback-started', 'playback-stopped'].map((name) =>
          listen(name, debouncedFetchGroups),
        ),
      ]);
    } catch (error) {
      log.error('Failed to listen for the rooms:', error);
    }
    setInterval(fetchGroups, FETCH_GROUPS_INTERVAL_MS);
    await fetchGroups();
  };
})();

/**
 * Triggers a manual SSDP discovery refresh.
 * Callers should listen for the 'discovery-complete' event to know when discovery finishes.
 */
export const refreshTopology = async (): Promise<void> => {
  await invoke('refresh_topology');
};

/**
 * Starts audio playback on a speaker.
 * @param ip - Speaker IP address
 * @param streamId - Stream identifier (default: 'default')
 */
export const startPlayback = async (ip: string, streamId: string = 'default'): Promise<void> => {
  await invoke('start_playback', { ip, streamId });
};

/** What "Stop all casts" ended, as the backend reports it. */
export interface StopAllOutcome {
  /** Casts it ended, on every machine. */
  stopped: number;
  /** How many of them were started on another machine. */
  remote: number;
}

/**
 * Stops all active streams and playback, everywhere.
 * Refreshes the casts and stats after completion.
 * @returns What it ended
 */
export const stopAll = async (): Promise<StopAllOutcome> => {
  const outcome = await invoke<StopAllOutcome>('clear_all_streams');
  await fetchGroups();
  return outcome;
};

/** Whether no rooms means the search still runs: core reports a problem once it ends without. */
export const searching = computed(() => networkHealth.value.health === 'ok');

/** Whether network health already says why there are no rooms, so no other reason is given. */
export const noRoomsExplained = computed(
  () =>
    networkHealth.value.reason === SPEAKERS_UPNP_DISABLED ||
    networkHealth.value.reason === SERVER_NO_PORT,
);

/**
 * Whether anything casts: a stream is open, a speaker plays one of ours, or an app's cast is
 * starting and has no stream yet.
 */
export const anythingCasting = computed(
  () =>
    (stats.value?.streamCount ?? 0) > 0 ||
    castingSpeakers.value.size > 0 ||
    appCasts.value.casts.length > 0,
);

/** What the Toast says, and its Undo. */
export interface ToastMessage {
  /** Its sentences, without their closing full stop where another follows. */
  words: Words[];
  /** Puts back what was just removed. */
  onUndo?: () => Promise<void>;
  /** The ending it tells, for another one to join. */
  ending?: Ending;
  /** The cast its Undo is for: it goes when that cast does. */
  castId?: string;
}

/**
 * The one Toast the window shows (what Stop all casts stopped, a cast that ended, a room that
 * was removed), or null. It goes on the next action, a route change, X or Esc.
 */
export const toast = signal<ToastMessage | null>(null);

/** Where Show diagnostics is kept: a view preference of this window, nothing reads it. */
const DIAGNOSTICS_KEY = 'thaumic-cast-diagnostics';

/**
 * Reads Show diagnostics from local storage; off when it is missing or unreadable.
 * @returns Whether it is on
 */
function readDiagnostics(): boolean {
  try {
    return localStorage.getItem(DIAGNOSTICS_KEY) === 'on';
  } catch {
    return false;
  }
}

/** Show diagnostics (DESIGN.md P-diag): the reserve Meter on each casting RoomCard. */
export const showDiagnostics = signal<boolean>(readDiagnostics());

/**
 * Turns Show diagnostics on or off and keeps it for the next start.
 * @param on - Whether to show the reserve Meters
 */
export const setShowDiagnostics = (on: boolean): void => {
  showDiagnostics.value = on;
  try {
    localStorage.setItem(DIAGNOSTICS_KEY, on ? 'on' : 'off');
  } catch {
    // Kept for this run only.
  }
};

/**
 * Force-closes all WebSocket connections.
 * Refreshes stats after completion.
 * @returns Number of connections closed
 */
export const clearAllConnections = async (): Promise<number> => {
  const count = await invoke<number>('clear_all_connections');
  await fetchStats();
  return count;
};

/**
 * Gracefully restarts the server.
 * Stops all playback and streams before restarting.
 */
export const restartServer = async (): Promise<void> => {
  await invoke('restart_server');
};

/**
 * Starts network services (HTTP server, discovery, GENA subscriptions).
 *
 * This is idempotent - calling multiple times has no effect after the first call.
 * Should be called after the user acknowledges the firewall warning during onboarding,
 * or immediately on app startup if onboarding was already completed.
 */
export const startNetworkServices = async (): Promise<void> => {
  await invoke('start_network_services');
};

/**
 * Gets whether autostart is enabled.
 * @returns True if autostart is enabled
 */
export const getAutostartEnabled = async (): Promise<boolean> => {
  return invoke<boolean>('get_autostart_enabled');
};

/**
 * Sets whether autostart is enabled.
 * @param enabled - Whether to enable autostart
 */
export const setAutostartEnabled = async (enabled: boolean): Promise<void> => {
  await invoke('set_autostart_enabled', { enabled });
};

/**
 * Whether a speaker that plays, in any client's cast, still has other speaker settings than the
 * ones saved. It takes those as it next connects, at the latest in the next cast. Asked again
 * whenever one is saved and whenever the casts are fetched.
 */
export const speakerSettingsWait = signal(false);

const askSpeakerSettingsWait = async (): Promise<void> => {
  try {
    speakerSettingsWait.value = await invoke<boolean>('speaker_settings_wait');
  } catch (error) {
    log.error('Failed to ask whether the speaker settings wait:', error);
  }
};

/**
 * Saves a speaker setting, and asks whether it waits.
 * @param command - The backend's command for it
 * @param args - The command's arguments
 * @returns The setting as saved
 */
const saveSpeakerSetting = async <T>(
  command: string,
  args: Record<string, unknown>,
): Promise<T> => {
  const saved = await invoke<T>(command, args);
  void askSpeakerSettingsWait();
  return saved;
};

/**
 * Where a speaker setting's value came from. `legacyEnv` is
 * THAUMIC_SPEAKER_DIAGNOSTICS, which only ever turns speaker monitoring on.
 */
export type SettingOrigin = 'default' | 'file' | 'env' | 'flag' | 'legacyEnv';

/** The speaker-monitor setting as the backend reports it. */
export interface SpeakerMonitorSetting {
  /** The setting in effect. */
  enabled: boolean;
  /** What an environment variable fixed it at when the app started, if one did. */
  envOverride: boolean | null;
  /** Where the value came from, which says which variable fixed it. */
  origin: SettingOrigin;
}

/** The speaker-monitor setting, or null until it is known. */
export const speakerMonitor = signal<SpeakerMonitorSetting | null>(null);

/** Whether speaker monitoring is on in effect, or null until that is known. */
export const monitorOn = computed(() => {
  const setting = speakerMonitor.value;
  return setting && (setting.envOverride ?? setting.enabled);
});

/**
 * Saves the speaker-monitor setting. Applies from each speaker's next connection.
 * @param enabled - Whether to poll speakers that are playing a stream
 * @returns The setting as saved
 */
export const setSpeakerMonitor = async (enabled: boolean): Promise<SpeakerMonitorSetting> => {
  const saved = await saveSpeakerSetting<SpeakerMonitorSetting>('set_speaker_monitor', { enabled });
  speakerMonitor.value = saved;
  return saved;
};

/** The speaker head start setting as the backend reports it. */
export interface HeadStartSetting {
  /** The head start in effect, in ms (0 is off). */
  ms: number;
  /** What THAUMIC_PCM_CONNECT_BURST_MS fixed it at when the app started, if it was set. */
  envOverride: number | null;
}

/**
 * Gets the speaker head start setting.
 * @returns The saved setting and any environment override
 */
export const getHeadStart = async (): Promise<HeadStartSetting> => {
  return invoke<HeadStartSetting>('get_pcm_connect_burst_ms');
};

/**
 * Saves the speaker head start. Applies from each speaker's next connection.
 * @param ms - The head start in ms, 0 for off
 * @returns The setting as saved
 */
export const setHeadStart = async (ms: number): Promise<HeadStartSetting> => {
  return saveSpeakerSetting<HeadStartSetting>('set_pcm_connect_burst_ms', { ms });
};

/** A clock drift correction mode, as the backend names it. */
export type DriftMode = 'on' | 'observe' | 'off';

/** The clock drift correction setting as the backend reports it. */
export interface DriftCompensationSetting {
  /** The mode in effect; off in the settings view saves `observe`. */
  mode: DriftMode;
  /** What THAUMIC_DRIFT_COMPENSATION fixed it at when the app started, if it was set. */
  envOverride: DriftMode | null;
}

/** The clock drift correction setting, or null until it is known. */
export const driftCompensation = signal<DriftCompensationSetting | null>(null);

/** What the clock drift correction toggle shows, which low delay goes by too. */
export const driftToggle = computed(() =>
  driftToggleState(driftCompensation.value, monitorOn.value),
);

/**
 * Asks for {@link speakerMonitor} and {@link driftCompensation}, before the window draws anything
 * (App.tsx). Nothing else changes them, so once is enough.
 */
export async function loadDriftCorrection(): Promise<void> {
  try {
    const [monitor, drift] = await Promise.all([
      invoke<SpeakerMonitorSetting>('get_speaker_monitor'),
      invoke<DriftCompensationSetting>('get_drift_compensation'),
    ]);
    batch(() => {
      speakerMonitor.value = monitor;
      driftCompensation.value = drift;
    });
  } catch (error) {
    log.error('Failed to read the drift correction setting:', error);
  }
}

/**
 * Saves the clock drift correction mode. Applies from each speaker's next connection.
 * @param mode - `on`, or `observe` for off
 * @returns The setting as saved
 */
export const setDriftCompensation = async (mode: DriftMode): Promise<DriftCompensationSetting> => {
  const saved = await saveSpeakerSetting<DriftCompensationSetting>('set_drift_compensation', {
    mode,
  });
  driftCompensation.value = saved;
  return saved;
};

/**
 * Gets the speaker settings' defaults, which Settings' "Reset all settings" puts back.
 * @returns Speaker monitoring, the head start and drift correction at their defaults
 */
export const getSpeakerSettingDefaults = async (): Promise<SpeakerSettingDefaults> => {
  return invoke<SpeakerSettingDefaults>('get_speaker_setting_defaults');
};

// ─────────────────────────────────────────────────────────────────────────────
// Speaker Notices
// ─────────────────────────────────────────────────────────────────────────────

/** Latest notice and reserve reading per speaker IP, from the core's speaker-health reports. */
export const speakerNoticeReadings = signal<Record<string, SpeakerNoticeReading>>({});

/** Notices the user dismissed this app run. */
export const speakerNoticeDismissals = signal<SpeakerNoticeDismissals>(emptyDismissals());

/** Speakers whose last cast ended because they never requested the stream, by IP. */
export const neverFetchedSpeakers = signal<readonly string[]>([]);

/**
 * Takes a speaker off {@link neverFetchedSpeakers}: the user dismissed its notice, or it was
 * given another cast.
 * @param speakerIp - The speaker's IP
 */
export const clearNeverFetched = (speakerIp: string): void => {
  const current = neverFetchedSpeakers.value;
  if (current.includes(speakerIp)) {
    neverFetchedSpeakers.value = current.filter((ip) => ip !== speakerIp);
  }
};

/**
 * Notes a speaker that never requested its cast's stream, for its notice.
 * @param speakerIp - The speaker's IP
 */
export const noteNeverFetched = (speakerIp: string): void => {
  clearNeverFetched(speakerIp);
  neverFetchedSpeakers.value = [...neverFetchedSpeakers.value, speakerIp];
};

/**
 * Forgets every speaker notice, for when the speaker monitor is turned off and
 * no report will come to replace them.
 */
export const clearSpeakerNotices = (): void => {
  speakerNoticeReadings.value = {};
};

/**
 * Dismisses the notice currently standing for a speaker.
 * @param speakerIp - The speaker whose notice to dismiss
 */
export const dismissSpeakerNotice = (speakerIp: string): void => {
  const reading = speakerNoticeReadings.value[speakerIp];
  if (!reading?.notice) return;
  speakerNoticeDismissals.value = dismissNotice(
    speakerNoticeDismissals.value,
    reading.streamId,
    speakerIp,
    reading.notice,
    Date.now(),
  );
};

/**
 * Starts keeping the latest speaker notice per speaker from the core's
 * `speaker-health` events, and which speakers never fetched their cast.
 * Registered once for the app's life, so notices survive moving between
 * views. Idempotent.
 */
export const startSpeakerNoticeListener = (() => {
  let started = false;
  return (): void => {
    if (started) return;
    started = true;
    const onSpeakerHealth = listen<unknown>('speaker-health', (event) => {
      const parsed = NetworkEventSchema.safeParse(event.payload);
      if (!parsed.success || parsed.data.type !== 'speakerHealth') {
        log.debug('Ignoring unreadable speaker-health event');
        return;
      }
      const { speakerIp, streamId, notice, reserveMs, floorMs, targetMs } = parsed.data;
      const previous = speakerNoticeReadings.value[speakerIp];
      const isNewNotice =
        notice !== undefined &&
        (previous?.notice?.noticeId !== notice.noticeId || previous.streamId !== streamId);
      if (isNewNotice) {
        log.info(`Speaker ${speakerIp} notice ${notice.kind} #${notice.noticeId}`);
      }
      speakerNoticeReadings.value = {
        ...speakerNoticeReadings.value,
        [speakerIp]: { streamId, notice, reserveMs, floorMs, targetMs },
      };
    });
    const onStopped = listen<PlaybackStoppedPayload>('playback-stopped', ({ payload }) => {
      if (payload.reason === SPEAKER_NEVER_FETCHED) noteNeverFetched(payload.speakerIp);
    });
    const onStarted = listen<{ speakerIp: string }>('playback-started', ({ payload }) =>
      clearNeverFetched(payload.speakerIp),
    );
    Promise.all([onSpeakerHealth, onStopped, onStarted]).catch((error) => {
      started = false;
      log.error('Failed to listen for speaker notices:', error);
    });
  };
})();

/** Supported platform types */
export type Platform = 'windows' | 'macos' | 'linux' | 'unknown';

/**
 * Gets the current platform (windows, macos, linux).
 * @returns The platform identifier
 */
export const getPlatform = async (): Promise<Platform> => {
  return invoke<Platform>('get_platform');
};

/** The platform. The window draws nothing before it is known (App.tsx). */
export const platform = signal<Platform>('unknown');

/** Asks for {@link platform}, which is 'unknown' if there is no answer. */
export async function loadPlatform(): Promise<void> {
  platform.value = await getPlatform().catch((): Platform => 'unknown');
}

// ─────────────────────────────────────────────────────────────────────────────
// Manual Speaker IP Management
// ─────────────────────────────────────────────────────────────────────────────

/** Result from probing a speaker IP. */
export interface ProbeResult {
  ip: string;
  name: string;
  uuid: string;
  modelName?: string;
}

/**
 * Probes an IP address to verify it's a Sonos speaker.
 * @param ip - The IP address to probe
 * @returns Speaker info if valid
 * @throws Error if unreachable or not a Sonos device
 */
export const probeSpeakerIp = async (ip: string): Promise<ProbeResult> => {
  return invoke<ProbeResult>('probe_speaker_ip', { ip });
};

/**
 * Adds a manually configured speaker IP address.
 * The IP should be pre-validated with probeSpeakerIp first.
 * @param ip - The IP address to add
 */
export const addManualSpeakerIp = async (ip: string): Promise<void> => {
  await invoke('add_manual_speaker_ip', { ip });
};

/**
 * Removes a manually configured speaker IP address.
 * @param ip - The IP address to remove
 */
export const removeManualSpeakerIp = async (ip: string): Promise<void> => {
  await invoke('remove_manual_speaker_ip', { ip });
};

/**
 * Gets the list of manually configured speaker IP addresses.
 * @returns Array of IP addresses
 */
export const getManualSpeakerIps = async (): Promise<string[]> => {
  return invoke<string[]>('get_manual_speaker_ips');
};
