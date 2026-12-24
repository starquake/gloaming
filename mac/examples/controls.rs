//! The controls of the macOS editor as JSON, for the test that holds the
//! two editors to each other (`e2e/test_parity.py`).
//!
//! Reads a list of `{"generator": …, "settings": …}` from standard input and
//! prints one of `{"groups": …, "settings": …}`: the groups of controls the
//! editor shows for each, and the settings as it fills them in.

use gloaming_mac::controls;
use serde_json::{Value, json};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let scenes: Vec<Value> = serde_json::from_reader(std::io::stdin())?;
    let described: Vec<Value> = scenes
        .iter()
        .map(|scene| {
            let generator = scene["generator"].as_str().unwrap_or_default();
            json!({
                "groups": controls::groups(generator, &scene["settings"]),
                "settings": controls::normalized(generator, &scene["settings"]),
            })
        })
        .collect();
    println!("{}", serde_json::to_string(&described)?);
    Ok(())
}
