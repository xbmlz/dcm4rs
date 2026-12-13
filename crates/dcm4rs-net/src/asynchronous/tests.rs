use std::time::Duration;

use dcm4rs::{DataSet, Tag, TransferSyntax, Value, Vr};

use super::*;
use crate::pdu::{Associate, PresentationContext};
use crate::protocol::{
    StorageCommitmentFailure, APPLICATION_CONTEXT, CONTEXT_ABSTRACT_SYNTAX_NOT_SUPPORTED,
    CONTEXT_ACCEPTED, IMPLEMENTATION_CLASS_UID, IMPLEMENTATION_VERSION, MAX_PDU_LENGTH,
};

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

#[tokio::test]
async fn a_c_get_release_during_a_sub_operation_is_reported() {
    let (server, mut client) = peer_streams().await;
    let task = tokio::spawn(run_get(server));
    let _ = read_pdu(&mut client, TEST_TIMEOUT)
        .await
        .expect("store command");
    let _ = read_pdu(&mut client, TEST_TIMEOUT)
        .await
        .expect("store data");
    write_pdu(&mut client, &Pdu::ReleaseRequest, TEST_TIMEOUT)
        .await
        .expect("release");
    assert!(task.await.expect("task").is_err());
}

#[tokio::test]
async fn a_c_get_abort_during_a_sub_operation_is_reported() {
    let (server, mut client) = peer_streams().await;
    let task = tokio::spawn(run_get(server));
    let _ = read_pdu(&mut client, TEST_TIMEOUT)
        .await
        .expect("store command");
    let _ = read_pdu(&mut client, TEST_TIMEOUT)
        .await
        .expect("store data");
    write_pdu(
        &mut client,
        &Pdu::Abort {
            source: 1,
            reason: 0,
        },
        TEST_TIMEOUT,
    )
    .await
    .expect("abort");
    assert!(task.await.expect("task").is_err());
}

#[tokio::test]
async fn a_c_get_unexpected_pdu_during_a_sub_operation_is_reported() {
    let (server, mut client) = peer_streams().await;
    let task = tokio::spawn(run_get(server));
    let _ = read_pdu(&mut client, TEST_TIMEOUT)
        .await
        .expect("store command");
    let _ = read_pdu(&mut client, TEST_TIMEOUT)
        .await
        .expect("store data");
    write_pdu(&mut client, &Pdu::ReleaseResponse, TEST_TIMEOUT)
        .await
        .expect("release response");
    assert!(task.await.expect("task").is_err());
}

#[tokio::test]
async fn a_c_get_store_response_on_the_wrong_context_is_reported() {
    let (server, mut client) = peer_streams().await;
    let task = tokio::spawn(run_get(server));
    let _ = read_pdu(&mut client, TEST_TIMEOUT)
        .await
        .expect("store command");
    let _ = read_pdu(&mut client, TEST_TIMEOUT)
        .await
        .expect("store data");
    let response = dimse::store_response(CT_SOP_CLASS, "2.25.1", 100, dimse::STATUS_SUCCESS)
        .expect("response");
    let pdvs = protocol::command_pdvs(&response, MAX_PDU_LENGTH as usize, 5).expect("pdvs");
    write_pdu(&mut client, &Pdu::PData(pdvs), TEST_TIMEOUT)
        .await
        .expect("write");
    assert!(task.await.expect("task").is_err());
}

#[tokio::test]
async fn poll_cancel_reads_a_matching_cancel() {
    let (mut server, mut client) = peer_streams().await;
    write_command(&mut client, &dimse::cancel_request(7).expect("request")).await;
    assert!(poll_cancel(&mut server, 7, TEST_TIMEOUT)
        .await
        .expect("poll"));
}

#[tokio::test]
async fn poll_cancel_ignores_a_cancel_for_another_message() {
    let (mut server, mut client) = peer_streams().await;
    write_command(&mut client, &dimse::cancel_request(8).expect("request")).await;
    assert!(!poll_cancel(&mut server, 7, TEST_TIMEOUT)
        .await
        .expect("poll"));
}

#[tokio::test]
async fn poll_cancel_reports_nothing_when_the_socket_is_quiet() {
    let (mut server, _client) = peer_streams().await;
    assert!(!poll_cancel(&mut server, 7, TEST_TIMEOUT)
        .await
        .expect("poll"));
}

