use serde::{Deserialize, Serialize};

use crate::failure::Failure;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditReport {
    pub audited_at: u64,
    pub next_audit_at: u64,
    #[serde(default)]
    pub addresses: Vec<AddressAudit>,
    #[serde(default)]
    pub own_pending: Vec<PendingAudit>,
    #[serde(default)]
    pub others_pending: Vec<PendingAudit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<AuditError>,
}

impl AuditReport {
    pub(crate) fn completed(
        audited_at: u64,
        next_audit_at: u64,
        addresses: Vec<AddressAudit>,
        own_pending: Vec<PendingAudit>,
        others_pending: Vec<PendingAudit>,
    ) -> AuditReport {
        AuditReport {
            audited_at,
            next_audit_at,
            addresses,
            own_pending,
            others_pending,
            error: None,
        }
    }

    pub(crate) fn interrupted(
        audited_at: u64,
        next_audit_at: u64,
        error: AuditError,
    ) -> AuditReport {
        AuditReport {
            audited_at,
            next_audit_at,
            addresses: Vec::new(),
            own_pending: Vec::new(),
            others_pending: Vec::new(),
            error: Some(error),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddressAudit {
    pub email: String,
    pub outcome: AddressOutcome,
}

impl AddressAudit {
    pub(crate) fn new(email: impl Into<String>, outcome: AddressOutcome) -> AddressAudit {
        AddressAudit {
            email: email.into(),
            outcome,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AddressOutcome {
    Passed,
    Warned(AuditWarning),
    Failed(Failure),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AuditWarning {
    UnverifiableHistory {
        address_was_disabled: bool,
        signature_verification_failed: bool,
    },
    AddressWithoutKeys,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingAudit {
    pub email: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_fingerprint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<Failure>,
}

impl PendingAudit {
    pub(crate) fn new(
        email: impl Into<String>,
        primary_fingerprint: Option<String>,
        failure: Option<Failure>,
    ) -> PendingAudit {
        PendingAudit {
            email: email.into(),
            primary_fingerprint,
            failure,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditError {
    #[serde(rename = "failed_trials")]
    pub failed_attempts: u32,
    #[serde(rename = "too_many_retries")]
    pub retries_exhausted: bool,
    pub reason: String,
}

impl AuditError {
    pub(crate) fn new(failed_attempts: u32, retries_exhausted: bool, reason: String) -> AuditError {
        AuditError {
            failed_attempts,
            retries_exhausted,
            reason,
        }
    }
}
