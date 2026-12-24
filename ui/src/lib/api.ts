/**
 * The one way to the core. On the desktop, commands go through Tauri; in a
 * browser they go to the HuangNotes server that served the page.
 */
import { convertFileSrc, invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { FileInfo, ImportReport, LibraryEvent } from './types';

export const desktop = '__TAURI_INTERNALS__' in globalThis;

export class CallError extends Error {
  constructor(
    readonly code: string,
    message: string,
  ) {
    super(message);
  }
}

/** The sentence to show for anything that was thrown. */
export function reason(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function failure(error: unknown): CallError {
  if (error && typeof error === 'object' && 'code' in error && 'message' in error) {
    return new CallError(String(error.code), String(error.message));
  }
  return new CallError('call', reason(error));
}

const OWN = { 'x-huangnotes': '1' };

let signedOut = () => {};
export function onSignedOut(run: () => void): void {
  signedOut = run;
}

async function http<T>(path: string, init: RequestInit = {}): Promise<T> {
  let response: Response;
  try {
    response = await fetch(path, { ...init, headers: { ...OWN, ...init.headers } });
  } catch {
    throw new CallError('offline', "The server can't be reached. What you wrote stays in this window.");
  }
  if (response.status === 204) return undefined as T;
  const body = await response.json().catch(() => null);
  if (response.ok) return body as T;
  const error = failure(body ?? `The server answered with an error (${response.status}).`);
  if (response.status === 401 && error.code === 'signed-out') signedOut();
  throw error;
}

export async function call<T = void>(command: string, args: object = {}): Promise<T> {
  if (!desktop) {
    return http<T>(`/api/call/${command}`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify(args),
    });
  }
  try {
    return await invoke<T>('call', { command, args });
  } catch (e) {
    throw failure(e);
  }
}

export const session = {
  get: () => http<{ signedIn: boolean }>('/api/session'),
  signIn: (password: string) =>
    http('/api/session', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ password }),
    }),
  signOut: () => http('/api/session', { method: 'DELETE' }),
};

export const devices = {
  list: () => http<{ name: string; added: number }[]>('/api/devices'),
  change: (change: { add: string } | { remove: string }) =>
    http<{ token?: string }>('/api/devices', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify(change),
    }),
};

/** Calls `run` for every event. In a browser, also after a lost connection. */
export function onEvent(run: (event: LibraryEvent) => void): void {
  if (desktop) {
    void listen<LibraryEvent>('library', (event) => run(event.payload));
    return;
  }
  const source = new EventSource('/api/events');
  let lost = false;
  source.onmessage = (message) => run(JSON.parse(message.data) as LibraryEvent);
  source.onerror = () => (lost = true);
  source.onopen = () => {
    if (lost) {
      run({ type: 'changes', notes: [], content: {}, parents: [], settings: [], everything: true, synced: true });
    }
    lost = false;
  };
}

/** Runs `save` when the window is about to close, then lets it close. */
export function beforeClosing(save: () => Promise<void>): void {
  if (!desktop) return;
  void listen('closing', () => void save().finally(() => invoke('quit')));
}

/** Address of a stored file; `width` asks for a smaller copy of a picture. */
export function mediaUrl(hash: string, width?: number): string {
  const base = desktop ? convertFileSrc(hash, 'media') : `/media/${hash}`;
  return width ? `${base}?w=${width}` : base;
}

const CHUNK = 4 << 20;

/** Stores a file and returns what the library knows about it. */
export async function upload(file: Blob, name: string, progress?: (done: number) => void): Promise<FileInfo> {
  if (!desktop) {
    return http<FileInfo>(`/api/upload?name=${encodeURIComponent(name)}`, { method: 'POST', body: file });
  }
  try {
    const id = await invoke<number>('upload_begin', { name });
    try {
      for (let at = 0; at < file.size; at += CHUNK) {
        const bytes = new Uint8Array(await file.slice(at, at + CHUNK).arrayBuffer());
        await invoke('upload_write', bytes, { headers: { upload: String(id) } });
        progress?.(Math.min(1, (at + CHUNK) / file.size));
      }
      return await invoke<FileInfo>('upload_finish', { id });
    } catch (e) {
      await invoke('upload_cancel', { id });
      throw e;
    }
  } catch (e) {
    throw failure(e);
  }
}

export interface FileKind {
  name: string;
  extensions: string[];
}

export const MEDIA: FileKind = {
  name: 'Pictures, video and sound',
  extensions: ['png', 'jpg', 'jpeg', 'gif', 'webp', 'avif', 'svg', 'mp4', 'm4v', 'mov', 'webm', 'mp3', 'm4a', 'ogg', 'wav', 'flac'],
};

export const PICTURES: FileKind = {
  name: 'Pictures',
  extensions: ['png', 'jpg', 'jpeg', 'gif', 'webp', 'avif'],
};

export const DOCUMENTS: FileKind = {
  name: 'Documents',
  extensions: ['docx', 'epub', 'md', 'markdown', 'html', 'htm', 'txt'],
};

