//! A loopback Print Management association over Tokio.

use std::sync::{Arc, Mutex};

use dcm4rs::{DataSet, Tag, Vr};
use dcm4rs_net::{
    AsyncScp, AsyncScu, ContextProposal, FilmBox, FilmSession, GrayscaleImage, GrayscaleImageBox,
    MagnificationType, NActionRequest, NCreateRequest, NDeleteRequest, NResponse, NSetRequest,
    Polarity, PrintPriority, ScpConfig, ScpHandler, ScuConfig, BASIC_FILM_BOX_SOP_CLASS,
    BASIC_FILM_SESSION_SOP_CLASS, BASIC_GRAYSCALE_IMAGE_BOX_SOP_CLASS,
};

const EXPLICIT_LE: &str = "1.2.840.10008.1.2.1";
const IMAGE_BOXES: [&str; 2] = ["1.2.3.4.1", "1.2.3.4.2"];

struct PrintHandler {
    printed: Arc<Mutex<Option<String>>>,
    positions: Arc<Mutex<Vec<u16>>>,
    deleted: Arc<Mutex<Vec<String>>>,
}

impl PrintHandler {
    fn image_box_reference(uid: &str) -> DataSet {
        let mut item = DataSet::new();
        item.set_string(
            Tag::new(0x0008, 0x1150),
            Vr::Ui,
            BASIC_GRAYSCALE_IMAGE_BOX_SOP_CLASS,
        );
        item.set_string(Tag::new(0x0008, 0x1155), Vr::Ui, uid);
        item
    }
}

impl ScpHandler for PrintHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        matches!(
            abstract_syntax,
            BASIC_FILM_SESSION_SOP_CLASS
                | BASIC_FILM_BOX_SOP_CLASS
                | BASIC_GRAYSCALE_IMAGE_BOX_SOP_CLASS
        )
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == EXPLICIT_LE
    }

    fn n_create(&self, request: NCreateRequest<'_>) -> dcm4rs_net::Result<NResponse> {
        if request.sop_class == BASIC_FILM_BOX_SOP_CLASS {
            let mut dataset = DataSet::new();
            dataset.set_sequence(
                Tag::new(0x2010, 0x0510),
                IMAGE_BOXES
                    .iter()
                    .map(|uid| Self::image_box_reference(uid))
                    .collect(),
            );
            return Ok(NResponse {
                status: 0x0000,
                dataset: Some(dataset),
            });
        }
        Ok(NResponse {
            status: 0x0000,
            dataset: None,
        })
    }

    fn n_set(&self, request: NSetRequest<'_>) -> dcm4rs_net::Result<NResponse> {
        let image_box = GrayscaleImageBox::from_dataset(request.dataset)?;
        self.positions
            .lock()
            .expect("record")
            .push(image_box.position);
        Ok(NResponse {
            status: 0x0000,
            dataset: None,
        })
    }

    fn n_action(&self, request: NActionRequest<'_>) -> dcm4rs_net::Result<NResponse> {
        *self.printed.lock().expect("record") = Some(request.sop_instance.to_owned());
        Ok(NResponse {
            status: 0x0000,
            dataset: None,
        })
    }

    fn n_delete(&self, request: NDeleteRequest<'_>) -> dcm4rs_net::Result<u16> {
        self.deleted
            .lock()
            .expect("record")
            .push(request.sop_instance.to_owned());
        Ok(0x0000)
    }
}

fn image_box(position: u16) -> GrayscaleImageBox {
    GrayscaleImageBox {
        position,
        polarity: Polarity::Normal,
        magnification: Some(MagnificationType::Replicate),
        smoothing: None,
        image: GrayscaleImage {
            rows: 2,
            columns: 2,
            bits_allocated: 8,
            bits_stored: 8,
            high_bit: 7,
            pixel_representation: 0,
            samples_per_pixel: 1,
            photometric_interpretation: "MONOCHROME2".to_owned(),
            pixel_data: vec![1, 2, 3, 4],
        },
    }
}

#[tokio::test]
async fn a_film_is_printed_async() {
    let printed = Arc::new(Mutex::new(None));
    let positions = Arc::new(Mutex::new(Vec::new()));
    let deleted = Arc::new(Mutex::new(Vec::new()));
    let handler: Arc<dyn ScpHandler> = Arc::new(PrintHandler {
        printed: Arc::clone(&printed),
        positions: Arc::clone(&positions),
        deleted: Arc::clone(&deleted),
    });
    let scp = AsyncScp::bind_with("127.0.0.1:0", ScpConfig::default(), handler)
        .await
        .expect("bind");
    let addr = scp.local_addr().expect("address");
    let task = tokio::spawn(async move { scp.serve_one().await });
    let proposals = [
        ContextProposal::new(1, BASIC_FILM_SESSION_SOP_CLASS, &[EXPLICIT_LE]),
        ContextProposal::new(3, BASIC_FILM_BOX_SOP_CLASS, &[EXPLICIT_LE]),
        ContextProposal::new(5, BASIC_GRAYSCALE_IMAGE_BOX_SOP_CLASS, &[EXPLICIT_LE]),
    ];
    let mut scu = AsyncScu::connect_with_contexts(addr, &ScuConfig::default(), &proposals)
        .await
        .expect("associate");

    let session = FilmSession {
        copies: Some(1),
        priority: Some(PrintPriority::High),
        ..FilmSession::default()
    };
    let session_uid = scu.create_film_session(&session).await.expect("session");

    let film_box = FilmBox {
        image_display_format: "STANDARD\\1,1".to_owned(),
        ..FilmBox::default()
    };
    let (film_box_uid, image_box_uids) = scu
        .create_film_box(&session_uid, &film_box)
        .await
        .expect("film box");
    assert_eq!(image_box_uids, IMAGE_BOXES);

    for (index, uid) in image_box_uids.iter().enumerate() {
        let response = scu
            .set_grayscale_image_box(uid, &image_box(index as u16 + 1))
            .await
            .expect("image box");
        assert!(response.is_success());
    }

    assert!(scu
        .print_film_box(&film_box_uid)
        .await
        .expect("print")
        .is_success());
    assert_eq!(
        scu.delete_film_box(&film_box_uid)
            .await
            .expect("delete box"),
        0x0000
    );
    assert_eq!(
        scu.delete_film_session(&session_uid)
            .await
            .expect("delete session"),
        0x0000
    );

    scu.release().await.expect("release");
    task.await.expect("server").expect("serve");
    assert_eq!(
        printed.lock().expect("printed").as_deref(),
        Some(&film_box_uid[..])
    );
    assert_eq!(*positions.lock().expect("positions"), vec![1, 2]);
    assert_eq!(deleted.lock().expect("deleted").len(), 2);
}
