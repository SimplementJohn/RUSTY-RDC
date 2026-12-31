//! The dock at the edge of the main screen or of the session in front: one tile for each open session, and a way to open another. It hides behind a
//! small wave, and comes out when the mouse gets there.
//!
//! It is one window as high as the screen, which only exists where something is drawn: see `win::overlay`.

mod geometry;
mod motion;
mod panel;
#[cfg(test)]
mod tests;

use std::{
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::{prelude::FluentBuilder, *};
use ui_kit::{i18n::tr, theme, tile::Face};
use win::{monitors::Monitor, overlay};

use geometry::{Area, BUTTON, DOCK, GRIP, Geometry, PAD, WINDOW, wave};
pub use geometry::{Place, Side};
use motion::Motion;
use panel::{Menu, Panel};

const SLIDE: Duration = Duration::from_millis(220);
/// Between the mouse leaving and the dock.
const STAY: Duration = Duration::from_millis(450);
/// How often the mouse is looked for while the dock is out: nothing tells when it leaves a window with a shape.
const LOOK: Duration = Duration::from_millis(80);
/// Before the picture of a session shows.
const PATIENCE: Duration = Duration::from_millis(300);
const RIPPLE: Duration = Duration::from_millis(2400);
const BETWEEN_RIPPLES: Duration = Duration::from_secs(8);
/// A press that moves further is a drag.
const DRAG: f32 = 4.;
/// From the dock: further, a tile that is dragged goes to the sessions, not to another place in the dock.
const AWAY: f32 = 24.;

/// An open session.
#[derive(Clone)]
pub struct Item {
    pub id: u64,
    pub name: SharedString,
    pub address: SharedString,
    pub face: Face,
    /// `false` for a computer of a group without a session: a click connects.
    pub open: bool,
    /// `false` while the connection is lost.
    pub connected: bool,
    /// A terminal: nothing in its menu is for Windows.
    pub ssh: bool,
    /// Whether it shares the screen with others. `None` when it cannot.
    pub split: Option<bool>,
}

/// A saved server.
#[derive(Clone)]
pub struct Server {
    pub id: SharedString,
    pub name: SharedString,
    pub face: Face,
}

/// What the remote computer is asked to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Remote {
    TaskManager,
    CtrlAltDel,
    Lock,
    /// 60 pictures a second.
    Smooth,
    Restart,
    ShutDown,
    /// Of a terminal only, as those below.
    Reconnect,
    Files,
    Information,
    Processes,
    Log,
    /// Of the installed packages.
    Update,
}

pub enum DockEvent {
    /// Brings a session to the front, or connects.
    Activate(u64),
    Minimize(u64),
    Close(u64),
    /// Shares the screen with the one that is shown.
    Split(u64),
    /// Leaves the others, without a disconnection.
    Unsplit(u64),
    /// It is dragged out of the dock: [`overlay::mouse`] tells where. `false`: back over the dock.
    Carry(u64, bool),
    /// The user let it go there.
    Drop(u64),
    Remote(u64, Remote),
    /// Every session, in the new order.
    Reorder(Vec<u64>),
    /// To a saved server.
    Connect(SharedString),
    /// The main window.
    OtherComputer,
    /// The user moved it, or pinned it.
    Placed(Place),
    /// Each session in a window of its own, or all of them in one.
    Separate(bool),
    /// The dock at the edge of the session in front, or of the main screen.
    Inside(bool),
    /// To install the new version.
    Restart,
}

/// A small picture of a session, as it was last seen.
pub type Preview = Rc<dyn Fn(u64, &App) -> Option<Arc<RenderImage>>>;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Button {
    Add,
    Pin,
    Inside,
    Separate,
    Update,
}

enum Drag {
    /// `at`: where in the tile. `top`: of the tile, inside the dock.
    /// `away`: from the dock, over the sessions.
    Tile {
        id: u64,
        at: f32,
        top: f32,
        moved: bool,
        away: bool,
    },
    /// Where in the window, in physical pixels.
    Dock { at: (i32, i32), moved: bool },
}

