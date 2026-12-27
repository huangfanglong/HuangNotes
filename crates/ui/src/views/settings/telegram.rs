//! Signing in to Telegram, with a code to scan or with a phone number.

use huangnotes_base::tasks::{ms, sleep, spawn};
use huangnotes_base::time::now;
use huangnotes_base::ui::{Plain, R2, Solid, button, icon_text_button, labelled};
use huangnotes_base::{Id, Window, api, with};
use rune::{Color, El, Shape, TextEdit, Tx, canvas_with, col, el};
use serde::Deserialize;
use serde_json::{Value, json};

use super::setup::{Setup, back_button, prepare, setup};
use super::{SettingsPage, buttons, problem, prose};
use crate::files::open_outside;
use crate::qr::Code;
use crate::views::parts::{busy, field, link};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Step {
    /// The values that say which program is asking.
    #[default]
    App,
    Scan,
    Phone,
    Code,
    Password,
}

#[derive(Default)]
pub struct Telegram {
    step: Step,
    api_id: TextEdit,
    api_hash: TextEdit,
    phone: TextEdit,
    code: TextEdit,
    password: TextEdit,
    hint: Option<String>,
    qr: Option<Code>,
    busy: bool,
    wrong: Option<String>,
    /// Somebody asks Telegram whether the code was scanned.
    scans: bool,
}

impl Telegram {
    /// Where the caret belongs at this step.
    pub fn first_field(&self) -> Option<&'static str> {
        match self.step {
            Step::App => Some("telegram-id"),
            Step::Scan => None,
            Step::Phone => Some("telegram-phone"),
            Step::Code => Some("telegram-code"),
            Step::Password => Some("telegram-password"),
        }
    }
}

/// Who has signed in, or that a password is needed as well.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Signed {
    name: Option<String>,
    password: bool,
    hint: Option<String>,
}

#[derive(Deserialize)]
struct Login {
    url: String,
    /// In seconds since 1970.
    expires: i64,
}

fn telegram(w: &mut Window, id: Id<SettingsPage>) -> Option<&mut Telegram> {
    Some(&mut setup(w, id)?.telegram)
}

async fn take(id: Id<SettingsPage>, answer: Signed) {
    if answer.password {
        with(move |w, _| {
            if let Some(telegram) = telegram(w, id) {
                (telegram.step, telegram.hint) = (Step::Password, answer.hint);
            }
        })
        .await;
    } else if answer.name.is_some() {
        prepare(id, json!({})).await;
    }
}

/// The code on screen is good for half a minute, then a new one is needed.
pub fn follow(w: &mut Window, id: Id<SettingsPage>) {
    let Some(telegram) = telegram(w, id) else { return };
    if telegram.step == Step::Scan && telegram.wrong.is_none() && !std::mem::replace(&mut telegram.scans, true) {
        spawn(async move {
            let found = scan(id).await;
            let answer = with(move |w, _| {
                let telegram = self::telegram(w, id)?;
                telegram.scans = false;
                match found {
                    Ok(answer) => answer,
                    Err(error) => {
                        telegram.wrong = Some(error.message);
                        None
                    }
                }
            })
            .await;
            if let Some(answer) = answer {
                take(id, answer).await;
            }
        });
    }
}

/// Shows a code after another until one was scanned, or until nobody looks at it.
async fn scan(id: Id<SettingsPage>) -> api::Result<Option<Signed>> {
    let scanning = move || with(move |w, _| telegram(w, id).is_some_and(|telegram| telegram.step == Step::Scan));
    let mut expires = 0;
    while scanning().await {
        if now() / 1000 > expires - 3 {
            let login: Login = api::call("telegram.qr", json!({})).await?;
            expires = login.expires;
            with(move |w, _| {
                if let Some(telegram) = telegram(w, id) {
                    telegram.qr = Code::new(login.url.as_bytes());
                }
            })
            .await;
        }
        let answer: Option<Signed> = api::call("telegram.poll", json!({})).await?;
        if answer.is_some() {
            return Ok(answer);
        }
        sleep(ms(1500)).await;
    }
    Ok(None)
}

fn submit(w: &mut Window, id: Id<SettingsPage>) {
    let Some(telegram) = telegram(w, id).filter(|telegram| !telegram.busy) else { return };
    let (command, args): (_, Value) = match telegram.step {
        Step::App => {
            let Ok(number) = telegram.api_id.text.trim().parse::<i64>() else {
                telegram.wrong = Some("The api_id is a number.".into());
                return;
            };
            ("telegram.start", json!({ "apiId": number, "apiHash": telegram.api_hash.text }))
        }
        Step::Phone => ("telegram.phone", json!({ "phone": telegram.phone.text })),
        Step::Code => ("telegram.code", json!({ "code": telegram.code.text })),
        Step::Password => ("telegram.password", json!({ "password": telegram.password.text })),
        Step::Scan => return,
    };
    let step = telegram.step;
    (telegram.busy, telegram.wrong) = (true, None);
    spawn(async move {
        let answer = api::call::<Option<Signed>>(command, args).await;
        let answer = with(move |w, _| {
            let telegram = self::telegram(w, id)?;
            telegram.busy = false;
            match answer {
                Ok(answer) => {
                    match step {
                        Step::App => telegram.step = Step::Scan,
                        Step::Phone => telegram.step = Step::Code,
                        _ => return answer,
                    }
                    None
                }
                Err(error) => {
                    telegram.wrong = Some(error.message);
                    None
                }
            }
        })
        .await;
        if let Some(answer) = answer {
            take(id, answer).await;
        }
    });
}