#[tokio::test]
async fn poll_cancel_rejects_another_command() {
    let (mut server, mut client) = peer_streams().await;
    write_command(&mut client, &dimse::echo_request(3).expect("request")).await;
    assert!(poll_cancel(&mut server, 7, TEST_TIMEOUT).await.is_err());
}

#[tokio::test]
async fn poll_cancel_answers_a_release_request() {
    let (mut server, mut client) = peer_streams().await;
    write_pdu(&mut client, &Pdu::ReleaseRequest, TEST_TIMEOUT)
        .await
        .expect("write");
    assert!(poll_cancel(&mut server, 7, TEST_TIMEOUT).await.is_err());
}

#[tokio::test]
async fn poll_cancel_rejects_an_abort() {
    let (mut server, mut client) = peer_streams().await;
    write_pdu(
        &mut client,
        &Pdu::Abort {
            source: 1,
            reason: 0,
        },
        TEST_TIMEOUT,
    )
    .await
    .expect("write");
    assert!(poll_cancel(&mut server, 7, TEST_TIMEOUT).await.is_err());
}

#[tokio::test]
async fn poll_cancel_rejects_an_unexpected_pdu() {
    let (mut server, mut client) = peer_streams().await;
    write_pdu(&mut client, &Pdu::ReleaseResponse, TEST_TIMEOUT)
        .await
        .expect("write");
    assert!(poll_cancel(&mut server, 7, TEST_TIMEOUT).await.is_err());
}

#[tokio::test]
async fn a_stray_cancel_is_ignored() {
    let (mut server, mut client) = peer_streams().await;
    let serve = tokio::spawn(async move {
        let config = ScpConfig::default();
        let handler = ();
        serve_commands(&mut server, config, &[], &handler).await
    });
    write_command(&mut client, &dimse::cancel_request(3).expect("request")).await;
    write_pdu(&mut client, &Pdu::ReleaseRequest, TEST_TIMEOUT)
        .await
        .expect("write");
    match read_pdu(&mut client, TEST_TIMEOUT).await.expect("response") {
        Pdu::ReleaseResponse => {}
        other => panic!("unexpected PDU: {other:?}"),
    }
    serve.await.expect("task").expect("serve");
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

#[test]
fn commit_instances_rejects_unusable_requests() {
    let sop_class = protocol::STORAGE_COMMITMENT_PUSH_MODEL;
    let handler = CommitHandler { fail: false };
    let request = protocol::storage_commitment_request_dataset(
        "2.25.1",
        &[StorageCommitmentItem {
            sop_class: "1.2.3".to_owned(),
            sop_instance: "2.25.2".to_owned(),
        }],
    )
    .write(TransferSyntax::ExplicitVrLittleEndian)
    .expect("write");
    let empty = DataSet::new()
        .write(TransferSyntax::ExplicitVrLittleEndian)
        .expect("write");

    assert_eq!(
        commit_instances(&handler, &[], 1, sop_class, &request).unwrap_err(),
        dimse::STATUS_CANNOT_UNDERSTAND
    );
    assert_eq!(
        commit_instances(&handler, &[accepted(true, "1.2.3")], 1, sop_class, &request).unwrap_err(),
        dimse::STATUS_SOP_CLASS_NOT_SUPPORTED
    );
    assert_eq!(
        commit_instances(
            &handler,
            &[accepted(false, sop_class)],
            1,
            sop_class,
            &request
        )
        .unwrap_err(),
        dimse::STATUS_CANNOT_UNDERSTAND
    );
    assert_eq!(
        commit_instances(
            &handler,
            &[accepted(true, sop_class)],
            1,
            sop_class,
            &[0xFF, 0xFF]
        )
        .unwrap_err(),
        dimse::STATUS_CANNOT_UNDERSTAND
    );
    assert_eq!(
        commit_instances(&handler, &[accepted(true, sop_class)], 1, sop_class, &empty).unwrap_err(),
        dimse::STATUS_CANNOT_UNDERSTAND
    );
    let failing = CommitHandler { fail: true };
    assert_eq!(
        commit_instances(
            &failing,
            &[accepted(true, sop_class)],
            1,
            sop_class,
            &request
        )
        .unwrap_err(),
        dimse::STATUS_CANNOT_UNDERSTAND
    );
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

#[tokio::test]
async fn an_association_rejection_is_reported() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let _ = read_pdu(&mut stream, timeout()).await;
        write_pdu(
            &mut stream,
            &Pdu::AssociateReject {
                result: 1,
                source: 1,
                reason: 2,
            },
            timeout(),
        )
        .await
        .expect("reject");
    });
    let error = AsyncScu::connect(addr, &ScuConfig::default())
        .await
        .unwrap_err();
    assert!(matches!(error, Error::Rejected { .. }));
    server.await.expect("server task");
}

