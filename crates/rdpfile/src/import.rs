//! The lists of other programs: RDCMan (`.rdg`), mRemoteNG (`confCons.xml`, CSV), and our own files.
//!
//! What is taken: name, address, port, user name, gateway, comment, and the folders, which become tags. What this
//! computer shares is not, but for what our defaults allow. Passwords are left where they are, whatever their encryption.

use std::collections::HashMap;

use roxmltree::Node;

use crate::{
    AudioCapture, Authentication, Document, Drives, Gateway, GatewayUsage, Group, Logo, ParseError, Server, Settings,
};

const MAX_SERVERS: usize = 2000;
/// Folders in folders.
const MAX_DEPTH: usize = 32;
const PORT: u16 = 3389;

#[derive(Debug, Default)]
pub struct Import {
    pub servers: Vec<Server>,
    /// SSH, VNC and the like, and entries without an address.
    pub skipped: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("the file is not a list of computers this program knows")]
    Unknown,
    #[error("the whole file is encrypted: save it again in mRemoteNG without full file encryption")]
    Encrypted,
    #[error("the file holds more than {MAX_SERVERS} computers")]
    TooMany,
    #[error("the file is too large")]
    TooLarge,
    /// Without the message of the parser, which can quote the file.
    #[error("the file is damaged near line {0}")]
    Xml(u32),
    #[error(transparent)]
    File(#[from] ParseError),
}

/// `name`: of the file, without its extension. It names a computer that has none.
pub fn import(bytes: &[u8], name: &str) -> Result<Import, ImportError> {
    if bytes.len() as u64 > Group::MAX_BYTES {
        return Err(ImportError::TooLarge);
    }
    if Group::is_group(bytes) {
        let group = Group::from_bytes(bytes)?;
        let servers = group.members.into_iter().map(|member| careful(member.server));
        return Ok(Import {
            servers: servers.collect(),
            skipped: 0,
        });
    }
    let text = text(bytes).ok_or(ParseError::Encoding)?;
    let start = text.trim_start();
    if start.starts_with('<') {
        return xml(start);
    }
    if let Some(header) = start.lines().next().filter(|line| line.starts_with("Name;")) {
        return csv(start, header);
    }
    // mRemoteNG up to 2.5 leaves no trace of itself in a file it encrypts.
    let is_base64 = |c: char| c.is_ascii_alphanumeric() || "+/=\r\n".contains(c);
    if start.len() > 100 && start.chars().all(is_base64) {
        return Err(ImportError::Encrypted);
    }
    let mut server = careful(Server::new(crate::without_our_keys(&Document::from_bytes(bytes)?)));
    if server.address().trim().is_empty() {
        return Err(ImportError::Unknown);
    }
    name.clone_into(&mut server.name);
    Ok(Import {
        servers: vec![server],
        skipped: 0,
    })
}

/// A card connects without the question asked for a file: the user has to turn on what a file wants to share.
fn careful(mut server: Server) -> Server {
    let mut settings = Settings::from_document(&server.document);
    settings.drives = Drives::default();
    settings.ports = false;
    settings.audio_capture = AudioCapture::Never;
    if settings.authentication == Authentication::ConnectWithoutWarning {
        settings.authentication = Authentication::Warn;
    }
    settings.apply_to(&mut server.document);
    if server.logo == Logo::Picture {
        server.logo = Logo::default();
    }
    server
}

fn text(bytes: &[u8]) -> Option<String> {
    if let Some(units) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<_> = units
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&unit| u16::from_le_bytes(unit))
            .collect();
        return String::from_utf16(&units).ok();
    }
    let text = std::str::from_utf8(bytes).ok()?;
    Some(text.trim_start_matches('\u{feff}').to_owned())
}

/// What a folder gives to those inside.
#[derive(Clone, Default)]
struct Folder {
    tags: Vec<String>,
    user: String,
    domain: String,
    port: Option<u16>,
    gateway: Option<Gateway>,
}

struct Computer {
    name: String,
    address: String,
    note: String,
    /// Its own values, or those of its folder.
    given: Folder,
}

