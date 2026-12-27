//! Connecting a place where notes meet, step by step.

use huangnotes_base::fonts::{NORMAL, STRONG, T3, ui};
use huangnotes_base::icons::glyph;
use huangnotes_base::tasks::{ms, sleep, spawn};
use huangnotes_base::time::{day_of, now};
use huangnotes_base::types::RemoteKind;
use huangnotes_base::ui::{Plain, Solid, button, labelled, words};
use huangnotes_base::{Id, Window, api, with};
use rune::{El, Span, TextEdit, Tx, col, rich, row, text};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::telegram::{self, Telegram};
use super::{SettingsPage, buttons, problem, prose};
use crate::files::{choose_folder, open_outside};
use crate::state::library::library;
use crate::views::parts::{busy, field, link, measure, pressable, select};

pub struct Place {
    kind: RemoteKind,
    /// What the core calls it.
    name: &'static str,
    pub label: &'static str,
    icon: &'static str,
    text: &'static str,
    /// Only for the desktop app, or only for a server. `None` is for both.
    desktop: Option<bool>,
}

pub static PLACES: [Place; 6] = [
    Place {
        kind: RemoteKind::OneDrive,
        name: "onedrive",
        label: "OneDrive",
        icon: "cloud",
        text: "The OneDrive folder of this computer. A free account has 5 GB.",
        desktop: Some(true),
    },
    Place {
        kind: RemoteKind::Telegram,
        name: "telegram",
        label: "Telegram",
        icon: "paper-plane-tilt",
        text: "A private channel in your own account. No size limit.",
        desktop: None,
    },
    Place {
        kind: RemoteKind::Mail,
        name: "mail",
        label: "Proton Mail",
        icon: "envelope-simple",
        text: "A folder in your mailbox, through Proton Mail Bridge. Needs a paid Proton plan.",
        desktop: None,
    },
    Place {
        kind: RemoteKind::Server,
        name: "server",
        label: "HuangNotes server",
        icon: "hard-drives",
        text: "A server you run yourself.",
        desktop: Some(true),
    },
    Place {
        kind: RemoteKind::Hub,
        name: "hub",
        label: "This server",
        icon: "hard-drives",
        text: "Keeps this library level with the desktop apps that sync here.",
        desktop: Some(false),
    },
    Place {
        kind: RemoteKind::Folder,
        name: "folder",
        label: "Folder",
        icon: "folder-open",
        text: "Any other that a program carries between your devices, such as Proton Drive or Syncthing.",
        desktop: Some(true),
    },
];

pub fn place(kind: RemoteKind) -> &'static Place {
    PLACES.iter().find(|place| place.kind == kind).unwrap_or(&PLACES[0])
}

/// What is in the chosen place.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct There {
    /// When the libraries that are stored there were begun.
    libraries: Vec<i64>,
    /// This library syncs with something already.
    known: bool,
    name: String,
    /// Set if the app chose it.
    folder: Option<String>,
    /// Why nothing goes on from there now.
    waits: Option<String>,
    /// More than one OneDrive on this computer.
    accounts: Option<Vec<Account>>,
}

#[derive(Clone, Debug, Deserialize)]
struct Account {
    name: String,
    path: String,
}

pub struct Setup {
    kind: Option<RemoteKind>,
    there: Option<There>,
    /// What the place was asked with.
    asked: Map<String, Value>,
    accounts: Option<Vec<Account>>,
    /// This device's library is to be stored beside the one that is there.
    fresh: bool,
    /// Whether another computer already syncs there, whose files may not have arrived.
    /// Nothing until someone has said.
    elsewhere: Option<bool>,
    pub busy: bool,
    pub problem: Option<String>,
    /// Rises with every place that is chosen. An answer for an earlier one is dropped.
    turn: u64,
    /// The files of another computer are waited for.
    waits: bool,
    /// The field into which the caret was brought last.
    field: Option<&'static str>,
    host: TextEdit,
    port: TextEdit,
    tls: bool,
    /// Another port or mail provider.
    other: bool,
    user: TextEdit,
    password: TextEdit,
    url: TextEdit,
    token: TextEdit,
    passphrase: TextEdit,
    again: TextEdit,
    pub telegram: Telegram,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            kind: None,
            there: None,
            asked: Map::new(),
            accounts: None,
            fresh: false,
            elsewhere: None,
            busy: false,
            problem: None,
            turn: 0,
            waits: false,
            field: None,
            host: TextEdit::new("127.0.0.1"),
            port: TextEdit::new("1143"),
            tls: false,
            other: false,
            user: TextEdit::new(""),
            password: TextEdit::new(""),
            url: TextEdit::new("https://"),
            token: TextEdit::new(""),
            passphrase: TextEdit::new(""),
            again: TextEdit::new(""),
            telegram: Telegram::default(),
        }
    }
}

