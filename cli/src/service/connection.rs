//! one connection of protocol version 3, as the core serves it: the handshake, the
//! requests, the subscriptions with their joined updates, the ending notice and the
//! limits. every limit is a timer on the core's runtime. a request that waits, such
//! as `operations.wait`, holds up no other, so answers can arrive in another order.
//!
//! lines are written by a task of the connection's own, one queued behind the one
//! being written, so that a client that reads slowly delays its updates and not the
//! rest of the core. an update that could not be handed over for the time in which
//! changes are joined carries the whole state again.

use std::collections::BTreeMap;
use std::future::{Future, pending, poll_fn};
use std::io;
use std::sync::Arc;
use std::time::Duration;

use crewshed_client::VERSION;
use crewshed_client::connection::{MAX_MESSAGE_BYTES, MAX_REQUEST_BYTES};
use crewshed_client::envelope::{Id, JsonRpc, Notification, Request, Response, Unreadable};
use crewshed_client::error::RpcError;
use crewshed_client::event::{self, Content, CoreEnding, Ended, Update};
use crewshed_client::params::{
    CancelParams, ClientInfo, HelloParams, NoParams, OperationParams, Params, StateWaitParams,
    StopParams, SubscribeParams, Topic, UnsubscribeParams, decode,
};
use crewshed_client::result::{Empty, Hello, Subscribed};
use crewshed_client::state::State;
use serde::Serialize;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep_until, timeout, timeout_at};

use crate::agent::server::Abandon;

use super::changes;
use super::errors;
use super::hub::{Ask, Call, Reply, ToHub, WaitPlace, Waits, response};

/// the methods the core serves, which the handshake lists.
pub(super) const METHODS: [&str; 12] = [
    "core.hello",
    "core.ping",
    "core.status",
    "core.stop",
    "state.get",
    "state.wait",
    "events.subscribe",
    "events.unsubscribe",
    "operations.list",
    "operations.get",
    "operations.wait",
    "operations.cancel",
];

/// the topics the core serves.
pub(super) const TOPICS: [&str; 1] = ["state"];

/// what a client of no common version may still ask: the methods that keep their form
/// across versions.
const ALL_VERSIONS: [&str; 7] = [
    "core.hello",
    "core.ping",
    "core.status",
    "core.stop",
    "operations.get",
    "operations.wait",
    "operations.cancel",
];

/// how long a line that says why a connection closes may take, after a message that
/// could not be written.
const LAST_WORD_WITHIN: Duration = Duration::from_secs(1);

/// the most bytes of one write of a message. a write that a Windows pipe has not
/// taken cannot be cancelled and keeps its bytes, so no more than this stays with it.
const PIECE: usize = 64 * 1024;

/// the limits of the protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Limits {
    /// from connecting to `core.hello`.
    pub handshake: Duration,
    /// a connection that sends nothing for this long is closed.
    pub silence: Duration,
    /// a message that cannot be written in this long closes the connection.
    pub write: Duration,
    /// changes within this are joined into one update.
    pub coalesce: Duration,
    /// connections open at once.
    pub connections: usize,
    /// subscriptions of one connection.
    pub subscriptions: usize,
    /// requests of one connection that wait.
    pub waits: usize,
    /// the most bytes of a message to the core, its line break included.
    pub message_in: usize,
    /// the most bytes of an answer or an event, its line break included.
    pub message_out: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            handshake: Duration::from_secs(5),
            silence: Duration::from_secs(90),
            write: Duration::from_secs(10),
            coalesce: Duration::from_millis(250),
            connections: 32,
            subscriptions: 16,
            waits: 100,
            message_in: MAX_REQUEST_BYTES,
            message_out: MAX_MESSAGE_BYTES,
        }
    }
}

/// what every connection shares with the core.
pub(super) struct Shared {
    pub calls: mpsc::UnboundedSender<ToHub>,
    pub state: watch::Receiver<Arc<State>>,
    /// set when the core ends, to why.
    pub ending: watch::Receiver<Option<&'static str>>,
    pub limits: Limits,
    pub run_id: String,
    pub core_version: String,
}

