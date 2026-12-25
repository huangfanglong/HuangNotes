/** Phosphor icons, only those in use. */
import type { Row } from './types';

const files = import.meta.glob<string>(
  [
    '../../../node_modules/@phosphor-icons/core/assets/regular/{plus,minus,x,check,caret-right,caret-down,caret-left,caret-up,dots-three,dots-six-vertical,magnifying-glass,gear-six,trash,arrows-clockwise,arrow-left,arrow-right,arrow-u-up-left,arrow-u-up-right,arrow-square-out,arrow-counter-clockwise}.svg',
    '../../../node_modules/@phosphor-icons/core/assets/regular/{sidebar-simple,list,tabs,paper-plane-tilt,crosshair-simple,square-split-horizontal,corners-out,corners-in,article,book,book-open,book-open-text,books,file-text,table,tree-structure,scribble-loop,graph,folder,folder-open,note,notepad,link-simple,link-break,image,film-strip,speaker-high,frame-corners,arrows-out-line-horizontal}.svg',
    '../../../node_modules/@phosphor-icons/core/assets/regular/{text-b,text-italic,text-underline,text-strikethrough,highlighter,quotes,list-bullets,list-numbers,check-square,code,code-block,asterisk,text-h-one,text-h-two,text-h-three,paragraph,text-align-left,text-align-center,text-align-right,text-align-justify,text-subscript,text-superscript,text-aa,translate,function,sigma,article-ny-times}.svg',
    '../../../node_modules/@phosphor-icons/core/assets/regular/{lock-simple,lock-simple-open,eye,eye-slash,copy,copy-simple,scissors,export,download-simple,upload-simple,clock-counter-clockwise,chat-teardrop-text,note-pencil,pencil-simple,tag,flag,target,calendar-blank,globe-simple,cloud,cloud-check,cloud-slash,warning,envelope-simple,hard-drives,desktop,sign-out,palette,keyboard,info,question,printer,qr-code,push-pin,repeat,play,pause,speaker-simple-slash,arrows-in-line-vertical,rows,columns,selection-all,cursor-click}.svg',
    '../../../node_modules/@phosphor-icons/core/assets/regular/{user,users,users-three,baby,ghost,skull,crown,mask-happy,heart,heart-break,map-pin,map-trifold,compass,house,house-line,buildings,castle-turret,church,warehouse,tent,mountains,island,tree,tree-evergreen,flower,leaf,paw-print,horse,bird,fish,sword,shield,knife,key,scroll,feather,envelope,lamp,campfire,flame,drop,snowflake,sun,moon,moon-stars,star,sparkle,lightning,boat,sailboat,train,car,airplane-tilt,rocket,planet,clock,hourglass,bell,music-notes,camera,flask,atom,dna,pill,gavel,scales,coins,briefcase,graduation-cap,wine,fork-knife,puzzle-piece,archive,bookmark-simple,lightbulb,diamond}.svg',
  ],
  { query: '?raw', import: 'default', eager: true },
);

const shapes = new Map(
  Object.entries(files).map(([path, svg]) => [
    path.slice(path.lastIndexOf('/') + 1, -4),
    svg.replace(/^<svg[^>]*>/, '').replace('</svg>', ''),
  ]),
);

export function shape(name: string): string {
  return shapes.get(name) ?? shapes.get('file-text')!;
}

/** Icons a writer can give a note. */
export const NOTE_ICONS = [
  'user', 'users', 'users-three', 'baby', 'crown', 'mask-happy', 'ghost', 'skull', 'heart', 'heart-break',
  'map-pin', 'map-trifold', 'compass', 'house', 'house-line', 'buildings', 'castle-turret', 'church', 'warehouse', 'tent',
  'mountains', 'island', 'tree', 'tree-evergreen', 'flower', 'leaf', 'paw-print', 'horse', 'bird', 'fish',
  'sword', 'shield', 'knife', 'key', 'diamond', 'scroll', 'feather', 'envelope', 'lamp', 'campfire',
  'flame', 'drop', 'snowflake', 'sun', 'moon', 'moon-stars', 'star', 'sparkle', 'lightning', 'boat',
  'sailboat', 'train', 'car', 'airplane-tilt', 'rocket', 'planet', 'clock', 'hourglass', 'bell', 'music-notes',
  'camera', 'flask', 'atom', 'dna', 'pill', 'gavel', 'scales', 'coins', 'briefcase', 'graduation-cap',
  'wine', 'fork-knife', 'puzzle-piece', 'archive', 'bookmark-simple', 'lightbulb', 'flag', 'tag', 'folder', 'note',
];

const KIND_ICONS: Record<string, string> = {
  book: 'book',
  sheet: 'table',
  mindmap: 'tree-structure',
  sketch: 'scribble-loop',
  map: 'graph',
};

/** The icon for a note, or none for an ordinary page of text. */
export function noteIcon(note: { kind: string; icon?: string | null }): string | null {
  return note.icon ?? KIND_ICONS[note.kind] ?? null;
}

/** The icon of a note in a list, where an ordinary page has one too. A lock takes the place of its own. */
export function listIcon(note: Partial<Pick<Row, 'icon' | 'protected' | 'locked' | 'hasChildren'>> & { kind: string }): string {
  if (note.protected) return note.locked ? 'lock-simple' : 'lock-simple-open';
  return noteIcon(note) ?? (note.hasChildren ? 'folder' : 'file-text');
}
