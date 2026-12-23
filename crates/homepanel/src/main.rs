use std::{env, error::Error, process::ExitCode};

use tracing_subscriber::EnvFilter;

const USAGE: &str = "Usage: homepanel agent | web | release-fan | --version";

type RunResult = Result<(), Box<dyn Error>>;

fn main() -> ExitCode {
    let argument = env::args().nth(1).unwrap_or_default();
    let result = match argument.as_str() {
        "agent" => run_agent(),
        "web" => run_web(),
        "release-fan" => release_fan(),
        "--version" => {
            println!("homepanel {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    if let Err(error) = result {
        eprintln!("homepanel {argument} stopped: {error}");
        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}

#[tokio::main]
async fn run_agent() -> RunResult {
    start_logging();
    homepanel_agent::run().await?;

    Ok(())
}

fn release_fan() -> RunResult {
    start_logging();
    homepanel_agent::release_fan()?;

    Ok(())
}

#[tokio::main]
async fn run_web() -> RunResult {
    start_logging();
    homepanel_web::run().await?;

    Ok(())
}

/// journald adds the time, and stores colour codes as text.
fn start_logging() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));

    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .without_time()
        .init();
}
