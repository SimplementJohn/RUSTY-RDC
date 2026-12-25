use gpui_kit::{prelude::FluentBuilder, *};
use rdpfile::{Logo, Protocol, Server, SshSignIn, Value};
use ui_kit::{
    i18n::tr,
    theme,
    tile::{Decoded, LOGOS, MAX_FILE, Picture, tile},
    widgets::{TextField, button, checkbox, label, pressable, radio, text},
};
use zeroize::Zeroizing;

use crate::{
    PasswordChange, ServerAnswer,
    frame::{Closer, handler},
    parts,
};

pub const WIDTH: f32 = 440.;

/// The logo of a terminal.
const TERMINAL: &str = "terminal";

pub struct ServerForm {
    server: Server,
    name: Entity<TextField>,
    address: Entity<TextField>,
    /// For SSH.
    port: Entity<TextField>,
    key_file: Entity<TextField>,
    /// The logo before the one of a terminal took its place by itself.
    former_logo: Option<Logo>,
    has_password: bool,
    /// What the saved password is for.
    before: Protocol,
    username: Entity<TextField>,
    password: Entity<TextField>,
    tags: Entity<TextField>,
    note: Entity<TextField>,
    keep_password: bool,
    /// Of a file: a password and a note never go there.
    in_file: bool,
    picture: Option<Picture>,
    /// The file of a picture chosen here.
    new_picture: Option<Vec<u8>>,
    bad_picture: bool,
    closer: Closer<ServerAnswer>,
}

impl ServerForm {
    pub fn new(
        server: Server,
        picture: Option<Picture>,
        has_password: Option<bool>,
        closer: Closer<ServerAnswer>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = |text: &str, cx: &mut Context<Self>| {
            let text = text.to_owned();
            cx.new(|cx| {
                let mut field = TextField::new(cx);
                field.set_text(text, cx);
                field
            })
        };
        let in_file = has_password.is_none();
        let has_password = has_password.unwrap_or_default();
        let name = field(&server.name, cx);
        let (host, port) = match ssh::split_address(server.address()) {
            Some((host, port)) if server.protocol.is_ssh() => (host, port),
            _ => (server.address(), ssh::PORT),
        };
        let address = field(host, cx);
        let port = field(&port.to_string(), cx);
        let key_file = field(
            match &server.protocol {
                Protocol::Ssh(SshSignIn::Key(path)) => path,
                _ => "",
            },
            cx,
        );
        let username = field(server.document.str("username").unwrap_or_default(), cx);
        let tags = field(&server.tags.join(", "), cx);
        let note = field(&server.note, cx);
        let password = cx.new(|cx| {
            let mut field = TextField::new(cx).password();
            if has_password {
                field.set_placeholder(tr("Mot de passe enregistré", "Saved password"), cx);
            }
            field
        });
        // The password goes with the computer and the user it was saved for.
        if has_password {
            for field in [&address, &port, &username, &key_file] {
                cx.subscribe(field, |this, _, _, cx| this.show_saved_password(cx))
                    .detach();
            }
        }
        name.focus_handle(cx).focus(window, cx);
        Self {
            before: server.protocol.clone(),
            server,
            name,
            address,
            port,
            key_file,
            former_logo: None,
            has_password,
            username,
            password,
            tags,
            note,
            keep_password: true,
            in_file,
            picture,
            new_picture: None,
            bad_picture: false,
            closer,
        }
    }

    fn show_saved_password(&mut self, cx: &mut Context<Self>) {
        let known = self.server.document.str("username").unwrap_or_default();
        let same = |field: &Entity<TextField>, known: &str| field.read(cx).text().trim().eq_ignore_ascii_case(known);
        let same_place = match &self.before {
            Protocol::Rdp => same(&self.address, self.server.address()) && same(&self.username, known),
            // The passphrase goes with the key, wherever it is used.
            Protocol::Ssh(SshSignIn::Key(path)) => same(&self.key_file, path),
            Protocol::Ssh(_) => {
                self.ssh_address(cx).as_deref() == Some(self.server.address()) && same(&self.username, known)
            }
        };
        let same_way = std::mem::discriminant(&self.before) == std::mem::discriminant(&self.server.protocol)
            && match (&self.before, &self.server.protocol) {
                (Protocol::Ssh(before), Protocol::Ssh(now)) => {
                    std::mem::discriminant(before) == std::mem::discriminant(now)
                }
                _ => true,
            };
        let text = if self.has_password && same_place && same_way {
            tr("Mot de passe enregistré", "Saved password")
        } else {
            ""
        };
        self.password.update(cx, |field, cx| field.set_placeholder(text, cx));
    }

