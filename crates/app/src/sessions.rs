//! The open sessions, the dock that leads from one to another, and what later starts of the program ask for.

use std::{
    collections::VecDeque,
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant},
};

use dock::{Dock, DockEvent, Item};
use engine::Failure;
use gpui_kit::*;
use launcher::{Card, Tab, UpdateState};
use rdpfile::{Document, Logo, Protocol, Server, Settings};
use tokio::sync::mpsc;
use ui_kit::{i18n::tr, tile::Face};
use win::{foreground, overlay, single_instance::Receiver, window};

use crate::{
    arguments::Arguments,
    client::{Client, File, answer, cannot_open, read_file, read_file_to_edit},
    connection::{Attempt, Flags},
    demo,
    handle::Handle,
    hover::{Hover, Under},
    shared::{INSIDE, Place as Shared},
    side::Side,
    texts,
};

/// The name of the preference.
const DOCK: &str = "dock";
/// Physical pixels: twice what the dock shows, for a screen at 200 %.
const PREVIEW: (u32, u32) = (448, 252);
/// How often the mouse is looked for: no window tells when it comes over one that is not in front.
const LOOK: Duration = Duration::from_millis(120);

pub(crate) struct Open {
    pub id: u64,
    pub handle: Handle,
    pub host: String,
    pub name: String,
    /// The id of the saved server.
    pub server: Option<String>,
    pub connected: bool,
}

/// A computer of an open group. It keeps its place in the dock without a session.
pub(crate) struct Place {
    pub id: u64,
    pub server: Server,
    pub face: Face,
    pub flags: Flags,
}

#[derive(Default)]
pub(crate) struct Sessions {
    /// In the order of the dock.
    pub open: Vec<Open>,
    pub group: Vec<Place>,
    /// The ids of both, as in the dock.
    order: Vec<u64>,
    /// The place in the group the attempt in progress is for.
    pub attempting: Option<u64>,
    last_id: u64,
    /// The one that was in front last.
    pub active: Option<u64>,
    /// Each session has a window of its own on the screen, instead of one for all.
    pub separate: bool,
    /// The dock is at the edge of the main screen, instead of the session in front.
    pub outside: bool,
    /// The one that has the window of all.
    pub shown: Option<u64>,
    /// Those that share the screen. Never on it together with [`Self::shown`], unless each has its own window.
    pub side: Option<Side>,
    /// Shows where a session lands that the mouse holds. From the first time on.
    pub target: Option<Entity<split::Target>>,
    /// Where that window is, or was last.
    pub place: Option<Shared>,
    /// Messages about sessions that failed. The program waits for them.
    notices: usize,
    /// From the first session on.
    pub dock: Option<Entity<Dock>>,
    front: Option<Front>,
    hover: Hover,
    /// Follows the mouse, from the first session on.
    looking: Option<Task<()>>,
    /// Asked for during another attempt.
    pub waiting: VecDeque<Attempt>,
    /// The user wants the new version once everything is closed.
    restart: bool,
}

/// Tells when another window comes to the front.
struct Front {
    _watch: foreground::Watch,
    _task: Task<()>,
}

/// The command lines of later starts, each with its folder first.
pub struct Starts {
    pub(crate) receiver: Receiver,
    pub(crate) lines: mpsc::UnboundedReceiver<Vec<String>>,
}

pub(crate) fn face(card: &Card) -> Face {
    Face {
        color: card.server.color,
        drawing: match &card.server.logo {
            Logo::Drawn(name) => name.clone().into(),
            Logo::Picture => Face::default().drawing,
        },
        picture: card.picture.clone(),
    }
}

impl Sessions {
    pub fn position(&self, id: u64) -> Option<usize> {
        self.open.iter().position(|open| open.id == id)
    }

    pub fn member(&self, id: u64) -> Option<&Place> {
        self.group.iter().find(|member| member.id == id)
    }

