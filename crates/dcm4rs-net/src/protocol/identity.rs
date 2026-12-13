//! User identity and extended negotiation types carried in the association.

/// A user identity presented in the A-ASSOCIATE-RQ (PS3.8 9.3.3.7).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserIdentity {
    /// User Identity Type: 1 username, 2 username and password, 3 Kerberos, 4 SAML,
    /// 5 JSON Web Token.
    pub identity_type: u8,
    /// Whether the requestor asks the provider to answer with a positive response.
    pub positive_response_requested: bool,
    /// Primary identity field: the username, or the Kerberos ticket and so on.
    pub primary: Vec<u8>,
    /// Secondary identity field: the password for type 2.
    pub secondary: Vec<u8>,
}

impl UserIdentity {
    /// A username (User Identity Type 1).
    pub fn username(username: &str) -> Self {
        Self {
            identity_type: 1,
            positive_response_requested: false,
            primary: username.as_bytes().to_vec(),
            secondary: Vec::new(),
        }
    }

    /// A username and password (User Identity Type 2).
    pub fn username_password(username: &str, password: &str) -> Self {
        Self {
            identity_type: 2,
            positive_response_requested: false,
            primary: username.as_bytes().to_vec(),
            secondary: password.as_bytes().to_vec(),
        }
    }
}

/// The requestor's identity as delivered to a [`ScpHandler`](crate::ScpHandler).
#[derive(Clone, Copy, Debug)]
pub struct UserIdentityRequest<'a> {
    /// User Identity Type: 1 username, 2 username and password, 3 Kerberos, 4 SAML,
    /// 5 JSON Web Token.
    pub identity_type: u8,
    /// Whether the requestor asks for a positive response.
    pub positive_response_requested: bool,
    /// Primary identity field.
    pub primary: &'a [u8],
    /// Secondary identity field.
    pub secondary: &'a [u8],
}

/// The provider's answer to a user identity (PS3.8 9.3.3.7.3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserIdentityResponse {
    /// Whether the identity was accepted.
    pub positive: bool,
    /// Reason for a negative response: 1 no reason given, 2 authentication failure.
    pub reason: u8,
    /// Server response data.
    pub response: Vec<u8>,
}

/// The Asynchronous Operations Window (PS3.8 D.3.3.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AsyncOperationsWindow {
    /// Maximum number of operations the sender may invoke asynchronously.
    pub invoked: u16,
    /// Maximum number of operations the sender may perform asynchronously.
    pub performed: u16,
}

/// One SOP Class Extended Negotiation (PS3.8 D.3.3.5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SopClassExtendedNegotiation {
    /// The SOP Class UID.
    pub sop_class: String,
    /// Service Class Application Information.
    pub information: Vec<u8>,
}