#[tokio::test]
async fn an_accept_without_the_context_is_reported() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let _ = read_pdu(&mut stream, timeout()).await;
        write_pdu(&mut stream, &acceptance(Vec::new()), timeout())
            .await
            .expect("accept");
    });
    match AsyncScu::connect(addr, &ScuConfig::default())
        .await
        .unwrap_err()
    {
        Error::Dimse(message) => assert!(message.contains("accepted no presentation context")),
        other => panic!("unexpected error: {other:?}"),
    }
    server.await.expect("server task");
}

#[tokio::test]
async fn a_rejected_context_is_reported() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let _ = read_pdu(&mut stream, timeout()).await;
        let mut context = accepted_context();
        context.result = CONTEXT_ABSTRACT_SYNTAX_NOT_SUPPORTED;
        context.transfer_syntaxes.clear();
        write_pdu(&mut stream, &acceptance(vec![context]), timeout())
            .await
            .expect("accept");
    });
    match AsyncScu::connect(addr, &ScuConfig::default())
        .await
        .unwrap_err()
    {
        Error::Dimse(message) => assert!(message.contains("accepted no presentation context")),
        other => panic!("unexpected error: {other:?}"),
    }
    server.await.expect("server task");
}

#[tokio::test]
async fn an_unexpected_association_response_is_reported() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let _ = read_pdu(&mut stream, timeout()).await;
        write_pdu(&mut stream, &Pdu::ReleaseResponse, timeout())
            .await
            .expect("release response");
    });
    match AsyncScu::connect(addr, &ScuConfig::default())
        .await
        .unwrap_err()
    {
        Error::Pdu(message) => assert!(message.contains("expected an A-ASSOCIATE-AC")),
        other => panic!("unexpected error: {other:?}"),
    }
    server.await.expect("server task");
}

#[tokio::test]
async fn a_failed_echo_status_is_reported() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let _ = read_pdu(&mut stream, timeout())
            .await
            .expect("association request");
        write_pdu(
            &mut stream,
            &acceptance(vec![accepted_context()]),
            timeout(),
        )
        .await
        .expect("accept");
        let command = command_bytes(read_pdu(&mut stream, timeout()).await.expect("command"));
        let set = dimse::decode(&command).expect("decode command");
        let message_id = set.u16(dimse::MESSAGE_ID).expect("message id");
        let response = response(message_id, dimse::C_ECHO_RESPONSE, 0xC000);
        write_pdu(
            &mut stream,
            &Pdu::PData(vec![crate::pdu::Pdv {
                context_id: 1,
                command: true,
                last: true,
                data: response,
            }]),
            timeout(),
        )
        .await
        .expect("response");
    });
    let mut scu = AsyncScu::connect(addr, &ScuConfig::default())
        .await
        .expect("associate");
    match scu.echo().await {
        Err(Error::Dimse(message)) => assert!(message.contains("0xC000"), "{message}"),
        other => panic!("unexpected result: {other:?}"),
    }
    server.await.expect("server task");
}

#[tokio::test]
async fn a_release_during_echo_is_reported() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let _ = read_pdu(&mut stream, timeout())
            .await
            .expect("association request");
        write_pdu(
            &mut stream,
            &acceptance(vec![accepted_context()]),
            timeout(),
        )
        .await
        .expect("accept");
        let _ = read_pdu(&mut stream, timeout()).await.expect("command");
        write_pdu(&mut stream, &Pdu::ReleaseRequest, timeout())
            .await
            .expect("release request");
        let _ = read_pdu(&mut stream, timeout())
            .await
            .expect("release response");
    });
    let mut scu = AsyncScu::connect(addr, &ScuConfig::default())
        .await
        .expect("associate");
    match scu.echo().await {
        Err(Error::Dimse(message)) => assert!(message.contains("released")),
        other => panic!("unexpected result: {other:?}"),
    }
    server.await.expect("server task");
}

