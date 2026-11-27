use thiserror::Error;

#[derive(Debug, Error)]
pub enum WitError {
    #[error("Repository not found or invalid: {0}")]
    InvalidRepo(String),

    #[error("Git command failed ({cmd}): {stderr}")]
    GitCommand { cmd: String, stderr: String },

    #[error("Invalid argument: {0}")]
    InvalidArgument(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Gitoxide error: {0}")]
    Gix(String),

    #[error("{0}")]
    Other(String),
}

pub type WitResult<T> = Result<T, WitError>;
