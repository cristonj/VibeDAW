//! Vibe Connect for the browser. Keep the iOS wire format and use iroh's
//! browser relay transport. The JavaScript adapter owns storage and UI state.
use futures_util::{
    FutureExt,
    future::{Either, select},
    lock::Mutex,
};
use gloo_timers::future::TimeoutFuture;
use iroh::{
    Endpoint, EndpointId, SecretKey,
    endpoint::{Connection, presets},
};
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

#[path = "../../../shared/connect.rs"]
mod wire;

fn error(e: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&e.to_string())
}

#[wasm_bindgen]
pub struct Client {
    ep: Endpoint,
    host: EndpointId,
    connection: Mutex<Option<Connection>>,
    multiplex: std::cell::Cell<bool>,
    received: std::sync::atomic::AtomicUsize,
}

async fn open(host: EndpointId, key: &[u8]) -> Result<Client, JsValue> {
    let secret = SecretKey::from_bytes(key.try_into().map_err(|_| error("Invalid device key."))?);
    let ep = Endpoint::builder(presets::N0)
        .secret_key(secret)
        .bind()
        .await
        .map_err(error)?;
    Ok(Client {
        ep,
        host,
        connection: Mutex::new(None),
        multiplex: Default::default(),
        received: Default::default(),
    })
}

#[wasm_bindgen]
pub async fn connect(host: String, key: Vec<u8>) -> Result<Client, JsValue> {
    open(host.parse().map_err(error)?, &key).await
}

#[wasm_bindgen]
pub async fn pair(code: String, key: Vec<u8>) -> Result<Client, JsValue> {
    let (host, ticket) = wire::parse(&code).map_err(error)?;
    let client = open(host, &key).await?;
    let result = client
        .request(json!({"type":"pair","ticket":ticket}).to_string(), false)
        .await;
    let reply: Value = match result {
        Ok(s) => serde_json::from_str(&s).map_err(error)?,
        Err(e) => {
            client.close().await;
            return Err(e);
        }
    };
    if reply["type"] != "result" {
        client.close().await;
        return Err(error(
            reply["message"].as_str().unwrap_or("Pairing failed."),
        ));
    }
    Ok(client)
}

#[wasm_bindgen]
impl Client {
    pub fn host(&self) -> String {
        self.host.to_string()
    }

    pub async fn close(&self) {
        self.ep.close().await;
    }

    pub async fn resume(&self) {
        self.connection.lock().await.take();
        self.ep.network_change().await;
    }

    pub fn received(&self) -> usize {
        self.received.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub async fn request(&self, body: String, report: bool) -> Result<String, JsValue> {
        if body.len() > wire::LIMIT {
            return Err(error("Request too large."));
        }
        let conn = {
            let current = self.connection.lock().await;
            if let Some(conn) = current.as_ref().filter(|c| c.close_reason().is_none()) {
                conn.clone()
            } else {
                let deadline = TimeoutFuture::new(wire::CONNECT_TIMEOUT.as_millis() as u32);
                match select(
                    self.ep.connect(self.host, wire::ALPN).boxed_local(),
                    deadline,
                )
                .await
                {
                    Either::Left((Ok(conn), _)) => conn,
                    _ => return Err(error(wire::OFFLINE)),
                }
            }
        };
        // Never retry an uncertain write. The host may already have applied it.
        if report {
            self.received.store(0, std::sync::atomic::Ordering::Relaxed);
        }
        let send =
            wire::exchange(&conn, body.as_bytes(), report.then_some(&self.received)).boxed_local();
        let reply = match select(send, TimeoutFuture::new(120_000)).await {
            Either::Left((Ok(result), _)) => result,
            _ => {
                let mut current = self.connection.lock().await;
                if current
                    .as_ref()
                    .is_some_and(|c| c.stable_id() == conn.stable_id())
                {
                    current.take();
                }
                return Err(error(wire::OFFLINE));
            }
        };
        if reply.get("items").is_some() || reply.get("multiplex").is_some() {
            self.multiplex.set(reply["multiplex"] == true);
        }
        if self.multiplex.get() {
            *self.connection.lock().await = Some(conn.clone());
        }
        Ok(reply.to_string())
    }
}