pub struct Dock {
    hwnd: isize,
    items: Vec<Item>,
    active: Option<u64>,
    servers: Vec<Server>,
    /// The version that is ready.
    update: Option<SharedString>,
    place: Place,
    separate: bool,
    inside: bool,
    /// The window of the session in front and its inside, when the dock is in it. Else it is at the edge of the main
    /// screen.
    over: Option<(isize, Monitor)>,
    /// The one or the other.
    monitor: Monitor,
    /// Its window goes along with that of the session.
    stays: bool,
    visible: bool,
    /// The user works elsewhere: it lies on this window, under those that cover it. Else it is above them all.
    lies_on: Option<isize>,
    /// Movements, unless Windows is told not to have any.
    animated: bool,
    /// 0 at rest, 1 when it is out.
    out: Motion,
    /// Of the frame around the active session.
    frame: Motion,
    ripple: Option<Instant>,
    panel: Option<Panel>,
    drag: Option<Drag>,
    preview: Preview,
    /// Pictures to take out of the graphics memory.
    old_previews: Vec<Arc<RenderImage>>,
    /// When the mouse, or a finger, was last seen on it.
    touched: Instant,
    /// The parts of the window that exist.
    shape: Vec<overlay::Area>,
    /// While it is out.
    _mouse: Option<Task<()>>,
    _waiting: Option<Task<()>>,
    _ripples: Task<()>,
}

impl EventEmitter<DockEvent> for Dock {}

