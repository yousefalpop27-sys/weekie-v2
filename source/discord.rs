//! Discord Rich Presence over the local IPC pipe (no extra crates).
use serde_json::{json, Value};
use std::{fs::{File, OpenOptions}, io::{self, Read, Write}, sync::mpsc, thread, time::Duration};

/// Starts the worker thread. Send it the latest status; `{}` clears it.
pub fn start(client_id: String) -> mpsc::Sender<Value> {
    let (tx, rx) = mpsc::channel::<Value>();
    if client_id.is_empty() {
        return tx; // disabled: rx is dropped and sends are ignored
    }
    thread::spawn(move || {
        let (mut pipe, mut latest, mut dirty) = (None::<File>, Value::Null, false);
        loop {
            match rx.recv_timeout(Duration::from_secs(15)) {
                Ok(value) => { latest = value; dirty = true; }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            while let Ok(value) = rx.try_recv() { latest = value; dirty = true; }
            // Without a pipe, retry: Discord may have been opened later.
            if latest.is_null() || (!dirty && pipe.is_some()) { continue; }
            if pipe.is_none() { pipe = connect(&client_id).ok(); }
            if let Some(file) = pipe.as_mut() {
                if set_activity(file, &latest).is_ok() {
                    dirty = false;
                    thread::sleep(Duration::from_secs(4)); // Discord rate limit
                } else {
                    pipe = None;
                }
            }
        }
    });
    tx
}

fn connect(client_id: &str) -> io::Result<File> {
    for i in 0..10 {
        let path = format!(r"\\.\pipe\discord-ipc-{i}");
        if let Ok(mut file) = OpenOptions::new().read(true).write(true).open(path) {
            send(&mut file, 0, &json!({ "v": 1, "client_id": client_id }))?;
            return Ok(file);
        }
    }
    Err(io::ErrorKind::NotFound.into())
}

/// Writes one frame (opcode, length, JSON) and reads Discord's answer.
fn send(file: &mut File, opcode: u32, body: &Value) -> io::Result<()> {
    let data = body.to_string().into_bytes();
    let mut frame = opcode.to_le_bytes().to_vec();
    frame.extend((data.len() as u32).to_le_bytes());
    frame.extend(data);
    file.write_all(&frame)?;
    let mut header = [0u8; 8];
    file.read_exact(&mut header)?;
    let length = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
    if length > 65536 { return Err(io::ErrorKind::InvalidData.into()); }
    file.read_exact(&mut vec![0; length])?;
    // opcode 2 means Discord closed the connection (e.g. wrong client id)
    if header[0] == 2 { return Err(io::ErrorKind::ConnectionAborted.into()); }
    Ok(())
}

fn set_activity(file: &mut File, status: &Value) -> io::Result<()> {
    // Discord needs 2..=128 characters in text fields
    let text = |key: &str| status[key].as_str()
        .map(|s| s.chars().take(128).collect::<String>())
        .filter(|s| s.chars().count() >= 2);
    let activity = match text("details") {
        None => Value::Null,
        Some(details) => {
            let mut a = json!({ "details": details, "assets": { "large_image": "logo", "large_text": "Weekie" } });
            if let Some(state) = text("state") { a["state"] = json!(state); }
            if let Some(end) = status["end"].as_u64() { a["timestamps"] = json!({ "end": end }); }
            a
        }
    };
    let pid = std::process::id();
    send(file, 1, &json!({ "cmd": "SET_ACTIVITY", "args": { "pid": pid, "activity": activity }, "nonce": "weekie" }))
}
