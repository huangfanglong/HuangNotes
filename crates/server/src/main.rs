use std::io::{BufRead, IsTerminal, Write};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, bail};
use huangnotes_app::{App, Host, Setup};
use huangnotes_core::Options;
use huangnotes_server::{Accounts, router};

const HELP: &str = "\
HuangNotes server

  huangnotes-server [serve]          run the server
  huangnotes-server password         set the password for browsers
  huangnotes-server device add NAME  make a token for a desktop app or web clipper
  huangnotes-server device list
  huangnotes-server device remove NAME

Options and the environment variables that stand for them:

  --data DIR       HUANGNOTES_DATA      where everything is kept (./data)
  --listen ADDR    HUANGNOTES_LISTEN    address and port (127.0.0.1:8470)
                   HUANGNOTES_PASSWORD  sets the password if there is none yet

Put a reverse proxy with HTTPS in front of it before opening it to a network.
";

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,grammers=warn".into()),
        )
        .init();
    let mut words = Vec::new();
    let env = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let mut data = env("HUANGNOTES_DATA").unwrap_or_else(|| "data".into());
    let mut listen = env("HUANGNOTES_LISTEN").unwrap_or_else(|| "127.0.0.1:8470".into());
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--data" => data = args.next().context("--data needs a folder")?,
            "--listen" => listen = args.next().context("--listen needs an address")?,
            "-h" | "--help" => {
                print!("{HELP}");
                return Ok(());
            }
            _ if arg.starts_with('-') => bail!("unknown option {arg}\n\n{HELP}"),
            _ => words.push(arg),
        }
    }
    let data = PathBuf::from(data);
    let accounts = Accounts::open(&data)?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words.as_slice() {
        [] | ["serve"] => {
            if let Some(password) = env("HUANGNOTES_PASSWORD").filter(|_| !accounts.has_password()) {
                accounts.set_password(&password)?;
            }
            if !accounts.has_password() {
                bail!("Set a password first: huangnotes-server password --data {}", data.display());
            }
            let listen: SocketAddr =
                listen.parse().with_context(|| format!("{listen} is not an address with a port"))?;
            serve(data, listen, Arc::new(accounts))
        }
        ["password"] => {
            accounts.set_password(&ask("New password: ")?)?;
            println!("The password is set. Browsers have to sign in again.");
            Ok(())
        }
        ["device", "add", name] => {
            println!("{}", accounts.add_device(name)?);
            eprintln!("This token is shown once. Enter it on {name}.");
            Ok(())
        }
        ["device", "list"] => {
            accounts.devices().iter().for_each(|d| println!("{}", d.name));
            Ok(())
        }
        ["device", "remove", name] => {
            if !accounts.remove_device(name)? {
                bail!("there is no device called {name}");
            }
            Ok(())
        }
        _ => bail!("unknown command\n\n{HELP}"),
    }
}

fn ask(prompt: &str) -> anyhow::Result<String> {
    if std::io::stdin().is_terminal() {
        eprint!("{prompt}");
        std::io::stderr().flush()?;
    }
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line)?;
    Ok(line.trim_end_matches(['\r', '\n']).to_owned())
}

#[tokio::main]
async fn serve(data: PathBuf, listen: SocketAddr, accounts: Arc<Accounts>) -> anyhow::Result<()> {
    let hub = data.join("hub");
    let app = App::open(Setup {
        library: Options { dir: data.join("library"), device_file: data.join("device.json") },
        secrets: data.join("secrets"),
        host: Host::Server,
        hub: Some(hub.clone()),
    })?;
    let listener = tokio::net::TcpListener::bind(listen).await.with_context(|| format!("can't listen on {listen}"))?;
    tracing::info!("HuangNotes is at http://{}", listener.local_addr()?);
    // A graceful shutdown would wait for every open browser window, because
    // each holds a stream of events.
    tokio::select! {
        ended = axum::serve(listener, router(app.clone(), accounts, &hub)) => ended?,
        () = asked_to_stop() => {}
    }
    app.close(Duration::from_secs(20)).await;
    Ok(())
}

async fn asked_to_stop() {
    let interrupt = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut terminate) = signal(SignalKind::terminate()) {
            tokio::select! {
                () = interrupt => {}
                _ = terminate.recv() => {}
            }
            return;
        }
    }
    interrupt.await;
}
