use anyhow::{Context as _, Result, ensure};
use url::Url;

pub fn stack_url(typed: &str) -> Result<String> {
    let typed = typed.trim();
    ensure!(!typed.is_empty(), "Enter your Foundry stack’s URL.");
    ensure!(
        !typed.contains(char::is_control),
        "Enter the stack address on one line."
    );
    let url = if typed.contains("://") {
        typed.to_owned()
    } else {
        format!("https://{typed}")
    };
    let stack = Url::parse(&url)
        .ok()
        .filter(|u| matches!(u.scheme(), "https" | "http") && u.host().is_some())
        .context("That isn’t a web address. Copy your Foundry stack’s URL from the browser.")?;
    ensure!(
        stack.username().is_empty() && stack.password().is_none(),
        "Remove the username and password from the Foundry URL. Enter the token separately."
    );
    ensure!(
        stack.scheme() == "https" || matches!(stack.host_str(), Some("127.0.0.1" | "[::1]")),
        "Use HTTPS for your Foundry stack."
    );
    Ok(stack.origin().ascii_serialization())
}

pub fn token(raw: &str) -> Result<&str> {
    let token = raw.trim();
    ensure!(
        !token.is_empty() && token.bytes().all(|b| b.is_ascii_graphic()),
        "Paste a Foundry token without spaces."
    );
    Ok(token)
}
