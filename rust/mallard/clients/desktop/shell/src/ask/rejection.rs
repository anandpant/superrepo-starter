use mallard_agent_loop::ModelError;

use crate::sources::accounts::Kind;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Recovery {
    Replace(Kind),
    SpendLimits,
    Billing,
}

pub struct Rejection {
    pub(crate) message: String,
    pub(crate) recovery: Option<Recovery>,
}

impl Rejection {
    pub fn new(account: Kind, error: ModelError) -> Self {
        let anthropic = account == Kind::AnthropicApiKey;
        let provider = if anthropic { "Anthropic" } else { "Foundry" };
        let status = error.status.map_or_else(String::new, |n| format!(" ({n})"));
        let lower = error.message.to_ascii_lowercase();
        let has = |terms: &[&str]| terms.iter().any(|term| lower.contains(term));
        let (summary, recovery) = match (error.status, error.kind.as_str()) {
            _ if error.spend_limit() => {
                let scope = if lower.contains("workspace") {
                    "workspace "
                } else if lower.contains("organization") {
                    "organization "
                } else {
                    ""
                };
                (
                    format!("Your {provider} {scope}spend limit has been reached{status}."),
                    anthropic.then_some(Recovery::SpendLimits),
                )
            }
            (Some(402), _) | (_, "billing_error") => (
                format!("Check your {provider} billing details{status}."),
                anthropic.then_some(Recovery::Billing),
            ),
            _ if anthropic
                && has(&["credit balance", "insufficient credits", "out of credits"]) =>
            {
                (
                    format!("Your Anthropic account needs more credits{status}."),
                    Some(Recovery::Billing),
                )
            }
            (Some(401), _) if lower.starts_with("cors requests") => (
                format!(
                    "{provider} blocked this request under your organization’s security settings{status}."
                ),
                None,
            ),
            (Some(401), _) | (_, "authentication_error") => {
                return Self::credentials(account, &status);
            }
            _ if !anthropic
                && (error.kind.ends_with("DisabledForUser") || has(&["disabledforuser"])) =>
            {
                (
                    format!(
                        "Your Foundry account can’t use this model{status}. Choose another model."
                    ),
                    None,
                )
            }
            (Some(403), _) | (_, "permission_error") => (
                format!(
                    "{provider} denied access{status}. Check access to this model or choose another model."
                ),
                Some(Recovery::Replace(account)),
            ),
            (Some(400), _)
                if has(&[
                    "invalid api key",
                    "api key has expired",
                    "invalid x-api-key",
                    "expired api key",
                    "expired token",
                    "invalid token",
                ]) =>
            {
                return Self::credentials(account, &status);
            }
            (Some(413), _) | (_, "request_too_large") => (
                format!(
                    "The request is too large{status}. Start a new question with less context."
                ),
                None,
            ),
            _ if has(&[
                "prompt is too long",
                "context window",
                "too many input tokens",
            ]) =>
            {
                (
                    format!(
                        "This conversation is too long for the model{status}. Start a new question."
                    ),
                    None,
                )
            }
            (Some(404), _) | (_, "not_found_error") => (
                format!(
                    "{provider} couldn’t find the requested resource{status}. Check the selected model."
                ),
                None,
            ),
            (Some(429), _) | (_, "rate_limit_error") => (
                format!("{provider} is limiting requests{status}. Wait before sending again."),
                None,
            ),
            (Some(409), _) => (
                format!(
                    "The requested resource changed{status}. Check its current state before trying again."
                ),
                None,
            ),
            (Some(408 | 504), _) | (_, "timeout_error") => (
                format!("{provider} timed out{status}. Try again in a moment."),
                None,
            ),
            (Some(529), _) | (_, "overloaded_error") => (
                format!("{provider} is busy{status}. Try again later."),
                None,
            ),
            (Some(500..=599), _) | (_, "api_error") => (
                format!("{provider} encountered a server error{status}. Try again later."),
                None,
            ),
            (None, "") if !error.message.is_empty() => {
                return Self {
                    message: error.message,
                    recovery: None,
                };
            }
            _ => (format!("{provider} rejected the request{status}."), None),
        };
        let detail = if recovery == Some(Recovery::SpendLimits)
            && let Some((_, reset)) = error.message.split_once("You will regain access on ")
        {
            return Self {
                message: format!("{summary} Access resumes on {reset}"),
                recovery,
            };
        } else if !error.message.is_empty() {
            &error.message
        } else if !error.code.is_empty() {
            &error.code
        } else {
            &error.kind
        };
        let message = if detail.is_empty() {
            summary
        } else {
            format!("{summary} {detail}")
        };
        Self { message, recovery }
    }