    /// The dock and the keyboard go through the sessions in the same order.
    pub fn sort(&mut self) {
        let Self { open, group, order, .. } = self;
        let ids: Vec<u64> = group
            .iter()
            .map(|member| member.id)
            .chain(open.iter().map(|open| open.id))
            .collect();
        order.retain(|id| ids.contains(id));
        for id in ids {
            if !order.contains(&id) {
                order.push(id);
            }
        }
        open.sort_by_key(|open| order.iter().position(|id| *id == open.id));
    }

    /// Nothing to wait for.
    pub fn are_over(&self) -> bool {
        self.open.is_empty() && self.notices == 0
    }

    pub fn new_id(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }
}

impl Client {
    pub(crate) fn add_session(&mut self, open: Open, cx: &mut Context<Self>) {
        self.open_dock(cx);
        self.sessions.active = Some(open.id);
        if !self.sessions.separate && !open.handle.spans(cx) {
            self.show_alone(open.id);
        }
        self.sessions.open.push(open);
        self.sessions_changed(cx);
    }

    pub(crate) fn sessions_changed(&mut self, cx: &mut Context<Self>) {
        self.sessions.sort();
        self.cover(cx);
        self.show_dock(cx);
    }

    pub(crate) fn set_connected(&mut self, id: u64, connected: bool, cx: &mut Context<Self>) {
        if let Some(index) = self.sessions.position(id) {
            self.sessions.open[index].connected = connected;
            self.show_dock(cx);
        }
    }

    pub(crate) fn session_ended(&mut self, id: u64, failure: Option<Failure>, cx: &mut Context<Self>) {
        let Some(index) = self.sessions.position(id) else {
            return;
        };
        let ended = self.sessions.open.remove(index);
        if self.sessions.hover.session() == Some(id) {
            self.sessions.hover.stop();
        }
        if self.sessions.active == Some(id) {
            self.sessions.active = None;
        }
        if self.sessions.shown == Some(id) {
            self.sessions.shown = None;
        }
        // The others stay on the screen.
        if !self.part_ended(id, cx) {
            self.show_neighbour(index, cx);
        }
        self.sessions_changed(cx);
        if self.sessions.open.is_empty() {
            if self.has_launcher() {
                self.show_launcher(None, cx);
            }
            self.check_again_after_session(cx);
        }
        self.refresh_environment(cx);
        let Some(failure) = failure else {
            log::info!("the session is over");
            return self.after_sessions(cx);
        };
        log::error!("the session failed, {:?}: {}", failure.kind, failure.detail);
        self.sessions.notices += 1;
        let done = answer(cx, |this: &mut Self, _: Option<()>, cx| {
            this.sessions.notices -= 1;
            this.after_sessions(cx);
        });
        dialogs::failure(self.owner(), &ended.host, &failure, done, cx);
    }

    pub(crate) fn after_sessions(&mut self, cx: &mut Context<Self>) {
        if self.sessions.are_over() && !self.working {
            self.sessions.group.clear();
            self.sessions.sort();
        }
        if self.sessions.restart && self.sessions.are_over() && !self.working {
            self.sessions.restart = false;
            return self.restart(cx);
        }
        self.quit_when_done(cx);
    }

    /// Whether a new version has to wait for the open sessions. Then the user decides.
    pub(crate) fn restart_waits(&mut self, cx: &mut Context<Self>) -> bool {
        if self.sessions.open.is_empty() {
            return false;
        }
        let question = tr(
            "Des sessions sont ouvertes. Voulez-vous installer la nouvelle version quand la dernière sera fermée ?",
            "Sessions are open. Do you want to install the new version when the last one is closed?",
        );
        let done = answer(cx, |this: &mut Self, yes: Option<()>, cx| {
            this.sessions.restart = yes.is_some();
            // They may have ended meanwhile.
            this.after_sessions(cx);
        });
        dialogs::confirm(self.owner(), texts::title(), question, done, cx);
        true
    }