    /// From the fields. `None`: one of them is wrong.
    fn ssh_address(&self, cx: &App) -> Option<String> {
        let text = self.address.read(cx).text();
        // `user@computer`, as for the program of the command line.
        let text = text.rsplit('@').next().unwrap_or_default();
        let (host, own_port) = ssh::split_address(text)?;
        let port = self.port.read(cx).text();
        let port = match port.trim() {
            _ if own_port != ssh::PORT => own_port,
            "" => ssh::PORT,
            port => port.parse().ok().filter(|port| *port != 0)?,
        };
        Some(ssh::join_address(host, port))
    }

    fn set_protocol(&mut self, protocol: Protocol, cx: &mut Context<Self>) {
        let was_ssh = self.server.protocol.is_ssh();
        match (was_ssh, protocol.is_ssh()) {
            // Unless the user chose one already.
            (false, true) if self.server.logo == Logo::default() => {
                let terminal = Logo::Drawn(TERMINAL.into());
                self.former_logo = Some(std::mem::replace(&mut self.server.logo, terminal));
            }
            (true, false) => {
                if let Some(logo) = self.former_logo.take() {
                    self.server.logo = logo;
                }
            }
            _ => {}
        }
        self.server.protocol = protocol;
        self.show_saved_password(cx);
        cx.notify();
    }

