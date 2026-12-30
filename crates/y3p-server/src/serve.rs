//! The connections. Each has one request, so that the limits of time are those of the
//! connection.

use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll, ready};
use std::time::Duration;

use axum::Router;
use hyper::server::conn::http1;
use hyper::service::{Service, service_fn};
use hyper_util::rt::{TokioIo, TokioTimer};
use hyper_util::service::TowerToHyperService;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;
use tokio::time::{Instant, sleep, sleep_until, timeout};

use crate::address::group;
use crate::places::Places;
use crate::requests::{App, Peer};
use crate::{Limits, log};

/// How long requests have to end after the server was told to stop.
const GRACE: Duration = Duration::from_secs(10);

/// How often the server looks whether a command changed something. SQLite tells no process about
/// the changes of others.
const LOOK: Duration = Duration::from_secs(1);

/// Answers requests until `stop` ends, and then those that have begun.
pub async fn serve(listener: TcpListener, app: Arc<App>, stop: impl Future<Output = ()>) {
    let router = app.router();
    let most = app.limits.connections();
    let each = Places::new(app.limits.connections_each, usize::MAX);
    let free = Arc::new(Semaphore::new(usize::try_from(most).unwrap_or(1)));
    let accept = async {
        loop {
            let Ok(place) = Arc::clone(&free).acquire_owned().await else {
                return;
            };
            match listener.accept().await {
                Ok((stream, peer)) => {
                    // All others come through a proxy from one address.
                    let own = if app.is_proxy(peer.ip()) {
                        None
                    } else {
                        let Some(own) = each.enter(group(peer.ip().to_canonical())) else {
                            continue;
                        };
                        Some(own)
                    };
                    let router = router.clone();
                    let limits = app.limits.clone();
                    tokio::spawn(async move {
                        connection(stream, Peer::new(peer.ip()), router, &limits).await;
                        drop((place, own));
                    });
                }
                Err(error) => {
                    // Such as too many open files: this can pass, and must not use up the processor.
                    log::problem(&format!("cannot accept a connection: {}", error.kind()));
                    sleep(Duration::from_millis(100)).await;
                }
            }
        }
    };
    let look = async {
        loop {
            app.look().await;
            sleep(LOOK).await;
        }
    };
    tokio::select! {
        () = accept => {}
        () = look => {}
        () = stop => {}
    }
    drop(listener);
    app.waits.stop();
    let _ = timeout(GRACE, free.acquire_many(most)).await;
}

async fn connection(stream: TcpStream, peer: Peer, router: Router, limits: &Limits) {
    let _ = stream.set_nodelay(true);
    let last = Arc::new(Mutex::new(Instant::now()));
    let stream = Watched {
        stream,
        last: Arc::clone(&last),
    };
    let service = service_fn(move |mut request: hyper::Request<_>| {
        request.extensions_mut().insert(peer.clone());
        TowerToHyperService::new(router.clone()).call(request)
    });
    let answer = http1::Builder::new()
        .keep_alive(false)
        .timer(TokioTimer::new())
        .header_read_timeout(limits.headers())
        .max_buf_size(64 * 1024)
        .serve_connection(TokioIo::new(stream), service);
    tokio::select! {
        // It only fails if the client is gone or sends no HTTP.
        _ = timeout(limits.request, answer) => {}
        () = standstill(&last, limits.idle) => {}
    }
}

/// Ends when nothing was read or written for this long.
async fn standstill(last: &Mutex<Instant>, idle: Duration) {
    loop {
        let last = *last.lock().unwrap_or_else(PoisonError::into_inner);
        match last.checked_add(idle) {
            Some(end) if end > Instant::now() => sleep_until(end).await,
            _ => return,
        }
    }
}

/// A connection that remembers when it last moved.
struct Watched {
    stream: TcpStream,
    last: Arc<Mutex<Instant>>,
}

impl Watched {
    fn moved(&self) {
        *self.last.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now();
    }
}

impl AsyncRead for Watched {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let before = buffer.filled().len();
        let result = ready!(Pin::new(&mut self.stream).poll_read(context, buffer));
        if buffer.filled().len() > before {
            self.moved();
        }
        Poll::Ready(result)
    }
}

impl AsyncWrite for Watched {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let result = ready!(Pin::new(&mut self.stream).poll_write(context, bytes));
        if result.as_ref().is_ok_and(|written| *written > 0) {
            self.moved();
        }
        Poll::Ready(result)
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(context)
    }
}
