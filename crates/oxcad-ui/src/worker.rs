//! Rebuilds on its own thread: the window never waits for the geometry kernel.

use crate::scene::Scene;
use oxcad_model::{Diagnostic, Part};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, JoinHandle};

pub struct Request {
    pub revision: u64,
    pub text: String,
    pub part: Part,
}

pub struct Reply {
    pub revision: u64,
    pub result: Result<Arc<Scene>, Diagnostic>,
}

/// `wake` is called after each reply. The thread ends when the sender is dropped.
pub fn start(wake: impl Fn() + Send + 'static) -> (Sender<Request>, Receiver<Reply>, JoinHandle<()>) {
    let (requests, inbox) = channel::<Request>();
    let (outbox, replies) = channel();
    let thread = thread::spawn(move || {
        while let Ok(mut request) = inbox.recv() {
            // Only the last text matters.
            while let Ok(newer) = inbox.try_recv() {
                request = newer;
            }
            let Request { revision, text, part } = request;
            let build = || oxcad_engine::build(&part).map(|build| Arc::new(Scene::new(&text, &part, build)));
            let result = catch_unwind(AssertUnwindSafe(build))
                .unwrap_or_else(|_| Err(Diagnostic::new("E0501", "the engine panicked", 0..0)));
            if outbox.send(Reply { revision, result }).is_err() {
                return;
            }
            wake();
        }
    });
    (requests, replies, thread)
}
