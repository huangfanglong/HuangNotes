# HuangNotes clipper

A browser extension that saves a page, a selection, a picture or a link to your
own HuangNotes: the app on the same computer, or your server. It sends nothing
to anybody else.

## Build

```
npm install
npm run clipper
```

This writes `clipper/dist/chrome` and `clipper/dist/firefox`.

## Load

**Chrome, Edge, Brave.** Open `chrome://extensions`, turn on Developer mode,
press Load unpacked and pick `clipper/dist/chrome`. After another build, press
the reload button of the extension.

**Firefox 140 or later.** Open `about:debugging#/runtime/this-firefox`, press
Load Temporary Add-on and pick `clipper/dist/firefox/manifest.json`. Firefox
forgets it when it closes. To keep it, the folder has to be zipped and signed by
Mozilla, or installed in Firefox Developer Edition or ESR with
`xpinstall.signatures.required` turned off in `about:config`.

## Connect

The settings open after the first installation.

- **The app on this computer.** In HuangNotes, open Settings > Web clipper, turn
  the clipper on and copy the code.
- **A server.** On the server, run `huangnotes-server device add clipper` and
  copy the code it shows. The address has to start with `https://`, unless the
  server runs on this computer.

## Permissions

| Permission | What it is for |
|---|---|
| `activeTab`, `scripting` | Reading the page in front of you when you open the clipper or pick it from the context menu. It runs on no page by itself. |
| `contextMenus` | The entries in the context menu. |
| `storage` | The address and the code. They stay in this browser and are not synced. |
| `http://127.0.0.1:47611` | The app. Firefox has no ports in permissions, so there it is this computer as a whole. |
| The address of a server | Asked for when you save it in the settings. |
| All `https` sites | Only if you allow it in the settings. It is for pictures that lie on another site than their page; without it they stay links. |

## Files

| Path | What it holds |
|---|---|
| `src/page` | What runs in a page: copying what is visible, finding the article, tidying. Built into one `page.js`. |
| `src/lib` | Connection, settings, pictures and their limits. |
| `src/background.js` | Saving, for the popup and the context menu. |
| `src/popup.*`, `src/options.*` | The two windows. `style.css` has the colours of the app. |
| `icon` | The drawing, and its PNG files at four sizes. |

## Tests

```
npx vitest run --root clipper
npx tsc -p clipper/jsconfig.json
```
