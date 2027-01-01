//! Connection loop with `LISTEN`/`NOTIFY` delivery on idle connections.
//!
//! Forked from pgwire 0.36.3 `process_socket`: the only change is selecting
//! on the notify channel when waiting for the next client message.

use std::io;
use std::time::Duration;

use futures::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::sleep;

use pgwire::api::auth::StartupHandler;
use pgwire::api::cancel::CancelHandler;
use pgwire::api::copy::CopyHandler;
use pgwire::api::query::{ExtendedQueryHandler, SimpleQueryHandler};
use pgwire::api::{
    ClientInfo, ErrorHandler, PgWireConnectionState, PgWireServerHandlers,
};
use pgwire::error::PgWireError;
use pgwire::messages::response::NotificationResponse;
use pgwire::messages::PgWireBackendMessage;
use pgwire::tokio::server::{negotiate_tls, process_error, process_message};

use turso_pg::WireNotification;

const STARTUP_TIMEOUT_MILLIS: u64 = 60_000;

/// Like [`pgwire::tokio::process_socket`], but delivers async notifications.
pub async fn process_socket_with_notifications<H>(
    tcp_socket: TcpStream,
    tls_acceptor: Option<pgwire::tokio::TlsAcceptor>,
    handlers: H,
    mut notifications: UnboundedReceiver<WireNotification>,
) -> Result<(), io::Error>
where
    H: PgWireServerHandlers,
{
    let startup_timeout = sleep(Duration::from_millis(STARTUP_TIMEOUT_MILLIS));
    tokio::pin!(startup_timeout);

    let socket = tokio::select! {
        _ = &mut startup_timeout => {
            return Ok(())
        },
        socket = negotiate_tls(tcp_socket, tls_acceptor) => {
            socket?
        }
    };
    let Some(mut socket) = socket else {
        return Ok(());
    };

    let startup_handler = handlers.startup_handler();
    let simple_query_handler = handlers.simple_query_handler();
    let extended_query_handler = handlers.extended_query_handler();
    let copy_handler = handlers.copy_handler();
    let cancel_handler = handlers.cancel_handler();
    let error_handler = handlers.error_handler();

    let socket = &mut socket;
    loop {
        let msg = if matches!(
            socket.state(),
            PgWireConnectionState::AwaitingStartup
                | PgWireConnectionState::AuthenticationInProgress
        ) {
            tokio::select! {
                _ = &mut startup_timeout => None,
                msg = socket.next() => msg,
            }
        } else {
            tokio::select! {
                note = notifications.recv() => {
                    // Channel closed (sender dropped): ending the connection
                    // task is the only safe move. `continue` here busy-loops
                    // at 100% CPU, since `recv()` on a closed channel returns
                    // `None` immediately, forever, and the socket never gets
                    // read again.
                    let Some(note) = note else {
                        return Ok(());
                    };
                    let response = NotificationResponse::new(
                        note.pid,
                        note.channel.to_string(),
                        note.payload.to_string(),
                    );
                    socket
                        .send(PgWireBackendMessage::NotificationResponse(response))
                        .await?;
                    continue;
                }
                msg = socket.next() => msg,
            }
        };

        if let Some(Ok(msg)) = msg {
            let is_extended_query = match socket.state() {
                PgWireConnectionState::CopyInProgress(is_extended_query) => is_extended_query,
                _ => msg.is_extended_query(),
            };
            if let Err(mut e) = process_message(
                msg,
                socket,
                startup_handler.clone(),
                simple_query_handler.clone(),
                extended_query_handler.clone(),
                copy_handler.clone(),
                cancel_handler.clone(),
            )
            .await
            {
                error_handler.on_error(socket, &mut e);
                process_error(socket, e, is_extended_query).await?;
            }
        } else {
            break;
        }
    }
    Ok(())
}