//! Shared helpers and module wiring for the Tokio transport unit tests.

use std::time::Duration;

use dcm4rs::{DataSet, Tag, TransferSyntax, Value, Vr};

use super::*;
use crate::pdu::{Associate, PresentationContext};
use crate::protocol::{
    StorageCommitmentFailure, APPLICATION_CONTEXT, CONTEXT_ABSTRACT_SYNTAX_NOT_SUPPORTED,
    CONTEXT_ACCEPTED, IMPLEMENTATION_CLASS_UID, IMPLEMENTATION_VERSION, MAX_PDU_LENGTH,
};

mod provider;
mod requestor;

const TEST_TIMEOUT: Option<Duration> = Some(Duration::from_secs(5));

async fn peer_streams() -> (AsyncStream, AsyncStream) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("address");
    let client = TcpStream::connect(addr).await.expect("connect");
    let (server, _) = listener.accept().await.expect("accept");
    (AsyncStream::Plain(server), AsyncStream::Plain(client))
}

async fn write_command(stream: &mut AsyncStream, command: &[u8]) {
    let pdvs = protocol::command_pdvs(command, MAX_PDU_LENGTH as usize, 1).expect("pdvs");
    write_pdu(stream, &Pdu::PData(pdvs), TEST_TIMEOUT)
        .await
        .expect("write");
}

const GET_SOP_CLASS: &str = "1.2.840.10008.5.1.4.1.2.2.3";
const CT_SOP_CLASS: &str = "1.2.840.10008.5.1.4.1.1.2";

struct GetScp;

impl ScpHandler for GetScp {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == GET_SOP_CLASS || abstract_syntax == CT_SOP_CLASS
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == "1.2.840.10008.1.2.1"
    }

    fn get(&self, request: GetRequest<'_>) -> Result<Vec<protocol::GetInstance>> {
        let _ = request;
        Ok(vec![protocol::GetInstance {
            sop_class: CT_SOP_CLASS.to_owned(),
            sop_instance: "2.25.1".to_owned(),
            data: DataSet::new(),
        }])
    }
}

fn get_accepted() -> [AcceptedContext; 2] {
    [
        AcceptedContext {
            id: 1,
            abstract_syntax: GET_SOP_CLASS.to_owned(),
            transfer_syntax: "1.2.840.10008.1.2.1".to_owned(),
            scu_role: true,
            scp_role: false,
        },
        AcceptedContext {
            id: 3,
            abstract_syntax: CT_SOP_CLASS.to_owned(),
            transfer_syntax: "1.2.840.10008.1.2.1".to_owned(),
            scu_role: true,
            scp_role: false,
        },
    ]
}

async fn run_get(server: AsyncStream) -> Result<GetResult> {
    let mut server = server;
    let config = ScpConfig::default();
    let accepted = get_accepted();
    let handler = GetScp;
    let mut next = 100;
    handle_get(
        &mut server,
        &config,
        &handler,
        &accepted,
        dimse::RequestInvocation {
            context_id: 1,
            message_id: 7,
            sop_class: GET_SOP_CLASS,
            has_data: false,
        },
        &mut next,
        TEST_TIMEOUT,
    )
    .await
}

struct CommitHandler {
    fail: bool,
}

impl ScpHandler for CommitHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == protocol::STORAGE_COMMITMENT_PUSH_MODEL
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == "1.2.840.10008.1.2.1"
    }

    fn supports_scu_role(&self, abstract_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax)
    }

    fn storage_commitment(
        &self,
        request: StorageCommitmentRequest<'_>,
    ) -> Result<Vec<StorageCommitmentFailure>> {
        let _ = request;
        if self.fail {
            return Err(Error::Dimse("no storage".to_owned()));
        }
        Ok(Vec::new())
    }
}

fn accepted(scp_role: bool, abstract_syntax: &str) -> AcceptedContext {
    AcceptedContext {
        id: 1,
        abstract_syntax: abstract_syntax.to_owned(),
        transfer_syntax: "1.2.840.10008.1.2.1".to_owned(),
        scu_role: true,
        scp_role,
    }
}

fn timeout() -> Option<Duration> {
    Some(Duration::from_secs(5))
}

fn accepted_context() -> PresentationContext {
    PresentationContext {
        id: 1,
        abstract_syntax: String::new(),
        transfer_syntaxes: vec!["1.2.840.10008.1.2.1".to_owned()],
        result: CONTEXT_ACCEPTED,
    }
}

fn acceptance(contexts: Vec<PresentationContext>) -> Pdu {
    Pdu::AssociateAccept(Associate {
        called_ae: "DCM4RS_SCP".to_owned(),
        calling_ae: "DCM4RS_SCU".to_owned(),
        application_context: APPLICATION_CONTEXT.to_owned(),
        presentation_contexts: contexts,
        role_selections: Vec::new(),
        async_operations_window: None,
        sop_class_extended: Vec::new(),
        user_identity: None,
        user_identity_response: None,
        max_pdu_length: MAX_PDU_LENGTH,
        implementation_class_uid: IMPLEMENTATION_CLASS_UID.to_owned(),
        implementation_version: IMPLEMENTATION_VERSION.to_owned(),
    })
}

fn command_bytes(pdu: Pdu) -> Vec<u8> {
    match pdu {
        Pdu::PData(pdvs) => pdvs
            .into_iter()
            .filter(|pdv| pdv.command)
            .flat_map(|pdv| pdv.data)
            .collect(),
        other => panic!("unexpected PDU: {other:?}"),
    }
}

