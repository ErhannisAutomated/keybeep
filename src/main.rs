use std::env;
use std::fs;
use std::io::{self, BufWriter, Read, Write};
use std::path::PathBuf;
use std::process;

mod encoding;
mod synth;
mod wav;

struct Config {
    input: Option<PathBuf>,
    output: Option<PathBuf>, // None = stdout
    tone_ms: u32,
    gap_ms: u32,
    sample_rate: u32,
    volume: f32,
    show_map: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            input: None,
            output: Some(PathBuf::from("output.wav")),
            tone_ms: 150,
            gap_ms: 30,
            sample_rate: 44100,
            volume: 0.3,
            show_map: false,
        }
    }
}

fn print_usage() {
    eprintln!(
        "Usage: keybeep [OPTIONS] [INPUT]

Encode file bytes as audible multi-tone sequences.

Each byte produces a chord of three sine waves (low, mid, high)
derived from its bit pattern, using non-harmonically-related
prime-number frequencies inspired by DTMF.

Arguments:
  [INPUT]              Input file path (reads stdin if omitted)

Options:
  -o, --output <FILE>  Output WAV file [default: output.wav]
                       Use '-' for stdout
  -d, --duration <MS>  Tone duration per byte in ms [default: 150]
  -g, --gap <MS>       Silent gap between tones in ms [default: 30]
  -r, --rate <HZ>      Audio sample rate [default: 44100]
  -v, --volume <LEVEL> Volume 0.0-1.0 [default: 0.3]
      --map            Print the frequency encoding table and exit
  -h, --help           Print this help message"
    );
}

fn parse_args() -> Result<Config, String> {
    let args: Vec<String> = env::args().collect();
    let mut config = Config::default();
    let mut i = 1;

    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print_usage();
                process::exit(0);
            }
            "--map" => {
                config.show_map = true;
            }
            "-o" | "--output" => {
                i += 1;
                let val = args.get(i).ok_or("--output requires a value")?;
                config.output = if val == "-" { None } else { Some(PathBuf::from(val)) };
            }
            "-d" | "--duration" => {
                i += 1;
                let val = args.get(i).ok_or("--duration requires a value")?;
                config.tone_ms = val
                    .parse()
                    .map_err(|_| format!("invalid duration: {val}"))?;
            }
            "-g" | "--gap" => {
                i += 1;
                let val = args.get(i).ok_or("--gap requires a value")?;
                config.gap_ms = val.parse().map_err(|_| format!("invalid gap: {val}"))?;
            }
            "-r" | "--rate" => {
                i += 1;
                let val = args.get(i).ok_or("--rate requires a value")?;
                config.sample_rate = val.parse().map_err(|_| format!("invalid rate: {val}"))?;
            }
            "-v" | "--volume" => {
                i += 1;
                let val = args.get(i).ok_or("--volume requires a value")?;
                config.volume = val
                    .parse()
                    .map_err(|_| format!("invalid volume: {val}"))?;
                if !(0.0..=1.0).contains(&config.volume) {
                    return Err("volume must be between 0.0 and 1.0".into());
                }
            }
            arg if arg.starts_with('-') => {
                return Err(format!("unknown option: {arg}"));
            }
            arg => {
                if config.input.is_some() {
                    return Err("multiple input files not supported".into());
                }
                config.input = Some(PathBuf::from(arg));
            }
        }
        i += 1;
    }

    Ok(config)
}

fn main() {
    let config = match parse_args() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Error: {e}");
            eprintln!();
            print_usage();
            process::exit(1);
        }
    };

    if config.show_map {
        encoding::print_map();
        return;
    }

    // Read input
    let input_data = match &config.input {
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
        config.sample_rate,
        config.tone_ms,
        config.gap_ms,
        config.volume,
    );

    let write_result = match &config.output {
        Some(path) => {
            let file = fs::File::create(path).unwrap_or_else(|e| {
                eprintln!("Error creating {}: {e}", path.display());
                process::exit(1);
            });
            let mut writer = BufWriter::new(file);
            wav::write_wav(&mut writer, &samples, config.sample_rate)
        }
        None => {
            let stdout = io::stdout().lock();
            let mut writer = BufWriter::new(stdout);
            let result = wav::write_wav(&mut writer, &samples, config.sample_rate);
            writer.flush().ok();
            result
        }
    };

    write_result.unwrap_or_else(|e| {
        eprintln!("Error writing WAV: {e}");
        process::exit(1);
    });

    let duration_secs = samples.len() as f64 / config.sample_rate as f64;
    let dest = match &config.output {
        Some(path) => path.display().to_string(),
        None => "stdout".to_string(),
    };
    eprintln!("Wrote {dest} ({:.1}s, {} samples)", duration_secs, samples.len());
}
