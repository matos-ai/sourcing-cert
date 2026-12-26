use std::time::Duration;

use reqwest::{Client, Error};

use super::{
    certificate::hostnames,
    checkpoint::tree_size,
    log_list::LogList,
    tile::{TileError, certificates, tile_path},
};
use crate::domain::certificate_log::{
    Block, BlockIndex, KnownLog, LogUrl,
    ports::{CertificateLog, LogDirectory, LogError},
};

const LOG_LIST_URL: &str = "https://www.gstatic.com/ct/log_list/v3/log_list.json";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const USER_AGENT: &str = concat!("sourcing-cert/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone)]
pub struct StaticCtClient(Client);

impl StaticCtClient {
    pub fn new() -> Result<Self, LogError> {
        let client = Client::builder()
            .user_agent(USER_AGENT)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(unreachable)?;
        Ok(Self(client))
    }

    async fn get(&self, url: &str) -> Result<Vec<u8>, LogError> {
        let response = self.0.get(url).send().await.map_err(unreachable)?;
        let response = response.error_for_status().map_err(unreachable)?;
        Ok(response.bytes().await.map_err(unreachable)?.into())
    }
}

impl CertificateLog for StaticCtClient {
    async fn size(&self, log: &LogUrl) -> Result<u64, LogError> {
        let checkpoint = self.get(&format!("{}/checkpoint", log.as_str())).await?;
        tree_size(&String::from_utf8_lossy(&checkpoint))
            .map_err(|error| LogError::Unreadable(error.to_string()))
    }

    async fn block(&self, log: &LogUrl, block: BlockIndex) -> Result<Block, LogError> {
        let url = format!("{}/{}", log.as_str(), tile_path(block));
        read_block(&self.get(&url).await?)
            .map_err(|error| LogError::Unreadable(format!("{url}: {error}")))
    }
}

impl LogDirectory for StaticCtClient {
    async fn known_logs(&self) -> Result<Vec<KnownLog>, LogError> {
        let list: LogList = serde_json::from_slice(&self.get(LOG_LIST_URL).await?)
            .map_err(|error| LogError::Unreadable(error.to_string()))?;
        Ok(list.into())
    }
}

fn unreachable(error: Error) -> LogError {
    LogError::Unreachable(error.to_string())
}

fn read_block(tile: &[u8]) -> Result<Block, TileError> {
    let mut block = Block::default();
    for certificate in certificates(tile)? {
        match hostnames(certificate) {
            Ok(names) => block.hostnames.extend(names.into_iter().map(str::to_owned)),
            Err(_) => block.unreadable += 1,
        }
    }
    Ok(block)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::certificate_log::BLOCK_ENTRIES;

    fn entry(certificate: &[u8]) -> Vec<u8> {
        let length = (certificate.len() as u32).to_be_bytes();
        [&[0; 10], &length[1..], certificate, &[0; 4]].concat()
    }

    #[test]
    fn an_unreadable_certificate_does_not_hide_the_others() {
        let signed = rcgen::generate_simple_self_signed(vec!["iam.exemple.fr".to_owned()]).unwrap();
        let mut tile = entry(b"not a certificate").repeat(BLOCK_ENTRIES as usize - 1);
        tile.extend(entry(signed.cert.der()));

        assert_eq!(
            read_block(&tile),
            Ok(Block {
                hostnames: vec!["iam.exemple.fr".into()],
                unreadable: 255
            })
        );
    }
}
