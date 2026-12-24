//! The map in the tab: what it shows, where it looks, and its surface on the
//! graphics card. The maths is in `orrery_design`.
//!
//! - `renderer` and `shader.wgsl`: the one draw.
//! - `shapes`: a picture as what the shader reads.
//! - `letters`: the UI's letters in a texture.
//! - `clock`: which moment is shown, and whether time runs.
//! - `edit`: changing the system while it is shown.
//!
//! The map is only drawn again when something it shows has changed.

mod clock;
mod edit;
mod letters;
mod renderer;
mod shapes;

use clock::Clock;
use edit::Glide;
use glam::DVec2;
use gpui::{canvas, div, prelude::*, Bounds, Pixels, Point, Window};
use letters::Letters;
use orrery_core::{Body, BodyId, System};
use orrery_design::grab::{Handle, HandleSpot};
use orrery_design::picture::Spot;
use orrery_design::{pick, picture, Camera, Chart, Highlight, Hit, Motion, Overlays, View};
use renderer::Renderer;
use shapes::Instance;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::time::Instant;

/// The longest step a flight takes in one frame, so that a slow frame does not
/// look like a jump.
const LONGEST_STEP: f64 = 0.05;

/// Everything a frame depends on. The same again needs no new frame.
#[derive(Clone, PartialEq)]
struct Drawn {
    camera: Camera,
    size: DVec2,
    scale: f32,
    /// Counts the changes to the system and to where its bodies are.
    revision: u64,
    marks: Marks,
}

/// What is drawn brighter or on top.
#[derive(Clone, Default, PartialEq)]
pub struct Marks {
    pub selected: BTreeSet<BodyId>,
    /// What the pointer is on.
    pub hovered: Option<Hit>,
    /// The handle that is held.
    pub held: Option<Handle>,
    /// Bodies that are not there yet.
    pub ghosts: Vec<Body>,
    /// The body that would become the parent, and whether it may.
    pub zone: Option<(BodyId, bool)>,
    /// Two bodies whose distance is measured.
    pub measured: Option<(BodyId, BodyId)>,
    /// What the designer laid over the map.
    pub overlays: Overlays,
}

impl Marks {
    /// The selected body, when there is exactly one.
    pub fn only_selected(&self) -> Option<&BodyId> {
        self.selected.first().filter(|_| self.selected.len() == 1)
    }

    fn highlight(&self) -> Highlight<'_> {
        let (hovered, over) = match &self.hovered {
            Some(Hit::Handle(_, handle)) => (None, Some(*handle)),
            Some(hit) => (Some(hit.id()), None),
            None => (None, None),
        };
        Highlight {
            selected: &self.selected,
            hovered,
            handle: self.held.or(over),
            ghosts: &self.ghosts,
            zone: self.zone.as_ref().map(|(id, may)| (id, *may)),
            overlays: self.overlays,
            measured: self.measured.as_ref().map(|(one, other)| (one, other)),
        }
    }
}

pub struct Map {
    system: System,
    chart: Chart,
    /// Nothing until the map's size is known, and for an empty system.
    motion: Option<Motion>,
    pub marks: Marks,
    revision: u64,
    /// Counts changes to the system, but not those of the picture alone.
    edits: u64,
    /// The way from the old distances to the new ones after an edit.
    glide: Option<Glide>,
    pub clock: Clock,
    /// Off: the camera jumps instead of flying.
    pub smooth: bool,
    /// Where the bodies were last drawn.
    spots: Vec<Spot>,
    handles: Vec<HandleSpot>,
    bounds: Bounds<Pixels>,
    renderer: Option<Renderer>,
    letters: Letters,
    shapes: Vec<Instance>,
    drawn: Option<Drawn>,
    last_frame: Option<Instant>,
}

impl Map {
    pub fn new(system: System) -> Self {
        Self {
            chart: Chart::new(&system, 0.0),
            system,
            motion: None,
            marks: Marks::default(),
            revision: 0,
            edits: 0,
            glide: None,
            clock: Clock::default(),
            smooth: true,
            spots: Vec::new(),
            handles: Vec::new(),
            bounds: Bounds::default(),
            renderer: None,
            letters: Letters::default(),
            shapes: Vec::new(),
            drawn: None,
            last_frame: None,
        }
    }

    pub fn chart(&self) -> &Chart {
        &self.chart
    }

    /// Whether a place in the window is on the map.
    pub fn holds(&self, at: Point<Pixels>) -> bool {
        self.bounds.contains(&at)
    }

    pub fn system(&self) -> &System {
        &self.system
    }

    /// Where the camera is going, or is.
    pub fn goal(&self) -> Option<&Camera> {
        self.motion.as_ref().map(Motion::goal)
    }

    /// The map's size in logical pixels.
    pub fn size(&self) -> DVec2 {
        size_of(self.bounds)
    }

    /// A place in the window as one on the map.
    pub fn local(&self, at: Point<Pixels>) -> DVec2 {
        let at = at - self.bounds.origin;
        DVec2::new(f32::from(at.x).into(), f32::from(at.y).into())
    }

    /// Moves the camera.
    pub fn steer(&mut self, steer: impl FnOnce(&mut Motion, &System, &Chart, DVec2)) {
        let size = self.size();
        if let Some(motion) = &mut self.motion {
            motion.smooth = self.smooth;
            steer(motion, &self.system, &self.chart, size);
        }
    }

