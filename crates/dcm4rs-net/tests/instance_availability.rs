//! A loopback Instance Availability Notification association.

use std::sync::{Arc, Mutex};
use std::thread;

use dcm4rs_net::{
    ContextProposal, InstanceAvailability, InstanceAvailabilityItem,
    InstanceAvailabilityNotification, NCreateRequest, NResponse, Scp, ScpConfig, ScpHandler, Scu,
    ScuConfig, SeriesAvailability, StudyAvailability, INSTANCE_AVAILABILITY_NOTIFICATION_SOP_CLASS,
};

const CT: &str = "1.2.840.10008.5.1.4.1.1.2";
const EXPLICIT_LE: &str = "1.2.840.10008.1.2.1";

struct NotificationHandler {
    received: Arc<Mutex<Option<InstanceAvailabilityNotification>>>,
}

impl ScpHandler for NotificationHandler {
    fn supports_abstract(&self, abstract_syntax: &str) -> bool {
        abstract_syntax == INSTANCE_AVAILABILITY_NOTIFICATION_SOP_CLASS
    }

    fn supports(&self, abstract_syntax: &str, transfer_syntax: &str) -> bool {
        self.supports_abstract(abstract_syntax) && transfer_syntax == EXPLICIT_LE
    }

    fn n_create(&self, request: NCreateRequest<'_>) -> dcm4rs_net::Result<NResponse> {
        let notification = InstanceAvailabilityNotification::from_dataset(request.dataset)?;
        *self.received.lock().expect("record") = Some(notification);
        Ok(NResponse {
            status: 0x0000,
            dataset: None,
        })
    }
}

fn notification() -> InstanceAvailabilityNotification {
    InstanceAvailabilityNotification {
        studies: vec![StudyAvailability {
            study_instance_uid: "1.2.3".to_owned(),
            series: vec![SeriesAvailability {
                series_instance_uid: "1.2.3.4".to_owned(),
                instances: vec![
                    InstanceAvailabilityItem {
                        sop_class: CT.to_owned(),
                        sop_instance: "1.2.3.4.5".to_owned(),
                        availability: InstanceAvailability::Online,
                    },
                    InstanceAvailabilityItem {
                        sop_class: CT.to_owned(),
                        sop_instance: "1.2.3.4.6".to_owned(),
                        availability: InstanceAvailability::Nearline,
                    },
                ],
            }],
        }],
    }
}

#[test]
fn an_instance_availability_notification_is_delivered() {
    let received = Arc::new(Mutex::new(None));
    let handler = Arc::new(NotificationHandler {
        received: Arc::clone(&received),
    });
    let scp = Scp::bind_with("127.0.0.1:0", ScpConfig::default(), handler).expect("bind");
    let addr = scp.local_addr().expect("address");
    let thread = thread::spawn(move || scp.serve_one());
    let proposals = [ContextProposal::new(
        1,
        INSTANCE_AVAILABILITY_NOTIFICATION_SOP_CLASS,
        &[EXPLICIT_LE],
    )];
    let mut scu =
        Scu::connect_with_contexts(addr, &ScuConfig::default(), &proposals).expect("associate");

    let sent = notification();
    let response = scu.notify_instance_availability(&sent).expect("notify");
    assert!(response.is_success());

    scu.release().expect("release");
    thread.join().expect("server").expect("serve");
    assert_eq!(received.lock().expect("received").as_ref(), Some(&sent));
}
