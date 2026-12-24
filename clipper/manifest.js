/**
 * @param {'chrome' | 'firefox'} browser
 * @param {string} version
 */
export function manifest(browser, version) {
  const firefox = browser === 'firefox';
  const icons = { 16: 'icon/16.png', 32: 'icon/32.png', 48: 'icon/48.png', 128: 'icon/128.png' };
  return {
    manifest_version: 3,
    name: 'HuangNotes clipper',
    version,
    description: 'Saves pages, selections and pictures to your own HuangNotes.',
    icons,
    action: { default_title: 'Save to HuangNotes', default_popup: 'popup.html', default_icon: icons },
    options_ui: { page: 'options.html', open_in_tab: true },
    commands: { _execute_action: { suggested_key: { default: 'Alt+Shift+H' } } },
    background: firefox
      ? { scripts: ['background.js'], type: 'module' }
      : { service_worker: 'background.js', type: 'module' },
    // The clipper sees a page only when it is opened there.
    permissions: ['activeTab', 'contextMenus', 'scripting', 'storage'],
    // Firefox has no ports in these.
    host_permissions: [firefox ? 'http://127.0.0.1/*' : 'http://127.0.0.1:47611/*'],
    // Asked for in the settings: the address of a server, and pictures that lie
    // on other sites than their page.
    optional_host_permissions: ['https://*/*', 'http://localhost/*', ...(firefox ? [] : ['http://127.0.0.1/*'])],
    content_security_policy: {
      // Nothing from elsewhere. Without a policy of its own, Firefox would ask
      // the app for https://, which it doesn't speak.
      extension_pages:
        "default-src 'none'; script-src 'self'; object-src 'none'; style-src 'self'; img-src 'self'; " +
        "connect-src https: http://127.0.0.1:* http://localhost:*; base-uri 'none'; form-action 'none'",
    },
    ...(firefox
      ? {
          browser_specific_settings: {
            gecko: {
              id: 'clipper@huangnotes.local',
              strict_min_version: '140.0',
              // To the owner's own HuangNotes, but out of the browser all the same.
              data_collection_permissions: { required: ['websiteContent'] },
            },
          },
        }
      : { minimum_chrome_version: '123' }),
  };
}