impl Shared {
    fn hello(&self) -> Hello {
        Hello {
            version: VERSION,
            core_version: self.core_version.clone(),
            run_id: self.run_id.clone(),
            methods: METHODS.map(str::to_string).to_vec(),
            topics: TOPICS.map(str::to_string).to_vec(),
        }
    }
}

/// a line to write; `last` is the one the connection closes after.
struct Frame {
    line: Vec<u8>,
    last: bool,
}

/// the write half of a connection, which is abandoned when it is dropped, so that
/// dropping it never waits for the peer to read.
struct Abandoned<W: Abandon>(W);

impl<W: Abandon> Drop for Abandoned<W> {
    fn drop(&mut self) {
        self.0.abandon();
    }
}

/// `message` as one line.
fn line(message: &impl Serialize) -> Option<Vec<u8>> {
    let mut line = serde_json::to_vec(message).ok()?;
    line.push(b'\n');
    Some(line)
}

/// writes the frames, and then keeps the connection until a drop of its write half
/// releases it: on Windows, until a write that is under way has been read or the peer
/// has closed. until then this task holds no frame and takes none, which ends the
/// session, and the connection keeps its place.
async fn write_frames<W: AsyncWrite + Abandon + Unpin>(
    writer: W,
    mut frames: mpsc::Receiver<Frame>,
    within: Duration,
    peer_closed: impl Future,
) {
    let mut writer = Abandoned(writer);
    send_frames(&mut writer.0, &mut frames, within, peer_closed).await;
    drop(frames);
    poll_fn(|cx| writer.0.poll_settled(cx)).await;
}

/// writes each frame in at most `within`, until no more come or the connection ends.
/// a message that does not go in time ends the connection, with a line that says so
/// where the stream still takes one. after the last message the connection stays until
/// `peer_closed` or the end of `within`.
///
/// nothing is flushed: on Windows a flush waits for the peer in a thread that cannot
/// be cancelled.
async fn send_frames<W: AsyncWrite + Unpin>(
    writer: &mut W,
    frames: &mut mpsc::Receiver<Frame>,
    within: Duration,
    peer_closed: impl Future,
) {
    while let Some(Frame { line: bytes, last }) = frames.recv().await {
        let until = Instant::now() + within;
        let written = async {
            for piece in bytes.chunks(PIECE) {
                writer.write_all(piece).await?;
            }
            Ok::<(), io::Error>(())
        };
        match timeout_at(until, written).await {
            Ok(Ok(())) if !last => {}
            Ok(Ok(())) => {
                // a process that ends takes what it has not handed to the system, so
                // the peer is given the time to read it
                let _ = timeout_at(until, peer_closed).await;
                return;
            }
            Ok(Err(_)) => return,
            Err(_) => {
                let no_request = response::<Value>(None, Err(errors::too_slow()));
                if let Some(error) = line(&no_request) {
                    let _ = timeout(LAST_WORD_WITHIN, async {
                        // ends the part of the message that went
                        writer.write_all(b"\n").await?;
                        writer.write_all(&error).await
                    })
                    .await;
                }
                return;
            }
        }
    }
}

/// what the reading task takes from the stream.
enum Incoming {
    Line(Vec<u8>),
    /// a message longer than the core reads.
    TooLong,
    Closed,
}

/// stops its task when dropped.
struct Task(JoinHandle<()>);

impl Drop for Task {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// reads lines on a task of its own, so that waiting for one never splits it, and
/// holds the next back until the one before is taken. once no more lines are taken,
/// what arrives is thrown away. the receiver that it gives second resolves when the
/// peer has closed its end.
fn read_lines<R: AsyncRead + Unpin + Send + 'static>(
    read: R,
    most: usize,
) -> (mpsc::Receiver<Incoming>, oneshot::Receiver<()>, Task) {
    let (sender, lines) = mpsc::channel(1);
    let (open, closed) = oneshot::channel();
    let task = tokio::spawn(async move {
        // dropped with the task, which is what resolves `closed`
        let _open = open;
        let mut reader = BufReader::new(read);
        loop {
            let mut line = Vec::new();
            let mut limited = (&mut reader).take(most as u64);
            let read = tokio::select! {
                read = limited.read_until(b'\n', &mut line) => read,
                () = sender.closed() => break,
            };
            let incoming = match read {
                Ok(count) if count > 0 && line.last() == Some(&b'\n') => Incoming::Line(line),
                Ok(count) if count >= most => Incoming::TooLong,
                _ => Incoming::Closed,
            };
            let last = !matches!(incoming, Incoming::Line(_));
            if sender.send(incoming).await.is_err() || last {
                break;
            }
        }
        // in the reader's own buffer, however much arrives
        let _ = tokio::io::copy_buf(&mut reader, &mut tokio::io::sink()).await;
    });
    (lines, closed, Task(task))
}

