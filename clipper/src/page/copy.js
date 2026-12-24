/**
 * What a reader sees of a page, copied into a document where nothing runs or
 * loads: no scripts, no controls, nothing hidden, complete addresses, and one
 * good address for each picture. The page itself is only read.
 */
import { absolute, fileName, linkTarget } from './address.js';
import { choose, parseSrcset } from './choose.js';

/** @typedef {import('./choose.js').Candidate} Candidate */

/**
 * What the elements around a node decide for it.
 * @typedef {object} Around
 * @property {boolean} italic
 * @property {boolean} bold
 * @property {boolean} lines   line breaks in the source are line breaks
 * @property {boolean} afloat  it lies above the page and takes no room in it
 * @property {boolean} row     it stands beside its neighbours, with a gap that is not in the text
 */

/** Never part of the text. */
const MACHINERY = new Set(
  ('script style link meta title template object embed canvas svg input select textarea datalist progress ' +
    'meter map param track source frameset').split(' '),
);

/** Beside the text. Left out unless somebody selected it. */
const FURNITURE =
  'nav, [role="navigation"], [role="search"], [role="menu"], [role="menubar"], [role="tooltip"], ' +
  '.mw-editsection, .headerlink, .noprint, .sharedaddy';

/** A form with more text than this is not only there to be filled in. */
const FORM_TEXT = 300;

/** Elements that stand in a line of text. */
const WORDS = new Set(
  'a abbr b cite code del dfn em font i ins kbd mark q s samp small strike strong sub sup time tt u var'.split(' '),
);

/** Elements that keep their name in the copy. Any other becomes a `div` or a `span`. */
const KNOWN = new Set([
  ...WORDS,
  ...('address article aside blockquote caption center dd details dl dt figcaption figure footer h1 h2 h3 h4 h5 h6 ' +
    'header hgroup li main ol p pre rb rp rt rtc ruby section summary table tbody td tfoot th thead tr ul').split(' '),
]);

/** Fonts that draw a picture for a word: "search" is a magnifying glass. */
const ICON_FONT = /(^|\s)material-(icons|symbols)/;

/** How WordPress wrote figures before there was an element for them. */
const FIGURES = [
  [/(^|\s)wp-caption(\s|$)/, 'figure'],
  [/(^|\s)wp-caption-text(\s|$)/, 'figcaption'],
];

/** Attributes that Readability or the reader of HuangNotes look at. */
const KEPT = ['id', 'class', 'role', 'rel', 'itemprop', 'start', 'colspan', 'rowspan', 'aria-level'];

