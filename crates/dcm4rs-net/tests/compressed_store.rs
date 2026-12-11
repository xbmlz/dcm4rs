//! A loopback C-STORE over RLE Lossless.

use std::sync::{Arc, Mutex};
use std::thread;

use dcm4rs::{DataSet, Tag, TransferSyntax, Value, Vr};
use dcm4rs_net::{
    ContextProposal, Scp, ScpConfig, ScpHandler, Scu, ScuConfig, StoreRequest, StoreResponse,
};

const CT: &str = "1.2.840.10008.5.1.4.1.1.2";
const INSTANCE: &str = "1.2.3.4";
const RLE: &str = "1.2.840.10008.1.2.5";
const EXPLICIT_LE: &str = "1.2.840.10008.1.2.1";

struct RleHandler {
    syntax: Arc<Mutex<Option<String>>>,
}

impl ScpHandler for RleHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == CT
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax)
            && (transfer_syntax == RLE || transfer_syntax == EXPLICIT_LE)
    }

    fn store(&self, request: StoreRequest<'_>) -> dcm4rs_net::Result<StoreResponse> {
        *self.syntax.lock().expect("record") = Some(request.transfer_syntax.to_owned());
        let syntax = TransferSyntax::from_uid(request.transfer_syntax).expect("syntax");
        let dataset = DataSet::read(request.data, syntax)?;
        assert!(!dataset.encapsulated_frames().expect("frames").is_empty());
        Ok(StoreResponse::success())
    }
}

fn image() -> DataSet {
    let mut dataset = DataSet::new();
    dataset.set_string(Tag::new(0x0008, 0x0016), Vr::Ui, CT);
    dataset.set_string(Tag::new(0x0008, 0x0018), Vr::Ui, INSTANCE);
    dataset.set_u16(Tag::new(0x0028, 0x0002), 1);
    dataset.set_string(Tag::new(0x0028, 0x0004), Vr::Cs, "MONOCHROME2");
    dataset.set_u16(Tag::new(0x0028, 0x0010), 2);
    dataset.set_u16(Tag::new(0x0028, 0x0011), 2);
    dataset.set_u16(Tag::new(0x0028, 0x0100), 8);
    dataset.set_u16(Tag::new(0x0028, 0x0101), 8);
    dataset.set_u16(Tag::new(0x0028, 0x0102), 7);
    dataset.set_u16(Tag::new(0x0028, 0x0103), 0);
    let _ = dataset.set(
        Tag::new(0x7fe0, 0x0010),
        Vr::Ob,
        Value::from_bytes(vec![1u8, 2, 3, 4]),
    );
    dataset
}

#[test]
fn a_store_is_compressed_for_an_rle_context() {
    let syntax = Arc::new(Mutex::new(None));
    let handler = Arc::new(RleHandler {
        syntax: syntax.clone(),
    });
    let scp = Scp::bind_with("127.0.0.1:0", ScpConfig::default(), handler).expect("bind");
    let addr = scp.local_addr().expect("address");
    let thread = thread::spawn(move || scp.serve_one());
    let proposals = [ContextProposal::new(1, CT, &[RLE, EXPLICIT_LE])];
    let mut scu =
        Scu::connect_with_contexts(addr, &ScuConfig::default(), &proposals).expect("associate");

    let response = scu.store(CT, INSTANCE, &image()).expect("store");
    assert!(response.is_success());
    assert_eq!(syntax.lock().expect("syntax").as_deref(), Some(RLE));

    scu.release().expect("release");
    thread.join().expect("server").expect("serve");
}