/// what the handshake settled.
struct Negotiated {
    origin: ClientInfo,
    /// whether the client speaks the core's version.
    common: bool,
}

struct Subscription {
    /// the state of the latest update, none before the first.
    sent: Option<Arc<State>>,
    /// when the latest update was handed over.
    pushed: Option<Instant>,
    /// when the next one is due.
    due: Option<Instant>,
}

/// serves one connection until it ends, for any reason.
pub(super) async fn serve<R, W>(read: R, write: W, shared: Arc<Shared>)
where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Abandon + Unpin + Send + 'static,
{
    let limits = shared.limits;
    let (frames, queued) = mpsc::channel(1);
    let (lines, closed, reading) = read_lines(read, limits.message_in);
    let writing = tokio::spawn(write_frames(write, queued, limits.write, closed));
    let (replies, answers) = mpsc::unbounded_channel();
    let mut state = shared.state.clone();
    state.borrow_and_update();
    let calls = shared.calls.clone();
    Session {
        shared,
        frames,
        lines,
        replies,
        answers,
        state,
        client: None,
        subscriptions: BTreeMap::new(),
        subscribed: 0,
        waits: Vec::new(),
        places: Waits::new(limits.waits),
        connected: Instant::now(),
        received: Instant::now(),
    }
    .run()
    .await;
    // the session is gone, and with it what the hub would answer to
    let _ = calls.send(ToHub::Left);
    // what was queued is written before the connection goes. the read half stays
    // until then, to see the peer close its end
    let _ = writing.await;
    drop(reading);
}

/// serves a connection beyond the limit: it is told so and closed.
pub(super) async fn refuse<R, W>(read: R, write: W, limits: Limits)
where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Abandon + Unpin + Send + 'static,
{
    let (lines, closed, reading) = read_lines(read, limits.message_in);
    // no line of this connection is taken
    drop(lines);
    let (frames, queued) = mpsc::channel(1);
    let refusal = response::<Value>(None, Err(errors::too_many_connections()));
    if let Some(line) = line(&refusal) {
        let _ = frames.try_send(Frame { line, last: true });
    }
    drop(frames);
    write_frames(write, queued, limits.write, closed).await;
    drop(reading);
}

async fn at(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => sleep_until(deadline).await,
        None => pending().await,
    }
}

