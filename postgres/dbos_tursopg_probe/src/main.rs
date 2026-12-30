//! Extended DBOS-on-tursopg probe. Each scenario prints `NAME_OK` or `NAME_FAIL reason=...`.

use std::env;
use std::path::PathBuf;
use std::time::Duration;

use dbos::{
    Config, DBOS, QueueRequest, SendMessage, SendOptions, StartOptions, WorkflowFilter, WorkflowState,
};
use sqlx::postgres::PgListener;

const APP: &str = "dbos-tursopg-probe";
const QUEUE: &str = "probe-queue";
const VERSION: &str = "probe-1.0.0";

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let listen = env_flag("PROBE_LISTEN");
    let crash = env_flag("PROBE_CRASH");
    let database_url = env::var("DBOS_SYSTEM_DATABASE_URL")
        .map_err(|_| "set DBOS_SYSTEM_DATABASE_URL to a running tursopg Postgres URL")?;

    let config = Config {
        app_version: Some(VERSION.to_owned()),
        use_listen_notify: listen,
        enterprise: Some(dbos_enterprise::enterprise()),
        ..Config::new(APP, database_url.clone())
    };

    let dbos = DBOS::new(config);
    let sum = dbos.register_workflow("ProbeSumWorkflow", probe_sum_workflow)?;
    let waiter = dbos.register_workflow("ProbeRecvWorkflow", probe_recv_workflow)?;
    let slow = dbos.register_workflow("ProbeSlowWorkflow", probe_slow_workflow)?;

    dbos.launch().await?;
    println!("LAUNCH_OK listen={listen}");

    dbos.register_queue(QUEUE, Default::default(), dbos::QueueConflict::NeverUpdate)
        .await?;

    if crash {
        match run_crash_phase(&dbos, &slow).await? {
            CrashPhase::Recovered => println!("CRASH_RECOVERY_OK"),
            CrashPhase::Started => {
                tokio::time::sleep(Duration::from_secs(5)).await;
                println!("CRASH_RECOVERY_FAIL reason=process_did_not_exit");
            }
        }
        dbos.shutdown().await;
        println!("DONE");
        return Ok(());
    }

    let pool = sqlx::PgPool::connect(&database_url).await?;
    if listen {
        run_notify_listener_check(&pool).await;
    } else {
        println!("NOTIFY_LISTENER_SKIP reason=PROBE_LISTEN_not_set");
    }

    let handle = sum
        .start_with(
            (),
            StartOptions {
                workflow_id: Some("probe-sum-1"),
                ..Default::default()
            },
        )
        .await?;
    let result = handle.result().await?;
    let expected = 11;
    if result == expected {
        println!("WORKFLOW_OK result={result} expected={expected}");
    } else {
        println!("WORKFLOW_FAIL result={result} expected={expected}");
    }

    run_queue_api(&dbos, &sum).await;
    run_queue_sql(&pool).await;
    run_send_recv(&dbos, &waiter).await;
    run_parallel_dequeue_smoke(&database_url).await;

    dbos.shutdown().await;
    println!("DONE");
    Ok(())
}

fn env_flag(name: &str) -> bool {
    env::var(name)
        .ok()
        .is_some_and(|v| matches!(v.as_str(), "1" | "true" | "TRUE" | "yes"))
}

async fn probe_sum_workflow(_: ()) -> dbos::Result<i32> {
    let a: i32 = dbos::step("five", || async { Ok(5) }).await?;
    let b: i32 = dbos::step("six", || async { Ok(6) }).await?;
    Ok(a + b)
}

async fn probe_recv_workflow(_: ()) -> dbos::Result<String> {
    let msg: Option<String> = dbos::recv(Some("probe-inbox"), Duration::from_secs(30)).await?;
    Ok(msg.unwrap_or_else(|| "timeout".to_owned()))
}

fn crash_marker_path() -> PathBuf {
    let key = env::var("DBOS_SYSTEM_DATABASE_URL").unwrap_or_default();
    let tag = format!("{key:x?}");
    std::env::temp_dir().join(format!("dbos-tursopg-probe-crash-{tag}"))
}

async fn probe_slow_workflow(_: ()) -> dbos::Result<()> {
    dbos::step("slow", || async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        if env_flag("PROBE_CRASH") && !crash_marker_path().exists() {
            std::fs::write(crash_marker_path(), b"1").ok();
            println!("CRASH_RECOVERY_PHASE1_OK exiting_mid_workflow");
            std::process::exit(17);
        }
        Ok(())
    })
    .await?;
    Ok(())
}

