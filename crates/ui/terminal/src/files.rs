//! Ctrl+Shift+E: the files of the server, beside the text. They go there by a drop or a dialog, and come to the
//! Downloads folder.

use std::{collections::BTreeSet, collections::VecDeque, path::PathBuf};

use gpui_kit::{prelude::FluentBuilder, *};
use ssh::{Entry, FileError, FileErrorKind, Files, Progress, RemotePath, Stop};
use ui_kit::{
    fonts,
    i18n::{decimal, tr},
    theme,
    widgets::{self, Scrolled, button, hint_view, pressable, progress_bar, scroll_bar, scroll_bar_width},
};

use crate::{Link, view::View};

/// The width of the panel, and the most it takes of a narrow window.
const WIDTH: f32 = 310.;
const SHARE: f32 = 0.6;
const ROW: f32 = 24.;

pub struct Browser {
    /// Hidden, a transfer goes on.
    shown: bool,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
    /// `None` until the server opened them, and after the connection was lost.
    files: Option<Files>,
    /// The folder that is shown.
    path: RemotePath,
    entries: Vec<Entry>,
    chosen: BTreeSet<usize>,
    /// Where the keyboard is.
    at: usize,
    /// Where a choice with Shift starts.
    from: usize,
    /// Why the last folder did not open.
    trouble: Option<String>,
    opening: Option<Task<()>>,
    /// One after the other.
    jobs: VecDeque<Job>,
    state: State,
    /// Dropping it stops the transfer.
    work: Option<Task<()>>,
    /// Taken when the user cancels: the transfer then cleans up behind it.
    stop: Option<Stop>,
}

#[derive(Clone)]
enum Job {
    /// `None`: where the user arrives.
    Send {
        paths: Vec<PathBuf>,
        folder: Option<RemotePath>,
        replace: bool,
    },
    Fetch(Vec<RemotePath>),
}

enum State {
    Idle,
    Working {
        sends: bool,
        name: String,
        done: u64,
        total: u64,
    },
    /// Some names are taken there.
    Asking(Job, Vec<String>),
    /// `place`: a folder of this computer to open.
    Ended {
        text: String,
        place: Option<PathBuf>,
    },
}

impl State {
    fn say(text: impl Into<String>) -> Self {
        Self::Ended {
            text: text.into(),
            place: None,
        }
    }
}

fn why(error: &FileError) -> String {
    match error.kind {
        FileErrorKind::NotOffered => tr(
            "Ce serveur ne propose pas de transfert de fichiers (SFTP).",
            "This server does not offer file transfer (SFTP).",
        )
        .into(),
        FileErrorKind::Denied => tr("Accès refusé par le serveur.", "The server denies access.").into(),
        FileErrorKind::Missing => tr("Introuvable sur le serveur.", "Not found on the server.").into(),
        FileErrorKind::Lost => tr("La connexion est perdue.", "The connection is lost.").into(),
        FileErrorKind::Local | FileErrorKind::Other => error.detail.clone(),
    }
}

/// Three digits at most.
fn size_text(bytes: u64) -> String {
    let units = [
        tr("o", "B"),
        tr("ko", "kB"),
        tr("Mo", "MB"),
        tr("Go", "GB"),
        tr("To", "TB"),
    ];
    let (mut size, mut unit) = (bytes as f64, 0);
    while size >= 999.5 && unit + 1 < units.len() {
        size /= 1000.;
        unit += 1;
    }
    let digits = usize::from(unit > 0 && size < 9.95);
    format!("{} {}", decimal(format!("{size:.digits$}")), units[unit])
}

impl View {
    /// What the panel takes from the text.
    pub fn side(&self, window: Pixels) -> Pixels {
        match &self.browser {
            Some(browser) if browser.shown => theme::dp(WIDTH).min(window * SHARE),
            _ => px(0.),
        }
    }

