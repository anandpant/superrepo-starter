#[derive(Clone)]
struct Tokens<'a>(&'a str);

impl<'a> Iterator for Tokens<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let sql = self.0.trim_start();
            let mut chars = sql.chars();
            let first = chars.next()?;
            if sql.starts_with("--") {
                chars.find(|c| matches!(c, '\r' | '\n'));
                self.0 = chars.as_str();
                continue;
            }
            if sql.starts_with("/*") {
                chars.next();
                let mut depth = 1;
                while let Some(c) = chars.next() {
                    if c == '/' && chars.as_str().starts_with('*') {
                        chars.next();
                        depth += 1;
                    } else if c == '*' && chars.as_str().starts_with('/') {
                        chars.next();
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                }
                self.0 = chars.as_str();
                continue;
            }
            let raw = matches!(first, 'r' | 'R') && chars.as_str().starts_with(['\'', '"']);
            let quote = if raw { chars.next()? } else { first };
            if matches!(quote, '\'' | '"' | '`') {
                while let Some(c) = chars.next() {
                    if c == quote {
                        if !chars.as_str().starts_with(quote) {
                            break;
                        }
                        chars.next();
                    } else if !raw && quote != '`' && c == '\\' {
                        chars.next();
                    }
                }
            } else {
                let word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$');
                if word(first) {
                    self.0 = chars.as_str().trim_start_matches(word);
                    return Some(&sql[..sql.len() - self.0.len()]);
                }
            }
            self.0 = chars.as_str();
            return Some(&sql[..sql.len() - self.0.len()]);
        }
    }
}

pub(super) fn uses_ontology(sql: &str) -> bool {
    Tokens(sql).any(|s| s.starts_with("`ri.ontology.main.object-type.") && s.ends_with('`'))
}

pub fn cache_risk(sql: &str) -> Option<&'static str> {
    const CLOCK: &[&str] = &[
        "CURRENT_DATE",
        "CURRENT_TIMESTAMP",
        "CURRENT_TIME",
        "LOCALTIMESTAMP",
    ];
    const FUNCTIONS: &[&str] = &[
        "NOW",
        "CURDATE",
        "UNIX_TIMESTAMP",
        "RAND",
        "RANDN",
        "RANDOM",
        "UUID",
    ];
    let mut tokens = Tokens(sql);
    let mut qualified = false;
    while let Some(token) = tokens.next() {
        if !qualified {
            if let Some(name) = CLOCK.iter().find(|name| token.eq_ignore_ascii_case(name)) {
                return Some(name);
            }
            if let Some(name) = FUNCTIONS
                .iter()
                .find(|name| token.eq_ignore_ascii_case(name))
            {
                let mut args = tokens.clone();
                if args.next() == Some("(") && args.next() == Some(")") {
                    return Some(name);
                }
            }
        }
        qualified = token == "." || token.eq_ignore_ascii_case("as");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_live_values_but_ignores_names_seeds_and_literals() {
        for (sql, name) in [
            ("SELECT CuRrEnT_dAtE", "CURRENT_DATE"),
            ("SELECT now /* nested /* comment */ */ ( )", "NOW"),
            ("SELECT unix_timestamp( -- clock\r\n )", "UNIX_TIMESTAMP"),
            (
                "SELECT 1 -- clock\r, current_timestamp()",
                "CURRENT_TIMESTAMP",
            ),
            ("SELECT uuid(), rand()", "UUID"),
            ("SELECT rand(3), RAND()", "RAND"),
            ("SELECT r'\\', curdate()", "CURDATE"),
        ] {
            assert_eq!(cache_risk(sql), Some(name), "{sql}");
        }
        for sql in [
            "SELECT unix_timestamp(event_time), rand(42), randn(-1)",
            "SELECT current_date_key, écurrent_date, 1 AS current_date",
            "SELECT t.current_timestamp, t.now(), `rand()`, uuid FROM `/now()`",
            "SELECT 'NOW()', 'it''s RAND()', \"uuid()\", 'x\\' current_date'",
            "/* outer /* rand() */ NOW() */ SELECT 1 -- CURRENT_DATE",
            "SELECT DATE '2028-02-29'",
        ] {
            assert_eq!(cache_risk(sql), None, "{sql}");
        }
    }

    #[test]
    fn object_routes_require_a_quoted_reference_outside_comments_and_strings() {
        let object = "`ri.ontology.main.object-type.example`";
        assert!(uses_ontology(&format!("SELECT * FROM {object}")));
        assert!(uses_ontology(&format!("-- note\rSELECT * FROM {object}")));
        for sql in [
            format!("SELECT '{object}'"),
            format!("/* note /* nested */ {object} */ SELECT 1"),
            format!("SELECT * FROM `/Space/Project/{object}`"),
            format!("SELECT 1 -- {object}"),
        ] {
            assert!(!uses_ontology(&sql), "{sql}");
        }
    }
}
