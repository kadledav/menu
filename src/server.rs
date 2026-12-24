//! Connections and their limits: how many, for how long, and how they end.
//!
//! Everything runs on one thread and no request waits for anything but its
//! client (an upload also for the uploads before it), so an open connection
//! that is not being served right now is only memory and a file descriptor.
//! That makes the cap simple: when it is reached, a new connection replaces
//! the one that has been quiet longest. Unfinished or silent connections
//! therefore cannot keep anybody out.

use std::io;
use std::net::IpAddr;
use std::pin::{Pin, pin};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, ready};
use std::time::Duration;

use axum::Router;
use axum::extract::Request;
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::{Service, service_fn};
use hyper_util::rt::TokioIo;
use hyper_util::server::graceful::{GracefulConnection, GracefulShutdown};
use hyper_util::service::TowerToHyperService;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::{AbortHandle, JoinSet, yield_now};
use tokio::time::{Instant, sleep, sleep_until, timeout};

/// Largest request head, and how much of a body is read at once.
const BUFFER_BYTES: usize = 16 * 1024;

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub connections: usize,
    /// From the first byte of a request to the end of its head; also how
    /// long a new connection may stay silent.
    pub head: Duration,
    /// From the first byte of a request until its answer is sent. An answer
    /// sent in parts has this long for each of them.
    pub request: Duration,
    /// Without any data from a client that holds something others wait for,
    /// see `Pace`.
    pub stall: Duration,
    /// Between two requests. Longer than reverse proxies keep an idle
    /// connection (about 90 s), so that they never reuse a closed one.
    pub idle: Duration,
    /// For the requests still open when the server stops.
    pub shutdown: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            connections: 64,
            head: Duration::from_secs(10),
            request: Duration::from_secs(30),
            stall: Duration::from_secs(5),
            idle: Duration::from_secs(120),
            shutdown: Duration::from_secs(3),
        }
    }
}

/// Serves `app` until `stop` resolves.
pub async fn serve(
    listener: TcpListener,
    app: Router,
    limits: Limits,
    stop: impl Future<Output = ()>,
) {
    let graceful = GracefulShutdown::new();
    let mut connections = Connections::default();
    let mut stop = pin!(stop);
    loop {
        let accepted = tokio::select! {
            accepted = listener.accept() => accepted,
            () = &mut stop => break,
        };
        match accepted {
            Ok((stream, address)) => {
                connections.make_room(limits.connections);
                let activity = Arc::new(Activity::new());
                let served =
                    graceful.watch(connection(stream, address.ip(), app.clone(), &activity));
                connections.add(within_limits(served, activity.clone(), limits), activity);
                // Even in a flood every connection gets its turn.
                yield_now().await;
            }
            Err(error) => {
                tracing::warn!(%error, "a connection was not accepted");
                sleep(Duration::from_millis(100)).await;
            }
        }
    }
    drop(listener);
    if timeout(limits.shutdown, graceful.shutdown()).await.is_err() {
        tracing::warn!("closing connections that did not finish in time");
    }
}

/// The open connections; dropping it closes them.
#[derive(Default)]
struct Connections {
    tasks: JoinSet<()>,
    open: Vec<(AbortHandle, Arc<Activity>)>,
}

impl Connections {
    fn add(
        &mut self,
        connection: impl Future<Output = ()> + Send + 'static,
        activity: Arc<Activity>,
    ) {
        self.open.push((self.tasks.spawn(connection), activity));
    }

    /// Closes the longest quiet connection when there are `max` of them.
    fn make_room(&mut self, max: usize) {
        while self.tasks.try_join_next().is_some() {}
        self.open.retain(|(task, _)| !task.is_finished());
        if self.open.len() < max {
            return;
        }
        let quietest = (0..self.open.len()).min_by_key(|&n| self.open[n].1.state().moved);
        if let Some(n) = quietest {
            self.open.swap_remove(n).0.abort();
        }
    }
}

fn connection(
    stream: TcpStream,
    address: IpAddr,
    app: Router,
    activity: &Arc<Activity>,
) -> impl GracefulConnection<Error = hyper::Error> + Send + use<> {
    let stream = Watched {
        stream,
        activity: activity.clone(),
    };
    let app = TowerToHyperService::new(app);
    let activity = activity.clone();
    let service = service_fn(move |mut request: Request<Incoming>| {
        activity.head_complete();
        request.extensions_mut().insert(Pace(activity.clone()));
        request.extensions_mut().insert(Peer(address));
        let answer = app.call(request);
        let activity = activity.clone();
        async move {
            let answer = answer.await;
            activity.answering();
            answer
        }
    });
    http1::Builder::new()
        .max_buf_size(BUFFER_BYTES)
        .serve_connection(TokioIo::new(stream), service)
}

