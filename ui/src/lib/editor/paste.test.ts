import { describe, expect, it } from 'vitest';
import { cleanHtml, looksLikeMarkdown } from './paste';

describe('cleanHtml', () => {
  it('unwraps the bold that Google Docs puts around everything', () => {
    const html = '<meta charset="utf-8"><b style="font-weight:normal;" id="docs-internal-guid-1"><p>One <b>two</b></p></b>';
    expect(cleanHtml(html)).toBe('<p>One <b>two</b></p>');
  });
  it('drops what Word adds', () => {
    const html = '<style>p{mso-x:1}</style><!--[if gte mso 9]><xml>x</xml><![endif]--><p class="MsoNormal">Text<o:p></o:p></p>';
    expect(cleanHtml(html)).toBe('<p class="MsoNormal">Text</p>');
  });
});

describe('looksLikeMarkdown', () => {
  it.each([
    ['# Chapter 1\n\nText', true],
    ['- one\n- two', true],
    ['It was **very** late.', true],
    ['It was late. She left - alone.', false],
    ['3 * 4 * 5', false],
    ['“No,” he said.\nShe laughed.', false],
  ])('%j', (text, is) => expect(looksLikeMarkdown(text)).toBe(is));
});
