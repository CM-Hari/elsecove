//! One request that the person wrote, when no page could carry it. The connection is opened by the same rules as any other, the app puts the encryption on it,
//! and then the request goes out exactly as it was written.
use crate::gate::{Asker, Gate, is_hop, outgoing};
use crate::head::is_token;
use crate::record::{Note, Record};
use crate::reply::{Reply, Request};
use crate::upstream::ask;
use crate::web::Address;
use crate::wires::{Busy, Line, Wired};
use base::machine::{Fault, Kind, Later, Machine};
use std::sync::Arc;

/// Puts encryption on a connection to this host, and makes sure that it is that host.
pub type Seal = Box<dyn FnOnce(Wired, String) -> Later<'static, Result<Wired, Fault>> + Send>;

fn read(request: &Request, scheme: &str) -> Result<Address, Fault> {
    let url = Address::parse(&request.url).filter(|u| u.scheme == scheme && is_token(&request.method) && request.headers.are_clean());
    url.ok_or_else(|| Fault::new(Kind::Other, "that request makes no sense"))
}

async fn go(
    record: Option<&Record>,
    asker: &Asker,
    mut request: Request,
    url: Address,
    open: impl Future<Output = Result<Wired, Fault>>,
    seal: Option<Seal>,
    busy: Busy,
) -> Result<Reply, Fault> {
    let method = request.method.clone();
    let note = Note::begin(record, asker, &mut request);
    let got = async {
        let mut wire = open.await.map_err(|why| (why, "ERR_CONNECTION_FAILED"))?;
        if let Some(seal) = seal {
            wire = seal(wire, url.host.clone()).await.map_err(|why| (why, "ERR_CERT_INVALID"))?;
        }
        ask(Line::new(wire), outgoing(request, &url, false), None, busy).await.map_err(|why| (why, "ERR_CONNECTION_CLOSED"))
    };
    match got.await {
        Ok(got) => {
            let mut reply = Reply { status: got.answer.status, reason: got.answer.reason, headers: got.answer.headers, body: got.body, socket: None };
            reply.headers.0.retain(|(k, _)| !is_hop(k));
            if let Some(note) = note {
                note.answered(&method, &mut reply);
            }
            Ok(reply)
        }
        Err((why, error)) => {
            if let Some(note) = note {
                note.failed(error);
            }
            Err(why)
        }
    }
}

impl Gate {
    /// An https request. What is wrong with the way there is also told as an event.
    pub async fn carry_sealed(&self, asker: &Asker, request: Request, seal: Seal) -> Result<Reply, Fault> {
        let url = read(&request, "https")?;
        let (host, port) = (url.host.clone(), url.port_or_usual());
        go(self.record(), asker, request, url, self.wire(asker, &host, port), Some(seal), self.busy()).await
    }
}

impl Gate {
    /// The same for a gate of your own spaces, for http too. The person wrote it, so nothing stands between it and their own network. It still leaves by the way that is chosen.
    pub async fn carry_own(&self, asker: &Asker, request: Request, seal: Option<Seal>) -> Result<Reply, Fault> {
        let url = read(&request, if seal.is_some() { "https" } else { "http" })?;
        let (host, port) = (url.host.clone(), url.port_or_usual());
        go(self.record(), asker, request, url, self.wire_own(&host, port), seal, self.busy()).await
    }
}

/// Without any gate, for a space whose pages do not pass one either.
pub async fn send_direct(machine: &dyn Machine, record: Option<&Record>, asker: &Asker, request: Request, seal: Option<Seal>) -> Result<Reply, Fault> {
    let url = read(&request, if seal.is_some() { "https" } else { "http" })?;
    let (host, port) = (url.host.clone(), url.port_or_usual());
    let host = host.trim_matches(['[', ']']);
    go(record, asker, request, url, machine.open(host, port), seal, Busy::new(&Arc::default())).await
}