/// Drives a connection until it ends or takes too long.
async fn within_limits(
    served: impl Future<Output = hyper::Result<()>>,
    activity: Arc<Activity>,
    limits: Limits,
) {
    let mut served = pin!(served);
    let mut timer = pin!(sleep_until(activity.state().deadline(&limits)));
    std::future::poll_fn(|cx| {
        if let Poll::Ready(result) = served.as_mut().poll(cx) {
            if let Err(error) = result {
                tracing::debug!(%error, "a connection ended early");
            }
            return Poll::Ready(());
        }
        // Whatever happens on the connection happens in the poll above.
        let deadline = activity.state().deadline(&limits);
        if timer.deadline() != deadline {
            timer.as_mut().reset(deadline);
        }
        timer.as_mut().poll(cx)
    })
    .await;
}

/// Comes with every request: the other end of its connection, which may be a proxy.
#[derive(Clone, Copy)]
pub struct Peer(pub IpAddr);

/// Comes with every request, for a handler that lets others wait for it.
#[derive(Clone)]
pub struct Pace(Arc<Activity>);

impl Pace {
    /// The body is wanted only from now on. The time of the request starts
    /// again, and the connection ends when the body stops coming.
    pub fn receiving(&self) {
        self.0.receiving();
    }
}

/// What a connection is doing, shared by its stream and its service, which
/// report it, and by the timer and the cap, which act on it.
struct Activity(Mutex<State>);

#[derive(Clone, Copy)]
struct State {
    stage: Stage,
    /// A request was answered before.
    answered: bool,
    /// The last time any data moved.
    moved: Instant,
}

/// The instants are the first byte of the request, or when its time started
/// again.
#[derive(Clone, Copy)]
enum Stage {
    /// For the next request, or for the first one.
    Waiting,
    Head(Instant),
    Handling(Instant),
    /// Handling, and somebody waits for the end of the body.
    Receiving(Instant),
    Answering(Instant),
}

impl State {
    fn deadline(&self, limits: &Limits) -> Instant {
        match self.stage {
            Stage::Waiting if self.answered => self.moved + limits.idle,
            Stage::Waiting => self.moved + limits.head,
            Stage::Head(start) => start + limits.head,
            Stage::Handling(start) | Stage::Answering(start) => start + limits.request,
            Stage::Receiving(start) => {
                (start + limits.request).min(self.moved.max(start) + limits.stall)
            }
        }
    }
}

impl Activity {
    fn new() -> Self {
        Self(Mutex::new(State {
            stage: Stage::Waiting,
            answered: false,
            moved: Instant::now(),
        }))
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn state(&self) -> State {
        *self.lock()
    }

    fn received(&self) {
        let mut state = self.lock();
        state.moved = Instant::now();
        if let Stage::Waiting = state.stage {
            state.stage = Stage::Head(state.moved);
        }
    }

    fn head_complete(&self) {
        let mut state = self.lock();
        state.stage = Stage::Handling(match state.stage {
            Stage::Head(start) => start,
            // The request arrived together with the one before it.
            _ => Instant::now(),
        });
    }

    fn receiving(&self) {
        let mut state = self.lock();
        if let Stage::Handling(_) = state.stage {
            state.stage = Stage::Receiving(Instant::now());
        }
    }

    fn answering(&self) {
        let mut state = self.lock();
        if let Stage::Handling(start) | Stage::Receiving(start) = state.stage {
            state.stage = Stage::Answering(start);
        }
    }

    fn sent(&self) {
        let mut state = self.lock();
        state.moved = Instant::now();
        // A photo is sent in parts, with a flush after each.
        if let Stage::Waiting = state.stage {
            state.stage = Stage::Answering(state.moved);
        }
    }

    /// Nothing is left to send. Before the answer this means nothing: hyper
    /// flushes also when there was nothing to send.
    fn flushed(&self) {
        let mut state = self.lock();
        if let Stage::Answering(_) = state.stage {
            state.stage = Stage::Waiting;
            state.answered = true;
        }
    }
}

/// A stream that reports to `activity` when data moves.
struct Watched {
    stream: TcpStream,
    activity: Arc<Activity>,
}

impl AsyncRead for Watched {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let before = buf.filled().len();
        ready!(Pin::new(&mut self.stream).poll_read(cx, buf))?;
        if buf.filled().len() > before {
            self.activity.received();
        }
        Poll::Ready(Ok(()))
    }
}

impl AsyncWrite for Watched {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let sent = ready!(Pin::new(&mut self.stream).poll_write(cx, buf))?;
        self.activity.sent();
        Poll::Ready(Ok(sent))
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        let sent = ready!(Pin::new(&mut self.stream).poll_write_vectored(cx, bufs))?;
        self.activity.sent();
        Poll::Ready(Ok(sent))
    }

    fn is_write_vectored(&self) -> bool {
        self.stream.is_write_vectored()
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        ready!(Pin::new(&mut self.stream).poll_flush(cx))?;
        self.activity.flushed();
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}
