//! Own sampling/submission outside the window thread: native surface acquisition
//! can block even inside an async content loop. The UI shares only a brief status
//! lock and cloned display handles, never a renderer lock or GPU completion wait.

use super::{Output, Renderer};
use crate::{settings::Settings, view::View};
use std::{
    io,
    sync::{Arc, Mutex, mpsc},
    thread,
};
use wgame::gfx::Graphics;

#[derive(Clone, PartialEq)]
struct Input {
    size: [u32; 2],
    view: View,
    settings: Settings,
}

enum Event {
    Update(u64, Input),
    Completed,
    Stop,
}

#[derive(Default)]
struct Shared {
    request: u64,
    output: Output,
    error: Option<io::Error>,
}

pub struct Worker {
    events: mpsc::Sender<Event>,
    shared: Arc<Mutex<Shared>>,
    input: Option<Input>,
    request: u64,
}

impl Worker {
    pub fn new(graphics: &Graphics, wake: impl Fn() + Send + 'static) -> io::Result<Self> {
        let (events, receiver) = mpsc::channel();
        let mut renderer = Renderer::new(graphics, {
            let events = events.clone();
            move || {
                let _ = events.send(Event::Completed);
            }
        })?;
        let continuation = events.clone();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let output = shared.clone();
        thread::Builder::new()
            .name("fractal-renderer".into())
            .spawn(move || {
                let mut request = 0;
                while let Ok(first) = receiver.recv() {
                    let mut latest = None;
                    // Coalesce input queued during a submission; only its newest
                    // view needs a revision. Completion still retires the old batch.
                    for event in std::iter::once(first).chain(receiver.try_iter()) {
                        match event {
                            Event::Stop => return,
                            Event::Update(id, input) => latest = Some((id, input)),
                            Event::Completed => {}
                        }
                    }
                    let result = if let Some((id, input)) = latest {
                        request = id;
                        renderer.update(input.size, &input.view, &input.settings)
                    } else {
                        renderer.advance()
                    };
                    let failed = result.is_err();
                    if !failed && renderer.needs_cpu_work() {
                        // Rejoin the event queue after each CPU slice so newer
                        // views and Stop get a turn before continuing the orbit.
                        let _ = continuation.send(Event::Completed);
                    }
                    {
                        let mut shared = output
                            .lock()
                            .expect("status lock is never held during callbacks");
                        *shared = Shared {
                            request,
                            output: Output {
                                display: renderer.gpu.display(),
                                status: renderer.status(),
                                complete: renderer.is_complete(),
                            },
                            error: result.err(),
                        };
                    }
                    wake();
                    if failed {
                        break;
                    }
                }
            })?;
        Ok(Self {
            events,
            shared,
            input: None,
            request: 0,
        })
    }

    pub fn update(&mut self, size: [u32; 2], view: &View, settings: &Settings) -> io::Result<()> {
        let input = Input {
            size,
            view: view.clone(),
            settings: settings.clone(),
        };
        if self.input.as_ref() != Some(&input)
            || self
                .input
                .as_ref()
                .is_some_and(|old| old.view.precision() != view.precision())
        {
            self.request = self.request.wrapping_add(1);
            self.events
                .send(Event::Update(self.request, input.clone()))
                .map_err(io::Error::other)?;
            self.input = Some(input);
        }
        Ok(())
    }

    pub fn output(&self) -> io::Result<Output> {
        let mut shared = self
            .shared
            .lock()
            .map_err(|_| io::Error::other("renderer status lock poisoned"))?;
        if let Some(error) = shared.error.take() {
            return Err(error);
        }
        let mut output = shared.output.clone();
        // Completion of the old view must not satisfy a newly queued request.
        output.complete &= shared.request == self.request && self.input.is_some();
        Ok(output)
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Don't join from the window thread; submitted GPU work retains its
        // resources, and the completion thread has a bounded wait.
        let _ = self.events.send(Event::Stop);
    }
}
