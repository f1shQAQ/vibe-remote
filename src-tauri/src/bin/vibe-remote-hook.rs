//! Started by an agent whenever it needs permission. Passes the question to the running app and prints the answer.
//! Whenever anything is missing it stays silent, and the agent shows its own prompt.
use std::io::Read;
use std::time::Duration;
use vibe_remote_core::{bridge, integrations, paths};

fn ask(agent: integrations::Agent) -> Option<String> {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).ok()?;
    let request = integrations::describe(agent, &serde_json::from_str(input.trim_start_matches('\u{feff}')).ok()?)?;
    let address = serde_json::from_str(&std::fs::read_to_string(paths::bridge_file()).ok()?).ok()?;
    let decision = bridge::ask(&address, &request, Duration::from_secs(310))?;
    Some(integrations::answer(decision)?.to_string())
}

fn main() {
    let arg = std::env::args().nth(1).unwrap_or_default();
    if let Some(agent) = integrations::Agent::parse(&arg) {
        if let Some(answer) = ask(agent) {
            println!("{answer}");
        }
    } else if arg == "uninstall" {
        for agent in integrations::Agent::ALL {
            if let Err(e) = integrations::disconnect(&agent.file()) {
                eprintln!("{e}");
            }
        }
    } else {
        eprintln!("usage: vibe-remote-hook claude|codex|uninstall");
    }
}
