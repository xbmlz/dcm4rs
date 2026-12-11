//! A loopback C-MOVE over Tokio: the provider sends instances to a second provider.

#![cfg(feature = "tokio")]

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use dcm4rs::{DataSet, Tag, TransferSyntax, Value, Vr};
use dcm4rs_net::{
    AsyncScp, AsyncScu, ContextProposal, GetInstance, MoveRequest, ScpConfig, ScpHandler,
    ScuConfig, StoreRequest, StoreResponse,
};

const VERIFICATION: &str = "1.2.840.10008.5.1.4.1.1.1";
const MOVE: &str = "1.2.840.10008.5.1.4.1.2.2.3";
const CT: &str = "1.2.840.10008.5.1.4.1.1.2";
const INSTANCE: &str = "1.2.3.4.5.6.7.8.9";
const EXPLICIT_LE: &str = "1.2.840.10008.1.2.1";
const DESTINATION: &str = "DESTINATION";

const SOP_CLASS_UID: Tag = Tag::new(0x0008, 0x0016);
const SOP_INSTANCE_UID: Tag = Tag::new(0x0008, 0x0018);
const PATIENT_NAME: Tag = Tag::new(0x0010, 0x0010);

struct DestinationHandler {
    stored: Mutex<Vec<String>>,
    response: StoreResponse,
}

impl DestinationHandler {
    fn new(response: StoreResponse) -> Self {
        Self {
            stored: Mutex::new(Vec::new()),
            response,
        }
    }
}

impl ScpHandler for DestinationHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == VERIFICATION || abstract_syntax == CT
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == EXPLICIT_LE
    }

    fn store(&self, request: StoreRequest<'_>) -> dcm4rs_net::Result<StoreResponse> {
        let dataset = DataSet::read(request.data, TransferSyntax::ExplicitVrLittleEndian)?;
        self.stored
            .lock()
            .unwrap()
            .push(dataset.string(PATIENT_NAME)?.to_string());
        Ok(self.response)
    }
}

struct MoveProvider {
    destination: SocketAddr,
}

impl ScpHandler for MoveProvider {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == VERIFICATION || abstract_syntax == MOVE
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == EXPLICIT_LE
    }

    fn move_destination(&self, ae: &str) -> Option<SocketAddr> {
        (ae == DESTINATION).then_some(self.destination)
    }

    fn move_instances(&self, request: MoveRequest<'_>) -> dcm4rs_net::Result<Vec<GetInstance>> {
        let _ = request;
        let mut data = DataSet::new();
        let _ = data.set(SOP_CLASS_UID, Vr::Ui, Value::from_str(CT));
        let _ = data.set(SOP_INSTANCE_UID, Vr::Ui, Value::from_str(INSTANCE));
        let _ = data.set(PATIENT_NAME, Vr::Pn, Value::from_str("MOVE^PATIENT"));
        Ok(vec![GetInstance {
            sop_class: CT.to_owned(),
            sop_instance: INSTANCE.to_owned(),
            data,
        }])
    }
}

async fn start_destination(
    response: StoreResponse,
) -> (
    Arc<DestinationHandler>,
    SocketAddr,
    tokio::task::JoinHandle<dcm4rs_net::Result<()>>,
) {
    let destination = Arc::new(DestinationHandler::new(response));
    let scp = AsyncScp::bind_with("127.0.0.1:0", ScpConfig::default(), destination.clone())
        .await
        .expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = tokio::spawn(async move { scp.serve_one().await });
    (destination, addr, server)
}

async fn start_provider(
    destination: SocketAddr,
) -> (SocketAddr, tokio::task::JoinHandle<dcm4rs_net::Result<()>>) {
    let scp = AsyncScp::bind_with(
        "127.0.0.1:0",
        ScpConfig::default(),
        Arc::new(MoveProvider { destination }),
    )
    .await
    .expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = tokio::spawn(async move { scp.serve_one().await });
    (addr, server)
}

async fn connect(addr: SocketAddr) -> AsyncScu {
    let proposals = [ContextProposal::new(1, MOVE, &[EXPLICIT_LE])];
    AsyncScu::connect_with_contexts(addr, &ScuConfig::default(), &proposals)
        .await
        .expect("associate")
}

#[tokio::test(flavor = "multi_thread")]
async fn c_move_round_trip_async() {
    let (destination, destination_addr, destination_server) =
        start_destination(StoreResponse::success()).await;
    let (addr, server) = start_provider(destination_addr).await;

    let mut scu = connect(addr).await;
    let result = scu
        .send_move(MOVE, DESTINATION, &DataSet::new())
        .await
        .expect("move");
    assert!(result.is_success());
    assert_eq!(result.completed, 1);
    assert_eq!(result.failed, 0);
    assert_eq!(result.warning, 0);
    assert_eq!(
        destination.stored.lock().unwrap().as_slice(),
        ["MOVE^PATIENT"]
    );

    scu.release().await.expect("release");
    server.await.expect("server task").expect("serve");
    destination_server
        .await
        .expect("destination task")
        .expect("serve");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_store_failure_is_counted_async() {
    let (_destination, destination_addr, destination_server) =
        start_destination(StoreResponse::failure(0xA700)).await;
    let (addr, server) = start_provider(destination_addr).await;

    let mut scu = connect(addr).await;
    let result = scu
        .send_move(MOVE, DESTINATION, &DataSet::new())
        .await
        .expect("move");
    assert_eq!(result.status, 0xA702);
    assert_eq!(result.completed, 0);
    assert_eq!(result.failed, 1);
    assert_eq!(result.warning, 0);

    scu.release().await.expect("release");
    server.await.expect("server task").expect("serve");
    destination_server
        .await
        .expect("destination task")
        .expect("serve");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unknown_move_destination_is_reported_async() {
    struct NoDestination;

    impl ScpHandler for NoDestination {
        fn supports_abstract(&self, abstract_syntax: &str) -> bool {
            abstract_syntax == VERIFICATION || abstract_syntax == MOVE
        }

        fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
            self.supports_abstract(abstract_syntax) && transfer_syntax == EXPLICIT_LE
        }
    }

    let scp = AsyncScp::bind_with("127.0.0.1:0", ScpConfig::default(), Arc::new(NoDestination))
        .await
        .expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = tokio::spawn(async move { scp.serve_one().await });

    let mut scu = connect(addr).await;
    let result = scu
        .send_move(MOVE, DESTINATION, &DataSet::new())
        .await
        .expect("move");
    assert_eq!(result.status, 0xA801);
    assert_eq!(result.completed, 0);
    assert_eq!(result.failed, 0);

    scu.release().await.expect("release");
    server.await.expect("server task").expect("serve");
}
