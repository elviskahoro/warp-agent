//! Dagger container pipeline: clone (optional) → harness callbacks → agent stub.

use eyre::{eyre, WrapErr};
use tracing::info;

use crate::AgentRunParams;

/// Execute the shared agent run inside Dagger (same code path for local and inside RWX).
pub async fn run_dagger_flow(params: &AgentRunParams) -> eyre::Result<()> {
    info!(
        run_id = %params.run_id,
        harness = %params.harness,
        image = %params.image,
        "dagger agent flow start"
    );

    let run_id_log = params.run_id.clone();
    let params = params.clone();
    dagger_sdk::connect(move |client| {
        let params = params.clone();
        async move {
            let script = harness_script(&params);
            let mut ctr = client
                .container()
                .from(&params.image)
                .with_env_variable("WARP_PROMPT", &params.prompt)
                .with_env_variable("WARP_RUN_ID", &params.run_id);

            if !params.repo.is_empty() {
                ctr = ctr
                    .with_exec(vec![
                        "sh",
                        "-c",
                        "command -v git >/dev/null 2>&1 || (apk add --no-cache git 2>/dev/null || apt-get update && apt-get install -y git)",
                    ])
                    .with_exec(vec![
                        "sh",
                        "-c",
                        &format!(
                            "git clone --depth 1 {} /work/repo 2>/dev/null || mkdir -p /work/repo",
                            shell_escape(&params.repo)
                        ),
                    ])
                    .with_workdir("/work/repo");
                if !params.checkout.is_empty() {
                    ctr = ctr.with_exec(vec![
                        "sh",
                        "-c",
                        &format!("git checkout -B {}", shell_escape(&params.checkout)),
                    ]);
                }
            }

            ctr.with_exec(vec!["sh", "-c", &script])
                .sync()
                .await
                .wrap_err("dagger container sync")?;
            Ok(())
        }
    })
    .await
    .map_err(|e| eyre!("dagger connect: {e}"))?;
    info!(run_id = %run_id_log, "dagger agent flow finished");
    Ok(())
}

fn harness_script(params: &AgentRunParams) -> String {
    let core = &params.core_base_url;
    let run_id = shell_escape(&params.run_id);
    let callbacks = if params.skip_harness_callbacks {
        r#"echo "skip harness callbacks"
"#
        .to_string()
    } else {
        format!(
            r#"apk add --no-cache curl 2>/dev/null || (apt-get update && apt-get install -y curl) 2>/dev/null || true
curl -sf -X POST -H "x-warp-cloud-agent-id: {run_id}" -H "Content-Type: application/json" \
  -d '{{"session_link":"embedded://local"}}' \
  "{core}/api/v1/harness-support/notify-user" || true
"#
        )
    };
    let finish = if params.skip_harness_callbacks {
        r#"echo "skip finish-task"
"#
        .to_string()
    } else {
        format!(
            r#"curl -sf -X POST -H "x-warp-cloud-agent-id: {run_id}" -H "Content-Type: application/json" \
  -d '{{"success":true,"summary":"dagger flow complete"}}' \
  "{core}/api/v1/harness-support/finish-task"
"#
        )
    };
    format!(
        r#"set -e
{callbacks}echo "=== agent prompt ==="
printf '%s\n' "$WARP_PROMPT"
{finish}"#
    )
}

fn shell_escape(s: &str) -> String {
    s.replace('\'', "'\\''")
}