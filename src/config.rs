use anyhow::{Context as _, Result, ensure};
use pulselink_core::{Channel, ChannelMap};
use serde::Deserialize;
use std::{net::SocketAddr, path::Path};
use url::Url;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Config {
	pub(super) listen: SocketAddr,
	pub(super) upstream: Vec<Server>,
	#[serde(skip)]
	pub(super) reserved: ChannelMap<Option<usize>>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Server {
	pub(super) name: String,
	pub(super) url: Url,
	pub(super) channel: Option<Channel>,
}

impl Config {
	pub(super) fn load(path: &Path) -> Result<Self> {
		let mut config: Self = toml::from_str(
			&std::fs::read_to_string(path)
				.with_context(|| format!("Cannot read {}", path.display()))?,
		)
		.map_err(|e| anyhow::anyhow!("Invalid configuration: {}", e.message()))?;
		ensure!(!config.upstream.is_empty(), "missing upstream");
		for (i, s) in config.upstream.iter_mut().enumerate() {
			if let Some(channel) = s.channel {
				ensure!(
					config.reserved[channel].replace(i).is_none(),
					"duplicate channel {channel}"
				);
			}
			let url = &mut s.url;
			if url.scheme() == "https" && url.host_str() == Some("dungeon-lab.cn") {
				*url = Url::parse(
					&url.query_pairs()
						.find(|(k, _)| k == "url")
						.context("missing QR url")?
						.1,
				)?;
			}
			ensure!(
				matches!(url.scheme(), "ws" | "wss")
					&& url.query_pairs().any(|(k, v)| k == "tid" && !v.is_empty()),
				"{} needs a Socket4 URL with tid",
				s.name
			);
		}
		let mut urls = std::collections::HashSet::new();
		ensure!(
			config.upstream.iter().all(|s| urls.insert(&s.url)),
			"duplicate upstream"
		);
		Ok(config)
	}
}