enum CrashPhase {
    Recovered,
    Started,
}

async fn run_crash_phase(
    dbos: &DBOS,
    slow: &dbos::WorkflowRef<(), ()>,
) -> Result<CrashPhase, dbos::Error> {
    if crash_workflow_succeeded(dbos).await? {
        return Ok(CrashPhase::Recovered);
    }
    let pending = dbos
        .list_workflows(&WorkflowFilter {
            names: vec!["ProbeSlowWorkflow"],
            workflow_ids: vec!["probe-crash-1"],
            status: vec![WorkflowState::Pending],
            ..Default::default()
        })
        .await?;
    if pending.is_empty() {
        slow.start_with(
            (),
            StartOptions {
                workflow_id: Some("probe-crash-1"),
                ..Default::default()
            },
        )
        .await?;
        return Ok(CrashPhase::Started);
    }
    for _ in 0..30 {
        tokio::time::sleep(Duration::from_secs(1)).await;
        if crash_workflow_succeeded(dbos).await? {
            return Ok(CrashPhase::Recovered);
        }
    }
    Ok(CrashPhase::Started)
}

async fn crash_workflow_succeeded(dbos: &DBOS) -> Result<bool, dbos::Error> {
    let rows = dbos
        .list_workflows(&WorkflowFilter {
            names: vec!["ProbeSlowWorkflow"],
            workflow_ids: vec!["probe-crash-1"],
            status: vec![WorkflowState::Success],
            ..Default::default()
        })
        .await?;
    Ok(!rows.is_empty())
}

async fn run_notify_listener_check(pool: &sqlx::PgPool) {
    const CHANNEL: &str = "dbos_notifications_channel";
    match PgListener::connect_with(pool).await {
        Ok(mut listener) => {
            if let Err(error) = listener.listen(CHANNEL).await {
                println!("NOTIFY_LISTENER_FAIL reason=listen:{error}");
                return;
            }
            let wait = tokio::spawn(async move {
                listener.recv().await.map(|_| ())
            });
            tokio::time::sleep(Duration::from_millis(50)).await;
            if let Err(error) =
                sqlx::query("NOTIFY dbos_notifications_channel, 'probe-ping'")
                    .execute(pool)
                    .await
            {
                wait.abort();
                println!("NOTIFY_LISTENER_FAIL reason=notify:{error}");
                return;
            }
            match tokio::time::timeout(Duration::from_secs(5), wait).await {
                Ok(Ok(Ok(()))) => println!("NOTIFY_LISTENER_OK channel={CHANNEL}"),
                Ok(Ok(Err(error))) => println!("NOTIFY_LISTENER_FAIL reason=recv:{error}"),
                Ok(Err(error)) => println!("NOTIFY_LISTENER_FAIL reason=join:{error}"),
                Err(_) => println!("NOTIFY_LISTENER_FAIL reason=timeout"),
            }
        }
        Err(error) => println!("NOTIFY_LISTENER_FAIL reason=connect:{error}"),
    }
}

async fn run_queue_api(_dbos: &DBOS, sum: &dbos::WorkflowRef<(), i32>) {
    match sum
        .start_with(
            (),
            StartOptions {
                workflow_id: Some("probe-queue-api-1"),
                queue: Some(QueueRequest::new(QUEUE)),
                ..Default::default()
            },
        )
        .await
    {
        Ok(handle) => match handle.result().await {
            Ok(value) if value == 11 => println!("QUEUE_API_OK result={value}"),
            Ok(value) => println!("QUEUE_API_FAIL result={value} expected=11"),
            Err(error) => println!("QUEUE_API_FAIL reason=output:{error}"),
        },
        Err(error) => println!("QUEUE_API_FAIL reason=start:{error}"),
    }
}