impl Setup {
    /// A library is there that this device can open.
    fn joining(&self) -> bool {
        self.there.as_ref().is_some_and(|there| !there.known && !there.libraries.is_empty() && !self.fresh)
    }

    fn making(&self) -> bool {
        self.there.as_ref().is_some_and(|there| !there.known) && !self.joining()
    }

    /// Nothing is there yet, but the files of another device may be on their way.
    fn nothing(&self) -> bool {
        let carried = matches!(self.kind, Some(RemoteKind::OneDrive | RemoteKind::Folder));
        self.making() && carried && self.there.as_ref().is_some_and(|there| there.libraries.is_empty())
    }

    /// Where the caret belongs at this step.
    fn first_field(&self) -> Option<&'static str> {
        let asks = self.nothing() && self.elsewhere != Some(false);
        match self.kind? {
            _ if self.there.is_some() => (!asks).then_some("passphrase"),
            RemoteKind::Mail => Some("mail-user"),
            RemoteKind::Server => Some("server-url"),
            RemoteKind::Telegram => self.telegram.first_field(),
            RemoteKind::OneDrive | RemoteKind::Folder | RemoteKind::Hub => None,
        }
    }

    fn waiting(&self) -> bool {
        self.nothing() && self.elsewhere == Some(true)
    }

    /// Back to the list of places.
    fn back(&mut self) {
        *self = Self {
            turn: self.turn + 1,
            host: std::mem::take(&mut self.host),
            port: std::mem::take(&mut self.port),
            tls: self.tls,
            other: self.other,
            user: std::mem::take(&mut self.user),
            url: std::mem::take(&mut self.url),
            token: std::mem::take(&mut self.token),
            ..Self::default()
        };
    }
}

pub fn setup(w: &mut Window, id: Id<SettingsPage>) -> Option<&mut Setup> {
    Some(&mut w.get_mut(id)?.sync.setup)
}

/// As soon as the files are here, the passphrase is asked for.
pub fn follow(w: &mut Window, id: Id<SettingsPage>, tx: &mut Tx) {
    telegram::follow(w, id);
    let Some(setup) = setup(w, id) else { return };
    let field = setup.first_field();
    if std::mem::replace(&mut setup.field, field) != field
        && let Some(field) = field
    {
        tx.focus_when_shown(field, false);
    }
    let waiting = setup.waiting();
    if waiting && !std::mem::replace(&mut setup.waits, true) {
        spawn(look_again(id));
    }
}

async fn look_again(id: Id<SettingsPage>) {
    loop {
        sleep(ms(2500)).await;
        let args = with(move |w, _| {
            let setup = setup(w, id)?;
            setup.waits = setup.waiting();
            setup.waits.then(|| (setup.turn, args(setup)))
        })
        .await;
        let Some((turn, args)) = args else { return };
        // Nothing is said about one that fails: the next comes soon.
        let Ok(found) = api::call::<There>("sync.prepare", args).await else { continue };
        with(move |w, _| {
            if let Some(setup) = setup(w, id).filter(|setup| setup.turn == turn && setup.waiting()) {
                setup.there = Some(found);
            }
        })
        .await;
    }
}

fn args(setup: &Setup) -> Value {
    let mut args = setup.asked.clone();
    let name = setup.kind.map_or("", |kind| place(kind).name);
    args.insert("kind".into(), name.into());
    Value::Object(args)
}

