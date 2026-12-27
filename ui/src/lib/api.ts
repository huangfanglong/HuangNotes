/** The one way to the core: the HuangNotes server that served the page. */
import type { FileInfo, ImportReport, LibraryEvent } from './types';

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

export function call<T = void>(command: string, args: object = {}): Promise<T> {
  return http<T>(`/api/call/${command}`, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify(args),
  });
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

/** Calls `run` for every event, and after a lost connection. */
export function onEvent(run: (event: LibraryEvent) => void): void {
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

/** Address of a stored file; `width` asks for a smaller copy of a picture. */
export function mediaUrl(hash: string, width?: number): string {
  const base = `/media/${hash}`;
  return width ? `${base}?w=${width}` : base;
}

/** A file as an address that holds all of it. */
export function dataUrl(file: Blob): Promise<string> {
  return new Promise((done, failed) => {
    const reader = new FileReader();
    reader.onload = () => done(String(reader.result));
    reader.onerror = () => failed(reader.error);
    reader.readAsDataURL(file);
  });
}

/** Stores a file and returns what the library knows about it. */
export function upload(file: Blob, name: string): Promise<FileInfo> {
  return http<FileInfo>(`/api/upload?name=${encodeURIComponent(name)}`, { method: 'POST', body: file });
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
  const files = await browse(kind, multiple);
  return Promise.all(files.map((file) => upload(file, file.name)));
}

/** Lets the user choose documents and imports them. Null if they chose none. */
export async function importFiles(parent: string, asBook: boolean): Promise<ImportReport | null> {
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

function download(name: string, body: Blob): void {
  const link = document.createElement('a');
  link.href = URL.createObjectURL(body);
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
}

/** Hands a text to the user as a file. */
export function saveText(name: string, mime: string, text: string): void {
  download(name, new Blob([text], { type: mime }));
}

/** Exports a note or book. */
export async function exportNote(id: string, format: string): Promise<true> {
  const response = await fetch(`/api/export/${id}/${format}`);
  if (!response.ok) throw failure(await response.json().catch(() => 'The export failed.'));
  const name = decodeURIComponent(response.headers.get('content-disposition')?.split("''")[1] ?? 'export');
  download(name, await response.blob());
  return true;
}

/** Opens a web address in a tab of its own. */
export function openOutside(url: string): void {
  if (/^(https?:|mailto:)/i.test(url)) window.open(url, '_blank', 'noopener');
}

/** The local date, `2026-12-24`. */
export function today(offset = 0): string {
  const date = new Date();
  date.setDate(date.getDate() + offset);
  const two = (n: number) => String(n).padStart(2, '0');
  return `${date.getFullYear()}-${two(date.getMonth() + 1)}-${two(date.getDate())}`;
}
