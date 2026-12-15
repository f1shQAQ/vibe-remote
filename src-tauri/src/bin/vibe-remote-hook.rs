//! Started by an agent whenever it needs permission. Passes the question to the running app and prints the answer.
//! Whenever anything is missing it stays silent, and the agent shows its own prompt.
use std::io::Read;
use std::time::Duration;
use vibe_remote_core::{antigravity, bridge, config::Config, integrations, paths};

fn input() -> Option<serde_json::Value> {
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

/// `None` if the app is not running or anything else is in the way.
fn ask(request: &bridge::Request) -> Option<bridge::Decision> {
    let address = serde_json::from_str(&std::fs::read_to_string(paths::bridge_file()).ok()?).ok()?;
    bridge::ask(&address, request, Duration::from_secs(310))
}

fn decide(agent: integrations::Agent) -> Option<bridge::Decision> {
    let input = input()?;
    let request = if agent == integrations::Agent::Antigravity {
        let (config, _) = Config::load(&paths::config_file());
        antigravity::describe(&input, &antigravity::Rules::load(config.antigravity_all_commands))
    } else {
        integrations::describe(agent, &input)
    };
    ask(&request?)
}

fn main() {
    let arg = std::env::args().nth(1).unwrap_or_default();
    if let Some(agent) = integrations::Agent::parse(&arg) {
        let decision = decide(agent).unwrap_or(bridge::Decision::None);
        if agent == integrations::Agent::Antigravity {
            println!("{}", antigravity::answer(decision));
        } else if let Some(answer) = integrations::answer(decision) {
            println!("{answer}");
        }
    } else if arg == "uninstall" {
        for agent in integrations::Agent::ALL {
            if let Err(e) = integrations::disconnect(agent, &agent.file()) {
                eprintln!("{e}");
            }
        }
    } else {
        eprintln!("usage: vibe-remote-hook claude|codex|antigravity|uninstall");
    }
}