    // Which one is in front.

    /// Goes to a session of this server if there is one.
    pub(crate) fn switch_to_server(&mut self, server: &str, cx: &mut Context<Self>) -> bool {
        let open = self.sessions.open.iter();
        let id = open
            .filter(|open| open.server.as_deref() == Some(server))
            .map(|open| open.id)
            .next();
        if let Some(id) = id {
            self.switch_to(id, cx);
        }
        id.is_some()
    }

    pub(crate) fn switch_to(&mut self, id: u64, cx: &mut Context<Self>) {
        let sessions = &self.sessions;
        let from = sessions.active.and_then(|active| sessions.position(active));
        if let Some(to) = sessions.position(id) {
            self.switch(from, to, from.is_none_or(|from| to > from), cx);
        }
    }

    /// As a click on this tile of the dock, from 0.
    pub(crate) fn switch_to_tile(&mut self, tile: usize, cx: &mut Context<Self>) {
        let Some(id) = self.sessions.order.get(tile).copied() else {
            return;
        };
        if self.sessions.position(id).is_none() {
            self.connect_member(id, cx);
        } else if self.sessions.active != Some(id) {
            self.switch_to(id, cx);
        }
    }

    pub(crate) fn switch(&mut self, from: Option<usize>, to: usize, from_below: bool, cx: &mut Context<Self>) {
        let open = &self.sessions.open;
        let other = from.filter(|from| *from != to).map(|from| open[from].handle.clone());
        let handle = open[to].handle.clone();
        let id = open[to].id;
        self.sessions.active = Some(id);
        self.bring(id, &handle, other.as_ref(), from_below, cx);
        self.cover(cx);
        self.show_dock(cx);
    }

    /// The session the dock is in: the one under the mouse while none is in front.
    pub(crate) fn with_dock(&self, cx: &App) -> Option<&Open> {
        let sessions = &self.sessions;
        let find = |id: Option<u64>| Some(&sessions.open[sessions.position(id?)?]);
        // One that opened or took over while the user worked elsewhere was never in front.
        let active = || find(sessions.active).filter(|open| !self.is_hidden(open, cx));
        find(sessions.hover.session())
            .or_else(active)
            .or_else(|| find(sessions.shown))
            .or_else(|| {
                let side = sessions.side.as_ref().filter(|side| side.shown)?;
                find(side.view.read(cx).layout().ids().first().copied())
            })
    }

    /// Another window came to the front, of this program or of another one.
    pub(crate) fn front_changed(&mut self, cx: &mut Context<Self>) {
        let front = foreground::window();
        // Between two windows.
        if front == 0 {
            return;
        }
        let mut open = self.sessions.open.iter();
        if let Some(open) = open.find(|open| open.handle.windows(cx).contains(&front)) {
            self.sessions.active = Some(open.id);
            foreground::follow(open.handle.hwnd());
        } else if self.side_window(cx) == Some(front) {
            self.pass_keyboard(cx);
        }
        self.light_side(cx);
        self.look_for_mouse(cx);
        self.remember_place(cx);
        self.cover(cx);
        self.show_dock(cx);
    }

    /// Returns whether the mouse came over a session that is not in front, or left it.
    fn look_for_mouse(&mut self, cx: &App) -> bool {
        let front = foreground::window();
        let windows: Vec<_> = self
            .sessions
            .open
            .iter()
            .map(|open| (open.id, open.handle.windows(cx)))
            .collect();
        // At the edge of the screen it is always there.
        let is_front = windows.iter().any(|(_, windows)| windows.contains(&front));
        if self.sessions.outside || is_front || self.side_window(cx) == Some(front) {
            return self.sessions.hover.stop();
        }
        let dock = self.sessions.dock.as_ref().map(|dock| dock.read(cx));
        let (dock, dragged) = dock.map_or((0, false), |dock| (dock.hwnd(), dock.is_dragged()));
        let ours: Vec<_> = windows.iter().flat_map(|(_, windows)| windows).copied().collect();
        let under = match foreground::under_mouse(&[ours, vec![dock]].concat()) {
            _ if dragged => Under::Dock,
            Some(under) if under == dock => Under::Dock,
            Some(under) => {
                let session = windows.iter().find(|(_, windows)| windows.contains(&under));
                session.map_or(Under::Elsewhere, |(id, _)| Under::Session(*id))
            }
            None => Under::Elsewhere,
        };
        self.sessions.hover.follow(under, Instant::now())
    }

