//! Wait for one submitted batch off the UI thread. No application state is
//! shared with this worker. Dropping the request sender retires it after any
//! outstanding bounded wait; the GPU retains submitted resource lifetimes.

use std::{io, sync::mpsc, thread, time::Duration};

use web_time::Instant;

pub struct Completion {
    requests: mpsc::Sender<(wgpu::SubmissionIndex, Instant)>,
    results: mpsc::Receiver<Result<Duration, wgpu::PollError>>,
}

impl Completion {
    pub fn new(
        graphics: &wgame::gfx::Graphics,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let device = graphics.device().clone();
        let (requests, receiver) = mpsc::channel();
        let (sender, results) = mpsc::channel();
        thread::Builder::new()
            .name("fractal-completion".into())
            .spawn(move || {
                while let Ok((submission, started)) = receiver.recv() {
                    let result = device
                        .poll(wgpu::PollType::Wait {
                            submission_index: Some(submission),
                            timeout: Some(Duration::from_secs(30)),
                        })
                        .map(|_| Instant::now().duration_since(started));
                    if sender.send(result).is_err() {
                        break;
                    }
                    wake();
                }
            })?;
        Ok(Self { requests, results })
    }

    pub fn track(&self, index: wgpu::SubmissionIndex, started: Instant) -> io::Result<()> {
        self.requests
            .send((index, started))
            .map_err(io::Error::other)
    }

    pub fn poll(&self) -> io::Result<Option<Duration>> {
        match self.results.try_recv() {
            Ok(result) => result.map(Some).map_err(io::Error::other),
            Err(mpsc::TryRecvError::Empty) => Ok(None),
            Err(error) => Err(io::Error::other(error)),
        }
    }
}