/// Looks what is in a place.
pub async fn prepare(id: Id<SettingsPage>, fields: Value) {
    let asked = with(move |w, _| {
        let setup = setup(w, id)?;
        (setup.busy, setup.problem) = (true, None);
        setup.asked = fields.as_object().cloned().unwrap_or_default();
        Some((setup.turn, args(setup)))
    })
    .await;
    let Some((turn, args)) = asked else { return };
    let found = api::call::<There>("sync.prepare", args).await;
    with(move |w, _| {
        let Some(setup) = setup(w, id).filter(|setup| setup.turn == turn) else { return };
        setup.busy = false;
        match found {
            Ok(mut found) => {
                setup.accounts = found.accounts.take();
                setup.there = setup.accounts.is_none().then_some(found);
            }
            Err(error) => setup.problem = Some(error.message),
        }
    })
    .await;
}

fn pick(w: &mut Window, id: Id<SettingsPage>, kind: RemoteKind) {
    let Some(setup) = setup(w, id) else { return };
    (setup.kind, setup.problem) = (Some(kind), None);
    match kind {
        RemoteKind::Hub | RemoteKind::OneDrive => spawn(prepare(id, json!({}))),
        RemoteKind::Folder => spawn(async move {
            let chosen = choose_folder().await;
            let path = with(move |w, _| {
                let path = match chosen {
                    Ok(path) => path,
                    Err(error) => {
                        w.fail(&error);
                        None
                    }
                };
                if path.is_none() {
                    self::setup(w, id).into_iter().for_each(Setup::back);
                }
                path
            })
            .await;
            if let Some(path) = path {
                prepare(id, json!({ "path": path })).await;
            }
        }),
        RemoteKind::Telegram | RemoteKind::Mail | RemoteKind::Server => {}
    }
}

fn connect(w: &mut Window, id: Id<SettingsPage>) {
    let Some(setup) = setup(w, id).filter(|setup| !setup.busy && !setup.passphrase.text.is_empty()) else { return };
    if setup.making() && setup.passphrase.text != setup.again.text {
        setup.problem = Some("The two passphrases differ.".into());
        return;
    }
    if setup.making() && setup.passphrase.text.chars().count() < 10 {
        setup.problem = Some("The passphrase needs at least 10 characters.".into());
        return;
    }
    (setup.busy, setup.problem) = (true, None);
    let args = json!({ "passphrase": setup.passphrase.text, "new": !setup.joining() });
    spawn(async move {
        let done = api::tell("sync.connect", args).await;
        with(move |w, _| match done {
            Ok(()) => {
                if let Some(page) = w.get_mut(id) {
                    page.sync.adding = false;
                    page.sync.setup = Setup::default();
                }
                w.toast("Connected. The first sync has begun.");
            }
            Err(error) => {
                if let Some(setup) = self::setup(w, id) {
                    (setup.busy, setup.problem) = (false, Some(error.message));
                }
            }
        })
        .await;
    });
}

/// A choice as a line with a sign and an explanation.
fn way(
    w: &Window,
    key: String,
    icon: &str,
    name: &str,
    about: Option<&str>,
    press: impl Fn(&mut Window, &mut Tx) + 'static,
) -> El {
    let t = &w.theme;
    let content = col()
        .grow(1.0)
        .shrink()
        .gap(1.0)
        .child(text(name.to_owned()).font(ui(T3, STRONG)).color(t.ink).a11y_hidden())
        .children(about.map(|about| words(t, about).color(t.ink_2)));
    pressable(name)
        .key(key)
        .w_full()
        .px(8.0)
        .py(14.0)
        .gap(16.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.line)
        .hover_fill(t.panel)
        .on_press(press)
        .child(glyph(icon, 22.0, t.ink_2))
        .child(content)
        .child(glyph("caret-right", 16.0, t.ink_2))
}

fn list(w: &Window, ways: impl IntoIterator<Item = El>) -> El {
    col().role("list").w_full().border_sides([1.0, 0.0, 0.0, 0.0], w.theme.line).children(ways)
}

/// Words in which one part, such as a folder, stands out.
fn about_path(w: &Window, before: &str, path: &str, after: &str) -> El {
    let t = &w.theme;
    let span = Span::new(before.len(), before.len() + path.len()).color(t.ink);
    rich(format!("{before}{path}{after}"), vec![span])
        .font(ui(T3, NORMAL))
        .color(t.ink_2)
        .wrap_anywhere()
        .max_w(measure(60.0))
}

pub fn back_button(w: &Window, id: Id<SettingsPage>) -> El {
    button(&w.theme, Plain, "Back").key("setup-back").on_press(move |w: &mut Window| {
        setup(w, id).into_iter().for_each(Setup::back);
    })
}

