use super::*;
use std::sync::mpsc;

enum Event {
    Submitted,
    Finished(Result<(Frame, bool)>),
}

// The worker owns the swapchain, including blocking FIFO acquire/present.
// Share immutable pipelines, but keep separate upload buffers for captures.
pub(in crate::desktop) struct Presenter {
    sender: Option<mpsc::Sender<(Frame, Vec2, bool)>>,
    results: mpsc::Receiver<Event>,
    worker: Option<std::thread::JoinHandle<()>>,
    pending: usize,
    submitted: bool,
    spare: Vec<Frame>,
}

impl Presenter {
    pub fn new(source: &mut Gpu) -> Result<Self> {
        let (vertices, indices) = buffers(&source.device, 4096);
        let mut gpu = Gpu {
            surface: source.surface.take(),
            device: source.device.clone(),
            queue: source.queue.clone(),
            submit_lock: source.submit_lock.clone(),
            format: source.format,
            fast: source.fast,
            mode: source.mode,
            backend: source.backend,
            samples: source.samples,
            base_level_magnification: source.base_level_magnification,
            render_threads: source.render_threads,
            quad_as_triangle: source.quad_as_triangle,
            adapter_name: String::new(),
            adapters: vec![],
            pipeline: source.pipeline.clone(),
            tile_pipeline: source.tile_pipeline.clone(),
            mask: source.mask.clone(),
            depth: None,
            layout: source.layout.clone(),
            sampler: source.sampler.clone(),
            repeat: source.repeat.clone(),
            multisampled: None,
            vertices,
            indices,
            quad_offset: 0,
            uploads: gpu::util::StagingBelt::new(source.device.clone(), prepare::CHUNK_SIZE),
            draws: DrawCache::default(),
        };
        let (sender, jobs) = mpsc::channel::<(Frame, Vec2, bool)>();
        let (done, results) = mpsc::channel();
        let worker = std::thread::Builder::new()
            .name("presentation".into())
            .spawn(move || {
                for (frame, size, vsync) in jobs {
                    gpu.set_vsync(vsync);
                    let result = gpu
                        .present_with(&frame, size, || {
                            let _ = done.send(Event::Submitted);
                        })
                        .map(|shown| (frame, shown));
                    if done.send(Event::Finished(result)).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self {
            sender: Some(sender),
            results,
            worker: Some(worker),
            pending: 0,
            submitted: false,
            spare: Vec::new(),
        })
    }
    pub fn completed(&mut self) -> Result<u32> {
        let mut count = 0;
        while self.pending != 0 {
            match self.results.try_recv() {
                Ok(Event::Submitted) => self.submitted = true,
                Ok(Event::Finished(result)) => {
                    self.submitted = false;
                    let (frame, shown) = result?;
                    self.spare.push(frame);
                    self.pending -= 1;
                    count += u32::from(shown);
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(_) => bail!("presentation thread stopped"),
            }
        }
        Ok(count)
    }
    pub fn ready(&self, asynchronous: bool) -> bool {
        // The worker is serial: Submitted always belongs to the oldest job.
        // Never allow two frames to queue behind a blocked present.
        self.pending == 0 || (self.pending == 1 && (!asynchronous || self.submitted))
    }
    pub fn submit(&mut self, frame: &mut Frame, size: Vec2, vsync: bool) -> Result<()> {
        debug_assert!(self.pending < 2);
        let job = std::mem::replace(frame, self.spare.pop().unwrap_or_default());
        self.sender
            .as_ref()
            .unwrap()
            .send((job, size, vsync))
            .map_err(|_| anyhow::anyhow!("presentation thread stopped"))?;
        self.pending += 1;
        Ok(())
    }
}
impl Drop for Presenter {
    fn drop(&mut self) {
        self.sender.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[test]
fn presenter_skips_busy_worker_and_counts_only_shown_frames() -> Result<()> {
    let (sender, jobs) = mpsc::channel();
    let (done, results) = mpsc::channel();
    let mut presenter = Presenter {
        sender: Some(sender),
        results,
        worker: None,
        pending: 0,
        submitted: false,
        spare: Vec::new(),
    };
    let mut frame = Frame::default();
    assert!(presenter.ready(true));
    presenter.submit(&mut frame, Vec2::ONE, true)?;
    assert!(!presenter.ready(true));
    assert!(presenter.ready(false));
    presenter.submit(&mut frame, Vec2::ONE, false)?;
    assert!(!presenter.ready(false));
    for vsync in [true, false] {
        let (frame, _, mode) = jobs.try_recv()?;
        assert_eq!(mode, vsync);
        assert!(done.send(Event::Finished(Ok((frame, vsync)))).is_ok());
    }
    assert_eq!(presenter.completed()?, 1);
    assert!(presenter.ready(true));
    presenter.submit(&mut frame, Vec2::ONE, false)?;
    let (first, _, _) = jobs.try_recv()?;
    assert!(done.send(Event::Submitted).is_ok());
    assert_eq!(presenter.completed()?, 0);
    assert!(presenter.ready(true));
    presenter.submit(&mut frame, Vec2::ONE, true)?;
    assert!(!presenter.ready(true));
    assert!(!presenter.ready(false));
    assert!(done.send(Event::Finished(Ok((first, true)))).is_ok());
    assert_eq!(presenter.completed()?, 1);
    assert!(!presenter.ready(true));
    Ok(())
}
