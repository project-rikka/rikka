use std::collections::VecDeque;

use rikka_net::CancelToken;
use windows_deps::{Executor, ExecutorError, ExitCode, Invocation};
use windows_prefix::Prefix;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Call {
    Run(Invocation),
    ShutDown,
}

type Hook = Box<dyn FnMut(&Invocation, &CancelToken)>;

pub(crate) struct FakeExecutor {
    prefix: Prefix,
    pub(crate) calls: Vec<Call>,
    codes: VecDeque<ExitCode>,
    hook: Option<Hook>,
}

impl FakeExecutor {
    pub(crate) fn new(prefix: &Prefix) -> FakeExecutor {
        FakeExecutor {
            prefix: prefix.clone(),
            calls: Vec::new(),
            codes: VecDeque::new(),
            hook: None,
        }
    }

    pub(crate) fn answering(mut self, codes: &[u32]) -> FakeExecutor {
        self.codes = codes.iter().map(|&code| ExitCode(code)).collect();
        self
    }

    pub(crate) fn on_run(mut self, hook: impl FnMut(&Invocation, &CancelToken) + 'static) -> Self {
        self.hook = Some(Box::new(hook));
        self
    }

    pub(crate) fn runs(&self) -> Vec<&Invocation> {
        self.calls
            .iter()
            .filter_map(|call| match call {
                Call::Run(invocation) => Some(invocation),
                Call::ShutDown => None,
            })
            .collect()
    }
}

impl Executor for FakeExecutor {
    fn run(
        &mut self,
        invocation: &Invocation,
        cancel: &CancelToken,
    ) -> Result<ExitCode, ExecutorError> {
        let shared = self
            .prefix
            .try_lock_shared()
            .expect("prefix lock is readable");
        assert!(shared.is_some(), "programs run while the prefix is locked");
        drop(shared);
        self.calls.push(Call::Run(invocation.clone()));
        if let Some(hook) = &mut self.hook {
            hook(invocation, cancel);
        }
        Ok(self.codes.pop_front().unwrap_or(ExitCode::SUCCESS))
    }

    fn shut_down(&mut self) -> Result<(), ExecutorError> {
        self.calls.push(Call::ShutDown);
        Ok(())
    }
}