#[tokio::test]
async fn an_abort_during_release_is_reported() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let _ = read_pdu(&mut stream, timeout())
            .await
            .expect("association request");
        write_pdu(
            &mut stream,
            &acceptance(vec![accepted_context()]),
            timeout(),
        )
        .await
        .expect("accept");
        let _ = read_pdu(&mut stream, timeout())
            .await
            .expect("release request");
        write_pdu(
            &mut stream,
            &Pdu::Abort {
                source: 2,
                reason: 0,
            },
            timeout(),
        )
        .await
        .expect("abort");
    });
    let mut scu = AsyncScu::connect(addr, &ScuConfig::default())
        .await
        .expect("associate");
    match scu.release().await {
        Err(Error::Dimse(message)) => assert!(message.contains("aborted")),
        other => panic!("unexpected result: {other:?}"),
    }
    server.await.expect("server task");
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

#[tokio::test]
async fn a_pending_get_response_is_ignored_async() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let message_id = get_setup(&mut stream).await;
        send_command_set(
            &mut stream,
            1,
            get_response_command(message_id, dimse::STATUS_PENDING),
        )
        .await;
        send_command_set(
            &mut stream,
            1,
            get_response_command(message_id, dimse::STATUS_SUCCESS),
        )
        .await;
    });
    let mut scu = connect_for_get(addr).await;
    let result = scu
        .get(
            GET,
            &DataSet::new(),
            |_request| Ok(StoreResponse::success()),
        )
        .await
        .expect("get");
    assert!(result.is_success());
    server.await.expect("server task");
}

#[tokio::test]
async fn a_c_store_without_data_is_answered_async() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let message_id = get_setup(&mut stream).await;
        send_command_set(&mut stream, 3, c_store_command(message_id, false)).await;

        let response = command_bytes(
            read_pdu(&mut stream, timeout())
                .await
                .expect("c-store response"),
        );
        let set = dimse::decode(&response).expect("decode c-store response");
        assert_eq!(
            set.u16(dimse::COMMAND_FIELD).expect("command field"),
            dimse::C_STORE_RESPONSE
        );
        assert_eq!(
            set.u16(dimse::STATUS).expect("status"),
            dimse::STATUS_CANNOT_UNDERSTAND
        );
        send_command_set(
            &mut stream,
            1,
            get_response_command(message_id, dimse::STATUS_SUCCESS),
        )
        .await;
    });
    let mut scu = connect_for_get(addr).await;
    let mut called = false;
    let result = scu
        .get(GET, &DataSet::new(), |_request| {
            called = true;
            Ok(StoreResponse::success())
        })
        .await
        .expect("get");
    assert!(!called);
    assert!(result.is_success());
    server.await.expect("server task");
}

#[tokio::test]
async fn a_second_c_store_after_a_callback_error_is_answered_async() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let message_id = get_setup(&mut stream).await;
        let data = encoded_dataset();
        send_command_set(&mut stream, 3, c_store_command(10, true)).await;
        send_data_set(&mut stream, 3, data.clone()).await;
        let _ = read_pdu(&mut stream, timeout())
            .await
            .expect("first c-store response");

        send_command_set(&mut stream, 3, c_store_command(11, true)).await;
        send_data_set(&mut stream, 3, data).await;
        let _ = read_pdu(&mut stream, timeout())
            .await
            .expect("second c-store response");

        send_command_set(
            &mut stream,
            1,
            get_response_command(message_id, dimse::STATUS_UNABLE_TO_PERFORM_SUBOPERATIONS),
        )
        .await;
    });
    let mut scu = connect_for_get(addr).await;
    let error = scu
        .get(GET, &DataSet::new(), |_request| {
            Err(Error::Dimse("stop storing".to_owned()))
        })
        .await
        .expect_err("the callback error");
    assert!(matches!(error, Error::Dimse(_)));
    server.await.expect("server task");
}