impl Dock {
    /// Opens the window, hidden: see [`Dock::set_visible`]. `None` without a screen.
    pub fn open(place: Place, preview: Preview, cx: &mut App) -> Option<Entity<Self>> {
        let monitor = win::monitors::all().first().copied()?;
        let dock = cx.new(|cx| Self::new(place, monitor, preview, cx));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(WINDOW), px(600.)), cx)),
            titlebar: None,
            kind: WindowKind::PopUp,
            window_background: WindowBackgroundAppearance::Transparent,
            show: false,
            focus: false,
            is_movable: false,
            is_resizable: false,
            // It is never the active one, and must slide as smoothly.
            inactive_frame_interval: None,
            ..Default::default()
        };
        let view = dock.clone();
        let opened = cx.open_window(options, move |window, cx| {
            let hwnd = win::window::hwnd(window);
            view.update(cx, |dock, _| dock.hwnd = hwnd);
            view
        });
        let dock_there = dock.downgrade();
        cx.spawn(async move |cx| {
            if let Err(error) = opened.await {
                return log::error!("the dock does not open: {error:#}");
            }
            let Ok(hwnd) = dock_there.update(cx, |dock, _| dock.hwnd) else {
                return;
            };
            overlay::prepare(hwnd);
            _ = dock_there.update(cx, |dock, cx| {
                dock.put(cx);
                if dock.visible {
                    dock.show(cx);
                }
                dock.stack(cx);
            });
        })
        .detach();
        Some(dock)
    }

    fn new(place: Place, monitor: Monitor, preview: Preview, cx: &mut Context<Self>) -> Self {
        Self {
            hwnd: 0,
            items: Vec::new(),
            active: None,
            servers: Vec::new(),
            update: None,
            place,
            separate: false,
            inside: true,
            over: None,
            monitor,
            stays: false,
            visible: false,
            lies_on: None,
            animated: win::window::has_animations(),
            out: Motion::at_rest(0.),
            frame: Motion::at_rest(0.),
            ripple: None,
            panel: None,
            drag: None,
            preview,
            old_previews: Vec::new(),
            touched: Instant::now(),
            shape: Vec::new(),
            _mouse: None,
            _waiting: None,
            _ripples: cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(BETWEEN_RIPPLES).await;
                    let next = this.update(cx, |this, cx| {
                        if this.visible {
                            this.follow_monitor(cx);
                        }
                        this.start_ripple(cx);
                    });
                    if next.is_err() {
                        break;
                    }
                }
            }),
        }
    }

    pub fn set_sessions(&mut self, items: Vec<Item>, active: Option<u64>, cx: &mut Context<Self>) {
        let first = self.items.is_empty();
        self.items = items;
        self.active = active;
        if let Some(panel) = &self.panel
            && let Some(id) = panel.session()
            && !self.items.iter().any(|item| item.id == id)
        {
            self.set_panel(None, cx);
        }
        self.follow_active(first);
        cx.notify();
    }

    pub fn set_servers(&mut self, servers: Vec<Server>, cx: &mut Context<Self>) {
        self.servers = servers;
        cx.notify();
    }

    pub fn set_update(&mut self, version: Option<SharedString>, cx: &mut Context<Self>) {
        self.update = version;
        cx.notify();
    }

    /// What the user chose with the buttons.
    pub fn set_modes(&mut self, separate: bool, inside: bool, cx: &mut Context<Self>) {
        (self.separate, self.inside) = (separate, inside);
        cx.notify();
    }

    /// The window the dock is in, and its inside. `None` for the main screen.
    pub fn set_over(&mut self, over: Option<(isize, Monitor)>, cx: &mut Context<Self>) {
        let window = |over: Option<(isize, Monitor)>| over.map(|(window, _)| window);
        let another = window(self.over) != window(over);
        self.over = over;
        self.stays &= !another;
        self.follow_monitor(cx);
        if another && over.is_some() && !self.stays {
            // Just as large and at the same place as the last one.
            self.put(cx);
        }
    }

    /// Its window, 0 until it is there.
    pub fn hwnd(&self) -> isize {
        self.hwnd
    }

    /// The user moves it, or one of its tiles.
    pub fn is_dragged(&self) -> bool {
        self.drag.is_some()
    }

    /// `None`: above every other window. To call again when another window came to the front.
    pub fn set_lies_on(&mut self, window: Option<isize>, cx: &mut Context<Self>) {
        if window.is_some() {
            // It would draw for as long as the window can be seen.
            self.ripple = None;
        } else if self.lies_on.is_none() {
            return;
        }
        self.lies_on = window;
        self.stack(cx);
    }

    fn stack(&self, cx: &mut Context<Self>) {
        let (hwnd, below) = (self.hwnd, self.lies_on);
        if hwnd != 0 {
            cx.spawn(async move |_, _| match below {
                Some(below) => overlay::put_on(hwnd, below),
                None => overlay::raise(hwnd),
            })
            .detach();
        }
    }

    /// Only while there is a session for it on the screen.
    pub fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        if visible {
            self.follow_monitor(cx);
        }
        if self.visible == visible {
            return;
        }
        self.visible = visible;
        if visible {
            return self.show(cx);
        }
        match self.drag.take() {
            Some(Drag::Dock { .. }) => self.put(cx),
            Some(Drag::Tile { id, away: true, .. }) => cx.emit(DockEvent::Carry(id, false)),
            _ => {}
        }
        self.set_panel(None, cx);
        self.out = Motion::at_rest(0.);
        self._mouse = None;
        let hwnd = self.hwnd;
        cx.spawn(async move |_, _| overlay::set_visible(hwnd, false)).detach();
    }

    /// A screen may have come or gone, or changed its size.
    fn follow_monitor(&mut self, cx: &mut Context<Self>) {
        let wanted = match self.over {
            Some((_, inside)) => Some(inside),
            None => win::monitors::all().first().copied(),
        };
        let Some(monitor) = wanted.filter(|monitor| *monitor != self.monitor) else {
            return;
        };
        let before = std::mem::replace(&mut self.monitor, monitor);
        let moved = Monitor {
            left: monitor.left,
            top: monitor.top,
            ..before
        };
        // Its window went along already, and shows the same.
        if self.stays && moved == monitor {
            return;
        }
        self.put(cx);
        cx.notify();
    }

    fn show(&mut self, cx: &mut Context<Self>) {
        self.animated = win::window::has_animations();
        if self.place.pinned {
            self.out = Motion::at_rest(1.);
            self.watch_mouse(cx);
        }
        self.start_ripple(cx);
        let hwnd = self.hwnd;
        if hwnd != 0 {
            cx.spawn(async move |_, _| overlay::set_visible(hwnd, true)).detach();
        }
        cx.notify();
    }

    fn start_ripple(&mut self, cx: &mut Context<Self>) {
        if self.visible && self.lies_on.is_none() && self.animated && self.out.target() == 0. {
            self.ripple = Some(Instant::now());
            cx.notify();
        }
    }

    fn scale(&self) -> f32 {
        self.monitor.scale as f32 / 100.
    }

    fn geometry(&self) -> Geometry {
        let geometry = Geometry {
            height: self.monitor.height as f32 / self.scale(),
            place: self.place,
            sessions: self.items.len(),
            buttons: self.buttons().len(),
        };
        Geometry {
            height: geometry.height.max(geometry.least()),
            ..geometry
        }
    }

    /// Of the window, in physical pixels.
    fn height(&self) -> i32 {
        (self.geometry().height * self.scale()).round() as i32
    }

    fn buttons(&self) -> Vec<Button> {
        let mut buttons = vec![Button::Add, Button::Pin, Button::Inside, Button::Separate];
        if self.update.is_some() {
            buttons.push(Button::Update);
        }
        buttons
    }

    /// Puts the window at its edge of the screen, or of the session.
    fn put(&mut self, cx: &mut Context<Self>) {
        let (hwnd, monitor) = (self.hwnd, self.monitor);
        if hwnd == 0 {
            return;
        }
        let width = (WINDOW * self.scale()).round() as i32;
        self.stays = self.over.is_some();
        if let Some((host, _)) = self.over {
            let inside = overlay::Inside {
                host,
                right: self.place.side == Side::Right,
                width,
                height: self.height(),
            };
            cx.spawn(async move |_, _| overlay::stay_in(hwnd, inside)).detach();
            return;
        }
        let left = match self.place.side {
            Side::Left => monitor.left,
            Side::Right => monitor.left + monitor.width as i32 - width,
        };
        let area = (left, monitor.top, width, self.height());
        cx.spawn(async move |_, _| overlay::place(hwnd, area)).detach();
    }

    fn slide_time(&self) -> Duration {
        if self.animated { SLIDE } else { Duration::ZERO }
    }

    /// `at_once`: there was none before.
    fn follow_active(&mut self, at_once: bool) {
        let index = self.items.iter().position(|item| Some(item.id) == self.active);
        let Some(index) = index else { return };
        let top = self.geometry().session_top(index);
        let lasts = if at_once { Duration::ZERO } else { self.slide_time() };
        self.frame.go(top, lasts, Instant::now());
    }

    fn come_out(&mut self, cx: &mut Context<Self>) {
        if self.out.target() == 1. || !self.visible {
            return;
        }
        self.ripple = None;
        self.touched = Instant::now();
        self.out.go(1., self.slide_time(), Instant::now());
        self.watch_mouse(cx);
        cx.notify();
    }

    fn go_back(&mut self, cx: &mut Context<Self>) {
        self.set_panel(None, cx);
        self.out.go(0., self.slide_time(), Instant::now());
        self._mouse = None;
        cx.notify();
    }

    /// The mouse in the window, in logical pixels, also when it is elsewhere on the screens.
    fn mouse(&self) -> Option<(f32, f32)> {
        let (x, y) = overlay::mouse()?;
        let left = match self.place.side {
            Side::Left => self.monitor.left as f32,
            Side::Right => (self.monitor.left + self.monitor.width as i32) as f32 - (WINDOW * self.scale()).round(),
        };
        let scale = self.scale();
        Some(((x as f32 - left) / scale, (y - self.monitor.top) as f32 / scale))
    }

    fn watch_mouse(&mut self, cx: &mut Context<Self>) {
        self._mouse = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(LOOK).await;
                let gone = this.update(cx, |this, cx| {
                    if this.drag.is_some() || this.is_near(this.mouse()) {
                        this.touched = Instant::now();
                    }
                    if this.touched.elapsed() < STAY {
                        return;
                    }
                    if this.place.pinned {
                        if this.panel.is_some() {
                            this.set_panel(None, cx);
                        }
                    } else {
                        this.go_back(cx);
                    }
                });
                if gone.is_err() {
                    break;
                }
            }
        }));
    }

    fn is_near(&self, mouse: Option<(f32, f32)>) -> bool {
        let Some((x, y)) = mouse else { return false };
        let geometry = self.geometry();
        let mut dock = geometry.dock().grown(12.);
        // Between the dock and the edge.
        if self.place.side == Side::Left {
            dock.width += dock.left;
            dock.left = 0.;
        } else {
            dock.width = WINDOW - dock.left;
        }
        dock.contains((x, y)) || self.panel_area().is_some_and(|panel| panel.grown(12.).contains((x, y)))
    }

    fn panel_area(&self) -> Option<Area> {
        let panel = self.panel.as_ref()?;
        let geometry = self.geometry();
        let middle = match panel.button() {
            Some(button) => {
                let index = self.buttons().iter().position(|known| *known == button)?;
                geometry.button_top(index) + BUTTON / 2.
            }
            None => {
                let index = self.items.iter().position(|item| Some(item.id) == panel.session())?;
                geometry.session_top(index) + geometry.tile() / 2.
            }
        };
        Some(geometry.panel(middle, panel.height(self.servers.len())))
    }

    fn set_panel(&mut self, panel: Option<Panel>, cx: &mut Context<Self>) {
        self._waiting = None;
        self.touched = Instant::now();
        if let Some(Panel::Preview {
            picture: Some(picture), ..
        }) = std::mem::replace(&mut self.panel, panel)
        {
            self.old_previews.push(picture);
        }
        cx.notify();
    }

    fn hover_session(&mut self, id: u64, cx: &mut Context<Self>) {
        let shown = self.panel.as_ref().and_then(Panel::session) == Some(id);
        if shown || self.drag.is_some() || self.out.target() != 1. {
            return;
        }
        let show = move |this: &mut Self, cx: &mut Context<Self>| {
            let picture = (this.preview.clone())(id, cx);
            this.set_panel(Some(Panel::Preview { id, picture }), cx);
        };
        // At once from one to the next.
        if matches!(self.panel, Some(Panel::Preview { .. })) {
            return show(self, cx);
        }
        if self.panel.as_ref().is_some_and(Panel::is_menu) {
            return;
        }
        self._waiting = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PATIENCE).await;
            _ = this.update(cx, |this, cx| {
                // Without a mouse, such as a finger, it is where it was last.
                let left = this.mouse().is_some_and(|mouse| !this.is_near(Some(mouse)));
                if this.drag.is_none() && !left {
                    show(this, cx);
                }
            });
        }));
    }

    fn hover_button(&mut self, button: Button, cx: &mut Context<Self>) {
        let stays = self
            .panel
            .as_ref()
            .is_some_and(|panel| panel.is_menu() || panel.button() == Some(button));
        if !stays && self.drag.is_none() {
            self.set_panel(Some(Panel::Hint(button)), cx);
        }
    }

    fn press_button(&mut self, button: Button, cx: &mut Context<Self>) {
        match button {
            Button::Add => {
                let open = matches!(self.panel, Some(Panel::Servers));
                self.set_panel((!open).then_some(Panel::Servers), cx);
            }
            Button::Pin => {
                self.place.pinned = !self.place.pinned;
                cx.emit(DockEvent::Placed(self.place));
                cx.notify();
            }
            Button::Inside => {
                self.inside = !self.inside;
                cx.emit(DockEvent::Inside(self.inside));
                cx.notify();
            }
            Button::Separate => {
                self.separate = !self.separate;
                cx.emit(DockEvent::Separate(self.separate));
                cx.notify();
            }
            Button::Update => cx.emit(DockEvent::Restart),
        }
    }

    fn mouse_moved(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        self.touched = Instant::now();
        let (geometry, height) = (self.geometry(), self.height());
        let Some(drag) = &mut self.drag else {
            let here = (event.position.x.as_f32(), event.position.y.as_f32());
            if self.out.target() == 0. && self.geometry().strip().contains(here) {
                self.come_out(cx);
            }
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            // The release went to another program.
            return self.released(cx);
        }
        match drag {
            Drag::Tile {
                id,
                at,
                top,
                moved,
                away,
            } => {
                let id = *id;
                let can_leave = self.items.iter().any(|item| item.id == id && item.split.is_some());
                let dock = geometry.dock();
                let across = event.position.x.as_f32() - (dock.left + DOCK / 2.);
                let leaves = can_leave && across.abs() > DOCK / 2. + AWAY;
                *moved |= leaves;
                if leaves || *away {
                    cx.emit(DockEvent::Carry(id, leaves));
                }
                *away = leaves;
                let wanted = event.position.y.as_f32() - geometry.dock().top - *at;
                *moved |= (wanted - *top).abs() > DRAG;
                if *moved {
                    *top = wanted;
                    self.set_panel(None, cx);
                }
            }
            Drag::Dock { at, moved } => {
                let Some(mouse) = overlay::mouse() else { return };
                let to = (mouse.0 - at.0, mouse.1 - at.1);
                *moved = true;
                let size = ((WINDOW * self.monitor.scale as f32 / 100.).round() as i32, height);
                let hwnd = self.hwnd;
                cx.spawn(async move |_, _| overlay::place(hwnd, (to.0, to.1, size.0, size.1)))
                    .detach();
                self.set_panel(None, cx);
            }
        }
        cx.notify();
    }

    fn released(&mut self, cx: &mut Context<Self>) {
        match self.drag.take() {
            Some(Drag::Tile { id, away: true, .. }) => {
                self.follow_active(false);
                cx.emit(DockEvent::Drop(id));
            }
            Some(Drag::Tile { id, moved: false, .. }) => {
                self.set_panel(None, cx);
                cx.emit(DockEvent::Activate(id));
            }
            Some(Drag::Tile { id, top, .. }) => {
                let to = self.geometry().index_at(top);
                if let Some(from) = self.items.iter().position(|item| item.id == id) {
                    let item = self.items.remove(from);
                    self.items.insert(to, item);
                    cx.emit(DockEvent::Reorder(self.items.iter().map(|item| item.id).collect()));
                }
                self.follow_active(false);
            }
            Some(Drag::Dock { moved: true, .. }) => {
                if let Some((x, y)) = overlay::mouse() {
                    let monitor = self.monitor;
                    let middle = monitor.left + monitor.width as i32 / 2;
                    self.place.side = if x < middle { Side::Left } else { Side::Right };
                    // The grip is at the top of the dock.
                    let half = self.geometry().dock().height / 2.;
                    let height = self.geometry().height;
                    let grip = (y - monitor.top) as f32 / self.scale();
                    self.place.middle = ((grip + half - PAD - GRIP / 2.) / height).clamp(0., 1.);
                    cx.emit(DockEvent::Placed(self.place));
                }
                self.put(cx);
                // It comes out of its new edge.
                self.out = Motion::at_rest(0.);
                self.out.go(1., self.slide_time(), Instant::now());
            }
            Some(Drag::Dock { .. }) | None => {}
        }
        cx.notify();
    }

    /// What exists of the window now.
    fn cut(&mut self, now: Instant, cx: &mut Context<Self>) {
        let geometry = self.geometry();
        let mut areas = Vec::new();
        if self.out.target() == 0. && !self.out.is_moving(now) {
            areas.push(geometry.strip());
        } else {
            // With the way to the edge, for the slide.
            let dock = geometry.dock().grown(2.);
            let (left, right) = match self.place.side {
                Side::Left => (0., dock.left + dock.width),
                Side::Right => (dock.left, WINDOW),
            };
            areas.push(Area {
                left,
                width: right - left,
                ..dock
            });
            areas.extend(self.panel_area().map(|panel| panel.grown(1.)));
        }
        let scale = self.scale();
        let shape: Vec<overlay::Area> = areas
            .into_iter()
            .map(|area| {
                let (left, top) = ((area.left * scale).floor() as i32, (area.top * scale).floor() as i32);
                let (width, height) = ((area.width * scale).ceil() as i32, (area.height * scale).ceil() as i32);
                (left, top, width, height)
            })
            .collect();
        if self.shape != shape && self.hwnd != 0 {
            self.shape.clone_from(&shape);
            let hwnd = self.hwnd;
            cx.spawn(async move |_, _| overlay::set_shape(hwnd, &shape)).detach();
        }
    }

    fn wave(&self, now: Instant) -> impl IntoElement + use<> {
        let area = self.geometry().strip();
        let side = self.place.side;
        let since = self
            .ripple
            .map(|start| now.saturating_duration_since(start).as_secs_f32());
        let part = since.map_or(1., |since| since / RIPPLE.as_secs_f32()).min(1.);
        // It comes and goes softly.
        let strength = (std::f32::consts::PI * part).sin().max(0.);
        let seconds = since.unwrap_or_default();
        let color = theme::dock_accent();
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                const STEPS: usize = 44;
                let edge = match side {
                    Side::Left => bounds.left(),
                    Side::Right => bounds.right(),
                };
                let mut path = PathBuilder::fill();
                path.move_to(point(edge, bounds.top()));
                for step in 0..=STEPS {
                    let along = step as f32 / STEPS as f32;
                    let out = px(wave(along, seconds, strength));
                    let x = if side == Side::Left { edge + out } else { edge - out };
                    path.line_to(point(x, bounds.top() + bounds.size.height * along));
                }
                path.line_to(point(edge, bounds.bottom()));
                path.close();
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            },
        )
        .absolute()
        .left(px(area.left))
        .top(px(area.top))
        .w(px(area.width))
        .h(px(area.height))
    }

    fn sessions(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let geometry = self.geometry();
        let side = geometry.tile();
        let dragged = match self.drag {
            Some(Drag::Tile {
                id,
                top,
                moved: true,
                away: false,
                ..
            }) => Some((id, top, geometry.index_at(top))),
            _ => None,
        };
        let mut others = 0;
        let mut tiles = Vec::with_capacity(self.items.len());
        let mut above = None;
        for (index, item) in self.items.iter().enumerate() {
            let id = item.id;
            let is_dragged = dragged.is_some_and(|(dragged, ..)| dragged == id);
            let top = match dragged {
                Some((_, top, _)) if is_dragged => top,
                // The others make room.
                Some((_, _, to)) => {
                    let place = if others >= to { others + 1 } else { others };
                    others += 1;
                    geometry.session_top(place)
                }
                None => geometry.session_top(index),
            };
            let dot = div()
                .absolute()
                .right(px(-2.))
                .bottom(px(-2.))
                .size(px(11.))
                .rounded_full()
                .border_2()
                .border_color(theme::dock())
                .bg(theme::session_dot(item.connected));
            let (menu, split) = (Menu::of(item), item.split);
            let tile = div()
                .id(("session", id as usize))
                .absolute()
                .left(px((DOCK - side) / 2.))
                .top(px(top))
                .size(px(side))
                .child(item.face.tile(side, window))
                .when(!item.connected, |tile| tile.opacity(if item.open { 0.6 } else { 0.4 }))
                .children(item.open.then_some(dot))
                .on_mouse_move(cx.listener(move |this, _, _, cx| this.hover_session(id, cx)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, _| {
                        let top_now = this.geometry().dock().top + top;
                        this.drag = Some(Drag::Tile {
                            id,
                            at: event.position.y.as_f32() - top_now,
                            top,
                            moved: false,
                            away: false,
                        });
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, _, _, cx| {
                        this.set_panel(Some(Panel::Menu { id, menu, split }), cx);
                    }),
                )
                .into_any_element();
            if is_dragged {
                above = Some(tile);
            } else {
                tiles.push(tile);
            }
        }
        tiles.extend(above);
        tiles
    }

    fn button(&self, index: usize, button: Button, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let on = match button {
            // Lit for what differs from the default: one window, with the dock in it.
            Button::Inside => !self.inside,
            Button::Separate => self.separate,
            _ => false,
        };
        let glyph = match button {
            Button::Add => "\u{e710}".into_any_element(),
            Button::Pin if self.place.pinned => "\u{e77a}".into_any_element(),
            Button::Pin => "\u{e718}".into_any_element(),
            Button::Inside => dock_in_window(on).into_any_element(),
            Button::Separate => two_windows(on).into_any_element(),
            Button::Update => "\u{e777}".into_any_element(),
        };
        let dot = div()
            .absolute()
            .top(px(2.))
            .right(px(2.))
            .size(px(8.))
            .rounded_full()
            .bg(theme::dock_accent());
        div()
            .id(("button", index))
            .absolute()
            .left(px((DOCK - BUTTON) / 2.))
            .top(px(self.geometry().button_top(index)))
            .size(px(BUTTON))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .font_family(ui_kit::fonts::SYMBOLS)
            .text_size(px(13.))
            .text_color(theme::on_dock())
            .when(on, |view| view.bg(theme::dock_hover()))
            .hover(|style| style.bg(theme::dock_hover()))
            .child(glyph)
            .when(button == Button::Update, |view| view.child(dot))
            .on_mouse_move(cx.listener(move |this, _, _, cx| this.hover_button(button, cx)))
            .on_click(cx.listener(move |this, _, _, cx| this.press_button(button, cx)))
    }

    fn dock(&self, now: Instant, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let geometry = self.geometry();
        let area = geometry.dock();
        let hidden = (1. - self.out.value(now)) * (DOCK + 12.);
        let left = match self.place.side {
            Side::Left => area.left - hidden,
            Side::Right => area.left + hidden,
        };
        let side = geometry.tile();
        let frame = self.active.map(|_| {
            div()
                .absolute()
                .left(px((DOCK - side) / 2. - 4.))
                .top(px(self.frame.value(now) - 4.))
                .size(px(side + 8.))
                .rounded(px(side * 0.22 + 4.))
                .border_2()
                .border_color(theme::dock_accent())
        });
        let grip = div()
            .id("grip")
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .h(px(PAD + GRIP - 4.))
            .flex()
            .items_center()
            .justify_center()
            .cursor(CursorStyle::OpenHand)
            .child(div().w(px(18.)).h(px(3.)).rounded_full().bg(theme::faint_on_dock()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, _| {
                    let width = (WINDOW * this.scale()).round() as i32;
                    let left = match this.place.side {
                        Side::Left => this.monitor.left,
                        Side::Right => this.monitor.left + this.monitor.width as i32 - width,
                    };
                    if let Some((x, y)) = overlay::mouse() {
                        this.drag = Some(Drag::Dock {
                            at: (x - left, y - this.monitor.top),
                            moved: false,
                        });
                    }
                }),
            );
        let buttons: Vec<_> = self
            .buttons()
            .into_iter()
            .enumerate()
            .map(|(index, button)| self.button(index, button, cx))
            .collect();
        div()
            .absolute()
            .left(px(left))
            .top(px(area.top))
            .w(px(area.width))
            .h(px(area.height))
            .rounded(px(16.))
            .border_1()
            .border_color(theme::dock_border())
            .bg(theme::dock())
            .child(grip)
            .children(frame)
            .children(self.sessions(window, cx))
            .child(
                div()
                    .absolute()
                    .left(px(PAD + 4.))
                    .right(px(PAD + 4.))
                    .top(px(geometry.separator_top()))
                    .h(px(1.))
                    .bg(theme::dock_border()),
            )
            .children(buttons)
    }
}

