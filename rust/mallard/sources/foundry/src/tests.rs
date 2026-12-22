use std::sync::Mutex;

#[path = "../test-support/stack.rs"]
mod stack;

use super::*;
use stack::{arrow, json};

const ID: &str = "query+fixture/with=padding";
const ESCAPED: &str = "query%2Bfixture%2Fwith%3Dpadding";

fn serve(
    answer: impl Fn(&str) -> (u16, String, Vec<u8>) + Send + 'static,
) -> (Foundry, stack::Seen) {
    let (url, seen) = stack::serve(answer);
    (Foundry::new(&url, stack::TOKEN).unwrap(), seen)
}

fn request(sql: &str, max_rows: u32) -> Query {
    Query {
        sql: sql.into(),
        max_rows: Some(max_rows),
        truncate: true,
        ..Query::default()
    }
}

#[tokio::test]
async fn a_query_runs_polls_and_reads_the_arrow_result_up_to_the_row_limit() {
    let polls = Arc::new(Mutex::new(0));
    let (foundry, seen) = serve(move |request| {
        if request.starts_with("POST /api/v2/sqlQueries/execute") {
            return json(200, &format!(r#"{{"type":"running","queryId":"{ID}"}}"#));
        }
        if request == format!("GET /api/v2/sqlQueries/{ESCAPED}/getStatus") {
            let mut polls = polls.lock().unwrap();
            *polls += 1;
            let kind = if *polls < 2 { "running" } else { "succeeded" };
            return json(200, &format!(r#"{{"type":"{kind}","queryId":"{ID}"}}"#));
        }
        if request == format!("GET /api/v2/sqlQueries/{ESCAPED}/getResults") {
            return (200, "application/octet-stream".into(), arrow(10));
        }
        json(404, r#"{"errorName":"NotFound"}"#)
    });

    let reply = foundry
        .query(request("SELECT n FROM `/Synthetic/numbers`", 7))
        .await
        .unwrap();
    let rows: usize = reply.batches.iter().map(|b| b.num_rows()).sum();
    assert_eq!((rows, reply.meta.truncated), (7, true));
    let whole = foundry
        .query(request("SELECT n FROM `/Synthetic/numbers`", 100))
        .await
        .unwrap();
    let rows: usize = whole.batches.iter().map(|b| b.num_rows()).sum();
    assert_eq!((rows, whole.meta.truncated), (10, false));
    let execute = &seen.lock().unwrap()[0];
    assert!(
        execute.ends_with(
            r#"{"query":"SELECT n FROM `/Synthetic/numbers`","serializationFormat":"ARROW"}"#
        ),
        "{execute}"
    );

    let limited = reply.json_rows(3, 1024).unwrap();
    assert_eq!(limited.rows.columns[0].data_type.as_deref(), Some("BIGINT"));
    assert_eq!(
        serde_json::to_string(&limited.rows.rows).unwrap(),
        "[[0],[1],[2]]"
    );
    assert!(limited.cut);
}

#[tokio::test]
async fn an_object_query_sends_a_row_limit_and_flags_a_result_that_fills_foundrys_cap() {
    let (foundry, seen) = serve(|request| {
        let rows = if request.contains(r#""rowLimit":10000"#) {
            10_000
        } else {
            8
        };
        (200, "application/octet-stream".into(), arrow(rows))
    });
    let objects =
        "SELECT * FROM `ri.ontology.main.object-type.00000000-0000-4000-8000-000000000001`";

    let mut read = Vec::new();
    for max_rows in [7, 100, 100_000] {
        let reply = foundry.query(request(objects, max_rows)).await.unwrap();
        let rows: usize = reply.batches.iter().map(|b| b.num_rows()).sum();
        read.push((rows, reply.meta.truncated));
    }
    assert_eq!(read, [(7, true), (8, false), (10_000, true)]);

    let refused = foundry
        .query(Query {
            sql: objects.into(),
            ..Query::default()
        })
        .await
        .err()
        .unwrap();
    assert_eq!(refused.downcast_ref::<Refused>().unwrap().status, 400);

    let seen = seen.lock().unwrap();
    for (sent, row_limit) in seen.iter().zip([8, 101, 10_000, 10_000]) {
        assert!(
            sent.starts_with("POST /api/v2/sqlQueries/executeOntology?preview=true")
                && sent.ends_with(&format!(r#""rowLimit":{row_limit}}}"#)),
            "{sent}"
        );
    }
}

#[tokio::test]
async fn failures_keep_foundrys_reason_and_a_dropped_query_is_cancelled() {
    let (foundry, seen) = serve(|request| {
        if request.contains("missing_column") {
            return json(
                200,
                r#"{"type":"failed","errorMessage":"[UNRESOLVED_COLUMN] missing_column cannot be resolved; line 1 pos 7"}"#,
            );
        }
        if request.starts_with("POST /api/v2/sqlQueries/execute") {
            return json(200, &format!(r#"{{"type":"running","queryId":"{ID}"}}"#));
        }
        if request.ends_with("/getStatus") {
            return json(200, &format!(r#"{{"type":"running","queryId":"{ID}"}}"#));
        }
        json(204, "")
    });

    let error = foundry
        .query(request(
            "SELECT missing_column FROM `/Synthetic/numbers`",
            5,
        ))
        .await
        .err()
        .unwrap();
    let refused = error.downcast_ref::<Refused>().unwrap();
    assert_eq!(refused.status, 400);
    assert!(refused.message.starts_with("[UNRESOLVED_COLUMN]"));

    let slow = foundry.query(request("SELECT 1", 5));
    assert!(
        tokio::time::timeout(Duration::from_millis(400), slow)
            .await
            .is_err()
    );
    let cancel = format!("POST /api/v2/sqlQueries/{ESCAPED}/cancel");
    for _ in 0..50 {
        if seen.lock().unwrap().contains(&cancel) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("no cancel in {:?}", seen.lock().unwrap());
}

#[test]
fn foundry_requires_https_outside_loopback() {
    for url in [
        "http://stack.example",
        "http://192.0.2.1",
        "http://127.0.0.1.example",
    ] {
        assert!(Foundry::new(url, "synthetic").is_err(), "{url}");
    }
    assert_eq!(
        stack_url("Stack.example/path").unwrap(),
        "https://stack.example"
    );
}
