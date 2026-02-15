use std::env;
use std::fs;
use std::io::{self, BufWriter, Read, Write};
use std::path::PathBuf;
use std::process;

mod audio;
mod encoding;
mod server;
mod synth;
mod wav;

/// Shared options for tone generation.
struct ToneOpts {
    tone_ms: u32,
    gap_ms: u32,
    sample_rate: u32,
    volume: f32,
}

impl Default for ToneOpts {
    fn default() -> Self {
        Self {
            tone_ms: 150,
            gap_ms: 30,
            sample_rate: 44100,
            volume: 0.3,
        }
    }
}

enum Command {
    Encode {
        tone: ToneOpts,
        input: Option<PathBuf>,
        output: Option<PathBuf>, // None = stdout
    },
    Serve {
        tone: ToneOpts,
        socket: PathBuf,
    },
    Stream {
        tone: ToneOpts,
    },
    Map,
}

fn print_usage() {
    eprintln!(
        "Usage: keybeep <COMMAND> [OPTIONS]

Encode bytes as audible multi-tone sequences using DTMF-inspired
prime-number frequencies.

Commands:
  encode [INPUT]       Encode a file to WAV (default if no command given)
  serve                Run as daemon, listen on a Unix socket
  stream               Read stdin and play tones in real time
  --map                Print the frequency encoding table

Encode options:
  [INPUT]              Input file path (reads stdin if omitted)
  -o, --output <FILE>  Output WAV file [default: output.wav]
                       Use '-' for stdout

Serve options:
  -s, --socket <PATH>  Unix socket path [default: $XDG_RUNTIME_DIR/keybeep.sock]

Common options:
  -d, --duration <MS>  Tone duration per byte in ms [default: 150]
  -g, --gap <MS>       Silent gap between tones in ms [default: 30]
  -r, --rate <HZ>      Audio sample rate [default: 44100]
  -v, --volume <LEVEL> Volume 0.0-1.0 [default: 0.3]
  -h, --help           Print this help message"
    );
}

fn parse_args() -> Result<Command, String> {
    let args: Vec<String> = env::args().collect();
    let mut tone = ToneOpts::default();
    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = Some(PathBuf::from("output.wav"));
    let mut socket: Option<PathBuf> = None;
    let mut subcommand: Option<String> = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print_usage();
                process::exit(0);
            }
            "--map" => {
                return Ok(Command::Map);
            }
            "encode" | "serve" | "stream" if subcommand.is_none() => {
                subcommand = Some(args[i].clone());
            }
            "-o" | "--output" => {
                i += 1;
                let val = args.get(i).ok_or("--output requires a value")?;
                output = if val == "-" {
                    None
                } else {
                    Some(PathBuf::from(val))
                };
            }
            "-s" | "--socket" => {
                i += 1;
                let val = args.get(i).ok_or("--socket requires a value")?;
                socket = Some(PathBuf::from(val));
            }
            "-d" | "--duration" => {
                i += 1;
                let val = args.get(i).ok_or("--duration requires a value")?;
                tone.tone_ms = val
                    .parse()
                    .map_err(|_| format!("invalid duration: {val}"))?;
            }
            "-g" | "--gap" => {
                i += 1;
                let val = args.get(i).ok_or("--gap requires a value")?;
                tone.gap_ms = val.parse().map_err(|_| format!("invalid gap: {val}"))?;
            }
            "-r" | "--rate" => {
                i += 1;
                let val = args.get(i).ok_or("--rate requires a value")?;
                tone.sample_rate = val.parse().map_err(|_| format!("invalid rate: {val}"))?;
            }
            "-v" | "--volume" => {
                i += 1;
                let val = args.get(i).ok_or("--volume requires a value")?;
                tone.volume = val
                    .parse()
                    .map_err(|_| format!("invalid volume: {val}"))?;
                if !(0.0..=1.0).contains(&tone.volume) {
                    return Err("volume must be between 0.0 and 1.0".into());
                }
            }
            arg if arg.starts_with('-') => {
                return Err(format!("unknown option: {arg}"));
            }
            arg => {
                if input.is_some() {
                    return Err("multiple input files not supported".into());
                }
                input = Some(PathBuf::from(arg));
            }
        }
        i += 1;
    }

    match subcommand.as_deref() {
        Some("serve") => Ok(Command::Serve {
            tone,
            socket: socket.unwrap_or_else(server::default_socket_path),
        }),
        Some("stream") => Ok(Command::Stream { tone }),
        _ => Ok(Command::Encode {
            tone,
            input,
            output,
        }),
    }
}