    pub fn toggle_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.browser.as_ref().is_some_and(|browser| browser.shown) {
            return self.close_files(window, cx);
        }
        self.open_files(cx);
        if let Some(browser) = &self.browser {
            browser.focus.focus(window, cx);
        }
    }

    pub fn open_files(&mut self, cx: &mut Context<Self>) {
        if let Some(browser) = &mut self.browser {
            browser.shown = true;
            return cx.notify();
        }
        self.browser = Some(Browser {
            shown: true,
            focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            files: None,
            path: RemotePath::home(),
            entries: Vec::new(),
            chosen: BTreeSet::new(),
            at: 0,
            from: 0,
            trouble: None,
            opening: None,
            jobs: VecDeque::new(),
            state: State::Idle,
            work: None,
            stop: None,
        });
        self.go(RemotePath::home(), None, cx);
    }

    fn close_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        if let Some(browser) = &mut self.browser {
            browser.shown = false;
            let busy = browser.work.is_some() || !browser.jobs.is_empty() || matches!(browser.state, State::Asking(..));
            if !busy {
                self.browser = None;
            }
        }
        cx.notify();
    }

    /// The connection came or went.
    pub fn files_linked(&mut self, cx: &mut Context<Self>) {
        let connected = matches!(self.link, Link::Connected);
        let Some(browser) = &mut self.browser else { return };
        browser.files = None;
        browser.opening = None;
        if connected {
            let path = browser.path.clone();
            self.go(path, None, cx);
        }
    }

    /// Opens a folder there, and asks the server for its files first when needed. `choose`: selected once it is open.
    fn go(&mut self, path: RemotePath, choose: Option<RemotePath>, cx: &mut Context<Self>) {
        let open = self.options.files.clone();
        let Some(browser) = &mut self.browser else { return };
        let files = browser.files.clone();
        let opening = if files.is_none() { open(cx) } else { None };
        browser.opening = Some(cx.spawn(async move |this, cx| {
            let files = match (files, opening) {
                (Some(files), _) => Ok(files),
                (None, Some(opening)) => opening.await,
                (None, None) => Err(FileError {
                    kind: FileErrorKind::Lost,
                    detail: String::new(),
                }),
            };
            let listed = match &files {
                Ok(files) => files.list(&path).await,
                Err(error) => Err(error.clone()),
            };
            _ = this.update(cx, |view, cx| {
                let Some(browser) = &mut view.browser else { return };
                browser.opening = None;
                browser.files = files.ok();
                match listed {
                    Ok(folder) => {
                        // The same folder again: what the user chose stays, by name.
                        let same = browser.path == folder.path;
                        let kept = choose.into_iter().chain(
                            (browser.chosen.iter().filter(|_| same))
                                .filter_map(|index| Some(browser.entries.get(*index)?.path.clone())),
                        );
                        let kept: BTreeSet<_> = kept
                            .filter_map(|path| folder.entries.iter().position(|entry| entry.path == path))
                            .collect();
                        browser.at = kept.first().copied().unwrap_or(0);
                        browser.from = browser.at;
                        browser.chosen = kept;
                        browser.path = folder.path;
                        browser.entries = folder.entries;
                        browser.trouble = None;
                        if !same {
                            browser.scroll.scroll_to_item(browser.at, ScrollStrategy::Center);
                        }
                    }
                    Err(error) => {
                        log::warn!("a folder of the server does not open: {:?}", error.kind);
                        browser.trouble = Some(why(&error));
                        if error.kind == FileErrorKind::Lost {
                            browser.files = None;
                        }
                    }
                }
                if browser.files.is_none() {
                    // They would start much later, when nobody expects them any more.
                    browser.jobs.clear();
                }
                view.next_job(cx);
                cx.notify();
            });
        }));
        cx.notify();
    }

    // Transfers.

    /// `folder`: there. `None` for the one that is shown.
    pub fn send_files(&mut self, paths: Vec<PathBuf>, folder: Option<RemotePath>, cx: &mut Context<Self>) {
        if paths.is_empty() || !matches!(self.link, Link::Connected) {
            return;
        }
        self.open_files(cx);
        let Some(browser) = &mut self.browser else { return };
        let folder = folder.or_else(|| browser.files.is_some().then(|| browser.path.clone()));
        let replace = false;
        browser.jobs.push_back(Job::Send { paths, folder, replace });
        if browser.files.is_none() && browser.opening.is_none() {
            // It did not open before: once more.
            let path = browser.path.clone();
            self.go(path, None, cx);
        }
        self.next_job(cx);
    }

    fn choose_files(&mut self, cx: &mut Context<Self>) {
        let owner = self.hwnd();
        // Where the user clicked, whatever is shown meanwhile.
        let folder = self.browser.as_ref().map(|browser| browser.path.clone());
        cx.spawn(async move |this, cx| {
            let title = tr("Envoyer des fichiers", "Send files");
            match win::dialogs::open_files(owner, title).await {
                Ok(paths) => _ = this.update(cx, |view, cx| view.send_files(paths, folder, cx)),
                Err(error) => log::warn!("the file dialog does not open: {error}"),
            }
        })
        .detach();
    }

    fn fetch_chosen(&mut self, cx: &mut Context<Self>) {
        let Some(browser) = &mut self.browser else { return };
        let chosen = browser.chosen.iter().filter_map(|index| browser.entries.get(*index));
        let paths: Vec<_> = chosen.map(|entry| entry.path.clone()).collect();
        if !paths.is_empty() && browser.files.is_some() {
            browser.jobs.push_back(Job::Fetch(paths));
            self.next_job(cx);
        }
    }

    fn next_job(&mut self, cx: &mut Context<Self>) {
        let downloads = self.options.downloads.clone();
        let Some(browser) = &mut self.browser else { return };
        if browser.work.is_some() || matches!(browser.state, State::Asking(..)) {
            return;
        }
        let Some(files) = browser.files.clone() else { return };
        let Some(job) = browser.jobs.pop_front() else { return };
        cx.notify();
        let (mut transfer, sends) = match job.clone() {
            Job::Send { paths, folder, replace } => {
                let folder = folder.unwrap_or_else(RemotePath::home);
                (files.send(paths, folder, replace), true)
            }
            Job::Fetch(paths) => {
                let Some(folder) = downloads() else {
                    let text = tr(
                        "Le dossier Téléchargements est introuvable.",
                        "The Downloads folder cannot be found.",
                    );
                    browser.state = State::say(text);
                    return;
                };
                (files.fetch(paths, folder), false)
            }
        };
        browser.state = State::Working {
            sends,
            name: String::new(),
            done: 0,
            total: 0,
        };
        browser.stop = Some(transfer.stop());
        browser.work = Some(cx.spawn(async move |this, cx| {
            loop {
                let progress = transfer.next().await;
                let goes_on = matches!(progress, Some(Progress::Working { .. }));
                let told = this.update(cx, |view, cx| view.progressed(progress, &job, cx));
                if !goes_on || told.is_err() {
                    break;
                }
            }
        }));
    }

    /// `None`: it stopped without a word.
    fn progressed(&mut self, progress: Option<Progress>, job: &Job, cx: &mut Context<Self>) {
        let Some(browser) = &mut self.browser else { return };
        cx.notify();
        let sends = matches!(job, Job::Send { .. });
        browser.state = match progress {
            Some(Progress::Working { name, done, total }) => {
                browser.state = State::Working {
                    sends,
                    name,
                    done,
                    total,
                };
                return;
            }
            Some(Progress::Done { files, skipped, place }) => {
                let text = if sends {
                    tr("Envoyé : {} fichier(s).", "Sent: {} file(s).")
                } else {
                    tr("Téléchargé : {} fichier(s).", "Downloaded: {} file(s).")
                };
                let mut text = text.replace("{}", &files.to_string());
                if skipped > 0 {
                    let left = tr(
                        "Laissés de côté : {} (liens, fichiers spéciaux).",
                        "Left out: {} (links, special files).",
                    );
                    text = format!("{text} {}", left.replace("{}", &skipped.to_string()));
                }
                State::Ended { text, place }
            }
            Some(Progress::Exist(names)) => {
                // The question has to be seen.
                browser.shown = true;
                State::Asking(job.clone(), names)
            }
            Some(Progress::Failed { name, error }) => {
                log::warn!("a transfer stops: {:?}", error.kind);
                let why = why(&error);
                State::say(if name.is_empty() {
                    why
                } else {
                    format!("{name} - {why}")
                })
            }
            None if browser.stop.is_none() => State::say(tr("Transfert annulé.", "Transfer cancelled.")),
            None => State::say(tr("La connexion est perdue.", "The connection is lost.")),
        };
        browser.work = None;
        self.transfer_ended(sends, cx);
    }

    /// The next one, and the folder as it is now.
    fn transfer_ended(&mut self, sent: bool, cx: &mut Context<Self>) {
        self.next_job(cx);
        if let Some(browser) = &self.browser
            && sent
            && browser.files.is_some()
            && browser.opening.is_none()
        {
            let path = browser.path.clone();
            self.go(path, None, cx);
        }
    }

    fn cancel_transfer(&mut self, cx: &mut Context<Self>) {
        if let Some(browser) = &mut self.browser {
            browser.jobs.clear();
            if let Some(stop) = browser.stop.take() {
                stop.now();
            }
            cx.notify();
        }
    }

    pub fn answer(&mut self, replace: bool, cx: &mut Context<Self>) {
        let Some(browser) = &mut self.browser else { return };
        if let State::Asking(job, _) = std::mem::replace(&mut browser.state, State::Idle)
            && let Job::Send { paths, folder, .. } = job
            && replace
        {
            browser.jobs.push_front(Job::Send { paths, folder, replace });
        }
        self.next_job(cx);
        cx.notify();
    }

    // The list.

    fn open_entry(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(browser) = &mut self.browser else { return };
        let Some(entry) = browser.entries.get(index) else {
            return;
        };
        if entry.is_folder {
            let path = entry.path.clone();
            self.go(path, None, cx);
        } else {
            browser.chosen = BTreeSet::from([index]);
            self.fetch_chosen(cx);
        }
    }

    fn go_up(&mut self, cx: &mut Context<Self>) {
        let Some(browser) = &self.browser else { return };
        if let Some(parent) = browser.path.parent() {
            let left = browser.path.clone();
            self.go(parent, Some(left), cx);
        }
    }

    fn refresh_files(&mut self, cx: &mut Context<Self>) {
        if let Some(browser) = &self.browser {
            let path = browser.path.clone();
            self.go(path, None, cx);
        }
    }

    fn choose_entry(&mut self, index: usize, modifiers: Modifiers, cx: &mut Context<Self>) {
        let Some(browser) = &mut self.browser else { return };
        let Some(last) = browser.entries.len().checked_sub(1) else {
            return;
        };
        let index = index.min(last);
        browser.at = index;
        if modifiers.shift {
            browser.chosen = (browser.from.min(index)..=browser.from.max(index)).collect();
        } else {
            if !modifiers.control {
                browser.chosen = BTreeSet::from([index]);
            } else if !browser.chosen.remove(&index) {
                browser.chosen.insert(index);
            }
            browser.from = index;
        }
        cx.notify();
    }

    fn files_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(browser) = &mut self.browser else { return };
        let modifiers = event.keystroke.modifiers;
        let page = (browser.scroll.0.borrow().base_handle.bounds().size.height / theme::dp(ROW)).max(1.) as usize;
        // The first key chooses the first row.
        let (at, step) = (browser.at, usize::from(!browser.chosen.is_empty()));
        let to = match (modifiers.control, event.keystroke.key.as_str()) {
            (true, "e") if modifiers.shift => return self.close_files(window, cx),
            (true, "a") => {
                browser.chosen = (0..browser.entries.len()).collect();
                return cx.notify();
            }
            (false, "down") => at + step,
            (false, "up") => at.saturating_sub(step),
            (false, "pagedown") => at + page,
            (false, "pageup") => at.saturating_sub(page),
            (false, "home") => 0,
            (false, "end") => usize::MAX,
            (false, "enter") => {
                if browser.chosen.len() > 1 {
                    self.fetch_chosen(cx);
                } else {
                    self.open_entry(at, cx);
                }
                return cx.stop_propagation();
            }
            (false, "backspace") => return self.go_up(cx),
            (false, "f5") => return self.refresh_files(cx),
            (false, "escape") => return self.close_files(window, cx),
            _ => return,
        };
        cx.stop_propagation();
        self.choose_entry(to, modifiers, cx);
        if let Some(browser) = &self.browser {
            browser.scroll.scroll_to_item(browser.at, ScrollStrategy::Center);
        }
    }

    // Drawing.

    pub fn files_panel(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let browser = self.browser.as_ref().filter(|browser| browser.shown)?;
        let ready = browser.files.is_some();
        let title = self.files_title(browser, window, cx);
        let list = self.files_list(browser, window, cx);
        let state = self.files_state(browser, window, cx);
        let send = button(
            "send",
            tr("Envoyer...", "Send..."),
            false,
            ready,
            on_view(cx, |view, _, cx| view.choose_files(cx)),
            window,
            cx,
        );
        let fetch = button(
            "fetch",
            tr("Télécharger", "Download"),
            false,
            ready && !browser.chosen.is_empty(),
            on_view(cx, |view, _, cx| view.fetch_chosen(cx)),
            window,
            cx,
        );
        let half = |button| div().flex_1().h(theme::dp(25.)).child(button);
        Some(
            div()
                .id("files")
                .absolute()
                .top(px(self.top()))
                .right_0()
                .bottom_0()
                .w(self.side(window.viewport_size().width))
                .occlude()
                .flex()
                .flex_col()
                .gap(theme::dp(6.))
                .p(theme::dp(8.))
                .bg(theme::dialog())
                .border_l_1()
                .border_color(theme::popup_border())
                .font_family(theme::font())
                .text_size(theme::text_size())
                .line_height(theme::line_height())
                .text_color(theme::text())
                .child(title)
                .child(list)
                .children(state)
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .gap(theme::dp(6.))
                        .child(half(send))
                        .child(half(fetch)),
                ),
        )
    }

    fn files_title(&self, browser: &Browser, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        type Do = fn(&mut View, &mut Window, &mut Context<View>);
        let mut symbol = |id: &'static str, glyph: &'static str, hint: &'static str, action: Do| {
            let content = div()
                .size(theme::dp(23.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme::dp(3.))
                .hover(|style| style.bg(theme::row_hover()))
                .font_family(fonts::SYMBOLS)
                .text_size(theme::dp(11.))
                .child(glyph);
            pressable(id, content, window, cx)
                .flex_none()
                .tooltip(move |_, cx| hint_view(hint, cx))
                .on_click(cx.listener(move |view, _, window, cx| action(view, window, cx)))
        };
        let up = symbol(
            "up",
            "\u{e74a}",
            tr("Dossier parent", "Parent folder"),
            |view, _, cx| view.go_up(cx),
        );
        let home = symbol(
            "home",
            "\u{e80f}",
            tr("Dossier personnel", "Home folder"),
            |view, _, cx| {
                view.go(RemotePath::home(), None, cx);
            },
        );
        let refresh = symbol("refresh", "\u{e72c}", tr("Actualiser", "Refresh"), |view, _, cx| {
            view.refresh_files(cx);
        });
        let close = symbol("close-files", "\u{e8bb}", tr("Fermer", "Close"), Self::close_files);
        // The home folder has no name before the server told it.
        let path = if browser.entries.is_empty() && browser.path == RemotePath::home() {
            String::new()
        } else {
            browser.path.shown()
        };
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(theme::dp(2.))
            .child(up)
            .child(home)
            .child(
                div()
                    .id("path")
                    .flex_1()
                    .min_w_0()
                    .px(theme::dp(4.))
                    .truncate()
                    .child(path.clone())
                    .when(!path.is_empty(), |line| {
                        line.tooltip(move |_, cx| hint_view(path.clone(), cx))
                    }),
            )
            .child(refresh)
            .child(close)
    }

    fn files_list(&self, browser: &Browser, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let rows = uniform_list("rows", browser.entries.len(), {
            let view = view.clone();
            move |range, _, cx| {
                view.update(cx, |view, cx| {
                    range.filter_map(|index| view.file_row(index, cx)).collect::<Vec<_>>()
                })
            }
        });
        let handle = browser.scroll.0.borrow().base_handle.clone();
        let scrolled = Scrolled {
            view: handle.bounds().size.height,
            hidden: handle.max_offset().y.abs(),
            above: -handle.offset().y,
        };
        let go = std::rc::Rc::new(move |above: Pixels, window: &mut Window, _: &mut App| {
            handle.set_offset(point(handle.offset().x, -above));
            window.refresh();
        });
        let empty = if browser.opening.is_some() {
            tr("Ouverture...", "Opening...")
        } else if browser.files.is_some() {
            tr(
                "Ce dossier est vide. Déposez des fichiers ici.",
                "This folder is empty. Drop files here.",
            )
        } else {
            ""
        };
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .rounded(theme::list_radius())
            .border_1()
            .border_color(theme::control_border())
            .bg(theme::list())
            .track_focus(&browser.focus)
            .on_key_down(cx.listener(Self::files_key))
            .child(
                div()
                    .size_full()
                    .pr(scroll_bar_width())
                    .child(rows.track_scroll(&browser.scroll).size_full()),
            )
            .when(browser.entries.is_empty(), |list| {
                list.child(
                    div()
                        .absolute()
                        .inset(theme::dp(8.))
                        .child(widgets::text(empty, theme::disabled_text())),
                )
            })
            .child(scroll_bar("files-bar", scrolled, go, window, cx))
    }

    fn file_row(&self, index: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let browser = self.browser.as_ref()?;
        let entry = browser.entries.get(index)?;
        let chosen = browser.chosen.contains(&index);
        let (color, faint) = if chosen {
            (theme::on_selection(), theme::on_selection())
        } else {
            (theme::text(), theme::disabled_text())
        };
        let folder = entry.is_folder.then(|| entry.path.clone());
        let row = div()
            .id(index)
            .w_full()
            .h(theme::dp(ROW))
            .px(theme::dp(8.))
            .flex()
            .items_center()
            .gap(theme::dp(7.))
            .text_color(color)
            .map(|row| {
                if chosen {
                    row.bg(theme::selection())
                } else {
                    row.hover(|style| style.bg(theme::row_hover()))
                }
            })
            .child(
                div()
                    .flex_none()
                    .font_family(fonts::SYMBOLS)
                    .text_size(theme::dp(13.))
                    .when(entry.is_folder && !chosen, |icon| icon.text_color(theme::accent()))
                    .child(if entry.is_folder { "\u{f12b}" } else { "\u{e7c3}" }),
            )
            .child(div().flex_1().min_w_0().truncate().child(entry.name.clone()))
            .when(!entry.is_folder, |row| {
                row.child(div().flex_none().text_color(faint).child(size_text(entry.size)))
            })
            .on_click(cx.listener(move |view, event: &ClickEvent, window, cx| {
                if let Some(browser) = &view.browser {
                    browser.focus.focus(window, cx);
                }
                if event.click_count() == 2 {
                    view.open_entry(index, cx);
                } else {
                    view.choose_entry(index, event.modifiers(), cx);
                }
            }))
            .when_some(folder, |row, folder| {
                row.drag_over::<ExternalPaths>(|style, _, _, _| style.bg(theme::drop_zone()))
                    .on_drop(cx.listener(move |view, paths: &ExternalPaths, _, cx| {
                        cx.stop_propagation();
                        view.send_files(paths.paths().to_vec(), Some(folder.clone()), cx);
                    }))
            });
        Some(row.into_any_element())
    }

    /// Under the list: what goes on, or how it ended.
    fn files_state(&self, browser: &Browser, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let row = || div().flex().items_center().gap(theme::dp(6.));
        let line = |text: String| div().flex_1().min_w_0().child(widgets::text(text, theme::text()));
        let small = |id: &'static str,
                     label: &str,
                     action: fn(&mut View, &mut Context<View>),
                     window: &mut Window,
                     cx: &mut Context<Self>| {
            let on_click = on_view(cx, move |view, _, cx| action(view, cx));
            div()
                .flex_none()
                .h(theme::dp(23.))
                .child(button(id, label, false, true, on_click, window, cx))
        };
        let content = match (&browser.state, &browser.trouble) {
            (
                State::Working {
                    sends,
                    name,
                    done,
                    total,
                },
                _,
            ) => {
                let text = if *sends {
                    tr("Envoi de {}", "Sending {}")
                } else {
                    tr("Téléchargement de {}", "Downloading {}")
                };
                let share = (*total > 0).then(|| *done as f32 / *total as f32);
                let amount = (*total > 0).then(|| format!("{} / {}", size_text(*done), size_text(*total)));
                let stop = small("stop", tr("Annuler", "Cancel"), Self::cancel_transfer, window, cx);
                div()
                    .flex()
                    .flex_col()
                    .gap(theme::dp(5.))
                    .child(div().truncate().child(text.replacen("{}", name, 1)))
                    .child(progress_bar("transfer", share, window, cx))
                    .child(row().child(line(amount.unwrap_or_default())).child(stop))
            }
            (State::Asking(_, names), _) => {
                let more = names.len() - 1;
                let text = if more == 0 {
                    tr(
                        "«\u{a0}{}\u{a0}» existe déjà. Remplacer\u{a0}?",
                        "“{}” exists already. Replace it?",
                    )
                    .to_owned()
                } else {
                    tr(
                        "«\u{a0}{}\u{a0}» et {n} autre(s) existent déjà. Remplacer\u{a0}?",
                        "“{}” and {n} more exist already. Replace them?",
                    )
                    .replace("{n}", &more.to_string())
                };
                // Last: the name could hold a mark.
                let text = text.replacen("{}", &names[0], 1);
                let yes = small(
                    "replace",
                    tr("Remplacer", "Replace"),
                    |view, cx| view.answer(true, cx),
                    window,
                    cx,
                );
                let no = small(
                    "keep",
                    tr("Annuler", "Cancel"),
                    |view, cx| view.answer(false, cx),
                    window,
                    cx,
                );
                div()
                    .flex()
                    .flex_col()
                    .gap(theme::dp(5.))
                    .child(widgets::text(text, theme::text()))
                    .child(row().justify_end().child(yes).child(no))
            }
            (_, Some(trouble)) => row().child(line(trouble.clone())),
            (State::Ended { text, place }, None) => {
                let show = place.is_some().then(|| {
                    let show = |view: &mut View, _: &mut Context<View>| {
                        if let Some(browser) = &view.browser
                            && let State::Ended { place: Some(place), .. } = &browser.state
                        {
                            win::process::open_folder(place);
                        }
                    };
                    small("show", tr("Ouvrir le dossier", "Open the folder"), show, window, cx).w(theme::dp(110.))
                });
                row().child(line(text.clone())).children(show)
            }
            (State::Idle, None) => return None,
        };
        Some(div().flex_none().w_full().child(content).into_any_element())
    }

    /// Over the text while files are held above it.
    pub fn drop_hint(&self, group: &'static str) -> Option<impl IntoElement + use<>> {
        if !matches!(self.link, Link::Connected) {
            return None;
        }
        let folder = self.browser.as_ref().filter(|browser| browser.files.is_some());
        let text = match folder {
            Some(browser) => {
                tr("Déposez pour envoyer dans {}", "Drop to send to {}").replacen("{}", &browser.path.shown(), 1)
            }
            None => tr(
                "Déposez pour envoyer dans votre dossier personnel",
                "Drop to send to your home folder",
            )
            .into(),
        };
        let content = div()
            .px(theme::dp(12.))
            .py(theme::dp(6.))
            .rounded(theme::dp(5.))
            .bg(theme::notice())
            .child(widgets::text(text, theme::on_notice()));
        Some(
            div()
                .absolute()
                .inset_0()
                .p(theme::dp(24.))
                .flex()
                .items_center()
                .justify_center()
                .bg(theme::drop_zone())
                .invisible()
                .group_drag_over::<ExternalPaths>(group, |style| style.visible())
                .child(content),
        )
    }

    #[cfg(test)]
    pub fn shown_files(&self) -> Option<(String, Vec<String>)> {
        let browser = self.browser.as_ref().filter(|browser| browser.opening.is_none())?;
        let names = browser.entries.iter().map(|entry| entry.name.clone());
        Some((browser.path.shown(), names.collect()))
    }

    #[cfg(test)]
    pub fn asks_to_replace(&self) -> bool {
        let browser = self.browser.as_ref();
        browser.is_some_and(|browser| matches!(browser.state, State::Asking(..)))
    }

    #[cfg(test)]
    pub fn files_message(&self) -> Option<String> {
        let browser = self.browser.as_ref()?;
        match &browser.state {
            State::Ended { text, .. } => Some(text.clone()),
            _ => browser.trouble.clone(),
        }
    }
}

fn on_view(
    cx: &Context<View>,
    action: impl Fn(&mut View, &mut Window, &mut Context<View>) + 'static,
) -> widgets::Handler<()> {
    let view = cx.weak_entity();
    std::rc::Rc::new(move |(), window: &mut Window, cx: &mut App| {
        _ = view.update(cx, |view, cx| action(view, window, cx));
    })
}

#[cfg(test)]
mod tests {
    use super::size_text;

    #[test]
    fn sizes_are_short() {
        ui_kit::i18n::set_french(false);
        for (bytes, expected) in [
            (0, "0 B"),
            (999, "999 B"),
            (1000, "1.0 kB"),
            (10_240, "10 kB"),
            (999_999, "1.0 MB"),
            (5_000_000_000, "5.0 GB"),
            (u64::MAX, "18446744 TB"),
        ] {
            assert_eq!(size_text(bytes), expected);
        }
    }
}
