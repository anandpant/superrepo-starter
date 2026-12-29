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
            return (
                200,
                "application/octet-stream".into(),
                arrow([("n", 0..10)]),
            );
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
        (
            200,
            "application/octet-stream".into(),
            arrow([("n", 0..rows)]),
        )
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
async fn the_test_stack_accepts_cancellation_after_an_aborted_connection() {
    let (url, seen) = stack::serve(|_| json(204, ""));
    let address = url.strip_prefix("http://").unwrap();
    drop(std::net::TcpStream::connect(address).unwrap());

    let foundry = Foundry::new(&url, stack::TOKEN).unwrap();
    foundry.cancel(ID).await.unwrap();
    assert_eq!(
        *seen.lock().unwrap(),
        [format!("POST /api/v2/sqlQueries/{ESCAPED}/cancel")]
    );
}

#[tokio::test]
async fn failures_keep_foundrys_reason_and_a_dropped_query_is_cancelled() {
    let (send, mut calls) = tokio::sync::mpsc::unbounded_channel();
    let (foundry, _) = serve(move |request| {
        if request.contains("missing_column") {
            return json(
                200,
                r#"{"type":"failed","errorMessage":"[UNRESOLVED_COLUMN] missing_column cannot be resolved; line 1 pos 7"}"#,
            );
        }
        if request.starts_with("POST /api/v2/sqlQueries/execute") {
            return json(200, &format!(r#"{{"type":"running","queryId":"{ID}"}}"#));
        }
        send.send(request.to_owned()).unwrap();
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

    tokio::time::timeout(Duration::from_secs(5), async {
        tokio::select! {
            _ = foundry.query(request("SELECT 1", 5)) => panic!("running query ended before cancellation"),
            call = calls.recv() => assert_eq!(call.unwrap(), format!("GET /api/v2/sqlQueries/{ESCAPED}/getStatus")),
        }
        assert_eq!(calls.recv().await.unwrap(), format!("POST /api/v2/sqlQueries/{ESCAPED}/cancel"));
    })
    .await
    .expect("expected a status poll followed by cancellation");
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
        Foundry::new("Stack.example/path", stack::TOKEN)
            .unwrap()
            .base(),
        "https://stack.example"
    );
}

#[tokio::test]
async fn schema_lookups_share_work_but_never_cross_connections() {
    let (url, requests) = stack::serve_with_token(|request, token| {
        if request.starts_with("GET /api/v2/filesystem/resources/getByPath?") {
            return json(
                200,
                r#"{"rid":"items","displayName":"items","path":"/Demo/Shop/items","type":"FOUNDRY_DATASET"}"#,
            );
        }
        assert_eq!(request, "GET /api/v2/datasets/items/getSchema?preview=true");
        let field = if token == stack::TOKEN { "id" } else { "name" };
        json(
            200,
            &format!(
                r#"{{"schema":{{"fieldSchemaList":[{{"name":"{field}","type":"STRING"}}]}}}}"#
            ),
        )
    });
    let foundry = Foundry::new(&url, stack::TOKEN).unwrap();
    let other = foundry.clone();
    let (a, b) = tokio::try_join!(
        foundry.resource("/Demo/Shop/items"),
        other.resource(" Demo/Shop/items/ ")
    )
    .unwrap();
    let (left, right) = tokio::try_join!(foundry.columns(&a), other.columns(&b)).unwrap();
    assert_eq!(foundry.schema_cache().entries, 1);
    assert_eq!(foundry.schema_cache().hits, 0);
    assert_eq!(other.columns(&b).await.unwrap()[0].name, "id");
    assert_eq!(foundry.schema_cache().hits, 1);
    assert_eq!(left[0].name, "id");
    assert_eq!(right[0].name, "id");
    assert_eq!(requests.lock().unwrap().len(), 2);
    let renewed = Foundry::new(&url, "new-token").unwrap();
    assert_eq!(renewed.schema_cache(), Default::default());
    foundry.clear_cache();
    assert_eq!(other.schema_cache(), Default::default());
    let item = renewed.resource(&a.path).await.unwrap();
    assert_eq!(renewed.columns(&item).await.unwrap()[0].name, "name");
    assert_eq!(requests.lock().unwrap().len(), 4);
}

#[tokio::test]
async fn a_token_check_always_contacts_foundry_and_a_rejection_clears_other_pages() {
    let (foundry, requests) = serve(|request| {
        if request.starts_with("GET /api/v2/filesystem/spaces") {
            return json(200, r#"{"data":[]}"#);
        }
        json(401, "{}")
    });
    let spaces = &roots()[0];
    foundry.check().await.unwrap();
    foundry.children(spaces, None).await.unwrap();
    assert_eq!(requests.lock().unwrap().len(), 1);
    foundry.check().await.unwrap();
    assert_eq!(requests.lock().unwrap().len(), 2);
    let error = foundry.resource("/Demo/Shop").await.unwrap_err();
    assert_eq!(error.downcast_ref::<Refused>().unwrap().status, 401);
    foundry.children(spaces, None).await.unwrap();
    assert_eq!(requests.lock().unwrap().len(), 4);
}

#[tokio::test]
async fn ontology_listing_retries_failed_pages_without_reloading_the_first_page() {
    let failed = Mutex::new(false);
    let (foundry, requests) = serve(move |request| {
        if request == "GET /api/v2/ontologies" {
            return json(200, r#"{"data":[],"nextPageToken":"next+/="}"#);
        }
        assert_eq!(request, "GET /api/v2/ontologies?pageToken=next%2B%2F%3D");
        if !std::mem::replace(&mut *failed.lock().unwrap(), true) {
            return json(503, "{}");
        }
        json(
            200,
            r#"{"data":[{"rid":"shop","apiName":"shop","displayName":"Shop"}]}"#,
        )
    });
    let ontologies = &roots()[1];
    let first = foundry.children(ontologies, None).await.unwrap();
    let token = first.next_page_token.as_deref();
    let (a, b) = tokio::join!(
        foundry.children(ontologies, token),
        foundry.children(ontologies, token)
    );
    for error in [a.unwrap_err(), b.unwrap_err()] {
        assert_eq!(error.downcast_ref::<Refused>().unwrap().status, 503);
    }
    for _ in 0..2 {
        assert!(
            foundry
                .children(ontologies, None)
                .await
                .unwrap()
                .items
                .is_empty()
        );
        assert_eq!(
            foundry.children(ontologies, token).await.unwrap().items[0].name,
            "Shop"
        );
    }
    assert_eq!(requests.lock().unwrap().len(), 3);
}