/// One of the fields.
fn line(
    w: &Window,
    id: Id<SettingsPage>,
    key: &'static str,
    label: &'static str,
    edit: &TextEdit,
    of: fn(&mut Setup) -> &mut TextEdit,
) -> El {
    field(&w.theme, edit, "")
        .key(key)
        .label(label)
        .spellcheck(false)
        .on_edit_opt(move |w: &mut Window| Some(of(setup(w, id)?)))
}

fn places(w: &Window, id: Id<SettingsPage>, cancel: bool) -> El {
    let desktop = api::core().desktop();
    // One account of each is enough.
    let once = [RemoteKind::OneDrive, RemoteKind::Telegram];
    let there = |kind| library(w).remotes.iter().any(|remote| remote.kind == kind);
    let all = PLACES.iter().filter(|place| {
        place.desktop.is_none_or(|of| of == desktop) && !(once.contains(&place.kind) && there(place.kind))
    });
    let ways = all.map(|place| {
        let kind = place.kind;
        way(w, format!("place-{}", place.name), place.icon, place.label, Some(place.text), move |w, _| {
            pick(w, id, kind)
        })
    });
    let about = "Choose where your notes meet. They are encrypted on this device first, so the place that stores them \
                 can't read them.";
    let cancel = cancel.then(|| {
        let cancel = button(&w.theme, Plain, "Cancel").key("setup-cancel");
        buttons([cancel.on_press(move |w: &mut Window| {
            if let Some(page) = w.get_mut(id) {
                page.sync.adding = false;
            }
        })])
    });
    col().w_full().gap(18.0).child(prose(w, about)).child(list(w, ways)).children(cancel)
}

/// Nothing is there. Either this is the first computer, or the files are still coming.
fn first(w: &Window, id: Id<SettingsPage>, setup_: &Setup, there: &There) -> El {
    let say = move |elsewhere: Option<bool>| {
        move |w: &mut Window, _: &mut Tx| {
            if let Some(setup) = setup(w, id) {
                setup.elsewhere = elsewhere;
            }
        }
    };
    let onedrive = setup_.kind == Some(RemoteKind::OneDrive);
    let waits = there.waits.as_deref().map(|why| problem(w, why).key("waits"));
    let all = col().w_full().gap(18.0);
    if setup_.elsewhere.is_none() {
        let place = if onedrive { "OneDrive" } else { "folder" };
        let question = format!(
            "There is nothing from HuangNotes in this {place} yet. Is this your first computer that syncs with it?"
        );
        let yes = "You choose a passphrase now and enter it on the others later.";
        let no = "HuangNotes waits here until its files have arrived.";
        let ways = [
            way(w, "first-yes".into(), "desktop", "Yes, it is the first", Some(yes), say(Some(false))),
            way(w, "first-no".into(), "arrows-clockwise", "No, another one already does", Some(no), say(Some(true))),
        ];
        return all
            .child(prose(w, &question))
            .children(waits)
            .child(list(w, ways))
            .child(buttons([back_button(w, id)]));
    }
    let waiting = "Waiting for the files of your other computer. That can take a few minutes, and goes on by itself.";
    let meanwhile = if onedrive {
        let before = "Meanwhile, look at Settings, Sync on the other computer. It should say “Synced and uploaded”, with \
                      the same OneDrive as here: ";
        about_path(w, before, &there.name, ".")
    } else {
        prose(w, "Meanwhile, see to it that the other computer has synced and that both use the same folder.")
    };
    let back = button(&w.theme, Plain, "Back").key("setup-back").on_press(say(None));
    all.child(prose(w, waiting).role("status")).children(waits).child(meanwhile).child(buttons([back]))
}

