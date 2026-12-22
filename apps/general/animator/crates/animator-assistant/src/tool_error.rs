use std::error::Error;
use std::fmt;

/// Why a call failed, told to the model with every underlying reason.
#[derive(Debug)]
pub enum ToolError {
    Arguments(String),
    Host(Box<dyn Error + Send + Sync>),
}

impl ToolError {
    pub fn host(error: impl Error + Send + Sync + 'static) -> Self {
        Self::Host(Box::new(error))
    }
}

impl fmt::Display for ToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Arguments(reason) => f.write_str(reason),
            Self::Host(error) => {
                let mut said = error.to_string();
                f.write_str(&said)?;
                let mut source = error.source();
                while let Some(error) = source {
                    let reason = error.to_string();
                    if !said.contains(&reason) {
                        write!(f, ": {reason}")?;
                        said = reason;
                    }
                    source = error.source();
                }
                Ok(())
            }
        }
    }
}

impl Error for ToolError {}
