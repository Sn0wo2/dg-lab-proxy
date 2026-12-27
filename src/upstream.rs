use anyhow::{Context, Result, ensure};
use futures_util::{SinkExt, StreamExt};
use pulselink_protocol::socket::v4::RelayFrame;
use serde_json::Value;
use std::time::Duration;
use tokio::{
    sync::mpsc,
    time::{Instant, interval, sleep, timeout},
};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use url::Url;

pub(super) type Sender = mpsc::Sender<Message>;
pub(super) enum Event {
    Attached(Sender),
    Data(Value),
    Detached,
}

pub(super) async fn run(i: usize, url: Url, events: mpsc::Sender<(usize, Event)>) {
    loop {
        let _: Result<()> = async {
            let (mut ws, _) =
                timeout(Duration::from_secs(10), connect_async(url.as_str())).await??;
            let (tx, mut rx) = mpsc::channel(64);
            let mut attached = false;

            let mut beat = interval(Duration::from_secs(20));
            beat.tick().await;
            let mut last = Instant::now();
            loop {
                let out = tokio::select! {
                    frame = ws.next() => {
                        let frame = frame.context("closed")??;
                        last = Instant::now();
                        match frame {
                            Message::Text(s) => match serde_json::from_str::<RelayFrame>(&s)? {
                                RelayFrame::ControllerAttached { .. } if !attached => {
                                    events.send((i, Event::Attached(tx.clone()))).await?;
                                    attached = true;
                                    continue;
                                }
                                RelayFrame::Message { data, .. } if attached => {
                                    events.send((i, Event::Data(data))).await?;
                                    continue;
                                }
                                RelayFrame::ControllerDisconnected { .. }
                                | RelayFrame::IdleTimeout
                                | RelayFrame::Error { .. } => break,
                                _ => continue,
                            },
                            Message::Close(_) => break,
                            Message::Ping(_) => {
                                timeout(Duration::from_secs(2), ws.flush()).await??;
                                continue;
                            }
                            _ => continue,
                        }
                    }
                    _ = beat.tick() => {
                        ensure!(last.elapsed() < Duration::from_secs(65), "silent upstream");
                        Message::text(serde_json::to_string(&RelayFrame::Ping)?)
                    }
                    Some(msg) = rx.recv() => msg,
                };
                timeout(Duration::from_secs(2), ws.send(out)).await??;
            }
            Ok(())
        }
        .await;
        if events.send((i, Event::Detached)).await.is_err() {
            break;
        }
        sleep(Duration::from_secs(3)).await;
    }
}
