/** Keeps a bar next to something in the text while the page scrolls. */
import type { Attachment } from 'svelte/attachments';

export interface Anchor {
  left: number;
  right: number;
  top: number;
  bottom: number;
}

/**
 * Places the element above the anchor, or below it where there is no room.
 * `find` returns null while the anchor is out of sight.
 */
export function floatBy(find: () => Anchor | null, prefer: 'above' | 'below' = 'above'): Attachment<HTMLElement> {
  return (element) => {
    let frame = 0;
    const place = () => {
      const anchor = find();
      const { width, height } = element.getBoundingClientRect();
      const hidden = !anchor || anchor.bottom < 40 || anchor.top > innerHeight - 20;
      element.style.visibility = hidden ? 'hidden' : 'visible';
      if (!anchor || hidden) return;
      const above = anchor.top - height - 8;
      const below = anchor.bottom + 8;
      const roomAbove = above > 48;
      const roomBelow = below + height < innerHeight - 8;
      const top = prefer === 'above' ? (roomAbove ? above : below) : roomBelow ? below : above;
      const middle = (anchor.left + anchor.right) / 2 - width / 2;
      element.style.top = `${Math.max(52, top)}px`;
      element.style.left = `${Math.max(8, Math.min(middle, innerWidth - width - 8))}px`;
    };
    const later = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(place);
    };
    place();
    addEventListener('scroll', later, true);
    addEventListener('resize', later);
    const size = new ResizeObserver(later);
    size.observe(element);
    return () => {
      cancelAnimationFrame(frame);
      size.disconnect();
      removeEventListener('scroll', later, true);
      removeEventListener('resize', later);
    };
  };
}
