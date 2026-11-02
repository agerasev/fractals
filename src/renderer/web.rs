//! Browser main-thread scheduling: one reference slice and at most one GPU
//! submission per content frame. Repaints yield through the host's animation
//! frame, giving browser input/painting a task turn. No Web Worker or busy wait.

use super::{Output, Renderer};
use crate::{settings::Settings, view::View};
use std::{
    io,
    sync::{Arc, mpsc},
    time::Duration,
};
use web_time::Instant;
use wgame::gfx::Graphics;

pub struct Worker {
    renderer: Renderer,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Worker {
    pub fn new(graphics: &Graphics, wake: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(wake);
        let completion = wake.clone();
        Ok(Self {
            renderer: Renderer::new(graphics, move || completion())?,
            wake,
        })
    }

    pub fn update(&mut self, size: [u32; 2], view: &View, settings: &Settings) -> io::Result<()> {
        self.renderer.update(size, view, settings)?;
        if !self.renderer.is_complete() {
            // Also poll pending GPU callbacks on the next frame: WebGL needs
            // nonblocking device polling even if no external event arrives.
            (self.wake)();
        }
        Ok(())
    }

    pub fn output(&self) -> io::Result<Output> {
        Ok(Output {
            display: self.renderer.gpu.display(),
            status: self.renderer.status(),
            complete: self.renderer.is_complete(),
        })
    }
}

pub struct Completion {
    device: wgpu::Device,
    queue: wgpu::Queue,
    sender: mpsc::Sender<Duration>,
    results: mpsc::Receiver<Duration>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Completion {
    pub fn new(graphics: &Graphics, wake: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        let (sender, results) = mpsc::channel();
        Ok(Self {
            device: graphics.device().clone(),
            queue: graphics.queue().clone(),
            sender,
            results,
            wake: Arc::new(wake),
        })
    }

    pub fn track(&self, _: wgpu::SubmissionIndex, started: Instant) -> io::Result<()> {
        let sender = self.sender.clone();
        let wake = self.wake.clone();
        self.queue.on_submitted_work_done(move || {
            let _ = sender.send(started.elapsed());
            wake();
        });
        Ok(())
    }

    pub fn poll(&self) -> io::Result<Option<Duration>> {
        self.device
            .poll(wgpu::PollType::Poll)
            .map_err(io::Error::other)?;
        match self.results.try_recv() {
            Ok(elapsed) => Ok(Some(elapsed)),
            Err(mpsc::TryRecvError::Empty) => Ok(None),
            Err(error) => Err(io::Error::other(error)),
        }
    }
}
