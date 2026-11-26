//! Background simulation thread. The UI sends commands and reads the latest snapshot; it never
//! waits on the solver, so orbiting and editing stay smooth whatever the cloth is doing.

use crate::body::Body;
use crate::fabric::Fabric;
use crate::geom::V3;
use crate::pattern::Pattern;
use crate::sim::{Cloth, StrainStats, Topology};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Sewing,
    Draping,
    Pulling,
    Settled,
    Paused,
}
impl Phase {
    pub fn label(self) -> &'static str {
        match self {
            Phase::Idle => "Idle",
            Phase::Sewing => "Sewing",
            Phase::Draping => "Draping",
            Phase::Pulling => "Pulling fabric",
            Phase::Settled => "Settled",
            Phase::Paused => "Paused",
        }
    }
}

pub enum Command {
    Rebuild { pattern: Box<Pattern>, body: Box<Body>, fabric: Fabric, spacing: f64 },
    SetFabric(Fabric),
    /// Swap the collision body without rebuilding the garment (animated poses, the catwalk).
    SetBody(Box<crate::body::Body>),
    /// Grab the particle nearest to a ray hit and drag it to a point; `None` releases.
    Grab(Option<(usize, V3)>),
    MoveGrab(V3),
    Run(bool),
    /// Walk the catwalk: the simulation moves the model itself, one pose per step, so the
    /// cloth always collides with the body that's drawn (`None` stops walking).
    Walk(Option<Walk>),
    /// Request the draped mesh as OBJ text (reply arrives in `Snapshot::obj`).
    ExportObj,
    Quit,
}

#[derive(Clone, Copy, Debug)]
pub struct Walk {
    /// Size and shape of the model (the pose is set by the walk).
    pub base: crate::body::Measurements,
    /// Restart the show clock here, or carry on from where it is.
    pub t: Option<f32>,
    /// Show-clock seconds per simulated second (0 holds the model still).
    pub speed: f32,
    /// The cover shoot in the studio (posing) rather than the runway.
    pub shoot: bool,
}

#[derive(Clone)]
pub struct Snapshot {
    pub topo: Arc<Topology>,
    pub pos: Vec<V3>,
    pub normals: Vec<V3>,
    pub strain: Vec<f32>,
    pub stats: StrainStats,
    pub phase: Phase,
    pub t: f32,
    pub seams: usize,
    pub welded: bool,
    pub step_ms: f32,
    pub frame: u64,
    pub obj: Option<Arc<String>>,
    /// While sleeves are being put on, the body pose the cloth is on right now (draw this body).
    pub dress_body: Option<crate::body::Measurements>,
    /// On the catwalk: the show time of the pose the cloth is on, and that pose.
    pub walk: Option<(f32, crate::body::Measurements)>,
}

pub struct SimRunner {
    tx: Sender<Command>,
    latest: Arc<Mutex<Option<Arc<Snapshot>>>>,
    handle: Option<JoinHandle<()>>,
}

impl SimRunner {
    pub fn spawn() -> SimRunner {
        let (tx, rx) = channel();
        let latest = Arc::new(Mutex::new(None));
        let out = latest.clone();
        let handle = std::thread::Builder::new().name("toile-sim".into()).spawn(move || run(rx, out)).expect("spawn simulation thread");
        SimRunner { tx, latest, handle: Some(handle) }
    }
    pub fn send(&self, c: Command) {
        let _ = self.tx.send(c);
    }
    pub fn latest(&self) -> Option<Arc<Snapshot>> {
        self.latest.lock().ok().and_then(|g| g.clone())
    }
}