function browse(kind: FileKind, multiple: boolean): Promise<File[]> {
  return new Promise((resolve) => {
    const input = document.createElement('input');
    input.type = 'file';
    input.multiple = multiple;
    input.accept = kind.extensions.map((e) => `.${e}`).join(',');
    input.onchange = () => resolve([...(input.files ?? [])]);
    input.oncancel = () => resolve([]);
    input.click();
  });
}

/** Lets the user choose media files and stores them. */
export async function addMedia(kind: FileKind = MEDIA, multiple = true): Promise<FileInfo[]> {
  if (!desktop) {
    const files = await browse(kind, multiple);
    return Promise.all(files.map((file) => upload(file, file.name)));
  }
  const { open } = await import('@tauri-apps/plugin-dialog');
  const chosen = await open({ multiple, filters: [kind] });
  const paths = chosen === null ? [] : [chosen].flat();
  return paths.length ? call<FileInfo[]>('file.add', { paths }) : [];
}

/** Lets the user choose documents, or on the desktop a folder, and imports them. */
export async function importFrom(what: 'files' | 'folder', parent: string, asBook: boolean): Promise<ImportReport | null> {
  if (!desktop) {
    const report: ImportReport = { created: [], notes: 0, words: 0, skipped: [] };
    const files = await browse(DOCUMENTS, true);
    for (const file of files) {
      const query = new URLSearchParams({ name: file.name, parent, book: String(asBook) });
      try {
        const one = await http<ImportReport>(`/api/import?${query}`, { method: 'POST', body: file });
        report.created.push(...one.created);
        report.notes += one.notes;
        report.words += one.words;
      } catch (e) {
        report.skipped.push(`${file.name}: ${reason(e)}`);
      }
    }
    return files.length ? report : null;
  }
  const { open } = await import('@tauri-apps/plugin-dialog');
  const chosen =
    what === 'folder' ? await open({ directory: true }) : await open({ multiple: true, filters: [DOCUMENTS] });
  const paths = chosen === null ? [] : [chosen].flat();
  return paths.length ? call<ImportReport>('import.paths', { paths, parent, asBook }) : null;
}

export async function chooseFolder(): Promise<string | null> {
  const { open } = await import('@tauri-apps/plugin-dialog');
  return open({ directory: true });
}

function download(name: string, body: Blob): true {
  const link = document.createElement('a');
  link.href = URL.createObjectURL(body);
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
  return true;
}

/** Asks where to save a file. Null if the user backed out. */
async function askPath(name: string): Promise<string | null> {
  const { save } = await import('@tauri-apps/plugin-dialog');
  const extension = name.split('.').at(-1)!;
  return save({ defaultPath: name, filters: [{ name: extension.toUpperCase(), extensions: [extension] }] });
}

/** Saves a text where the user wants it. Returns false if they backed out. */
export async function saveText(name: string, mime: string, text: string): Promise<boolean> {
  if (!desktop) return download(name, new Blob([text], { type: mime }));
  const path = await askPath(name);
  if (!path) return false;
  await call('export.text', { path, text });
  return true;
}

/** Exports a note or book. Returns false if the user backed out. */
export async function exportNote(id: string, format: string): Promise<boolean> {
  if (!desktop) {
    const response = await fetch(`/api/export/${id}/${format}`);
    if (!response.ok) throw failure(await response.json().catch(() => 'The export failed.'));
    const name = decodeURIComponent(response.headers.get('content-disposition')?.split("''")[1] ?? 'export');
    return download(name, await response.blob());
  }
  const path = await askPath(await call<string>('export.name', { id, format }));
  if (!path) return false;
  await call('export.path', { id, format, path });
  return true;
}

export async function saveBackup(): Promise<boolean> {
  const path = await askPath(`HuangNotes ${today()}.db`);
  if (!path) return false;
  await call('library.backup', { path });
  return true;
}

/** The title bar of the desktop app follows the theme of the interface. */
export async function setWindowTheme(theme: 'system' | 'light' | 'dark'): Promise<void> {
  if (!desktop) return;
  const { getCurrentWindow } = await import('@tauri-apps/api/window');
  await getCurrentWindow().setTheme(theme === 'system' ? null : theme);
}

/** Fills the screen with the app, or gives it back. */
export async function fillScreen(on: boolean): Promise<void> {
  if (desktop) {
    const { getCurrentWindow } = await import('@tauri-apps/api/window');
    await getCurrentWindow().setFullscreen(on);
  } else if (on) {
    await document.documentElement.requestFullscreen();
  } else if (document.fullscreenElement) {
    await document.exitFullscreen();
  }
}

/** Opens a web address in the user's browser. */
export async function openOutside(url: string): Promise<void> {
  if (!/^(https?:|mailto:)/i.test(url)) return;
  if (desktop) await (await import('@tauri-apps/plugin-opener')).openUrl(url);
  else window.open(url, '_blank', 'noopener');
}

/** The local date, `2026-12-24`. */
export function today(offset = 0): string {
  const date = new Date();
  date.setDate(date.getDate() + offset);
  const two = (n: number) => String(n).padStart(2, '0');
  return `${date.getFullYear()}-${two(date.getMonth() + 1)}-${two(date.getDate())}`;
}
