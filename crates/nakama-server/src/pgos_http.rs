//! PGOS seam on the client port: the offline client's pgos_client.dll dials the
//! house's PGOS stand-in (scripts/pvemode.py points pgos_config.ini at this
//! server). The wire contract lives in nakama_protocol::pgos so the lite
//! responder binary (pgos-standin) and the full server answer identically.

use std::net::TcpStream;

use nakama_protocol::pgos;

use crate::http::{Request, respond};
use crate::Server;

pub fn handle(req: &Request, server: &Server, stream: &mut TcpStream) -> bool {
    let path = req.path.split('?').next().unwrap_or(&req.path);
    if !pgos::is_pgos_path(path) {
        return false;
    }
    server.log.info(&format!("pgos {} {}", req.method, path));
    server.metrics.inc("pgos_requests");
    respond(stream, 200, &pgos::body_for(path));
    true
}