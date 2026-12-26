
#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A server and the project on it.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Server {
    /// Its address, up to and without `/bcf`.
    pub base: String,
    pub token: String,
    /// The project's identifier on the server, and its name there.
    pub project: String,
    pub project_name: String,
    /// The version of the interface the server speaks (`3.0` or `2.1`); found at the first call.
    pub version: String,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
impl Server {
    pub fn ready(&self) -> bool {
        !self.base.trim().is_empty() && !self.project.trim().is_empty()
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}/bcf/{}/{path}", self.base.trim().trim_end_matches('/'), if self.version.is_empty() { "3.0" } else { &self.version })
    }
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// What each issue said at the last time, on the server and here (see [`stamp`]): a server sets
/// its own dates, so what changed is told by what differs from then, not by whose clock is later.
pub type Seen = std::collections::HashMap<String, (String, String)>;
