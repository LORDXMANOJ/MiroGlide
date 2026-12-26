//! Automation: one step of a saved sequence. Sequences are stored by the frontend in the
//! settings store (`tools.automations`); the window runs them step by step so it can show
//! progress and stop part-way. "Wait" steps are timed in the window, not here.

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum AutomationStep {
    Tap { x: u32, y: u32 },
    Text { text: String },
    Keyevent { code: String },
    Wait { ms: u64 },
    Shell { command: String },
}

/// Quotes a string for the phone's shell: wraps in '…' and escapes inner quotes.
pub fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn valid_keycode(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= 48
        && code
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Turns a step into the shell command it runs (None for waits).
pub fn step_command(step: &AutomationStep) -> Result<Option<String>, String> {
    Ok(match step {
        AutomationStep::Tap { x, y } => {
            if *x > 20000 || *y > 20000 {
                return Err("That tap is outside the screen.".into());
            }
            Some(format!("input tap {x} {y}"))
        }
        AutomationStep::Text { text } => {
            if text.is_empty() || text.len() > 1000 {
                return Err("Type some text for this step (up to 1000 characters).".into());
            }
            // `input text` reads %s as a space.
            Some(format!("input text {}", shell_quote(&text.replace(' ', "%s"))))
        }
        AutomationStep::Keyevent { code } => {
            let code = code.trim();
            if !valid_keycode(code) {
                return Err("Use a key number like 3 or a name like KEYCODE_HOME.".into());
            }
            Some(format!("input keyevent {code}"))
        }
        AutomationStep::Wait { .. } => None,
        AutomationStep::Shell { command } => {
            if command.trim().is_empty() {
                return Err("This step has no command.".into());
            }
            Some(command.trim().to_string())
        }
    })
}

pub async fn run_step(serial: &str, step: &AutomationStep) -> Result<String, String> {
    super::check_serial(serial)?;
    let Some(command) = step_command(step)? else {
        return Ok(String::new());
    };
    let res = super::run_shell(serial, &command).await?;
    match res.exit_code {
        Some(0) | None => Ok(res.stdout),
        Some(code) => Err(if res.stderr.is_empty() {
            format!("The step failed (exit code {code}).")
        } else {
            res.stderr
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands() {
        let t = AutomationStep::Text {
            text: "it's me".into(),
        };
        assert_eq!(
            step_command(&t).unwrap().unwrap(),
            "input text 'it'\\''s%sme'"
        );
        let k = AutomationStep::Keyevent {
            code: "KEYCODE_HOME".into(),
        };
        assert_eq!(step_command(&k).unwrap().unwrap(), "input keyevent KEYCODE_HOME");
        let bad = AutomationStep::Keyevent {
            code: "3; reboot".into(),
        };
        assert!(step_command(&bad).is_err());
        assert!(step_command(&AutomationStep::Wait { ms: 10 }).unwrap().is_none());
        let v: AutomationStep = serde_json::from_str(r#"{"kind":"tap","x":10,"y":20}"#).unwrap();
        assert_eq!(step_command(&v).unwrap().unwrap(), "input tap 10 20");
    }
}