impl Import {
    fn add(&mut self, computer: Computer) -> Result<(), ImportError> {
        let Computer {
            name,
            address,
            note,
            given,
        } = computer;
        let address = address.trim();
        if address.is_empty() {
            self.skipped += 1;
            return Ok(());
        }
        if self.servers.len() == MAX_SERVERS {
            return Err(ImportError::TooMany);
        }
        let mut document = Document::default();
        Settings {
            address: with_port(address, given.port),
            username: match (given.domain.trim(), given.user.trim()) {
                (_, "") => String::new(),
                (domain, user) if domain.is_empty() || user.contains(['\\', '@']) => user.to_owned(),
                (domain, user) => format!("{domain}\\{user}"),
            },
            gateway: given.gateway.unwrap_or_else(|| Settings::default().gateway),
            ..Settings::default()
        }
        .apply_to(&mut document);
        let name = name.trim();
        self.servers.push(Server {
            name: if name == address { "" } else { name }.to_owned(),
            tags: given.tags,
            note: note.trim().to_owned(),
            ..Server::new(document)
        });
        Ok(())
    }
}

fn with_port(address: &str, port: Option<u16>) -> String {
    // The colons of an IPv6 address are not a port.
    let has_port = address.matches(':').count() == 1 || address.contains("]:");
    match port {
        Some(port) if port != PORT && !has_port => {
            if address.contains(':') && !address.starts_with('[') {
                format!("[{address}]:{port}")
            } else {
                format!("{address}:{port}")
            }
        }
        _ => address.to_owned(),
    }
}

fn gateway(host: &str, usage: GatewayUsage, share_credentials: bool) -> Gateway {
    Gateway {
        usage: if host.trim().is_empty() {
            GatewayUsage::Never
        } else {
            usage
        },
        host: host.trim().to_owned(),
        share_credentials,
        ..Settings::default().gateway
    }
}

fn xml(text: &str) -> Result<Import, ImportError> {
    // No document type is accepted, so neither are entities, inside or outside of the file.
    let document = roxmltree::Document::parse(text).map_err(|error| ImportError::Xml(error.pos().row))?;
    let root = document.root_element();
    let mut import = Import::default();
    match root.tag_name().name() {
        "RDCMan" => {
            for file in root.children().filter(|node| node.has_tag_name("file")) {
                rdcman(file, &Folder::default(), 0, &mut import)?;
            }
        }
        "Connections" => {
            if is_true(root.attribute("FullFileEncryption")) {
                return Err(ImportError::Encrypted);
            }
            mremoteng(root, &Folder::default(), 0, &mut import)?;
        }
        _ => return Err(ImportError::Unknown),
    }
    Ok(import)
}

fn is_true(value: Option<&str>) -> bool {
    value.is_some_and(|value| value.trim().eq_ignore_ascii_case("true"))
}

fn child<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<Node<'a, 'input>> {
    node.children().find(|child| child.has_tag_name(name))
}

fn value<'a>(node: Node<'a, '_>, name: &str) -> &'a str {
    child(node, name)
        .and_then(|node| node.text())
        .unwrap_or_default()
        .trim()
}

/// The settings are beside the properties, or inside them before version 2.7.
fn rdcman_values(node: Node<'_, '_>, parent: &Folder) -> Folder {
    let own = |name| {
        let section = child(node, name).or_else(|| child(child(node, "properties")?, name))?;
        let inherits = section.attribute("inherit").is_some_and(|inherit| inherit != "None");
        (!inherits).then_some(section)
    };
    let mut given = parent.clone();
    if let Some(sign_in) = own("logonCredentials") {
        given.user = value(sign_in, "userName").to_owned();
        given.domain = value(sign_in, "domain").to_owned();
    }
    if let Some(connection) = own("connectionSettings") {
        given.port = value(connection, "port").parse().ok();
    }
    if let Some(section) = own("gatewaySettings") {
        given.gateway = Some(if is_true(Some(value(section, "enabled"))) {
            let bypass_local = is_true(Some(value(section, "localBypass")));
            gateway(
                value(section, "hostName"),
                GatewayUsage::Use { bypass_local },
                is_true(Some(value(section, "credSharing"))),
            )
        } else {
            gateway("", GatewayUsage::Never, false)
        });
    }
    given
}

