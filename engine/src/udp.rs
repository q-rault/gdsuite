//! The only supported destination is the peer's own ephemeral loopback port.
use crate::gdscript::{Value, bytes, packed_ints};
use anyhow::{Context, Result, bail, ensure};
use gdanalyzer::types::VariantType as T;
use std::{
    net::{Ipv4Addr, UdpSocket},
    time::Duration,
};

#[derive(Default)]
pub struct Peer(Option<UdpSocket>);

impl Peer {
    pub fn call(&mut self, method: &str, args: &[Value]) -> Result<Value> {
        use Value::*;
        match (method, args) {
            ("bind", [Int(0), Str(host)]) if &**host == "127.0.0.1" => {
                ensure!(self.0.is_none(), "already bound");
                let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?;
                socket.set_read_timeout(Some(Duration::from_secs(1)))?;
                self.0 = Some(socket);
                return Ok(Int(0));
            }
            ("is_bound", []) => return Ok(Bool(self.0.is_some())),
            ("close", []) => {
                self.0 = None;
                return Ok(Nil);
            }
            _ => {}
        }
        let socket = self.0.as_ref().context("expected bound peer")?;
        let local = socket.local_addr()?;
        Ok(match (method, args) {
            ("get_local_port", []) => Int(local.port().into()),
            ("set_dest_address", [Str(host), Int(port)])
                if &**host == "127.0.0.1" && *port == i64::from(local.port()) =>
            {
                socket.connect(local)?;
                Int(0)
            }
            ("put_packet", [packet]) => {
                let bytes = bytes(packet)?;
                ensure!(socket.send(&bytes)? == bytes.len(), "short datagram");
                Int(0)
            }
            ("wait", []) => {
                socket.peek(&mut [0; 64])?;
                Int(0)
            }
            ("get_packet", []) => {
                let mut packet = vec![0; 65535];
                let len = socket.recv(&mut packet)?;
                packet.truncate(len);
                packed_ints(T::PackedByteArray, packet.into_iter().map(i64::from))
            }
            _ => bail!("unsupported loopback call {method}"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gdscript::text;

    #[test]
    fn rejects_other_destinations() -> Result<()> {
        use Value::*;
        let mut peer = Peer::default();
        peer.call("bind", &[Int(0), text("127.0.0.1")])?;
        assert!(
            peer.call("set_dest_address", &[text("127.0.0.1"), Int(0)])
                .is_err()
        );
        Ok(())
    }
}
