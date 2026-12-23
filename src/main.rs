//! `menu` runs the server, `menu healthcheck` asks a running one.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::process::ExitCode;
use std::time::Duration;

use menu::config::Config;
use menu::server::{self, Limits};
use menu::{http, store::Store};
use tokio::signal::unix::{SignalKind, signal};

fn main() -> ExitCode {
    tracing_subscriber::fmt().with_ansi(false).init();
    let result = match std::env::args().nth(1).as_deref() {
        None => serve(),
        Some("healthcheck") => healthcheck(),
        Some(other) => Err(format!("unknown command {other}").into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error}");
            ExitCode::FAILURE
        }
    }
}

type Outcome = Result<(), Box<dyn std::error::Error>>;

fn serve() -> Outcome {
    let config = Config::from_env()?;
    if config.public_host.is_none() {
        tracing::warn!(
            "MENU_PUBLIC_HOST is not set: any host name is accepted and the login \
             cookie also travels over plain HTTP"
        );
    }
    let store = Store::open(&config.database)?;
    // One thread is plenty for a household and keeps the memory use small.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let listener = tokio::net::TcpListener::bind(config.listen).await?;
        tracing::info!("listening on {}", listener.local_addr()?);
        let mut terminate = signal(SignalKind::terminate())?;
        let stop = async move {
            tokio::select! {
                _ = terminate.recv() => {}
                _ = tokio::signal::ctrl_c() => {}
            }
        };
        server::serve(
            listener,
            http::router(config, store),
            Limits::default(),
            stop,
        )
        .await;
        Ok(())
    })
}

fn healthcheck() -> Outcome {
    let port = std::env::var("MENU_LISTEN")
        .ok()
        .and_then(|listen| listen.parse::<SocketAddr>().ok())
        .map_or(8080, |listen| listen.port());
    let limit = Duration::from_secs(3);
    let mut stream = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), limit)?;
    stream.set_read_timeout(Some(limit))?;
    stream.write_all(b"GET /healthz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer)?;
    if answer.starts_with("HTTP/1.1 200") {
        Ok(())
    } else {
        Err("not healthy".into())
    }
}