    fn choose_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let owner = win::window::hwnd(window);
        let current = self.key_file.read(cx).text().to_string();
        let current = Some(current)
            .filter(|current| !current.trim().is_empty())
            .map(Into::into)
            .or_else(usual_key);
        let chosen = win::dialogs::open_key(owner, tr("Choisir une clé privée", "Choose a private key"), current);
        cx.spawn(async move |this, cx| match chosen.await {
            Ok(Some(path)) => {
                _ = this.update(cx, |this, cx| {
                    let path = path.to_string_lossy().into_owned();
                    this.key_file.update(cx, |field, cx| field.set_text(path, cx));
                    this.show_saved_password(cx);
                    cx.notify();
                });
            }
            Ok(None) => {}
            Err(error) => log::error!("the file dialog does not open: {error}"),
        })
        .detach();
    }

    /// RDP or SSH, then for SSH how to sign in.
    fn protocols(&self, window: &mut Window, cx: &mut Context<Self>) -> (Div, Option<Div>) {
        let mut choice = |label: &'static str, on: bool, protocol: Protocol| {
            let select = handler(cx, move |this: &mut Self, (), _, cx| {
                this.set_protocol(protocol.clone(), cx);
            });
            div()
                .flex_none()
                .child(radio(label, label, on, true, select, window, cx))
        };
        let row = || div().w_full().flex().gap(theme::dp(18.));
        let current = &self.server.protocol;
        let sign_in = match current {
            Protocol::Ssh(sign_in) => sign_in.clone(),
            Protocol::Rdp => SshSignIn::default(),
        };
        let kinds = row()
            .child(choice(
                tr("Bureau à distance (&RDP)", "Remote desktop (&RDP)"),
                !current.is_ssh(),
                Protocol::Rdp,
            ))
            .child(choice(
                tr("Terminal (SS&H)", "Terminal (SS&H)"),
                current.is_ssh(),
                Protocol::Ssh(sign_in.clone()),
            ));
        let ways = current.is_ssh().then(|| {
            let is_key = matches!(sign_in, SshSignIn::Key(_));
            row()
                .child(choice(
                    tr("Mot de passe", "Password"),
                    sign_in == SshSignIn::Password,
                    Protocol::Ssh(SshSignIn::Password),
                ))
                .child(choice(
                    tr("Fichier de clé", "Key file"),
                    is_key,
                    Protocol::Ssh(SshSignIn::Key(String::new())),
                ))
                .child(choice(
                    tr("Agent SSH", "SSH agent"),
                    sign_in == SshSignIn::Agent,
                    Protocol::Ssh(SshSignIn::Agent),
                ))
        });
        (kinds, ways)
    }

    /// `more`: the user goes on with the other settings.
    fn accept(&mut self, more: bool, window: &mut Window, cx: &mut Context<Self>) {
        let trimmed = |field: &Entity<TextField>, cx: &App| field.read(cx).text().trim().to_owned();
        let (mut address, mut username) = (trimmed(&self.address, cx), trimmed(&self.username, cx));
        let mut password = Zeroizing::new(self.password.read(cx).text().to_string());
        if address.is_empty() {
            return self.address.focus_handle(cx).focus(window, cx);
        }
        let mut protocol = self.server.protocol.clone();
        if let Protocol::Ssh(sign_in) = &mut protocol {
            if let Some((user, _)) = address.rsplit_once('@')
                && username.is_empty()
            {
                username = user.trim().to_owned();
            }
            let Some(joined) = self.ssh_address(cx) else {
                let host = address.rsplit('@').next().and_then(ssh::split_address);
                let wrong = if host.is_none() { &self.address } else { &self.port };
                return wrong.focus_handle(cx).focus(window, cx);
            };
            address = joined;
            match sign_in {
                SshSignIn::Key(path) => {
                    *path = trimmed(&self.key_file, cx).trim_matches('"').to_owned();
                    // A file does not keep it: it is asked for when connecting.
                    if path.is_empty() && !self.in_file {
                        return self.key_file.focus_handle(cx).focus(window, cx);
                    }
                }
                SshSignIn::Password => {}
                // There is no field for it.
                SshSignIn::Agent => password = Zeroizing::default(),
            }
        }
        let needs_username = !matches!(protocol, Protocol::Ssh(SshSignIn::Key(_)));
        // Windows keeps a password with its user name only.
        if needs_username && username.is_empty() && !password.is_empty() && self.keep_password {
            return self.username.focus_handle(cx).focus(window, cx);
        }
        self.forget_password(cx);
        let mut server = self.server.clone();
        server.protocol = protocol;
        server.name = trimmed(&self.name, cx);
        server.tags = rdpfile::tags(&trimmed(&self.tags, cx));
        server.note = trimmed(&self.note, cx);
        server.document.set("full address", Value::Str(address));
        server.document.set("username", Value::Str(username));
        let answer = ServerAnswer {
            server,
            picture: self.new_picture.take(),
            password: if !self.keep_password {
                PasswordChange::Delete
            } else if password.is_empty() {
                PasswordChange::Keep
            } else {
                PasswordChange::Replace(password)
            },
            more,
        };
        self.closer.close(Some(answer), window, cx);
    }

    fn forget_password(&mut self, cx: &mut Context<Self>) {
        self.password.update(cx, |field, cx| field.set_text("", cx));
    }

    fn choose_picture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let owner = win::window::hwnd(window);
        let chosen = win::dialogs::open_image(owner, tr("Choisir une image", "Choose a picture"));
        cx.spawn(async move |this, cx| {
            let path = match chosen.await {
                Ok(Some(path)) => path,
                Ok(None) => return,
                Err(error) => return log::error!("the file dialog does not open: {error}"),
            };
            let read = async move {
                if std::fs::metadata(&path).ok()?.len() > MAX_FILE {
                    return None;
                }
                let decoded = Decoded::read(&std::fs::read(&path).ok()?)?;
                let png = decoded.to_png()?;
                Some((decoded, png))
            };
            let picture = cx.background_executor().spawn(read).await;
            _ = this.update(cx, |this, cx| {
                this.bad_picture = picture.is_none();
                if let Some((decoded, png)) = picture {
                    this.picture = Some(decoded.into());
                    this.new_picture = Some(png);
                    this.server.logo = Logo::Picture;
                    this.former_logo = None;
                }
                cx.notify();
            });
        })
        .detach();
    }
}

/// Where OpenSSH puts them, for the file dialog to open there.
fn usual_key() -> Option<std::path::PathBuf> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
    let folder = std::path::Path::new(&home).join(".ssh");
    let names = ["id_ed25519", "id_ecdsa", "id_rsa"].into_iter();
    names.map(|name| folder.join(name)).find(|path| path.is_file())
}

/// For a computer of a file.
pub(crate) fn start_box<V: 'static>(
    server: &Server,
    window: &mut Window,
    cx: &mut Context<V>,
    set_waits: impl Fn(&mut V, bool) + 'static,
) -> AnyElement {
    checkbox(
        "start",
        tr("&Lancer à l’ouverture du fichier", "&Start when the file opens"),
        !server.waits,
        true,
        handler(cx, move |this, starts: bool, _, _| set_waits(this, !starts)),
        window,
        cx,
    )
    .into_any_element()
}

