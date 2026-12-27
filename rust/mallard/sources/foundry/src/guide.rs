use chrono::{DateTime, FixedOffset};

pub(super) fn for_question(now: DateTime<FixedOffset>) -> String {
    let local = now.date_naive();
    let offset = now.offset();
    let utc = now.naive_utc().date();
    format!(
        "The source is Palantir Foundry. Use Spark SQL and write values directly in SQL. Foundry does not support query parameters. Each query uses Foundry compute. Keep reads few and small. Aggregate or use LIMIT, with at most 100 rows for previews.

Pass a known full path to context for columns or query it directly for data. For schema alone, use only context. Skip DESCRIBE, SHOW and SQL previews. To find a path, use context to browse Datasets by space, project and folder or Ontology by ontology and object type. Follow the returned paths and use the exact table reference. Quote dataset and virtual table paths with backticks, as in SELECT * FROM `/Space/Project/folder/dataset` LIMIT 10. Query backquoted object type RIDs separately with Ontology SQL.

Prefer deterministic SQL so Foundry can reuse results for up to 24 hours. For the same read, reuse the exact SQL including whitespace. The cached field cannot tell you whether Foundry reused a result. Avoid CURRENT_DATE, CURRENT_TIMESTAMP, NOW(), UNIX_TIMESTAMP(), RAND() and UUID() unless the user needs a live clock, randomness or that exact SQL. Break ranking ties with a stable key when available.

Today is DATE '{local}' locally (current offset UTC{offset}) and DATE '{utc}' in UTC. Resolve calendar terms like yesterday to fixed DATE or TIMESTAMP literals in the requested time zone. Use inclusive starts and exclusive ends for ranges. State the dates and time zone when they matter. Preserve exact rolling windows and SQL the user asks you to run verbatim."
    )
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;

    #[test]
    fn calendar_tracks_local_and_utc_midnight_without_a_ticking_clock() {
        let midnight = DateTime::parse_from_rfc3339("2028-03-01T00:00:00+05:30").unwrap();
        let before = for_question(midnight - Duration::seconds(1));
        let local = for_question(midnight);
        let utc = for_question(midnight + Duration::minutes(330));

        assert!(!before.contains("2028-03-01"));
        assert!(local.contains("DATE '2028-03-01'"));
        assert!(local.contains("UTC+05:30"));
        assert!(local.contains("DATE '2028-02-29'"));
        assert_eq!(local, for_question(midnight + Duration::minutes(329)));
        assert!(!utc.contains("2028-02-29"));
    }
}
