use crate::{
    config::Config,
    upstream::{self, Event, Sender},
};
use anyhow::{Result, ensure};
use futures_util::{SinkExt, StreamExt};
use pulselink_core::Channel;
use pulselink_protocol::socket::v4::{
    ActionType, AppMessage, ClearOperate, DeviceOperate, RelayFrame, RpcRequest, RpcResponse,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    net::TcpStream,
    sync::mpsc,
    task::JoinSet,
    time::{Instant, interval, timeout},
};
use tokio_tungstenite::{WebSocketStream, tungstenite::Message};
use uuid::Uuid;

#[derive(Serialize)]
#[serde(tag = "type", rename = "message")]
struct Envelope<T> {
    data: T,
}

pub(super) async fn run(mut phone: WebSocketStream<TcpStream>, config: &Config, tid: &str) -> bool {
    let servers = &config.upstream;
    let mut jobs = JoinSet::new();
    let session = async {
        let (events, mut inbox) = mpsc::channel(128);
        let mut peers = vec![None::<Sender>; servers.len()];
        let mut owners = HashMap::<(String, Channel), usize>::new();
        let mut pending = HashMap::<String, (usize, String, Instant)>::new();
        let mut beat = interval(Duration::from_secs(15));
        let mut last = Instant::now();
        let envelope = |data: Value| serde_json::to_string(&Envelope { data }).map(Message::text);
        let rejection = |req_id: String, code: &str| {
            serde_json::to_string(&Envelope {
                data: AppMessage::Resp(RpcResponse {
                    req_id,
                    result: None,
                    error: Some(code.into()),
                }),
            })
            .map(Message::text)
        };
        let forward = |tx: &Sender, msg| -> Result<()> {
            if let Err(mpsc::error::TrySendError::Full(_)) = tx.try_send(msg) {
                anyhow::bail!("upstream stalled");
            }
            Ok(())
        };
        let mut seq = 0u64;
        for frame in [
            RelayFrame::Hello {
                client_id: Uuid::new_v4().simple().to_string(),
            },
            RelayFrame::ControllerAttached {
                client_id: tid.into(),
            },
        ] {
            phone
                .send(Message::text(serde_json::to_string(&frame)?))
                .await?;
        }
        for (i, server) in servers.iter().enumerate() {
            jobs.spawn(upstream::run(i, server.url.clone(), events.clone()));
        }
        loop {
            let msg = tokio::select! {
                _ = beat.tick() => {
                    ensure!(last.elapsed() < Duration::from_secs(65), "phone timeout");
                    let now = Instant::now();
                    for (_, (i, id, _)) in pending.extract_if(|_, (_, _, until)| *until <= now) {
                        if let Some(tx) = &peers[i] {
                            forward(tx, rejection(id, "timeout")?)?;
                        }
                    }
                    Message::text(serde_json::to_string(&RelayFrame::Heartbeat)?)
                }
                frame = phone.next() => {
                    let Some(frame) = frame else { break };
                    last = Instant::now();
                    match frame? {
                        Message::Text(text) => match serde_json::from_str::<RelayFrame>(&text)? {
                            RelayFrame::Ping => {
                                let ts = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
                                Message::text(serde_json::to_string(&RelayFrame::Pong { ts: Some(ts.try_into()?) })?)
                            }
                            RelayFrame::Message { mut data, .. } => {
                                match data["t"].as_str() {
                                    Some("ev") => {
                                        let msg = envelope(data)?;
                                        for tx in peers.iter().flatten() {
                                            forward(tx, msg.clone())?;
                                        }
                                    }
                                    Some("resp") => {
                                        if let Some((i, id, _)) =
                                            data["reqId"].as_str().and_then(|k| pending.remove(k))
                                        {
                                            data["reqId"] = Value::String(id);
                                            if let Some(tx) = &peers[i] {
                                                forward(tx, envelope(data)?)?;
                                            }
                                        }
                                    }
                                    _ => {}
                                }
                                continue;
                            }
                            _ => continue,
                        },
                        Message::Close(_) => break,
                        Message::Ping(_) => {
                            phone.flush().await?;
                            continue;
                        }
                        _ => continue,
                    }
                }
                Some((i, event)) = inbox.recv() => {
                    let server = &servers[i];
                    let mut data = match event {
                        Event::Attached(tx) => {
                            peers[i] = Some(tx);
                            eprintln!("{} connected", server.name);
                            continue;
                        }
                        Event::Detached => {
                            if peers[i].take().is_some() {
                                eprintln!("{} disconnected", server.name);
                            } else {
                                eprintln!("{} unavailable, retrying", server.name);
                            }
                            pending.retain(|_, (source, ..)| *source != i);
                            for ((slot, c), _) in owners.extract_if(|_, owner| *owner == i) {
                                seq += 1;
                                let clear = AppMessage::Req(RpcRequest {
                                    req_id: format!("stop-{seq}"),
                                    m: "device.op.clear".into(),
                                    data: Some(json!(ClearOperate {
                                        slot_id: Some(slot), channel: Some(c.as_u8()),
                                    })),
                                });
                                let msg = serde_json::to_string(&Envelope { data: clear })?;
                                timeout(Duration::from_secs(1), phone.send(Message::text(msg))).await??;
                            }
                            continue;
                        }
                        Event::Data(data) => data,
                    };
                    let Some(tx) = &peers[i] else { continue };
                    if tx.is_closed() || data["t"] != "req" {
                        continue;
                    }
                    let Value::String(req_id) = data["reqId"].take() else {
                        continue;
                    };
                    let Some(method) = data["m"].as_str() else { continue };
                    let allow = || -> Result<Option<(String, Channel)>> {
                        ensure!(pending.len() < 1024, "busy");
                        match method {
                            "devices.get" => Ok(None),
                            "device.op" => {
                                let op = DeviceOperate::deserialize(&data["data"])?;
                                op.validate()?;
                                ensure!(
                                    op.action == ActionType::AppendPulseData,
                                    "intensity disabled"
                                );
                                let channel = Channel::from_u8(op.channel)?;
                                let key = (op.slot_id, channel);
                                ensure!(
                                    config.reserved[channel].is_none_or(|j| j == i)
                                        && server.channel.is_none_or(|ch| ch == channel),
                                    "reserved channel"
                                );
                                ensure!(owners.get(&key).is_none_or(|owner| *owner == i), "busy");
                                Ok(Some(key))
                            }
                            "device.op.clear" => {
                                let clear = ClearOperate::deserialize(&data["data"])?;
                                clear.validate()?;
                                ensure!(
                                    owners.iter().all(|((s, c), owner)| *owner == i
                                        || clear.slot_id.as_ref().is_some_and(|slot| slot != s)
                                        || clear.channel.is_some_and(|ch| ch != c.as_u8())),
                                    "busy"
                                );
                                Ok(None)
                            }
                            _ => anyhow::bail!("unsupported"),
                        }
                    };
                    match allow() {
                        Ok(Some(key)) => {
                            owners.insert(key, i);
                        }
                        Ok(None) => {}
                        Err(_) => {
                            forward(
                                tx,
                                rejection(req_id, "operation_denied")?,
                            )?;
                            continue;
                        }
                    }
                    seq += 1;
                    let key = seq.to_string();
                    pending.insert(
                        key.clone(),
                        (
                            i,
                            req_id,
                            Instant::now() + Duration::from_secs(60),
                        ),
                    );
                    data["reqId"] = Value::String(key);
                    envelope(data)?
                }
            };
            timeout(Duration::from_secs(1), phone.send(msg)).await??;
        }
        Ok::<_, anyhow::Error>(())
    };
    let shutdown = tokio::select! {
        result = session => {
            if let Err(e) = result {eprintln!("Session failed: {e}");}
            false
        }
        _ = tokio::signal::ctrl_c() => true
    };
    jobs.shutdown().await;
    let _ = timeout(Duration::from_secs(1), async {
        let clear = AppMessage::Req(RpcRequest {
            req_id: "stop".into(),
            m: "device.op.clear".into(),
            data: Some(json!({})),
        });
        let msg = serde_json::to_string(&Envelope { data: clear })?;
        phone.send(Message::text(msg)).await?;
        phone.close(None).await?;
        Ok::<_, anyhow::Error>(())
    })
    .await;

    shutdown
}