/// The palette, with the chosen colour marked.
pub(crate) fn colors<V: 'static>(
    chosen: u8,
    window: &mut Window,
    cx: &mut Context<V>,
    pick: impl Fn(&mut V, u8) + Copy + 'static,
) -> Div {
    let swatches: Vec<_> = (0..theme::SERVER_COLORS)
        .map(|color| {
            let on = chosen % theme::SERVER_COLORS == color;
            let content = ring(on).child(div().size(theme::dp(18.)).rounded_full().bg(theme::server_color(color)));
            pressable(("color", usize::from(color)), content, window, cx).on_click(cx.listener(
                move |this, _, _, cx| {
                    pick(this, color);
                    cx.notify();
                },
            ))
        })
        .collect();
    div().flex().flex_wrap().gap(theme::dp(4.)).children(swatches)
}

/// Our drawings, after the picture of the user if there is one.
pub(crate) fn logos<V: 'static>(
    server: &Server,
    picture: Option<&Picture>,
    window: &mut Window,
    cx: &mut Context<V>,
    pick: impl Fn(&mut V, Logo) + Copy + 'static,
) -> Div {
    let side = f32::from(theme::dp(24.));
    let mut logos = Vec::with_capacity(LOGOS.len() + 1);
    if let Some(picture) = picture {
        let on = server.logo == Logo::Picture;
        let content = ring(on).child(tile(server.color, "", Some(picture), side, window));
        logos.push(
            pressable("picture", content, window, cx).on_click(cx.listener(move |this, _, _, cx| {
                pick(this, Logo::Picture);
                cx.notify();
            })),
        );
    }
    for (index, name) in LOGOS.into_iter().enumerate() {
        let on = matches!(&server.logo, Logo::Drawn(drawn) if drawn == name);
        let content = ring(on).child(tile(server.color, name, None, side, window));
        logos.push(
            pressable(("logo", index), content, window, cx).on_click(cx.listener(move |this, _, _, cx| {
                pick(this, Logo::Drawn(name.into()));
                cx.notify();
            })),
        );
    }
    div().flex().flex_wrap().gap(theme::dp(3.)).children(logos)
}

/// Around what is chosen.
fn ring(on: bool) -> Div {
    div()
        .p(theme::dp(2.))
        .rounded(theme::dp(8.))
        .border_2()
        .border_color(if on { theme::text() } else { transparent_black().into() })
        .hover(|style| style.bg(theme::row_hover()))
}

