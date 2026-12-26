use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
#[error("the checkpoint has no tree size")]
pub struct InvalidCheckpoint;

pub fn tree_size(checkpoint: &str) -> Result<u64, InvalidCheckpoint> {
    checkpoint
        .lines()
        .nth(1)
        .and_then(|line| line.parse().ok())
        .ok_or(InvalidCheckpoint)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_second_line_is_the_tree_size() {
        assert_eq!(
            tree_size("log.example/2027h1\n1970027170\nEcHMEGv2\n\n— sig\n"),
            Ok(1_970_027_170)
        );
        assert_eq!(tree_size("<html>\nerror"), Err(InvalidCheckpoint));
        assert_eq!(tree_size(""), Err(InvalidCheckpoint));
    }
}
