use axum::{response::Response};
use axum::extract::{FromRequestParts, Request};
use futures_util::{SinkExt, StreamExt};
use http::header;
use ops_common::error::AppError;
use axum::extract::ws::{Message as AxumMsg, WebSocket, WebSocketUpgrade};
use ops_common::headers::{HEADER_ACTOR_ID, HEADER_IS_IMPERSONATED, HEADER_SESSION_ID, HEADER_USER_ID};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message as TungMsg;

use crate::proxy::http_proxy::split_service_prefix;
use crate::{proxy::http_proxy::proxy_stripped, state::AppState};

pub async fn proxy_ws_or_sockjs(state: AppState, service_id: String, req: Request) -> Result<Response, AppError> {
    let is_upgrade = req
        .headers()
        .get(header::UPGRADE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("websocket"));

    if !is_upgrade {
        return proxy_stripped(state, req, false).await;
    }

    let (mut parts, _body) = req.into_parts();
    let ws = WebSocketUpgrade::from_request_parts(&mut parts, &state)
        .await
        .map_err(|err| AppError::BadGateway(format!("WebSocket upgrade failed: {err}")))?;

    let (_, stripped_path) = split_service_prefix(parts.uri.path())?;
    let target_base = state.config.routing.resolve_target_uri(&service_id, true);
    let upstream_url = match parts.uri.query() {
        Some(q) => format!("{target_base}{stripped_path}?{q}"),
        None => format!("{target_base}{stripped_path}"),
    };

    let mut upstream_req = upstream_url
        .into_client_request()
        .map_err(|err| AppError::BadGateway(format!("Invalid WS target URL: {err}")))?;

    for header_name in [
        header::AUTHORIZATION.as_str(),
        HEADER_USER_ID,
        HEADER_ACTOR_ID,
        HEADER_IS_IMPERSONATED,
        HEADER_SESSION_ID,
    ] {
        if let Some(val) = parts.headers.get(header_name) {
            if let Ok(name) = tokio_tungstenite::tungstenite::http::HeaderName::from_bytes(header_name.as_bytes()) {
                if let Ok(v) = tokio_tungstenite::tungstenite::http::HeaderValue::from_bytes(val.as_bytes()) {
                    upstream_req.headers_mut().insert(name, v);
                }
            }
        }
    }

    Ok(ws.on_upgrade(move | client_socket | async move {
        if let Err(err) = bridge_ws(client_socket, upstream_req).await {
            tracing::warn!(error = %err, service = %service_id, "WebSocket proxy closed with error");
        }
    }))
}

async fn bridge_ws(client_socket: WebSocket, upstream_req: tokio_tungstenite::tungstenite::http::Request<()>) -> anyhow::Result<()> {
    let (upstream_socket, _) = connect_async(upstream_req).await?;
    let (mut client_tx, mut client_rx) = client_socket.split();
    let (mut upstream_tx, mut upstream_rx) = upstream_socket.split();

    let client_to_upstream = async {
        while let Some(Ok(msg)) = client_rx.next().await {
            if let Some(t_msg) = axum_to_tungstenite(msg) {
                if upstream_tx.send(t_msg).await.is_err() {
                    break;
                }
            }
        }
    };

    let upstream_to_client = async {
        while let Some(Ok(msg)) = upstream_rx.next().await {
            if let Some(a_msg) = tungstenite_to_axum(msg) {
                if client_tx.send(a_msg).await.is_err() {
                    break;
                }
            }
        }
    };

    tokio::select! {
        _ = client_to_upstream => {}
        _ = upstream_to_client => {}
    }

    Ok(())
}

fn axum_to_tungstenite(msg: AxumMsg) -> Option<TungMsg> {
    match msg {
        AxumMsg::Text(t) => Some(TungMsg::Text(t.to_string().into())),
        AxumMsg::Binary(b) => Some(TungMsg::Binary(b)),
        AxumMsg::Ping(p) => Some(TungMsg::Ping(p)),
        AxumMsg::Pong(p) => Some(TungMsg::Pong(p)),
        AxumMsg::Close(_) => Some(TungMsg::Close(None)),
    }
}

fn tungstenite_to_axum(msg: TungMsg) -> Option<AxumMsg> {
    match msg {
        TungMsg::Text(t) => Some(AxumMsg::Text(t.to_string().into())),
        TungMsg::Binary(b) => Some(AxumMsg::Binary(b)),
        TungMsg::Ping(p) => Some(AxumMsg::Ping(p)),
        TungMsg::Pong(p) => Some(AxumMsg::Pong(p)),
        TungMsg::Close(_) => Some(AxumMsg::Close(None)),
        TungMsg::Frame(_) => None,
    }
}