/// Drawn on this device from the address Telegram gave. Cameras expect dark on light in
/// either theme.
fn code(w: &Window, code: Option<&Code>) -> El {
    const QUIET: usize = 2;
    let squares: Vec<(usize, usize)> = code.iter().flat_map(|code| code.dark()).collect();
    let side = code.map_or(1, |code| code.size() + 2 * QUIET) as f32;
    let drawing = canvas_with(move |[width, _], _| {
        let one = width / side;
        squares.iter().fold(Shape::new(), |shape, (x, y)| {
            let at = |n: &usize| (n + QUIET) as f32 * one;
            // A little larger than they are, so that no light shows between them.
            shape.rect([at(x), at(y), one + 0.3, one + 0.3], Color::BLACK)
        })
    });
    el().key("telegram-code-to-scan")
        .role("img")
        .label("Code to scan with Telegram")
        .size(232.0, 232.0)
        .radius(R2)
        .clip_rounded(R2)
        .fill(Color::WHITE)
        .border(1.0, w.theme.line)
        .child(drawing.w_full().h_full())
}

pub fn view(w: &Window, id: Id<SettingsPage>, setup_: &Setup) -> El {
    let t = &w.theme;
    let telegram_ = &setup_.telegram;
    let line = |key: &'static str, label: &'static str, edit: &TextEdit, of: fn(&mut Telegram) -> &mut TextEdit| {
        field(t, edit, "")
            .key(key)
            .label(label)
            .spellcheck(false)
            .on_edit_opt(move |w: &mut Window| Some(of(telegram(w, id)?)))
            .on_submit(move |w: &mut Window, _: &mut Tx| submit(w, id))
    };
    let other = |key: &'static str, words: &str, step: Step| {
        link(t, words).key(key).on_press(move |w: &mut Window| {
            if let Some(telegram) = telegram(w, id) {
                (telegram.step, telegram.wrong) = (step, None);
            }
        })
    };
    let all =
        col().key(telegram_.first_field().unwrap_or("telegram-scan-step").to_owned() + "-step").w_full().gap(16.0);
    let all = match telegram_.step {
        Step::App => {
            let about = "HuangNotes signs in to your own account and keeps your library in a private channel that only \
                         you can see. Telegram wants to know which program is asking. Open my.telegram.org, sign in, \
                         choose API development tools, create an app with any name, and copy two values here.";
            let watch = "Telegram watches accounts that sign in through programs other than its own and can limit or \
                         close one. Your notes stay on every device either way, but don't let Telegram hold your only \
                         backup.";
            let open =
                icon_text_button(t, Plain, Some("arrow-square-out"), "Open my.telegram.org").key("telegram-open");
            let open = open.on_press(|w: &mut Window, tx: &mut Tx| open_outside("https://my.telegram.org", w, tx));
            let api_id = line("telegram-id", "App api_id", &telegram_.api_id, |telegram| &mut telegram.api_id);
            let hash = line("telegram-hash", "App api_hash", &telegram_.api_hash, |telegram| &mut telegram.api_hash);
            all.child(prose(w, about))
                .child(buttons([open]))
                .child(labelled(t, "App api_id", api_id, None, None))
                .child(labelled(t, "App api_hash", hash, None, None))
                .child(prose(w, watch))
        }
        Step::Scan => {
            let about = "On your phone open Telegram, then Settings, Devices, Link Desktop Device, and point the camera \
                         here.";
            all.child(prose(w, about)).child(code(w, telegram_.qr.as_ref())).child(other(
                "telegram-by-phone",
                "Sign in with a phone number instead",
                Step::Phone,
            ))
        }
        Step::Phone => {
            let phone = line("telegram-phone", "Phone number", &telegram_.phone, |telegram| &mut telegram.phone);
            let help = "With the country code, for example +84 …";
            all.child(labelled(t, "Phone number", phone, Some(help), None)).child(other(
                "telegram-by-code",
                "Scan a code instead",
                Step::Scan,
            ))
        }
        Step::Code => {
            let code = line("telegram-code", "Code", &telegram_.code, |telegram| &mut telegram.code);
            let help = "Telegram has sent it to your other devices, or by SMS.";
            all.child(labelled(t, "Code", code, Some(help), None))
        }
        Step::Password => {
            let label = "Your two-step verification password";
            let password = line("telegram-password", label, &telegram_.password, |telegram| &mut telegram.password);
            let hint = telegram_.hint.as_ref().map(|hint| format!("Your hint: {hint}"));
            all.child(labelled(t, label, password.secure(), hint.as_deref(), None))
        }
    };
    let wrong = telegram_.wrong.as_ref().or(setup_.problem.as_ref()).map(|why| problem(w, why));
    let go = if setup_.busy {
        Some(busy(button(t, Plain, "Looking for your library").key("telegram-looking"), true))
    } else if telegram_.step != Step::Scan {
        let label = if telegram_.step == Step::Phone { "Send me a code" } else { "Next" };
        let go = busy(button(t, Solid, label).key("telegram-next"), telegram_.busy);
        Some(go.on_press(move |w: &mut Window| submit(w, id)))
    } else {
        telegram_.wrong.is_some().then(|| {
            button(t, Solid, "Start again").key("telegram-again").on_press(move |w: &mut Window| {
                if let Some(telegram) = telegram(w, id) {
                    (telegram.wrong, telegram.step) = (None, Step::App);
                }
            })
        })
    };
    all.children(wrong).child(buttons([Some(back_button(w, id)), go].into_iter().flatten()))
}
