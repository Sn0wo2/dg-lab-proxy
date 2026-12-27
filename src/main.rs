mod config;
mod session;
mod upstream;

use anyhow::{Context, Result};
use std::{path::Path, time::Duration};
use tokio::{net::TcpListener, time::timeout};
use tokio_tungstenite::{
    accept_hdr_async,
    tungstenite::handshake::server::{ErrorResponse, Request, Response},
};
use url::Url;
use uuid::Uuid;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let path = std::env::args_os()
        .nth(1)
        .unwrap_or_else(|| "proxy.toml".into());
    let config = config::Config::load(Path::new(&path))?;
    let listener = TcpListener::bind(config.listen).await?;
    let mut addr = listener.local_addr()?;
    if addr.ip().is_unspecified() {
        addr.set_ip(
            local_ipaddress::get()
                .context("specify LAN address")?
                .parse()?,
        );
    }
    let tid = Uuid::new_v4().simple().to_string();
    let route = format!("/v4?tid={tid}");
    let ws = format!("ws://{addr}{route}");
    let mut qr = Url::parse("https://dungeon-lab.cn/s/?v=1&action=socket")?;
    qr.query_pairs_mut().append_pair("url", &ws);
    qr2term::print_qr(qr.as_str())?;
    println!("{ws}");
    loop {
        let (stream, _) =
            tokio::select! {r=listener.accept()=>r?,_=tokio::signal::ctrl_c()=>return Ok(())};
        stream.set_nodelay(true)?;
        let handshake = accept_hdr_async(stream, |req: &Request, res: Response| {
            if req
                .uri()
                .path_and_query()
                .is_some_and(|p| p.as_str() == route)
            {
                Ok(res)
            } else {
                let mut error = ErrorResponse::new(None);
                *error.status_mut() = tokio_tungstenite::tungstenite::http::StatusCode::FORBIDDEN;
                Err(error)
            }
        });
        let Ok(Ok(phone)) = timeout(Duration::from_secs(4), handshake).await else {
            continue;
        };
        if session::run(phone, &config, &tid).await {
            return Ok(());
        }
        eprintln!("Phone session ended");
    }
}
