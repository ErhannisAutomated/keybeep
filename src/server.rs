use std::io::Read;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::{env, fs};

/// Default socket path, using XDG_RUNTIME_DIR if available.
pub fn default_socket_path() -> PathBuf {
    if let Ok(dir) = env::var("XDG_RUNTIME_DIR") {
        PathBuf::from(dir).join("keybeep.sock")
    } else {
        PathBuf::from("/tmp/keybeep.sock")
    }
}

/// Listen on a Unix domain socket and forward received bytes to the audio
/// engine via the provided sender.
///
/// This function blocks forever (or until the socket is removed). Each
/// accepted connection spawns a thread that reads bytes and sends them to
/// the audio engine's channel.
pub fn listen(socket_path: &Path, tx: mpsc::Sender<u8>) -> Result<(), String> {
    // Remove stale socket if it exists
    if socket_path.exists() {
        fs::remove_file(socket_path)
            .map_err(|e| format!("failed to remove stale socket {}: {e}", socket_path.display()))?;
    }

    let listener = UnixListener::bind(socket_path)
        .map_err(|e| format!("failed to bind {}: {e}", socket_path.display()))?;

    eprintln!("Listening on {}", socket_path.display());
    eprintln!("Send bytes with: echo -n 'hello' | socat - UNIX:{}", socket_path.display());

    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let tx = tx.clone();
                thread::spawn(move || {
                    handle_connection(stream, tx);
                });
            }
            Err(e) => {
                eprintln!("Accept error: {e}");
            }
        }
    }

    Ok(())
}

fn handle_connection(mut stream: std::os::unix::net::UnixStream, tx: mpsc::Sender<u8>) {
    let mut buf = [0u8; 4096];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break, // connection closed
            Ok(n) => {
                for &byte in &buf[..n] {
                    if tx.send(byte).is_err() {
                        return; // audio engine shut down
                    }
                }
            }
            Err(e) => {
                eprintln!("Read error: {e}");
                break;
            }
        }
    }
}