impl Render for Dock {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        for old in self.old_previews.drain(..) {
            cx.drop_image(old, Some(window));
        }
        let now = Instant::now();
        if self
            .ripple
            .is_some_and(|start| now.saturating_duration_since(start) >= RIPPLE)
        {
            self.ripple = None;
        }
        if self.out.is_moving(now) || self.frame.is_moving(now) || self.ripple.is_some() {
            window.request_animation_frame();
        }
        self.cut(now, cx);
        let is_out = self.out.target() == 1. || self.out.is_moving(now);
        let (moved, released) = (cx.weak_entity(), cx.weak_entity());
        let mouse = canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        _ = moved.update(cx, |this, cx| this.mouse_moved(event, cx));
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                        _ = released.update(cx, |this, cx| this.released(cx));
                    }
                });
            },
        );
        let mut root = div()
            .relative()
            .size_full()
            .font_family(theme::font())
            .text_color(theme::on_dock())
            .child(mouse.absolute().size_full());
        if is_out {
            root = root.child(self.dock(now, window, cx));
            if let Some(area) = self.panel_area() {
                root = root.children(self.panel_view(area, window, cx));
            }
        } else {
            root = root.child(self.wave(now));
        }
        root
    }
}

/// What draws the two buttons below. No font of both systems has them.
fn drawn(on: bool) -> (Rgba, Div) {
    let color = if on { theme::dock_accent() } else { theme::on_dock() };
    let window = div().absolute().rounded(px(2.)).border_1().border_color(color);
    (color, window)
}