fn passphrase(w: &Window, id: Id<SettingsPage>, setup_: &Setup, there: &There) -> El {
    let t = &w.theme;
    let joining = setup_.joining();
    let secret = |key, label, edit, of| {
        line(w, id, key, label, edit, of).secure().on_submit(move |w: &mut Window, _: &mut Tx| connect(w, id))
    };
    let first = secret("passphrase", "Sync passphrase", &setup_.passphrase, |setup| &mut setup.passphrase);
    let mut all = col().w_full().gap(16.0);
    if let Some(folder) = &there.folder {
        all = all.child(about_path(w, "Your notes will be stored in ", folder, "."));
    }
    all = all.children(there.waits.as_deref().map(|why| problem(w, why).key("waits")));
    if there.known {
        all = all.child(prose(w, "Enter the sync passphrase this library already has.")).child(labelled(
            t,
            "Sync passphrase",
            first,
            None,
            None,
        ));
    } else if joining {
        let since = there.libraries.first().map_or(String::new(), |at| day_of(*at, now()));
        let about = format!(
            "There is a HuangNotes library here, stored since {since}. Enter its passphrase to open it on this device. \
             Notes that are already here are added to it."
        );
        let fresh = link(t, "Store this device's library separately instead").key("setup-fresh");
        let fresh = fresh.on_press(move |w: &mut Window| {
            if let Some(setup) = setup(w, id) {
                (setup.fresh, setup.problem) = (true, None);
            }
        });
        all = all.child(prose(w, &about)).child(labelled(t, "Sync passphrase", first, None, None)).child(fresh);
    } else {
        let about = "Choose a passphrase. You will enter it once on each new device. Without it nobody can read what is \
                     stored, and nobody can recover it for you, so write it down.";
        let again = secret("passphrase-again", "Type it again", &setup_.again, |setup| &mut setup.again);
        let help = "At least 10 characters. A few random words work well.";
        all = all
            .child(prose(w, about))
            .child(labelled(t, "Sync passphrase", first, Some(help), None))
            .child(labelled(t, "Type it again", again, None, None));
    }
    let go = button(t, Solid, if joining { "Open the library" } else { "Connect" }).key("setup-connect");
    let go = busy(go, setup_.busy).on_press(move |w: &mut Window| connect(w, id));
    all.children(setup_.problem.as_deref().map(|why| problem(w, why))).child(buttons([back_button(w, id), go]))
}

fn accounts(w: &Window, id: Id<SettingsPage>, setup_: &Setup, accounts: &[Account]) -> El {
    let ways = accounts.iter().enumerate().map(|(at, account)| {
        let path = account.path.clone();
        let about = (account.name != account.path).then_some(&account.path[..]);
        way(w, format!("account-{at}"), "cloud", &account.name, about, move |_, _| {
            spawn(prepare(id, json!({ "path": path })));
        })
    });
    col()
        .w_full()
        .gap(18.0)
        .child(prose(w, "Which OneDrive should your notes go to?"))
        .child(list(w, ways))
        .children(setup_.problem.as_deref().map(|why| problem(w, why)))
        .child(buttons([back_button(w, id)]))
}

fn sign_in(w: &mut Window, id: Id<SettingsPage>) {
    let Some(setup) = setup(w, id).filter(|setup| !setup.busy) else { return };
    let Ok(port) = setup.port.text.trim().parse::<u16>() else {
        setup.problem = Some("The port is a number up to 65535.".into());
        return;
    };
    if [&setup.user, &setup.password, &setup.host].iter().any(|edit| edit.text.trim().is_empty()) {
        return;
    }
    let security = if setup.tls { "Tls" } else { "StartTls" };
    let fields = json!({
        "host": setup.host.text.trim(), "port": port, "security": security, "user": setup.user.text.trim(),
        "password": setup.password.text, "folder": null, "certificate": null,
    });
    spawn(prepare(id, fields));
}