#[tokio::test]
async fn a_get_aborted_by_the_peer_is_reported_async() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let _ = get_setup(&mut stream).await;
        write_pdu(
            &mut stream,
            &Pdu::Abort {
                source: 2,
                reason: 0,
            },
            timeout(),
        )
        .await
        .expect("abort");
    });
    let mut scu = connect_for_get(addr).await;
    let error = scu
        .get(
            GET,
            &DataSet::new(),
            |_request| Ok(StoreResponse::success()),
        )
        .await
        .expect_err("abort");
    assert!(matches!(error, Error::Dimse(message) if message.contains("aborted")));
    server.await.expect("server task");
}

#[tokio::test]
async fn a_get_released_by_the_peer_is_reported_async() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let _ = get_setup(&mut stream).await;
        write_pdu(&mut stream, &Pdu::ReleaseRequest, timeout())
            .await
            .expect("release request");
        let _ = read_pdu(&mut stream, timeout())
            .await
            .expect("release response");
    });
    let mut scu = connect_for_get(addr).await;
    let error = scu
        .get(
            GET,
            &DataSet::new(),
            |_request| Ok(StoreResponse::success()),
        )
        .await
        .expect_err("release");
    assert!(matches!(error, Error::Dimse(message) if message.contains("released")));
    server.await.expect("server task");
}

#[tokio::test]
async fn a_data_set_where_a_command_is_expected_is_reported_async() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let _ = get_setup(&mut stream).await;
        send_data_set(&mut stream, 1, vec![0]).await;
    });
    let mut scu = connect_for_get(addr).await;
    let error = scu
        .get(
            GET,
            &DataSet::new(),
            |_request| Ok(StoreResponse::success()),
        )
        .await
        .expect_err("data set");
    assert!(matches!(error, Error::Dimse(message) if message.contains("data set")));
    server.await.expect("server task");
}

#[tokio::test]
async fn an_unexpected_command_during_get_is_reported_async() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let message_id = get_setup(&mut stream).await;
        send_command_set(
            &mut stream,
            1,
            dimse::echo_request(message_id).expect("echo request"),
        )
        .await;
    });
    let mut scu = connect_for_get(addr).await;
    let error = scu
        .get(
            GET,
            &DataSet::new(),
            |_request| Ok(StoreResponse::success()),
        )
        .await
        .expect_err("unexpected command");
    assert!(matches!(error, Error::Dimse(message) if message.contains("unexpected command")));
    server.await.expect("server task");
}

#[tokio::test]
async fn a_store_without_an_accepted_context_is_reported() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let _ = read_pdu(&mut stream, timeout()).await;
        write_pdu(
            &mut stream,
            &acceptance(vec![accepted_context()]),
            timeout(),
        )
        .await
        .expect("accept");
    });
    let mut scu = AsyncScu::connect(addr, &ScuConfig::default())
        .await
        .expect("associate");
    match scu.store(CT, "1.2.3", &DataSet::new()).await {
        Err(Error::Dimse(message)) => assert!(message.contains("accepted no context")),
        other => panic!("unexpected result: {other:?}"),
    }
    server.await.expect("server task");
}

#[tokio::test]
async fn a_store_with_an_encapsulated_transfer_syntax_is_sent() {
    let encapsulated = "1.2.840.10008.1.2.4.50";
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let _ = read_pdu(&mut stream, timeout()).await;
        write_pdu(
            &mut stream,
            &acceptance(vec![context(3, encapsulated)]),
            timeout(),
        )
        .await
        .expect("accept");
        let command = match read_pdu(&mut stream, timeout()).await {
            Ok(Pdu::PData(pdvs)) => pdvs.into_iter().next().expect("command").data,
            other => panic!("unexpected PDU: {other:?}"),
        };
        let message_id = match dimse::parse_command(&command).expect("command") {
            Command::Store { message_id, .. } => message_id,
            other => panic!("unexpected command: {other:?}"),
        };
        let _ = read_pdu(&mut stream, timeout()).await;
        let response = dimse::store_response(CT, "1.2.3", message_id, dimse::STATUS_SUCCESS)
            .expect("response");
        write_pdu(
            &mut stream,
            &Pdu::PData(vec![Pdv {
                context_id: 3,
                command: true,
                last: true,
                data: response,
            }]),
            timeout(),
        )
        .await
        .expect("response");
    });
    let proposals = [ContextProposal::new(3, CT, &[encapsulated])];
    let mut scu = AsyncScu::connect_with_contexts(addr, &ScuConfig::default(), &proposals)
        .await
        .expect("associate");
    let response = scu
        .store(CT, "1.2.3", &store_dataset())
        .await
        .expect("store");
    assert!(response.is_success());
    server.await.expect("server task");
}

