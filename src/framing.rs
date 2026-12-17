// framing.rs — trames Native Messaging : longueur LE 4 octets + JSON.
// stdout est le protocole : rien d'autre ne doit y écrire (logs sur stderr).

use std::io::{Read, Write};

pub const MAX_FRAME: usize = 16 * 1024 * 1024;

pub fn read_frame(r: &mut impl Read) -> Option<Vec<u8>> {
    let mut len_buf = [0u8; 4];
    r.read_exact(&mut len_buf).ok()?; // EOF : Chrome a fermé le tuyau.
    let len = u32::from_le_bytes(len_buf) as usize;
    if len == 0 || len > MAX_FRAME {
        eprintln!("[browser-observe] trame invalide: {len} octets");
        return None;
    }
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf).ok()?;
    Some(buf)
}

pub fn write_frame(w: &mut impl Write, bytes: &[u8]) {
    let _ = w.write_all(&(bytes.len() as u32).to_le_bytes());
    let _ = w.write_all(bytes);
    let _ = w.flush();
}
