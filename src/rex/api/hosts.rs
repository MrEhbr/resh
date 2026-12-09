//! `hosts.*` methods.

use serde::{Deserialize, Serialize};

use super::Method;
use crate::rex::ids::Host;

#[derive(Debug, Serialize)]
pub(crate) struct ListHosts {}

impl Method for ListHosts {
    type Output = HostList;

    const NAME: &'static str = "hosts.list";
}

#[derive(Debug, Deserialize)]
pub(crate) struct HostList {
    #[serde(default)]
    hosts: Vec<HostEntry>,
}

impl HostList {
    /// The labels of the hosts that have one.
    pub(crate) fn labels(self) -> Vec<Host> {
        self.hosts.into_iter().filter_map(|h| h.label).filter(|l| !l.as_str().is_empty()).collect()
    }
}

#[derive(Debug, Deserialize)]
struct HostEntry {
    label: Option<Host>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::rex::api::parse;

    #[test]
    fn labels_skip_unlabelled_hosts() {
        let list: HostList = parse(json!({"hosts": [
            {"label": "ehbr.cloud", "endpoints": ["ssh://ehbr.cloud"]},
            {"label": "", "endpoints": ["ssh://x"]},
            {"endpoints": ["ssh://y"]},
        ]}));

        assert_eq!(list.labels(), [Host::new("ehbr.cloud")]);
    }
}
