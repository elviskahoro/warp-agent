//! Cloud environments from `WARP_ENVIRONMENTS` / `WARP_RWX_REPO` (Python `environments.py`).

use sha2::{Digest, Sha256};

const ALNUM: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

#[derive(Debug, Clone)]
pub struct Environment {
    pub uid: String,
    pub name: String,
    pub owner: String,
    pub repo: String,
    pub clone_url: String,
}

pub fn environments() -> Vec<Environment> {
    let raw = std::env::var("WARP_ENVIRONMENTS").unwrap_or_default();
    let raw = if raw.is_empty() {
        default_raw()
    } else {
        raw
    };
    let mut out = Vec::new();
    for item in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let Some((name, slug)) = item.split_once('=') else {
            continue;
        };
        let Some((owner, repo)) = slug.split_once('/') else {
            continue;
        };
        out.push(Environment {
            uid: uid_for_name(name),
            name: name.to_string(),
            owner: owner.to_string(),
            repo: repo.to_string(),
            clone_url: format!("https://github.com/{owner}/{repo}.git"),
        });
    }
    out
}

fn default_raw() -> String {
    let repo = std::env::var("WARP_RWX_REPO")
        .unwrap_or_default()
        .trim_end_matches(".git")
        .trim_end_matches('/')
        .to_string();
    let slug: String = repo
        .split('/')
        .rev()
        .take(2)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join("/");
    if slug.contains('/') {
        let short = slug.split('/').next_back().unwrap_or("");
        format!("{short}={slug}")
    } else {
        String::new()
    }
}

pub fn clone_url(environment_id: &str) -> Option<String> {
    environments()
        .into_iter()
        .find(|e| e.uid == environment_id)
        .map(|e| e.clone_url)
}

pub(crate) fn uid_for_name(name: &str) -> String {
    let hash = Sha256::digest(name.as_bytes());
    let mut n = u128::from_be_bytes(hash[..16].try_into().unwrap());
    let mut out = String::with_capacity(22);
    for _ in 0..22 {
        let rem = (n % (ALNUM.len() as u128)) as usize;
        n /= ALNUM.len() as u128;
        out.push(ALNUM[rem] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uid_is_22_chars() {
        assert_eq!(uid_for_name("web").len(), 22);
    }

    #[test]
    fn environments_listed_and_mapped() {
        unsafe {
            std::env::set_var("WARP_ENVIRONMENTS", "web=o/web,api=o/api");
        }
        let envs = environments();
        assert_eq!(
            envs.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            ["web", "api"]
        );
        assert_eq!(envs[0].uid.len(), 22);
        assert_eq!(
            clone_url(&envs[1].uid),
            Some("https://github.com/o/api.git".into())
        );
    }
}