<script lang="ts">
  import type { Editor } from '@tiptap/core';
  import { MARKS } from '../marks';
  import { askText } from '../ui/ask.svelte';
  import IconButton from '../ui/IconButton.svelte';
  import { openMenu } from '../ui/menu.svelte';
  import { floatBy } from './float';

  let { editor, turn, oncomment }: { editor: Editor; turn: number; oncomment: () => void } = $props();

  const on = $derived.by(() => {
    void turn;
    const is = (name: string, attrs?: object) => editor.isActive(name, attrs);
    return {
      bold: is('bold'),
      italic: is('italic'),
      underline: is('underline'),
      strike: is('strike'),
      highlight: is('highlight'),
      link: is('link'),
      heading: [1, 2, 3].find((level) => is('heading', { level })),
    };
  });

  const anchor = $derived.by(() => {
    void turn;
    const { from, to } = editor.state.selection;
    return () => {
      if (editor.isDestroyed) return null;
      const [a, b] = [editor.view.coordsAtPos(from), editor.view.coordsAtPos(to, -1)];
      const oneLine = Math.abs(a.top - b.top) < 4;
      return { left: oneLine ? a.left : Math.min(a.left, b.left), right: oneLine ? b.right : Math.max(a.right, b.right), top: a.top, bottom: b.bottom };
    };
  });

  const run = () => editor.chain().focus();

  async function editLink() {
    const now = editor.getAttributes('link').href as string | undefined;
    const href = await askText({
      title: now ? 'Change the link' : 'Add a link',
      label: 'Address. To link a note, type @ in the text instead.',
      value: now ?? 'https://',
      action: 'Set link',
    });
    if (href === null) return;
    const clean = href.trim();
    if (!clean || clean === 'https://') run().extendMarkRange('link').unsetLink().run();
    else run().extendMarkRange('link').setLink({ href: clean }).run();
  }

  async function editRuby() {
    const rt = await askText({
      title: 'Reading above the text',
      label: 'Furigana or pinyin. Leave it empty to remove it.',
      value: (editor.getAttributes('ruby').rt as string) ?? '',
      action: 'Set reading',
    });
    if (rt !== null) run().setRuby(rt.trim()).run();
  }

  function more(event: MouseEvent) {
    const align = (value: string, label: string) => ({
      label,
      icon: `text-align-${value}`,
      checked: editor.isActive({ textAlign: value }),
      run: () => (editor.isActive({ textAlign: value }) ? run().unsetTextAlign().run() : run().setTextAlign(value).run()),
    });
    openMenu(event.currentTarget as HTMLElement, [
      ...([1, 2, 3] as const).map((level) => ({
        label: ['Large heading', 'Medium heading', 'Small heading'][level - 1]!,
        icon: ['text-h-one', 'text-h-two', 'text-h-three'][level - 1]!,
        checked: on.heading === level,
        run: () => run().toggleHeading({ level }).run(),
      })),
      { label: 'Quotation', icon: 'quotes', checked: editor.isActive('blockquote'), run: () => run().toggleBlockquote().run() },
      'line',
      { label: 'Alignment', icon: 'text-align-left', items: [align('left', 'Left'), align('center', 'Centre'), align('right', 'Right'), align('justify', 'Justified')] },
      {
        label: 'Marker colour',
        icon: 'highlighter',
        items: MARKS.map((label, i) => ({
          label,
          checked: editor.isActive('highlight', { color: String(i + 1) }),
          run: () => run().setHighlight({ color: String(i + 1) }).run(),
        })),
      },
      'line',
      { label: 'Superscript', icon: 'text-superscript', checked: editor.isActive('superscript'), run: () => run().toggleSuperscript().run() },
      { label: 'Subscript', icon: 'text-subscript', checked: editor.isActive('subscript'), run: () => run().toggleSubscript().run() },
      { label: 'Code', icon: 'code', checked: editor.isActive('code'), run: () => run().toggleCode().run() },
      { label: 'Reading above the text', icon: 'translate', checked: editor.isActive('ruby'), run: editRuby },
      'line',
      { label: 'Clear formatting', icon: 'x', run: () => run().unsetAllMarks().clearNodes().run() },
    ]);
  }
</script>

<!-- svelte-ignore a11y_interactive_supports_focus -->
<div class="bar" role="toolbar" aria-label="Formatting" onmousedown={(e) => e.preventDefault()} {@attach floatBy(anchor)}>
  <IconButton icon="text-b" label="Bold" shortcut="Mod+B" on={on.bold} onclick={() => run().toggleBold().run()} />
  <IconButton icon="text-italic" label="Italic" shortcut="Mod+I" on={on.italic} onclick={() => run().toggleItalic().run()} />
  <IconButton icon="text-underline" label="Underline" shortcut="Mod+U" on={on.underline} onclick={() => run().toggleUnderline().run()} />
  <IconButton icon="text-strikethrough" label="Strike through" shortcut="Mod+Shift+S" on={on.strike} onclick={() => run().toggleStrike().run()} />
  <IconButton icon="highlighter" label="Marker" shortcut="Mod+Shift+H" on={on.highlight} onclick={() => run().toggleHighlight({ color: '1' }).run()} />
  <i></i>
  <IconButton icon="link-simple" label="Link" on={on.link} onclick={editLink} />
  <IconButton icon="chat-teardrop-text" label="Comment" shortcut="Mod+Alt+M" onclick={oncomment} />
  <IconButton icon="dots-three" label="More formatting" onclick={more} />
</div>

<style>
  .bar {
    position: fixed;
    z-index: 40;
    display: flex;
    align-items: center;
    gap: 1px;
    padding: 3px;
    border: 1px solid var(--line);
    border-radius: var(--r-3);
    background: var(--page);
    box-shadow: var(--shadow);
  }
  i {
    width: 1px;
    height: 18px;
    margin: 0 4px;
    background: var(--line);
  }
</style>
