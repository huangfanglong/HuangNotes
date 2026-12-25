/** Larger dialogs that can be opened from anywhere. Shell draws them. */

export type Open =
  | { name: 'newBook'; parent: string; after?: string }
  | { name: 'import'; parent: string }
  | { name: 'export'; id: string }
  | { name: 'unlock'; then?: () => unknown }
  | { name: 'pick'; title: string; action: string; without: string[]; done: (id: string) => unknown }
  | { name: 'icon'; now: string | null; done: (icon: string | null) => unknown };

export const dialogs = $state<{ open: Open | null; searching: boolean }>({ open: null, searching: false });

export const ask = {
  newBook: (parent = 'root', after?: string) => (dialogs.open = { name: 'newBook', parent, after }),
  importFiles: (parent = 'root') => (dialogs.open = { name: 'import', parent }),
  exportNote: (id: string) => (dialogs.open = { name: 'export', id }),
  /** Asks for the password of protected notes, then goes on. */
  unlock: (then?: () => unknown) => (dialogs.open = { name: 'unlock', then }),
  /** Lets the user choose a note to put something in. */
  pick: (title: string, action: string, without: string[], done: (id: string) => unknown) =>
    (dialogs.open = { name: 'pick', title, action, without, done }),
  icon: (now: string | null, done: (icon: string | null) => unknown) => (dialogs.open = { name: 'icon', now, done }),
  /** Puts the caret into the search field. */
  search: () => (dialogs.searching = true),
};