fn mail(w: &Window, id: Id<SettingsPage>, setup_: &Setup) -> El {
    let t = &w.theme;
    let line = |key, label, edit, of| {
        line(w, id, key, label, edit, of).on_submit(move |w: &mut Window, _: &mut Tx| sign_in(w, id))
    };
    let about = "Other programs reach Proton Mail only through Proton Mail Bridge, on a computer where Bridge is \
                 running. Start it, open your account there, and copy the user name and password it shows for IMAP. \
                 That is not your Proton password.";
    let user = line("mail-user", "User name", &setup_.user, |setup| &mut setup.user);
    let password =
        line("mail-password", "Password from Bridge", &setup_.password, |setup| &mut setup.password).secure();
    let mut all = col()
        .w_full()
        .gap(16.0)
        .child(prose(w, about))
        .child(labelled(t, "User name", user, None, None))
        .child(labelled(t, "Password from Bridge", password, None, None));
    if setup_.other {
        let host = line("mail-host", "IMAP server", &setup_.host, |setup| &mut setup.host);
        let port = line("mail-port", "Port", &setup_.port, |setup| &mut setup.port);
        let kinds = [(false, "STARTTLS".to_owned()), (true, "TLS".to_owned())];
        let security = select(t, "mail-security", "Encryption", kinds, &setup_.tls, move |w, tls, _| {
            if let Some(setup) = setup(w, id) {
                setup.tls = tls;
            }
        });
        let pair = row()
            .w_full()
            .gap(12.0)
            .child(labelled(t, "IMAP server", host, None, None).grow(1.0).shrink())
            .child(labelled(t, "Port", port, None, None).w(110.0));
        all = all.child(pair).child(labelled(t, "Encryption", security, None, None));
    } else {
        let other = link(t, "Another port or mail provider").key("mail-other");
        all = all.child(other.on_press(move |w: &mut Window| {
            if let Some(setup) = setup(w, id) {
                setup.other = true;
            }
        }));
    }
    let go = busy(button(t, Solid, "Sign in").key("mail-go"), setup_.busy);
    let go = go.on_press(move |w: &mut Window| sign_in(w, id));
    let counts = "The messages count towards your Proton storage and also show up under All Mail. Deleting them there \
                  deletes them from sync.";
    let bridge = link(t, "About Proton Mail Bridge").key("mail-bridge").on_press(|w: &mut Window, tx: &mut Tx| {
        open_outside("https://proton.me/mail/bridge", w, tx);
    });
    all.children(setup_.problem.as_deref().map(|why| problem(w, why)))
        .child(buttons([back_button(w, id), go]).key("mail-buttons"))
        .child(col().key("mail-about").w_full().child(prose(w, counts)).child(bridge))
}

fn server(w: &Window, id: Id<SettingsPage>, setup_: &Setup) -> El {
    let t = &w.theme;
    let next = move |w: &mut Window, _: &mut Tx| {
        let Some(setup) = setup(w, id).filter(|setup| !setup.busy && !setup.token.text.trim().is_empty()) else {
            return;
        };
        spawn(prepare(id, json!({ "url": setup.url.text.trim(), "token": setup.token.text.trim() })));
    };
    let url = line(w, id, "server-url", "Address", &setup_.url, |setup| &mut setup.url).on_submit(next);
    let token = line(w, id, "server-token", "Device token", &setup_.token, |setup| &mut setup.token).on_submit(next);
    let help = "Made on the server under Settings, Devices, or with huangnotes-server device add.";
    let go = busy(button(t, Solid, "Next").key("server-go"), setup_.busy).on_press(next);
    col()
        .w_full()
        .gap(16.0)
        .child(labelled(t, "Address", url, None, None))
        .child(labelled(t, "Device token", token, Some(help), None))
        .children(setup_.problem.as_deref().map(|why| problem(w, why)))
        .child(buttons([back_button(w, id), go]))
}

/// Each step is a page of its own. `cancel` is for those who sync already and thought
/// better of adding a place.
pub fn view(w: &Window, id: Id<SettingsPage>, cancel: bool) -> El {
    let Some(setup) = w.get(id).map(|page| &page.sync.setup) else { return col() };
    let Some(kind) = setup.kind else { return places(w, id, cancel).key("setup-places") };
    if let Some(there) = &setup.there {
        let asks = setup.nothing() && setup.elsewhere != Some(false);
        return if asks {
            first(w, id, setup, there).key("setup-first")
        } else {
            passphrase(w, id, setup, there).key("setup-passphrase")
        };
    }
    if let Some(all) = &setup.accounts {
        return accounts(w, id, setup, all).key("setup-accounts");
    }
    match kind {
        RemoteKind::Telegram => telegram::view(w, id, setup),
        RemoteKind::Mail => mail(w, id, setup).key("setup-mail"),
        RemoteKind::Server => server(w, id, setup).key("setup-server"),
        RemoteKind::OneDrive | RemoteKind::Hub | RemoteKind::Folder => match &setup.problem {
            Some(why) => {
                let all = col().key("setup-problem").w_full().gap(18.0);
                all.child(problem(w, why)).child(buttons([back_button(w, id)]))
            }
            None => prose(w, "Looking what is there.").key("setup-looking"),
        },
    }
}