/** Where pages keep the address of a picture until it scrolls into view. */
const LATE = /^data-(?:(?:lazy|original|actual|image|img|hi-?res)-?)?(?:src(?:set)?|set|original|lazy(?:load)?|echo|url|image|img)$/i;
const PICTURE_FILE = /\.(?:jpe?g|png|gif|webp|avif|bmp)(?:[?#!@]|$)/i;

/** Players that are a page of their own. */
const PLAYERS = /^https:\/\/(?:[\w-]+\.)*(?:youtube(?:-nocookie)?|vimeo|dailymotion|bilibili|v\.qq|twitch|soundcloud|spotify|archive)\.(?:com|tv|org)\//;

/**
 * @param {Document} page
 * @param {Document} doc  the inert document that receives the copy
 * @param {Range} [range]  copies only what lies in it
 */
export function copier(page, doc, range) {
  const view = /** @type {Window} */ (page.defaultView);
  const base = page.baseURI;
  const secure = page.URL.startsWith('https:');
  let wholeText = 0;

  /**
   * Whether a layer or a form holds so much of the text that it must be the
   * page itself.
   * @param {HTMLElement} node
   */
  function isThePage(node) {
    const length = (/** @type {HTMLElement} */ element) => (element.innerText ?? element.textContent).length;
    wholeText ||= length(page.body);
    return length(node) * 3 > wholeText;
  }

  /** @param {Node} node */
  const outside = (node) => range !== undefined && !range.intersectsNode(node);

  /** @param {Text} node */
  function selectedText(node) {
    const end = node === range?.endContainer ? range.endOffset : node.length;
    const start = node === range?.startContainer ? range.startOffset : 0;
    return node.data.slice(start, end);
  }

  /** @param {CSSStyleDeclaration} style @param {boolean} afloat @returns {Around} */
  const look = (style, afloat) => ({
    italic: /italic|oblique/.test(style.fontStyle),
    bold: Number(style.fontWeight) >= 600 || style.fontWeight === 'bold',
    lines: /^(pre|break)/.test(style.whiteSpace),
    afloat,
    row: /flex|grid/.test(style.display),
  });

  /** @param {Element} node @returns {Around} */
  const lookOf = (node) => look(view.getComputedStyle(node), false);

  /** @param {Node} node @param {Element} out @param {Around} around */
  function copy(node, out, around) {
    if (outside(node)) return;
    if (node.nodeType === 3) copyText(/** @type {Text} */ (node), out, around);
    if (node.nodeType === 1) copyElement(/** @type {HTMLElement} */ (node), out, around);
  }

  /** @param {Element} node @param {Element} out @param {Around} [around] */
  function copyChildren(node, out, around = lookOf(node)) {
    // A selection lies in one tree and doesn't see into components.
    const root = (!range && node.shadowRoot) || node;
    const slotted = node.localName === 'slot' ? /** @type {HTMLSlotElement} */ (node).assignedNodes() : [];
    for (const child of slotted.length ? slotted : root.childNodes) copy(child, out, around);
  }

  /** @param {Text} node @param {Element} out @param {Around} around */
  function copyText(node, out, around) {
    // Hyphens that show only where a line breaks would cut words in two.
    const text = selectedText(node).replaceAll('\u00ad', '');
    if (!around.lines) return out.append(text);
    text.split(/\r?\n/).forEach((line, i) => {
      if (i) out.append(doc.createElement('br'));
      if (line) out.append(line);
    });
  }

  /**
   * Words for screen readers: one pixel large, or far outside the window.
   * @param {CSSStyleDeclaration} style
   */
  function isSpoken(style) {
    const tiny = parseFloat(style.width) <= 1 && parseFloat(style.height) <= 1 && style.overflow !== 'visible';
    return style.position === 'absolute' && (tiny || parseFloat(style.left) < -5000);
  }

  /** @param {Element} node @param {(other: Element) => boolean} fits */
  const hasNeighbour = (node, fits) => [...(node.parentElement?.children ?? [])].some((other) => other !== node && fits(other));

  /** @param {Element} node */
  const isDrawn = (node) => node.getAttribute('aria-hidden') === 'true' && !node.querySelector('img');

  /** @param {Element} node */
  const hasWords = (node) => /[\p{L}\p{N}]/u.test(node.textContent);

  /** @param {HTMLElement} node @param {CSSStyleDeclaration} style @param {boolean} afloat */
  function isHidden(node, style, afloat) {
    if (style.display === 'none' || (range && style.userSelect === 'none')) return true;
    // Pages hide pictures until they have arrived.
    if (node.localName === 'img' || node.localName === 'picture') return false;
    // A menu that waits to be opened. What is invisible but has its place in
    // the text only waits to fade in.
    if (afloat && style.visibility !== 'visible') return true;
    // Cookie notices, chat buttons, bars that stay while the page scrolls.
    const isLayer = style.position === 'fixed' || node.matches('dialog, [role="dialog"], [role="alertdialog"]');
    if (isLayer && !range && !isThePage(node)) return true;
    // Drop capitals and prices may be there twice: in pieces for the eye, and
    // whole for screen readers. The whole one reads better.
    if (isSpoken(style)) return !hasNeighbour(node, (other) => isDrawn(other) && hasWords(other));
    if (!isDrawn(node)) return false;
    // Without words it is an ornament, such as the "#" beside a heading.
    return node.localName === 'a' || !hasWords(node) || hasNeighbour(node, (other) => isSpoken(view.getComputedStyle(other)));
  }

  /** @param {HTMLElement} node @param {Element} out @param {Around} around */
  function copyElement(node, out, around) {
    const name = node.localName;
    if (MACHINERY.has(name) || (!range && node.matches(FURNITURE))) return;
    // Browsers with scripts don't show it, but it may hold what they will.
    if (name === 'noscript') return copyFallback(node, out);
    const kind = node.getAttribute('class') ?? '';
    if (ICON_FONT.test(kind)) return;
    if (name === 'math' || name === 'mjx-container') {
      return out.append(formula(node) ?? (node.querySelector('math') ?? node).textContent);
    }
    if (/(^|\s)(katex|mwe-math-element)(\s|$)/.test(kind)) {
      const source = formula(node);
      if (source) return out.append(source);
    }
    const style = view.getComputedStyle(node);
    const afloat = around.afloat || style.position === 'absolute' || style.position === 'fixed';
    if (isHidden(node, style, afloat)) return;
    const inside = look(style, afloat);
    const verse = name === 'pre' && /verse|poe/i.test(kind);
    if (name === 'br' || name === 'hr') return out.append(doc.createElement(name));
    if (name === 'img') return copyPicture(/** @type {HTMLImageElement} */ (node), out);
    if (name === 'video' || name === 'audio') return copyPlayer(/** @type {HTMLMediaElement} */ (node), out);
    if (name === 'iframe') return copyFrame(/** @type {HTMLIFrameElement} */ (node), out);
    if (name === 'pre' && !verse) return copyListing(node, out);
    // Pictures that open larger are buttons.
    if (name === 'button') return node.querySelectorAll('img').forEach((img) => copyPicture(img, out));
    if (name === 'form') {
      // Forums and old sites put whole pages into one.
      const part = doc.createElement('div');
      copyChildren(node, part, inside);
      if (range || part.textContent.trim().length > FORM_TEXT || isThePage(node)) out.append(part);
      return;
    }

    const inLine = isInLine(name, style, around);
    const figure = FIGURES.find(([sign]) => /** @type {RegExp} */ (sign).test(kind))?.[1];
    const made = doc.createElement(String(figure ?? (KNOWN.has(name) ? name : inLine ? 'span' : 'div')));
    for (const attribute of KEPT) {
      const value = node.getAttribute(attribute);
      if (value) made.setAttribute(attribute, value);
    }
    if (name === 'a') {
      const href = linkTarget(node.getAttribute('href'), base);
      if (href) made.setAttribute('href', href);
      if (!node.id && node.getAttribute('name')) made.id = node.getAttribute('name') ?? '';
    }
    if (name === 'li') {
      const box = /** @type {HTMLInputElement | null} */ (node.querySelector('input[type="checkbox"]:disabled'));
      if (box && box.closest('li') === node) made.dataset.checked = String(box.checked);
    }
    if (name === 'table') {
      if (isLayout(node)) made.setAttribute('role', 'presentation');
    } else {
      const said = node.style?.textAlign || node.getAttribute('align') || /has-text-align-(\w+)/.exec(kind)?.[1];
      const align = name === 'center' ? name : said;
      if (align === 'center' || align === 'right') made.dataset.align = align;
    }
    if (around.row && inLine) out.append(' ', made, ' ');
    // A link or a bold line with a place of its own is a paragraph.
    else if (WORDS.has(name) && !inLine) out.appendChild(doc.createElement('div')).append(made);
    else out.append(made);
    // Verse keeps the line breaks of its source as they are.
    copyChildren(node, withLook(node, style, made, inside, around), verse ? { ...inside, lines: false } : inside);
  }

  /**
   * Whether an element is part of a line. Those that float, lie above the page
   * or stand in a row count as blocks in the browser, but a drop capital is
   * part of its word all the same.
   * @param {string} name
   * @param {CSSStyleDeclaration} style
   * @param {Around} around
   */
  function isInLine(name, { display, cssFloat, position }, around) {
    if (display === 'contents') return true;
    // Cards in a row are blocks that stand in a line.
    if (name === 'div') return display === 'inline';
    const isForced = around.row || /left|right/.test(cssFloat) || position === 'absolute' || position === 'fixed';
    return /^(inline|ruby)/.test(display) || (isForced && (name === 'span' || WORDS.has(name)));
  }

  /**
   * Style sheets stay behind, so what they say about a word has to become an
   * element. What they say about whole blocks is the design of the page.
   * Returns where the children go.
   * @param {HTMLElement} node
   * @param {CSSStyleDeclaration} style
   * @param {HTMLElement} made
   * @param {Around} inside
   * @param {Around} around
   */
  function withLook(node, style, made, inside, around) {
    const mute = made.localName === 'span' || made.localName === 'font';
    /** @type {[string, unknown][]} */
    const looks = [
      ['em', inside.italic && !around.italic && (mute || node.style?.fontStyle)],
      ['strong', inside.bold && !around.bold && (mute || node.style?.fontWeight)],
      ['s', mute && /line-through/.test(style.textDecorationLine)],
      ['sup', mute && style.verticalAlign === 'super'],
      ['sub', mute && style.verticalAlign === 'sub'],
    ];
    let inner = made;
    for (const [name, on] of looks) if (on) inner = inner.appendChild(doc.createElement(name));
    return inner;
  }

  /** Whether a table only arranges the page. @param {Element} table */
  function isLayout(table) {
    const role = table.getAttribute('role');
    if (role === 'presentation' || role === 'none') return true;
    return !table.querySelector('th, caption') && table.querySelector('h1, h2, article, section, p + p + p + p') !== null;
  }

  /**
   * Formulas are drawn out of a hundred pieces. Their source reads better.
   * @param {Element} node
   */
  function formula(node) {
    const source =
      node.querySelector('annotation[encoding="application/x-tex"]')?.textContent ??
      (node.matches('[alttext]') ? node : node.querySelector('[alttext]'))?.getAttribute('alttext');
    if (!source?.trim()) return null;
    const code = doc.createElement('code');
    code.textContent = source.trim().replace(/^\{\\displaystyle ([^]*)\}$/, '$1').trim();
    return code;
  }

  /** @param {HTMLElement} pre @param {Element} out */
  function copyListing(pre, out) {
    const text = listing(pre);
    // The numbers beside a listing are a column of their own.
    if (!text.trim() || /^\s*1\s*\n\s*2\s*(\n[\s\d]*)?$/.test(text)) return;
    const language = languageOf(pre);
    const made = doc.createElement('pre');
    // Without a <code> it may be a plain text file, which is no listing.
    const holder = language || pre.querySelector('code') ? made.appendChild(doc.createElement('code')) : made;
    if (language) holder.className = `language-${language}`;
    holder.textContent = text;
    out.append(made);
  }

  /** The text of a listing, whose lines may be elements. @param {Node} node @returns {string} */
  function listing(node) {
    let text = '';
    let ended = false;
    const add = (/** @type {string} */ more) => {
      if (!more) return;
      if (ended && text && !text.endsWith('\n') && !more.startsWith('\n')) text += '\n';
      text += more;
      ended = false;
    };
    for (const child of node.childNodes) {
      if (outside(child)) continue;
      if (child.nodeType === 3) add(selectedText(/** @type {Text} */ (child)));
      if (child.nodeType !== 1) continue;
      const element = /** @type {HTMLElement} */ (child);
      if (element.localName === 'br') add('\n');
      if (MACHINERY.has(element.localName) || element.localName === 'button') continue;
      const { display, userSelect } = view.getComputedStyle(element);
      // Line numbers and prompts are what can't be selected.
      if (display === 'none' || userSelect === 'none') continue;
      const isLine = !/^(inline|contents|table-cell)/.test(display);
      ended ||= isLine;
      add(listing(element));
      ended ||= isLine;
    }
    return text;
  }

  /** @param {Element} pre */
  function languageOf(pre) {
    const code = pre.querySelector('code');
    for (const place of [code, pre, pre.parentElement, pre.parentElement?.parentElement]) {
      if (!place) continue;
      // Further out, "lang-en" is about the language of the page.
      const inClass = place === code || place === pre ? /(?:^|\s)lang-([\w+#.-]+)/i.exec(place.className) : null;
      const named =
        place.getAttribute('data-lang') ??
        place.getAttribute('data-language') ??
        (inClass ?? /(?:^|\s)(?:language-|highlight-source-|brush:\s*)([\w+#.-]+)/i.exec(place.className))?.[1];
      if (named && named !== 'none') return named.toLowerCase();
    }
    return null;
  }

  /**
   * Browsers ask for the pictures of a secure page over a secure connection,
   * whatever the page says.
   * @param {string | null | undefined} address
   */
  function pictureAddress(address) {
    const whole = absolute(address, base, ['http:', 'https:', 'data:', 'blob:']);
    return secure && whole ? whole.replace(/^http:/, 'https:') : whole;
  }

  /** @param {string | null | undefined} address @param {Partial<Candidate>} [size] @returns {Candidate[]} */
  function candidate(address, size) {
    const url = pictureAddress(address);
    return url && !url.startsWith('data:') ? [{ ...size, url }] : [];
  }

  /** @param {string | null | undefined} srcset */
  const candidates = (srcset) => parseSrcset(srcset).flatMap(({ url, ...size }) => candidate(url, size));

  /**
   * What an element keeps for later.
   * @param {Element} node
   * @returns {Candidate[]}
   */
  function lateCandidates(node) {
    return [...node.attributes].flatMap(({ name, value }) => {
      if (!LATE.test(name)) return [];
      if (/\s[\d.]+[wx]\s*(,|$)/.test(value)) return candidates(value);
      const sure = /src$|original$/i.test(name) || PICTURE_FILE.test(value);
      return sure && !/^\s*[[{]/.test(value) ? candidate(value) : [];
    });
  }

  /** @param {Element} noscript */
  const picturesIn = (noscript) => [
    ...new DOMParser().parseFromString(noscript.textContent, 'text/html').querySelectorAll('img'),
  ];

  /** The same picture as browsers without scripts get it. @param {Element} img */
  function fallbackCandidates(img) {
    const beside = [img.nextElementSibling, img.parentElement?.nextElementSibling];
    const noscript = beside.find((element) => element?.localName === 'noscript');
    return (noscript ? picturesIn(noscript) : []).flatMap((same) => [
      ...candidates(same.getAttribute('srcset')),
      ...candidate(same.getAttribute('src')),
    ]);
  }

  /**
   * The best address of a picture, and the one the page shows now.
   * @param {HTMLImageElement} img
   */
  function addresses(img) {
    const box = img.getBoundingClientRect();
    const loaded = img.complete && img.naturalWidth > 0;
    const shown = pictureAddress(img.currentSrc || img.getAttribute('src'));
    const own = lateCandidates(img);
    if (!own.length && (!shown || shown.startsWith('data:'))) own.push(...fallbackCandidates(img));
    const late = own.length > 0;
    own.push(...candidates(img.getAttribute('srcset')));
    // What stands there until the picture arrives is empty or a blur.
    if (shown && (!late || (loaded && !shown.startsWith('data:')))) {
      own.push(loaded ? { url: shown, width: img.naturalWidth } : { url: shown });
    }
    const around = img.parentElement?.localName === 'picture' ? img.parentElement : null;
    const sources = [...(around?.querySelectorAll('source') ?? [])]
      .filter((source) => !source.media || view.matchMedia(source.media).matches)
      .map((source) => ({
        type: source.type,
        crop: Boolean(source.media),
        set: [...lateCandidates(source), ...candidates(source.getAttribute('srcset'))],
      }));
    const url = choose(own, sources, box.width || Number(img.getAttribute('width')) || undefined);
    return { url, shown: loaded ? shown : null, late, box };
  }

  /** @param {HTMLImageElement} img @param {Element} out */
  function copyPicture(img, out) {
    const alt = (img.getAttribute('alt') ?? '').trim();
    const kind = img.getAttribute('class') ?? '';
    // Emoji belong to the sentence.
    if (/emoji|smiley/i.test(kind)) return out.append(alt);
    const { url, shown, late, box } = addresses(img);
    if (!url) return;
    const said = ['width', 'height'].map((side) => parseFloat(img.getAttribute(side) ?? ''));
    // Until a picture has arrived, only what the page says about it counts.
    const isHere = shown !== null && !late;
    const isDot = isHere
      ? Math.min(img.naturalWidth, img.naturalHeight) <= 2
      : !late && Math.max(box.width, box.height) <= 2 && said.every((side) => side <= 2);
    // One pixel that tells somebody who was here, or holds a gap open.
    if (isDot) return;
    const size = (isHere && Math.max(box.width, box.height)) || Math.max(...said) || Infinity;
    if (size < 40) {
      // An icon says nothing without its page, unless it stands for a sign.
      if (/^[^\p{L}\p{N}]+$/u.test(alt)) out.append(alt);
      return;
    }
    const made = doc.createElement('img');
    made.setAttribute('src', url);
    if (alt) made.setAttribute('alt', alt);
    if (kind) made.className = kind;
    if (shown && shown !== url && !shown.startsWith('data:')) made.dataset.other = shown;
    out.append(made);
  }

  /**
   * Pictures for browsers without scripts. Beside one that a script put there
   * they would be the same again.
   * @param {HTMLElement} noscript
   * @param {Element} out
   */
  function copyFallback(noscript, out) {
    if (!noscript.parentElement?.querySelector('img')) picturesIn(noscript).forEach((img) => copyPicture(img, out));
  }

  /** A line of its own with a link. @param {string} text @param {string} href @param {Element} out */
  function reference(text, href, out) {
    const link = out.appendChild(doc.createElement('p')).appendChild(doc.createElement('a'));
    link.setAttribute('href', href);
    link.textContent = text;
  }

  /** @param {HTMLMediaElement} player @param {Element} out */
  function copyPlayer(player, out) {
    const listed = [...player.querySelectorAll('source')].map((source) => source.getAttribute('src'));
    const all = [player.currentSrc, player.getAttribute('src'), ...listed];
    const href = all.map((src) => absolute(src, base)).find(Boolean);
    if (!href) return;
    const name = player.getAttribute('aria-label') || player.title || fileName(href) || href;
    reference(`${player.localName === 'video' ? 'Video' : 'Audio'}: ${name}`, href, out);
  }

  /** @param {HTMLIFrameElement} frame @param {Element} out */
  function copyFrame(frame, out) {
    const src = absolute(frame.getAttribute('src'), base) ?? lateCandidates(frame)[0]?.url;
    if (!src || !PLAYERS.test(src)) return;
    // Opened by itself, the address of a player shows an error.
    const href = src
      .replace(/^https:\/\/[^/]*youtube[^/]*\/embed\/([\w-]+).*/, 'https://www.youtube.com/watch?v=$1')
      .replace(/^https:\/\/player\.vimeo\.com\/video\/(\d+).*/, 'https://vimeo.com/$1');
    reference(`${/soundcloud|spotify/.test(src) ? 'Audio' : 'Video'}: ${frame.title || href}`, href, out);
  }

  return { copy, copyChildren, lookOf, addresses };
}
