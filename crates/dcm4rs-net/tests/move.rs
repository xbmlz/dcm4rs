//! A loopback C-MOVE association with a destination provider.

use std::sync::{Arc, Mutex};
use std::thread;

use dcm4rs::{DataSet, Tag, TransferSyntax, Value, Vr};
use dcm4rs_net::{
    ContextProposal, GetInstance, MoveAttempt, MoveRequest, Scp, ScpConfig, ScpHandler, Scu,
    ScuConfig, StoreRequest, StoreResponse,
};

const MOVE: &str = "1.2.840.10008.5.1.4.1.2.2.2";
const CT: &str = "1.2.840.10008.5.1.4.1.1.2";
const INSTANCE: &str = "1.2.3.4.5.6.7.8.9";
const EXPLICIT_LE: &str = "1.2.840.10008.1.2.1";

type ServeThread = thread::JoinHandle<dcm4rs_net::Result<()>>;

const SOP_CLASS_UID: Tag = Tag::new(0x0008, 0x0016);
const SOP_INSTANCE_UID: Tag = Tag::new(0x0008, 0x0018);
const PATIENT_NAME: Tag = Tag::new(0x0010, 0x0010);

struct DestinationHandler {
    seen: Arc<Mutex<Vec<String>>>,
    status: u16,
}

impl ScpHandler for DestinationHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == CT
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == EXPLICIT_LE
    }

    fn store(&self, request: StoreRequest<'_>) -> dcm4rs_net::Result<StoreResponse> {
        let dataset = DataSet::read(request.data, TransferSyntax::ExplicitVrLittleEndian)?;
        self.seen
            .lock()
            .expect("destination records")
            .push(dataset.string(PATIENT_NAME)?.to_string());
        Ok(StoreResponse::failure(self.status))
    }
}

struct MoveHandler {
    destination_addr: String,
}

impl ScpHandler for MoveHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == MOVE
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == EXPLICIT_LE
    }

    fn move_to(&self, request: MoveRequest<'_>) -> dcm4rs_net::Result<MoveAttempt> {
        let _ = request;
        Ok(MoveAttempt {
            destination_ae: "DEST".to_owned(),
            destination_addr: self.destination_addr.clone(),
            instances: vec![instance()],
        })
    }
}

fn instance() -> GetInstance {
    let mut data = DataSet::new();
    let _ = data.set(SOP_CLASS_UID, Vr::Ui, Value::from_str(CT));
    let _ = data.set(SOP_INSTANCE_UID, Vr::Ui, Value::from_str(INSTANCE));
    let _ = data.set(PATIENT_NAME, Vr::Pn, Value::from_str("MOVE^PATIENT"));
    GetInstance {
        sop_class: CT.to_owned(),
        sop_instance: INSTANCE.to_owned(),
        data,
    }
}

fn start_destination(status: u16) -> (String, Arc<Mutex<Vec<String>>>, ServeThread) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let handler = Arc::new(DestinationHandler {
        seen: Arc::clone(&seen),
        status,
    });
    let scp = Scp::bind_with("127.0.0.1:0", ScpConfig::default(), handler).expect("bind");
    let addr = scp.local_addr().expect("destination address").to_string();
    let thread = thread::spawn(move || scp.serve_one());
    (addr, seen, thread)
}

fn start_move_provider(destination_addr: String) -> (String, ServeThread) {
    let scp = Scp::bind_with(
        "127.0.0.1:0",
        ScpConfig::default(),
        Arc::new(MoveHandler { destination_addr }),
    )
    .expect("bind");
    let addr = scp.local_addr().expect("move provider address").to_string();
    let thread = thread::spawn(move || scp.serve_one());
    (addr, thread)
}

fn start_move_scu(addr: &str) -> Scu {
    let proposals = [
        ContextProposal::new(1, MOVE, &[EXPLICIT_LE]),
        ContextProposal::new(3, MOVE, &[EXPLICIT_LE]),
    ];
    Scu::connect_with_contexts(addr, &ScuConfig::default(), &proposals).expect("associate")
}

#[test]
fn c_move_round_trip() {
    let (destination_addr, seen, destination) = start_destination(0x0000);
    let (move_addr, provider) = start_move_provider(destination_addr);
    let mut scu = start_move_scu(&move_addr);

    let result = scu.move_to(MOVE, "DEST", &DataSet::new()).expect("move");
    assert!(result.is_success());
    assert_eq!(result.completed, 1);
    assert_eq!(result.failed, 0);
    assert!(seen.lock().expect("seen").as_slice() == ["MOVE^PATIENT"]);

    scu.release().expect("release");
    provider.join().expect("provider").expect("serve");
    destination.join().expect("destination").expect("serve");
}

#[test]
fn a_move_to_an_unavailable_destination_is_reported() {
    let (move_addr, provider) = start_move_provider("invalid-address".to_owned());
    let mut scu = start_move_scu(&move_addr);

    let result = scu.move_to(MOVE, "DEST", &DataSet::new()).expect("move");
    assert_eq!(result.status, 0xA702);
    assert_eq!(result.completed, 0);
    assert_eq!(result.failed, 1);

    scu.release().expect("release");
    provider.join().expect("provider").expect("serve");
}

#[test]
fn a_move_handler_failure_is_returned_as_status() {
    let scp = Scp::bind_with(
        "127.0.0.1:0",
        ScpConfig::default(),
        Arc::new(FailingMoveHandler),
    )
    .expect("bind");
    let addr = scp.local_addr().expect("address").to_string();
    let provider = thread::spawn(move || scp.serve_one());
    let mut scu = start_move_scu(&addr);

    let result = scu.move_to(MOVE, "DEST", &DataSet::new()).expect("move");
    assert_eq!(result.status, 0xC000);
    assert_eq!(result.completed, 0);

    scu.release().expect("release");
    provider.join().expect("provider").expect("serve");
}

#[test]
fn a_move_without_a_matching_context_is_reported() {
    let scp = Scp::bind_with(
        "127.0.0.1:0",
        ScpConfig::default(),
        Arc::new(FailingMoveHandler),
    )
    .expect("bind");
    let addr = scp.local_addr().expect("address").to_string();
    let provider = thread::spawn(move || scp.serve_one());
    let mut scu = start_move_scu(&addr);

    let error = scu
        .move_to("1.2.3", "DEST", &DataSet::new())
        .expect_err("the accepted contexts do not cover 1.2.3");
    assert!(matches!(error, dcm4rs_net::Error::Dimse(_)));

    scu.release().expect("release");
    provider.join().expect("provider").expect("serve");
}

struct FailingMoveHandler;

impl ScpHandler for FailingMoveHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == MOVE
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == EXPLICIT_LE
    }

    fn move_to(&self, _request: MoveRequest<'_>) -> dcm4rs_net::Result<MoveAttempt> {
        Err(dcm4rs_net::Error::Dimse("refusing the move".to_owned()))
    }
}
