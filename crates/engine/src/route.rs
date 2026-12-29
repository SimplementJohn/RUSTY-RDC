//! Where to connect: the server, and the gateway in front of it.

use ironrdp_cfg::{TargetAddr, TargetHost};
use ironrdp_client::config::Destination;
use rdpfile::{Document, Gateway, GatewayLogon, GatewayUsage};
use rustls::pki_types::ServerName;

use crate::stats::Target;
use crate::{Request, RequestError, SignIn};

const DEFAULT_PORT: u16 = 3389;

pub(crate) struct Route {
    pub(crate) server: Destination,
    pub(crate) gateway: Option<GatewayRoute>,
}

pub(crate) struct GatewayRoute {
    /// `host` or `host:port`.
    pub(crate) endpoint: String,
    /// Tries without the gateway first.
    pub(crate) prefer_direct: bool,
    pub(crate) sign_in: SignIn,
}

impl Route {
    pub(crate) fn new(request: &Request) -> Result<Self, RequestError> {
        Ok(Self {
            server: destination(&request.settings.address, &request.document)?,
            gateway: gateway(&request.settings.gateway, request)?,
        })
    }
}

impl Route {
    pub(crate) fn target(&self) -> Target {
        Target {
            server: (self.server.name().to_owned(), self.server.port()),
            gateway: self.gateway.as_ref().map(|gateway| gateway.endpoint.clone()),
        }
    }
}

fn destination(address: &str, document: &Document) -> Result<Destination, RequestError> {
    let address = address.trim();
    if address.is_empty() {
        return Err(RequestError::NoAddress);
    }
    let target: TargetAddr = address.parse().map_err(|_| RequestError::BadAddress)?;
    let host = match target.host {
        TargetHost::Ip(ip) => ip.to_string(),
        TargetHost::Domain(name) => name,
    };
    // The name TLS verifies the certificate against: refused here rather than in the middle of the connection.
    ServerName::try_from(host.as_str()).map_err(|_| RequestError::BadAddress)?;
    let port = match (target.port, document.int("server port")) {
        (Some(port), _) => port,
        (None, Some(port)) => u16::try_from(port).map_err(|_| RequestError::BadAddress)?,
        (None, None) => DEFAULT_PORT,
    };
    if port == 0 {
        return Err(RequestError::BadAddress);
    }
    Ok(Destination::from_parts(host, port))
}

fn gateway(gateway: &Gateway, request: &Request) -> Result<Option<GatewayRoute>, RequestError> {
    let prefer_direct = match gateway.usage {
        GatewayUsage::Use { bypass_local } => bypass_local,
        // The automatic gateway comes from a group policy, which only mstsc reads.
        GatewayUsage::Automatic | GatewayUsage::Never => return Ok(None),
    };
    let endpoint = gateway.host.trim();
    if endpoint.is_empty() {
        return Err(anyhow::anyhow!("no gateway server name").into());
    }
    if gateway.logon == GatewayLogon::SmartCard {
        return Err(RequestError::Unsupported("smart card sign-in on the gateway"));
    }
    let shared = request.sign_in.as_ref().filter(|_| gateway.share_credentials);
    let sign_in = request
        .gateway_sign_in
        .as_ref()
        .or(shared)
        .ok_or_else(|| anyhow::anyhow!("no gateway sign-in"))?;
    Ok(Some(GatewayRoute {
        endpoint: endpoint.to_owned(),
        prefer_direct,
        sign_in: sign_in.clone(),
    }))
}

#[cfg(test)]
mod tests {
    use rdpfile::Value;

    use super::*;

    fn resolve(address: &str) -> Result<String, RequestError> {
        destination(address, &Document::default()).map(|destination| destination.to_string())
    }

    #[test]
    fn addresses_take_every_form_mstsc_accepts() {
        assert_eq!(resolve(" srv.example ").unwrap(), "srv.example:3389");
        assert_eq!(resolve("srv.example:3390").unwrap(), "srv.example:3390");
        assert_eq!(resolve("192.0.2.7").unwrap(), "192.0.2.7:3389");
        assert_eq!(resolve("2001:db8::1").unwrap(), "[2001:db8::1]:3389");
        assert_eq!(resolve("[2001:db8::1]:3390").unwrap(), "[2001:db8::1]:3390");
        assert_eq!(resolve("PC_01").unwrap(), "PC_01:3389");
    }

    #[test]
    fn invalid_addresses_are_refused_before_connecting() {
        assert!(matches!(resolve("  "), Err(RequestError::NoAddress)));
        for address in [
            "srv example",
            "srv.example:port",
            "srv.example:0",
            "srv.example:70000",
            "user@srv",
            "[2001:db8::1",
        ] {
            assert!(matches!(resolve(address), Err(RequestError::BadAddress)), "{address}");
        }
    }

    #[test]
    fn the_port_of_the_address_wins_over_the_port_key() {
        let mut document = Document::default();
        document.set("server port", Value::Int(3391));
        assert_eq!(destination("srv.example", &document).unwrap().port(), 3391);
        assert_eq!(destination("srv.example:3392", &document).unwrap().port(), 3392);
    }
}