async fn run_queue_sql(pool: &sqlx::PgPool) {
    let sql = r#"SELECT "dbos".enqueue_workflow($1::TEXT, $2::TEXT, ARRAY[]::JSON[], '{}'::JSON,
        NULL::TEXT, NULL::TEXT, $3::TEXT, $4::TEXT)"#;
    let result = async {
        let mut txn = pool.begin().await?;
        let row: (String,) = sqlx::query_as(sql)
            .bind("ProbeSumWorkflow")
            .bind(QUEUE)
            .bind("probe-sql-enqueue-1")
            .bind(VERSION)
            .fetch_one(&mut *txn)
            .await?;
        txn.commit().await?;
        Ok::<_, sqlx::Error>(row.0)
    }
    .await;
    match result {
        Ok(id) if id == "probe-sql-enqueue-1" => println!("QUEUE_SQL_OK workflow_id={id}"),
        Ok(id) => println!("QUEUE_SQL_FAIL workflow_id={id} expected=probe-sql-enqueue-1"),
        Err(error) => println!("QUEUE_SQL_FAIL reason={error}"),
    }
}

async fn run_send_recv(dbos: &DBOS, waiter: &dbos::WorkflowRef<(), String>) {
    let workflow_id = "probe-send-recv-1";
    let handle = match waiter
        .start_with(
            (),
            StartOptions {
                workflow_id: Some(workflow_id),
                ..Default::default()
            },
        )
        .await
    {
        Ok(handle) => handle,
        Err(error) => {
            println!("MESSAGE_SEND_RECV_FAIL reason=start:{error}");
            return;
        }
    };
    tokio::time::sleep(Duration::from_millis(200)).await;
    let destination = workflow_id.to_owned();
    let body = "approved".to_owned();
    if let Err(error) = dbos
        .send_with(
            SendMessage {
                topic: Some("probe-inbox"),
                ..SendMessage::new(&destination, &body)
            },
            SendOptions::default(),
        )
        .await
    {
        println!("MESSAGE_SEND_RECV_FAIL reason=send:{error}");
        return;
    }
    match handle.result().await {
        Ok(reply) if reply == "approved" => println!("MESSAGE_SEND_RECV_OK reply={reply}"),
        Ok(reply) => println!("MESSAGE_SEND_RECV_FAIL reply={reply}"),
        Err(error) => println!("MESSAGE_SEND_RECV_FAIL reason=output:{error}"),
    }
}

/// Two connections each claim one row with `FOR UPDATE SKIP LOCKED` (DBOS queue dequeue shape).
async fn run_parallel_dequeue_smoke(database_url: &str) {
    let pool = match sqlx::PgPool::connect(database_url).await {
        Ok(pool) => pool,
        Err(error) => {
            println!("QUEUE_SKIP_LOCKED_FAIL reason=connect:{error}");
            return;
        }
    };
    let setup = async {
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS probe_dequeue (id int primary key, payload text)",
        )
        .execute(&pool)
        .await?;
        sqlx::query("DELETE FROM probe_dequeue")
            .execute(&pool)
            .await?;
        for id in 1..=4 {
            sqlx::query("INSERT INTO probe_dequeue VALUES ($1, $2)")
                .bind(id)
                .bind(format!("job-{id}"))
                .execute(&pool)
                .await?;
        }
        Ok::<_, sqlx::Error>(())
    }
    .await;
    if let Err(error) = setup {
        println!("QUEUE_SKIP_LOCKED_FAIL reason=setup:{error}");
        return;
    }
    async fn claim(url: &str, task: i32) -> Result<(i32, i32), sqlx::Error> {
        let pool = sqlx::PgPool::connect(url).await?;
        let mut txn = pool.begin().await?;
        let row: (i32,) = sqlx::query_as(
            "SELECT id FROM probe_dequeue ORDER BY id FOR UPDATE SKIP LOCKED LIMIT 1",
        )
        .fetch_one(&mut *txn)
        .await?;
        txn.commit().await?;
        Ok((task, row.0))
    }
    let (left, right) = tokio::join!(claim(database_url, 1), claim(database_url, 2));
    match (left, right) {
        (Ok((_, a)), Ok((_, b))) if a != b => {
            println!("QUEUE_SKIP_LOCKED_OK ids={a},{b}");
        }
        (Ok(pair), Err(error)) | (Err(error), Ok(pair)) => {
            println!("QUEUE_SKIP_LOCKED_FAIL reason=one_failed:{error} other={pair:?}");
        }
        (Ok((_, a)), Ok((_, b))) => {
            println!("QUEUE_SKIP_LOCKED_FAIL reason=same_row ids={a},{b}");
        }
        (Err(left), Err(right)) => {
            println!("QUEUE_SKIP_LOCKED_FAIL reason={left};{right}");
        }
    }
}