/// A window with the dock at its edge.
fn dock_in_window(on: bool) -> Div {
    let (color, window) = drawn(on);
    let bar = div().absolute().left(px(1.)).top(px(2.)).w(px(3.)).h(px(7.)).bg(color);
    div()
        .relative()
        .w(px(16.))
        .h(px(13.))
        .child(window.size_full().child(bar))
}

fn two_windows(on: bool) -> Div {
    let ((_, behind), (_, front)) = (drawn(on), drawn(on));
    let side = |window: Div| window.w(px(11.)).h(px(9.));
    div()
        .relative()
        .w(px(16.))
        .h(px(13.))
        .child(side(behind).top_0().right_0())
        .child(side(front).bottom_0().left_0().bg(theme::dock()))
}

fn button_hint(button: Button, dock: &Dock) -> String {
    match button {
        Button::Add => tr("Ouvrir une autre session", "Open another session").into(),
        Button::Pin if dock.place.pinned => tr("Masquer automatiquement", "Hide automatically").into(),
        Button::Pin => tr("Garder à l’écran", "Keep on screen").into(),
        Button::Inside if dock.inside => tr("Dock au bord de l’écran", "Dock at the edge of the screen").into(),
        Button::Inside => tr("Dock dans la fenêtre", "Dock in the window").into(),
        Button::Separate if dock.separate => tr("Tout dans une seule fenêtre", "Everything in one window").into(),
        Button::Separate => tr("Fenêtres séparées", "Separate windows").into(),
        Button::Update => tr("Version {} prête : redémarrer", "Version {} is ready: restart")
            .replace("{}", dock.update.as_ref().map_or("", |version| version.as_ref())),
    }
}