fn main() {
    let cmd = match parse_args() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Error: {e}");
            eprintln!();
            print_usage();
            process::exit(1);
        }
    };

    match cmd {
        Command::Map => encoding::print_map(),
        Command::Encode {
            tone,
            input,
            output,
        } => run_encode(tone, input, output),
        Command::Serve { tone, socket } => run_serve(tone, socket),
        Command::Stream { tone } => run_stream(tone),
    }
}

// -- Encode (existing WAV generation) --

fn run_encode(tone: ToneOpts, input: Option<PathBuf>, output: Option<PathBuf>) {
    let input_data = match &input {
        Some(path) => fs::read(path).unwrap_or_else(|e| {
            eprintln!("Error reading {}: {e}", path.display());
            process::exit(1);
        }),
        None => {
            eprintln!("Reading from stdin (Ctrl+D to end)...");
            let mut buf = Vec::new();
            io::stdin().read_to_end(&mut buf).unwrap_or_else(|e| {
                eprintln!("Error reading stdin: {e}");
                process::exit(1);
            });
            buf
        }
    };

    if input_data.is_empty() {
        eprintln!("Warning: input is empty");
        return;
    }

    eprintln!("Encoding {} bytes...", input_data.len());

    let samples = synth::generate_audio(
        &input_data,
        tone.sample_rate,
        tone.tone_ms,
        tone.gap_ms,
        tone.volume,
    );

    let write_result = match &output {
        Some(path) => {
            let file = fs::File::create(path).unwrap_or_else(|e| {
                eprintln!("Error creating {}: {e}", path.display());
                process::exit(1);
            });
            let mut writer = BufWriter::new(file);
            wav::write_wav(&mut writer, &samples, tone.sample_rate)
        }
        None => {
            let stdout = io::stdout().lock();
            let mut writer = BufWriter::new(stdout);
            let result = wav::write_wav(&mut writer, &samples, tone.sample_rate);
            writer.flush().ok();
            result
        }
    };

    write_result.unwrap_or_else(|e| {
        eprintln!("Error writing WAV: {e}");
        process::exit(1);
    });

    let duration_secs = samples.len() as f64 / tone.sample_rate as f64;
    let dest = match &output {
        Some(path) => path.display().to_string(),
        None => "stdout".to_string(),
    };
    eprintln!(
        "Wrote {dest} ({:.1}s, {} samples)",
        duration_secs,
        samples.len()
    );
}

// -- Serve (daemon mode) --

fn run_serve(tone: ToneOpts, socket: PathBuf) {
    let (_engine, tx) =
        audio::AudioEngine::start(tone.sample_rate, tone.tone_ms, tone.gap_ms, tone.volume)
            .unwrap_or_else(|e| {
                eprintln!("Audio engine error: {e}");
                process::exit(1);
            });

    server::listen(&socket, tx).unwrap_or_else(|e| {
        eprintln!("Server error: {e}");
        process::exit(1);
    });
}

// -- Stream (stdin real-time playback) --

fn run_stream(tone: ToneOpts) {
    let (_engine, tx) =
        audio::AudioEngine::start(tone.sample_rate, tone.tone_ms, tone.gap_ms, tone.volume)
            .unwrap_or_else(|e| {
                eprintln!("Audio engine error: {e}");
                process::exit(1);
            });

    eprintln!("Streaming from stdin (Ctrl+D to end)...");

    let stdin = io::stdin();
    let mut handle = stdin.lock();
    let mut buf = [0u8; 4096];

    loop {
        match handle.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                for &byte in &buf[..n] {
                    if tx.send(byte).is_err() {
                        return;
                    }
                }
            }
            Err(e) => {
                eprintln!("Read error: {e}");
                process::exit(1);
            }
        }
    }

    // Wait for queued tones to finish playing.
    // Rough estimate: each byte takes tone_ms + gap_ms.
    // We don't know exactly how many are queued, so just wait a reasonable time.
    std::thread::sleep(std::time::Duration::from_secs(2));
}