    /// A session without a window on the screen, or behind the one that fills its screen, draws nothing.
    pub(crate) fn cover(&self, cx: &mut Context<Self>) {
        let open = &self.sessions.open;
        let active = open.iter().find(|open| Some(open.id) == self.sessions.active);
        let filled = active
            .filter(|active| !foreground::is_minimized(active.handle.hwnd()))
            .and_then(|active| active.handle.only_monitor(cx));
        for open in open {
            let covered =
                filled.is_some() && Some(open.id) != self.sessions.active && open.handle.only_monitor(cx) == filled;
            open.handle.set_covered(covered || self.is_hidden(open, cx), cx);
        }
    }

    // The dock.

    fn open_dock(&mut self, cx: &mut Context<Self>) {
        if self.sessions.dock.is_some() {
            return;
        }
        self.read_modes();
        let place = self.store.as_ref().and_then(|store| store.preference(DOCK));
        let place = place.map_or_else(dock::Place::default, |place| dock::Place::from_text(&place));
        self.sessions.dock = self.new_dock(place, cx);

        let (sender, mut changes) = mpsc::unbounded_channel();
        let moves = sender.clone();
        // `None`: another window is in front.
        let watch = foreground::watch(move || _ = sender.send(None), move |hwnd| _ = moves.send(Some(hwnd)));
        let task = cx.spawn(async move |this, cx| {
            while let Some(first) = changes.recv().await {
                // A window that is dragged tells it many times.
                let mut all = vec![first];
                while let Ok(change) = changes.try_recv() {
                    if !all.contains(&change) {
                        all.push(change);
                    }
                }
                let told = this.update(cx, |this, cx| {
                    for change in all {
                        match change {
                            Some(hwnd) => this.window_moved(hwnd, cx),
                            None => this.front_changed(cx),
                        }
                    }
                });
                if told.is_err() {
                    break;
                }
            }
        });
        self.sessions.front = watch.map(|watch| Front {
            _watch: watch,
            _task: task,
        });
        self.sessions.looking = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(LOOK).await;
                let looked = this.update(cx, |this, cx| {
                    if !this.sessions.open.is_empty() && this.look_for_mouse(cx) {
                        this.show_dock(cx);
                    }
                });
                if looked.is_err() {
                    break;
                }
            }
        }));
    }

    fn new_dock(&self, place: dock::Place, cx: &mut Context<Self>) -> Option<Entity<Dock>> {
        let this = cx.weak_entity();
        let preview = Rc::new(move |id, cx: &App| {
            let this = this.upgrade()?;
            let sessions = &this.read(cx).sessions;
            sessions.open[sessions.position(id)?].handle.preview(PREVIEW, cx)
        });
        let dock = Dock::open(place, preview, cx)?;
        cx.subscribe(&dock, |this, _, event, cx| this.dock_event(event, cx))
            .detach();
        Some(dock)
    }

    pub(crate) fn show_dock(&self, cx: &mut Context<Self>) {
        for open in &self.sessions.open {
            open.handle.set_tiles(self.sessions.order.len(), cx);
        }
        let Some(dock) = &self.sessions.dock else { return };
        if self.arguments.demo.is_some() {
            return;
        }
        let item = |id: &u64| {
            if let Some(index) = self.sessions.position(*id) {
                let open = &self.sessions.open[index];
                return Some(Item {
                    id: open.id,
                    name: open.name.clone().into(),
                    address: open.host.clone().into(),
                    face: self.face_of(Some(open.id), open.server.as_deref()).unwrap_or_default(),
                    open: true,
                    connected: open.connected,
                    ssh: open.handle.is_ssh(),
                    split: self.split_state(open, cx),
                });
            }
            let member = self.sessions.member(*id)?;
            Some(Item {
                id: member.id,
                name: member.server.title().to_owned().into(),
                address: member.server.shown_address().to_owned().into(),
                face: member.face.clone(),
                open: false,
                connected: false,
                ssh: member.server.protocol.is_ssh(),
                split: None,
            })
        };
        let items = self.sessions.order.iter().filter_map(item).collect();
        let servers = self.cards.iter().map(dock_server).collect();
        let update = match &self.updates.state {
            UpdateState::Ready(version) => Some(version.clone()),
            _ => None,
        };
        let with_dock = self.with_dock(cx);
        let active = with_dock.map(|open| open.id);
        let over = self.inside_of_active(cx);
        let front = foreground::window();
        let mut open = self.sessions.open.iter();
        let is_front = open.any(|open| open.handle.windows(cx).contains(&front)) || self.side_window(cx) == Some(front);
        let visible = if self.sessions.open.is_empty() {
            Some(false)
        } else if self.sessions.outside {
            // Also over other programs: it is the way back to the sessions.
            Some(true)
        } else if self.sessions.hover.session().is_some() {
            Some(true)
        } else {
            // It stays in a window that can be seen, but would be in the way of a film in full screen.
            let in_window = |open: &Open| {
                let side = self.sessions.side.as_ref().filter(|_| self.is_part(open.id, cx));
                let filled = side.is_some_and(|side| side.view.read(cx).is_fullscreen());
                !filled && open.handle.only_monitor(cx).is_none() && !open.handle.spans(cx)
            };
            let stays = overlay::CAN_BE_COVERED && over.is_some() && with_dock.is_some_and(in_window);
            // 0 between two windows: nothing changes for that.
            (front != 0).then_some(is_front || stays)
        };
        let lies_on = with_dock.filter(|_| !is_front && !self.sessions.outside);
        // Of those in one window, the one that was used last is above the others.
        let above = |open: &Open| {
            let last = self
                .sessions
                .active
                .filter(|id| self.is_part(open.id, cx) && self.is_part(*id, cx));
            let last = last.and_then(|id| self.sessions.position(id));
            last.map_or(open.handle.hwnd(), |index| self.sessions.open[index].handle.hwnd())
        };
        let lies_on = lies_on.map(above);
        let (separate, inside) = (self.sessions.separate, !self.sessions.outside);
        dock.update(cx, |dock, cx| {
            dock.set_sessions(items, active, cx);
            dock.set_servers(servers, cx);
            dock.set_update(update, cx);
            dock.set_modes(separate, inside, cx);
            // Minimized, it has no place, and the dock does not show.
            if over.is_some() || !inside {
                dock.set_over(over, cx);
            }
            if let Some(visible) = visible {
                dock.set_visible(visible, cx);
            }
            if front != 0 {
                dock.set_lies_on(lies_on, cx);
            }
        });
    }

    /// As the group shows it, else as its card does.
    pub(crate) fn face_of(&self, member: Option<u64>, server: Option<&str>) -> Option<Face> {
        let member = member.and_then(|id| self.sessions.member(id));
        let card = server.and_then(|id| self.cards.iter().find(|card| card.server.id == id));
        member.map(|member| member.face.clone()).or_else(|| card.map(face))
    }

    /// `--demo:dock`.
    pub(crate) fn show_demo_dock(&mut self, cx: &mut Context<Self>) {
        let place = dock::Place {
            pinned: true,
            ..dock::Place::default()
        };
        self.sessions.dock = self.new_dock(place, cx);
        self.fill_demo_dock(1, cx);
    }

    fn fill_demo_dock(&self, active: u64, cx: &mut Context<Self>) {
        let Some(dock) = &self.sessions.dock else { return };
        let items = demo::sessions(&self.cards);
        let servers = self.cards.iter().map(dock_server).collect();
        dock.update(cx, |dock, cx| {
            dock.set_sessions(items, Some(active), cx);
            dock.set_servers(servers, cx);
            dock.set_update(Some("9.9.9".into()), cx);
            dock.set_modes(false, true, cx);
            dock.set_visible(true, cx);
        });
    }

    fn dock_event(&mut self, event: &DockEvent, cx: &mut Context<Self>) {
        if self.arguments.demo.is_some() {
            return match event {
                DockEvent::Activate(id) => self.fill_demo_dock(*id, cx),
                DockEvent::Carry(..)
                | DockEvent::Drop(_)
                | DockEvent::Reorder(_)
                | DockEvent::Placed(_)
                | DockEvent::Separate(_)
                | DockEvent::Inside(_) => {}
                _ => self.tell(texts::demo(), cx),
            };
        }
        let handle = |id: &u64| {
            let index = self.sessions.position(*id)?;
            Some(self.sessions.open[index].handle.clone())
        };
        match event {
            DockEvent::Activate(id) if self.sessions.position(*id).is_none() => self.connect_member(*id, cx),
            DockEvent::Activate(id) => self.switch_to(*id, cx),
            DockEvent::Minimize(_) if !self.sessions.separate && self.is_side_shown() => {
                let side = self.side_window(cx);
                cx.spawn(async move |_, _| side.map(window::minimize)).detach();
            }
            DockEvent::Minimize(id) if self.sessions.separate && self.is_part(*id, cx) => {
                let side = self.side_window(cx);
                cx.spawn(async move |_, _| side.map(window::minimize)).detach();
            }
            DockEvent::Minimize(id) => {
                // They share one window.
                let hidden = self.sessions.position(*id).map(|index| &self.sessions.open[index]);
                let hidden = hidden.is_some_and(|open| self.is_hidden(open, cx));
                let id = self.sessions.shown.filter(|_| hidden).unwrap_or(*id);
                _ = handle(&id).map(|handle| handle.minimize(cx));
            }
            DockEvent::Close(id) if self.sessions.position(*id).is_none() => self.leave_group(*id, cx),
            // Its end comes back here.
            DockEvent::Close(id) => _ = handle(id).map(|handle| cx.defer(move |cx| handle.close(cx))),
            DockEvent::Split(id) => self.split_with(*id, cx),
            DockEvent::Unsplit(id) => self.unsplit(*id, cx),
            DockEvent::Carry(id, on) => self.carry(*id, *on, cx),
            DockEvent::Drop(id) => self.drop_carried(*id, cx),
            DockEvent::Remote(id, action) => self.ask_remote(*id, *action, cx),
            DockEvent::Reorder(ids) => {
                self.sessions.order.clone_from(ids);
                self.sessions.sort();
                self.show_dock(cx);
            }
            DockEvent::Connect(id) => self.connect_server(id, cx),
            DockEvent::OtherComputer => self.show_launcher(Some(Tab::Servers), cx),
            DockEvent::Placed(place) => {
                if let Some(store) = &self.store
                    && let Err(error) = store.set_preference(DOCK, &place.to_text())
                {
                    log::warn!("the place of the dock is not saved: {error}");
                }
            }
            DockEvent::Separate(on) => self.set_separate(*on, cx),
            DockEvent::Inside(on) => {
                self.sessions.outside = !on;
                self.save_mode(INSIDE, *on);
                self.show_dock(cx);
            }
            DockEvent::Restart => self.restart(cx),
        }
    }

    // Later starts of the program.

    pub(crate) fn follow_starts(&mut self, starts: Starts, cx: &mut Context<Self>) {
        let Starts { receiver, mut lines } = starts;
        self.receiver = Some(receiver);
        cx.spawn(async move |this, cx| {
            while let Some(line) = lines.recv().await {
                if this.update(cx, |this, cx| this.start_again(line, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn start_again(&mut self, line: Vec<String>, cx: &mut Context<Self>) {
        let mut line = line.into_iter();
        let folder = PathBuf::from(line.next().unwrap_or_default());
        // The other program has checked it already.
        let Ok(mut arguments) = Arguments::parse(line) else {
            return;
        };
        log::info!("the program is started again");
        let Some(path) = arguments.file.take().map(|file| folder.join(file)) else {
            return self.begin(&arguments, cx);
        };
        // The file may be on a server that does not answer, and sessions are open.
        let read = cx.background_executor().spawn({
            let path = path.clone();
            let edit = arguments.edit;
            async move {
                if edit {
                    read_file_to_edit(&path)
                } else {
                    read_file(&path)
                }
            }
        });
        cx.spawn(async move |this, cx| {
            let read = read.await;
            _ = this.update(cx, |this, cx| match read {
                Ok(File::Group(group)) if arguments.edit => {
                    this.open_in_servers(group, path, cx);
                    this.show_launcher(Some(Tab::Servers), cx);
                }
                Ok(File::Group(group)) => this.ask_about_group(group, Flags::of(&arguments), cx),
                Ok(File::One(document)) if arguments.edit => {
                    this.show_file(document, path, cx);
                    this.show_launcher(Some(Tab::General), cx);
                }
                Ok(File::One(document)) => this.ask_about_file(document, &arguments, cx),
                Err(error) => this.tell(&cannot_open(&error), cx),
            });
        })
        .detach();
    }

    /// What a command line without a file asks for, while the program runs.
    fn begin(&mut self, arguments: &Arguments, cx: &mut Context<Self>) {
        if arguments.server.is_some() {
            // Not the tabs: they may show the file of somebody else, with its gateway.
            let mut document = self.store.as_ref().and_then(|store| store.load().ok());
            let settings = self.settings_for(document.get_or_insert_default(), arguments);
            let mut document = document.unwrap_or_default();
            settings.apply_to(&mut document);
            let attempt = Attempt {
                protocol: Protocol::Rdp,
                settings,
                document,
                server: None,
                member: None,
                from_file: false,
                flags: Flags::of(arguments),
            };
            return self.connect_when_free(attempt, cx);
        }
        // For what the user starts from there. A plain start does not take `/public` away.
        let flags = Flags::of(arguments);
        if flags != Flags::default() {
            self.flags = flags;
        }
        self.show_launcher(None, cx);
    }

    /// Whoever made the file chose where it connects, and what of this computer it shares.
    pub(crate) fn ask_about_file(&mut self, document: Document, arguments: &Arguments, cx: &mut Context<Self>) {
        let attempt = Attempt {
            protocol: Protocol::Rdp,
            settings: self.settings_for(&document, arguments),
            document,
            server: None,
            member: None,
            from_file: true,
            flags: Flags::of(arguments),
        };
        let Some(asked) = self.start_asking(File::One(attempt.document.clone()), cx) else {
            return;
        };
        let text = texts::unknown_file(&attempt.settings);
        let done = answer(cx, move |this: &mut Self, yes: Option<()>, cx| {
            this.asking.retain(|file| *file != asked);
            if yes.is_some() {
                this.connect_when_free(attempt, cx);
            }
        });
        dialogs::confirm(0, texts::title(), &text, done, cx);
    }
}

fn dock_server(card: &Card) -> dock::Server {
    let name = if card.server.title().is_empty() {
        Settings::from_document(&card.server.document).address
    } else {
        card.server.title().to_owned()
    };
    dock::Server {
        id: card.server.id.clone().into(),
        name: name.into(),
        face: face(card),
    }
}

#[cfg(test)]
mod tests {
    // Not everything: GPUI has a `test` macro of its own.
    use gpui_kit::{AppContext, TestAppContext};

    use rdpfile::Value;

    use super::{Arguments, Client, Flags};

    #[gpui_kit::test]
    fn a_later_start_waits_for_the_attempt_in_progress(cx: &mut TestAppContext) {
        ui_kit::i18n::set_french(false);
        let client = cx.new(|_| Client::new(Arguments::default(), None));
        client.update(cx, |client, cx| {
            client.working = true;
            let line = |server: &str| vec!["C:\\".into(), format!("/v:{server}"), "/f".into()];
            client.start_again(line("a.example"), cx);
            client.start_again(line("b.example"), cx);
            let asked = client.sessions.waiting.iter().map(|attempt| &attempt.settings);
            let asked: Vec<_> = asked.map(|settings| settings.address.as_str()).collect();
            assert_eq!(asked, ["a.example", "b.example"]);
            // It stays what it was for the main window.
            assert!(client.arguments.server.is_none());
        });
    }

    #[gpui_kit::test]
    fn a_later_start_takes_nothing_from_the_tabs(cx: &mut TestAppContext) {
        ui_kit::i18n::set_french(false);
        let client = cx.new(|_| Client::new(Arguments::default(), None));
        client.update(cx, |client, cx| {
            client.working = true;
            // The file of somebody else is open.
            client
                .document
                .set("gatewayhostname", Value::Str("gateway.example".into()));
            client.start_again(vec![String::new(), "/v:a.example".into(), "/admin".into()], cx);
            let attempt = &client.sessions.waiting[0];
            assert_eq!(attempt.settings.gateway.host, "");
            assert!(attempt.flags == Flags::of(&Arguments::parse(["/admin".into()]).unwrap()));
            assert!(client.flags == Flags::default(), "only for that connection");
        });
    }

    #[gpui_kit::test]
    fn a_file_of_a_later_start_is_in_its_folder_and_asks_first(cx: &mut TestAppContext) {
        ui_kit::i18n::set_french(false);
        cx.update(gpui_kit::init);
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("a.rdp"), "full address:s:srv.example\r\n").unwrap();
        let client = cx.new(|_| Client::new(Arguments::default(), None));
        let line = |more: &[&str]| {
            let folder = folder.path().to_string_lossy().into_owned();
            let more = more.iter().map(|argument| (*argument).to_owned());
            std::iter::once(folder).chain(more).collect::<Vec<_>>()
        };
        client.update(cx, |client, cx| client.start_again(line(&["a.rdp"]), cx));
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 1, "the question");
        client.update(cx, |client, cx| {
            assert!(!client.working && client.sessions.waiting.is_empty());
            client.start_again(line(&["a.rdp", "/edit"]), cx);
        });
        cx.run_until_parked();
        client.update(cx, |client, _| {
            assert_eq!(client.file, Some(folder.path().join("a.rdp")));
            assert_eq!(client.document.str("full address"), Some("srv.example"));
        });
    }

    #[gpui_kit::test]
    fn configuring_a_file_shows_its_servers_in_the_main_window(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("a.rrdp"), "full address:s:srv.example\r\n").unwrap();
        let client = cx.new(|_| Client::new(Arguments::default(), None));
        let line = ["a.rrdp", "/edit"].map(str::to_owned);
        let line = std::iter::once(folder.path().to_string_lossy().into_owned()).chain(line);
        client.update(cx, |client, cx| client.start_again(line.collect(), cx));
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 1, "no dialog beside it");
        client.update(cx, |client, _| {
            let (cards, file) = client.shown_servers();
            assert_eq!(cards[0].server.address(), "srv.example");
            assert_eq!(file.as_deref(), Some("a.rrdp"));
        });
    }
}
