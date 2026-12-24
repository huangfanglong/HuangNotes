import { expect, it } from 'vitest';
import { withoutSite } from '../src/page/title.js';

it.each([
  ['Walking the Danakil – Slow Roads', 'Slow Roads', 'slow.example', 'Walking the Danakil'],
  ['The Harbour - The Salt Road | Royal Road', '', 'www.royalroad.com', 'The Harbour - The Salt Road'],
  ['Wikipedia: Salt - Wikipedia', '', 'en.wikipedia.org', 'Wikipedia: Salt'],
  ['Đường Muối - Chương 12: Bến Cảng - Truyện FULL', '', 'truyenfull.vn', 'Đường Muối - Chương 12: Bến Cảng'],
  ['第三章_盐路_起点中文网', '起点中文网', 'www.qidian.com', '第三章_盐路'],
  ['Slow Roads » Salt', 'Slow Roads', 'slow.example', 'Salt'],
  // The number of a chapter is not the name of a site.
  ['The Salt Road - Chapter 12', '', 'example.org', 'The Salt Road - Chapter 12'],
  ['Example', 'Example', 'example.org', 'Example'],
  ['  Two\n lines ', '', 'example.org', 'Two lines'],
  ['', '', 'example.org', ''],
])('%j on %j', (title, site, host, rest) => {
  expect(withoutSite(title, site, host)).toBe(rest);
});