    /// Flies to where the whole system is in view.
    pub fn show_all(&mut self) {
        self.end_glide();
        self.steer(|motion, system, chart, size| motion.show_all(system, chart, size));
    }

    /// Flies to a body and shows it with everything that goes round it.
    pub fn fly_to(&mut self, id: &BodyId) {
        self.end_glide();
        self.steer(|motion, system, chart, size| motion.fly_to(system, chart, id, size));
    }

    /// The frame on the screen, for turning pixels into places.
    pub fn view(&self) -> Option<View<'_>> {
        let camera = self.motion.as_ref()?.camera();
        Some(View::new(&self.system, &self.chart, camera, self.size()))
    }

    /// What is under a pixel of the map.
    pub fn pick(&self, at: DVec2) -> Option<Hit> {
        let drawn = (self.spots.as_slice(), self.handles.as_slice());
        pick(&self.view()?, drawn, &self.marks.selected, at)
    }

    /// The surface to show, made anew when the graphics card was lost.
    fn renderer(&mut self, window: &mut Window) -> Option<&mut Renderer> {
        let lost = |renderer: &Renderer| renderer.surface.is_device_lost();
        if self.renderer.as_ref().is_none_or(lost) {
            let size = self.size() * f64::from(window.scale_factor());
            self.renderer = Renderer::new(window, (size.x as u32, size.y as u32));
            // The letters were on the lost card.
            self.letters.forget();
            self.drawn = None;
        }
        self.renderer.as_mut()
    }

    /// Called while the window paints. `true` when there is nothing more to
    /// draw: the camera stands still and the picture fits its place.
    fn paint(&mut self, bounds: Bounds<Pixels>, window: &Window) -> bool {
        self.settle(bounds);
        let now = Instant::now();
        let seconds = self
            .last_frame
            .map_or(0.0, |last| (now - last).as_secs_f64());
        let Some(motion) = &mut self.motion else {
            return self.draw_empty(window);
        };
        let step = seconds.min(LONGEST_STEP);
        let flying = motion.advance(step);
        let flying = self.glide_on(step) || flying;
        let flying = self.run_clock(seconds) || flying;
        let Some(motion) = &self.motion else {
            return true;
        };
        self.last_frame = flying.then_some(now);
        let next = Drawn {
            camera: motion.camera().clone(),
            size: size_of(bounds),
            scale: window.scale_factor(),
            revision: self.revision,
            marks: self.marks.clone(),
        };
        if self.drawn.as_ref() == Some(&next) {
            return !flying;
        }
        let done = self.draw(&next, window);
        self.drawn = done.then_some(next);
        done && !flying
    }

    /// Takes the map's new place, and keeps the same part of the system in view.
    fn settle(&mut self, bounds: Bounds<Pixels>) {
        let (before, size) = (self.size(), size_of(bounds));
        self.bounds = bounds;
        match &mut self.motion {
            Some(motion) if before != size => motion.resize(before, size),
            Some(_) => {}
            None => self.motion = Motion::new(&self.system, &self.chart, size),
        }
    }

    fn draw(&mut self, next: &Drawn, window: &Window) -> bool {
        profiling::profile_scope!("Orrery::Map");
        self.letters.prepare(window);
        let view = View::new(&self.system, &self.chart, &next.camera, next.size);
        let letters = &mut self.letters;
        let mut width = |text: &str| f64::from(letters.width(window, text));
        let picture = picture(&view, next.marks.highlight(), &mut width);
        // A full letter texture starts over with only what this frame needs.
        for _ in 0..2 {
            self.shapes.clear();
            let shapes = picture.shapes.iter();
            self.shapes
                .extend(shapes.map(|shape| shapes::instance(shape, next.scale)));
            for name in &picture.names {
                shapes::add_name(&mut self.shapes, &mut self.letters, window, name);
            }
            if !self.letters.full {
                break;
            }
            self.letters.forget();
        }
        self.spots = picture.spots;
        self.handles = picture.handles;
        self.submit(next.size, next.scale)
    }

    /// An empty sky, for a system without bodies.
    fn draw_empty(&mut self, window: &Window) -> bool {
        self.shapes.clear();
        self.spots.clear();
        self.handles.clear();
        self.submit(self.size(), window.scale_factor())
    }

    fn submit(&mut self, size: DVec2, scale: f32) -> bool {
        // Without a graphics card there is nothing to wait for. Showing the map
        // again looks for one.
        let Some(renderer) = &mut self.renderer else {
            return true;
        };
        let wanted = (size * f64::from(scale)).round();
        let drawn = renderer.draw(&self.shapes, &mut self.letters);
        drawn && renderer.surface.size() == (wanted.x as u32, wanted.y as u32)
    }
}

fn size_of(bounds: Bounds<Pixels>) -> DVec2 {
    DVec2::new(
        f32::from(bounds.size.width).into(),
        f32::from(bounds.size.height).into(),
    )
}

/// The element that shows the map.
pub fn element(map: &Rc<RefCell<Map>>, window: &mut Window) -> impl IntoElement {
    let mut borrowed = map.borrow_mut();
    let surface = borrowed
        .renderer(window)
        .map(|renderer| renderer.surface.clone());
    drop(borrowed);
    let map = Rc::clone(map);
    div()
        .absolute()
        .size_full()
        .children(surface.map(|surface| gpui::wgpu_surface(surface).absolute().size_full()))
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    if !map.borrow_mut().paint(bounds, window) {
                        window.request_animation_frame();
                    }
                },
            )
            .absolute()
            .size_full(),
        )
}
