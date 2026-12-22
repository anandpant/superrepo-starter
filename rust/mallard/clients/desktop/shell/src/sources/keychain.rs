use std::{
    collections::HashMap,
    io::Write as _,
    process::{Command, Output, Stdio},
    sync::Mutex,
};

use anyhow::{Result, anyhow, bail};

pub const SERVICE: &str = "mallard";

static MEMORY: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

#[doc(hidden)]
pub fn use_memory_for_tests() {
    MEMORY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_default();
}

fn memory<T>(use_it: impl FnOnce(&mut HashMap<String, String>) -> T) -> Option<T> {
    MEMORY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_mut()
        .map(use_it)
}

pub fn get(account: &str) -> Result<Option<String>> {
    if let Some(found) = memory(|m| m.get(account).cloned()) {
        return Ok(found);
    }
    platform::get(account)
}

pub fn set(account: &str, label: &str, secret: &str) -> Result<()> {
    if memory(|m| m.insert(account.to_owned(), secret.to_owned())).is_some() {
        return Ok(());
    }
    platform::set(account, label, secret)?;
    match platform::get(account) {
        Ok(Some(stored)) if stored == secret => Ok(()),
        Ok(_) => bail!(
            "{} didn’t keep the key. Unlock it and save the key again.",
            platform::NAME
        ),
        Err(err) => Err(err),
    }
}

pub fn delete(account: &str) -> Result<()> {
    if memory(|m| m.remove(account)).is_some() {
        return Ok(());
    }
    platform::delete(account)
}

fn run(program: &str, args: &[&str], stdin: Option<&str>) -> Result<Output> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| anyhow!("{}", platform::MISSING))?;
    if let Some(input) = stdin
        && let Some(mut pipe) = child.stdin.take()
    {
        pipe.write_all(input.as_bytes())?;
    }
    Ok(child.wait_with_output()?)
}

fn unusable() -> anyhow::Error {
    anyhow!("{}", platform::UNUSABLE)
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;

    pub const NAME: &str = "The macOS keychain";
    pub const MISSING: &str =
        "Couldn’t run /usr/bin/security to use the macOS keychain. Check that macOS is intact.";
    pub const UNUSABLE: &str = "Couldn’t use the macOS keychain. Unlock your login keychain in Keychain Access, then try again.";
    const TOOL: &str = "/usr/bin/security";
    const NOT_FOUND: i32 = 44;

    pub fn get(account: &str) -> Result<Option<String>> {
        let out = run(
            TOOL,
            &["find-generic-password", "-s", SERVICE, "-a", account, "-w"],
            None,
        )?;
        match out.status.code() {
            Some(0) => {
                let secret = String::from_utf8(out.stdout).map_err(|_| unusable())?;
                Ok(Some(secret.trim_end_matches('\n').to_owned()))
            }
            Some(NOT_FOUND) => Ok(None),
            _ => Err(unusable()),
        }
    }

    pub fn set(account: &str, label: &str, secret: &str) -> Result<()> {
        if [account, label, secret].iter().any(|text| {
            text.chars()
                .any(|c| c == '\'' || c == '\\' || c.is_control())
        }) {
            bail!(
                "That key contains a quote, backslash or control character. Check that you pasted only the key."
            );
        }
        let line = format!(
            "add-generic-password -U -s {} -a {} -l {} -w {}\n",
            quote(SERVICE),
            quote(account),
            quote(label),
            quote(secret)
        );
        if line.len() >= 4_000 {
            bail!("That key is too long. Check that you pasted only the key.");
        }
        let out = run(TOOL, &["-i"], Some(&line))?;
        if !out.status.success() {
            return Err(unusable());
        }
        Ok(())
    }

    pub fn delete(account: &str) -> Result<()> {
        let out = run(
            TOOL,
            &["delete-generic-password", "-s", SERVICE, "-a", account],
            None,
        )?;
        match out.status.code() {
            Some(0 | NOT_FOUND) => Ok(()),
            _ => Err(unusable()),
        }
    }

    fn quote(text: &str) -> String {
        format!("'{text}'")
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;

    pub const NAME: &str = "Your keyring";
    pub const MISSING: &str = "Couldn’t run secret-tool to use your keyring. Install libsecret-tools (it provides secret-tool) and a Secret Service keyring such as GNOME Keyring or KWallet, then try again.";
    pub const UNUSABLE: &str = "Couldn’t use your keyring through Secret Service. Check that a keyring such as GNOME Keyring or KWallet is running and unlocked, then try again.";
    const TOOL: &str = "secret-tool";

    pub fn get(account: &str) -> Result<Option<String>> {
        let out = run(
            TOOL,
            &["lookup", "service", SERVICE, "account", account],
            None,
        )?;
        if out.status.success() {
            let secret = String::from_utf8(out.stdout).map_err(|_| unusable())?;
            return Ok(Some(secret));
        }
        if missing(&out, account)? {
            return Ok(None);
        }
        Err(unusable())
    }

    fn missing(out: &Output, account: &str) -> Result<bool> {
        if out.status.code() != Some(1) || !out.stderr.is_empty() {
            return Ok(false);
        }
        let found = run(
            TOOL,
            &["search", "service", SERVICE, "account", account],
            None,
        )?;
        Ok(found.status.success() && found.stdout.is_empty())
    }

    pub fn set(account: &str, label: &str, secret: &str) -> Result<()> {
        let label = format!("--label={label}");
        let out = run(
            TOOL,
            &["store", &label, "service", SERVICE, "account", account],
            Some(secret),
        )?;
        if !out.status.success() {
            return Err(unusable());
        }
        Ok(())
    }

    pub fn delete(account: &str) -> Result<()> {
        let out = run(
            TOOL,
            &["clear", "service", SERVICE, "account", account],
            None,
        )?;
        if out.status.success() || missing(&out, account)? {
            return Ok(());
        }
        Err(unusable())
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
mod platform {
    use super::*;

    pub const NAME: &str = "The credential store";
    pub const MISSING: &str = UNUSABLE;
    pub const UNUSABLE: &str =
        "Mallard can keep API keys only in the macOS keychain or a Linux Secret Service keyring.";

    pub fn get(_: &str) -> Result<Option<String>> {
        Err(unusable())
    }

    pub fn set(_: &str, _: &str, _: &str) -> Result<()> {
        Err(unusable())
    }

    pub fn delete(_: &str) -> Result<()> {
        Err(unusable())
    }
}