impl Render for ServerForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (kinds, ways) = self.protocols(window, cx);
        let is_key = matches!(self.server.protocol, Protocol::Ssh(SshSignIn::Key(_)));
        let is_agent = self.server.protocol == Protocol::Ssh(SshSignIn::Agent);
        let is_ssh = self.server.protocol.is_ssh();
        let mut field = |caption, field: &Entity<TextField>| {
            parts::column(3.)
                .child(label(caption, true, window, cx))
                .child(field.clone())
        };
        let name = field(tr("N&om :", "&Name:"), &self.name);
        let address = field(tr("Or&dinateur :", "&Computer:"), &self.address);
        let username = field(tr("Nom d’&utilisateur :", "&User name:"), &self.username);
        let port = field(tr("Port :", "Port:"), &self.port);
        let password = field(
            if is_key {
                tr("&Phrase secrète de la clé :", "&Passphrase of the key:")
            } else {
                tr("Mot de &passe :", "&Password:")
            },
            &self.password,
        );
        let key_file = field(tr("&Fichier de clé privée :", "Private key &file:"), &self.key_file);
        let tags = field(
            tr(
                "Éti&quettes, séparées par des virgules :",
                "&Tags, with commas between:",
            ),
            &self.tags,
        );
        let note = field(tr("No&te :", "N&ote:"), &self.note);
        let keep = checkbox(
            "keep-password",
            if is_key {
                if cfg!(windows) {
                    tr(
                        "&Enregistrer la phrase secrète dans Windows",
                        "Sa&ve the passphrase in Windows",
                    )
                } else {
                    tr(
                        "&Enregistrer la phrase secrète dans le trousseau",
                        "Sa&ve the passphrase in the keyring",
                    )
                }
            } else if cfg!(windows) {
                tr(
                    "&Enregistrer le mot de passe dans Windows",
                    "&Save the password in Windows",
                )
            } else {
                tr(
                    "&Enregistrer le mot de passe dans le trousseau",
                    "&Save the password in the keyring",
                )
            },
            self.keep_password,
            true,
            handler(cx, |this, keep, _, _| this.keep_password = keep),
            window,
            cx,
        );
        let start = start_box(&self.server, window, cx, |this: &mut Self, waits| {
            this.server.waits = waits;
        });
        let drawing = match &self.server.logo {
            Logo::Drawn(name) => name.as_str(),
            Logo::Picture => "",
        };
        let picture = self.picture.as_ref().filter(|_| self.server.logo == Logo::Picture);
        let preview = tile(self.server.color, drawing, picture, f32::from(theme::dp(44.)), window);
        let colors = colors(self.server.color, window, cx, |this: &mut Self, color| {
            this.server.color = color
        });
        let logos = logos(
            &self.server,
            self.picture.as_ref(),
            window,
            cx,
            |this: &mut Self, logo| {
                this.server.logo = logo;
                this.former_logo = None;
            },
        );
        let mut push = |id: &'static str, caption, default, action: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let action = handler(cx, move |this: &mut Self, (), window, cx| action(this, window, cx));
            button(id, caption, default, true, action, window, cx)
        };
        let image = push("image", tr("&Image...", "&Picture..."), false, |this, window, cx| {
            this.choose_picture(window, cx);
        });
        let browse = push(
            "browse",
            tr("Par&courir...", "Bro&wse..."),
            false,
            |this, window, cx| {
                this.choose_key(window, cx);
            },
        );
        let more = push(
            "more",
            tr("&Autres réglages...", "&More settings..."),
            false,
            |this, window, cx| this.accept(true, window, cx),
        );
        let ok = push("ok", tr("Enregistrer", "Save"), true, |this, window, cx| {
            this.accept(false, window, cx);
        });
        let cancel = push("cancel", tr("Annuler", "Cancel"), false, |this, window, cx| {
            this.forget_password(cx);
            this.closer.close(None, window, cx);
        });
        let refused = tr(
            "Cette image ne peut pas être utilisée. Choisissez un fichier PNG, JPG ou ICO de 8 Mo au plus.",
            "This picture cannot be used. Choose a PNG, JPG or ICO file of 8 MB at most.",
        );
        let halves = |left: Div, right: Div| {
            div()
                .w_full()
                .flex()
                .gap(theme::dp(12.))
                .child(div().flex_1().min_w_0().child(left))
                .child(div().flex_1().min_w_0().child(right))
        };
        parts::column(0.)
            .child(
                parts::message_body(10.)
                    .child(kinds)
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .gap(theme::dp(12.))
                            .child(preview)
                            .child(div().flex_1().min_w_0().child(name)),
                    )
                    .child(if is_ssh {
                        div()
                            .w_full()
                            .flex()
                            .gap(theme::dp(12.))
                            .child(div().flex_1().min_w_0().child(address))
                            .child(div().flex_none().w(theme::dp(64.)).child(port))
                    } else {
                        address
                    })
                    .children(ways)
                    .children(if self.in_file {
                        vec![halves(username, tags), div().w_full().child(start)]
                    } else {
                        let mut rows = Vec::with_capacity(4);
                        if is_key {
                            rows.push(
                                div()
                                    .w_full()
                                    .flex()
                                    .items_end()
                                    .gap(theme::dp(8.))
                                    .child(div().flex_1().min_w_0().child(key_file))
                                    .child(parts::slot(browse)),
                            );
                        }
                        if is_agent {
                            rows.push(username);
                        } else {
                            rows.push(halves(username, password));
                            rows.push(div().w_full().child(keep));
                        }
                        rows.push(halves(tags, note));
                        rows
                    })
                    .child(colors)
                    .child(logos)
                    .child(div().flex().child(parts::slot(image)))
                    .when(self.bad_picture, |body| body.child(text(refused, theme::text()))),
            )
            .child(
                parts::bar()
                    .when(!self.in_file && !is_ssh, |bar| {
                        bar.child(parts::slot(more).min_w(theme::dp(120.)))
                    })
                    .child(div().flex_1())
                    .children([ok, cancel].map(parts::slot)),
            )
    }
}