fn response(message_id: u16, field: u16, status: u16) -> Vec<u8> {
    use dcm4rs::{Value, Vr};

    let mut set = DataSet::new();
    let _ = set.set(
        dimse::AFFECTED_SOP_CLASS_UID,
        Vr::Ui,
        Value::from_str(dimse::VERIFICATION_SOP_CLASS),
    );
    let _ = set.set(dimse::COMMAND_FIELD, Vr::Us, Value::from_u16s(&[field]));
    let _ = set.set(
        dimse::MESSAGE_ID_BEING_RESPONDED_TO,
        Vr::Us,
        Value::from_u16s(&[message_id]),
    );
    let _ = set.set(
        dimse::COMMAND_DATA_SET_TYPE,
        Vr::Us,
        Value::from_u16s(&[dimse::NO_DATA_SET]),
    );
    let _ = set.set(dimse::STATUS, Vr::Us, Value::from_u16s(&[status]));
    dimse::encode(&set).expect("encode response")
}

async fn listener() -> (TcpListener, SocketAddr) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("address");
    (listener, addr)
}

const CT: &str = "1.2.840.10008.5.1.4.1.1.2";

fn context(id: u8, transfer_syntax: &str) -> PresentationContext {
    PresentationContext {
        id,
        abstract_syntax: String::new(),
        transfer_syntaxes: vec![transfer_syntax.to_owned()],
        result: CONTEXT_ACCEPTED,
    }
}

const GET: &str = "1.2.840.10008.5.1.4.1.2.2.3";
const EXPLICIT_LE: &str = "1.2.840.10008.1.2.1";

async fn connect_for_get(addr: SocketAddr) -> AsyncScu {
    let proposals = [
        ContextProposal::new(1, GET, &[EXPLICIT_LE]),
        ContextProposal::new(3, CT, &[EXPLICIT_LE]),
    ];
    AsyncScu::connect_with_contexts(addr, &ScuConfig::default(), &proposals)
        .await
        .expect("associate")
}

async fn get_setup(stream: &mut AsyncStream) -> u16 {
    let _ = read_pdu(stream, timeout())
        .await
        .expect("association request");
    write_pdu(
        stream,
        &acceptance(vec![context(1, EXPLICIT_LE), context(3, EXPLICIT_LE)]),
        timeout(),
    )
    .await
    .expect("accept");
    let command = command_bytes(read_pdu(stream, timeout()).await.expect("get command"));
    let set = dimse::decode(&command).expect("decode get command");
    let message_id = set.u16(dimse::MESSAGE_ID).expect("message id");
    let _ = read_pdu(stream, timeout()).await.expect("query");
    message_id
}

fn c_store_command(message_id: u16, has_data: bool) -> Vec<u8> {
    let mut set = DataSet::new();
    let _ = set.set(dimse::AFFECTED_SOP_CLASS_UID, Vr::Ui, Value::from_str(CT));
    let _ = set.set(
        dimse::AFFECTED_SOP_INSTANCE_UID,
        Vr::Ui,
        Value::from_str("1.2.3"),
    );
    let _ = set.set(
        dimse::COMMAND_FIELD,
        Vr::Us,
        Value::from_u16s(&[dimse::C_STORE_REQUEST]),
    );
    let _ = set.set(dimse::MESSAGE_ID, Vr::Us, Value::from_u16s(&[message_id]));
    let _ = set.set(
        dimse::COMMAND_DATA_SET_TYPE,
        Vr::Us,
        Value::from_u16s(&[if has_data {
            dimse::DATA_SET_PRESENT
        } else {
            dimse::NO_DATA_SET
        }]),
    );
    dimse::encode(&set).expect("store command")
}

fn get_response_command(message_id: u16, status: u16) -> Vec<u8> {
    dimse::get_response("1.2.3", message_id, status, 0, 0, 0).expect("get response")
}

async fn send_command_set(stream: &mut AsyncStream, context_id: u8, data: Vec<u8>) {
    write_pdu(
        stream,
        &Pdu::PData(vec![Pdv {
            context_id,
            command: true,
            last: true,
            data,
        }]),
        timeout(),
    )
    .await
    .expect("command");
}

async fn send_data_set(stream: &mut AsyncStream, context_id: u8, data: Vec<u8>) {
    write_pdu(
        stream,
        &Pdu::PData(vec![Pdv {
            context_id,
            command: false,
            last: true,
            data,
        }]),
        timeout(),
    )
    .await
    .expect("data");
}

fn encoded_dataset() -> Vec<u8> {
    let mut dataset = DataSet::new();
    let _ = dataset.set(PATIENT_NAME, Vr::Pn, Value::from_str("GET^PATIENT"));
    dataset
        .write(TransferSyntax::ExplicitVrLittleEndian)
        .expect("data set")
}

fn store_dataset() -> DataSet {
    let mut dataset = DataSet::new();
    dataset.set_string(Tag::new(0x0008, 0x0016), Vr::Ui, CT);
    dataset.set_string(Tag::new(0x0008, 0x0018), Vr::Ui, "1.2.3");
    dataset
}

const FIND: &str = "1.2.840.10008.5.1.4.1.2.2.1";
const PATIENT_NAME: Tag = Tag::new(0x0010, 0x0010);
