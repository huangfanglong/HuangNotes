import { describe, expect, it } from 'vitest';
import { sketchPicture } from './picture';

const drawn = (inside: string) => sketchPicture({ type: 'sketch', preview: `<svg viewBox="0 0 90 60" width="90" height="60" onload="alert(1)">${inside}</svg>` })!;

describe('the picture of a sketch', () => {
  it('has its shapes, its words and their fonts', () => {
    const picture = drawn(
      '<!-- made by the tool --><metadata></metadata><defs><clipPath id="frame"><rect width="9" height="9" rx="2"></rect></clipPath></defs>' +
        '<g transform="translate(12 12) rotate(0 5 5)" clip-path="url(#frame)" stroke-linecap="round"><path d="M0 0 L9 9" stroke="#1e1e1e" stroke-width="2" fill="none"></path></g>' +
        '<text x="0" y="31.7" font-family="Georgia, Literata Variable" font-size="36px" fill="#1e1e1e" text-anchor="middle" direction="ltr" style="white-space: pre;">Quay&nbsp;&amp;  wall</text>',
    );
    expect([picture.getAttribute('viewBox'), picture.getAttribute('width')]).toEqual(['0 0 90 60', '90']);
    expect([...picture.querySelectorAll('*')].map((part) => part.localName.toLowerCase())).toEqual(['defs', 'clippath', 'rect', 'g', 'path', 'text']);
    expect(picture.querySelector('g')!.getAttribute('clip-path')).toBe('url(#frame)');
    const text = picture.querySelector('text')!;
    expect(text.textContent).toBe('Quay\u00a0&  wall');
    expect([...text.attributes].map((one) => one.name)).toEqual(['x', 'y', 'font-family', 'font-size', 'fill', 'text-anchor', 'direction']);
  });

  it('has nothing that runs, loads or leads elsewhere', () => {
    const picture = drawn(
      '<foreignObject><iframe src="https://example.com"></iframe></foreignObject><image href="https://example.com/a.png"></image><use href="#x"></use>' +
        '<a href="https://example.com"><path d="M0 0" onclick="alert(1)" fill="url(https://example.com/a.svg#b)" stroke="url( \'//example.com/a.svg#b\')" style="fill: red"></path></a><script>alert(1)</script>',
    );
    expect(picture.outerHTML).not.toMatch(/alert|example|script|href|style|on\w+=/);
    // What had a link is still there.
    expect(picture.querySelector('g path')!.getAttribute('d')).toBe('M0 0');
  });

  it('is nothing before anything was drawn', () => {
    expect(sketchPicture({ type: 'sketch', preview: '' })).toBeNull();
    expect(sketchPicture({ type: 'sketch' })).toBeNull();
  });
});