impl Drop for SimRunner {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Quit);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn run(rx: Receiver<Command>, out: Arc<Mutex<Option<Arc<Snapshot>>>>) {
    let mut cloth: Option<Cloth> = None;
    let mut running = true;
    let mut frame = 0u64;
    let mut settled = 0u32;
    let mut step_ms = 0.0f32;
    let mut pending_obj: Option<Arc<String>> = None;
    let dt = 1.0 / 60.0;
    let mut next = Instant::now();
    let mut dirty = true;
    // catwalk: (walk, show clock, seconds since the walk (re)started — to ease into it)
    let mut walk: Option<(Walk, f32, f32)> = None;
    loop {
        // drain commands; when paused or settled, block briefly instead of spinning
        let idle = settled > 90;
        let first = if running && cloth.is_some() && !idle { rx.try_recv().ok() } else {
            match rx.recv_timeout(Duration::from_millis(40)) {
                Ok(c) => Some(c),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        };
        let mut cmds: Vec<Command> = first.into_iter().collect();
        while let Ok(c) = rx.try_recv() {
            cmds.push(c);
        }
        if !cmds.is_empty() && idle {
            // wake up: something changed
            settled = 0;
            next = Instant::now();
        }
        // only the last rebuild matters
        let last_rebuild = cmds.iter().rposition(|c| matches!(c, Command::Rebuild { .. }));
        for (i, c) in cmds.into_iter().enumerate() {
            match c {
                Command::Rebuild { pattern, body, fabric, spacing } => {
                    if Some(i) == last_rebuild {
                        cloth = if pattern.pieces.is_empty() { None } else { Some(Cloth::new(&pattern, &body, &fabric, spacing)) };
                        if let Some(w) = walk.as_mut() {
                            // a fresh garment on the standing body: ease back into the walk
                            w.2 = 0.0;
                        }
                        settled = 0;
                        dirty = true;
                        next = Instant::now();
                    }
                }
                Command::SetBody(b) => {
                    if let Some(c) = cloth.as_mut() {
                        c.set_body(*b);
                        settled = 0;
                    }
                }
                Command::SetFabric(f) => {
                    if let Some(c) = cloth.as_mut() {
                        c.set_fabric(&f);
                        settled = 0;
                    }
                }
                Command::Grab(g) => {
                    if let Some(c) = cloth.as_mut() {
                        c.grab = g.filter(|(i, _)| *i < c.n());
                        settled = 0;
                    }
                }
                Command::MoveGrab(p) => {
                    if let Some(c) = cloth.as_mut() {
                        if let Some(g) = c.grab.as_mut() {
                            g.1 = p;
                        }
                    }
                }
                Command::Walk(w) => {
                    walk = match (w, walk) {
                        (Some(w), Some((_, t, ease))) => Some((w, w.t.unwrap_or(t), ease)),
                        (Some(w), None) => Some((w, w.t.unwrap_or(0.0), 0.0)),
                        (None, _) => None,
                    };
                    settled = 0;
                    dirty = true;
                }
                Command::Run(r) => {
                    running = r;
                    dirty = true;
                    next = Instant::now();
                }
                Command::ExportObj => {
                    pending_obj = cloth.as_ref().map(|c| Arc::new(crate::io::cloth_to_obj(c)));
                    dirty = true;
                }
                Command::Quit => return,
            }
        }
        let Some(c) = cloth.as_mut() else {
            if dirty {
                *out.lock().unwrap() = None;
                dirty = false;
            }
            continue;
        };
        // once the drape has been still for a while, stop stepping until something changes
        let stepped = running && settled <= 90;
        if stepped {
            if let Some((w, t, ease)) = walk.as_mut() {
                // the model takes its next step before the cloth does: the limbs sweep from
                // the last pose to this one over the substeps
                *t += dt * w.speed;
                if w.speed > 0.0 || *ease < 1.6 {
                    *ease += dt;
                    let m = if w.shoot { crate::studio::shoot_pose(&w.base, *t, *ease / 1.5) } else { crate::catwalk::eased_pose(&w.base, *t, *ease / 1.5) };
                    c.set_body(crate::body::Body::new(m));
                }
            }
            let t0 = Instant::now();
            c.step(dt);
            let ms = t0.elapsed().as_secs_f32() * 1000.0;
            step_ms = if step_ms == 0.0 { ms } else { step_ms * 0.9 + ms * 0.1 };
            frame += 1;
            let walking = walk.as_ref().map_or(false, |w| w.0.speed > 0.0 || w.2 < 1.6);
            if c.speed < 0.9 && c.grab.is_none() && c.t > c.sew_t && c.welded && c.dress_to.is_none() && !walking { settled += 1 } else { settled = 0 }
        }
        if stepped || dirty {
            let (strain, stats) = c.strain();
            let phase = if !running {
                Phase::Paused
            } else if c.t < c.sew_t || !c.welded {
                Phase::Sewing
            } else if c.grab.is_some() {
                Phase::Pulling
            } else if settled > 30 {
                Phase::Settled
            } else {
                Phase::Draping
            };
            let snap = Snapshot {
                topo: c.topo.clone(),
                pos: c.pos.clone(),
                normals: c.normals(),
                strain,
                stats,
                phase,
                t: c.t,
                seams: c.seam_count,
                welded: c.welded,
                step_ms,
                frame,
                obj: pending_obj.take(),
                dress_body: c.dress_to.map(|_| c.body.m),
                walk: walk.as_ref().map(|w| (w.1, c.body.m)),
            };
            *out.lock().unwrap() = Some(Arc::new(snap));
            dirty = false;
        }
        if stepped {
            // hold a real-time 60 Hz pace when the solver is faster than that
            next += Duration::from_secs_f32(dt);
            let now = Instant::now();
            if next > now {
                std::thread::sleep(next - now);
            } else if now - next > Duration::from_millis(100) {
                next = now;
            }
        }
    }
}