    fn credentials(account: Kind, status: &str) -> Self {
        let message = match account {
            Kind::AnthropicApiKey => {
                format!("Anthropic rejected the API key{status}. Enter a current key.")
            }
            Kind::FoundryToken => {
                format!("Foundry rejected the token{status}. Enter a current token.")
            }
        };
        Self {
            message,
            recovery: Some(Recovery::Replace(account)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn anthropic(status: u16, detail: &str) -> Rejection {
        Rejection::new(
            Kind::AnthropicApiKey,
            mallard_model_http::response_error(Some(status), &json!({"error":{"message":detail}})),
        )
    }

    #[test]
    fn spend_limit_shows_scope_and_reset_without_suggesting_a_new_key() {
        let problem = anthropic(
            400,
            "You have reached your specified workspace API usage limits. You will regain access on 2031-05-01 at 00:00 UTC.",
        );
        assert_eq!(problem.recovery, Some(Recovery::SpendLimits));
        assert!(problem.message.contains("workspace spend limit"));
        assert!(problem.message.contains("2031-05-01 at 00:00 UTC"));
        let org = anthropic(400, "Organization spend limit reached");
        assert!(org.message.contains("organization spend limit"));
        let cap = mallard_model_http::response_error(
            Some(429),
            &json!({"error":{"type":"rate_limit_error","details":{"error_code":"enforced_spend_limit_reached"}}}),
        );
        assert_eq!(
            Rejection::new(Kind::AnthropicApiKey, cap).recovery,
            Some(Recovery::SpendLimits)
        );
    }

    #[test]
    fn billing_and_invalid_input_have_different_recoveries() {
        assert_eq!(
            anthropic(400, "Your credit balance is too low").recovery,
            Some(Recovery::Billing)
        );
        assert_eq!(
            anthropic(402, "Payment required").recovery,
            Some(Recovery::Billing)
        );
        let validation = anthropic(400, "Invalid tool schema");
        assert_eq!(validation.recovery, None);
        assert!(validation.message.contains("Invalid tool schema"));
        let foundry = mallard_model_http::response_error(
            Some(401),
            &json!({"errorName":"MissingCredentials","errorCode":"UNAUTHORIZED"}),
        );
        assert_eq!(
            Rejection::new(Kind::FoundryToken, foundry).recovery,
            Some(Recovery::Replace(Kind::FoundryToken))
        );
    }

    #[test]
    fn a_disabled_model_does_not_ask_for_a_new_foundry_token() {
        let error = mallard_model_http::response_error(
            Some(403),
            &json!({"errorName":"DisabledForUser","errorCode":"PERMISSION_DENIED"}),
        );
        let rejection = Rejection::new(Kind::FoundryToken, error);
        assert_eq!(rejection.recovery, None);
        assert!(rejection.message.contains("Choose another model"));
    }

    #[test]
    fn temporary_failures_and_context_limits_keep_their_own_guidance() {
        for (status, detail, expected) in [
            (400, "Prompt is too long", "new question"),
            (404, "Missing", "selected model"),
            (408, "", "timed out"),
            (409, "", "changed"),
            (413, "", "too large"),
            (429, "", "limiting requests"),
            (500, "", "server error"),
            (504, "", "timed out"),
            (529, "", "busy"),
        ] {
            let rejection = anthropic(status, detail);
            assert_eq!(rejection.recovery, None);
            assert!(
                rejection.message.contains(expected),
                "{}",
                rejection.message
            );
        }
        let stream = mallard_model_http::response_error(
            None,
            &json!({"error":{"type":"overloaded_error","message":"Overloaded"}}),
        );
        assert!(
            Rejection::new(Kind::AnthropicApiKey, stream)
                .message
                .contains("busy")
        );
    }
}