fn store_dataset() -> DataSet {
    let mut dataset = DataSet::new();
    dataset.set_string(Tag::new(0x0008, 0x0016), Vr::Ui, CT);
    dataset.set_string(Tag::new(0x0008, 0x0018), Vr::Ui, "1.2.3");
    dataset
}

#[tokio::test]
async fn a_store_with_an_unknown_transfer_syntax_is_reported() {
    let unknown = "1.2.3";
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let _ = read_pdu(&mut stream, timeout()).await;
        write_pdu(
            &mut stream,
            &acceptance(vec![context(3, unknown)]),
            timeout(),
        )
        .await
        .expect("accept");
    });
    let proposals = [ContextProposal::new(3, CT, &[unknown])];
    let mut scu = AsyncScu::connect_with_contexts(addr, &ScuConfig::default(), &proposals)
        .await
        .expect("associate");
    match scu.store(CT, "1.2.3", &DataSet::new()).await {
        Err(Error::Dimse(message)) => assert!(message.contains("unknown transfer syntax")),
        other => panic!("unexpected result: {other:?}"),
    }
    server.await.expect("server task");
}

const FIND: &str = "1.2.840.10008.5.1.4.1.2.2.1";
const PATIENT_NAME: Tag = Tag::new(0x0010, 0x0010);

#[tokio::test]
async fn a_find_continues_after_a_pending_warning() {
    let (listener, addr) = listener().await;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.expect("accept");
        let mut stream = AsyncStream::Plain(stream);
        let _ = read_pdu(&mut stream, timeout()).await;
        write_pdu(
            &mut stream,
            &acceptance(vec![accepted_context()]),
            timeout(),
        )
        .await
        .expect("accept");
        let command = command_bytes(read_pdu(&mut stream, timeout()).await.expect("command"));
        let set = dimse::decode(&command).expect("decode command");
        let message_id = set.u16(dimse::MESSAGE_ID).expect("message id");
        let _ = read_pdu(&mut stream, timeout()).await.expect("query");

        let mut dataset = DataSet::new();
        let _ = dataset.set(PATIENT_NAME, Vr::Pn, Value::from_str("FOUND^PATIENT"));
        let data = dataset
            .write(TransferSyntax::ExplicitVrLittleEndian)
            .expect("find result");

        let pending = dimse::find_response(FIND, message_id, dimse::STATUS_PENDING_WARNING, true)
            .expect("pending response");
        write_pdu(
            &mut stream,
            &Pdu::PData(vec![Pdv {
                context_id: 1,
                command: true,
                last: true,
                data: pending,
            }]),
            timeout(),
        )
        .await
        .expect("pending command");
        write_pdu(
            &mut stream,
            &Pdu::PData(vec![Pdv {
                context_id: 1,
                command: false,
                last: true,
                data,
            }]),
            timeout(),
        )
        .await
        .expect("pending data");

        let final_response = dimse::find_response(FIND, message_id, dimse::STATUS_SUCCESS, false)
            .expect("final response");
        write_pdu(
            &mut stream,
            &Pdu::PData(vec![Pdv {
                context_id: 1,
                command: true,
                last: true,
                data: final_response,
            }]),
            timeout(),
        )
        .await
        .expect("final command");
    });

    let proposals = [ContextProposal::new(1, FIND, &["1.2.840.10008.1.2.1"])];
    let mut scu = AsyncScu::connect_with_contexts(addr, &ScuConfig::default(), &proposals)
        .await
        .expect("associate");
    let mut names = Vec::new();
    let status = scu
        .find(FIND, &DataSet::new(), |response| {
            names.push(response.string(PATIENT_NAME)?.to_string());
            Ok(())
        })
        .await
        .expect("find");
    assert_eq!(status, dimse::STATUS_SUCCESS);
    assert_eq!(names, vec!["FOUND^PATIENT"]);
    server.await.expect("server task");
}
