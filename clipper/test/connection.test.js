import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const contains = vi.fn();
const request = vi.fn();
vi.stubGlobal('chrome', {
  permissions: { contains },
  runtime: { getManifest: () => ({ host_permissions: ['http://127.0.0.1:47611/*'] }) },
});
const { COMPUTER, hello, permissionFor, send, serverAddress } = await import('../src/lib/connection.js');
const { connection } = await import('../src/lib/settings.js');

/** @type {import('../src/lib/connection.js').Connection} */
const computer = { place: 'computer', address: COMPUTER, code: 'abc' };
/** @type {import('../src/lib/connection.js').Connection} */
const server = { place: 'server', address: 'https://notes.example.org/hn', code: 'abc' };
const clip = { title: 'Salt', url: 'https://example.org/', html: '<p>Salt</p>', tags: [], images: [] };

beforeEach(() => {
  contains.mockReset().mockResolvedValue(true);
  request.mockReset();
  vi.stubGlobal('fetch', request);
});
afterEach(() => vi.unstubAllGlobals());

describe('serverAddress', () => {
  it.each([
    ['https://notes.example.org', 'https://notes.example.org'],
    [' notes.example.org/ ', 'https://notes.example.org'],
    ['https://notes.example.org:8443/hn/', 'https://notes.example.org:8443/hn'],
    ['https://notes.example.org/hn/clip/hello', 'https://notes.example.org/hn'],
    ['https://mai:secret@notes.example.org/?a#b', 'https://notes.example.org'],
    ['localhost:8470', 'http://localhost:8470'],
    ['http://127.0.0.1:8470/clip', 'http://127.0.0.1:8470'],
  ])('completes %j', (typed, address) => {
    expect(serverAddress(typed)).toBe(address);
  });
  it.each([
    ['', 'Enter the address of the server.'],
    ['http://notes.example.org', 'The address of a server has to start with https://.'],
    ['ftp://notes.example.org', 'The address of a server has to start with https://.'],
    ['two words', 'This is not an address. It looks like https://notes.example.org.'],
  ])('refuses %j', (typed, sentence) => {
    expect(() => serverAddress(typed)).toThrow(sentence);
  });
});

it('asks for the permission that each browser understands', () => {
  expect(permissionFor(COMPUTER)).toEqual({ origins: ['http://127.0.0.1:47611/*'] });
  expect(permissionFor('https://notes.example.org:8443/hn')).toEqual({ origins: ['https://notes.example.org/*'] });
});

it('takes the code that belongs to the place', () => {
  const codes = { computer: 'a', server: 'b' };
  expect(connection({ place: 'computer', server: server.address, codes })).toEqual({ place: 'computer', address: COMPUTER, code: 'a' });
  expect(connection({ place: 'server', server: server.address, codes })).toEqual({ place: 'server', address: server.address, code: 'b' });
});

describe('hello', () => {
  it('sends the code and nothing else', async () => {
    request.mockResolvedValue(Response.json({ app: 'HuangNotes' }));
    await hello(server);
    const [address, init] = request.mock.calls[0] ?? [];
    expect(address).toBe('https://notes.example.org/hn/clip/hello');
    expect(init).toMatchObject({ headers: { Authorization: 'Bearer abc' }, credentials: 'omit', redirect: 'manual' });
  });
  it('is not taken in by another website', async () => {
    request.mockResolvedValue(new Response('<!doctype html>'));
    await expect(hello(server)).rejects.toThrow("There is no HuangNotes at https://notes.example.org/hn. Check the address in the clipper's settings.");
  });
  it('follows no redirect', async () => {
    request.mockResolvedValue({ type: 'opaqueredirect', ok: false, status: 0 });
    await expect(hello(server)).rejects.toThrow("notes.example.org sends the clipper on to another address. Enter that one in the clipper's settings.");
  });
  it('needs a code', async () => {
    await expect(hello({ ...computer, code: '' })).rejects.toThrow("Enter the code from HuangNotes in the clipper's settings first.");
    expect(request).not.toHaveBeenCalled();
  });
});

describe('send', () => {
  it('posts the clipping', async () => {
    request.mockResolvedValue(Response.json({ id: 'n1' }));
    await send(computer, clip);
    const [address, init] = request.mock.calls[0] ?? [];
    expect(address).toBe('http://127.0.0.1:47611/clip');
    expect(init).toMatchObject({ method: 'POST', headers: { Authorization: 'Bearer abc', 'Content-Type': 'application/json' } });
    expect(JSON.parse(init.body)).toEqual(clip);
  });

  it('says why there was no answer', async () => {
    request.mockRejectedValue(new TypeError('Failed to fetch'));
    await expect(send(computer, clip)).rejects.toThrow("HuangNotes didn't answer. Start it, and turn the clipper on under Settings > Web clipper.");
    await expect(send(server, clip)).rejects.toThrow("The server at notes.example.org can't be reached. Check that it is running, and check the address in the clipper's settings.");
    contains.mockResolvedValue(false);
    await expect(send(server, clip)).rejects.toThrow("The browser doesn't let the clipper reach notes.example.org. Save the clipper's settings again and allow it.");
  });

  it.each([
    [computer, 401, "The clipper's code doesn't match.", "The code doesn't match. Copy it again from Settings > Web clipper in HuangNotes and enter it in the clipper's settings."],
    [server, 401, '', "The code doesn't match. Make a new one on the server and enter it in the clipper's settings."],
    [computer, 400, 'The library is locked.', 'The library is locked.'],
    [computer, 400, '', "HuangNotes can't read this clipping."],
    [computer, 413, '', 'This is too much for one clipping. Select a part of the page and save that.'],
    [server, 413, '<html>', 'This is too much for notes.example.org. Allow larger uploads in the proxy in front of the server, or select a part of the page and save that.'],
    [server, 404, '', "There is no HuangNotes at https://notes.example.org/hn. Check the address in the clipper's settings."],
    [server, 502, '<html>', "HuangNotes isn't running on notes.example.org. Start it there and try again."],
    [computer, 500, '', 'HuangNotes answered with an error (500). Try again.'],
  ])('explains the answers of %o', async (to, status, said, sentence) => {
    request.mockResolvedValue(new Response(said, { status }));
    await expect(send(to, clip)).rejects.toThrow(sentence);
  });
});