/// why the core ends, once it does; never, when the core drops the value unset.
async fn ending_reason(ending: &mut watch::Receiver<Option<&'static str>>) -> &'static str {
    loop {
        if let Some(reason) = *ending.borrow_and_update() {
            return reason;
        }
        if ending.changed().await.is_err() {
            pending::<()>().await;
        }
    }
}

struct Session {
    shared: Arc<Shared>,
    frames: mpsc::Sender<Frame>,
    lines: mpsc::Receiver<Incoming>,
    /// where the hub answers to.
    replies: mpsc::UnboundedSender<Response>,
    answers: mpsc::UnboundedReceiver<Response>,
    state: watch::Receiver<Arc<State>>,
    client: Option<Negotiated>,
    subscriptions: BTreeMap<String, Subscription>,
    /// how many subscriptions the connection has had, which names the next.
    subscribed: u64,
    /// the `state.wait` requests that wait, each for its revision.
    waits: Vec<(Id, u64, WaitPlace)>,
    /// the places for requests that wait, here or in the hub.
    places: Arc<Waits>,
    connected: Instant,
    /// when the latest message arrived.
    received: Instant,
}

/// whether the connection goes on.
type Goes = bool;

impl Session {
    async fn run(mut self) {
        let limits = self.shared.limits;
        let mut ending = self.shared.ending.clone();
        let writer = self.frames.clone();
        loop {
            let now = Instant::now();
            // the updates that wait for their time, and whether one waits for room
            let due = self
                .subscriptions
                .values()
                .filter_map(|subscription| subscription.due)
                .filter(|due| *due > now)
                .min();
            let ready = self
                .subscriptions
                .values()
                .any(|subscription| subscription.due.is_some_and(|due| due <= now));
            let handshake = self
                .client
                .is_none()
                .then(|| self.connected + limits.handshake);
            let silent = self.received + limits.silence;
            let goes = tokio::select! {
                biased;
                reason = ending_reason(&mut ending) => {
                    self.end(reason).await;
                    false
                }
                () = writer.closed() => false,
                () = at(handshake) => self.close_with(errors::handshake_required()).await,
                Some(answer) = self.answers.recv() => self.answer(answer).await,
                changed = self.state.changed() => {
                    // the core has ended when its state goes, and says so next
                    if changed.is_err() {
                        ending_reason(&mut ending).await;
                        true
                    } else {
                        self.state_changed().await
                    }
                }
                () = at(due) => true,
                permit = writer.reserve(), if ready => match permit {
                    Ok(permit) => {
                        self.update(permit);
                        true
                    }
                    Err(_) => false,
                },
                incoming = self.lines.recv() => match incoming {
                    Some(Incoming::Line(line)) => {
                        self.received = Instant::now();
                        self.handle(&line).await
                    }
                    Some(Incoming::TooLong) => self.close_with(errors::message_too_long()).await,
                    Some(Incoming::Closed) | None => false,
                },
                // after the lines, so that a message that waited while the core was
                // writing counts before the connection is called silent
                () = at(Some(silent)) => false,
            };
            if !goes {
                return;
            }
        }
    }

    /// writes the answers that the core gave before it ended, and then the notice. a
    /// client that has not said `core.hello`, such as one that connects while the core
    /// ends, gets an error in its place, which says why the connection closes.
    async fn end(&mut self, reason: &str) {
        if self.client.is_none() {
            self.close_with(errors::core_stopping()).await;
            return;
        }
        while let Ok(answer) = self.answers.try_recv() {
            if !self.answer(answer).await {
                return;
            }
        }
        let params = CoreEnding {
            reason: reason.to_string(),
        };
        if let Some(line) = notification(event::CORE_ENDING, &params) {
            let _ = self.frames.send(Frame { line, last: true }).await;
        }
    }

    /// sends `error`, which answers no request, and ends the connection.
    async fn close_with(&mut self, error: Box<RpcError>) -> Goes {
        if let Some(line) = line(&response::<Value>(None, Err(error))) {
            let _ = self.frames.send(Frame { line, last: true }).await;
        }
        false
    }

    /// writes an answer, or the error that says it does not fit.
    async fn answer(&mut self, answer: Response) -> Goes {
        let id = answer.id.clone();
        let line = line(&answer)
            .filter(|line| line.len() <= self.shared.limits.message_out)
            .or_else(|| line(&response::<Value>(id, Err(errors::answer_too_large()))));
        match line {
            Some(line) => self.frames.send(Frame { line, last: false }).await.is_ok(),
            None => false,
        }
    }

    async fn result<T: Serialize>(&mut self, id: Id, result: Result<T, Box<RpcError>>) -> Goes {
        self.answer(response(Some(id), result)).await
    }

    async fn handle(&mut self, text: &[u8]) -> Goes {
        let read = match std::str::from_utf8(text) {
            Ok(text) => Request::read(text),
            Err(_) => Err(Unreadable::NotJson),
        };
        let request = match read {
            Ok(request) => request,
            Err(unreadable) => {
                let error = match unreadable {
                    Unreadable::NotJson => errors::not_json(),
                    Unreadable::NotARequest => errors::not_a_request(),
                    Unreadable::IdTooLong => errors::id_too_long(),
                };
                // what does not begin in this protocol, such as a client of version
                // 2, gets the error and is disconnected
                if self.client.is_none() {
                    return self.close_with(error).await;
                }
                return self.answer(response::<Value>(None, Err(error))).await;
            }
        };
        // the core never acts on a request without an `id`, and answers none
        let Some(id) = request.id else {
            return true;
        };
        self.request(id, &request.method, request.params).await
    }

    async fn request(&mut self, id: Id, method: &str, params: Option<Value>) -> Goes {
        if method == "core.hello" {
            return self.hello(id, params.as_ref()).await;
        }
        let Some(client) = &self.client else {
            return self
                .result::<Value>(id, Err(errors::handshake_required()))
                .await;
        };
        if !METHODS.contains(&method) {
            return self
                .result::<Value>(id, Err(errors::unknown_method()))
                .await;
        }
        if !client.common && !ALL_VERSIONS.contains(&method) {
            return self
                .result::<Value>(id, Err(errors::no_common_version()))
                .await;
        }
        let params = params.as_ref();
        match method {
            "core.ping" => {
                let answer = read::<NoParams>(params).map(|_| Empty {});
                self.result(id, answer).await
            }
            "state.get" => {
                let current = self.current();
                let answer = read::<NoParams>(params).map(|_| &*current);
                self.result(id, answer).await
            }
            "state.wait" => match read::<StateWaitParams>(params) {
                Err(error) => self.result::<Value>(id, Err(error)).await,
                Ok(wanted) => {
                    let current = self.current();
                    if current.state_revision >= wanted.state_revision {
                        self.result(id, Ok(&*current)).await
                    } else if let Some(place) = self.places.place() {
                        self.waits.push((id, wanted.state_revision, place));
                        true
                    } else {
                        self.result::<Value>(id, Err(errors::wait_limit())).await
                    }
                }
            },
            "events.subscribe" => self.subscribe(id, params).await,
            "events.unsubscribe" => {
                let answer = read::<UnsubscribeParams>(params).and_then(|wanted| {
                    self.subscriptions
                        .remove(&wanted.subscription)
                        .map(|_| Empty {})
                        .ok_or_else(errors::unknown_subscription)
                });
                self.result(id, answer).await
            }
            _ => self.ask(id, method, params).await,
        }
    }

    /// hands a request that the hub answers to it.
    async fn ask(&mut self, id: Id, method: &str, params: Option<&Value>) -> Goes {
        let ask = match method {
            "core.status" => read::<NoParams>(params).map(|_| Ask::Status),
            "core.stop" => read::<StopParams>(params).map(Ask::Stop),
            "operations.list" => read::<NoParams>(params).map(|_| Ask::List),
            "operations.get" => {
                read::<OperationParams>(params).map(|wanted| Ask::Get(wanted.operation))
            }
            "operations.wait" => read::<OperationParams>(params)
                .map(|wanted| Ask::Wait(wanted.operation, Arc::clone(&self.places))),
            "operations.cancel" => read::<CancelParams>(params).map(Ask::Cancel),
            _ => Err(errors::unknown_method()),
        };
        let (Some(client), ask) = (&self.client, ask) else {
            return false;
        };
        match ask {
            Err(error) => self.result::<Value>(id, Err(error)).await,
            Ok(ask) => {
                // a core that has ended takes no request, and its notice follows
                let _ = self.shared.calls.send(ToHub::Call(Box::new(Call {
                    origin: client.origin.clone(),
                    ask,
                    reply: Reply {
                        id,
                        to: self.replies.clone(),
                    },
                })));
                true
            }
        }
    }

    async fn hello(&mut self, id: Id, params: Option<&Value>) -> Goes {
        let wanted = match read::<HelloParams>(params) {
            Ok(wanted) => wanted,
            Err(error) => return self.result::<Value>(id, Err(error)).await,
        };
        // a repeated one is answered again, and changes nothing
        if self.client.is_none() {
            self.client = Some(Negotiated {
                common: wanted.versions.contains(&VERSION),
                origin: wanted.client,
            });
        }
        let hello = self.shared.hello();
        self.result(id, Ok(hello)).await
    }

    fn current(&self) -> Arc<State> {
        Arc::clone(&self.state.borrow())
    }

    async fn subscribe(&mut self, id: Id, params: Option<&Value>) -> Goes {
        let topic = match read::<SubscribeParams>(params) {
            Ok(wanted) => wanted.topic,
            Err(error) => return self.result::<Value>(id, Err(error)).await,
        };
        // the one topic there is
        let Topic::State = topic;
        if self.subscriptions.len() >= self.shared.limits.subscriptions {
            return self
                .result::<Value>(id, Err(errors::subscription_limit()))
                .await;
        }
        self.subscribed += 1;
        let subscription = format!("s{}", self.subscribed);
        if !self
            .result(
                id,
                Ok(Subscribed {
                    subscription: subscription.clone(),
                }),
            )
            .await
        {
            return false;
        }
        self.subscriptions.insert(
            subscription,
            Subscription {
                sent: None,
                pushed: None,
                due: Some(Instant::now()),
            },
        );
        true
    }

    /// sets when each subscription's next update is due, and answers the
    /// `state.wait` requests whose revision is reached.
    async fn state_changed(&mut self) -> Goes {
        let state = Arc::clone(&self.state.borrow_and_update());
        let now = Instant::now();
        let coalesce = self.shared.limits.coalesce;
        for subscription in self.subscriptions.values_mut() {
            if subscription.due.is_none() {
                subscription.due = Some(
                    subscription
                        .pushed
                        .map_or(now, |pushed| (pushed + coalesce).max(now)),
                );
            }
        }
        let (reached, waits) = std::mem::take(&mut self.waits)
            .into_iter()
            .partition::<Vec<_>, _>(|(_, revision, _)| *revision <= state.state_revision);
        self.waits = waits;
        for (id, _, _) in reached {
            if !self.result(id, Ok(&*state)).await {
                return false;
            }
        }
        true
    }

    /// writes the update that has been due the longest into the room the writer has.
    fn update(&mut self, permit: mpsc::Permit<'_, Frame>) {
        let state = Arc::clone(&self.state.borrow());
        let now = Instant::now();
        let limits = self.shared.limits;
        let Some((id, due)) = self
            .subscriptions
            .iter()
            .filter_map(|(id, subscription)| Some((id, subscription.due?)))
            .filter(|(_, due)| *due <= now)
            .min_by_key(|(_, due)| *due)
            .map(|(id, due)| (id.clone(), due))
        else {
            return;
        };
        let Some(subscription) = self.subscriptions.get_mut(&id) else {
            return;
        };
        subscription.due = None;
        // a client that the core could not write to for this long has fallen behind,
        // and gets the whole state rather than a part of it
        let behind = now.duration_since(due) >= limits.coalesce;
        let content = match &subscription.sent {
            Some(sent) if !behind => {
                if sent.state_revision == state.state_revision {
                    return;
                }
                let (changed, removed) = changes::between(sent, &state);
                Content::Changes {
                    previous_state_revision: sent.state_revision,
                    changed: Box::new(changed),
                    removed,
                }
            }
            _ => Content::Snapshot {
                snapshot: Box::new(State::clone(&state)),
            },
        };
        let update = Update {
            subscription: id.clone(),
            topic: TOPICS[0].to_string(),
            state_revision: state.state_revision,
            content,
        };
        subscription.sent = Some(state);
        subscription.pushed = Some(now);
        match notification(event::UPDATE, &update) {
            Some(line) if line.len() <= limits.message_out => {
                permit.send(Frame { line, last: false });
            }
            _ => {
                self.subscriptions.remove(&id);
                let ended = Ended {
                    subscription: id,
                    reason: "too_large".to_string(),
                };
                if let Some(line) = notification(event::ENDED, &ended) {
                    permit.send(Frame { line, last: false });
                }
            }
        }
    }
}

/// a notification as one line.
fn notification(method: &str, params: &impl Serialize) -> Option<Vec<u8>> {
    line(&Notification {
        jsonrpc: JsonRpc::V2,
        method: method.to_string(),
        params: serde_json::to_value(params).ok()?,
    })
}

/// the parameters of a request, or the refusal, which holds no text of them.
fn read<P: Params>(params: Option<&Value>) -> Result<P, Box<RpcError>> {
    decode::<P>(params).map_err(|refused| Box::new(refused.into()))
}

#[cfg(test)]
mod tests;
