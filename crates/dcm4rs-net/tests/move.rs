//! A loopback C-MOVE: the provider sends instances to a second provider at the destination.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::thread;

use dcm4rs::{DataSet, Tag, TransferSyntax, Value, Vr};
use dcm4rs_net::{
    ContextProposal, GetInstance, MoveRequest, Scp, ScpConfig, ScpHandler, Scu, ScuConfig,
    StoreRequest, StoreResponse,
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

type Server = thread::JoinHandle<dcm4rs_net::Result<()>>;

fn start_destination(response: StoreResponse) -> (Arc<DestinationHandler>, SocketAddr, Server) {
    let destination = Arc::new(DestinationHandler::new(response));
    let scp =
        Scp::bind_with("127.0.0.1:0", ScpConfig::default(), destination.clone()).expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = thread::spawn(move || scp.serve_one());
    (destination, addr, server)
}

fn start_provider(destination: SocketAddr) -> (SocketAddr, Server) {
    let scp = Scp::bind_with(
        "127.0.0.1:0",
        ScpConfig::default(),
        Arc::new(MoveProvider { destination }),
    )
    .expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = thread::spawn(move || scp.serve_one());
    (addr, server)
}

fn connect(addr: SocketAddr) -> Scu {
    let proposals = [ContextProposal::new(1, MOVE, &[EXPLICIT_LE])];
    Scu::connect_with_contexts(addr, &ScuConfig::default(), &proposals).expect("associate")
}

#[test]
fn c_move_round_trip() {
    let (destination, destination_addr, destination_server) =
        start_destination(StoreResponse::success());
    let (addr, server) = start_provider(destination_addr);

    let mut scu = connect(addr);
    let result = scu
        .send_move(MOVE, DESTINATION, &DataSet::new())
        .expect("move");
    assert!(result.is_success());
    assert_eq!(result.completed, 1);
    assert_eq!(result.failed, 0);
    assert_eq!(result.warning, 0);
    assert_eq!(
        destination.stored.lock().unwrap().as_slice(),
        ["MOVE^PATIENT"]
    );

    scu.release().expect("release");
    server.join().expect("server thread").expect("serve");
    destination_server
        .join()
        .expect("destination thread")
        .expect("serve");
}

#[test]
fn a_store_warning_is_counted() {
    let (destination, destination_addr, destination_server) =
        start_destination(StoreResponse::failure(0xB000));
    let (addr, server) = start_provider(destination_addr);

    let mut scu = connect(addr);
    let result = scu
        .send_move(MOVE, DESTINATION, &DataSet::new())
        .expect("move");
    assert_eq!(result.status, 0xB000);
    assert_eq!(result.completed, 0);
    assert_eq!(result.failed, 0);
    assert_eq!(result.warning, 1);
    assert_eq!(
        destination.stored.lock().unwrap().as_slice(),
        ["MOVE^PATIENT"]
    );

    scu.release().expect("release");
    server.join().expect("server thread").expect("serve");
    destination_server
        .join()
        .expect("destination thread")
        .expect("serve");
}

#[test]
fn a_store_failure_is_counted() {
    let (_destination, destination_addr, destination_server) =
        start_destination(StoreResponse::failure(0xA700));
    let (addr, server) = start_provider(destination_addr);

    let mut scu = connect(addr);
    let result = scu
        .send_move(MOVE, DESTINATION, &DataSet::new())
        .expect("move");
    assert_eq!(result.status, 0xA702);
    assert_eq!(result.completed, 0);
    assert_eq!(result.failed, 1);
    assert_eq!(result.warning, 0);

    scu.release().expect("release");
    server.join().expect("server thread").expect("serve");
    destination_server
        .join()
        .expect("destination thread")
        .expect("serve");
}

#[test]
fn an_unknown_move_destination_is_reported() {
    struct NoDestination;

    impl ScpHandler for NoDestination {
        fn supports_abstract(&self, abstract_syntax: &str) -> bool {
            abstract_syntax == VERIFICATION || abstract_syntax == MOVE
        }

        fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
            self.supports_abstract(abstract_syntax) && transfer_syntax == EXPLICIT_LE
        }
    }

    let scp =
        Scp::bind_with("127.0.0.1:0", ScpConfig::default(), Arc::new(NoDestination)).expect("bind");
    let addr = scp.local_addr().expect("address");
    let server = thread::spawn(move || scp.serve_one());

    let mut scu = connect(addr);
    let result = scu
        .send_move(MOVE, DESTINATION, &DataSet::new())
        .expect("move");
    assert_eq!(result.status, 0xA801);
    assert_eq!(result.completed, 0);
    assert_eq!(result.failed, 0);

    scu.release().expect("release");
    server.join().expect("server thread").expect("serve");
}
