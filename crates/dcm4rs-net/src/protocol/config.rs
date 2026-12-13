//! Requestor and provider configuration and the negotiation result types.

use super::*;
/// Configuration for a Verification requestor.
#[derive(Clone, Debug)]
pub struct ScuConfig {
    /// Calling AE title; at most 16 characters.
    pub calling_ae: String,
    /// Called AE title; at most 16 characters.
    pub called_ae: String,
    /// Socket read and write timeout; `None` waits forever.
    pub timeout: Option<Duration>,
    /// Maximum PDU length this requestor advertises it can receive in the A-ASSOCIATE-RQ user
    /// information (PS3.8 9.3.2.3).
    pub max_pdu_length: u32,
    /// Asynchronous Operations Window proposed in the A-ASSOCIATE-RQ (PS3.8 D.3.3.3); `None`
    /// proposes none, which means synchronous operations only.
    pub async_operations_window: Option<AsyncOperationsWindow>,
    /// SOP Class Extended Negotiations proposed in the A-ASSOCIATE-RQ (PS3.8 D.3.3.5).
    pub sop_class_extended: Vec<SopClassExtendedNegotiation>,
    /// User identity presented in the A-ASSOCIATE-RQ (PS3.8 9.3.3.7); `None` sends none.
    pub user_identity: Option<UserIdentity>,
    /// TLS settings (PS3.15 B.10); `None` connects over plain TCP.
    #[cfg(feature = "tls")]
    pub tls: Option<crate::tls::TlsClient>,
}

impl Default for ScuConfig {
    fn default() -> Self {
        Self {
            calling_ae: "DCM4RS_SCU".to_owned(),
            called_ae: "ANY-SCP".to_owned(),
            timeout: Some(DEFAULT_TIMEOUT),
            max_pdu_length: MAX_PDU_LENGTH,
            async_operations_window: None,
            sop_class_extended: Vec::new(),
            user_identity: None,
            #[cfg(feature = "tls")]
            tls: None,
        }
    }
}

/// Configuration for a DIMSE provider.
#[derive(Clone, Debug)]
pub struct ScpConfig {
    /// Socket read and write timeout; `None` waits forever.
    pub timeout: Option<Duration>,
    /// Maximum PDU length advertised in the A-ASSOCIATE-AC user information.
    pub max_pdu_length: u32,
    /// TLS settings (PS3.15 B.10); `None` serves over plain TCP.
    #[cfg(feature = "tls")]
    pub tls: Option<crate::tls::TlsServer>,
}

impl Default for ScpConfig {
    fn default() -> Self {
        Self {
            timeout: Some(DEFAULT_TIMEOUT),
            max_pdu_length: MAX_PDU_LENGTH,
            #[cfg(feature = "tls")]
            tls: None,
        }
    }
}

/// A presentation context proposed by a requestor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContextProposal {
    /// Identifier within the association; odd values are conventional for proposals.
    pub id: u8,
    /// Abstract syntax (SOP Class UID).
    pub abstract_syntax: String,
    /// Transfer syntaxes the requestor accepts, in preference order.
    pub transfer_syntaxes: Vec<String>,
    /// Whether the requestor asks to act as an SCU for this SOP Class.
    pub scu_role: bool,
    /// Whether the requestor asks to act as an SCP for this SOP Class, so the provider may
    /// answer with an N-EVENT-REPORT on the same association.
    pub scp_role: bool,
}

impl ContextProposal {
    /// Build a proposal from string literals. The requestor takes the SCU role only.
    pub fn new(id: u8, abstract_syntax: impl Into<String>, transfer_syntaxes: &[&str]) -> Self {
        Self::new_with_roles(id, abstract_syntax, transfer_syntaxes, true, false)
    }

    /// Build a proposal that asks for explicit SCP/SCU roles (PS3.8 D.3.3.4).
    pub fn new_with_roles(
        id: u8,
        abstract_syntax: impl Into<String>,
        transfer_syntaxes: &[&str],
        scu_role: bool,
        scp_role: bool,
    ) -> Self {
        Self {
            id,
            abstract_syntax: abstract_syntax.into(),
            transfer_syntaxes: transfer_syntaxes
                .iter()
                .map(|syntax| (*syntax).to_owned())
                .collect(),
            scu_role,
            scp_role,
        }
    }
}

/// A presentation context accepted by the peer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AcceptedContext {
    /// Identifier assigned in the association.
    pub id: u8,
    /// Abstract syntax (SOP Class UID).
    pub abstract_syntax: String,
    /// Transfer syntax the peer accepted.
    pub transfer_syntax: String,
    /// Whether the requestor may act as an SCU for this SOP Class.
    pub scu_role: bool,
    /// Whether the requestor may act as an SCP for this SOP Class.
    pub scp_role: bool,
}
