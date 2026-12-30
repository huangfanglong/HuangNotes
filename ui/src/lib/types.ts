/** Shapes the core sends. Names follow the Rust structs in crates/core. */
import type { OwnLook } from './look';

export type Kind = 'root' | 'text' | 'book' | 'sheet' | 'mindmap' | 'sketch' | 'map';

export interface Row {
  id: string;
  parent: string;
  title: string;
  kind: Kind;
  hasChildren: boolean;
  places: number;
  protected: boolean;
  locked: boolean;
  icon: string | null;
  color: string | null;
  status: Status | null;
  outside: boolean;
  words: number;
}

export interface Crumb {
  id: string;
  title: string;
  kind: Kind;
  hasChildren: boolean;
  icon: string | null;
  color: string | null;
  /** Kept out of the manuscript, together with everything below it. */
  outside: boolean;
  /** How texts inside this note are set, if it decides that for them. */
  look?: OwnLook;
}

export type Status = 'idea' | 'draft' | 'revised' | 'final';

export interface Meta {
  icon?: string;
  color?: string;
  status?: Status;
  synopsis?: string;
  goal?: number;
  tags?: string[];
  aliases?: string[];
  /** False keeps the note and everything inside it out of the manuscript. */
  include?: boolean;
  /** The title is for the writer and isn't printed. */
  untitled?: boolean;
  pointOfView?: string;
  storyTime?: string;
  url?: string;
  cover?: string;
  author?: string;
  subtitle?: string;
  description?: string;
  language?: string;
  sceneBreak?: string;
  parts?: boolean;
  /** How its text is set, where that isn't as usual. */
  look?: OwnLook;
  [name: string]: unknown;
}

export interface Note {
  id: string;
  kind: Kind;
  title: string;
  meta: Meta;
  createdAt: number;
  editedAt: number;
  words: number;
  chars: number;
  protected: boolean;
  locked: boolean;
  trashed: boolean;
  /** When it leaves the trash by itself. */
  goesAt?: number;
  places: Crumb[][];
  content: DocNode | null;
  hash: string | null;
}

export interface Mark {
  type: string;
  attrs?: Record<string, unknown>;
}

export interface DocNode {
  type?: string;
  attrs?: Record<string, unknown>;
  content?: DocNode[];
  marks?: Mark[];
  text?: string;
  [name: string]: unknown;
}

export interface Saved {
  hash: string;
  words: number;
  chars: number;
  editedAt: number;
  merged: DocNode | null;
  /** Names what was sent, if it was merged with another text. */
  sent: string | null;
  conflict: boolean;
}

export type Place = 'first' | 'last' | { after: string } | { before: string };

export interface OutlineRow {
  id: string;
  parent: string;
  depth: number;
  title: string;
  kind: Kind;
  words: number;
  status: Status | null;
  synopsis: string | null;
  goal: number | null;
  pointOfView: string | null;
  storyTime: string | null;
  locked: boolean;
  outside: boolean;
  untitled: boolean;
  hasChildren: boolean;
  editedAt: number;
}

export interface Revision {
  id: string;
  at: number;
  reason: 'auto' | 'saved' | 'cut' | 'restore' | 'replace' | 'conflict';
  label: string;
  title: string;
  words: number;
}

export type DiffBlock =
  | { change: 'same' | 'added' | 'removed'; block: DocNode }
  | { change: 'edited'; kind: string; spans: { op: 'same' | 'add' | 'del'; text: string }[] };

export interface Piece {
  text: string;
  hit: boolean;
}

export interface Found {
  id: string;
  title: string;
  kind: Kind;
  hasChildren: boolean;
  icon: string | null;
  words: number;
  editedAt: number;
  path: Crumb[];
  excerpt: Piece[];
}

export interface Backlink {
  id: string;
  title: string;
  kind: Kind;
  hasChildren: boolean;
  icon: string | null;
  path: Crumb[];
  excerpt: Piece[];
}

export interface Relation {
  id: string;
  label: string;
  outgoing: boolean;
  note: Backlink;
}

export interface Connections {
  linksTo: Backlink[];
  linkedFrom: Backlink[];
  relations: Relation[];
  mentions: Backlink[];
}

export interface GraphNode {
  id: string;
  title: string;
  kind: Kind;
  color: string | null;
  icon: string | null;
  cover: string | null;
  words: number;
  locked: boolean;
  depth: number;
}

export interface GraphEdge {
  id: string | null;
  from: string;
  to: string;
  kind: 'link' | 'relation' | 'inside';
  label: string;
}

export interface Graph {
  nodes: GraphNode[];
  edges: GraphEdge[];
  more: boolean;
}

export interface FindResult {
  id: string;
  title: string;
  hits: { before: string; text: string; after: string }[];
}

export interface ReadingPart {
  id: string;
  title: string | null;
  level: number;
  html: string;
  footnotes: string[];
  words: number;
  /** How its text is set, where that differs from the book. */
  look?: OwnLook;
  /** What the note is called, if its text hasn't arrived from another device yet. */
  underway?: string;
}

export interface Reading {
  title: string;
  subtitle: string | null;
  author: string | null;
  language: string;
  cover: string | null;
  sceneBreak: string;
  parts: ReadingPart[];
}

export interface FileInfo {
  hash: string;
  size: number;
  mime: string;
  name: string;
  width: number | null;
  height: number | null;
  animated: boolean;
  here: boolean;
}

export interface Trashed {
  id: string;
  title: string;
  kind: Kind;
  locked: boolean;
  trashedAt: number;
  /** When it is deleted for good. */
  goesAt: number;
  inside: number;
  words: number;
}

export interface WritingDay {
  day: string;
  book: string;
  added: number;
  removed: number;
}

export interface ImportReport {
  created: string[];
  notes: number;
  words: number;
  skipped: string[];
}

export type Protection = 'unset' | 'locked' | 'unlocked';

export interface SyncStatus {
  id: number;
  kind: 'onedrive' | 'telegram' | 'mail' | 'server' | 'folder' | 'hub';
  name: string;
  state: 'idle' | 'syncing' | 'offline' | 'attention' | 'paused';
  message: string | null;
  progress: { step: 'receiving' | 'sending' | 'sendingFiles' | 'receivingFiles'; done: number; total: number } | null;
  syncedAt: number | null;
  waiting: number;
  /** Bytes that the library takes up there. */
  stored: number;
  /**
   * Another computer stores a library of its own there. If it is older, this one can join it; otherwise that has to be
   * done there. `apart` if someone said that it should stay that way.
   */
  other: { id: string; createdAt: number; older: boolean; apart: boolean } | null;
}

export interface LibraryInfo {
  version: string;
  host: 'desktop' | 'server';
  folder: string;
  notes: number;
  words: number;
  files: number;
  fileBytes: number;
  keychain: boolean;
  protection: Protection;
}

export interface Changes {
  type: 'changes';
  notes: string[];
  content: Record<string, string>;
  parents: string[];
  settings: string[];
  everything: boolean;
  synced: boolean;
}

export type LibraryEvent =
  | Changes
  | { type: 'sync'; remotes: SyncStatus[] }
  | { type: 'merged'; conflicts: string[]; recovered: string[]; rescued: string[] }
  | { type: 'protection'; status: Protection }
  | { type: 'import'; notes: number };