fn rdcman(folder: Node<'_, '_>, parent: &Folder, depth: usize, import: &mut Import) -> Result<(), ImportError> {
    if depth > MAX_DEPTH {
        return Err(ImportError::Unknown);
    }
    let given = rdcman_values(folder, parent);
    for node in folder.children() {
        match node.tag_name().name() {
            "group" => {
                let mut inner = given.clone();
                let name = child(node, "properties").map(|properties| value(properties, "name"));
                add_tag(&mut inner.tags, name.unwrap_or_default());
                rdcman(node, &inner, depth + 1, import)?;
            }
            "server" => {
                let about = child(node, "properties").unwrap_or(node);
                import.add(Computer {
                    name: value(about, "displayName").to_owned(),
                    address: value(about, "name").to_owned(),
                    note: value(about, "comment").to_owned(),
                    given: rdcman_values(node, &given),
                })?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn add_tag(tags: &mut Vec<String>, name: &str) {
    // The comma separates them.
    let name = name.replace(',', " ").trim().to_owned();
    if !name.is_empty() && !tags.contains(&name) {
        tags.push(name);
    }
}

/// The same names in the XML attributes and in the columns of the CSV file.
fn mremoteng_values<'a>(get: impl Fn(&str) -> Option<&'a str>, parent: &Folder) -> Folder {
    let own = |name: &str| {
        let inherits = is_true(get(&format!("Inherit{name}")));
        (!inherits).then(|| get(name)).flatten()
    };
    let mut given = parent.clone();
    if let Some(user) = own("Username") {
        user.clone_into(&mut given.user);
    }
    if let Some(domain) = own("Domain") {
        domain.clone_into(&mut given.domain);
    }
    if let Some(port) = own("Port") {
        given.port = port.trim().parse().ok();
    }
    if let Some(usage) = own("RDGatewayUsageMethod") {
        let usage = match usage {
            "Always" => GatewayUsage::Use { bypass_local: false },
            "Detect" => GatewayUsage::Use { bypass_local: true },
            _ => GatewayUsage::Never,
        };
        let shares = get("RDGatewayUseConnectionCredentials") == Some("Yes");
        given.gateway = Some(gateway(get("RDGatewayHostname").unwrap_or_default(), usage, shares));
    }
    given
}

fn mremoteng(folder: Node<'_, '_>, parent: &Folder, depth: usize, import: &mut Import) -> Result<(), ImportError> {
    if depth > MAX_DEPTH {
        return Err(ImportError::Unknown);
    }
    for node in folder.children().filter(|node| node.has_tag_name("Node")) {
        let get = |name: &str| node.attribute(name);
        let mut given = mremoteng_values(get, parent);
        let name = get("Name").unwrap_or_default();
        if get("Type") == Some("Container") {
            add_tag(&mut given.tags, name);
            mremoteng(node, &given, depth + 1, import)?;
        } else {
            mremoteng_computer(get, given, import)?;
        }
    }
    Ok(())
}

fn mremoteng_computer<'a>(
    get: impl Fn(&str) -> Option<&'a str>,
    given: Folder,
    import: &mut Import,
) -> Result<(), ImportError> {
    if get("Protocol") != Some("RDP") {
        import.skipped += 1;
        return Ok(());
    }
    import.add(Computer {
        name: get("Name").unwrap_or_default().to_owned(),
        address: get("Hostname").unwrap_or_default().to_owned(),
        note: get("Descr")
            .or_else(|| get("Description"))
            .unwrap_or_default()
            .to_owned(),
        given,
    })
}

/// One line for each folder and computer, which name their folder by its id.
fn csv(text: &str, header: &str) -> Result<Import, ImportError> {
    let columns: HashMap<&str, usize> = header
        .split(';')
        .enumerate()
        .map(|(index, name)| (name.trim(), index))
        .collect();
    if !["Hostname", "Protocol", "NodeType"]
        .iter()
        .all(|name| columns.contains_key(name))
    {
        return Err(ImportError::Unknown);
    }
    let rows: Vec<Vec<&str>> = text
        .lines()
        .skip(1)
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.split(';').collect())
        .collect();
    let get = |row: usize, name: &str| Some(rows[row].get(*columns.get(name)?)?.trim());
    let folders: HashMap<&str, usize> = (0..rows.len())
        .filter(|row| get(*row, "NodeType") == Some("Container"))
        .filter_map(|row| Some((get(row, "Id")?, row)))
        .collect();
    let mut import = Import::default();
    for row in 0..rows.len() {
        if get(row, "NodeType") != Some("Connection") {
            continue;
        }
        // From the computer up. A folder inside itself ends at the limit.
        let mut path = Vec::new();
        let mut inside = get(row, "Parent").and_then(|id| folders.get(id));
        while let Some(folder) = inside.filter(|_| path.len() < MAX_DEPTH) {
            path.push(*folder);
            inside = get(*folder, "Parent").and_then(|id| folders.get(id));
        }
        let mut given = Folder::default();
        for folder in path.into_iter().rev() {
            given = mremoteng_values(|name| get(folder, name), &given);
            add_tag(&mut given.tags, get(folder, "Name").unwrap_or_default());
        }
        let given = mremoteng_values(|name| get(row, name), &given);
        mremoteng_computer(|name| get(row, name), given, &mut import)?;
    }
    Ok(import)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RDG: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<RDCMan programVersion="2.7" schemaVersion="3"><file>
  <properties><name>All</name></properties>
  <group>
    <properties><name>Client A, Paris</name></properties>
    <logonCredentials inherit="None"><userName>alice</userName><domain>DEMO</domain><password>not-real</password></logonCredentials>
    <gatewaySettings inherit="None"><enabled>True</enabled><hostName>gw.example</hostName><localBypass>True</localBypass><credSharing>False</credSharing></gatewaySettings>
    <group>
      <properties><name>Prod</name></properties>
      <server>
        <properties><displayName>Paie</displayName><name>srv-a.example</name><comment>Le lundi</comment></properties>
        <connectionSettings inherit="None"><port>3390</port></connectionSettings>
      </server>
    </group>
    <server>
      <properties><name>srv-b.example</name></properties>
      <logonCredentials inherit="None"><userName>bob@demo.example</userName><domain>X</domain></logonCredentials>
      <gatewaySettings inherit="None"><enabled>False</enabled></gatewaySettings>
    </server>
  </group>
</file></RDCMan>"#;

    fn settings(server: &Server) -> Settings {
        Settings::from_document(&server.document)
    }

    fn no_secret(import: &Import) {
        for server in &import.servers {
            assert!(!format!("{server:?}").contains("not-real"));
        }
    }

    #[test]
    fn rdcman_folders_give_their_settings_and_become_tags() {
        let import = import(RDG.as_bytes(), "").unwrap();
        no_secret(&import);
        let [a, b] = &import.servers[..] else {
            panic!("{import:?}")
        };
        assert_eq!(
            (a.name.as_str(), a.address(), a.note.as_str()),
            ("Paie", "srv-a.example:3390", "Le lundi")
        );
        assert_eq!(a.tags, ["Client A  Paris", "Prod"]);
        let given = settings(a);
        assert_eq!(given.username, "DEMO\\alice");
        assert_eq!(given.gateway.host, "gw.example");
        assert_eq!(given.gateway.usage, GatewayUsage::Use { bypass_local: true });
        assert!(!given.gateway.share_credentials);
        assert_eq!(settings(b).username, "bob@demo.example");
        assert_eq!(settings(b).gateway.usage, GatewayUsage::Never);
    }

    #[test]
    fn settings_of_old_rdcman_files_are_inside_the_properties() {
        let text = r#"<RDCMan schemaVersion="1"><version>2.2</version><file><properties><name>x</name>
            <logonCredentials inherit="None"><userName>alice</userName><domain/></logonCredentials></properties>
            <server><name>srv.example</name><displayName>S</displayName><logonCredentials inherit="FromParent"/></server>
            </file></RDCMan>"#;
        let import = import(text.as_bytes(), "").unwrap();
        assert_eq!(settings(&import.servers[0]).username, "alice");
        assert_eq!(import.servers[0].title(), "S");
    }

    #[test]
    fn mremoteng_inherits_only_where_it_says_so() {
        let text = r#"<mrng:Connections xmlns:mrng="http://mremoteng.org" Name="C" FullFileEncryption="false">
          <Node Name="Client B" Type="Container" Username="carol" Domain="DEMO" Password="not-real" Port="3391" Protocol="RDP">
            <Node Name="Files" Type="Connection" Hostname="192.0.2.5" Protocol="RDP" Port="3389" Username="x" Domain="y"
              Password="not-real" InheritUsername="true" InheritDomain="true" Descr="n" RDGatewayUsageMethod="Always"
              RDGatewayHostname="gw.example" RDGatewayUseConnectionCredentials="Yes"/>
            <Node Name="Switch" Type="Connection" Hostname="192.0.2.6" Protocol="SSH2" Port="22"/>
            <Node Name="Empty" Type="Connection" Hostname="" Protocol="RDP" Port="3389"/>
          </Node></mrng:Connections>"#;
        let import = import(text.as_bytes(), "").unwrap();
        no_secret(&import);
        assert_eq!((import.servers.len(), import.skipped), (1, 2));
        let given = settings(&import.servers[0]);
        assert_eq!(
            (given.address.as_str(), given.username.as_str()),
            ("192.0.2.5", "DEMO\\carol")
        );
        assert_eq!(given.gateway.usage, GatewayUsage::Use { bypass_local: false });
        assert!(given.gateway.share_credentials);
        assert_eq!(import.servers[0].tags, ["Client B"]);
    }

    #[test]
    fn mremoteng_csv_finds_its_folders_by_their_id() {
        let text = "Name;Id;Parent;NodeType;Description;Username;Password;Domain;Hostname;Port;Protocol;InheritUsername\r\n\
                    Client;1;;Container;;dave;not-real;;;3389;RDP;False\r\n\
                    Srv;2;1;Connection;note;;not-real;;srv.example;3390;RDP;True\r\n\
                    Loop;3;3;Container;;;;;;;RDP;\r\n\
                    In;4;3;Connection;;;;;in.example;;RDP;\r\n";
        let import = import(text.as_bytes(), "").unwrap();
        no_secret(&import);
        assert_eq!(import.servers.len(), 2);
        assert_eq!(import.servers[0].address(), "srv.example:3390");
        assert_eq!(settings(&import.servers[0]).username, "dave");
        assert_eq!(import.servers[0].tags, ["Client"]);
    }

    #[test]
    fn our_files_are_known_too() {
        let one = import(
            b"full address:s:srv.example\r\nusername:s:alice\r\npassword 51:b:01\r\n",
            "Paie",
        )
        .unwrap();
        assert_eq!(
            (one.servers[0].title(), one.servers[0].address()),
            ("Paie", "srv.example")
        );
        let group = b"[rusty group]\r\n[rusty server]\r\nfull address:s:a.example\r\nrusty color:i:4\r\n";
        assert_eq!(import(group, "").unwrap().servers[0].color, 4);
    }

    #[test]
    fn a_file_does_not_choose_what_is_shared() {
        let file = b"full address:s:a.example\r\ndrivestoredirect:s:*\r\nredirectcomports:i:1\r\n\
            audiocapturemode:i:1\r\nauthentication level:i:0\r\nredirectclipboard:i:0\r\n";
        let given = settings(&import(file, "").unwrap().servers[0]);
        assert_eq!(given.drives, Drives::default());
        assert!(!given.ports && !given.clipboard);
        assert_eq!(given.audio_capture, AudioCapture::Never);
        assert_eq!(given.authentication, Authentication::Warn);
    }

    #[test]
    fn other_files_are_refused_without_quoting_them() {
        let encrypted = r#"<Connections FullFileEncryption="True">not-real</Connections>"#;
        assert!(matches!(import(encrypted.as_bytes(), ""), Err(ImportError::Encrypted)));
        let old = "bm90LXJlYWw+".repeat(20);
        assert!(matches!(import(old.as_bytes(), ""), Err(ImportError::Encrypted)));
        assert!(matches!(import(b"<html/>", ""), Err(ImportError::Unknown)));
        assert!(matches!(import(b"audiomode:i:1", ""), Err(ImportError::Unknown)));
        for text in [
            "<RDCMan><file password='not-real'",
            "<!DOCTYPE x [<!ENTITY a SYSTEM 'file:///c:/not-real'>]><RDCMan>&a;</RDCMan>",
        ] {
            let error = import(text.as_bytes(), "").unwrap_err();
            assert!(!error.to_string().contains("not-real"), "{error}");
        }
        let deep = format!(
            "<RDCMan><file>{}{}</file></RDCMan>",
            "<group>".repeat(40),
            "</group>".repeat(40)
        );
        assert!(import(deep.as_bytes(), "").is_err());
    }

    #[test]
    fn a_port_goes_where_it_can() {
        assert_eq!(with_port("a", Some(3390)), "a:3390");
        assert_eq!(with_port("a", Some(PORT)), "a");
        assert_eq!(with_port("a:1", Some(3390)), "a:1");
        assert_eq!(with_port("2001:db8::1", Some(3390)), "[2001:db8::1]:3390");
    }
}
