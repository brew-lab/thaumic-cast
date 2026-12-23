/** Which app the Cast page casts: the list it offers, and what the choice stands for in it. */
import type { AppCast, CastableApp } from './app-casts';

/** The app chosen, by its lasting key; `id` only once a running copy was picked. */
export interface AppChoice {
  /** The app's lasting key ({@link CastableApp.rememberKey}). */
  key: string;
  /** Its name. */
  name: string;
  /** The copy picked. */
  id?: string;
}

/** Why the chosen app cannot be cast. */
export type AppTrouble = 'asking' | 'failed' | 'empty' | 'missing' | 'blocked';

/**
 * The apps the list offers. One that is being cast is not: its cast takes more rooms instead.
 * @param apps - The open apps
 * @param casts - The casts there are
 * @returns The apps that can be chosen
 */
export function listedApps(
  apps: readonly CastableApp[],
  casts: readonly Pick<AppCast, 'appId'>[],
): CastableApp[] {
  return apps.filter((app) => !casts.some((cast) => cast.appId === app.id));
}

/**
 * Whether two lists show the same: an answer that brings nothing new changes nothing.
 * @param a - One list
 * @param b - The other
 * @returns True when every app is the same, in the same order
 */
export function sameApps(a: readonly CastableApp[], b: readonly CastableApp[]): boolean {
  return (
    a.length === b.length &&
    a.every((app, i) => {
      const other = b[i]!;
      return (
        app.id === other.id &&
        app.rememberKey === other.rememberKey &&
        app.name === other.name &&
        app.windowTitle === other.windowTitle &&
        app.blocked === other.blocked
      );
    })
  );
}

/**
 * The listed app a choice stands for: the copy picked, else the only copy. Never another app, and
 * neither of two copies.
 * @param choice - The choice
 * @param listed - The apps offered
 * @returns The app, or null
 */
export function chosenApp(
  choice: AppChoice | null,
  listed: readonly CastableApp[],
): CastableApp | null {
  if (!choice) return null;
  const copies = listed.filter((app) => app.rememberKey === choice.key);
  return copies.find((app) => app.id === choice.id) ?? (copies.length === 1 ? copies[0]! : null);
}

/**
 * Why the choice cannot be cast.
 * @param choice - The choice
 * @param apps - The open apps, or null before the first list
 * @param failed - The system gave no list when last asked
 * @param listed - The apps offered
 * @returns The reason, or null; also null with nothing chosen
 */
export function appTrouble(
  choice: AppChoice | null,
  apps: readonly CastableApp[] | null,
  failed: boolean,
  listed: readonly CastableApp[],
): AppTrouble | null {
  if (!apps) return failed ? 'failed' : 'asking';
  if (listed.length === 0) return 'empty';
  if (choice && !listed.some((app) => app.rememberKey === choice.key)) return 'missing';
  return chosenApp(choice, listed)?.blocked ? 'blocked' : null;
}

/**
 * The choice once a new list is in. A copy that has closed never gives way to another copy that
 * was open beside it; with no other copy, the app counts again when it next opens.
 * @param choice - The choice
 * @param apps - The new list
 * @returns The choice, the same object when nothing changed
 */
export function choiceInList(
  choice: AppChoice | null,
  apps: readonly CastableApp[],
): AppChoice | null {
  if (!choice?.id || apps.some((app) => app.id === choice.id)) return choice;
  if (apps.some((app) => app.rememberKey === choice.key)) return null;
  return { key: choice.key, name: choice.name };
}
